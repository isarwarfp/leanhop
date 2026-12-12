//! Keep external issue and review evidence attached to the original task.
use super::tasks::{record, start_event};
use anyhow::{ensure, Context, Result};
use leanhop::{integrations, Event, Store};
use serde_json::json;

#[derive(clap::Args)]
pub(super) struct Pr {
    task: String,
    repo: String,
    number: u64,
}

impl Pr {
    pub(super) fn execute(self, db: &mut Store) -> Result<()> {
        let previous = db.load(Some(&self.task), false)?;
        let start = start_event(&previous)?;
        let mut links = previous.iter().filter(|e| e.kind == "pr.linked");
        ensure!(
            links.all(|e| e.field("repo") == self.repo && e.data["pr"] == self.number),
            "task already linked to a different PR"
        );
        let mut refresh = integrations::pull(start, &self.repo, self.number)?;
        for event in &mut refresh {
            event.normalize()?;
        }
        refresh.retain(|e| changed(&previous, e));
        record(db, &refresh)
    }
}

/// A refresh may replace a review decision for an existing revision.
fn changed(history: &[Event], next: &Event) -> bool {
    let latest = history.iter().rev().find(|old| {
        old.source == next.source
            && old.kind == next.kind
            && old.data["review"] == next.data["review"]
            && old.data["revision"] == next.data["revision"]
    });
    latest.is_none_or(|old| old.data != next.data)
}

#[derive(clap::Args)]
pub(super) struct Jira {
    task: String,
    site: String,
    key: String,
    #[arg(long)]
    field: Option<String>,
}

impl Jira {
    pub(super) fn execute(self, db: &mut Store) -> Result<()> {
        let start = db.task_start(&self.task)?;
        ensure!(
            start.data["private"] == true,
            "Jira requires a private task"
        );
        let history = db.load(Some(&self.task), true)?;
        let previous = history
            .iter()
            .rev()
            .find(|e| e.kind == "requirement.recorded")
            .context("missing initial requirement")?;
        let text = integrations::jira(&self.site, &self.key, self.field.as_deref())?;
        if previous.text.as_ref() == Some(&text) {
            return Ok(());
        }
        let revision = previous.data["revision"].as_u64().unwrap_or(1);
        let mut link = Event::new(&self.task, "issue.linked", json!({}));
        link.source = "jira".into();
        link.text = Some(format!("{}/{}", self.site, self.key));
        let mut next = Event::new(
            &self.task,
            "requirement.recorded",
            json!({
                "revision": revision + 1,
                "previous": revision,
                "reason": "jira"
            }),
        );
        next.source = "jira".into();
        next.text = Some(text);
        next.refs.push(link.id.clone());
        record(db, &[link, next])
    }
}
