#![cfg(feature = "cli")]
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Output, Stdio};

const DRAFT: &str = "Add a CSV export for suppliers.";

/// Launch the real executable with an isolated input stream and no database credentials.
fn invoke(args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_leanhop"))
        .args(args)
        .env_remove("LEANHOP_DATABASE_URL")
        .env_remove("LEANHOP_KEY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

/// Successful pipe modes must reserve stdout for the selected output only.
fn run(args: &[&str], input: &str) -> String {
    let out = invoke(args, input);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    String::from_utf8(out.stdout).unwrap()
}

/// Simulate the client-side prompt submission payload.
fn hook(input: &str, approval: Option<&str>) -> Value {
    let mut args = vec!["hook", "--demo"];
    if let Some(id) = approval {
        args.extend(["--approve", id]);
    }
    let msg = json!({"hook_event_name":"UserPromptSubmit","prompt":input}).to_string();
    serde_json::from_str(&run(&args, &msg)).unwrap()
}

/// Compare all transports with exact context bytes, including independent local evidence.
#[test]
fn preview_and_all_agent_ports_agree() {
    let summary: Value =
        serde_json::from_str(&run(&["assist", "--demo", "--format", "json"], DRAFT)).unwrap();
    let id = summary["review_id"].as_str().unwrap();
    let ctx = run(
        &["assist", "--demo", "--format", "context", "--approve", id],
        DRAFT,
    );
    assert_eq!(ctx, summary["proposed_context"]);
    assert!(!ctx.is_empty());
    assert_eq!(ctx.len(), summary["bytes"].as_u64().unwrap() as usize);
    assert_eq!(
        run(
            &["assist", "--demo", "--format", "prompt", "--approve", id],
            DRAFT
        ),
        format!("{DRAFT}\n\n{ctx}")
    );
    assert_eq!(
        hook(DRAFT, Some(id)),
        json!({"hookSpecificOutput":{"hookEventName":"UserPromptSubmit","additionalContext":ctx}})
    );
    let replies = exchange(json!({"prompt":DRAFT}), Some(id));
    assert_eq!(replies.len(), 3);
    assert_eq!(replies[1]["result"]["tools"].as_array().unwrap().len(), 1);
    assert_eq!(replies[2]["result"]["content"][0]["text"], ctx);
    assert!(!ctx.contains("e33") && !ctx.contains("PR #42"));
    assert_eq!(
        ctx,
        run(
            &[
                "assist",
                "--task",
                "examples/suppliers.json",
                "--history",
                "examples/orders.jsonl",
                "--memory",
                "examples/memory.json",
                "--format",
                "context",
                "--approve",
                id
            ],
            DRAFT
        )
    );
}

/// Exercise initialize, notification suppression, discovery and one tool call over stdio.
fn exchange(args: Value, approval: Option<&str>) -> Vec<Value> {
    let mut flags = vec!["mcp", "--demo"];
    if let Some(id) = approval {
        flags.extend(["--approve", id]);
    }
    let mut lines = String::new();
    for req in [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_task_context","arguments":args}}),
    ] {
        lines.push_str(&format!("{req}\n"));
    }
    run(&flags, &lines)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// Agents may query a draft but never choose a location, project or connection.
#[test]
fn client_cannot_override_history() {
    for k in [
        "task",
        "repo",
        "memory",
        "file",
        "history",
        "url",
        "approve",
        "review_id",
    ] {
        let r = exchange(json!({"prompt":DRAFT,(k):"injected-value"}), None);
        assert_eq!(r[2]["result"]["isError"], true);
        assert!(!r[2].to_string().contains("injected-value"));
    }
}

/// A silent decision adds zero bytes and never interrupts a host submission.
#[test]
fn exact_passthrough_and_hook_fail_open() {
    let text = "  explain auth\r\n\nΔ  ";
    assert_eq!(run(&["assist", "--demo", "--format", "prompt"], text), text);
    assert_eq!(run(&["assist", "--demo", "--format", "context"], text), "");
    assert_eq!(hook(text, None), json!({}));
    assert_eq!(
        exchange(json!({"prompt":text}), None)[2]["result"]["content"][0]["text"],
        ""
    );
    for msg in [
        "invalid",
        "{}",
        r#"{"hook_event_name":"Stop","prompt":"Add suppliers"}"#,
        r#"{"hook_event_name":"UserPromptSubmit","prompt":"Add suppliers"}"#,
    ] {
        assert_eq!(run(&["hook", "--task", "unavailable.json"], msg), "{}\n");
    }
}

/// Protect stdout on misconfiguration and make the independent walkthrough discoverable.
#[test]
fn configuration_and_scope() {
    let help = run(&["--help"], "");
    for cmd in ["assist", "hook", "mcp", "report"] {
        assert!(help.contains(cmd))
    }
    for cmd in [
        "team-server",
        "invite",
        "jira",
        "capture",
        "advise",
        "dashboard",
    ] {
        assert!(!help.contains(cmd));
    }
    for args in [
        &["assist"][..],
        &["assist", "--task", "unknown.json"],
        &["assist", "--demo", "--task", "other.json"],
        &["assist", "--demo", "--max-bytes", "1025"],
    ] {
        let out = invoke(args, "never-print-this");
        assert!(!out.status.success() && out.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&out.stderr).contains("never-print-this"));
    }
    let sample = run(&["assist", "--demo"], "");
    assert!(
        sample.contains("Sample prompt")
            && sample.contains("PR #42")
            && sample.contains("Nothing sent")
    );
}

/// A missing database or an external server must not trigger an agent request.
#[cfg(feature = "postgres")]
#[test]
fn postgres_must_be_explicit_and_local() {
    let args = ["assist", "--task", "examples/suppliers.json", "--postgres"];
    assert!(!invoke(&args, DRAFT).status.success());
    let out = Command::new(env!("CARGO_BIN_EXE_leanhop"))
        .args(args)
        .env("LEANHOP_DATABASE_URL", "host=example.invalid dbname=test")
        .output()
        .unwrap();
    assert!(!out.status.success() && out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("only a local database"));
}

/// Default settings and stale approvals cannot release even a compatible proposal.
#[test]
fn no_unreviewed_agent_output() {
    let proposal: Value =
        serde_json::from_str(&run(&["assist", "--demo", "--format", "json"], DRAFT)).unwrap();
    let valid = proposal["review_id"].as_str().unwrap();
    for (input, approval) in [
        (DRAFT, None),
        (DRAFT, Some("wrong")),
        ("Export suppliers as JSON only.", Some(valid)),
        ("Export suppliers as JSON.", Some(valid)),
        ("Add a CSV export for suppliers.\n", Some(valid)),
    ] {
        for format in ["prompt", "context"] {
            let mut args = vec!["assist", "--demo", "--format", format];
            if let Some(id) = approval {
                args.extend(["--approve", id]);
            }
            assert_eq!(
                run(&args, input),
                if format == "prompt" { input } else { "" }
            );
        }
        assert_eq!(hook(input, approval), json!({}));
        let reply = exchange(json!({"prompt":input}), approval);
        assert_eq!(reply[2]["result"]["content"][0]["text"], "");
        assert!(!reply[2].to_string().contains(valid));
    }
}

/// A host-supplied approval field cannot take the place of the local operator.
#[test]
fn agent_cannot_grant_itself_approval() {
    let proposal: Value =
        serde_json::from_str(&run(&["assist", "--demo", "--format", "json"], DRAFT)).unwrap();
    let id = proposal["review_id"].as_str().unwrap();
    let payload = json!({"hook_event_name":"UserPromptSubmit","prompt":DRAFT,"approve":id});
    assert_eq!(run(&["hook", "--demo"], &payload.to_string()), "{}\n");
    let reply = exchange(json!({"prompt":DRAFT,"approve":id}), None);
    assert_eq!(reply[2]["result"]["isError"], true);
}

/// Only local demo previews have a sample fallback. Input from a pipe cannot confirm anything.
#[test]
fn empty_pipes_and_scripted_yes_cannot_send_a_demo_prompt() {
    for flag in ["context", "prompt"] {
        let out = invoke(&["assist", "--demo", "--format", flag], "");
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
    let out = invoke(
        &["assist", "--demo", "--confirm"],
        "Add a CSV export for suppliers.\ny\n",
    );
    assert!(!out.status.success() && out.stdout.is_empty());
}

/// A missing local brief cannot break the session or disclose the path to the agent.
#[test]
fn unavailable_task_keeps_mcp_responsive() {
    let requests = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_task_context","arguments":{"prompt":DRAFT}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"ping"}),
    ].map(|m| m.to_string()).join("\n");
    let missing = "missing-private-brief.json";
    let args = ["mcp", "--task", missing];
    let silent = run(&args, &requests);
    let mut approved = args.to_vec();
    let fingerprint = "a".repeat(64);
    approved.extend(["--approve", fingerprint.as_str()]);
    let result = invoke(&approved, &requests);
    assert!(result.status.success());
    assert_eq!(result.stdout, silent.as_bytes());
    assert!(!silent.contains(missing));
    let replies: Vec<Value> = silent
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies[1]["result"]["isError"], false);
    assert_eq!(replies[1]["result"]["content"][0]["text"], "");
    assert_eq!(replies[2]["result"], json!({}));
}
