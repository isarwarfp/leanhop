//! Task creation, acceptance checks and requirement revisions.
use super::stdin_text;
use anyhow::{ensure, Context, Result};
use leanhop::{integrations, Event, Store};
use serde_json::json;

pub(super) fn record(db: &mut Store, events: &[Event]) -> Result<()> {
    eprintln!("{} events stored", db.append(events)?);
    Ok(())
}

pub(super) fn start_event(history: &[Event]) -> Result<&Event> {
    history
        .iter()
        .find(|e| e.kind == "task.started")
        .context("task not found")
}

#[derive(clap::Args)]
pub(super) struct Start {
    task: String,
    #[arg(long)]
    repo: String,
    #[arg(long)]
    category: String,
    #[arg(long)]
    brief: Option<String>,
    #[arg(long)]
    private: bool,
    #[arg(long)]
    compare: bool,
}

impl Start {
    pub(super) fn execute(self, db: &mut Store) -> Result<()> {
        ensure!(!db.has_events(&self.task)?, "task already exists");
        let base = if self.compare {
            let (head, clean) = integrations::baseline()?;
            ensure!(clean, "comparison requires a clean checkout");
            ensure!(std::env::var("LEANHOP_KEY").is_ok(), "set LEANHOP_KEY");
            Some(head)
        } else {
            None
        };
        let text = self.private.then(stdin_text).transpose()?;
        let start = Event::new(
            &self.task,
            "task.started",
            json!({
                "repo": self.repo,
                "category": self.category,
                "brief": self.brief,
                "base": base,
                "clean": base.is_some(),
                "compare": self.compare,
                "private": self.private
            }),
        );
        let requirement = Event::new(
            &self.task,
            "requirement.recorded",
            json!({
                "revision": 1, "reason": "initial"
            }),
        )
        .user(text);
        record(db, &[start, requirement])
    }
}

#[derive(clap::Args)]
pub(super) struct Check {
    task: String,
    name: String,
    #[arg(value_parser = ["pass", "fail", "unknown"])]
    result: String,
}

impl Check {
    pub(super) fn execute(self, db: &mut Store) -> Result<()> {
        let history = db.load(Some(&self.task), false)?;
        start_event(&history)?;
        let target = history
            .iter()
            .rev()
            .find(|e| e.kind == "turn.started")
            .and_then(|e| e.turn.as_ref());
        let check = Event::new(
            &self.task,
            "check.finished",
            json!({
                "name": self.name,
                "result": self.result,
                "target": target,
                "evidence": "developer"
            }),
        )
        .user(None);
        record(db, &[check])
    }
}

#[derive(clap::Args)]
pub(super) struct Note {
    task: String,
    #[arg(value_parser = ["correction", "scope_change", "clarification"])]
    kind: String,
    #[arg(long)]
    evidence: Option<String>,
}

impl Note {
    pub(super) fn execute(self, db: &mut Store) -> Result<()> {
        let history = db.load(Some(&self.task), false)?;
        let start = start_event(&history)?;
        let text = (start.data["private"] == true)
            .then(stdin_text)
            .transpose()?;
        let mut note = if self.kind == "correction" {
            Event::new(
                &self.task,
                "intervention.recorded",
                json!({"classification":self.kind}),
            )
        } else {
            let previous = history
                .iter()
                .filter(|e| e.kind == "requirement.recorded")
                .count();
            Event::new(
                &self.task,
                "requirement.recorded",
                json!({
                    "revision": previous + 1,
                    "previous": previous,
                    "reason": self.kind
                }),
            )
        };
        if let Some(id) = self.evidence {
            ensure!(
                history.iter().any(|e| e.id == id),
                "unknown evidence ID in this task"
            );
            note.refs.push(id);
        }
        record(db, &[note.user(text)])
    }
}
