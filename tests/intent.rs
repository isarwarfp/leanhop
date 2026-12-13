use leanhop::{Assistant, History, Preview, Task};
use serde_json::json;

const CSV: &str = "Add a CSV export for suppliers.";

/// Parse a fresh copy so tests can change one piece of the saved task at a time.
fn suppliers() -> Task {
    serde_json::from_str(include_str!("../examples/suppliers.json")).unwrap()
}

/// Even a prior valid review ID cannot turn a suppressed result into a model instruction.
fn suppressed(engine: &Assistant, draft: &str, reason: &str) {
    let preview = engine.assist(draft, 512).unwrap();
    assert_eq!(preview.reason, reason, "{draft}");
    assert!(preview.proposed_context.is_empty() && preview.suggestions.is_empty());
    assert_eq!(preview.bytes, 0);
    assert!(preview.review_id.is_none());
    let old = Assistant::demo().unwrap().assist(CSV, 512).unwrap();
    assert_eq!(preview.render(draft, old.review_id.as_deref()), draft);
}

/// The original incident, including alternative spellings and ambiguous dual-format requests.
#[test]
fn existing_csv_task_never_overrides_another_format() {
    let engine = Assistant::demo().unwrap();
    for draft in [
        "Export suppliers as JSON.",
        "Export suppliers as JSON only.",
        "Export suppliers as JSON instead of CSV.",
        "Export suppliers as JsOnL",
        "Add TSV for suppliers",
        "Add supplier export to .xlsx",
        "Add XML export for suppliers",
        "Add CSV and JSON exports for suppliers",
        "Add a CSV export for suppliers from JSON",
    ] {
        suppressed(&engine, draft, "format_conflict")
    }
}

/// Missing technical intent, restrictive phrasing and direction changes call for silence.
#[test]
fn a_shared_noun_does_not_establish_the_same_task() {
    let engine = Assistant::demo().unwrap();
    for draft in [
        "Export suppliers",
        "Build a supplier API",
        "Add supplier export using an unknown format",
    ] {
        suppressed(&engine, draft, "ambiguous_target");
    }
    for draft in [
        "Just add a CSV export for suppliers",
        "Export suppliers as CSV only",
        "Add supplier CSV but strip leading zeros",
        "Add supplier CSV. Don’t write tests",
        "Add a supplier CSV export, read only",
        "Add supplier CSV without extra checks",
    ] {
        suppressed(&engine, draft, "explicit_constraint");
    }
    suppressed(
        &engine,
        "Implement a CSV import for suppliers",
        "direction_conflict",
    );
    suppressed(&engine, "Fix the failing tests", "unrelated_task");
}

/// Treat aliases as equivalent, and protect both directions of a technology change.
#[test]
fn storage_is_a_constraint_not_a_topic() {
    let task:Task=serde_json::from_value(json!({"id":"PAY-44","repo":"pay","category":"storage",
        "goal":"Store accounts in PostgreSQL.","topics":["accounts"],"criteria":["Verify retries."]})).unwrap();
    let engine = Assistant::new(task, History::default()).unwrap();
    suppressed(&engine, "Implement accounts in Redis", "storage_conflict");
    suppressed(&engine, "Implement accounts in SQLite", "storage_conflict");
    assert!(engine
        .assist("Implement accounts in Postgres", 512)
        .unwrap()
        .review_id
        .is_some());
}

/// Conflicting technologies in any candidate must be checked independently of the saved goal.
#[test]
fn incompatible_checks_notes_and_criteria_do_not_hitchhike() {
    let mut task = suppliers();
    task.criteria.push("Write JSON output.".into());
    task.checks
        .insert("comma_in_name".into(), "Regenerate the XML.".into());
    let notes = serde_json::from_value(
        json!([{"repo":"r1","category":"data_export","topics":["CSV"],
        "reference":"old task","lesson":"Use Redis for the CSV rows."}]),
    )
    .unwrap();
    let history =
        History::from_jsonl(include_bytes!("../examples/orders.jsonl").as_slice()).unwrap();
    let engine = Assistant::new(task, history)
        .unwrap()
        .with_memory(notes)
        .unwrap();
    let result = engine.assist(CSV, 512).unwrap();
    assert_eq!(result.suggestions.len(), 1);
    assert!(result.proposed_context.contains("leading zeros"));
}

/// No local proposal can be forwarded without explicit approval for that same input.
#[test]
fn review_binds_input_output_task_and_budget() {
    let original = Assistant::demo().unwrap().assist(CSV, 512).unwrap();
    let approved = original.review_id.as_deref();
    assert!(approved.is_some());
    assert_eq!(original.render(CSV, None), CSV);
    assert_eq!(original.render(CSV, Some("")), CSV);
    assert_eq!(original.render(CSV, Some("yes")), CSV);
    assert_eq!(
        original.approved_context(CSV, approved),
        original.proposed_context
    );
    let revised = format!("{CSV}\n");
    assert_eq!(original.render(&revised, approved), revised);
    let new_budget = Assistant::demo().unwrap().assist(CSV, 513).unwrap();
    assert_eq!(new_budget.proposed_context, original.proposed_context);
    assert_eq!(new_budget.render(CSV, approved), CSV);
    let simulate = |task: Task| -> Preview {
        Assistant::new(task, History::default())
            .unwrap()
            .assist(CSV, 512)
            .unwrap()
    };
    let mut t = suppliers();
    let before = simulate(t.clone());
    t.repo = "other".into();
    let after = simulate(t.clone());
    assert_eq!(before.proposed_context, after.proposed_context);
    assert_eq!(after.render(CSV, before.review_id.as_deref()), CSV);
    t.criteria.push("Verify tax ID.".into());
    let changed = simulate(t);
    assert_ne!(changed.proposed_context, after.proposed_context);
    assert_eq!(changed.render(CSV, after.review_id.as_deref()), CSV);
}
