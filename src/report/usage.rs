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

pub(super) fn for_turn(events: &[&Event]) -> Option<(u64, u64)> {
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
        return tokens(&total.data);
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
    (!seen.is_empty()).then_some(result)
}

pub(super) struct Totals {
    pub observed: Option<u64>,
    pub measured: usize,
    pub advisor: Option<u64>,
    pub workflow: Option<u64>,
    pub complete: bool,
    pub gaps: usize,
}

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
