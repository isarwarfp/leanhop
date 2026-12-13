//! Prepare one approved project snapshot alongside the editor. Only an explicit
//! tool call can read a result. No prompt is sent to the background loader.
use super::Inputs;
use anyhow::{ensure, Result};
use leanhop::Assistant;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

/// Bound only the initial lookup's wait for the local data, never the MCP handshake.
const FIRST_LOOKUP: Duration = Duration::from_millis(100);

enum State {
    Silent,
    Loading(Receiver<Assistant>),
    Ready(Box<Assistant>),
}

pub(super) struct Sidecar {
    state: State,
    budget: usize,
    approval: Option<String>,
    wait: Duration,
}

impl Sidecar {
    /// Start an independent read of the operator's chosen sources without waiting on I/O.
    pub(super) fn start(mut source: Inputs) -> Self {
        let approval = source.approve.take();
        let budget = source.max_bytes;
        let mut state = State::Silent;
        if approval.is_some() && budget > 0 {
            let (send, receive) = mpsc::sync_channel(1);
            let worker = std::thread::Builder::new()
                .name("leanhop-context".into())
                .spawn(move || {
                    if let Ok(engine) = source.load() {
                        let _ = send.send(engine);
                    }
                });
            if worker.is_ok() {
                state = State::Loading(receive);
            }
        }
        Self {
            state,
            budget,
            approval,
            wait: FIRST_LOOKUP,
        }
    }

    /// Keep a ready snapshot for this session. A pending source never delays subsequent calls.
    fn snapshot(&mut self) -> Option<&Assistant> {
        if let State::Loading(loader) = &self.state {
            self.state = match loader.recv_timeout(std::mem::take(&mut self.wait)) {
                Ok(engine) => State::Ready(Box::new(engine)),
                Err(RecvTimeoutError::Timeout) => return None,
                Err(RecvTimeoutError::Disconnected) => {
                    eprintln!(
                        "LeanHop context unavailable. Check the local sources and restart MCP."
                    );
                    State::Silent
                }
            };
        }
        match &self.state {
            State::Ready(engine) => Some(engine),
            _ => None,
        }
    }

    /// Recheck the exact request on every call. Never cache or replay a previous answer.
    pub(super) fn lookup(&mut self, prompt: &str) -> Result<String> {
        ensure!(
            !prompt.trim().is_empty() && prompt.len() <= 65_536 && !prompt.contains('\0'),
            "invalid prompt"
        );
        let budget = self.budget;
        let Some(engine) = self.snapshot() else {
            return Ok(String::new());
        };
        let result = engine.assist(prompt, budget)?;
        Ok(result
            .approved_context(prompt, self.approval.as_deref())
            .to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::mcp::serve;
    use serde_json::{json, Value};

    /// Simulate a slow database without timing races. A later call can use the completed snapshot.
    #[test]
    fn loading_never_prevents_discovery_or_replays_a_stale_response() {
        let draft = "Add a CSV export for suppliers.";
        let engine = Assistant::demo().unwrap();
        let approval = engine.assist(draft, 512).unwrap().review_id;
        let (sender, receiver) = mpsc::channel();
        let mut service = Sidecar {
            state: State::Loading(receiver),
            budget: 512,
            approval,
            wait: Duration::ZERO,
        };
        let messages = [
            json!({"jsonrpc":"2.0","method":"initialize","params":{"protocolVersion":"2025-06-18"},"id":1}),
            json!({"jsonrpc":"2.0","method":"tools/list","id":2}),
            json!({"jsonrpc":"2.0","method":"tools/call","id":3,"params":{"name":"get_task_context","arguments":{"prompt":draft}}}),
            json!({"jsonrpc":"2.0","method":"ping","id":4}),
        ];
        let stream = messages.map(|m| m.to_string()).join("\n");
        let mut out = Vec::new();
        serve(stream.as_bytes(), &mut out, &mut service).unwrap();
        let rows: Vec<Value> = serde_json::Deserializer::from_slice(&out)
            .into_iter()
            .map(|row| row.unwrap())
            .collect();
        assert_eq!(rows[1]["result"]["tools"][0]["name"], "get_task_context");
        assert_eq!(rows[2]["result"]["content"][0]["text"], "");
        assert_eq!(rows[3]["result"], json!({}));
        sender.send(engine).unwrap();
        assert!(service.lookup(draft).unwrap().contains("leading zeros"));
        assert_eq!(
            service.lookup("Export suppliers as JSON only.").unwrap(),
            ""
        );
        assert_eq!(service.lookup("Add CSV export for suppliers.").unwrap(), "");
    }
}
