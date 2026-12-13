#![cfg(all(unix, feature = "cli"))]
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
};
use uuid::Uuid;

struct Trial {
    dir: PathBuf,
    repo: PathBuf,
    vault: PathBuf,
}
impl Trial {
    /// Start a real throwaway repository without global hooks, user data or remote access.
    fn new(mode: &str) -> Self {
        let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let repo = dir.join("repo");
        fs::create_dir_all(&repo).unwrap();
        let t = Self {
            vault: dir.join("vault"),
            repo,
            dir,
        };
        t.git(&["init", "-q"]);
        t.edit("fn prior() {}\n");
        t.commit();
        let result = t
            .command("record")
            .args([
                "--privacy",
                mode,
                "--task",
                concat!(env!("CARGO_MANIFEST_DIR"), "/examples/suppliers.json"),
                "--agent",
                "test",
            ])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(result.status.success(), "{:?}", result.stderr);
        t
    }
    /// Use a fixed test-only secret in the CLI subprocess.
    fn command(&self, action: &str) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_leanhop"));
        c.current_dir(&self.repo)
            .args([action, "--vault"])
            .arg(&self.vault)
            .env("LEANHOP_KEY", "ab".repeat(32))
            .env_remove("LEANHOP_MODEL_KEY")
            .env_remove("LEANHOP_DATABASE_URL")
            .env_remove("LEANHOP_MODEL_URL");
        c
    }
    /// Invoke Git only in a freshly initialized repository.
    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .current_dir(&self.repo)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?}", out.stderr);
        String::from_utf8(out.stdout).unwrap().trim().into()
    }
    /// Commit only the synthetic fixtures in this temporary directory.
    fn commit(&self) -> String {
        self.git(&["add", "."]);
        self.git(&["commit", "-qm", "fixture"]);
        self.git(&["rev-parse", "HEAD"])
    }
    /// Replace a file before Git has a chance to see its intermediate versions.
    fn edit(&self, source: &str) {
        fs::write(self.repo.join("lib.rs"), source).unwrap();
    }
    /// Simulate a short-lived editor hook invocation.
    fn send(&self, msg: Value, hook: bool) -> Output {
        let mut cmd = self.command("record");
        if hook {
            cmd.arg("--claude-hook");
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{msg}").unwrap();
        child.wait_with_output().unwrap()
    }
    /// Persist one boundary, requiring successful acknowledgement.
    fn record(&self, msg: Value) {
        let result = self.send(msg, false);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    /// Inspect a selected artifact or the public index.
    fn inspect(&self, args: &[&str]) -> String {
        let result = self.command("inspect").args(args).output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout).unwrap()
    }
    /// Generate a JSON report from the saved encrypted vault.
    fn report(&self) -> Value {
        let path = self.dir.join("report.json");
        let out = self
            .command("report")
            .args(["--json", "-o"])
            .arg(&path)
            .output()
            .unwrap();
        assert!(out.status.success());
        let rows: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        rows[0].clone()
    }
}
impl Drop for Trial {
    /// Remove only this test's private directory.
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Prove exact retrieval after a rewrite and reference-only storage of committed code.
#[test]
fn recover_overwritten_edits_and_reuse_git() {
    let t = Trial::new("full");
    let base = t.git(&["rev-parse", "HEAD"]);
    t.record(json!({"event":"prompt","text":"private task text"}));
    t.edit("fn prior() {}\nfn discarded() {}\n");
    t.record(json!({"event":"checkpoint"}));
    let count = || fs::read_dir(t.vault.join("objects")).unwrap().count();
    let before = count();
    t.record(json!({"event":"checkpoint"}));
    assert_eq!(before, count());
    t.edit("fn prior() {}\nfn intermediate() {}\n");
    t.record(json!({"event":"end","response":"private reply","input":60,"output":40}));
    assert_eq!(t.git(&["rev-parse", "HEAD"]), base);
    assert_eq!(t.git(&["diff", "--cached"]), "");
    assert!(t.inspect(&["--event", "4"]).contains("discarded"));
    assert_eq!(t.inspect(&["--event", "2"]), "private task text");
    t.record(json!({"event":"prompt","text":"revise","classification":"correction"}));
    fs::write(t.repo.join("new.rs"), "fn check() {}\n").unwrap();
    t.record(json!({"event":"checkpoint"}));
    let commit = t.commit();
    t.record(json!({"event":"end","input":25,"output":10,"commit":commit,"external_ref":"prior-tool-42"}));
    t.record(json!({"event":"accept","commit":commit}));
    let report = t.report();
    assert_eq!(report["workflow_tokens"], 135);
    assert_eq!(report["status"], "Accepted");
    assert_eq!(report["approved"], Value::Null);
    assert_eq!(report["turns"][1]["distance"], 0.);
    assert_eq!(report["turns"][0]["snapshots"], 3);
    assert_eq!(report["trajectory"]["linked_tokens"], 35);
    let list = report["events"].as_array().unwrap();
    let imported = list
        .iter()
        .find(|e| e["data"]["external_ref"] == "prior-tool-42")
        .unwrap();
    assert!(imported["data"]["patch_ref"].is_null());
    assert_eq!(imported["data"]["revision"], commit);
    assert_eq!(
        list.iter().find(|e| e["data"]["files"] == 2).unwrap()["data"]["distance_ppm"],
        0
    );
    assert!(!report.to_string().contains("private task text"));
    assert!(!report.to_string().contains("discarded"));
    assert!(!t.inspect(&["--evidence"]).contains("private reply"));
    assert!(t
        .inspect(&["--evidence", "--with-text"])
        .contains("private reply"));
    assert!(t.git(&["status", "--porcelain"]).is_empty());
}

/// Metadata capture never retains patch bytes or prompt bodies.
#[test]
fn metadata_and_invalid_inputs() {
    let t = Trial::new("metadata");
    assert!(!t.send(json!({"event":"end"}), false).status.success());
    t.record(json!({"event":"prompt","text":"secret"}));
    assert!(!t
        .send(json!({"event":"checkpoint","commit":"--help"}), false)
        .status
        .success());
    t.edit("fn other() {}\n");
    t.record(json!({"event":"end","response":"answer"}));
    assert_eq!(fs::read_dir(t.vault.join("objects")).unwrap().count(), 0);
    let r = t.report();
    assert!(r["workflow_tokens"].is_null());
    assert!(r["turns"][0]["distance"].is_null());
    assert!(!t
        .command("inspect")
        .env("LEANHOP_KEY", "aa".repeat(32))
        .output()
        .unwrap()
        .status
        .success());
}

/// Distinct sessions must not share a task. Claude events never receive context.
#[test]
fn editor_hook_and_tamper_detection() {
    let t = Trial::new("changes");
    let hook = |name: &str, session: &str| {
        t.send(json!({"hook_event_name":name,"session_id":session,"cwd":t.repo,"prompt":"private text","last_assistant_message":"done"}),true)
    };
    assert_eq!(hook("UserPromptSubmit", "first").stdout, b"{}\n");
    assert!(!hook("Stop", "second").stderr.is_empty());
    t.edit("fn replacement() {}\n");
    assert_eq!(hook("PostToolUse", "first").stdout, b"{}\n");
    assert_eq!(hook("Stop", "first").stdout, b"{}\n");
    assert!(t.inspect(&["--event", "4"]).contains("replacement"));
    let r = t.report();
    assert!(r["workflow_tokens"].is_null());
    assert_eq!(r["turns"][0]["snapshots"], 2);
    assert!(!t
        .command("inspect")
        .args(["--event", "2"])
        .output()
        .unwrap()
        .status
        .success());
    let file = t.vault.join("index.lh");
    let mut bytes = fs::read(&file).unwrap();
    bytes[20] ^= 1;
    fs::write(file, bytes).unwrap();
    assert!(!t.command("inspect").output().unwrap().status.success());
}

/// Activated replay handles older local revisions without treating import latency as work.
#[test]
fn historical_commits_do_not_duplicate_source() {
    let mut t = Trial::new("metadata");
    let base = t.git(&["rev-parse", "HEAD"]);
    t.edit("fn imported_code() {}\n");
    let id = t.commit();
    t.vault = t.dir.join("replay");
    let start = t
        .command("record")
        .args([
            "--base",
            &base,
            "--task",
            concat!(env!("CARGO_MANIFEST_DIR"), "/examples/suppliers.json"),
            "--privacy",
            "changes",
        ])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(start.status.success());
    t.record(json!({"event":"prompt","text":"historical"}));
    assert!(!t.send(json!({"event":"end"}), false).status.success());
    t.record(json!({"event":"end","commit":id}));
    t.record(json!({"event":"accept","commit":id}));
    let row = t.report();
    assert!(row["wall"].is_null() && row["turns"][0]["seconds"].is_null());
    assert_eq!(row["turns"][0]["distance"], 0.);
    assert!(row["events"][4]["data"]["patch_ref"].is_null());
    assert!(t.inspect(&["--event", "4"]).contains("imported_code"));
}

/// Multi-chunk text is recoverable even when the scoring limit is exceeded.
#[test]
fn large_patch_and_excluded_path() {
    let t = Trial::new("changes");
    t.record(json!({"event":"prompt","text":"bulk change"}));
    t.edit(&"change\n".repeat(51000));
    t.record(json!({"event":"checkpoint"}));
    assert_eq!(
        t.inspect(&["--event", "4"]).matches("+change").count(),
        51000
    );
    fs::write(t.repo.join(".env"), "sensitive").unwrap();
    t.record(json!({"event":"end"}));
    assert!(!t
        .command("inspect")
        .args(["--event", "5"])
        .output()
        .unwrap()
        .status
        .success());
    let r = t.report();
    assert!(r["events"][4]["data"]["fingerprints"].is_null());
    assert_eq!(r["events"][5]["data"]["complete"], false);
}

/// Serve filtered GitHub CLI replies without contacting a remote or reading credentials.
fn github(t: &Trial, pull: Value, reviews: Value) -> Command {
    use std::os::unix::fs::PermissionsExt;
    let gh = t.dir.join("gh");
    fs::write(
        &gh,
        format!(
            r#"#!/bin/sh
set -eu
[ -z "${{LEANHOP_KEY:-}}" ] && [ -z "${{LEANHOP_MODEL_KEY:-}}" ] || exit 2
[ "$1 $2 $3 $4 $5" = "api --hostname github.com --method GET" ] || exit 3
case "$6" in
  repos/test/demo/pulls/42) echo '{pull}' ;;
  repos/test/demo/pulls/42/reviews*) echo '{reviews}' ;;
  *) exit 4 ;;
esac
"#
        ),
    )
    .unwrap();
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o700)).unwrap();
    let mut cmd = t.command("conclude");
    cmd.env("PATH", format!("{}:/usr/bin:/bin", t.dir.display()))
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .args(["--repo", "test/demo", "--pr", "42"]);
    cmd
}

