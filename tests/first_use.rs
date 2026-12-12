#![cfg(feature = "full")]

use std::{fs, process::Command};

#[test]
fn demo_runs_from_any_directory_and_file_input_needs_no_setup() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&dir).unwrap();
    let command = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_leanhop"))
            .current_dir(&dir)
            .env_remove("LEANHOP_DATABASE_URL")
            .env_remove("LEANHOP_KEY")
            .args(args)
            .output()
            .unwrap()
    };
    let demo = command(&["demo", "-o", "demo.html"]);
    assert!(demo.status.success());
    assert!(fs::read_to_string(dir.join("demo.html"))
        .unwrap()
        .contains("Synthetic demo"));
    fs::write(
        dir.join("run.jsonl"),
        r#"{"type":"result","usage":{"input_tokens":8,"output_tokens":5}}"#,
    )
    .unwrap();
    let out = command(&[
        "analyze",
        "--agent",
        "qwen",
        "run.jsonl",
        "--submitted",
        "--json",
    ]);
    assert!(out.status.success());
    let row: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(row["workflow_tokens"], 13);
    assert_eq!(row["hops"], 1);
    assert!(
        !command(&["capture", "t", "--agent", "codex", "--reason", "correction"])
            .status
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}
