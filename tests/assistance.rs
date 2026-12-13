use leanhop::{Assistant, History, Preview, Source, Task};
use serde_json::{json, Value};

const REQUEST: &str = "Add a CSV export for suppliers.";
const LOG: &str = include_str!("../examples/orders.jsonl");

/// Start with the same trusted task file that a developer can inspect locally.
fn task() -> Task {
    serde_json::from_str(include_str!("../examples/suppliers.json")).unwrap()
}

/// Build a simulation without sending the prompt anywhere.
fn preview(lines: &str, text: &str) -> Preview {
    Assistant::new(task(), History::from_jsonl(lines.as_bytes()).unwrap())
        .unwrap()
        .assist(text, 512)
        .unwrap()
}

/// The model receives one brief block. Event IDs and review references remain local.
#[test]
fn separates_local_explanation_from_model_input() {
    let result = Assistant::demo().unwrap().assist(REQUEST, 512).unwrap();
    assert_eq!(result.bytes, result.proposed_context.len());
    assert_eq!(result.suggestions.len(), 3);
    for text in ["leading zeros", "comma", "CSV writer"] {
        assert!(result.proposed_context.contains(text))
    }
    for text in [
        "Lee, Sam",
        "cancelled",
        "PR #42",
        "comma_in_name",
        "orders",
        "e33",
        "private",
    ] {
        assert!(!result.proposed_context.contains(text));
    }
    let Source::ApprovedHistory { check, evidence } = &result.suggestions[1].source else {
        panic!("missing history")
    };
    assert_eq!(check, "comma_in_name");
    assert_eq!(evidence[0].pr, 42);
    assert_eq!(evidence[0].failure, "e11");
    assert_eq!(evidence[0].pass, "e19");
    assert_eq!(evidence[0].review, "e33");
    assert_eq!(evidence[0].merge, "e34");
}

/// Changes unrelated to the pinned task and explicit constraints do not trigger advice.
#[test]
fn silence_is_byte_exact() {
    let bot = Assistant::demo().unwrap();
    for input in [
        "How should I export suppliers?",
        "Explain supplier export",
        "Do not edit suppliers",
        "Add CSV for orders",
        "/fix suppliers",
        "Read-only review of the supplier export",
        "Build a suppliersList",
        "  okay\n",
        "Add suppliers without changing behavior",
        "Add CSV for suppliers, skip any tests",
        "Why did the supplier test fail",
    ] {
        let p = bot.assist(input, 512).unwrap();
        assert_eq!(p.proposed_context, "", "{input}");
        assert_eq!(p.render(input, None), input);
    }
}

/// Do not send already supplied instructions, even if the integration is enabled twice.
#[test]
fn deduplicates_prompts_and_criteria() {
    let bot = Assistant::demo().unwrap();
    let first = bot.assist(REQUEST, 512).unwrap();
    let combined = first.render(REQUEST, first.review_id.as_deref());
    assert_eq!(
        bot.assist(&combined, 512)
            .unwrap()
            .render(&combined, first.review_id.as_deref()),
        combined
    );
    let detailed = format!("{REQUEST} Preserve leading zeros in supplier IDs.");
    assert!(preview("", &detailed).proposed_context.is_empty());
    assert!(!preview("", REQUEST).proposed_context.contains("comma"));
}

/// Whole UTF-8 suggestions fit exactly or are omitted, including the header.
#[test]
fn budget_measures_utf8() {
    let mut t = task();
    t.criteria = vec!["Keep the currency symbol €.".into()];
    let bot = Assistant::new(t, History::default()).unwrap();
    let p = bot.assist(REQUEST, 512).unwrap();
    assert!(p.proposed_context.contains('€'));
    assert_eq!(p.bytes, p.proposed_context.len());
    assert_eq!(
        bot.assist(REQUEST, p.bytes).unwrap().proposed_context,
        p.proposed_context
    );
    assert_eq!(
        bot.assist(REQUEST, p.bytes - 1).unwrap().reason,
        "budget_too_small"
    );
    assert!(bot.assist(REQUEST, 0).unwrap().proposed_context.is_empty());
    assert!(bot.assist(REQUEST, 1025).is_err());
    assert!(bot.assist("", 100).is_err());
    assert!(bot.assist(&"x".repeat(65537), 512).is_err());
}

/// A history file can select approved wording but cannot author it.
#[test]
fn untrusted_text_never_enters_a_suggestion() {
    let data = LOG
        .replace("comma_in_name", "unreviewed")
        .replace("developer", "private-marker");
    let p = preview(&data, REQUEST);
    assert!(!p.proposed_context.contains("comma"));
    assert!(!p.proposed_context.contains("private-marker"));
    let p = preview(
        &LOG.replace(
            "\"name\":\"comma_in_name\"",
            "\"name\":\"comma_in_name\",\"text\":\"private-marker\"",
        ),
        REQUEST,
    );
    assert!(p.proposed_context.contains("comma"));
    assert!(!serde_json::to_string(&p)
        .unwrap()
        .contains("private-marker"));
}

