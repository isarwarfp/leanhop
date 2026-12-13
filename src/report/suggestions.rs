//! Evidence for the task-level tips used by both the dashboard and advisor.
use crate::Event;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// A passing rerun closes every outstanding failure with the same name.
pub(super) fn suggestions(events: &[Event]) -> Vec<Value> {
    let mut pending = BTreeMap::<&str, Vec<&Event>>::new();
    let mut corrections = BTreeMap::new();
    let mut scope = None;
    let mut tips = Vec::new();
    for event in events {
        match event.kind.as_str() {
            "intervention.recorded" if event.field("classification") == "correction" => {
                for id in &event.refs {
                    corrections.entry(id).or_insert(event);
                }
            }
            "requirement.recorded" if event.field("reason") == "scope_change" => {
                scope.get_or_insert(event);
            }
            "prompt.submitted" if event.field("classification") == "scope_change" => {
                scope.get_or_insert(event);
            }
            "check.finished" if !event.field("name").is_empty() => {
                let name = event.field("name");
                if event.field("result") == "fail" {
                    pending.entry(name).or_default().push(event);
                } else if event.field("result") == "pass" {
                    for failure in pending.remove(name).into_iter().flatten() {
                        let note = corrections.get(&failure.id).copied();
                        tips.push(rerun_tip(failure, note, event));
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(change) = scope {
        tips.push(json!({
            "title": "Clarify scope before the first edit",
            "detail": "A later requirement changed the target. Ask which cases are included \
                       before starting a similar task.",
            "evidence": [change.id]
        }));
    }
    tips
}

/// Link the failed check, a later pass and any associated correction.
fn rerun_tip(failure: &Event, note: Option<&Event>, pass: &Event) -> Value {
    let note = note.filter(|n| n.time() >= failure.time());
    let detail = if note.is_some() {
        "A developer linked a correction before a passing rerun. Include the failing \
         example in the next brief."
    } else {
        "A failed check later passed. Try specifying the expected behavior before the first edit."
    };
    json!({
        "title": format!("Move {} into the opening checks", failure.field("name")),
        "detail": detail,
        "evidence": [failure.id, note.map(|n| &n.id), pass.id]
    })
}
