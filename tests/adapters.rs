use leanhop::{adapters::Capture, reconstruct};
use serde_json::{json, Value};

fn capture(agent: &str, lines: Vec<Value>, submitted: bool) -> Value {
    let mut c = Capture::start(
        "t",
        agent,
        submitted.then(|| "secret prompt".into()),
        None,
        None,
        false,
    );
    for line in &lines {
        c.observe(line);
    }
    let events = c.finish(true).unwrap();
    let output = reconstruct(&events, true).unwrap().remove(0);
    assert!(!output.to_string().contains("secret"));
    output
}
#[test]
fn codex_protects_text_and_keeps_real_thread_id() {
    let t = capture(
        "codex",
        vec![
            json!({"type":"thread.started","thread_id":"thread-1"}),
            json!({"type":"item.completed","item":{"type":"agent_message","text":"secret reply"}}),
            json!({"type":"turn.completed","usage":{"input_tokens":100,"cached_input_tokens":50,"output_tokens":20}}),
        ],
        true,
    );
    assert_eq!(t["turns"][0]["session"], "thread-1");
    assert_eq!(t["workflow_tokens"], 120);
}
#[test]
fn messages_and_terminal_usage_are_not_summed() {
    let t = capture(
        "claude",
        vec![
            json!({"type":"assistant","message":{"model":"demo","usage":{"input_tokens":900}}}),
            json!({"type":"result","usage":{"input_tokens":25,"output_tokens":5,"cache_creation_input_tokens":50,"cache_read_input_tokens":100}}),
        ],
        true,
    );
    assert_eq!(t["workflow_tokens"], 180);
    assert_eq!(t["turns"][0]["model"], "demo");
    let q = capture(
        "qwen",
        vec![json!({"type":"result","usage":{"prompt_tokens":70,"completion_tokens":12}})],
        true,
    );
    assert_eq!(q["observed_tokens"], 82);
}
#[test]
fn hooks_without_usage_never_invent_totals() {
    let t = capture(
        "cursor",
        vec![
            json!({"hook_event_name":"afterFileEdit","file_path":"secret"}),
            json!({"hook_event_name":"stop"}),
        ],
        false,
    );
    assert_eq!(t["turns"][0]["edits"], 1);
    assert!(t["workflow_tokens"].is_null());
    assert_eq!(t["hops"], 0);
}
#[test]
fn malformed_and_unfinished_input_is_visible() {
    let mut c = Capture::start("t", "codex", None, None, None, false);
    c.read("not-json\n".as_bytes(), false).unwrap();
    let t = reconstruct(&c.finish(true).unwrap(), false)
        .unwrap()
        .remove(0);
    assert_eq!(t["turns"][0]["status"], "incomplete");
    assert_eq!(t["gaps"], 2)
}
#[test]
fn multiple_turns_in_a_single_turn_import_do_not_get_misattributed() {
    let mut c = Capture::start("t", "codex", None, None, None, false);
    for _ in 0..2 {
        c.observe(&json!({"type":"turn.completed","usage":{"input_tokens":8,"output_tokens":2}}))
    }
    assert!(c.finish(true).is_err());
}