/// Test the canonical GitHub merge shape after the gh field projection.
fn merged(head: &str, result: &str) -> Value {
    json!({"number":42,"repo":"Test/Demo","state":"closed","head":head,
     "result":result,"merged":true,"merged_at":chrono::Utc::now()})
}

/// An open PR, closed rejection or synthetic preview SHA must never finalize a task.
#[test]
fn github_requires_a_consistent_merge_and_the_pinned_head() {
    let t = Trial::new("changes");
    let base = t.git(&["rev-parse", "HEAD"]);
    t.record(json!({"event":"prompt","text":"edit"}));
    t.edit("fn proposed() {}\n");
    let head = t.commit();
    t.record(json!({"event":"end"}));
    let mut pull = merged(&head, &head);
    pull["merged"] = json!(false);
    pull["merged_at"] = Value::Null;
    for state in ["open", "closed"] {
        pull["state"] = json!(state);
        let out = github(&t, pull.clone(), json!([]))
            .args(["--head", &head])
            .output()
            .unwrap();
        assert!(out.status.success());
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stdout).unwrap()["concluded"],
            false
        );
    }
    for (name, value) in [
        ("repo", json!("other/demo")),
        ("number", json!(43)),
        ("head", json!(base)),
        ("merged_at", Value::Null),
        ("result", json!("a".repeat(40))),
        ("state", json!("open")),
    ] {
        let mut bad = merged(&head, &head);
        bad[name] = value;
        assert!(!github(&t, bad, json!([]))
            .args(["--head", &head])
            .output()
            .unwrap()
            .status
            .success());
    }
    assert!(!t.command("optimize").output().unwrap().status.success());
    assert!(t.report()["conclusion"].is_null());
    assert!(leanhop::tracking::github::PullRequest::new("org/../repo", 1, &head).is_err());
}

