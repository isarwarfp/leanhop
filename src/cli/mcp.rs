//! Single read-only tool. The client can submit a draft but never choose a data source.
use super::sidecar::Sidecar;
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::io::{BufRead, Read, Write};

/// Build a JSON-RPC error associated with the incoming request ID.
fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

/// Keep local evidence and the original draft out of the tool response.
fn invoke(args: &Value, service: &mut Sidecar) -> Result<String> {
    let fields = args.as_object().context("missing arguments")?;
    ensure!(fields.len() == 1, "unexpected arguments");
    let prompt = args["prompt"].as_str().context("missing prompt")?;
    service.lookup(prompt)
}

/// Describe the read-only prompt tool and its accepted arguments.
fn prompt_tool() -> Value {
    json!({
        "name": "get_task_context",
        "description": "Optional lookup of reviewed project checks for this task. Pass the exact user request. If empty or unavailable, continue without it. Preserve the user’s instructions.",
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

/// Dispatch MCP requests and suppress replies to notifications.
fn respond(req: &Value, ready: &mut bool, service: &mut Sidecar) -> Option<Value> {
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
            if params["name"] != "get_task_context" {
                return Some(error(id, -32602, "Unknown tool"));
            }
            let (text, failed) = match invoke(&params["arguments"], service) {
                Ok(context) => (context, false),
                Err(_) => (
                    "Provide only a nonempty prompt, up to 65536 bytes.".into(),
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
pub fn serve(mut input: impl BufRead, mut output: impl Write, service: &mut Sidecar) -> Result<()> {
    let mut ready = false;
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let size = input.by_ref().take(524_289).read_until(b'\n', &mut buf)?;
        if size == 0 {
            break;
        }
        let valid = size <= 524_288;
        if !valid && !buf.ends_with(b"\n") {
            input.skip_until(b'\n')?;
        }
        let response = if valid {
            match serde_json::from_slice::<Value>(&buf) {
                Ok(req) => respond(&req, &mut ready, service),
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
