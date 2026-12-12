//! Build limited historical evidence locally, then validate any optional model reply.
mod client;

use anyhow::{ensure, Context, Result};
use chrono::{DateTime, Utc};
pub use client::{ask, endpoint};
use serde_json::{json, Value};

fn predates(event: &Value, cutoff: DateTime<Utc>) -> bool {
    ["at", "received"].iter().all(|field| {
        event[field]
            .as_str()
            .and_then(|s| s.parse::<DateTime<Utc>>().ok())
            .is_none_or(|t| t < cutoff)
    })
}

fn comparable(task: &Value, current: &Value, cutoff: DateTime<Utc>) -> bool {
    task["id"] != current["id"]
        && task["repo"] == current["repo"]
        && !task["repo"].is_null()
        && task["category"] == current["category"]
        && task["category"] != "Unclassified"
        && matches!(task["status"].as_str(), Some("Merged" | "Failed"))
        && task["events"]
            .as_array()
            .is_some_and(|events| events.iter().all(|e| predates(e, cutoff)))
}

/// Exclude both future events and records received after the task began.
pub fn evidence(tasks: &[Value], current: &Value, limit: usize) -> Value {
    let Some(cutoff) = current["at"].as_str().and_then(|s| s.parse().ok()) else {
        return json!({"category": current["category"], "prior": []});
    };
    let mut facts = vec![];
    for t in tasks
        .iter()
        .filter(|t| comparable(t, current, cutoff))
        .take(limit.min(20))
    {
        let rules: Vec<_> = t["tips"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| &x["title"])
            .take(3)
            .collect();
        facts.push(json!({
            "ref":format!("f{}",facts.len()+1),
            "status":t["status"],
            "corrections":t["corrections"],
            "hops":t["hops"],
            "checks":t["checks"],
            "passed":t["passed"],
            "workflow_tokens":t["workflow_tokens"],
            "correction_tokens":t["trajectory"]["linked_tokens"],
            "suggestions":rules
        }));
    }
    json!({"category":current["category"],"prior":facts})
}

pub fn rules(input: &Value) -> Vec<String> {
    let mut ideas = vec![];
    for task in input["prior"].as_array().into_iter().flatten() {
        for tip in task["suggestions"].as_array().into_iter().flatten() {
            if let Some(text) = tip.as_str() {
                if !ideas.iter().any(|s: &String| s.starts_with(text)) {
                    ideas.push(format!(
                        "{} ({})",
                        text,
                        task["ref"].as_str().unwrap_or("?")
                    ))
                }
            }
        }
    }
    if ideas.is_empty() {
        ideas.push(
            "Insufficient matched evidence. State the expected output, an edge case and \
             a named acceptance check before editing."
                .into(),
        );
    }
    ideas
}

pub fn validate(output: &Value, input: &Value) -> Result<()> {
    // This screens common marketing claims only. Semantic review is still human.
    let wording = output.to_string().to_lowercase();
    ensure!(
        ![
            "guarantee",
            "% saving",
            "% fewer tokens",
            "tokens saved",
            "will save"
        ]
        .iter()
        .any(|claim| wording.contains(claim)),
        "unsupported savings claim"
    );
    ensure!(
        output.as_object().is_some_and(|o| o.len() == 4)
            && output["brief"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty()),
        "invalid brief"
    );
    let list = |k: &str| -> Result<&[Value]> {
        let items = output[k].as_array().context("expected list")?;
        ensure!(
            items
                .iter()
                .all(|i| i.as_str().is_some_and(|s| !s.trim().is_empty())),
            "invalid list"
        );
        Ok(items)
    };
    ensure!(!list("checks")?.is_empty(), "missing acceptance checks");
    list("questions")?;
    let refs = list("evidence_ids")?;
    let facts = input["prior"].as_array().context("missing evidence")?;
    ensure!(
        refs.is_empty() == facts.is_empty()
            && refs.iter().all(|id| facts.iter().any(|f| f["ref"] == *id)),
        "unsupported historical reference"
    );
    Ok(())
}