/// A squash commit has a distinct SHA. Use the actual result even if the PR head differs.
#[test]
fn squash_merge_is_idempotent_and_compares_the_result() {
    let t = Trial::new("changes");
    let base = t.git(&["rev-parse", "HEAD"]);
    t.record(json!({"event":"prompt","text":"write code"}));
    t.edit("fn prior() {}\nfn draft() {}\n");
    t.record(json!({"event":"end","input":90,"output":10}));
    t.record(json!({"event":"prompt","text":"fix","classification":"correction"}));
    t.edit("fn prior() {}\nfn ready() {}\n");
    t.record(json!({"event":"end","input":20,"output":10}));
    let head = t.commit();
    t.git(&["checkout", "--detach", &base]);
    t.edit("fn prior() {}\nfn ready() {}\nfn extra() {}\n");
    let result = t.commit();
    let now = chrono::Utc::now();
    let reviews = json!([{"id":11,"state":"APPROVED","commit_id":base,"submitted_at":now},
        {"id":12,"state":"DISMISSED","commit_id":head,"submitted_at":now}]);
    let pull = merged(&head, &result);
    for first in [true, false] {
        let out = github(&t, pull.clone(), reviews.clone())
            .args(["--head", &head])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{:?}",
            String::from_utf8_lossy(&out.stderr)
        );
        let answer: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(answer["new"], first);
        assert_eq!(answer["stats"]["correction_tokens"], 30);
    }
    let row = t.report();
    assert_eq!(row["status"], "Merged");
    assert_eq!(row["approved"], false);
    assert_eq!(row["conclusion"]["workflow_tokens"], 130);
    assert_eq!(row["conclusion"]["patch"]["last_distance"], 0.5);
    assert_eq!(row["turns"][0]["unmatched_lines"], 1);
    assert_eq!(row["turns"][1]["unmatched_lines"], 0);
    assert_eq!(row["reviews"], 2);
    assert_eq!(
        row["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "pr.merged")
            .count(),
        1
    );
}

