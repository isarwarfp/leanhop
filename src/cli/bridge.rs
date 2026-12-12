//! Local stdio adapters. Only one read-only tool is exposed. Neither the host
//! nor the model can choose a database, repository, executable or file path.
use anyhow::{ensure, Context, Result};
use leanhop::{
    event::label,
    prompt::{self, History, Suggestion},
    Store,
};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

pub fn proposal(input: &str, repo: Option<&str>, category: Option<&str>) -> Result<Suggestion> {
    ensure!(
        !input.trim().is_empty() && input.len() <= 65_536,
        "provide a prompt of 1–65536 bytes"
    );
    let category = category.unwrap_or_else(|| prompt::category(input));
    ensure!(label(category), "invalid category");
    let context = match repo {
        Some(repo) => {
            ensure!(label(repo), "invalid repository");
            Store::connect()?.prompt_history(repo, category)?
        }
        None => History::default(),
    };
    Ok(prompt::suggest(input, category, context))
}

/// Fail open. Native hooks return a fixed, short tip and never echo the prompt.
pub fn hook(input: &str) -> Value {
    let Ok(data) = serde_json::from_str::<Value>(input) else {
        return json!({});
    };
    if data["hook_event_name"] != "UserPromptSubmit" {
        return json!({});
    }
    let Some(tip) = data["prompt"].as_str().and_then(prompt::hook) else {
        return json!({});
    };
    json!({
        "systemMessage":tip,
        "hookSpecificOutput":{
            "hookEventName":"UserPromptSubmit",
            "additionalContext": format!(
                "{tip} This is optional. Do not silently change the request or any explicit \
                 constraints. Offer the suggestion briefly if it helps."
            )
        }
    })
}

pub fn setup(client: &str) -> String {
    match client {
        "codex" => "codex mcp add leanhop -- leanhop mcp".into(),
        "claude" => "claude mcp add --transport stdio leanhop -- leanhop mcp".into(),
        "hook" => {
            let hook = json!({"type": "command", "command": "leanhop hook", "timeout": 5});
            json!({"hooks": {"UserPromptSubmit": [{"hooks": [hook]}]}}).to_string()
        }
        _ => json!({
            "mcpServers": {"leanhop": {"command": "leanhop", "args": ["mcp"]}}
        })
        .to_string(),
    }
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn invoke(args: &Value, repo: Option<&str>) -> Result<Suggestion> {
    let obj = args.as_object().context("missing arguments")?;
    ensure!(obj.len() == 1, "unexpected arguments");
    proposal(
        args["prompt"].as_str().context("missing prompt")?,
        repo,
        None,
    )
}

fn prompt_tool() -> Value {
    json!({
        "name": "suggest_prompt",
        "description": "Propose a focused coding brief. Show the candidate to the developer \
                        alongside the original. Do not apply it or begin edits without their choice.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "prompt": {"type": "string", "minLength": 1, "maxLength": 65536}
            },
            "required": ["prompt"],
            "additionalProperties": false
        },
        "annotations": {"readOnlyHint": true, "destructiveHint": false, "openWorldHint": false}
    })
}

fn respond(req: &Value, ready: &mut bool, repo: Option<&str>) -> Option<Value> {
    let id = &req["id"];
    let method = req["method"].as_str();
    if req["jsonrpc"] != "2.0"
        || method.is_none()
        || !(id.is_string() || id.is_number() || id.is_null())
    {
        return Some(error(&Value::Null, -32600, "Invalid request"));
    }
    // Notifications have no ID and must never receive a response.
    req.get("id")?;
    let params = &req["params"];
    let result = match method? {
        "ping" => json!({}),
        "initialize" => {
            let Some(version) = params["protocolVersion"].as_str() else {
                return Some(error(id, -32602, "Missing protocol version"));
            };
            let version = match version {
                "2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25" => version,
                _ => "2025-11-25",
            };
            *ready = true;
            json!({
                "protocolVersion":version,
                "capabilities":{"tools":{}},
                "serverInfo":{"name":"leanhop","version":env!("CARGO_PKG_VERSION")}
            })
        }
        _ if !*ready => return Some(error(id, -32002, "Initialize first")),
        "tools/list" => json!({"tools": [prompt_tool()]}),
        "tools/call" => {
            if params["name"] != "suggest_prompt" {
                return Some(error(id, -32602, "Unknown tool"));
            }
            let (text, failed) = match invoke(&params["arguments"], repo) {
                Ok(suggestion) => (json!(suggestion).to_string(), false),
                Err(_) => (
                    "Provide one short prompt. If history is enabled, verify the local database settings.".into(),
                    true,
                ),
            };
            json!({"content": [{"type": "text", "text": text}], "isError": failed})
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

/// Newline-delimited JSON-RPC over local stdio. Protocol output must remain
/// separate from human-readable diagnostics and never log prompts.
pub fn serve(mut input: impl BufRead, mut output: impl Write, repo: Option<&str>) -> Result<()> {
    let mut ready = false;
    let mut buf = Vec::new();
    while let Some(valid) = leanhop::event::read_record(&mut input, &mut buf)? {
        let response = if valid {
            match serde_json::from_slice::<Value>(&buf) {
                Ok(req) => respond(&req, &mut ready, repo),
                Err(_) => Some(error(&Value::Null, -32700, "Invalid JSON")),
            }
        } else {
            Some(error(&Value::Null, -32600, "Request too large"))
        };
        if let Some(msg) = response {
            serde_json::to_writer(&mut output, &msg)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}
