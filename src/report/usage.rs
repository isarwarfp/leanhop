//! Keep observed counts, complete workflow totals and advisor overhead separate.
use super::turns::Replay;
use crate::Event;
use serde_json::Value;
use std::collections::BTreeSet;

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

#[derive(serde::Serialize)]
pub(super) struct Request {
    pub(super) input: u64,
    pub(super) output: u64,
    cached: Option<u64>,
}

#[derive(Default)]
pub(super) struct Usage {
    pub input: u64,
    pub output: u64,
    pub requests: Vec<Request>,
}

/// Prefer a single turn total, otherwise count distinct request deltas once.
pub(super) fn for_turn(events: &[&Event]) -> Option<Usage> {
    // Prefer a single matching turn total even if the agent also reports requests.
    let records = events
        .iter()
        .copied()
        .filter(|e| e.kind == "usage.reported");
    let mut totals = records
        .clone()
        .filter(|e| e.field("scope") == "turn" && e.turn.as_deref() == Some(e.field("scope_id")));
    if let Some(total) = totals.next() {
        if totals.next().is_some() || total.field("basis") != "delta" {
            return None;
        }
        let (input, output) = tokens(&total.data)?;
        return Some(Usage {
            input,
            output,
            requests: Vec::new(),
        });
    }

    let mut seen = BTreeSet::new();
    let mut usage = Usage::default();
    for e in records {
        if e.field("scope") != "request"
            || e.field("scope_id").is_empty()
            || !seen.insert(e.field("scope_id"))
            || e.field("basis") != "delta"
        {
            return None;
        }
        let (input, output) = tokens(&e.data)?;
        usage.input = usage.input.checked_add(input)?;
        usage.output = usage.output.checked_add(output)?;
        usage.requests.push(Request {
            input,
            output,
            cached: e.data["cache_read"].as_u64().filter(|n| *n <= input),
        });
    }
    (!usage.requests.is_empty()).then_some(usage)
}

pub(super) struct Totals {
    pub observed: Option<u64>,
    pub measured: usize,
    pub advisor: Option<u64>,
    pub workflow: Option<u64>,
    pub complete: bool,
    pub gaps: usize,
}

/// Track partial agent observations separately from complete workflow totals.
pub(super) fn totals(events: &[Event], replay: &Replay<'_>) -> Totals {
    let mut measured = 0;
    let mut sum = Some(0_u64);
    for tokens in replay.turns.iter().filter_map(|t| t.tokens()) {
        measured += 1;
        sum = sum.and_then(|n| n.checked_add(tokens));
    }
    let observed = if measured == 0 { None } else { sum };
    let advisor = events
        .iter()
        .filter(|e| e.kind == "advisor.used")
        .try_fold(0u64, |n, e| {
            n.checked_add(e.data["input"].as_u64()?)?
                .checked_add(e.data["output"].as_u64()?)
        });
    let gaps = events.iter().filter(|e| e.kind == "capture.gap").count();
    let complete =
        measured == replay.turns.len() && observed.is_some() && gaps == 0 && replay.intact;
    let workflow = observed
        .filter(|_| complete)
        .zip(advisor)
        .and_then(|(a, b)| a.checked_add(b));
    Totals {
        observed,
        measured,
        advisor,
        workflow,
        complete,
        gaps,
    }
}