/// Never assign a merge to another task merely because both branches share an ancestor.
#[test]
fn missing_usage_and_mismatched_task_head() {
    let t = Trial::new("metadata");
    t.record(json!({"event":"prompt","text":"edit"}));
    t.edit("fn final_version() {}\n");
    let head = t.commit();
    t.record(json!({"event":"end"}));
    t.edit("fn another_task() {}\n");
    let unrelated = t.commit();
    assert!(!github(&t, merged(&unrelated, &unrelated), json!([]))
        .args(["--head", &unrelated])
        .output()
        .unwrap()
        .status
        .success());
    let approval =
        json!([{"id":5,"state":"APPROVED","commit_id":head,"submitted_at":chrono::Utc::now()}]);
    let out = github(&t, merged(&head, &head), approval)
        .args(["--head", &head])
        .output()
        .unwrap();
    assert!(out.status.success());
    let row = t.report();
    assert_eq!(row["approved"], true);
    assert!(row["conclusion"]["workflow_tokens"].is_null());
    assert!(row["conclusion"]["patch"]["last_distance"].is_null());
}

/// Serve one bounded Chat Completions response and check that default summaries omit prompt text.
fn model_response(turn: usize) -> (String, std::thread::JoinHandle<()>) {
    use std::io::{BufRead, BufReader, Read};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://{}/v1/chat/completions",
        server.local_addr().unwrap()
    );
    let thread = std::thread::spawn(move || {
        let (mut client, _) = server.accept().unwrap();
        client
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(&client);
        let mut length = None;
        loop {
            let mut line = String::new();
            assert!(reader.read_line(&mut line).unwrap() > 0);
            if line == "\r\n" {
                break;
            }
            if let Some(size) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = Some(size.trim().parse::<usize>().unwrap());
            }
        }
        let mut request = vec![0; length.unwrap()];
        reader.read_exact(&mut request).unwrap();
        let body: Value = serde_json::from_slice(&request).unwrap();
        let evidence: Value =
            serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(evidence["stats"]["outcome"], "Merged");
        assert!(!evidence.to_string().contains("PRIVATE"));
        let answer = json!({"summary":"One turn delivered","prompt":"Ask for a failing example","requirements":"Confirm scope","efficiency":"Measure reruns","steps":["Run the regression check"],"turns":[turn]});
        let reply=json!({"choices":[{"message":{"content":answer.to_string()}}],"usage":{"prompt_tokens":12,"completion_tokens":9}}).to_string();
        write!(client,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",reply.len()).unwrap();
    });
    (url, thread)
}

