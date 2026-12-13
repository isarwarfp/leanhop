//! A reproducible case ledger. Never use a model's guesses for quantities.
use serde_json::{json, Value};

/// Sum known durations for the explicitly linked correction turns only.
fn correction_time(turns: &[Value], nodes: &[Value]) -> Option<i64> {
    let mut seconds = None;
    for (turn, _) in turns
        .iter()
        .zip(nodes)
        .filter(|(_, n)| n["label"] == "Correction")
    {
        seconds = Some(
            seconds
                .unwrap_or(0i64)
                .checked_add(turn["seconds"].as_i64()?)?,
        );
    }
    seconds
}

/// Build a compact conclusion for completed tasks, preserving all unknown denominators.
pub(super) fn stats(row: &Value) -> Value {
    if !matches!(row["status"].as_str(), Some("Accepted" | "Merged")) {
        return Value::Null;
    }
    let turns = row["turns"].as_array().unwrap();
    let path = &row["trajectory"];
    let nodes = path["nodes"].as_array().unwrap();
    let sum = |key: &str| {
        (!turns.is_empty())
            .then(|| {
                turns
                    .iter()
                    .try_fold(0u64, |acc, t| acc.checked_add(t[key].as_u64()?))
            })
            .flatten()
    };
    let distance = |turn: Option<&Value>| turn.and_then(|t| t["distance"].as_f64());
    let peak = turns
        .iter()
        .enumerate()
        .filter_map(|(i, t)| Some((i + 1, t["distance"].as_f64()?)))
        .max_by(|a, b| a.1.total_cmp(&b.1));
    let last = turns.last();
    let mut stats = json!({
        "outcome":row["status"],"approved":row["approved"],"turns":turns.len(),
        "developer_hops":row["hops"],"scope_changed":path["scope_changed"],
        "checks":row["checks"],"passed":row["passed"],"gaps":row["gaps"],
        "input_tokens":sum("input"),"output_tokens":sum("output"),
        "observed_tokens":row["observed_tokens"],"analysis_tokens":row["advisor_tokens"],
        "workflow_tokens":row["workflow_tokens"],"measured_turns":row["measured_turns"],
        "active_seconds":row["active"],"elapsed_seconds":row["wall"],
        "correction_turns":path["linked_turns"],"correction_tokens":path["linked_tokens"],
        "correction_seconds":correction_time(turns,nodes)
    });
    stats["patch"] = json!({
        "measured_turns":turns.iter().filter(|t|t["distance"].is_number()).count(),
        "initial_distance":distance(turns.first()),"last_distance":distance(last),
        "peak_distance":peak.map(|p|p.1),"peak_turn":peak.map(|p|p.0),
        "last_unmatched_lines":last.map(|t|&t["unmatched_lines"]),
        "last_changed_lines":last.and_then(|t|t["added"].as_u64()?.checked_add(t["removed"].as_u64()?))
    });
    stats
}
