//! Bridge editor hooks and wrappers to the same durable journal.
use anyhow::{ensure, Context, Result};
use clap::Args;
use leanhop::tracking::{Observation, Privacy, Run};
use serde_json::json;
use std::{
    fs::File,
    io::{self, BufRead, Read, Write},
    path::PathBuf,
    sync::mpsc,
    time::Duration,
};

#[derive(Args)]
pub(super) struct Record {
    /// New directory outside Git for this task, or a previous vault to resume.
    #[arg(long)]
    vault: PathBuf,
    /// Read one Claude Code lifecycle event from stdin. Never send text back to the agent.
    #[arg(long,conflicts_with_all=["task","watch_ms","model"])]
    claude_hook: bool,
    /// Initialize from this task and the clean current repository before the first edit.
    #[arg(long)]
    task: Option<PathBuf>,
    /// Choose metadata, encrypted changes, or full encrypted text at initialization.
    #[arg(long, requires = "task")]
    privacy: Option<Privacy>,
    /// Replay recorded Git checkpoints from this full ancestor SHA without measuring import time.
    #[arg(long, requires = "task", conflicts_with = "watch_ms")]
    base: Option<String>,
    /// Client name from the editor bridge.
    #[arg(long, requires = "task")]
    agent: Option<String>,
    /// While stdin stays open, sample uncommitted changes between messages.
    #[arg(long,value_parser=clap::value_parser!(u64).range(250..=60000))]
    watch_ms: Option<u64>,
    /// Explicitly run the selected model after acceptance, outside the coding turn.
    #[arg(long)]
    model: Option<String>,
    #[cfg(feature = "postgres")]
    /// Index the completed task in local PostgreSQL on acceptance.
    #[arg(long)]
    postgres: bool,
}

/// Parse a bounded line without printing any prompt, response or invalid JSON.
fn next(reader: &mut impl BufRead) -> Result<Option<Observation>> {
    let mut line = Vec::new();
    let n = reader
        .by_ref()
        .take(32 * 1024 * 1024 + 1)
        .read_until(b'\n', &mut line)?;
    if n == 0 {
        return Ok(None);
    }
    ensure!(n <= 32 * 1024 * 1024, "observation exceeds 32 MiB");
    Ok(Some(serde_json::from_slice(&line).map_err(|_| {
        anyhow::anyhow!("invalid observation, see docs/TRACKING.md")
    })?))
}

/// A loopback model is the default when the operator explicitly names a model.
pub(super) fn endpoint() -> String {
    std::env::var("LEANHOP_MODEL_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:11434/v1/chat/completions".into())
}

impl Record {
    /// Handle short-lived callbacks and a continuous JSONL stream with backpressure.
    pub fn execute(self) -> Result<()> {
        if self.claude_hook {
            let result = (|| -> Result<()> {
                let data = super::bounded(io::stdin().lock(), 32 * 1024 * 1024)?;
                Run::load(&self.vault)?.claude_hook(serde_json::from_slice(&data)?)
            })();
            if result.is_err() {
                eprintln!("LeanHop missed an observation. Check the vault and session.");
            }
            println!("{{}}");
            return Ok(());
        }
        let mut run = if let Some(path) = self.task {
            let task = serde_json::from_slice(&super::bounded(File::open(path)?, 65536)?)
                .map_err(|_| anyhow::anyhow!("invalid task file"))?;
            Run::start(
                &std::env::current_dir()?,
                &self.vault,
                task,
                self.privacy.unwrap_or(Privacy::Metadata),
                self.agent.as_deref().unwrap_or("Unknown"),
                self.base.as_deref(),
            )?
        } else {
            Run::load(&self.vault)?
        };
        let (send, recv) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut reader = io::stdin().lock();
            loop {
                let item = next(&mut reader);
                let done = !matches!(item, Ok(Some(_)));
                if send.send(item).is_err() || done {
                    break;
                }
            }
        });
        loop {
            let message =
                match recv.recv_timeout(Duration::from_millis(self.watch_ms.unwrap_or(60000))) {
                    Ok(v) => v?,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if self.watch_ms.is_some() {
                            run.poll()?;
                        }
                        continue;
                    }
                    Err(_) => anyhow::bail!("editor stream interrupted"),
                };
            let Some(obs) = message else { break };
            let accepted = matches!(obs, Observation::Accept { .. });
            run.record(obs)?;
            println!(
                "{}",
                json!({"saved":true,"events":run.events().len(),"accepted":accepted})
            );
            io::stdout().flush()?;
            if accepted {
                run.optimize(None, &endpoint(), false)?;
                if self.model.is_some() {
                    run.optimize(self.model.as_deref(), &endpoint(), false)?;
                }
                #[cfg(feature = "postgres")]
                if self.postgres {
                    run.sync()?;
                }
                break;
            }
        }
        Ok(())
    }
}

#[derive(Args)]
pub(super) struct Inspect {
    #[arg(long)]
    vault: PathBuf,
    /// Decrypt one specific artifact to stdout. Indexes start at zero.
    #[arg(long,conflicts_with_all=["lesson","evidence"])]
    event: Option<usize>,
    /// Export a proposed step as a reviewable memory file, starting at 1.
    #[arg(long, conflicts_with = "evidence")]
    lesson: Option<usize>,
    /// Preview the exact evidence the optimizer would receive.
    #[arg(long)]
    evidence: bool,
    /// Include private excerpts in the local preview.
    #[arg(long, requires = "evidence")]
    with_text: bool,
}
impl Inspect {
    /// Never mix status messages into the bytes selected for replay.
    pub fn execute(self) -> Result<()> {
        let run = Run::load(&self.vault)?;
        if let Some(i) = self.event {
            io::stdout().write_all(&run.inspect(i)?)?;
            return Ok(());
        }
        let data = if let Some(i) = self.lesson {
            run.lesson(i.checked_sub(1).context("steps start at 1")?)?
        } else if self.evidence {
            run.evidence(self.with_text)?
        } else {
            run.inventory()
        };
        println!("{}", serde_json::to_string_pretty(&data)?);
        Ok(())
    }
}

#[derive(Args)]
pub(super) struct Optimize {
    #[arg(long)]
    vault: PathBuf,
    /// Chat Completions model. Omit for an offline evidence-based proposal.
    #[arg(long)]
    model: Option<String>,
    /// Include bounded private excerpts in a loopback model request.
    #[arg(long, requires = "model")]
    with_text: bool,
    #[cfg(feature = "postgres")]
    /// Persist the completed observations and encrypted proposal reference.
    #[arg(long)]
    postgres: bool,
}
impl Optimize {
    /// Generate a reviewable hypothesis, never an automatically approved instruction.
    pub fn execute(self) -> Result<()> {
        let mut run = Run::load(&self.vault)?;
        if self.model.is_some() || run.proposal().is_none() {
            run.optimize(self.model.as_deref(), &endpoint(), self.with_text)?;
        }
        #[cfg(feature = "postgres")]
        if self.postgres {
            run.sync()?;
        }
        println!("{}", serde_json::to_string_pretty(&run.proposal())?);
        Ok(())
    }
}
