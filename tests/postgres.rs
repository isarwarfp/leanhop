#![cfg(all(feature = "postgres", feature = "cli"))]
use postgres::{Client, NoTls};
use serde_json::Value;
use std::io::Write;
use std::process::Command;
use std::process::Stdio;

/// Exercise the read-only CLI with an isolated schema and a disposable test URL.
#[test]
#[ignore = "uses LEANHOP_TEST_DATABASE_URL with a disposable local PostgreSQL instance"]
fn postgres_and_offline_preview_match() {
    let url = std::env::var("LEANHOP_TEST_DATABASE_URL").expect("use a disposable local database");
    let mut db = Client::connect(&url, NoTls).unwrap();
    let schema = format!("lh_preview_{}", std::process::id());
    db.batch_execute(&format!(
        "CREATE SCHEMA {schema}; SET search_path TO {schema};
        CREATE TABLE leanhop_events (task text,record jsonb);"
    ))
    .unwrap();
    for line in include_str!("../examples/orders.jsonl").lines() {
        let row: Value = serde_json::from_str(line).unwrap();
        db.execute("INSERT INTO leanhop_events VALUES ('orders',$1)", &[&row])
            .unwrap();
    }
    let mut proc = Command::new(env!("CARGO_BIN_EXE_leanhop"))
        .args([
            "assist",
            "--task",
            "examples/suppliers.json",
            "--memory",
            "examples/memory.json",
            "--postgres",
            "--format",
            "json",
        ])
        .env(
            "LEANHOP_DATABASE_URL",
            format!("{url} options='-c search_path={schema} -c default_transaction_read_only=on'"),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let prompt = "Add a CSV export for suppliers.";
    proc.stdin
        .take()
        .unwrap()
        .write_all(prompt.as_bytes())
        .unwrap();
    let result = proc.wait_with_output().unwrap();
    let output = std::env::temp_dir().join(format!("lh-{}.json", uuid::Uuid::new_v4()));
    let report = Command::new(env!("CARGO_BIN_EXE_leanhop"))
        .args(["report", "--postgres", "--task", "orders", "--json", "-o"])
        .arg(&output)
        .env(
            "LEANHOP_DATABASE_URL",
            format!("{url} options='-c search_path={schema} -c default_transaction_read_only=on'"),
        )
        .output()
        .unwrap();
    db.batch_execute(&format!(
        "DROP TABLE {schema}.leanhop_events; DROP SCHEMA {schema}"
    ))
    .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        report.status.success(),
        "{}",
        String::from_utf8_lossy(&report.stderr)
    );
    let rows: Value = serde_json::from_slice(&std::fs::read(&output).unwrap()).unwrap();
    std::fs::remove_file(output).unwrap();
    assert_eq!(rows[0]["workflow_tokens"], 10_000);
    let preview = leanhop::Assistant::demo()
        .unwrap()
        .assist(prompt, 512)
        .unwrap();
    let actual: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(actual, serde_json::to_value(preview).unwrap());
}
