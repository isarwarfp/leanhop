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

/// Index each failure once. A passing rerun closes all outstanding failures
/// with that name. Keep the references for auditing the suggested experiment.
fn suggestions(events: &[Event]) -> Vec<Value> {
    let mut pending = BTreeMap::<&str, Vec<&Event>>::new();
    let mut corrections = BTreeMap::new();
    let mut scope = None;
    let mut tips = Vec::new();
    for e in events {
        match e.kind.as_str() {
            "intervention.recorded" if e.field("classification") == "correction" => {
                for id in &e.refs {
                    corrections.entry(id).or_insert(e);
                }
            }
            "requirement.recorded" if e.field("reason") == "scope_change" => {
                scope.get_or_insert(e);
            }
            "prompt.submitted" if e.field("classification") == "scope_change" => {
                scope.get_or_insert(e);
            }
            "check.finished" if !e.field("name").is_empty() => {
                let name = e.field("name");
                match e.field("result") {
                    "fail" => pending.entry(name).or_default().push(e),
                    "pass" => {
                        for failure in pending.remove(name).into_iter().flatten() {
                            let note = corrections
                                .get(&failure.id)
                                .filter(|n| n.time() >= failure.time());
                            let detail = if note.is_some() {
                                "A developer linked a correction before a passing rerun. Include the failing example in the next brief."
                            } else {
                                "A failed check later passed. Try specifying the expected behavior before the first edit."
                            };
                            tips.push(json!({
                                "title":format!("Move {name} into the opening checks"),
                                "detail":detail,
                                "evidence":[Some(&failure.id),note.map(|n|&n.id),Some(&e.id)]
                            }));
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if let Some(change) = scope {
        tips.push(json!({
            "title":"Clarify scope before the first edit",
            "detail":"A later requirement changed the target. Ask which cases are included before starting a similar task.",
            "evidence":[change.id]
        }));
    }
    tips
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
    let mut boundaries_complete = true;
    let mut started = BTreeSet::new();
    for ((session, id), rows) in grouped {
        let find = |k: &str| rows.iter().rev().find(|e| e.kind == k).copied();
        let Some(begin) = find("turn.started") else {
            if rows.iter().any(|e| {
                matches!(
                    e.kind.as_str(),
                    "prompt.submitted" | "turn.ended" | "usage.reported"
                )
            }) {
                boundaries_complete = false;
            }
            continue;
        };
        started.insert((session, id));
        let finish = find("turn.ended");
        let status = finish.map_or("incomplete", |e| e.field("status"));
        boundaries_complete &= rows.iter().filter(|e| e.kind == "turn.started").count() == 1
            && rows.iter().filter(|e| e.kind == "turn.ended").count() == 1
            && matches!(status, "completed" | "failed")
            && finish.is_some_and(|e| e.time() >= begin.time());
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
                || p.data["key_ref"] != d.data["key_ref"]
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
        turns.push((
            begin.time(),
            json!({
                "id": id,
                "session": session,
                "at": begin.time(),
                "status": status,
                "seconds": duration,
                "hop": hop,
                "agent": sessions.get(session).unwrap_or(&"Unknown"),
                "model": model,
                "requested": begin.data["requested_model"],
                "input": pair.map(|p|p.0),
                "output": pair.map(|p|p.1),
                "distance": drift,
                "prompt": prompt.filter(|_|private).and_then(|p|p.text.as_ref()),
                "tools": rows.iter().filter(|e|e.kind=="tool.ended").count(),
                "edits": rows.iter().filter(|e|e.kind=="edit.observed").count(),
                "added": patch.and_then(|p|p.data["added"].as_u64()),
                "removed": patch.and_then(|p|p.data["removed"].as_u64())
            }),
        ));
    }
    turns.sort_by_key(|(at, _)| *at);
    let turns: Vec<Value> = turns.into_iter().map(|(_, value)| value).collect();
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
    let tips = suggestions(events);
    let measured: Vec<_> = turns
        .iter()
        .filter_map(|u| Some(u["input"].as_u64()? + u["output"].as_u64()?))
        .collect();
    let observed = (!measured.is_empty())
        .then(|| measured.iter().try_fold(0u64, |sum, n| sum.checked_add(*n)))
        .flatten();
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
        matches!(
            e.kind.as_str(),
            "usage.reported" | "prompt.submitted" | "turn.ended"
        ) && !e
            .session
            .as_deref()
            .zip(e.turn.as_deref())
            .is_some_and(|pair| started.contains(&pair))
    });
    let complete = measured.len() == turns.len()
        && !turns.is_empty()
        && count("capture.gap") == 0
        && boundaries_complete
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
    let trajectory = crate::trajectory::build(events, &turns, observed, complete);
    let corrections = events
        .iter()
        .filter(|e| {
            matches!(
                e.kind.as_str(),
                "intervention.recorded" | "prompt.submitted"
            ) && e.field("classification") == "correction"
        })
        .count();
    let active = turns
        .iter()
        .any(|u| u["seconds"].is_number())
        .then_some(active);
    json!({
        "trajectory":trajectory,
        "observed_tokens":observed,
        "advisor_tokens":advisor,
        "workflow_tokens":workflow,
        "usage_complete":complete,
        "measured_turns":measured.len(),
        "id":first.task,
        "category":class.data["category"].as_str().unwrap_or("Unclassified"),
        "brief":class.data["brief"],
        "repo":start.data["repo"],
        "at":start.time(),
        "last":end.time(),
        "status":status,
        "approved":approved,
        "wall":(end.time()-start.time()).num_seconds().max(0),
        "active":active,
        "hops":turns.iter().filter(|t|t["hop"]==true).count(),
        "turns":turns,
        "sessions":sessions.len(),
        "prompts":count("prompt.submitted"),
        "checks":checks.len(),
        "passed":checks.iter().filter(|e|e.field("result")=="pass").count(),
        "corrections":corrections,
        "gaps":count("capture.gap"),
        "reviews":reviews.len(),
        "tips":tips,
        "events":timeline
    })
}

/// Reconstruct tasks from validated observations. Duplicate events are counted
/// once. Set `private` only when intentionally exporting plaintext content.
pub fn reconstruct(events: &[Event], private: bool) -> Result<Vec<Value>> {
    let mut tasks: BTreeMap<String, Vec<Event>> = BTreeMap::new();
    for mut e in unique(events)? {
        e.normalize()?;
        tasks.entry(e.task.clone()).or_default().push(e)
    }
    let mut rows = vec![];
    for (_, mut events) in tasks {
        anyhow::ensure!(
            events.iter().filter(|e| e.kind == "task.started").count() <= 1,
            "conflicting task starts"
        );
        events.sort_by_key(|e| (e.time(), e.received));
        rows.push(task(&events, private));
    }
    rows.sort_by_cached_key(|t| {
        std::cmp::Reverse(
            t["at"]
                .as_str()
                .and_then(|s| s.parse::<chrono::DateTime<chrono::Utc>>().ok()),
        )
    });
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
        .replace("/*TRAJECTORY_STYLE*/", include_str!("../ui/trajectory.css"))
        .replace("/*TRAJECTORY*/", include_str!("../ui/trajectory.js"))
        .replace("/*LOGIC*/", include_str!("../ui/app.js"))
        .replace("/*DATA*/", &data)
}
