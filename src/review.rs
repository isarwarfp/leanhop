//! Separate what the developer can inspect from what an agent may receive.
use crate::{Advice, Task};
use anyhow::Result;
use serde::Serialize;
use sha2::{Digest, Sha256};

/// A local review. Only an explicit match can release the optional text to an agent.
#[derive(Debug, Serialize)]
pub struct Preview {
    pub proposed_context: String,
    pub bytes: usize,
    pub reason: &'static str,
    pub suggestions: Vec<Advice>,
    pub review_id: Option<String>,
    #[serde(skip)]
    scope: Option<[u8; 32]>,
}

impl Preview {
    /// Suppressed decisions cannot be approved, even with an empty identifier.
    pub(crate) fn silent(reason: &'static str) -> Self {
        Self {
            proposed_context: String::new(),
            bytes: 0,
            reason,
            suggestions: Vec::new(),
            review_id: None,
            scope: None,
        }
    }

    /// Bind the task, selected evidence and budget without storing or printing the original draft.
    pub(crate) fn bind(mut self, task: &Task, prompt: &str, budget: usize) -> Result<Self> {
        if !self.proposed_context.is_empty() {
            let input = serde_json::to_vec(&(task, &self.suggestions, budget))?;
            let scope = Sha256::digest(input).into();
            self.scope = Some(scope);
            self.review_id = Some(self.fingerprint(prompt, scope));
        }
        Ok(self)
    }

    /// Length-prefix the exact draft to distinguish every possible draft/context split.
    fn fingerprint(&self, prompt: &str, scope: [u8; 32]) -> String {
        let mut hash = Sha256::new();
        hash.update(b"leanhop/review/v1");
        hash.update(scope);
        hash.update((prompt.len() as u64).to_be_bytes());
        hash.update(prompt.as_bytes());
        hash.update(self.proposed_context.as_bytes());
        use std::fmt::Write;
        let mut id = String::with_capacity(64);
        for b in hash.finalize() {
            write!(id, "{b:02x}").expect("writing to a String");
        }
        id
    }

    /// Return zero bytes unless the operator approved this exact input and output.
    pub fn approved_context(&self, prompt: &str, approval: Option<&str>) -> &str {
        match (self.scope, approval) {
            (Some(scope), Some(id)) if self.fingerprint(prompt, scope) == id => {
                &self.proposed_context
            }
            _ => "",
        }
    }

    /// Preserve every original byte on silence, missing approval or a stale review.
    pub fn render(&self, prompt: &str, approval: Option<&str>) -> String {
        let extra = self.approved_context(prompt, approval);
        if extra.is_empty() {
            return prompt.to_owned();
        }
        format!("{prompt}\n\n{extra}")
    }
}
