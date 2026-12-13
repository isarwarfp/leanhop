//! Match a review against the merged head and compare only compatible checkpoints.
use crate::Event;
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) struct Delivery<'a> {
    pub approved: Option<bool>,
    pub reviews: usize,
    base: &'a str,
    checkpoint: Option<&'a Event>,
    accepted: Option<&'a str>,
}

impl<'a> Delivery<'a> {
    /// Resolve approvals for the merged head and select a comparable landed checkpoint.
    pub fn from_events(events: &'a [Event], start: &'a Event, merge: Option<&Event>) -> Self {
        let mut reviews = BTreeMap::new();
        for e in events.iter().filter(|e| e.kind == "review.recorded") {
            let key = (e.data["pr"].as_u64(), e.field("review"));
            // A dismissal can arrive late with the original submission time.
            if reviews
                .get(&key)
                .is_none_or(|old: &&Event| old.received <= e.received)
            {
                reviews.insert(key, e);
            }
        }
        let approved = merge.map(|m| {
            reviews.values().any(|e| {
                m.data["pr"].as_u64().is_some_and(|p| p > 0)
                    && !e.field("review").is_empty()
                    && e.field("state") == "APPROVED"
                    && !e.field("commit").is_empty()
                    && e.field("commit") == m.field("head")
                    && e.data["pr"] == m.data["pr"]
            })
        });
        let delivery = merge
            .filter(|m| !m.field("result").is_empty() && start.data["clean"] == true)
            .and_then(|m| {
                events.iter().find(|e| {
                    e.kind == "checkpoint.recorded"
                        && e.field("revision") == m.field("result")
                        && e.data["complete"] == true
                })
            });
        Self {
            approved,
            reviews: reviews.len(),
            base: start.field("base"),
            checkpoint: delivery,
            accepted: events
                .iter()
                .rev()
                .find(|e| {
                    e.kind == "delivery.recorded"
                        && !e.field("commit").is_empty()
                        && merge.is_none()
                })
                .map(|e| e.field("commit")),
        }
    }

    /// Measure the difference only if both patches use the same starting revision.
    pub fn distance_from(&self, patch: &Event) -> Option<f64> {
        if let Some(id) = self.accepted {
            return (patch.data["complete"] == true
                && patch.field("target") == id
                && !self.base.is_empty()
                && patch.field("base") == self.base)
                .then(|| {
                    patch.data["distance_ppm"]
                        .as_u64()
                        .filter(|v| *v <= 1_000_000)
                        .map(|v| v as f64 / 1_000_000.0)
                })
                .flatten();
        }
        let target = self.checkpoint?;
        if patch.data["complete"] != true
            || patch.data["key_ref"] != target.data["key_ref"]
            || self.base.is_empty()
            || patch.field("base") != self.base
            || target.field("base") != self.base
        {
            return None;
        }
        if patch.field("target") == target.field("revision") && !target.field("revision").is_empty()
        {
            return patch.data["distance_ppm"]
                .as_u64()
                .filter(|v| *v <= 1_000_000)
                .map(|v| v as f64 / 1_000_000.);
        }
        distance(&patch.data["keys"], &target.data["keys"])
    }
}

/// Multiset Jaccard distance. Repeated changed lines contribute independently.
pub fn distance(a: &Value, b: &Value) -> Option<f64> {
    overlap(a, b).map(|(score, _)| score)
}

/// Count additions and deletions in the earlier patch absent from the delivery.
pub(crate) fn overlap(a: &Value, b: &Value) -> Option<(f64, usize)> {
    let a = a.as_array()?;
    let b = b.as_array()?;
    let mut counts = BTreeMap::<&str, usize>::new();
    for v in b {
        *counts.entry(v.as_str()?).or_default() += 1;
    }
    let mut shared = 0;
    for v in a {
        let c = counts.entry(v.as_str()?).or_default();
        if *c > 0 {
            *c -= 1;
            shared += 1
        }
    }
    let union = a.len() + b.len() - shared;
    (union > 0).then(|| (1.0 - shared as f64 / union as f64, a.len() - shared))
}
