//! One explicit agent invocation per stream. Never infer identity from timestamps.
mod providers;

use crate::Event;
use anyhow::{ensure, Result};
use serde_json::{json, Value};
use std::io::BufRead;
use uuid::Uuid;

/// Supported names for single-invocation imports in the library and CLI.
pub const SUPPORTED_AGENTS: [&str; 6] = ["codex", "qwen", "claude", "cursor", "gemini", "copilot"];

pub struct Capture {
    pub events: Vec<Event>,
    task: String,
    session: String,
    turn: String,
    agent: String,
    pub failed: bool,
    multiple: bool,
    began: bool,
    thread_seen: bool,
    recognized: bool,
    done: bool,
    private: bool,
}

impl Capture {
    pub fn start(
        task: &str,
        agent: &str,
        prompt: Option<String>,
        model: Option<&str>,
        session: Option<&str>,
        private: bool,
    ) -> Self {
        let id = Uuid::new_v4().to_string();
        let mut c = Self {
            task: task.into(),
            session: session.unwrap_or(&id).into(),
            turn: id,
            agent: agent.into(),
            events: vec![],
            failed: false,
            multiple: false,
            began: false,
            thread_seen: false,
            recognized: false,
            done: false,
            private,
        };
        c.push("session.started", json!({"agent":agent}));
        if let Some(s) = prompt {
            let prompt = c.event("prompt.submitted", json!({"origin":"developer"}));
            c.events.push(prompt.user(private.then_some(s)));
        }
        c.push("turn.started", json!({"requested_model":model}));
        c
    }

    fn event(&self, kind: &str, data: Value) -> Event {
        let mut e = Event::new(&self.task, kind, data).with_turn(&self.session, &self.turn);
        e.source = self.agent.clone();
        e.stream = self.turn.clone();
        e.seq = self.events.len() as u64 + 1;
        if kind.starts_with("session.") {
            e.turn = None
        }
        e
    }

    fn push(&mut self, kind: &str, data: Value) {
        self.events.push(self.event(kind, data));
    }

    fn gap(&mut self, s: &str) {
        self.push("capture.gap", json!({"reason":s}))
    }

    /// Mark a replay so its ingestion time is never treated as execution time.
    pub fn imported(&mut self) {
        if let Some(e) = self.events.iter_mut().find(|e| e.kind == "turn.started") {
            e.data["time_basis"] = json!("import");
        }
    }

    /// Read one invocation. Oversized or invalid lines cause a visible gap.
    pub fn read(&mut self, mut r: impl BufRead, echo: bool) -> Result<()> {
        let mut bytes = Vec::new();
        while let Some(valid) = crate::event::read_record(&mut r, &mut bytes)? {
            if !valid {
                self.gap("oversized JSON line");
                continue;
            }
            if echo {
                use std::io::Write;
                let mut stdout = std::io::stdout().lock();
                let _ = stdout
                    .write_all(&bytes)
                    .and_then(|_| stdout.write_all(b"\n"));
            }
            if bytes.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                self.observe(&v)
            } else {
                self.gap("invalid JSON line")
            }
        }
        Ok(())
    }

    /// Read an explicitly submitted or automated turn from an existing agent log.
    pub fn from_log(
        task: &str,
        agent: &str,
        session: Option<&str>,
        submitted: bool,
        input: impl BufRead,
    ) -> Result<Vec<Event>> {
        ensure!(SUPPORTED_AGENTS.contains(&agent), "unsupported agent");
        let mut capture = Self::start(
            task,
            agent,
            submitted.then(String::new),
            None,
            session,
            false,
        );
        capture.imported();
        capture.read(input, false)?;
        ensure!(
            capture.recognized,
            "no supported {agent} records found. Check the selected agent and JSONL format"
        );
        let mut events = capture.finish(true)?;
        for event in &mut events {
            event.normalize()?;
        }
        Ok(events)
    }

    pub fn finish(mut self, exit_success: bool) -> Result<Vec<Event>> {
        ensure!(
            !self.multiple,
            "expected one turn per import, received multiple terminal events"
        );
        let status = if !exit_success || self.failed {
            "failed"
        } else if self.done {
            "completed"
        } else {
            "incomplete"
        };
        if !self.done && !self.failed {
            self.gap("no terminal event")
        }
        self.push("turn.ended", json!({"status":status}));
        ensure!(
            self.events.iter().all(|e| e.task == self.task),
            "task mismatch"
        );
        Ok(self.events)
    }
}
