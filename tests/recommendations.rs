//! Offline contract examples, not calls to a model or a Jira tenant.
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn example() -> Value {
    serde_json::from_str(include_str!("../examples/next-task.json")).unwrap()
}

fn keys(v: &Value) -> BTreeSet<&str> {
    v.as_object().unwrap().keys().map(String::as_str).collect()
}

#[test]
fn rules_are_the_default_and_the_fallback() {
    let config: Value =
        serde_json::from_str(include_str!("../examples/leanhop.example.json")).unwrap();
    let options = &config["recommendations"];
    assert_eq!(options["profile"], "rules");
    assert_eq!(options["on_error"], "rules");
    assert_eq!(options["profiles"]["rules"], json!({"protocol":"none"}));
    for field in ["max_history_tasks", "max_input_tokens", "max_output_tokens"] {
        assert!(
            options[field].as_u64().unwrap() > 0,
            "missing budget for {field}"
        );
    }
}

#[test]
fn advisor_profiles_are_independent_of_the_coding_agent() {
    let config: Value =
        serde_json::from_str(include_str!("../examples/leanhop.example.json")).unwrap();
    let profiles = &config["recommendations"]["profiles"];
    let local = &profiles["local_qwen"];
    let company = &profiles["company"];
    assert_eq!(local["base_url"], "http://127.0.0.1:11434/v1");
    assert_eq!(local["model"], "qwen3:8b");
    assert_eq!(company["base_url"], "https://gateway.example.invalid/v1");
    assert_eq!(company["api_key_env"], "LEANHOP_ADVISOR_KEY");
    for p in [local, company] {
        assert_eq!(p["protocol"], "openai_chat");
        assert_eq!(p["data"], "approved_summary");
        assert!(p.get("api_key").is_none());
        assert!(p.get("coding_agent").is_none());
    }
}

#[test]
fn approved_input_excludes_jira_identity_private_notes_and_historical_raw_text() {
    let fixture = example();
    let input = &fixture["approved_input"];
    assert_eq!(
        keys(input),
        BTreeSet::from(["category", "goal", "criteria", "prior_facts"])
    );
    let payload = input.to_string();
    for field in [
        "key",
        "site_ref",
        "issue_id",
        "private_note",
        "coding_agent",
    ] {
        let private = fixture["private_task"][field].as_str().unwrap();
        assert!(!payload.contains(private), "leaked {field}");
    }
    let old: Value =
        serde_json::from_str(include_str!("../examples/orders-evidence.json")).unwrap();
    for raw in old["text"].as_object().unwrap().values() {
        assert!(
            !payload.contains(raw.as_str().unwrap()),
            "raw history appeared in advisor input"
        );
    }
}

// This fixture uses canonical UTC timestamps with whole seconds throughout.
fn history_is_eligible(fixture: &Value) -> bool {
    let selection = &fixture["selection"];
    let cutoff = selection["as_of"].as_str().unwrap();
    let events: Vec<Value> = include_str!("../examples/orders.jsonl")
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    let input = &fixture["approved_input"];
    let kickoff = &events[0]["data"];
    if selection["task"] == fixture["private_task"]["task"]
        || kickoff["repo"] != fixture["private_task"]["repo"]
        || kickoff["classification"]["category"] != input["category"]
        || keys(&selection["evidence"]) != keys(&input["prior_facts"])
    {
        return false;
    }
    selection["evidence"]
        .as_object()
        .unwrap()
        .values()
        .all(|ids| {
            let ids = ids.as_array().unwrap();
            !ids.is_empty()
                && ids.iter().all(|id| {
                    events.iter().any(|e| {
                        e["id"] == *id
                            && e["task"] == selection["task"]
                            && e["received"].as_str().unwrap() < cutoff
                            && e["at"].as_str().is_none_or(|t| t < cutoff)
                    })
                })
        })
}

#[test]
fn historical_claims_require_existing_events_known_at_kickoff() {
    assert!(history_is_eligible(&example()));
    let mut stale = example();
    stale["selection"]["as_of"] = "2026-12-01T09:19:00Z".into();
    assert!(
        !history_is_eligible(&stale),
        "the later review was not yet known"
    );
    let mut invented = example();
    invented["selection"]["evidence"]["f1"] = json!(["e999"]);
    assert!(!history_is_eligible(&invented));
}

#[test]
fn unrelated_categories_and_repositories_do_not_supply_evidence() {
    let mut different_category = example();
    different_category["approved_input"]["category"] = "migration".into();
    assert!(!history_is_eligible(&different_category));
    let mut different_repo = example();
    different_repo["private_task"]["repo"] = "r2".into();
    assert!(!history_is_eligible(&different_repo));
}

fn advice_has_support(fixture: &Value) -> bool {
    let input = &fixture["approved_input"];
    let advice = &fixture["example_advice"];
    let required: BTreeSet<_> = fixture["private_task"]["criteria"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect();
    let citations = advice["evidence_ids"].as_array().unwrap();
    required == keys(&input["criteria"])
        && required == keys(&advice["checks"])
        && !citations.is_empty()
        && citations
            .iter()
            .all(|id| input["prior_facts"].get(id.as_str().unwrap()).is_some())
}

#[test]
fn advice_preserves_checks_and_treats_the_prior_filter_as_an_open_question() {
    let sample = example();
    assert!(advice_has_support(&sample));
    let advice = &sample["example_advice"];
    let brief = advice["brief"].as_str().unwrap();
    assert!(brief.contains("0017") && brief.contains("Lee, Sam"));
    assert!(!brief.contains("cancelled"));
    assert!(advice["questions"][0]
        .as_str()
        .unwrap()
        .contains("excluded"));
}

#[test]
fn missing_criteria_or_fabricated_references_fail_the_contract() {
    let mut incomplete = example();
    incomplete["example_advice"]["checks"]
        .as_object_mut()
        .unwrap()
        .remove("keep_id");
    assert!(!advice_has_support(&incomplete));
    let mut unsupported = example();
    unsupported["example_advice"]["evidence_ids"] = json!(["f1", "f404"]);
    assert!(!advice_has_support(&unsupported));
}
