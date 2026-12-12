use leanhop::{parse_stream, reconstruct, Event};
use serde_json::{json, Value};
fn sample() -> Vec<Event> {
    parse_stream(include_bytes!("../examples/orders.jsonl").as_slice()).unwrap()
}
fn report(events: &[Event]) -> Value {
    reconstruct(events, false).unwrap().remove(0)
}
#[test]
fn replay_twice_and_out_of_order_keeps_totals() {
    let mut input = sample();
    input.extend(sample());
    input.reverse();
    let row = report(&input);
    assert_eq!(row["hops"], 3);
    assert_eq!(row["corrections"], 1);
    assert_eq!(row["approved"], true);
    assert_eq!(row["active"], 660);
    assert_eq!(row["wall"], 1920);
    assert_eq!(row["turns"][1]["input"], 5000);
    assert_eq!(row["observed_tokens"], 10000);
}
#[test]
fn historical_merge_before_capture_has_no_measurable_wall_time() {
    let start = Event::new("backfill", "task.started", json!({}));
    let mut merge = Event::new("backfill", "pr.merged", json!({"pr": 241}));
    let historical = "2021-05-29T22:13:02Z";
    merge.at = Some(historical.parse().unwrap());
    let row = report(&[start.clone(), merge.clone()]);
    assert_eq!(row["status"], "Merged");
    assert_eq!(row["last"], historical);
    assert!(row["wall"].is_null());
    assert!(row["workflow_tokens"].is_null());

    merge.at = start.at;
    assert_eq!(report(&[start, merge])["wall"], 0);
}

#[test]
fn unknown_partial_and_zero_are_distinct() {
    let mut input = sample();
    input.retain(|e| e.id != "e8");
    for e in &mut input {
        if e.id == "e16" {
            e.data["output"] = Value::Null
        }
        if e.id == "e26" {
            e.data["input"] = json!(0);
            e.data["output"] = json!(0)
        }
    }
    let row = report(&input);
    assert!(row["turns"][0]["input"].is_null());
    assert!(row["turns"][1]["input"].is_null());
    assert_eq!(row["observed_tokens"], 0);
    assert!(row["workflow_tokens"].is_null());
}
#[test]
fn advisor_overhead_changes_workflow_usage() {
    let mut input = sample();
    input.push(Event::new(
        "orders",
        "advisor.used",
        json!({"input":900,"output":300}),
    ));
    assert_eq!(report(&input)["workflow_tokens"], 11200);
    input.push(Event::new(
        "orders",
        "advisor.used",
        json!({"status":"unavailable"}),
    ));
    assert!(report(&input)["workflow_tokens"].is_null());
}
#[test]
fn cache_semantics_and_unknown_counters() {
    assert_eq!(
        leanhop::report::tokens(
            &json!({"semantics":"disjoint_cache","cache_read":150,"cache_write":40,"input":10,"output":5})
        ),
        Some((200, 5))
    );
    assert_eq!(
        leanhop::report::tokens(
            &json!({"semantics":"inclusive_io","cache_read":150,"input":200,"output":5})
        ),
        Some((200, 5))
    );
    assert_eq!(
        leanhop::report::tokens(&json!({"input":20,"output":5})),
        None
    );
}

#[test]
fn request_deltas_are_fallbacks_and_ambiguous_totals_stay_unknown() {
    let new = |kind, data| Event::new("one", kind, data).with_turn("s", "t");
    let usage = |scope: &str, id: &str, input| {
        new(
            "usage.reported",
            json!({
                "scope": scope, "scope_id": id, "basis": "delta",
                "semantics": "inclusive_io", "input": input, "output": 1
            }),
        )
    };
    let mut events = vec![
        new("turn.started", json!({})),
        usage("request", "a", 19),
        usage("request", "b", 29),
        new("turn.ended", json!({"status": "completed"})),
    ];
    let from_requests = report(&events);
    assert_eq!(from_requests["workflow_tokens"], 50);
    let requests = from_requests["turns"][0]["requests"].as_array().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[0]["cached"].is_null());
    events.push(usage("request", "a", 19));
    assert!(report(&events)["workflow_tokens"].is_null());
    events.push(usage("turn", "t", 79));
    let from_total = report(&events);
    assert_eq!(from_total["workflow_tokens"], 80);
    assert!(from_total["turns"][0].get("requests").is_none());
    events.push(usage("turn", "t", 99));
    assert!(report(&events)["workflow_tokens"].is_null());
}

#[test]
fn overlapping_agent_sessions_with_the_same_turn_id_stay_separate() {
    use chrono::{Duration, TimeZone, Utc};
    let epoch = Utc.timestamp_opt(1_700_000_000, 0).unwrap();
    let mut events = vec![];
    for (agent, offset, input) in [("codex", 0, 100), ("claude", 5, 200)] {
        let session = agent;
        let mut start = Event::new("one", "session.started", json!({"agent": agent}));
        start.session = Some(session.into());
        start.at = Some(epoch + Duration::seconds(offset));
        events.push(start);
        for (elapsed, kind, data) in [
            (0, "turn.started", json!({})),
            (
                9,
                "usage.reported",
                json!({
                    "scope": "turn", "scope_id": "shared", "basis": "delta",
                    "semantics": "inclusive_io", "input": input, "output": 10
                }),
            ),
            (10, "turn.ended", json!({"status": "completed"})),
        ] {
            let mut event = Event::new("one", kind, data).with_turn(session, "shared");
            event.at = Some(epoch + Duration::seconds(offset + elapsed));
            events.push(event);
        }
    }
    events.reverse();
    let row = report(&events);
    assert_eq!(row["sessions"], 2);
    assert_eq!(row["active"], 15);
    assert_eq!(row["workflow_tokens"], 320);
    assert_eq!(row["turns"][0]["agent"], "codex");
    assert_eq!(row["turns"][1]["agent"], "claude");
    assert_eq!(row["trajectory"]["peak_turn"], 2);
}
