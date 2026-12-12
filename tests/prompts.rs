use leanhop::prompt::{self, History};

#[test]
fn original_intent_is_preserved_and_already_specific_prompts_do_not_expand() {
    let original = "Export orders to CSV";
    let advice = prompt::suggest(original, prompt::category(original), History::default());
    assert!(advice.candidate.starts_with(original));
    assert!(advice.candidate.contains("commas"));
    let clear = "Fix only the parser. Add a regression test for commas.";
    assert_eq!(
        prompt::suggest(clear, "bug_fix", History::default()).candidate,
        clear
    );
}

#[test]
fn applying_the_helper_twice_preserves_the_first_brief() {
    let prompts = [
        "Fix a parser crash",
        "Refactor billing",
        "Export orders to CSV",
        "Import orders",
        "Build a database migration",
        "Optimize startup",
        "Add a button",
        "Summarize receipts",
    ];
    let prior = History {
        merged: 4,
        with_failed_check: 1,
        with_scope_change: 2,
    };
    for history in [History::default(), prior] {
        for original in prompts {
            let suggest = |text| prompt::suggest(text, prompt::category(text), history);
            let first = suggest(original);
            assert!(!first.additions.is_empty(), "{original}");
            let second = suggest(&first.candidate);
            assert!(second.additions.is_empty(), "{original}");
            assert_eq!(second.candidate, first.candidate, "{original}");
        }
    }
}

#[test]
fn hook_skips_conversation_and_never_promotes_raw_text() {
    assert!(prompt::hook("yes").is_none());
    assert!(prompt::hook("How should I fix this?").is_none());
    assert!(prompt::hook("/review this change").is_none());
    let tip = prompt::hook("Fix private-marker").unwrap();
    assert!(tip.contains("regression"));
    assert!(!tip.contains("private-marker"));
}

#[cfg(feature = "full")]
mod clients {
    use serde_json::{json, Value};
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    fn run(cmd: &[&str], input: &str) -> String {
        let mut p = Command::new(env!("CARGO_BIN_EXE_leanhop"))
            .args(cmd)
            .env_remove("LEANHOP_DATABASE_URL")
            .env_remove("LEANHOP_KEY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = p.wait_with_output().unwrap();
        assert!(out.status.success());
        assert!(!String::from_utf8_lossy(&out.stderr).contains("private-marker"));
        String::from_utf8(out.stdout).unwrap()
    }
    #[test]
    fn native_hook_is_optional_nonblocking_and_ignores_unknown_inputs() {
        for s in [
            "invalid",
            "{}",
            r#"{"hook_event_name":"Stop","prompt":"fix issue"}"#,
        ] {
            assert_eq!(run(&["hook"], s).trim(), "{}");
        }
        let output = run(
            &["hook"],
            r#"{"hook_event_name":"UserPromptSubmit","prompt":"Fix private-marker"}"#,
        );
        let response: Value = serde_json::from_str(&output).unwrap();
        assert!(response.get("decision").is_none());
        assert_eq!(
            response["hookSpecificOutput"]["hookEventName"],
            "UserPromptSubmit"
        );
        assert!(!output.contains("private-marker"));
        assert!(output.contains("regression"));
    }
    #[test]
    fn mcp_handshake_and_tool_calls_are_read_only() {
        let messages = [
            json!({"jsonrpc":"2.0","id":0,"method":"tools/list"}),
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"client","version":"1"}}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":"tools","method":"tools/list"}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"suggest_prompt","arguments":{"prompt":"Export private-marker as CSV"}}}),
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"suggest_prompt","arguments":{"prompt":"Fix","repo":"other"}}}),
            json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"run"}}),
            json!({"jsonrpc":"2.0","id":6,"method":"ping"}),
        ];
        let stream = messages
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        let text = run(&["mcp"], &format!("bad input\n{stream}\n"));
        let replies: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(replies.len(), 8);
        assert_eq!(replies[0]["error"]["code"], -32700);
        assert_eq!(replies[1]["error"]["code"], -32002);
        assert_eq!(replies[2]["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(replies[3]["id"], "tools");
        assert_eq!(replies[3]["result"]["tools"].as_array().unwrap().len(), 1);
        assert!(replies[4]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("commas"));
        assert_eq!(replies[5]["result"]["isError"], true);
        assert_eq!(replies[6]["error"]["code"], -32602);
        assert_eq!(replies[7]["result"], json!({}));
    }
    #[test]
    fn setup_returns_valid_client_settings() {
        let cursor: Value = serde_json::from_str(&run(&["connect", "cursor"], "")).unwrap();
        assert_eq!(cursor["mcpServers"]["leanhop"]["args"], json!(["mcp"]));
        let setup: Value = serde_json::from_str(&run(&["connect", "hook"], "")).unwrap();
        assert_eq!(
            setup["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"],
            "leanhop hook"
        );
        let proposal: Value =
            serde_json::from_str(&run(&["suggest", "--json"], "Optimize the loader")).unwrap();
        assert_eq!(proposal["category"], "performance");
        assert!(proposal["candidate"].as_str().unwrap().contains("workload"));
    }
}
