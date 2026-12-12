use leanhop::{
    parse_stream,
    report::{distance, reconstruct},
    Event,
};
use serde_json::json;
#[test]
fn duplicates_count_and_empty_patches_have_no_distance() {
    assert_eq!(distance(&json!(["a", "a"]), &json!(["a"])), Some(0.5));
    assert_eq!(distance(&json!([]), &json!([])), None);
}
#[test]
fn dismissal_or_different_head_does_not_count_as_approval() {
    let mut input = parse_stream(include_bytes!("../examples/orders.jsonl").as_slice()).unwrap();
    let approve = input.iter_mut().find(|e| e.id == "e33").unwrap();
    approve.data["commit"] = json!("H1");
    assert_eq!(reconstruct(&input, false).unwrap()[0]["approved"], false);
    let mut e = Event::new(
        "orders",
        "review.recorded",
        json!({"state":"DISMISSED","pr":42,"review":"rev2","commit":"H2"}),
    );
    e.received = input.last().unwrap().received;
    e.at = None;
    input.iter_mut().find(|e| e.id == "e33").unwrap().data["commit"] = json!("H2");
    input.push(e);
    assert_eq!(reconstruct(&input, false).unwrap()[0]["approved"], false);
}
#[test]
fn missing_approval_identity_is_not_evidence() {
    let mut events = parse_stream(include_bytes!("../examples/orders.jsonl").as_slice()).unwrap();
    for e in &mut events {
        e.data.as_object_mut().unwrap().remove("pr");
    }
    assert_eq!(reconstruct(&events, false).unwrap()[0]["approved"], false)
}
#[test]
#[cfg(feature = "full")]
fn real_git_changed_lines_match_the_landed_patch_without_leaking_source() {
    use std::{fs, process::Command};
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&dir).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&dir)
            .args([
                "-c",
                "user.name=LeanHop Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-b", "main"]);
    fs::write(dir.join("notes"), "initial\n").unwrap();
    git(&["add", "notes"]);
    git(&["commit", "-m", "base"]);
    let base = git(&["rev-parse", "HEAD"]);
    let start = Event::new(
        "t",
        "task.started",
        json!({"base":base,"clean":true,"compare":true}),
    );
    std::env::set_var("LEANHOP_KEY", leanhop::store::new_key());
    let cwd = std::env::current_dir().unwrap();
    std::env::set_current_dir(&dir).unwrap();
    fs::write("notes", "private-canary\n").unwrap();
    let before = leanhop::integrations::checkpoint(&start, "turn", false).unwrap();
    assert_eq!(before.data["added"], 1);
    assert_eq!(before.data["removed"], 1);
    assert!(!before.data.to_string().contains("private-canary"));
    git(&["commit", "-am", "change"]);
    let after =
        leanhop::integrations::checkpoint(&start, &git(&["rev-parse", "HEAD"]), true).unwrap();
    assert_eq!(
        distance(&before.data["keys"], &after.data["keys"]),
        Some(0.0)
    );
    fs::write("untracked", "a").unwrap();
    assert_eq!(
        leanhop::integrations::checkpoint(&start, "turn", false)
            .unwrap()
            .data["complete"],
        false
    );
    std::env::set_current_dir(cwd).unwrap();
    fs::remove_dir_all(dir).unwrap();
}