/// Require stable project classification, approval identity, chronology and final success.
#[test]
fn rejects_irrelevant_or_unreliable_precedents() {
    for changed in [
        LOG.replace("\"r1\"", "\"r2\""),
        LOG.replace("data_export", "other"),
        LOG.replace("APPROVED", "DISMISSED"),
        LOG.replace("\"commit\":\"H2\"", "\"commit\":\"other\""),
        LOG.replace(
            "\"pr\":42,\"review\":\"rev2\"",
            "\"pr\":88,\"review\":\"rev2\"",
        ),
        LOG.replace("2026-12-01T09:32:00Z", "2026-12-07T09:32:00Z"),
        LOG.replace("\"result\":\"fail\"", "\"result\":\"pass\""),
        LOG.replace("\"result\":\"pass\"", "\"result\":\"unknown\""),
        LOG.replace("pr.merged", "pr.linked"),
    ] {
        assert!(!preview(&changed, REQUEST)
            .proposed_context
            .contains("comma"))
    }
}

/// A review dismissal observed later overrides its original approval.
#[test]
fn late_dismissal_and_replay() {
    let mut rows: Vec<&str> = LOG.lines().collect();
    rows.reverse();
    let replay = format!("{}\n{LOG}", rows.join("\n"));
    let a = preview(&replay, REQUEST);
    let b = preview(LOG, REQUEST);
    assert_eq!(
        serde_json::to_value(a).unwrap(),
        serde_json::to_value(b).unwrap()
    );
    let dismissal = LOG
        .lines()
        .find(|line| line.contains("APPROVED"))
        .unwrap()
        .replace("APPROVED", "DISMISSED")
        .replace("e33", "e36")
        .replace(
            "\"received\":\"2026-12-01T09:30:00Z",
            "\"received\":\"2026-12-03T09:30:00Z",
        );
    assert!(!preview(&format!("{LOG}\n{dismissal}"), REQUEST)
        .proposed_context
        .contains("comma"));
}

/// Create one synthetic active-task event at a known point in the timeline.
fn current(id: u32, kind: &str, data: Value) -> String {
    json!({"v":"0.1","task":"suppliers","id":format!("e{id}"),"kind":kind,
        "received":format!("2026-12-05T08:0{id}:00Z"),"data":data})
    .to_string()
}

/// A live failure is actionable. A recovery, explicit dismissal or merge silences it.
#[test]
fn followup_uses_current_evidence_before_history() {
    let start = current(
        1,
        "task.started",
        json!({"repo":"r1","category":"data_export"}),
    );
    let fail = current(
        2,
        "check.finished",
        json!({"name":"comma_in_name","result":"fail"}),
    );
    let lines = format!("{LOG}\n{start}\n{fail}\n");
    assert!(preview(&lines, "Fix the failing tests in another project")
        .proposed_context
        .is_empty());
    assert!(preview(&lines, "Fix the failing tests")
        .proposed_context
        .is_empty());
    let retry = preview(&lines, "Fix the failing CSV tests for suppliers. Preserve leading zeros in supplier IDs. Add a CSV export for suppliers.");
    assert_eq!(retry.suggestions.len(), 1);
    assert!(retry
        .proposed_context
        .contains("Last recorded check failed"));
    assert!(!retry.proposed_context.contains("leading zeros"));
    for e in [
        current(
            3,
            "check.finished",
            json!({"name":"comma_in_name","result":"pass"}),
        ),
        current(
            3,
            "suggestion.decided",
            json!({"suggestion":"comma_in_name","decision":"declined"}),
        ),
    ] {
        assert!(!preview(&format!("{lines}{e}"), REQUEST)
            .proposed_context
            .contains("comma"));
    }
    let merged = current(4, "pr.merged", json!({}));
    assert_eq!(
        preview(&format!("{lines}{merged}"), REQUEST).reason,
        "task_closed"
    );
}

/// Never activate a project note from unrelated work or a different goal.
#[test]
fn project_notes_have_three_boundaries() {
    let notes = include_str!("../examples/memory.json");
    for invalid in [
        notes.replace("r1", "r2"),
        notes.replace("data_export", "other"),
        notes.replace("\"CSV\"", "\"PDF\""),
    ] {
        let bot = Assistant::new(task(), History::default())
            .unwrap()
            .with_memory(serde_json::from_str(&invalid).unwrap())
            .unwrap();
        assert!(!bot
            .assist(REQUEST, 512)
            .unwrap()
            .proposed_context
            .contains("writer"));
    }
}

/// Confirm the engine is not tied to the bundled CSV demonstration.
#[test]
fn non_demo_task_and_incomplete_context() {
    let mut t: Task=serde_json::from_value(json!({"id":"PAY-112","repo":"pay","category":"refund",
        "goal":"Support partial refunds","topics":["refunds"],"criteria":["Verify idempotency on retries."]})).unwrap();
    let result = Assistant::new(t.clone(), History::default())
        .unwrap()
        .assist("Implement PAY-112", 512)
        .unwrap();
    assert!(result.proposed_context.contains("Support partial refunds"));
    assert!(result.proposed_context.contains("idempotency"));
    t.topics.clear();
    assert!(Assistant::new(t, History::default()).is_err());
}

/// Conflicting event identities and mismatched active tasks must not mix two histories.
#[test]
fn invalid_inputs_fail_explicitly() {
    let doubled = format!("{LOG}\n{}", LOG.replace("APPROVED", "DISMISSED"));
    let wrong = current(
        1,
        "task.started",
        json!({"repo":"wrong","category":"data_export"}),
    );
    for raw in [doubled, wrong] {
        assert!(Assistant::new(task(), History::from_jsonl(raw.as_bytes()).unwrap()).is_err());
    }
    assert!(History::from_jsonl(b"invalid".as_slice()).is_err());
}
