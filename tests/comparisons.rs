use leanhop::{
    parse_stream, reconstruct,
    report::{compare, Pair},
    Event,
};
use serde_json::{json, Value};

/// Reuse the bundled demo to verify calculation and eligibility against real event shapes.
fn fixture() -> (Vec<Event>, Vec<Pair>) {
    let events = parse_stream(include_bytes!("../examples/trials.jsonl").as_slice()).unwrap();
    let pairs = serde_json::from_str(include_str!("../examples/pairs.json")).unwrap();
    (events, pairs)
}

/// Return the result attached to a specific assisted run.
fn result(rows: &[Value], run: &str) -> Value {
    rows.iter().find(|r| r["id"] == run).unwrap()["comparison"].clone()
}

/// Never report an excluded attempt as a zero-token saving.
#[test]
fn overhead_increases_and_regressions() {
    let (events, pairs) = fixture();
    let mut rows = reconstruct(&events, false).unwrap();
    assert!(rows.iter().all(|r| r.get("comparison").is_none()));
    compare(&mut rows, &pairs).unwrap();
    let p = result(&rows, "suppliers-guided");
    assert_eq!(p["baseline_tokens"], 10000);
    assert_eq!(p["assisted_tokens"], 7500);
    assert_eq!(p["reduction_percent"], 25.);
    assert_eq!(p["reduction_tokens"], 2500);
    let loss = result(&rows, "receipt-guided");
    assert_eq!(loss["reduction_tokens"], -600);
    assert_eq!(loss["reduction_percent"], -10.);
    let failed = result(&rows, "retry-guided");
    assert!(failed["excluded"].is_string());
    assert_eq!(failed["baseline_passed"], true);
    assert_eq!(failed["assisted_passed"], false);
    assert_eq!(failed["assisted_tokens"], 5500);
    assert!(failed.get("reduction_percent").is_none());
}

/// A repeated ID, self-pair or missing run invalidates the whole manifest.
#[test]
fn reject_ambiguous_pairs() {
    let (events, mut pairs) = fixture();
    let mut rows = reconstruct(&events, false).unwrap();
    let orig = rows.clone();
    for bad in ["missing", "refund-original", "suppliers-original"] {
        pairs[1].assisted = bad.into();
        assert!(compare(&mut rows, &pairs).is_err());
        assert_eq!(rows, orig);
    }
}

/// Changing a single control, losing a counter or missing final evidence excludes both runs.
#[test]
fn reject_mismatches_and_partial_runs() {
    let (events, pairs) = fixture();
    for (kind, key, value) in [
        ("task.started", "repo", "other"),
        ("task.started", "base", "other"),
        ("session.started", "agent", "other"),
        ("usage.reported", "model", "Unknown"),
        ("usage.reported", "model", "other"),
        ("usage.reported", "basis", "cumulative"),
        ("check.finished", "name", "different_test"),
        ("turn.ended", "status", "failed"),
    ] {
        let mut changed = events.clone();
        let event = changed
            .iter_mut()
            .find(|e| e.task == "suppliers-guided" && e.kind == kind)
            .unwrap();
        event.data[key] = json!(value);
        let mut rows = reconstruct(&changed, false).unwrap();
        compare(&mut rows, &pairs).unwrap();
        assert!(
            result(&rows, "suppliers-guided")["excluded"].is_string(),
            "{kind} {key}"
        );
    }
}

/// Explicit zero has a meaningful absolute difference but no percentage denominator.
#[test]
fn zero_baseline_keeps_the_absolute_change() {
    let (mut events, pairs) = fixture();
    let e = events
        .iter_mut()
        .find(|e| e.task == "suppliers-original" && e.kind == "usage.reported")
        .unwrap();
    for key in ["input", "output", "cache_read"] {
        e.data[key] = json!(0);
    }
    let mut rows = reconstruct(&events, false).unwrap();
    compare(&mut rows, &pairs).unwrap();
    let p = result(&rows, "suppliers-guided");
    assert_eq!(p["reduction_tokens"], -7500);
    assert!(p["reduction_percent"].is_null());
}

/// Exercise file generation, redaction and non-destructive output handling.
#[cfg(feature = "cli")]
#[test]
fn offline_cli_and_existing_output() {
    use std::{fs, process::Command};
    let path = std::env::temp_dir().join(format!("lh-{}.json", uuid::Uuid::new_v4()));
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_leanhop"));
    cmd.args([
        "report",
        "--input",
        "examples/trials.jsonl",
        "--pairs",
        "examples/pairs.json",
        "--json",
        "-o",
    ])
    .arg(&path);
    assert!(cmd.output().unwrap().status.success());
    assert!(!cmd.output().unwrap().status.success());
    let rows: Vec<Value> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(result(&rows, "refund-guided")["reduction_tokens"], 1600);
    let example = leanhop::demo::events().unwrap();
    let html = leanhop::dashboard(&reconstruct(&example, false).unwrap(), "</script><unsafe>");
    assert!(!html.contains("</script><unsafe>"));
    assert!(example
        .iter()
        .filter_map(|e| e.text.as_ref())
        .all(|text| !html.contains(text)));
}
