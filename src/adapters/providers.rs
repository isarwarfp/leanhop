//! Translate provider-specific JSON into the shared capture vocabulary.
use super::Capture;
use serde_json::{json, Value};

impl Capture {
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
        match (self.agent.as_str(), kind) {
            ("codex", "turn.started") => {
                self.multiple |= self.began;
                self.began = true;
            }
            ("codex", "thread.started") => self.codex_thread(&v["thread_id"]),
            ("codex", "turn.completed") => {
                self.done = true;
                self.usage(&v["usage"])
            }
            ("codex", "turn.failed") => {
                self.failed = true;
                self.done = true;
            }
            ("codex", "error") => self.failed = true,
            ("codex", "item.completed") => self.codex_item(&v["item"]),
            ("claude" | "qwen", "assistant") => self.assistant(&v["message"]),
            ("claude" | "qwen", "result") => {
                self.done = true;
                self.failed |=
                    v["is_error"] == true || v["subtype"].as_str().is_some_and(|s| s != "success");
                self.usage(&v["usage"]);
            }
            ("gemini", "result") => {
                self.done = true;
                self.failed |= v["status"] == "error";
                self.usage(&v["stats"])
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
            _ => return,
        }
        self.recognized = true;
    }

    fn codex_thread(&mut self, thread_id: &Value) {
        self.multiple |= self.thread_seen || self.began;
        self.thread_seen = true;
        if let Some(s) = thread_id.as_str().filter(|s| crate::event::label(s)) {
            self.session = s.into();
            for e in &mut self.events {
                e.session = Some(s.into())
            }
            if let Some(start) = self.events.first_mut() {
                start.data["native_ref"] = json!(s);
            }
        }
    }

    fn codex_item(&mut self, item: &Value) {
        let category = item["type"].as_str().unwrap_or("");
        match category {
            "agent_message" => {
                let mut response = self.event("response.recorded", json!({"status":"completed"}));
                if self.private {
                    response.text = item["text"].as_str().map(String::from);
                }
                self.events.push(response);
            }
            "file_change" => self.push(
                "edit.observed",
                json!({"operation":"patch","status":item["status"]}),
            ),
            "command_execution" | "mcp_tool_call" | "web_search" | "collab_tool_call" => self.push(
                "tool.ended",
                json!({"category":category,"outcome":item["status"]}),
            ),
            _ => {}
        }
    }

    fn assistant(&mut self, message: &Value) {
        if let Some(model) = message["model"].as_str().filter(|m| crate::event::label(m)) {
            self.push("model.observed", json!({"model":model}))
        }
        if let Some(blocks) = message["content"].as_array() {
            for b in blocks {
                if b["type"] == "tool_use" {
                    self.push("tool.started", json!({"category":"tool"}))
                }
            }
        }
    }

    fn usage(&mut self, usage: &Value) {
        let mut input = usage.get("input_tokens");
        let mut output = usage.get("output_tokens");
        if self.agent == "qwen" {
            input = input.or_else(|| usage.get("prompt_tokens"));
            output = output.or_else(|| usage.get("completion_tokens"));
        }
        let (Some(input), Some(output)) = (
            input.and_then(Value::as_u64),
            output.and_then(Value::as_u64),
        ) else {
            self.gap("missing usage");
            return;
        };
        let mut data = json!({
            "scope": "turn",
            "scope_id": self.turn,
            "basis": "delta",
            "semantics": "inclusive_io",
            "input": input,
            "output": output,
        });
        match self.agent.as_str() {
            "claude" => {
                data["semantics"] = json!("disjoint_cache");
                data["cache_read"] = usage["cache_read_input_tokens"].clone();
                data["cache_write"] = usage["cache_creation_input_tokens"].clone();
            }
            "codex" => {
                data["cache_read"] = usage["cached_input_tokens"].clone();
                data["reasoning"] = usage["reasoning_output_tokens"].clone();
            }
            _ => {}
        }
        self.push("usage.reported", data);
    }
}
