//! Portable, human-reviewed engineering notes. Never load arbitrary conversations
//! or files referenced in a note. Evidence-backed test recoveries are separate.
use crate::{
    matching::{mentions, words},
    task::valid,
    Task,
};
use anyhow::{ensure, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lesson {
    pub repo: String,
    pub category: String,
    /// Local citation. This is a developer assertion, not a verified approval.
    pub reference: String,
    pub topics: Vec<String>,
    /// A short, reviewed practice or reference to an implementation.
    pub lesson: String,
}

impl Lesson {
    /// Require both project boundaries and a phrase in the actual task goal.
    pub(crate) fn applies(&self, task: &Task) -> Result<bool> {
        ensure!(
            valid(&self.repo, 160)
                && valid(&self.category, 160)
                && valid(&self.reference, 160)
                && valid(&self.lesson, 320)
                && (1..=16).contains(&self.topics.len())
                && self
                    .topics
                    .iter()
                    .all(|t| valid(t, 80) && t.chars().any(char::is_alphanumeric)),
            "invalid project memory entry"
        );
        let goal = words(&task.goal);
        Ok(self.repo == task.repo
            && self.category == task.category
            && self.topics.iter().any(|topic| mentions(&goal, topic)))
    }
}
