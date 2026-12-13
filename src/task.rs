//! The developer selects this file. Agents cannot select a task or add rules.
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub repo: String,
    pub category: String,
    pub started_at: Option<chrono::DateTime<chrono::Utc>>,
    /// A short, reviewed description safe for the coding agent to see.
    pub goal: String,
    /// One matching word or phrase ties the draft to the active task.
    pub topics: Vec<String>,
    #[serde(default)]
    pub criteria: Vec<String>,
    /// Keys identify recorded tests. Only approved descriptions may reach a model.
    #[serde(default)]
    pub checks: BTreeMap<String, String>,
}

impl Task {
    /// Reject ambiguous context and unbounded or multi-line advice before use.
    pub fn validate(&self) -> Result<()> {
        for label in [&self.id, &self.repo, &self.category] {
            ensure!(valid(label, 160), "invalid task ID, repository or category");
        }
        ensure!(valid(&self.goal, 320), "provide a short, single-line goal");
        ensure!(
            (1..=16).contains(&self.topics.len())
                && self
                    .topics
                    .iter()
                    .all(|t| valid(t, 80) && t.chars().any(char::is_alphanumeric)),
            "provide 1–16 meaningful topics"
        );
        ensure!(
            self.criteria.len() <= 16 && self.checks.len() <= 64,
            "too many criteria or checks"
        );
        ensure!(
            self.checks.keys().all(|k| valid(k, 160)),
            "invalid check ID"
        );
        for text in self.criteria.iter().chain(self.checks.values()) {
            ensure!(
                valid(text, 320),
                "each suggestion must fit on one line within 320 bytes"
            );
        }
        Ok(())
    }
}

/// Keep each field meaningful and safe to display in a terminal.
pub(crate) fn valid(text: &str, max: usize) -> bool {
    !text.is_empty()
        && text.trim() == text
        && text.len() <= max
        && !text.chars().any(char::is_control)
}
