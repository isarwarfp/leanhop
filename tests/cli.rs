#![cfg(feature = "full")]

use serde_json::Value;
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_leanhop"))
}

#[test]
fn report_runs_offline_and_never_overwrites() {
    let path = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let mut cmd = cli();
    cmd.env_remove("LEANHOP_DATABASE_URL")
        .args(["report", "--input", "examples/orders.jsonl", "--json", "-o"])
        .arg(&path);
    assert!(cmd.output().unwrap().status.success());
    let rows: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(rows[0]["workflow_tokens"], 10000);
    assert!(!cmd.output().unwrap().status.success());
    fs::remove_file(path).unwrap()
}

#[test]
fn private_html_escapes_text_and_default_report_omits_it() {
    let e = leanhop::Event::new("safe", "task.started", serde_json::json!({}))
        .user(Some("</script><i>private-marker".into()));
    let rows = leanhop::reconstruct(std::slice::from_ref(&e), true).unwrap();
    let html = leanhop::dashboard(&rows, "test");
    assert!(!html.contains("</script><i>"));
    assert!(html.contains("private-marker"));
    let rows = leanhop::reconstruct(&[e], false).unwrap();
    assert!(!leanhop::dashboard(&rows, "test").contains("private-marker"))
}

#[cfg(unix)]
#[test]
#[ignore = "uses a disposable PostgreSQL instance and local mock agents"]
fn full_cli_lifecycle() {
    use std::os::unix::fs::PermissionsExt;
    let id = uuid::Uuid::new_v4().to_string();
    let dir = std::env::temp_dir().join(&id);
    fs::create_dir(&dir).unwrap();
    let mock = dir.join("codex");
    fs::write(
        &mock,
        r#"#!/bin/sh
test "$1" = exec && test "$2" = --json && test "$3" = - || exit 4
test -z "$LEANHOP_DATABASE_URL$LEANHOP_KEY" || exit 5
read -r body
echo '{"type":"thread.started","thread_id":"thread-100"}'
if [ "$body" = fail ]; then echo '{"type":"turn.failed"}'; exit 7; fi
echo '{"type":"turn.completed","usage":{"input_tokens":10,"output_tokens":5}}'
"#,
    )
    .unwrap();
    fs::set_permissions(&mock, fs::Permissions::from_mode(0o700)).unwrap();
    let gh = dir.join("gh");
    fs::write(
        &gh,
        r#"#!/bin/sh
case "$2" in
 *reviews*) echo '[[{"id":42,"state":"APPROVED","commit_id":"abc"}]]';;
 *) echo '{"head":{"sha":"abc"},"base":{"sha":"def"},"merged":false}';;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(gh, fs::Permissions::from_mode(0o700)).unwrap();
    let invoke = |args: &[&str], input: &str, code: i32| {
        let mut c = cli();
        c.current_dir(&dir)
            .env("PATH", &dir)
            .args(args)
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .stdout(Stdio::piped());
        let mut p = c.spawn().unwrap();
        if !input.is_empty() {
            writeln!(p.stdin.take().unwrap(), "{input}").unwrap()
        }
        let out = p.wait_with_output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(code),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    invoke(&["init"], "", 0);
    invoke(
        &[
            "start",
            &id,
            "--repo",
            "sample",
            "--category",
            "feature",
            "--private",
        ],
        "private-canary",
        0,
    );
    invoke(&["run", &id], "fail", 7);
    invoke(&["run", &id, "--reason", "correction"], "private-canary", 0);
    invoke(
        &[
            "capture",
            &id,
            "--agent",
            "qwen",
            "--submitted",
            "--capture-id",
            "turn-1",
        ],
        r#"{"type":"result","usage":{"input_tokens":4,"output_tokens":3}}"#,
        0,
    );
    invoke(
        &[
            "capture",
            &id,
            "--agent",
            "qwen",
            "--submitted",
            "--capture-id",
            "turn-1",
        ],
        r#"{"type":"result","usage":{"input_tokens":4,"output_tokens":3}}"#,
        0,
    );
    invoke(
        &[
            "capture",
            &id,
            "--agent",
            "qwen",
            "--submitted",
            "--capture-id",
            "turn-1",
        ],
        r#"{"type":"result","usage":{"input_tokens":8,"output_tokens":3}}"#,
        1,
    );
    let mismatch = cli()
        .env("LEANHOP_KEY", leanhop::store::new_key())
        .args(["note", &id, "clarification"])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut mismatch = mismatch;
    writeln!(mismatch.stdin.take().unwrap(), "do not mix keys").unwrap();
    let failed = mismatch.wait_with_output().unwrap();
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("unable to decrypt"));
    invoke(&["check", &id, "round_trip", "fail"], "", 0);
    invoke(&["note", &id, "correction"], "include an example", 0);
    invoke(&["check", &id, "round_trip", "pass"], "", 0);
    for _ in 0..2 {
        invoke(&["pr", &id, "test/shop", "42"], "", 0)
    }
    invoke(
        &["report", "--task", &id, "--json", "-o", "meta.json"],
        "",
        0,
    );
    invoke(
        &[
            "report",
            "--task",
            &id,
            "--json",
            "--private",
            "-o",
            "text.json",
        ],
        "",
        0,
    );
    let data = fs::read_to_string(dir.join("meta.json")).unwrap();
    assert!(!data.contains("canary"));
    assert!(fs::read_to_string(dir.join("text.json"))
        .unwrap()
        .contains("canary"));
    let rows: Value = serde_json::from_str(&data).unwrap();
    let row = &rows[0];
    assert_eq!(row["hops"], 3);
    assert_eq!(row["trajectory"]["linked_tokens"], 15);
    assert_eq!(row["trajectory"]["nodes"][1]["label"], "Correction");
    assert_eq!(row["observed_tokens"], 22);
    assert_eq!(row["reviews"], 1);
    assert_eq!(row["tips"].as_array().unwrap().len(), 1);
    assert_eq!(
        row["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "pr.linked")
            .count(),
        1
    );
    assert!(row["turns"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["agent"] == "qwen")
        .unwrap()["seconds"]
        .is_null());
    invoke(&["forget", &id, "--confirm", &id], "", 0);
    fs::remove_dir_all(dir).unwrap();
}
