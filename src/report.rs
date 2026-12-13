//! Reconstruct normalized task streams, then render the stable public JSON schema.
mod comparison;
mod conclusion;
pub use comparison::{compare, Pair};
mod delivery;
mod suggestions;
mod turns;
mod usage;

pub use delivery::distance;
pub(crate) use delivery::overlap;
pub(crate) use turns::TurnRow;
pub use usage::tokens;

use crate::record::{unique, Event};
use anyhow::{ensure, Result};
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use std::{cmp::Reverse, collections::BTreeMap};

/// Reconstruct tasks from validated observations. Duplicate events are counted
/// once. Set `private` only when intentionally exporting plaintext content.
pub fn reconstruct(events: &[Event], private: bool) -> Result<Vec<Value>> {
    let mut tasks = BTreeMap::new();
    for mut event in unique(events)? {
        event.normalize()?;
        tasks
            .entry(event.task.clone())
            .or_insert_with(Vec::new)
            .push(event);
    }
    let mut rows = Vec::with_capacity(tasks.len());
    for mut events in tasks.into_values() {
        ensure!(
            events.iter().filter(|e| e.kind == "task.started").count() <= 1,
            "conflicting task starts"
        );
        events.sort_by_key(|e| (e.time(), e.received));
        rows.push(task(events, private)?);
    }
    rows.sort_by_key(|(at, _)| Reverse(*at));
    Ok(rows.into_iter().map(|(_, row)| row).collect())
}

/// This is the only boundary where private text may enter an exported timeline.
/// Drop patch fingerprints before serialization to avoid copying large arrays.
fn timeline(events: Vec<Event>, private: bool) -> Result<Vec<Value>> {
    events
        .into_iter()
        .map(|mut event| {
            if let Some(data) = event.data.as_object_mut() {
                data.remove("keys");
            }
            let mut row = serde_json::to_value(&event)?;
            if private {
                row["text"] = json!(event.text)
            }
            Ok(row)
        })
        .collect()
}

/// Build one task row from its chronologically sorted observations.
fn task(events: Vec<Event>, private: bool) -> Result<(DateTime<Utc>, Value)> {
    let first = events
        .first()
        .expect("grouped tasks always contain an event");
    let latest = |kind: &str| events.iter().rev().find(|e| e.kind == kind);
    let count = |kind: &str| events.iter().filter(|e| e.kind == kind).count();
    let start = latest("task.started").unwrap_or(first);
    let at = start.time();
    let class = latest("task.classified").unwrap_or(start);
    let merge = latest("pr.merged");
    let accepted = latest("delivery.recorded");
    let end = merge
        .or(accepted)
        .or_else(|| events.last())
        .unwrap_or(first)
        .time();
    // Importing an old merge today gives us a real merge timestamp but no
    // valid task-to-merge interval. Preserve true zero-duration observations.
    let wall =
        (end >= at && start.field("time_basis") != "import").then(|| (end - at).num_seconds());
    let delivery = delivery::Delivery::from_events(&events, start, merge);
    let replay = turns::replay(&events, &delivery, private);
    let totals = usage::totals(&events, &replay);
    let trajectory =
        crate::trajectory::build(&events, &replay.turns, totals.observed, totals.complete);
    let status = if merge.is_some() {
        "Merged"
    } else if accepted.is_some() {
        "Accepted"
    } else if latest("turn.ended").is_some_and(|e| e.field("status") == "failed") {
        "Failed"
    } else if latest("pr.linked").is_some() {
        "Review"
    } else {
        "Open"
    };
    let corrections = events
        .iter()
        .filter(|e| {
            matches!(
                e.kind.as_str(),
                "intervention.recorded" | "prompt.submitted"
            ) && e.field("classification") == "correction"
        })
        .count();
    let passed = events
        .iter()
        .filter(|e| e.kind == "check.finished" && e.field("result") == "pass")
        .count();
    let mut row = json!({
        "id":first.task,
        "category":class.data["category"].as_str().unwrap_or("Unclassified"),
        "brief":class.data["brief"],
        "repo":start.data["repo"],
        "at":at,
        "last":end,
        "status":status,
        "approved":delivery.approved,
        "accepted_commit":accepted.map(|e|e.field("commit")),
        "reviews":delivery.reviews,
        "wall":wall,
        "active":replay.active,
        "hops":replay.turns.iter().filter(|turn|turn.hop).count(),
        "sessions":replay.session_count,
        "prompts":count("prompt.submitted"),
        "checks":count("check.finished"),
        "passed":passed,
        "corrections":corrections,
        "observed_tokens":totals.observed,
        "advisor_tokens":totals.advisor,
        "workflow_tokens":totals.workflow,
        "usage_complete":totals.complete,
        "measured_turns":totals.measured,
        "gaps":totals.gaps
    });
    row["trajectory"] = trajectory;
    row["turns"] = serde_json::to_value(&replay.turns)?;
    if replay.turns.iter().any(|t| t.status == "snapshot") {
        row["hops"] = Value::Null;
        row["prompts"] = Value::Null;
    }
    row["conclusion"] = conclusion::stats(&row);
    if let Some(merge) = merge {
        row["conclusion"]["delivery"] = json!({"repo":merge.data["repo"],"pr":merge.data["pr"],"head":merge.data["head"],"result":merge.data["result"],"merged_at":merge.at});
    }
    row["tips"] = Value::Array(suggestions::suggestions(&events));
    row["events"] = Value::Array(timeline(events, private)?);
    Ok((at, row))
}

/// Embed a self-contained offline dashboard, escaping data before insertion into HTML.
pub fn dashboard(tasks: &[Value], mode: &str) -> String {
    #[derive(serde::Serialize)]
    struct Payload<'a> {
        tasks: &'a [Value],
        mode: &'a str,
    }
    let data = serde_json::to_string(&Payload { tasks, mode })
        .expect("JSON data")
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026");
    include_str!("../ui/index.html")
        .replace("/*STYLE*/", include_str!("../ui/style.css"))
        .replace("/*TRAJECTORY_STYLE*/", include_str!("../ui/trajectory.css"))
        .replace("/*TRAJECTORY*/", include_str!("../ui/trajectory.js"))
        .replace("/*IMPACT*/", include_str!("../ui/comparison.js"))
        .replace("/*IMPACT_CSS*/", include_str!("../ui/comparison.css"))
        .replace("/*LOGIC*/", include_str!("../ui/app.js"))
        .replace("/*DATA*/", &data)
}

/// Limit interactive reports to the same event count for files and local databases.
pub fn from_jsonl(reader: impl std::io::BufRead, task: Option<&str>) -> Result<Vec<Event>> {
    crate::record::select_stream(reader, task, 10_000)
}

/// Read public event records in one bounded, read-only snapshot. Never fetch sealed data.
#[cfg(feature = "postgres")]
pub fn from_postgres(task: Option<&str>) -> Result<Vec<Event>> {
    let mut db = crate::history::database::local_connection()?;
    let mut tx = db.build_transaction().read_only(true).start()?;
    tx.batch_execute("SET LOCAL statement_timeout = '5s'")?;
    let rows = tx.query(
        "SELECT record FROM leanhop_events WHERE ($1::text IS NULL OR task=$1) LIMIT 10001",
        &[&task],
    )?;
    ensure!(
        rows.len() <= 10_000,
        "more than 10000 records, narrow with --task or use a JSONL export"
    );
    let result = rows
        .into_iter()
        .map(|r| Ok(serde_json::from_value(r.try_get(0)?)?))
        .collect::<Result<_>>()?;
    tx.commit()?;
    Ok(result)
}
