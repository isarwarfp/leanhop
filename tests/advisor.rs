#![cfg(feature = "full")]

use leanhop::{advisor, parse_stream, reconstruct, Event};
use serde_json::{json, Value};

#[test]
fn matching_work_respects_task_and_time_boundaries() {
    let mut input = parse_stream(include_bytes!("../examples/orders.jsonl").as_slice()).unwrap();
    let mut next = Event::new(
        "new",
        "task.started",
        json!({"repo":"r1","category":"data_export"}),
    );
    next.at = Some("2026-12-03T08:00:00Z".parse().unwrap());
    next.received = next.at.unwrap();
    input.push(next);
    let tasks = reconstruct(&input, false).unwrap();
    let facts = advisor::evidence(&tasks, &tasks[0], 5);
    assert_eq!(facts["prior"].as_array().unwrap().len(), 1);
    assert!(advisor::rules(&facts)[0].contains("comma_in_name"));
    assert!(!facts.to_string().contains("orders"));
    let mut before = tasks[0].clone();
    before["at"] = json!("2026-12-01T09:18:00Z");
    assert_eq!(advisor::evidence(&tasks, &before, 5)["prior"], json!([]));
}
#[test]
fn bad_profiles_and_fabricated_evidence_are_rejected() {
    let mut p = json!({"protocol":"openai_chat","data":"approved_summary","base_url":"https://unexpected.invalid/v1","model":"small","api_key_env":"LEANHOP_ADVISOR_KEY"});
    assert!(advisor::endpoint(&p, None).is_err());
    p["base_url"] = json!("http://127.0.0.1:11434/v1");
    assert!(advisor::endpoint(&p, None).is_err());
    let out = json!({"brief":"test","checks":["case"],"questions":[],"evidence_ids":["f99"]});
    assert!(advisor::validate(&out, &json!({"prior":[{"ref":"f1"}]})).is_err());
}
#[test]
fn unsupported_savings_are_not_advice() {
    let out = json!({"brief":"This guarantees 60% savings","checks":["case"],"questions":[],"evidence_ids":[]});
    assert!(advisor::validate(&out, &json!({"prior":[]})).is_err());
}

#[test]
#[ignore = "uses one isolated local HTTP endpoint"]
fn mock_chat_completion_has_no_agent_context() {
    use tiny_http::{Response, Server};
    let server = Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://{}/v1", server.server_addr());
    let thread = std::thread::spawn(move || {
        let mut req = server
            .recv_timeout(std::time::Duration::from_secs(8))
            .unwrap()
            .unwrap();
        assert_eq!(req.url(), "/v1/chat/completions");
        assert!(!req.headers().iter().any(|h| h.field.equiv("Authorization")));
        let body: Value = serde_json::from_reader(req.as_reader()).unwrap();
        assert_eq!(body["model"], "local-demo");
        assert_eq!(body["max_tokens"], 400);
        assert_eq!(
            body["messages"][1]["content"],
            json!({"goal":"preserve ids","prior":[]}).to_string()
        );
        let advice = json!({"brief":"test leading zeros","checks":["ID stays 001"],"questions":[],"evidence_ids":[]});
        let response = json!({"choices":[{"message":{"content":advice.to_string()}}],"usage":{"prompt_tokens":42,"completion_tokens":12}});
        req.respond(Response::from_string(response.to_string()))
            .unwrap()
    });
    let profile = json!({"protocol":"openai_chat","base_url":base,"model":"local-demo","data":"approved_summary"});
    let (advice, usage) = advisor::ask(
        &profile,
        &json!({"max_input_tokens":2400,"max_output_tokens":400}),
        &json!({"goal":"preserve ids","prior":[]}),
        None,
    )
    .unwrap();
    assert_eq!(advice["brief"], "test leading zeros");
    assert_eq!(usage["prompt_tokens"], 42);
    thread.join().unwrap()
}
