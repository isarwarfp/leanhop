//! Translate editor lifecycle events without interpreting agent-provided file paths.
use super::{Observation, Run};
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::path::Path;

impl Run {
    /// Bind one Claude session to the pinned checkout. Do not follow transcript_path.
    pub fn claude_hook(&mut self, hook: Value) -> Result<()> {
        let cwd = hook["cwd"].as_str().context("missing working directory")?;
        ensure!(
            Path::new(cwd).canonicalize()? == self.state.root,
            "different checkout"
        );
        let session = hook["session_id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .context("missing session")?;
        let key = self.vault.id(session.as_bytes());
        if let Some(current) = &self.state.client {
            ensure!(key == *current, "different session");
        }
        let kind = hook["hook_event_name"].as_str().unwrap_or("");
        let observation = match kind {
            "UserPromptSubmit" => {
                let text = hook["prompt"]
                    .as_str()
                    .context("missing prompt")?
                    .to_owned();
                ensure!(!self.active(), "prior turn still active");
                self.state.client = Some(key);
                Observation::Prompt {
                    text,
                    classification: None,
                }
            }
            "PostToolUse" if self.state.client.is_some() => Observation::Checkpoint {
                commit: None,
                external_ref: None,
            },
            "Stop" | "StopFailure" if self.state.client.is_some() => Observation::End {
                failed: kind == "StopFailure",
                response: hook["last_assistant_message"].as_str().map(String::from),
                input: None,
                output: None,
                model: None,
                cache_read: None,
                cache_write: None,
                semantics: None,
                commit: None,
                external_ref: None,
            },
            _ => return Ok(()),
        };
        self.record(observation)
    }
}
