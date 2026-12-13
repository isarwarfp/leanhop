//! Project past outcomes into a small set of facts. No language model is involved.
#[cfg(feature = "postgres")]
pub(crate) mod database;
mod outcome;

use crate::{event::Event, Task};
use anyhow::{ensure, Context, Result};
use chrono::{DateTime, Utc};
use outcome::recovery;
pub use outcome::Recovery;
use std::{
    collections::BTreeMap,
    io::{BufRead, Read},
};

#[derive(Default)]
pub struct History {
    rows: BTreeMap<String, Vec<Event>>,
}

#[derive(Default)]
pub(crate) struct Facts {
    pub closed: bool,
    pub checks: BTreeMap<String, Check>,
}

#[derive(Default)]
pub(crate) struct Check {
    pub latest: Option<String>,
    pub prior: Vec<Recovery>,
    pub declined: bool,
}

impl History {
    /// Read a bounded export. Skip activity that cannot influence a suggestion.
    pub fn from_jsonl(mut input: impl BufRead) -> Result<Self> {
        let mut history = Self::default();
        let mut line = Vec::new();
        let mut count = 0;
        let mut bytes = 0;
        loop {
            line.clear();
            let n = input
                .by_ref()
                .take(4_000_001)
                .read_until(b'\n', &mut line)?;
            if n == 0 {
                break;
            }
            bytes += n;
            count += 1;
            ensure!(
                n <= 4_000_000 && bytes <= 64 * 1024 * 1024,
                "history too large, select a smaller export"
            );
            if line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let event: Event = serde_json::from_slice(&line)
                .map_err(|_| anyhow::anyhow!("invalid event at line {count}"))?;
            history.push(event)?;
        }
        Ok(history)
    }

    /// Keep decision evidence, never prompt, patch, token or response events.
    fn push(&mut self, event: Event) -> Result<()> {
        event.validate()?;
        if matches!(
            event.kind.as_str(),
            "task.started"
                | "task.classified"
                | "pr.merged"
                | "review.recorded"
                | "check.finished"
                | "suggestion.decided"
                | "suggestion.applied"
        ) {
            self.rows.entry(event.task.clone()).or_default().push(event);
        }
        Ok(())
    }

    /// Pin the current task before consulting same-project, same-category history.
    pub(crate) fn facts(mut self, task: &Task) -> Result<Facts> {
        let mut facts = Facts::default();
        let now = Utc::now();
        let mut cutoff = task.started_at.unwrap_or(now);
        if let Some(mut rows) = self.rows.remove(&task.id) {
            let at = prepare(&mut rows, task)?
                .context("active task has no matching project and category")?;
            cutoff = cutoff.min(at);
            for event in rows {
                match event.kind.as_str() {
                    "pr.merged" => facts.closed = true,
                    "check.finished" => {
                        let check = facts
                            .checks
                            .entry(event.field("name").to_owned())
                            .or_default();
                        check.latest = Some(event.field("result").to_owned());
                    }
                    "suggestion.applied" | "suggestion.decided" => {
                        let check = facts
                            .checks
                            .entry(event.field("suggestion").to_owned())
                            .or_default();
                        check.declined = matches!(event.field("decision"), "declined" | "applied");
                    }
                    _ => {}
                }
            }
        }
        for (_, mut rows) in self.rows {
            if rows
                .iter()
                .any(|e| e.time() >= cutoff || e.received >= cutoff)
                || prepare(&mut rows, task)?.is_none()
            {
                continue;
            }
            for name in task.checks.keys() {
                if let Some(evidence) = recovery(&rows, name) {
                    facts
                        .checks
                        .entry(name.clone())
                        .or_default()
                        .prior
                        .push(evidence);
                }
            }
        }
        Ok(facts)
    }
}

/// Require a unique matching baseline and stable classification. Collapse exact retries.
fn prepare(rows: &mut Vec<Event>, task: &Task) -> Result<Option<DateTime<Utc>>> {
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    rows.dedup();
    ensure!(
        !rows.windows(2).any(|p| p[0].id == p[1].id),
        "conflicting event identity"
    );
    rows.sort_by_key(|e| (e.time(), e.received));
    let mut starts = rows.iter().filter(|e| e.kind == "task.started");
    let Some(start) = starts.next() else {
        return Ok(None);
    };
    let category = start.data["category"]
        .as_str()
        .or_else(|| start.data["classification"]["category"].as_str());
    if starts.next().is_some()
        || start.field("repo") != task.repo
        || category != Some(&task.category)
        || rows
            .iter()
            .any(|e| e.kind == "task.classified" && e.field("category") != task.category)
    {
        return Ok(None);
    }
    Ok(Some(start.time()))
}
