//! Evidence behind the per-turn path and a suggested experiment for next time.
use crate::Event;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// A note is linked only when a reference points at the prompt or back at
/// the intervention. Chronology alone cannot attribute a turn to a correction.
pub(crate) fn build(
    events: &[Event],
    turns: &[Value],
    observed: Option<u64>,
    complete: bool,
) -> Value {
    let mut annotations = BTreeMap::new();
    let mut corrections = BTreeMap::new();
    let mut requirements = BTreeMap::new();
    let mut failed = BTreeMap::new();
    let mut fixed = Vec::new();
    let mut scope = false;
    let mut after_note = false;
    for e in events {
        match e.kind.as_str() {
            "requirement.recorded" if e.field("reason") == "scope_change" => {
                scope = true;
                if let Some(rev) = e.data["revision"].as_u64() {
                    requirements.insert(rev, e);
                }
            }
            "intervention.recorded" if e.field("classification") == "correction" => {
                after_note = true;
                corrections.insert(e.id.as_str(), e);
                for id in &e.refs {
                    corrections.insert(id.as_str(), e);
                }
            }
            "check.finished" if !e.field("name").is_empty() => {
                let name = e.field("name");
                match e.field("result") {
                    "fail" => {
                        failed.insert(name, e);
                    }
                    "pass" => {
                        if let Some(first) = failed.remove(name) {
                            fixed.push((name, first, e));
                        }
                    }
                    _ => {}
                }
            }
            "prompt.submitted" => {
                let Some(key) = e.session.as_deref().zip(e.turn.as_deref()) else {
                    continue;
                };
                let linked = corrections.get(e.id.as_str()).or_else(|| {
                    e.refs
                        .iter()
                        .find_map(|r| corrections.get(r.as_str()).filter(|note| note.id == *r))
                });
                let change = e.data["revision"]
                    .as_u64()
                    .and_then(|r| requirements.remove(&r));
                let declared = e.field("classification");
                let correction = linked.is_some() || declared == "correction";
                let revised = change.is_some() || declared == "scope_change";
                scope |= revised;
                let (kind, evidence) = match (correction, revised) {
                    (true, true) => ("Mixed change", None),
                    (true, false) => ("Correction", Some(linked.map_or(&e.id, |note| &note.id))),
                    (false, true) => ("Scope change", Some(change.map_or(&e.id, |req| &req.id))),
                    _ if after_note => ("After correction", None),
                    _ => ("", None),
                };
                annotations.insert(key, (kind, evidence, &e.id));
                after_note = false;
            }
            _ => {}
        }
    }
    let mut nodes = Vec::new();
    let mut peak = None;
    let mut linked = Vec::new();
    for (i, t) in turns.iter().enumerate() {
        let key = (
            t["session"].as_str().unwrap_or(""),
            t["id"].as_str().unwrap_or(""),
        );
        let note = annotations.get(&key);
        let mut label = note.map_or("", |x| x.0);
        if label.is_empty() {
            label = if t["status"] == "failed" {
                "Failed turn"
            } else if i == 0 {
                "First turn"
            } else {
                "Follow-up"
            };
        }
        let cost = t["input"]
            .as_u64()
            .zip(t["output"].as_u64())
            .and_then(|(a, b)| a.checked_add(b));
        if label == "Correction" {
            linked.push(cost);
        }
        if let Some(tokens) = cost {
            if peak.is_none_or(|(_, prev)| tokens > prev) {
                peak = Some((i, tokens))
            }
        }
        nodes.push(json!({"label":label,"tokens":cost,"turn":i+1,"event":note.map(|n|n.2),"link":note.and_then(|n|n.1)}));
    }
    let corrected = if linked.is_empty() {
        None
    } else {
        linked
            .iter()
            .try_fold(0u64, |sum, n| sum.checked_add((*n)?))
    };
    let mut plan = Vec::new();
    let mut proof = BTreeSet::new();
    if let Some((name, bad, good)) = fixed.first() {
        proof.insert(&bad.id);
        proof.insert(&good.id);
        plan.push(format!("Put the {name} example and its expected result in the opening brief. It failed before passing on a rerun."));
    } else if let Some((name, e)) = failed.first_key_value() {
        proof.insert(&e.id);
        plan.push(format!(
            "Reproduce {name} before editing. A passing rerun is still missing."
        ));
    } else if let Some((i, _)) = peak.filter(|(_, n)| *n > 0) {
        let t = &turns[i];
        if t["input"].as_u64() > t["output"].as_u64() {
            plan.push(format!("Review the context supplied on turn {}. Try sending only the relevant files, constraints and failing example.",i+1));
        } else {
            plan.push(format!("Inspect the output on turn {}. Try a focused patch and a short test summary before widening the change.",i+1));
        }
    } else {
        plan.push("State one expected result and one edge case in the first prompt.".to_string());
    }
    if scope {
        plan.push("Confirm which cases are in scope before editing. Track later requirement changes separately.".to_string());
    } else if !complete {
        plan.push(
            "Capture a terminal usage record for every turn before comparing token totals."
                .to_string(),
        );
    } else {
        plan.push("Run the narrowest acceptance check after the first edit and share just the failure if another turn is needed.".to_string());
    }
    let check = if let Some((name, _, _)) = fixed.first() {
        format!("Rerun {name} and the full suite.")
    } else {
        "Verify every acceptance check.".to_string()
    };
    plan.push(format!(
        "{check} Compare tokens and hops with a similar successful task."
    ));
    let example = fixed.first().map_or_else(
        || "[edge case]".to_string(),
        |(name, _, _)| format!("the {name} case"),
    );
    let scope_question = if scope {
        " Confirm which cases are included before starting."
    } else {
        ""
    };
    let brief=format!("Implement [goal] within [constraints].{scope_question} Before editing, add a check for {example} with [expected result]. Make the smallest change that passes it. Run the existing suite and report any remaining failures.");
    json!({
        "brief": brief,
        "nodes": nodes,
        "peak_turn": peak.map(|(i,_)|i+1),
        "observed_tokens": observed,
        "linked_turns": linked.len(),
        "linked_tokens": corrected,
        "plan": plan,
        "checks": proof,
        "scope_changed": scope
    })
}
