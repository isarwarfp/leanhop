use leanhop::{parse_stream, reconstruct, Event};
use serde_json::{json, Value};
fn events() -> Vec<Event> {
    parse_stream(include_bytes!("../examples/orders.jsonl").as_slice()).unwrap()
}
fn path(es: &[Event]) -> Value {
    reconstruct(es, false).unwrap()[0]["trajectory"].clone()
}

#[test]
fn separates_linked_correction_from_scope() {
    let p = path(&events());
    assert_eq!(p["peak_turn"], 2);
    assert_eq!(p["nodes"][1]["label"], "Correction");
    assert_eq!(p["nodes"][1]["link"], "e12");
    assert_eq!(p["linked_tokens"], 6000);
    assert_eq!(p["nodes"][2]["label"], "Scope change");
    assert_eq!(p["nodes"][2]["link"], "e22");
    assert_eq!(p["checks"], json!(["e11", "e19"]));
    assert!(p["plan"][0].as_str().unwrap().contains("comma_in_name"));
    assert!(p["plan"][1].as_str().unwrap().contains("scope"));
}
#[test]
fn chronology_alone_is_not_causal() {
    let mut es = events();
    es.iter_mut().find(|e| e.id == "e12").unwrap().refs.clear();
    let p = path(&es);
    assert_eq!(p["nodes"][1]["label"], "After correction");
    assert_eq!(p["linked_turns"], 0);
    assert_eq!(p["linked_tokens"], Value::Null);
}
#[test]
fn mixed_scope_and_correction_are_not_billed_as_pure_correction() {
    let mut input = events();
    let prompt = input
        .iter_mut()
        .filter(|e| e.kind == "prompt.submitted")
        .nth(1)
        .unwrap();
    prompt.data["classification"] = json!("scope_change");
    let trajectory = path(&input);
    assert_eq!(trajectory["nodes"][1]["label"], "Mixed change");
    assert_eq!(trajectory["linked_turns"], 0);
    assert!(trajectory["linked_tokens"].is_null());
    assert_eq!(trajectory["observed_tokens"], 10000);
}

#[test]
fn missing_usage_is_not_a_free_correction() {
    let mut es = events();
    es.retain(|e| e.id != "e16");
    let p = path(&es);
    assert_eq!(p["linked_turns"], 1);
    assert!(p["linked_tokens"].is_null());
    assert_eq!(p["peak_turn"], 1);
    assert_eq!(p["observed_tokens"], 4000);
}
