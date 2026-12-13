//! Correlate by session and turn identity, never by wall-clock proximity.
use super::{delivery::Delivery, usage};
use crate::Event;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

type Time = DateTime<Utc>;
type Interval = (Time, Time);

#[derive(Serialize)]
pub(crate) struct TurnRow<'a> {
    pub id: &'a str,
    pub session: &'a str,
    at: Time,
    pub status: &'a str,
    seconds: Option<i64>,
    pub(super) hop: bool,
    agent: &'a str,
    model: &'a str,
    requested: &'a Value,
    pub input: Option<u64>,
    pub output: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    requests: Vec<usage::Request>,
    distance: Option<f64>,
    unmatched_lines: Option<u64>,
    snapshots: usize,
    files: Option<u64>,
    prompt: Option<&'a str>,
    tools: usize,
    edits: usize,
    added: Option<u64>,
    removed: Option<u64>,
}

impl TurnRow<'_> {
    /// One-based request position and size, when distinct request deltas
    /// provided the total. Aggregated turn counts do not identify a request.
    pub(crate) fn peak_request(&self) -> Option<(usize, usize, u64)> {
        if self.requests.len() < 2 {
            return None;
        }
        let mut peak = None;
        for (i, request) in self.requests.iter().enumerate() {
            let tokens = request.input.checked_add(request.output)?;
            if peak.is_none_or(|(_, _, previous)| tokens > previous) {
                peak = Some((i + 1, self.requests.len(), tokens));
            }
        }
        peak
    }

    /// Return a total only when both counters are known and their sum fits.
    pub(crate) fn tokens(&self) -> Option<u64> {
        self.input?.checked_add(self.output?)
    }
}

pub(super) struct Replay<'a> {
    pub turns: Vec<TurnRow<'a>>,
    pub session_count: usize,
    pub active: Option<i64>,
    pub intact: bool,
}

/// Identify observations that require explicit turn attribution for complete usage.
fn needs_turn(event: &Event) -> bool {
    matches!(
        event.kind.as_str(),
        "prompt.submitted" | "turn.ended" | "usage.reported"
    )
}

/// Group turns by session and ID and union their measured time intervals.
pub(super) fn replay<'a>(
    events: &'a [Event],
    delivery: &Delivery<'_>,
    private: bool,
) -> Replay<'a> {
    let mut sessions = BTreeMap::new();
    let mut groups = BTreeMap::new();
    let mut intact = true;
    for event in events {
        if event.kind == "session.started" {
            sessions.insert(event.session.as_deref().unwrap_or(""), event.field("agent"));
        }
        if let Some(key) = event.session.as_deref().zip(event.turn.as_deref()) {
            groups.entry(key).or_insert_with(Vec::new).push(event);
        } else if needs_turn(event) {
            intact = false;
        }
    }

    let mut turns = Vec::with_capacity(groups.len());
    let mut intervals = Vec::new();
    for ((session, id), rows) in groups {
        let Some(begin) = rows
            .iter()
            .rev()
            .find(|e| e.kind == "turn.started")
            .copied()
        else {
            intact &= !rows.iter().any(|e| needs_turn(e));
            continue;
        };
        let agent = sessions.get(session).copied().unwrap_or("Unknown");
        let facts = TurnFacts { begin, rows: &rows };
        intact &= facts.has_valid_boundaries();
        let interval = facts.interval();
        intervals.extend(interval);
        turns.push(facts.row((session, id), agent, delivery, interval, private));
    }
    turns.sort_by_key(|turn| turn.at);
    Replay {
        turns,
        session_count: sessions.len(),
        active: active_seconds(intervals),
        intact,
    }
}

struct TurnFacts<'a, 'group> {
    begin: &'a Event,
    rows: &'group [&'a Event],
}

impl<'a> TurnFacts<'a, '_> {
    /// Find the final observation of one kind in this turn.
    fn last(&self, kind: &str) -> Option<&'a Event> {
        self.rows.iter().rev().copied().find(|e| e.kind == kind)
    }

    /// Count observations of one kind in this turn.
    fn count(&self, kind: &str) -> usize {
        self.rows.iter().filter(|e| e.kind == kind).count()
    }

    /// Check whether start and completion evidence can support a full turn total.
    fn has_valid_boundaries(&self) -> bool {
        self.count("turn.started") == 1
            && self.count("turn.ended") == 1
            && self.last("turn.ended").is_some_and(|end| {
                matches!(end.field("status"), "completed" | "failed")
                    && end.time() >= self.begin.time()
            })
    }

    /// Exclude imported or reversed timestamps from measured durations.
    fn interval(&self) -> Option<Interval> {
        let start = self.begin.time();
        let finish = self.last("turn.ended")?.time();
        (self.begin.field("time_basis") != "import" && finish >= start).then_some((start, finish))
    }

    /// Use observed identities and surface mixed or missing model information.
    fn model(&self) -> &'a str {
        let mut names = self
            .rows
            .iter()
            .filter(|e| matches!(e.kind.as_str(), "model.observed" | "usage.reported"))
            .map(|e| e.field("model"))
            .filter(|m| !m.is_empty());
        let Some(first) = names.next() else {
            return "Unknown";
        };
        if names.any(|name| name != first) {
            "Multiple"
        } else {
            first
        }
    }

    /// Assemble one turn with optional usage, patch distance and developer text.
    fn row(
        &self,
        (session, id): (&'a str, &'a str),
        agent: &'a str,
        delivery: &Delivery<'_>,
        interval: Option<Interval>,
        private: bool,
    ) -> TurnRow<'a> {
        let counters = usage::for_turn(self.rows);
        let patch = self.last("checkpoint.recorded");
        let distance = patch.and_then(|p| delivery.distance_from(p));
        TurnRow {
            id,
            session,
            agent,
            at: self.begin.time(),
            status: self
                .last("turn.ended")
                .map_or("incomplete", |e| e.field("status")),
            seconds: interval.map(|(start, end)| (end - start).num_seconds()),
            hop: self
                .rows
                .iter()
                .any(|e| e.kind == "prompt.submitted" && e.actor == "developer"),
            model: self.model(),
            requested: &self.begin.data["requested_model"],
            input: counters.as_ref().map(|u| u.input),
            output: counters.as_ref().map(|u| u.output),
            requests: counters.map(|u| u.requests).unwrap_or_default(),
            snapshots: self.count("checkpoint.recorded"),
            files: patch.and_then(|e| e.data["files"].as_u64()),
            distance,
            unmatched_lines: distance.and_then(|_| patch?.data["unmatched_lines"].as_u64()),
            prompt: self
                .last("prompt.submitted")
                .filter(|_| private)
                .and_then(|e| e.text.as_deref()),
            tools: self.count("tool.ended"),
            edits: self.count("edit.observed"),
            added: patch.and_then(|e| e.data["added"].as_u64()),
            removed: patch.and_then(|e| e.data["removed"].as_u64()),
        }
    }
}

/// Sum the union of measured intervals. An imported turn has no elapsed time.
fn active_seconds(mut intervals: Vec<Interval>) -> Option<i64> {
    intervals.sort_unstable();
    let mut until = intervals.first()?.0;
    let mut elapsed = 0;
    for (start, end) in intervals {
        let from = start.max(until);
        elapsed += (end - from).num_seconds().max(0);
        until = until.max(end);
    }
    Some(elapsed)
}
