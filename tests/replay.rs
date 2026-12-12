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
