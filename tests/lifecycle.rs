//! Checks for the synthetic, single-session fixture. No live collector is involved.
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

fn events() -> Vec<Value> {
    include_str!("../examples/orders.jsonl")
        .lines()
        .enumerate()
        .map(|(i, line)| {
            serde_json::from_str(line)
                .unwrap_or_else(|e| panic!("orders.jsonl line {}: {e}", i + 1))
        })
        .collect()
}

fn kind<'a>(events: &'a [Value], name: &'a str) -> impl Iterator<Item = &'a Value> {
    events.iter().filter(move |event| event["kind"] == name)
}

#[test]
fn events_have_unique_ids_and_unambiguous_source_positions() {
    let events = events();
    let mut ids = HashSet::new();
    let mut positions = HashSet::new();
    for event in &events {
        let id = event["id"].as_str().unwrap();
        assert!(!id.is_empty() && ids.insert(id), "bad event ID {id}");
        assert_eq!(event["v"], "0.1");
        assert_eq!(event["task"], "orders");
        assert!(event["data"].is_object());
        let seq = event["seq"].as_u64().unwrap();
        assert!(seq > 0);
        let source = event["source"].as_str().unwrap();
        let stream = event["stream"].as_str().unwrap();
        assert!(
            positions.insert((source, stream, seq)),
            "duplicate position at {id}"
        );
        if !event["turn"].is_null() {
            assert_eq!(event["session"], "s1");
        }
    }
    for event in &events {
        if let Some(refs) = event["refs"].as_array() {
            for id in refs {
                assert!(ids.contains(id.as_str().unwrap()), "missing {id}");
            }
        }
    }
}

#[test]
fn scope_change_does_not_count_as_a_second_correction() {
    let events = events();
    let revisions: Vec<_> = kind(&events, "prompt.submitted")
        .map(|e| e["data"]["revision"].as_u64().unwrap())
        .collect();
    assert_eq!(revisions, [1, 1, 2]);
    let changes: Vec<_> = kind(&events, "requirement.recorded").collect();
    assert_eq!(changes[0]["data"]["criteria"], serde_json::json!(["csv"]));
    assert_eq!(changes[1]["data"]["reason"], "scope_change");
    assert_eq!(changes[1]["data"]["previous"], 1);
    assert_eq!(
        changes[1]["data"]["criteria"],
        serde_json::json!(["csv", "active"])
    );
    assert_eq!(
        kind(&events, "intervention.recorded")
            .filter(|e| e["data"]["classification"] == "correction")
            .count(),
        1
    );
    let attempts: Vec<_> = kind(&events, "check.finished")
        .filter(|e| e["data"]["name"] == "comma_in_name")
        .map(|e| {
            (
                e["data"]["target"].as_str().unwrap(),
                e["data"]["result"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(attempts, [("C1", "fail"), ("C2", "pass"), ("C3", "pass")]);
}

// Only complete, non-overlapping turn counters have meaning in this fixture.
// Unknown usage must remain visible even if other turns have counters.
fn turn_usage(events: &[Value]) -> BTreeMap<&str, Option<u64>> {
    let mut totals: BTreeMap<_, _> = kind(events, "turn.started")
        .map(|e| (e["turn"].as_str().unwrap(), None))
        .collect();
    let mut seen = HashSet::new();
    for e in kind(events, "usage.reported") {
        let d = &e["data"];
        if d["scope"] != "turn" || d["basis"] != "delta" || d["semantics"] != "inclusive_io" {
            continue;
        }
        let turn = e["turn"].as_str().unwrap();
        assert_eq!(d["scope_id"], turn);
        let key = (
            e["source"].as_str().unwrap(),
            e["stream"].as_str().unwrap(),
            e["seq"].as_u64().unwrap(),
        );
        if !seen.insert(key) {
            continue;
        }
        let slot = totals.get_mut(turn).expect("usage requires a known turn");
        assert!(slot.is_none(), "expected one authoritative total per turn");
        *slot = d["input"]
            .as_u64()
            .zip(d["output"].as_u64())
            .map(|(i, o)| i + o);
    }
    totals
}

#[test]
fn usage_matches_the_report_without_assuming_the_requested_model_was_used() {
    let events = events();
    let totals = turn_usage(&events);
    assert_eq!(
        totals,
        BTreeMap::from([("t1", Some(3000)), ("t2", Some(6000)), ("t3", Some(1000))])
    );
    let sum: u64 = totals.values().flatten().sum();
    let share = 100 * totals["t2"].unwrap() / sum;
    let sample =
        leanhop::parse_stream(include_bytes!("../examples/orders.jsonl").as_slice()).unwrap();
    let rows = leanhop::reconstruct(&sample, false).unwrap();
    let report = &rows[0];
    assert_eq!((sum, share), (10_000, 60));
    assert_eq!(report["observed_tokens"], sum);
    assert_eq!(report["turns"][1]["input"], 5000);
    assert_eq!(kind(&events, "model.observed").count(), 0);
    assert_eq!(report["turns"][0]["model"], "Unknown");
}

#[test]
fn replay_and_overlapping_session_totals_do_not_inflate_usage() {
    let mut data = events();
    let original = events();
    let expected = turn_usage(&original);
    let mut duplicate = kind(&data, "usage.reported").next().unwrap().clone();
    data.push(duplicate.clone());
    duplicate["id"] = "session-total".into();
    duplicate["seq"] = 99.into();
    duplicate["data"]["scope"] = "session".into();
    duplicate["data"]["scope_id"] = "s1".into();
    duplicate["data"]["input"] = 8200.into();
    duplicate["data"]["output"] = 1800.into();
    data.push(duplicate);
    data.reverse();
    assert_eq!(turn_usage(&data), expected);
}

#[test]
fn absent_or_partial_counters_are_unknown_while_explicit_zero_is_valid() {
    let mut data = events();
    data.retain(|e| e["id"] != "e8");
    for e in &mut data {
        if e["id"] == "e16" {
            e["data"]["output"] = Value::Null;
        }
        if e["id"] == "e26" {
            e["data"]["input"] = 0.into();
            e["data"]["output"] = 0.into();
        }
    }
    assert_eq!(
        turn_usage(&data),
        BTreeMap::from([("t1", None), ("t2", None), ("t3", Some(0))])
    );
}

#[test]
fn approved_head_and_landed_patch_are_independent_evidence() {
    let events = events();
    let evidence: Value =
        serde_json::from_str(include_str!("../examples/orders-evidence.json")).unwrap();
    let review = kind(&events, "review.recorded")
        .find(|e| e["data"]["state"] == "APPROVED")
        .unwrap();
    let merge = &kind(&events, "pr.merged").next().unwrap()["data"];
    assert_eq!(review["data"]["commit"], merge["head"]);
    assert_ne!(merge["head"], merge["result"]);
    let patches = &evidence["patches"];
    let shipped = patches[merge["result"].as_str().unwrap()]
        .as_array()
        .unwrap();
    assert_eq!(
        patches[merge["head"].as_str().unwrap()].as_array().unwrap(),
        shipped
    );
    for (checkpoint, expected) in [("C1", (3, 7)), ("C2", (5, 6)), ("C3", (6, 6))] {
        let mut remaining = shipped.clone();
        let lines = patches[checkpoint].as_array().unwrap();
        for line in lines {
            if let Some(i) = remaining.iter().position(|x| x == line) {
                remaining.swap_remove(i);
            }
        }
        assert_eq!(
            (
                shipped.len() - remaining.len(),
                lines.len() + remaining.len()
            ),
            expected
        );
    }
}
