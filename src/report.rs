use crate::event::{unique, Event};
use anyhow::Result;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Count only compatible, complete counters. Unknown stays None.
pub fn tokens(d: &Value) -> Option<(u64, u64)> {
    let input = d["input"].as_u64()?;
    let output = d["output"].as_u64()?;
    let input = match d["semantics"].as_str()? {
        "inclusive_io" => input,
        "disjoint_cache" => input
            .checked_add(d["cache_read"].as_u64()?)?
            .checked_add(d["cache_write"].as_u64()?)?,
        _ => return None,
    };
    Some((input, output))
}

fn usage(events: &[&Event]) -> Option<(u64, u64)> {
    let records: Vec<_> = events
        .iter()
        .filter(|e| e.kind == "usage.reported")
        .collect();
    let totals: Vec<_> = records
        .iter()
        .filter(|e| e.field("scope") == "turn" && e.turn.as_deref() == Some(e.field("scope_id")))
        .collect();
    if totals.len() == 1 && totals[0].field("basis") == "delta" {
        return tokens(&totals[0].data);
    }
    if records.is_empty() {
        return None;
    }
    let mut seen = BTreeSet::new();
    let mut result = (0u64, 0u64);
    for e in records {
        if e.field("scope") != "request"
            || e.field("scope_id").is_empty()
            || !seen.insert(e.field("scope_id"))
            || e.field("basis") != "delta"
        {
            return None;
        }
        let (i, o) = tokens(&e.data)?;
        result = (result.0.checked_add(i)?, result.1.checked_add(o)?);
    }
    Some(result)
}

pub fn distance(a: &Value, b: &Value) -> Option<f64> {
    let a = a.as_array()?;
    let b = b.as_array()?;
    let mut counts = BTreeMap::<&str, usize>::new();
    for v in b {
        *counts.entry(v.as_str()?).or_default() += 1;
    }
    let mut shared = 0;
    for v in a {
        let c = counts.entry(v.as_str()?).or_default();
        if *c > 0 {
            *c -= 1;
            shared += 1
        }
    }
    let union = a.len() + b.len() - shared;
    (union > 0).then(|| 1.0 - shared as f64 / union as f64)
}

