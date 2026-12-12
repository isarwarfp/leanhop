//! One explicit agent invocation per stream. Never infer identity from timestamps.
use crate::Event;
use anyhow::{ensure, Result};
use serde_json::{json, Value};
use std::io::BufRead;
use uuid::Uuid;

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
            c.push("prompt.submitted", json!({"origin":"developer"}));
            let e = c.events.last_mut().unwrap();
            e.actor = "developer".into();
            if private {
                e.text = Some(s)
            }
        }
        c.push("turn.started", json!({"requested_model":model}));
        c
    }
    fn push(&mut self, kind: &str, data: Value) {
        let mut e = Event::new(&self.task, kind, data).with_turn(&self.session, &self.turn);
        e.source = self.agent.clone();
        e.stream = self.turn.clone();
        e.seq = self.events.len() as u64 + 1;
        if kind.starts_with("session.") {
            e.turn = None
        }
        self.events.push(e)
    }
    fn gap(&mut self, s: &str) {
        self.push("capture.gap", json!({"reason":s}))
    }
    fn usage(&mut self, v: &Value, style: &str) {
        let (i, o) = match style {
            "gemini" => (v.get("input_tokens"), v.get("output_tokens")),
            "qwen" => (
                v.get("input_tokens").or(v.get("prompt_tokens")),
                v.get("output_tokens").or(v.get("completion_tokens")),
            ),
            _ => (v.get("input_tokens"), v.get("output_tokens")),
        };
        if i.and_then(Value::as_u64).is_none() || o.and_then(Value::as_u64).is_none() {
            self.gap("missing usage");
            return;
        }
        let mut data = json!({"scope":"turn","scope_id":self.turn,"basis":"delta","semantics":"inclusive_io","input":i,"output":o});
        if style == "claude" {
            data["semantics"] = json!("disjoint_cache");
            data["cache_read"] = v["cache_read_input_tokens"].clone();
            data["cache_write"] = v["cache_creation_input_tokens"].clone();
        }
        if style == "codex" {
            data["cache_read"] = v["cached_input_tokens"].clone();
            data["reasoning"] = v["reasoning_output_tokens"].clone();
        }
        self.push("usage.reported", data);
    }
    pub fn observe(&mut self, v: &Value) {
        let kind = v["type"]
            .as_str()
            .or(v["hook_event_name"].as_str())
            .unwrap_or("");
        let boundary = matches!(
            kind,
            "turn.started"
                | "turn.completed"
                | "turn.failed"
                | "thread.started"
                | "result"
                | "stop"
                | "Stop"
                | "sessionEnd"
        );
        if self.done && boundary {
            self.multiple = true;
            return;
        }
        let was_recognized = self.recognized;
        self.recognized = true;
        match (self.agent.as_str(), kind) {
            ("codex", "turn.started") => {
                self.multiple |= self.began;
                self.began = true;
            }
            ("codex", "thread.started") => {
                self.multiple |= self.thread_seen || self.began;
                self.thread_seen = true;
                if let Some(s) = v["thread_id"].as_str().filter(|s| crate::event::label(s)) {
                    self.session = s.into();
                    for e in &mut self.events {
                        e.session = Some(s.into())
                    }
                    self.events[0].data["native_ref"] = json!(s);
                }
            }
            ("codex", "turn.completed") => {
                self.done = true;
                self.usage(&v["usage"], "codex")
            }
            ("codex", "turn.failed") => {
                self.failed = true;
                self.done = true;
            }
            ("codex", "error") => self.failed = true,
            ("codex", "item.completed") => {
                let item = &v["item"];
                let category = item["type"].as_str().unwrap_or("");
                match category {
                    "agent_message" => {
                        self.push("response.recorded", json!({"status":"completed"}));
                        if self.private {
                            self.events.last_mut().unwrap().text =
                                item["text"].as_str().map(String::from)
                        }
                    }
                    "file_change" => self.push(
                        "edit.observed",
                        json!({"operation":"patch","status":item["status"]}),
                    ),
                    "command_execution" | "mcp_tool_call" | "web_search" | "collab_tool_call" => {
                        self.push(
                            "tool.ended",
                            json!({"category":category,"outcome":item["status"]}),
                        )
                    }
                    _ => {}
                }
            }
            ("claude" | "qwen", "assistant") => {
                if let Some(model) = v["message"]["model"]
                    .as_str()
                    .filter(|m| crate::event::label(m))
                {
                    self.push("model.observed", json!({"model":model}))
                }
                if let Some(blocks) = v["message"]["content"].as_array() {
                    for b in blocks {
                        if b["type"] == "tool_use" {
                            self.push("tool.started", json!({"category":"tool"}))
                        }
                    }
                }
            }
            ("claude" | "qwen", "result") => {
                self.done = true;
                self.failed |=
                    v["is_error"] == true || v["subtype"].as_str().is_some_and(|s| s != "success");
                let style = self.agent.clone();
                self.usage(&v["usage"], &style);
            }
            ("gemini", "result") => {
                self.done = true;
                self.failed |= v["status"] == "error";
                self.usage(&v["stats"], "gemini")
            }
            ("cursor", "afterFileEdit") => self.push("edit.observed", json!({"operation":"edit"})),
            ("cursor", "stop") => {
                self.done = true;
                self.failed |= v["status"] == "error";
            }
            ("cursor" | "copilot", "postToolUse")
            | ("claude" | "qwen", "PostToolUse")
            | ("gemini", "tool_result") => self.push(
                "tool.ended",
                json!({"category":"tool","outcome":"completed"}),
            ),
            ("cursor" | "copilot", "postToolUseFailure")
            | ("claude" | "qwen", "PostToolUseFailure") => {
                self.push("tool.ended", json!({"category":"tool","outcome":"failed"}))
            }
            ("claude" | "qwen", "Stop") | ("copilot", "sessionEnd") => self.done = true,
            _ => self.recognized = was_recognized,
        }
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
        ensure!(
            matches!(
                agent,
                "codex" | "claude" | "qwen" | "cursor" | "gemini" | "copilot"
            ),
            "unsupported agent"
        );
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
