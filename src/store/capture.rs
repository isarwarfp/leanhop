//! Retrying one captured invocation must not count the same evidence twice.
use super::Store;
use crate::{event::label, Event};
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};

impl Store {
    /// Store one metadata-only agent log with a caller-provided invocation ID.
    /// A retry with the same normalized evidence returns zero. Conflicting
    /// observations for that ID fail without changing the existing history.
    pub fn append_capture(&mut self, events: &[Event], id: &str) -> Result<usize> {
        ensure!(label(id), "invalid capture ID");
        let fingerprint = fingerprint(events)?;
        self.write(events, Some((id, &fingerprint)))
    }
}

fn fingerprint(events: &[Event]) -> Result<String> {
    let first = events.first().context("missing events")?;
    ensure!(
        events
            .iter()
            .all(|e| e.task == first.task && e.text.is_none()),
        "expected one metadata-only task"
    );
    let turn = events
        .iter()
        .find(|e| e.kind == "turn.started")
        .and_then(|e| e.turn.as_ref())
        .context("missing turn")?;
    ensure!(
        events.iter().filter(|e| e.kind == "turn.started").count() == 1
            && events
                .iter()
                .all(|e| e.turn.as_ref().is_none_or(|t| t == turn)),
        "expected one turn"
    );
    let mut hash = Sha256::new();
    // Ignore local timestamps, random IDs and checkout changes on retry.
    for mut e in events.iter().filter(|e| e.source != "cli").cloned() {
        e.normalize()?;
        if e.kind == "usage.reported" && e.field("scope_id") == turn {
            e.data["scope_id"] = Value::Null;
        }
        let session = e.session.as_ref().filter(|s| *s != turn);
        hash.update(serde_json::to_vec(&(
            &e.source, session, &e.kind, &e.actor, &e.data,
        ))?);
    }
    Ok(crate::hex(&hash.finalize()))
}
