//! Present observed cost separately from the proposed next experiment.
mod evidence;

use crate::{report::TurnRow, Event};
use evidence::{Change, Evidence};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Derive the evidence-linked trajectory and suggested next steps.
pub(crate) fn build(
    events: &[Event],
    turns: &[TurnRow<'_>],
    observed: Option<u64>,
    complete: bool,
) -> Value {
    let facts = Evidence::collect(events);
    let path = trace(turns, &facts);
    let (steps, checks) = plan(&facts, turns, path.peak, complete);
    json!({
        "brief": brief(&facts),
        "nodes": path.nodes,
        "peak_turn": path.peak.map(|(i, _)| i + 1),
        "observed_tokens": observed,
        "linked_turns": path.corrections,
        "linked_tokens": path.correction_tokens,
        "plan": steps,
        "checks": checks,
        "scope_changed": facts.scope_changed
    })
}

struct Path {
    nodes: Vec<Value>,
    peak: Option<(usize, u64)>,
    corrections: usize,
    correction_tokens: Option<u64>,
}

/// Assign observed usage to turns and keep linked corrections separate from scope changes.
fn trace(turns: &[TurnRow<'_>], facts: &Evidence<'_>) -> Path {
    let mut nodes = Vec::with_capacity(turns.len());
    let mut peak = None;
    let mut corrections = 0;
    let mut sum = Some(0u64);
    for (i, turn) in turns.iter().enumerate() {
        let prompt = facts.prompts.get(&(turn.session, turn.id));
        let change = prompt.map_or(Change::Unclassified, |p| p.change);
        let tokens = turn.tokens();
        let (label, link) = match change {
            Change::Correction(id) => {
                corrections += 1;
                sum = sum.and_then(|total| total.checked_add(tokens?));
                ("Correction", Some(id))
            }
            Change::Scope(id) => ("Scope change", Some(id)),
            Change::Mixed => ("Mixed change", None),
            Change::AfterCorrection => ("After correction", None),
            Change::Unclassified if turn.status == "snapshot" => ("Git revision", None),
            Change::Unclassified if turn.status == "failed" => ("Failed turn", None),
            Change::Unclassified if i == 0 => ("First turn", None),
            Change::Unclassified => ("Follow-up", None),
        };
        if let Some(cost) = tokens {
            if peak.is_none_or(|(_, previous)| cost > previous) {
                peak = Some((i, cost));
            }
        }
        nodes.push(json!({
            "label": label,
            "tokens": tokens,
            "turn": i + 1,
            "event": prompt.map(|p| p.id),
            "link": link,
        }));
    }
    Path {
        nodes,
        peak,
        corrections,
        correction_tokens: sum.filter(|_| corrections > 0),
    }
}

/// Select a follow-up check from recorded evidence and retain supporting event IDs.
fn plan<'a>(
    facts: &Evidence<'a>,
    turns: &[TurnRow<'_>],
    peak: Option<(usize, u64)>,
    complete: bool,
) -> ([String; 3], BTreeSet<&'a str>) {
    let mut proof = BTreeSet::new();
    let first = if let Some(recovery) = &facts.first_recovery {
        proof.extend([recovery.failure, recovery.pass]);
        format!(
            "Put the {} example and its expected result in the opening brief. \
             It failed before passing on a rerun.",
            recovery.name
        )
    } else if let Some((name, &failure)) = facts.failing.first_key_value() {
        proof.insert(failure);
        format!("Reproduce {name} before editing. A passing rerun is still missing.")
    } else if let Some((i, _)) = peak.filter(|(_, n)| *n > 0) {
        if let Some((position, count, tokens)) = turns[i].peak_request() {
            format!(
                "On turn {}, request {position} of {count} used {tokens} tokens. \
                 Check its input and cache usage. Try summarizing earlier tool output \
                 and rerun the same checks.",
                i + 1
            )
        } else if turns[i].input > turns[i].output {
            format!(
                "Review the context supplied on turn {}. Try sending only the relevant \
                     files, constraints and failing example.",
                i + 1
            )
        } else {
            format!(
                "Inspect the output on turn {}. Try a focused patch and a short test \
                     summary before widening the change.",
                i + 1
            )
        }
    } else {
        "State one expected result and one edge case in the first prompt.".into()
    };
    let next = if facts.scope_changed {
        "Confirm which cases are in scope before editing. Track later requirement changes separately."
    } else if !complete {
        "Capture a terminal usage record for every turn before comparing token totals."
    } else {
        "Run the narrowest acceptance check after the first edit and share just the failure \
         if another turn is needed."
    };
    let check = match &facts.first_recovery {
        Some(recovery) => format!("Rerun {} and the full suite.", recovery.name),
        None => "Verify every acceptance check.".into(),
    };
    let last = format!("{check} Compare tokens and hops with a similar successful task.");
    ([first, next.into(), last], proof)
}

/// Draft a possible next prompt from observed cases for local review.
fn brief(facts: &Evidence<'_>) -> String {
    let example = match &facts.first_recovery {
        Some(recovery) => format!("the {} case", recovery.name),
        None => "[edge case]".into(),
    };
    let scope_question = if facts.scope_changed {
        " Confirm which cases are included before starting."
    } else {
        ""
    };
    format!(
        "Implement [goal] within [constraints].{scope_question} Before editing, add a check \
         for {example} with [expected result]. Make the smallest change that passes it. \
         Run the existing suite and report any remaining failures."
    )
}
