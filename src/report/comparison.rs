//! Only the operator can declare that two runs attempted the same task.
use crate::record::label;
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// One controlled comparison. IDs refer to distinct runs in the same report.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    pub prompt_type: String,
    pub baseline: String,
    pub assisted: String,
}

/// Resolve pairs exactly once and attach results to the assisted row only.
/// Reject ambiguous manifests before modifying the report.
pub fn compare(rows: &mut [Value], pairs: &[Pair]) -> Result<()> {
    let ids: BTreeMap<_, _> = rows
        .iter()
        .enumerate()
        .filter_map(|(i, r)| Some((r["id"].as_str()?, i)))
        .collect();
    ensure!(ids.len() == rows.len(), "invalid or duplicate task IDs");
    let mut used = BTreeSet::new();
    let mut results = Vec::new();
    for pair in pairs {
        ensure!(label(&pair.prompt_type), "invalid prompt type");
        let mut resolve = |id: &str| -> Result<usize> {
            let i = *ids
                .get(id)
                .context("pair refers to a run outside the report")?;
            ensure!(
                used.insert(i),
                "a run cannot appear more than once in pairs"
            );
            Ok(i)
        };
        let a = resolve(&pair.baseline)?;
        let b = resolve(&pair.assisted)?;
        let mut result = json!({"prompt_type":pair.prompt_type,"baseline":pair.baseline,"assisted":pair.assisted});
        result["baseline_tokens"] = rows[a]["workflow_tokens"].clone();
        result["assisted_tokens"] = rows[b]["workflow_tokens"].clone();
        result["baseline_passed"] = json!(final_checks(&rows[a]).is_ok());
        result["assisted_passed"] = json!(final_checks(&rows[b]).is_ok());
        match difference(&rows[a], &rows[b]) {
            Ok((base, assisted)) => {
                let delta = i128::from(base) - i128::from(assisted);

                result["reduction_tokens"] = json!(delta);
                result["reduction_percent"] =
                    json!((base > 0).then(|| 100.0 * delta as f64 / base as f64));
            }
            Err(reason) => result["excluded"] = json!(reason),
        }
        results.push((b, result));
    }
    for row in rows.iter_mut() {
        if let Some(fields) = row.as_object_mut() {
            fields.remove("comparison");
        }
    }
    for (i, result) in results {
        rows[i]["comparison"] = result;
    }
    Ok(())
}

#[derive(PartialEq)]
struct Conditions<'a> {
    repo: &'a str,
    base: &'a str,
    category: &'a str,
    agent: &'a str,
    model: &'a str,
    checks: BTreeSet<&'a str>,
}

type Reason = &'static str;

/// Compare all recorded turns and require a passing final check suite after the last turn.
fn conditions(row: &Value) -> Result<Conditions<'_>, Reason> {
    let turns = row["turns"]
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or("Missing turns")?;
    let uniform = |key: &str| {
        let name = turns[0][key].as_str().unwrap_or("");
        if matches!(name, "" | "Unknown" | "Multiple") || turns.iter().any(|t| t[key] != name) {
            Err("Missing or mixed agent or model")
        } else {
            Ok(name)
        }
    };
    if turns.iter().any(|t| t["status"] != "completed") {
        return Err("Failed or unfinished turn");
    }
    let events = row["events"].as_array().ok_or("Missing events")?;
    let start = &events
        .iter()
        .find(|e| e["kind"] == "task.started")
        .ok_or("Missing task start")?["data"];
    let repo = start["repo"].as_str().ok_or("Missing repository")?;
    let base = start["base"].as_str().ok_or("Missing starting revision")?;
    if start["clean"] != true {
        return Err("Unverified starting tree");
    }
    Ok(Conditions {
        repo,
        base,
        category: row["category"].as_str().unwrap_or(""),
        agent: uniform("agent")?,
        model: uniform("model")?,
        checks: final_checks(row)?,
    })
}

/// Include reported advisor overhead and exclude partial measurements from both arms.
fn difference(a: &Value, b: &Value) -> Result<(u64, u64), Reason> {
    if conditions(a)? != conditions(b)? {
        return Err("Different repo, revision, category, agent, model or checks");
    }
    let total = |r: &Value| {
        r["workflow_tokens"]
            .as_u64()
            .ok_or("Incomplete usage or capture gap")
    };
    Ok((total(a)?, total(b)?))
}

/// Require the latest result for every observed check to pass after the final turn.
fn final_checks(row: &Value) -> Result<BTreeSet<&str>, Reason> {
    let events = row["events"].as_array().ok_or("Missing events")?;
    let mut checks = BTreeMap::new();
    let mut turn = 0;
    for e in events {
        if e["kind"] == "turn.ended" {
            turn += 1;
        }
        if e["kind"] == "check.finished" {
            let name = e["data"]["name"].as_str().ok_or("Unnamed check")?;
            checks.insert(name, (turn, e["data"]["result"] == "pass"));
        }
    }
    if checks.is_empty() || turn == 0 || !checks.values().all(|v| *v == (turn, true)) {
        return Err("Missing or failing final checks");
    }
    Ok(checks.into_keys().collect())
}