fn task(events: &[Event], private: bool) -> Value {
    let first = &events[0];
    let latest = |k: &str| events.iter().rev().find(|e| e.kind == k);
    let start = latest("task.started").unwrap_or(first);
    let class = latest("task.classified").unwrap_or(start);
    let merge = latest("pr.merged");
    let end = merge.unwrap_or_else(|| events.last().unwrap());
    let mut timeline = vec![];
    let mut sessions = BTreeMap::new();
    let mut grouped: BTreeMap<(&str, &str), Vec<&Event>> = BTreeMap::new();
    let mut reviews = BTreeMap::new();
    for e in events {
        if e.kind == "session.started" {
            sessions.insert(e.session.as_deref().unwrap_or(""), e.field("agent"));
        }
        if let (Some(s), Some(t)) = (&e.session, &e.turn) {
            grouped.entry((s, t)).or_default().push(e);
        }
        if e.kind == "review.recorded" {
            let key = (e.data["pr"].as_u64(), e.field("review"));
            if reviews
                .get(&key)
                .is_none_or(|old: &&Event| old.received <= e.received)
            {
                reviews.insert(key, e);
            }
        }
        let mut row = serde_json::to_value(e).unwrap();
        row["data"].as_object_mut().unwrap().remove("keys");
        if private {
            row["text"] = json!(e.text)
        }
        timeline.push(row);
    }
    let approved = merge.map(|m| {
        reviews.values().any(|e| {
            m.data["pr"].as_u64().is_some_and(|p| p > 0)
                && !e.field("review").is_empty()
                && e.field("state") == "APPROVED"
                && !e.field("commit").is_empty()
                && e.field("commit") == m.field("head")
                && e.data["pr"] == m.data["pr"]
        })
    });
    let delivery = merge
        .filter(|m| !m.field("result").is_empty() && start.data["clean"] == true)
        .and_then(|m| {
            events.iter().find(|e| {
                e.kind == "checkpoint.recorded"
                    && e.field("revision") == m.field("result")
                    && e.data["complete"] == true
            })
        });
    let mut turns = vec![];
    let mut intervals = vec![];
    for ((session, id), rows) in grouped {
        let find = |k: &str| rows.iter().rev().find(|e| e.kind == k).copied();
        let Some(begin) = find("turn.started") else {
            continue;
        };
        let finish = find("turn.ended");
        let status = finish.map_or("incomplete", |e| e.field("status"));
        let duration = finish.and_then(|e| {
            if begin.field("time_basis") == "import" || e.time() < begin.time() {
                return None;
            }
            intervals.push((begin.time(), e.time()));
            Some((e.time() - begin.time()).num_seconds())
        });
        let prompt = find("prompt.submitted");
        let pair = usage(&rows);
        let models: BTreeSet<_> = rows
            .iter()
            .filter(|e| matches!(e.kind.as_str(), "model.observed" | "usage.reported"))
            .map(|e| e.field("model"))
            .filter(|s| !s.is_empty())
            .collect();
        let model = match models.len() {
            0 => "Unknown",
            1 => models.first().unwrap(),
            _ => "Multiple",
        };
        let patch = find("checkpoint.recorded");
        let drift = patch.zip(delivery).and_then(|(p, d)| {
            if p.data["complete"] != true
                || p.field("base").is_empty()
                || p.field("base") != start.field("base")
                || p.field("base") != d.field("base")
            {
                return None;
            }
            distance(&p.data["keys"], &d.data["keys"])
        });
        let hop = rows
            .iter()
            .any(|e| e.kind == "prompt.submitted" && e.actor == "developer");
        turns.push(json!({"id":id,"session":session,"at":begin.time(),"status":status,"seconds":duration,
 "hop":hop,"agent":sessions.get(session).unwrap_or(&"Unknown"),"model":model,"requested":begin.data["requested_model"],
 "input":pair.map(|p|p.0),"output":pair.map(|p|p.1),"distance":drift,
 "prompt":prompt.and_then(|p|if private{p.text.as_ref()}else{None}),
 "tools":rows.iter().filter(|e|e.kind=="tool.ended").count(),
 "edits":rows.iter().filter(|e|e.kind=="edit.observed").count(),
 "added":patch.and_then(|p|p.data["added"].as_u64()),"removed":patch.and_then(|p|p.data["removed"].as_u64())}));
    }
    turns.sort_by_key(|t| t["at"].as_str().unwrap().to_string());
    intervals.sort();
    let mut active = 0;
    let mut prev = None;
    for (a, b) in intervals {
        let left = prev.unwrap_or(a).max(a);
        active += (b - left).num_seconds().max(0);
        prev = Some(left.max(b));
    }
    let checks: Vec<_> = events
        .iter()
        .filter(|e| e.kind == "check.finished")
        .collect();
    let mut tips = vec![];
    for (n, e) in checks.iter().enumerate() {
        if e.field("result") != "fail" {
            continue;
        }
        if let Some(ok) = checks[n + 1..]
            .iter()
            .find(|x| x.field("name") == e.field("name") && x.field("result") == "pass")
        {
            let confirmed = events.iter().find(|c| {
                c.kind == "intervention.recorded"
                    && c.field("classification") == "correction"
                    && c.refs.contains(&e.id)
                    && c.time() <= ok.time()
            });
            tips.push(json!({"title":format!("Move {} into the opening checks",e.field("name")),
 "detail":if confirmed.is_some(){"A developer linked a correction before a passing rerun. Include the failing example in the next brief."}else{"A failed check later passed. Try specifying the expected behavior before the first edit."},
 "evidence":[Some(&e.id),confirmed.map(|v|&v.id),Some(&ok.id)]}));
        }
    }
    if let Some(change) = events
        .iter()
        .find(|e| e.kind == "requirement.recorded" && e.field("reason") == "scope_change")
    {
        tips.push(json!({"title":"Clarify scope before the first edit","detail":"A later requirement changed the target. Ask which cases are included before starting a similar task.","evidence":[change.id]}));
    }
    let measured: Vec<_> = turns
        .iter()
        .filter_map(|u| Some(u["input"].as_u64()? + u["output"].as_u64()?))
        .collect();
    let observed = (!measured.is_empty()).then(|| measured.iter().sum::<u64>());
    let advisor: Option<u64> =
        events
            .iter()
            .filter(|e| e.kind == "advisor.used")
            .try_fold(0u64, |n, e| {
                n.checked_add(e.data["input"].as_u64()?)?
                    .checked_add(e.data["output"].as_u64()?)
            });
    let count = |name: &str| events.iter().filter(|e| e.kind == name).count();
    let orphaned = events.iter().any(|e| {
        e.kind == "usage.reported"
            && !turns
                .iter()
                .any(|u| u["id"] == json!(e.turn) && u["session"] == json!(e.session))
    });
    let complete = measured.len() == turns.len()
        && !turns.is_empty()
        && count("capture.gap") == 0
        && !orphaned;
    let workflow = if complete {
        observed.zip(advisor).and_then(|(a, b)| a.checked_add(b))
    } else {
        None
    };
    let status = if merge.is_some() {
        "Merged"
    } else if latest("turn.ended").is_some_and(|e| e.field("status") == "failed") {
        "Failed"
    } else if latest("pr.linked").is_some() {
        "Review"
    } else {
        "Open"
    };
    json!({"observed_tokens":observed,"advisor_tokens":advisor,"workflow_tokens":workflow,"usage_complete":complete,"measured_turns":measured.len(),"id":first.task,"category":class.data["category"].as_str().unwrap_or("Unclassified"),"brief":class.data["brief"],
 "repo":start.data["repo"],"at":start.time(),"last":end.time(),"status":status,"approved":approved,
 "wall":(end.time()-start.time()).num_seconds().max(0),"active":if turns.iter().any(|u|u["seconds"].is_number()){Some(active)}else{None},
 "hops":turns.iter().filter(|t|t["hop"]==true).count(),"turns":turns,"sessions":sessions.len(),"prompts":count("prompt.submitted"),
 "checks":checks.len(),"passed":checks.iter().filter(|e|e.field("result")=="pass").count(),
 "corrections":events.iter().filter(|e|e.kind=="intervention.recorded"&&e.field("classification")=="correction").count(),
 "gaps":count("capture.gap"),"reviews":reviews.len(),"tips":tips,"events":timeline})
}

pub fn reconstruct(events: &[Event], private: bool) -> Result<Vec<Value>> {
    let mut tasks: BTreeMap<String, Vec<Event>> = BTreeMap::new();
    for mut e in unique(events)? {
        e.normalize()?;
        tasks.entry(e.task.clone()).or_default().push(e)
    }
    let mut rows = vec![];
    for (_, mut events) in tasks {
        events.sort_by_key(|e| (e.time(), e.received));
        rows.push(task(&events, private));
    }
    rows.sort_by(|a, b| b["at"].as_str().cmp(&a["at"].as_str()));
    Ok(rows)
}

pub fn dashboard(tasks: &[Value], mode: &str) -> String {
    dashboard_with_team(tasks, mode, None)
}
pub fn dashboard_with_team(tasks: &[Value], mode: &str, team: Option<&Value>) -> String {
    let data = json!({"tasks":tasks,"mode":mode,"team":team})
        .to_string()
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026");
    include_str!("../ui/index.html")
        .replace("/*STYLE*/", include_str!("../ui/style.css"))
        .replace("/*LOGIC*/", include_str!("../ui/app.js"))
        .replace("/*DATA*/", &data)
}
