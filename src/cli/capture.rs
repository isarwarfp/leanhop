//! Capture a single invocation with its original exit code and optional checkpoint.
use super::{stdin_text, tasks::record};
use anyhow::{ensure, Context, Result};
use leanhop::{adapters::Capture as AgentCapture, integrations, Event, Store};
use serde_json::json;
use std::{
    io::{self, BufReader, Write},
    process::{Command, ExitCode, Stdio},
};

#[derive(clap::Args)]
pub(super) struct Capture {
    task: String,
    #[arg(long, value_parser = leanhop::adapters::SUPPORTED_AGENTS)]
    agent: String,
    #[arg(long)]
    submitted: bool,
    #[arg(long)]
    session: Option<String>,
    /// Stable ID for this invocation. Supply the same ID when retrying.
    #[arg(long)]
    capture_id: Option<String>,
    /// Explicitly classify a developer-submitted turn.
    #[arg(long, requires = "submitted", value_parser = ["correction", "scope-change"])]
    reason: Option<String>,
}

impl Capture {
    pub(super) fn execute(self, db: &mut Store) -> Result<()> {
        let start = db.task_start(&self.task)?;
        let events = AgentCapture::from_log(
            &self.task,
            &self.agent,
            self.session.as_deref(),
            self.submitted,
            io::stdin().lock(),
        )?;
        if self.capture_id.is_none() {
            eprintln!("Recording a new turn. Use --capture-id for safe retries.");
        }
        finish(
            db,
            &start,
            events,
            self.capture_id.as_deref(),
            self.reason.as_deref(),
        )
    }
}

#[derive(clap::Args)]
pub(super) struct Run {
    task: String,
    #[arg(long)]
    resume: Option<String>,
    #[arg(long)]
    model: Option<String>,
    /// Mark this prompt as a correction or a change to the scope.
    #[arg(long, value_parser = ["correction", "scope-change"])]
    reason: Option<String>,
}

impl Run {
    pub(super) fn execute(self, db: &mut Store) -> Result<ExitCode> {
        let start = db.task_start(&self.task)?;
        if start.data["private"] == true {
            db.load(Some(&start.task), true)?;
        }
        let prompt = stdin_text()?;
        let mut child = command(self.resume.as_deref(), self.model.as_deref())?
            .args(["--json", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("start codex exec")?;
        let mut pipe = child.stdin.take().context("missing Codex input pipe")?;
        let output = child.stdout.take().context("missing Codex output pipe")?;
        // Drain stdout while writing. A large prompt and a chatty startup can
        // otherwise fill both pipes and block forever.
        let input = prompt.clone();
        let writer = std::thread::spawn(move || pipe.write_all(input.as_bytes()));
        let mut capture = AgentCapture::start(
            &start.task,
            "codex",
            Some(prompt),
            self.model.as_deref(),
            self.resume.as_deref(),
            start.data["private"] == true,
        );
        let read = capture.read(BufReader::new(output), true);
        let write = writer
            .join()
            .map_err(|_| anyhow::anyhow!("prompt writer stopped"))?;
        let status = child.wait()?;
        let saved = capture
            .finish(status.success() && write.is_ok() && read.is_ok())
            .and_then(|events| finish(db, &start, events, None, self.reason.as_deref()));
        if !status.success() {
            if let Err(err) = saved {
                eprintln!("capture unavailable: {err}")
            }
            return Ok(ExitCode::from(status.code().unwrap_or(1) as u8));
        }
        write?;
        read?;
        saved?;
        Ok(ExitCode::SUCCESS)
    }
}

fn command(resume: Option<&str>, model: Option<&str>) -> Result<Command> {
    let mut cmd = Command::new("codex");
    // Agent subprocesses should not inherit the database, encryption or team secrets.
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("LEANHOP_") {
            cmd.env_remove(k);
        }
    }
    cmd.arg("exec");
    if let Some(session) = resume {
        ensure!(uuid::Uuid::parse_str(session).is_ok(), "use a thread UUID");
        cmd.args(["resume", session]);
    }
    if let Some(m) = model {
        ensure!(leanhop::event::label(m), "invalid model");
        cmd.args(["-m", m]);
    }
    Ok(cmd)
}

fn finish(
    db: &mut Store,
    start: &Event,
    mut events: Vec<Event>,
    capture_id: Option<&str>,
    reason: Option<&str>,
) -> Result<()> {
    if let Some(reason) = reason {
        let prompt = events
            .iter_mut()
            .find(|e| e.kind == "prompt.submitted")
            .context("missing developer prompt")?;
        prompt.data["classification"] = json!(reason.replace('-', "_"));
    }
    if start.data["compare"] == true {
        let last = events.last().context("missing turn events")?;
        let turn = last.turn.as_deref().context("missing turn ID")?;
        let e = integrations::checkpoint(start, turn, false).unwrap_or_else(|_| {
            Event::new(
                &start.task,
                "capture.gap",
                json!({"reason":"checkpoint unavailable"}),
            )
        });
        events.push(e.with_turn(last.session.as_deref().context("missing session ID")?, turn));
    }
    if let Some(id) = capture_id {
        let n = db.append_capture(&events, id)?;
        eprintln!("{n} events stored");
        Ok(())
    } else {
        record(db, &events)
    }
}
