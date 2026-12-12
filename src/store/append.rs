//! Append a batch atomically. Task locks serialize retries, inserts and deletion.
use super::{
    crypto::{open, seal},
    Store,
};
use crate::{event::unique, Event};
use anyhow::{ensure, Context, Result};
use postgres::{Statement, Transaction};
use serde_json::Value;
use std::collections::BTreeSet;

impl Store {
    pub fn append(&mut self, events: &[Event]) -> Result<usize> {
        self.write(events, None)
    }

    pub(super) fn write(
        &mut self,
        events: &[Event],
        receipt: Option<(&str, &str)>,
    ) -> Result<usize> {
        let mut batch = unique(events)?;
        let mut tx = self.0.transaction()?;
        lock_tasks(&mut tx, &batch)?;
        if let Some((id, digest)) = receipt {
            let first = batch.first().context("missing events")?;
            if !claim_capture(&mut tx, &first.task, id, digest)? {
                return Ok(0);
            }
        }
        check_private_keys(&mut tx, &batch)?;

        let insert = tx.prepare(include_str!("../../queries/append_event.sql"))?;
        let mut count = 0;
        for event in &mut batch {
            event.normalize()?;
            count += insert_event(&mut tx, &insert, event)?;
        }
        tx.commit()?;
        Ok(count)
    }
}

fn lock_tasks(tx: &mut Transaction<'_>, batch: &[Event]) -> Result<()> {
    // All writers acquire task locks in the same order.
    let tasks = batch.iter().map(|e| &e.task).collect::<BTreeSet<_>>();
    for task in tasks {
        tx.query_one("SELECT pg_advisory_xact_lock(hashtext($1))", &[task])?;
        ensure!(
            tx.query_opt("SELECT task FROM leanhop_deleted WHERE task=$1", &[task])?
                .is_none(),
            "deleted task ID cannot be replayed"
        );
    }
    Ok(())
}

/// Returns false for an exact retry. Conflicting evidence aborts the transaction.
fn claim_capture(tx: &mut Transaction<'_>, task: &str, id: &str, digest: &str) -> Result<bool> {
    if let Some(existing) = tx.query_opt(
        "SELECT fingerprint FROM leanhop_captures WHERE task=$1 AND capture_id=$2",
        &[&task, &id],
    )? {
        ensure!(
            existing.get::<_, String>(0) == digest,
            "capture ID already used for different evidence"
        );
        return Ok(false);
    }
    tx.execute(
        "INSERT INTO leanhop_captures(task,capture_id,fingerprint) VALUES ($1,$2,$3)",
        &[&task, &id, &digest],
    )?;
    Ok(true)
}

// Mixed-key histories would be unreadable even with the original key.
fn check_private_keys(tx: &mut Transaction<'_>, batch: &[Event]) -> Result<()> {
    let tasks = batch
        .iter()
        .filter(|e| e.text.is_some())
        .map(|e| &e.task)
        .collect::<BTreeSet<_>>();
    for task in tasks {
        if let Some(row) = tx.query_opt(
            "SELECT event_id, sealed FROM leanhop_events
             WHERE task = $1 AND sealed IS NOT NULL
             ORDER BY ordinal LIMIT 1",
            &[task],
        )? {
            let id: &str = row.get(0);
            open(row.get(1), &format!("{task}\n{id}"))?;
        }
    }
    Ok(())
}

fn insert_event(tx: &mut Transaction<'_>, insert: &Statement, event: &Event) -> Result<usize> {
    let value = serde_json::to_value(event)?;
    let aad = format!("{}\n{}", event.task, event.id);
    let sealed = event.text.as_ref().map(|s| seal(s, &aad)).transpose()?;
    let stored = tx.execute(
        insert,
        &[
            &event.task,
            &event.id,
            &event.source,
            &event.stream,
            &(event.seq as i64),
            &value,
            &sealed,
        ],
    )?;
    if stored == 0 {
        let row = tx
            .query_opt(
                "SELECT record, sealed FROM leanhop_events WHERE task=$1 AND event_id=$2",
                &[&event.task, &event.id],
            )?
            .context("conflicting source position, task start or requirement revision")?;
        ensure!(row.get::<_, Value>(0) == value, "conflicting event id");
        let bytes: Option<&[u8]> = row.get(1);
        ensure!(
            bytes.map(|b| open(b, &aad)).transpose()? == event.text,
            "conflicting private content"
        );
    }
    Ok(stored as usize)
}
