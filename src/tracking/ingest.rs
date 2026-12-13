//! One message per editor boundary. Counters are provider-reported per-turn deltas.
use super::{git, Privacy, Run};
use crate::Event;
use anyhow::{ensure, Result};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(tag = "event", rename_all = "snake_case", deny_unknown_fields)]
pub enum Observation {
    /// Recover a historical Git checkpoint when no prompt or token record survived.
    Revision {
        commit: String,
        external_ref: Option<String>,
    },
    Prompt {
        text: String,
        classification: Option<String>,
    },
    Checkpoint {
        commit: Option<String>,
        external_ref: Option<String>,
    },
    End {
        response: Option<String>,
        model: Option<String>,
        input: Option<u64>,
        output: Option<u64>,
        cache_read: Option<u64>,
        cache_write: Option<u64>,
        semantics: Option<String>,
        #[serde(default)]
        failed: bool,
        commit: Option<String>,
        external_ref: Option<String>,
    },
    Check {
        name: String,
        passed: bool,
    },
    Accept {
        commit: String,
    },
    Gap,
}

impl Run {
    /// Close the active turn before recording an outcome or beginning another.
    pub fn active(&self) -> bool {
        self.state.open
    }

    /// Apply one authenticated journal update. Reject malformed input before committing it.
    pub fn record(&mut self, obs: Observation) -> Result<()> {
        ensure!(!self.state.accepted, "task already accepted");
        let previous = (self.state.turn, self.state.open, self.state.events.len());
        let res = self.apply(obs).and_then(|_| self.save());
        if res.is_err() {
            self.state.events.truncate(previous.2);
            self.state.turn = previous.0;
            self.state.open = previous.1;
            self.state.accepted = false;
            for e in &mut self.state.events {
                if e.kind == "checkpoint.recorded" {
                    if let Some(d) = e.data.as_object_mut() {
                        d.remove("target");
                        d.remove("distance_ppm");
                        d.remove("unmatched_lines");
                    }
                }
            }
        }
        res
    }

    /// Observe intermediate edits without labeling them agent work or inventing a prompt.
    pub fn poll(&mut self) -> Result<()> {
        if !self.active() || self.state.privacy == Privacy::Metadata {
            return Ok(());
        }
        let d = self.checkpoint(None, None)?;
        if self
            .events()
            .iter()
            .rev()
            .take_while(|e| e.kind != "turn.started")
            .find(|e| e.kind == "checkpoint.recorded")
            .is_some_and(|e| e.data["stamp"] == d["stamp"])
        {
            return Ok(());
        }
        self.push("checkpoint.recorded", d, None)?;
        if let Err(e) = self.save() {
            self.state.events.pop();
            return Err(e);
        }
        Ok(())
    }

    /// Attach identities, store optional private bytes and validate the metadata allowlist.
    fn push(&mut self, kind: &str, data: Value, content: Option<&str>) -> Result<()> {
        let mut event = Event::new(&self.state.task, kind, data);
        event.session = Some(self.state.session.clone());
        if self.active() {
            event.turn = Some(format!("t{}", self.state.turn));
        }
        if kind == "prompt.submitted" {
            event.actor = "developer".into();
        }
        if self.state.privacy == Privacy::Full {
            if let Some(text) = content {
                event.data["artifact"] = json!(self.vault.put(text.as_bytes())?);
            }
        }
        event.normalize()?;
        self.state.events.push(event);
        Ok(())
    }

    /// Preserve the user's explicit classification. External references never authorize a read.
    fn apply(&mut self, obs: Observation) -> Result<()> {
        use Observation::*;
        match obs {
            Revision {
                commit,
                external_ref,
            } => {
                ensure!(
                    !self.active() && self.events()[0].field("time_basis") == "import",
                    "revision-only replay requires --base and a closed turn"
                );
                let patch = self.checkpoint(Some(&commit), external_ref.as_deref())?;
                self.state.turn += 1;
                self.state.open = true;
                self.push("turn.started", json!({"time_basis":"import"}), None)?;
                self.push("checkpoint.recorded", patch, None)?;
                self.push("capture.gap", json!({"reason":"revision_only"}), None)?;
                self.push("turn.ended", json!({"status":"snapshot"}), None)?;
                self.state.open = false;
            }
            Prompt {
                text,
                classification,
            } => {
                ensure!(
                    !self.active() && !text.trim().is_empty(),
                    "expected a new prompt"
                );
                ensure!(
                    matches!(
                        classification.as_deref(),
                        None | Some("correction" | "scope_change" | "follow_up")
                    ),
                    "invalid classification"
                );
                self.state.turn += 1;
                self.state.open = true;
                self.push(
                    "prompt.submitted",
                    json!({"origin":"developer","classification":classification}),
                    Some(&text),
                )?;
                self.push(
                    "turn.started",
                    json!({"time_basis":self.events()[0].data["time_basis"]}),
                    None,
                )?;
            }
            Checkpoint {
                commit,
                external_ref,
            } => {
                ensure!(self.active(), "no active turn");
                let patch = self.checkpoint(commit.as_deref(), external_ref.as_deref())?;
                self.push("checkpoint.recorded", patch, None)?;
            }
            End {
                response,
                model,
                input,
                output,
                cache_read,
                cache_write,
                semantics,
                failed,
                commit,
                external_ref,
            } => {
                ensure!(self.active(), "no active turn");
                let patch = self.checkpoint(commit.as_deref(), external_ref.as_deref())?;
                self.push("checkpoint.recorded", patch, None)?;
                if let Some(name) = model {
                    self.push("model.observed", json!({"model":name}), None)?;
                }
                if input.is_some() || output.is_some() {
                    let semantics = semantics.as_deref().unwrap_or("inclusive_io");
                    ensure!(
                        matches!(semantics, "inclusive_io" | "disjoint_cache"),
                        "unknown token semantics"
                    );
                    self.push("usage.reported",json!({"input":input,"output":output,"basis":"delta","semantics":semantics,"cache_read":cache_read,"cache_write":cache_write,"scope":"turn","scope_id":format!("t{}",self.state.turn)}),None)?;
                }
                if let Some(text) = response {
                    self.push("response.recorded", json!({}), Some(&text))?;
                }
                self.push(
                    "turn.ended",
                    json!({"status":if failed{"failed"}else{"completed"}}),
                    None,
                )?;
                self.state.open = false;
            }
            Check { name, passed } => self.push(
                "check.finished",
                json!({"name":name,"result":if passed{"pass"}else{"fail"}}),
                None,
            )?,
            Gap => self.push("capture.gap", json!({"reason":"missing_observation"}), None)?,
            Accept { commit } => {
                ensure!(
                    !self.active() && self.state.turn > 0 && self.state.base != commit,
                    "finish the turn and choose a changed commit"
                );
                git::verify(&self.state.root, &self.state.base, &commit)?;
                let target = self.checkpoint(Some(&commit), None)?;
                self.compare_to(&target)?;
                self.push("checkpoint.recorded", target, None)?;
                self.push("delivery.recorded", json!({"commit":commit}), None)?;
                self.state.accepted = true;
            }
        }
        Ok(())
    }
}