/// A failed model cannot unmerge, claim savings, or silently retry. Explicit retries cost tokens.
#[test]
#[ignore = "uses a disposable loopback HTTP listener"]
fn model_failure_retry_and_duplicate_merge() {
    let t = Trial::new("full");
    t.record(json!({"event":"prompt","text":"PRIVATE"}));
    t.edit("fn ready() {}\n");
    let head = t.commit();
    t.record(json!({"event":"end","input":110,"output":25}));
    let pull = merged(&head, &head);
    let conclude = || {
        let mut cmd = github(&t, pull.clone(), json!([]));
        cmd.args(["--head", &head, "--model", "fixture"]);
        cmd
    };
    let (url, server) = model_response(55);
    let bad = conclude().env("LEANHOP_MODEL_URL", &url).output().unwrap();
    assert!(!bad.status.success());
    server.join().unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&bad.stdout).unwrap()["proposal"]["source"],
        "rules"
    );
    let (url, server) = model_response(1);
    let ok = t
        .command("optimize")
        .args(["--model", "fixture"])
        .env("LEANHOP_MODEL_URL", &url)
        .output()
        .unwrap();
    assert!(ok.status.success());
    server.join().unwrap();
    let replay = conclude().env("LEANHOP_MODEL_URL", &url).output().unwrap();
    assert!(replay.status.success());
    let value: Value = serde_json::from_slice(&replay.stdout).unwrap();
    assert_eq!(value["new"], false);
    assert_eq!(value["stats"]["workflow_tokens"], 177);
    assert_eq!(value["proposal"]["summary"], "One turn delivered");
    assert!(!t.report().to_string().contains("One turn delivered"));
    assert!(t
        .inspect(&["--lesson", "1"])
        .contains("Run the regression check"));
}

/// Keep case stats idempotent and private proposals outside PostgreSQL.
#[cfg(feature = "postgres")]
#[test]
#[ignore = "uses LEANHOP_TEST_DATABASE_URL with a disposable PostgreSQL schema"]
fn stored_conclusion_matches_the_vault() {
    let t = Trial::new("full");
    let url = std::env::var("LEANHOP_TEST_DATABASE_URL").unwrap();
    let mut db = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    let schema = format!("lh_case_{}", Uuid::new_v4().simple());
    db.batch_execute(&format!(
        "CREATE SCHEMA {schema}; SET search_path TO {schema}"
    ))
    .unwrap();
    t.record(json!({"event":"prompt","text":"PRIVATE"}));
    t.edit("fn ready() {}\n");
    let head = t.commit();
    t.record(json!({"event":"end","input":110,"output":25}));
    let pull = merged(&head, &head);
    for _ in 0..2 {
        let out = github(&t, pull.clone(), json!([]))
            .args(["--head", &head, "--postgres"])
            .env(
                "LEANHOP_DATABASE_URL",
                format!("{url} options='-c search_path={schema}'"),
            )
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let row = db
        .query_one("SELECT stats,proposal_ref FROM leanhop_conclusions", &[])
        .unwrap();
    let stats: Value = row.get(0);
    assert_eq!(stats, t.report()["conclusion"]);
    assert!(!stats.to_string().contains("PRIVATE"));
    assert_eq!(row.get::<_, String>(1).len(), 64);
    db.batch_execute(&format!("DROP SCHEMA {schema} CASCADE"))
        .unwrap();
}

/// Replay code without inventing timestamps, token counters, prompts or developer hops.
#[test]
fn revision_only_has_no_prompt() {
    let mut t = Trial::new("changes");
    let base = t.git(&["rev-parse", "HEAD"]);
    t.edit("fn imported_code() {}\n");
    let id = t.commit();
    let msg = json!({"event":"revision","commit":id});
    assert!(!t.send(msg.clone(), false).status.success());
    t.vault = t.dir.join("replay");
    let out = t
        .command("record")
        .args([
            "--base",
            &base,
            "--task",
            concat!(env!("CARGO_MANIFEST_DIR"), "/examples/suppliers.json"),
            "--privacy",
            "changes",
        ])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success());
    t.record(msg);
    t.record(json!({"event":"accept","commit":id}));
    let row = t.report();
    assert!(row["hops"].is_null() && row["prompts"].is_null());
    assert!(row["wall"].is_null() && row["workflow_tokens"].is_null());
    assert_eq!(row["trajectory"]["nodes"][0]["label"], "Git revision");
    assert_eq!(row["turns"][0]["distance"], 0.);
}
