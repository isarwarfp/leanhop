#![cfg(feature = "full")]

use leanhop::{Event, Store};
use serde_json::json;
use uuid::Uuid;
#[test]
#[ignore = "requires a disposable PostgreSQL instance and LEANHOP_KEY"]
fn transactions_replay_deletion_and_protected_content() {
    let mut db = Store::connect().unwrap();
    db.init().unwrap();
    db.init().unwrap();
    let id = Uuid::new_v4().to_string();
    assert!(!db.has_events(&id).unwrap());
    assert!(db.task_start(&id).is_err());
    let mut e = Event::new(
        &id,
        "task.started",
        json!({"repo":"shop","private":true,"extra":"private-canary"}),
    )
    .user(Some("private-canary".into()));
    assert_eq!(db.append(&[e.clone(), e.clone()]).unwrap(), 1);
    assert_eq!(db.append(&[e.clone()]).unwrap(), 0);
    assert!(db.has_events(&id).unwrap());
    let start = db.task_start(&id).unwrap();
    assert_eq!(start.id, e.id);
    assert_eq!(start.field("repo"), "shop");
    assert!(start.text.is_none());
    assert!(start.data.get("extra").is_none());
    let safe = db.load(Some(&id), false).unwrap();
    assert!(safe[0].text.is_none());
    assert!(!serde_json::to_string(&safe).unwrap().contains("canary"));
    assert_eq!(db.load(Some(&id), true).unwrap()[0].text, e.text);
    e.data["repo"] = json!("conflicting");
    assert!(db
        .append(&[
            Event::new(&id, "turn.ended", json!({})).with_turn("s", "t"),
            e.clone()
        ])
        .is_err());
    assert_eq!(db.load(Some(&id), false).unwrap().len(), 1);
    let second = Event::new(&id, "task.started", json!({"repo":"unrelated"}));
    assert!(
        db.append(&[second]).is_err(),
        "a concurrent start must not overwrite an existing baseline"
    );
    db.forget(&id).unwrap();
    assert!(db.load(Some(&id), false).unwrap().is_empty());
    assert!(!db.has_events(&id).unwrap());
    assert!(db.task_start(&id).is_err());
    assert!(db.append(&[e]).is_err());
}
#[test]
#[ignore = "requires an isolated local database"]
fn concurrent_capture_retries_share_one_receipt_and_distinct_turns_survive() {
    use leanhop::adapters::Capture;
    let id = Uuid::new_v4().to_string();
    let mut store = Store::connect().unwrap();
    store.init().unwrap();
    store
        .append(&[Event::new(&id, "task.started", json!({}))])
        .unwrap();
    let make = |n| {
        let input = json!({"type":"turn.completed","usage":{"input_tokens":60,"output_tokens":n}})
            .to_string();
        Capture::from_log(&id, "codex", None, true, input.as_bytes()).unwrap()
    };
    let writes: usize = std::thread::scope(|s| {
        let workers = (0..4)
            .map(|_| {
                s.spawn(|| {
                    let mut db = Store::connect().unwrap();
                    db.append_capture(&make(5), "capture-1").unwrap()
                })
            })
            .collect::<Vec<_>>();
        workers.into_iter().map(|w| w.join().unwrap()).sum()
    });
    assert_eq!(writes, 5);
    assert!(store.append_capture(&make(6), "capture-1").is_err());
    let total = |db: &mut Store| {
        leanhop::reconstruct(&db.load(Some(&id), false).unwrap(), false).unwrap()[0]
            ["workflow_tokens"]
            .clone()
    };
    assert_eq!(total(&mut store), 65);
    assert_eq!(store.append_capture(&make(5), "capture-2").unwrap(), 5);
    assert_eq!(total(&mut store), 130);
    store.forget(&id).unwrap();
    assert!(store.append_capture(&make(5), "capture-2").is_err());
}

#[test]
#[ignore = "uses the isolated team tables"]
fn team_invites_are_single_use_and_cross_team_access_is_rejected() {
    use leanhop::team::*;
    let mut db = Store::connect().unwrap();
    db.init().unwrap();
    let team = Uuid::new_v4().to_string();
    let other = Uuid::new_v4().to_string();
    let mut tokens = vec![];
    for member in ["a", "b", "c", "x"] {
        let invitation =
            invite(&mut db, if member == "x" { &other } else { &team }, member).unwrap();
        let reg = operation(&mut db, &invitation, "/register", b"").unwrap();
        assert!(operation(&mut db, &invitation, "/register", b"").is_err());
        tokens.push(reg["member_token"].as_str().unwrap().to_string());
    }
    let submit = |db: &mut Store, index: usize, id: &str| {
        let body = json!({"work":id,"category":"feature","merged":true,"hops":2,"tokens":1000,"checks":1,"passed":1,"corrections":1});
        operation(db, &tokens[index], "/share", body.to_string().as_bytes())
    };
    let stats = |db: &mut Store, index: usize| {
        operation(db, &tokens[index], "/stats", b"").unwrap()["categories"].clone()
    };
    submit(&mut db, 0, "w1").unwrap();
    submit(&mut db, 0, "w1").unwrap();
    assert!(submit(&mut db, 1, "w1").is_err());
    submit(&mut db, 1, "w2").unwrap();
    assert_eq!(stats(&mut db, 0), json!([]));
    submit(&mut db, 2, "w3").unwrap();
    assert_eq!(stats(&mut db, 0)[0]["tasks"], 3);
    assert_eq!(stats(&mut db, 3), json!([]));
    revoke(&mut db, &team, "b").unwrap();
    assert!(submit(&mut db, 1, "w2").is_err());
    assert_eq!(stats(&mut db, 0), json!([]));
    for m in ["a", "c"] {
        revoke(&mut db, &team, m).unwrap()
    }
    revoke(&mut db, &other, "x").unwrap();
}
#[test]
fn incomplete_task_does_not_contribute_misleading_total() {
    let t =
        json!({"category":"api","turns":[{"input":5,"output":2}],"gaps":0,"usage_complete":false});
    assert_eq!(
        leanhop::team::summary(&t, "demo".into()).unwrap().tokens,
        None
    );
}

#[test]
#[ignore = "uses an isolated local database"]
fn prompt_tips_only_count_merged_tasks_in_the_selected_project_and_category() {
    let mut store = Store::connect().unwrap();
    store.init().unwrap();
    let repo = Uuid::new_v4().to_string();
    for i in 0..4 {
        let task = Uuid::new_v4().to_string();
        let mut items = vec![
            Event::new(
                &task,
                "task.started",
                json!({"repo":if i==1{"another"}else{&repo},"category":if i==2{"feature"}else{"bug_fix"}}),
            ),
            Event::new(
                &task,
                "check.finished",
                json!({"name":"secret-check","result":"fail"}),
            ),
            Event::new(
                &task,
                "check.finished",
                json!({"name":"secret-check","result":"fail"}),
            ),
            Event::new(
                &task,
                "requirement.recorded",
                json!({"revision":2,"reason":"scope_change"}),
            ),
        ];
        if i != 3 {
            items.push(Event::new(&task, "pr.merged", json!({"pr":123})));
        }
        store.append(&items).unwrap();
    }
    let h = store.prompt_history(&repo, "bug_fix").unwrap();
    assert_eq!(
        (h.merged, h.with_failed_check, h.with_scope_change),
        (1, 1, 1)
    );
    let s = leanhop::prompt::suggest("Fix parser", "bug_fix", h);
    assert!(s.candidate.contains("which cases"));
    assert!(!serde_json::to_string(&s).unwrap().contains("secret-check"));
}
