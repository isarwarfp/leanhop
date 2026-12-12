use leanhop::{analyze, parse_stream, reconstruct, Event};
use serde_json::json;
#[cfg(feature = "full")]
use serde_json::Value;
#[cfg(feature = "full")]
use std::io::Write;
#[cfg(feature = "full")]
use std::process::{Command, Stdio};

const CODEX: &[u8] = br#"{"type":"thread.started","thread_id":"thread-12"}
{"type":"turn.started"}
{"type":"item.completed","item":{"type":"agent_message","text":"sensitive-placeholder"}}
{"type":"turn.completed","usage":{"input_tokens":60,"cached_input_tokens":20,"output_tokens":5}}
"#;

#[test]
fn single_turn_is_typed_private_and_free_of_replay_timing() {
    let a = analyze("bug-42", "codex", true, CODEX).unwrap();
    assert_eq!(a.turn.input, Some(60));
    assert_eq!(a.turn.output, Some(5));
    assert_eq!(a.workflow_tokens, Some(65));
    assert!(a.turn.hop);
    assert_eq!(a.turn.model, "Unknown");
    assert_eq!(a.gaps, 0);
    assert!(a.task()["active"].is_null() && a.task()["wall"].is_null());
    assert!(!a.html().contains("sensitive-placeholder"));
    assert!(!a.task().to_string().contains("sensitive-placeholder"));
}
#[test]
fn wrong_empty_and_nested_invocations_are_rejected() {
    for bad in [
        &b""[..],
        b"{}\n",
        b"bad\n",
        br#"{"type":"result"}"#,
        b"{\"type\":\"turn.started\"}\n{\"type\":\"turn.started\"}\n",
        b"{\"type\":\"turn.failed\"}\n{\"type\":\"turn.completed\"}\n",
        b"{\"type\":\"thread.started\"}\n{\"type\":\"thread.started\"}\n",
    ] {
        assert!(analyze("task", "codex", false, bad).is_err());
    }
    assert!(analyze("task", "other", true, CODEX).is_err());
    assert!(analyze("  ", "codex", true, CODEX).is_err());
    assert!(analyze(
        "task",
        "claude",
        false,
        b"{\"type\":\"Stop\"}\n{\"type\":\"Stop\"}\n".as_slice()
    )
    .is_err());
}
#[test]
fn dropped_records_block_totals_and_reader_recovers() {
    let mut broken = vec![b'x'; 4_000_050];
    broken.extend_from_slice(b"\n\xff\n");
    broken.extend_from_slice(CODEX);
    let a = analyze("t", "codex", false, broken.as_slice()).unwrap();
    assert_eq!(a.gaps, 2);
    assert_eq!(a.workflow_tokens, None);
    assert_eq!(a.turn.input, Some(60));
    assert!(!a.turn.hop);
    assert!(parse_stream(broken.as_slice())
        .unwrap_err()
        .to_string()
        .contains("line 1"));
}
#[test]
fn incomplete_or_ambiguous_intervals_do_not_certify_totals() {
    let input = parse_stream(include_bytes!("../examples/orders.jsonl").as_slice()).unwrap();
    let end = input.iter().find(|e| e.kind == "turn.ended").unwrap();
    for case in 0..4 {
        let mut copy = input.clone();
        let mut extra = end.clone();
        extra.id = "orphan".into();
        extra.stream = "other".into();
        match case {
            0 => copy.retain(|e| e.id != end.id),
            1 => copy.push(extra),
            2 => {
                extra.turn = Some("unknown".into());
                copy.push(extra)
            }
            _ => {
                copy.iter_mut().find(|e| e.id == end.id).unwrap().data["status"] =
                    json!("incomplete")
            }
        }
        let row = reconstruct(&copy, false).unwrap().remove(0);
        assert!(row["workflow_tokens"].is_null());
        assert_eq!(row["observed_tokens"], 10000);
    }
    let mut copy = input.clone();
    copy.push(Event::new("orders", "task.started", json!({})));
    assert!(reconstruct(&copy, false).is_err());
}
#[test]
fn fractional_timestamps_sort_chronologically() {
    let make = |id: &str, at: &str| {
        let mut e = Event::new("order", "turn.started", json!({})).with_turn("session", id);
        e.at = Some(at.parse().unwrap());
        e
    };
    let events = [
        make("second", "2026-01-01T00:00:00.010Z"),
        make("first", "2026-01-01T00:00:00Z"),
    ];
    let row = reconstruct(&events, false).unwrap().remove(0);
    assert_eq!(row["turns"][0]["id"], "first");
}
#[test]
#[cfg(feature = "full")]
fn offline_cli_json_matches_html_and_refuses_overwrite() {
    let path = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let run = || {
        let mut child = Command::new(env!("CARGO_BIN_EXE_leanhop"))
            .env_remove("LEANHOP_DATABASE_URL")
            .args(["analyze", "--agent", "codex", "--submitted", "--json", "-o"])
            .arg(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(CODEX).unwrap();
        child.wait_with_output().unwrap()
    };
    let out = run();
    assert!(out.status.success());
    let row: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(row["workflow_tokens"], 65);
    let report = std::fs::read_to_string(&path).unwrap();
    assert!(report.contains(&row.to_string()));
    assert!(!run().status.success());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o077,
            0
        );
    }
    std::fs::remove_file(path).unwrap();
}
