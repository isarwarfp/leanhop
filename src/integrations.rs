use crate::Event;
use anyhow::{anyhow, ensure, Context, Result};
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{json, Value};
use sha2::Sha256;
use std::process::Command;

fn git(args: &[&str]) -> Result<String> {
    let out = Command::new("git").args(args).output()?;
    ensure!(
        out.status.success(),
        "Git operation failed. Check checkout and object availability"
    );
    Ok(String::from_utf8(out.stdout)?)
}
pub fn baseline() -> Result<(String, bool)> {
    let head = git(&["rev-parse", "--verify", "HEAD"])?;
    let status = git(&["status", "--porcelain", "--untracked-files=normal"])?;
    Ok((head.trim().into(), status.is_empty()))
}
fn is_sha(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|c| c.is_ascii_hexdigit())
}
pub fn checkpoint(start: &Event, revision: &str, commit: bool) -> Result<Event> {
    let base = start.field("base");
    ensure!(
        is_sha(base) && start.data["clean"] == true && start.data["compare"] == true,
        "comparison requires an opted-in clean Git baseline"
    );
    let key = std::env::var("LEANHOP_KEY").context("comparison needs LEANHOP_KEY")?;
    ensure!(
        key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid comparison key"
    );
    let mut tag = Hmac::<Sha256>::new_from_slice(key.as_bytes()).unwrap();
    tag.update(format!("leanhop-key-v1\0{}", start.task).as_bytes());
    let key_ref = crate::hex(&tag.finalize().into_bytes());
    let mut args = vec![
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        "--unified=0",
        base,
    ];
    if commit {
        ensure!(is_sha(revision), "expected commit id");
        args.push(revision)
    }
    args.push("--");
    let patch = git(&args)?;
    let mut complete =
        commit || git(&["ls-files", "--others", "--exclude-standard", "--", ":/"])?.is_empty();
    let mut path = "";
    let mut hunk = false;
    let mut keys = vec![];
    let (mut adds, mut deletes) = (0, 0);
    for line in patch.lines() {
        if line.starts_with("diff --git ") {
            path = line;
            hunk = false;
            continue;
        }
        if line.starts_with("@@ ") {
            hunk = true;
            continue;
        }
        if !hunk {
            if line.starts_with("Binary files")
                || line.starts_with("Submodule ")
                || line.contains("160000") && line.starts_with("index ")
            {
                complete = false
            }
            continue;
        }
        if !(line.starts_with('+') || line.starts_with('-')) || line[1..].trim().is_empty() {
            continue;
        }
        if line.starts_with('+') {
            adds += 1
        } else {
            deletes += 1
        }
        if keys.len() >= 50000 {
            complete = false;
            continue;
        }
        let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).unwrap();
        mac.update(format!("leanhop-v1\0{}\0{path}\0{line}", start.task).as_bytes());
        keys.push(crate::hex(&mac.finalize().into_bytes()));
    }
    Ok(Event::new(
        &start.task,
        "checkpoint.recorded",
        json!({"revision":revision,"base":base,"complete":complete,"keys":keys,"key_ref":key_ref,"added":adds,"removed":deletes}),
    ))
}
fn jira_text(v: &Value, s: &mut String) {
    if let Some(t) = v.as_str().or(v["text"].as_str()) {
        s.push_str(t);
        s.push(' ')
    }
    if let Some(items) = v["content"].as_array() {
        for i in items {
            jira_text(i, s)
        }
    }
}
pub fn jira(site: &str, key: &str, custom: Option<&str>) -> Result<String> {
    ensure!(
        site.ends_with(".atlassian.net")
            && site
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c)),
        "expected a Jira Cloud hostname"
    );
    ensure!(
        key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'),
        "invalid ticket"
    );
    let mut fields = "summary,description,updated".to_string();
    if let Some(f) = custom {
        ensure!(
            f.starts_with("customfield_") && f[12..].bytes().all(|c| c.is_ascii_digit()),
            "invalid custom field"
        );
        fields.push(',');
        fields.push_str(f)
    }
    use base64::Engine;
    let token = std::env::var("LEANHOP_JIRA_TOKEN")
        .context("set LEANHOP_JIRA_TOKEN to a Jira API token")?;
    let email = std::env::var("LEANHOP_JIRA_EMAIL").context("set LEANHOP_JIRA_EMAIL")?;
    let auth = base64::engine::general_purpose::STANDARD.encode(format!("{email}:{token}"));
    let v: Value = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .get(&format!("https://{site}/rest/api/3/issue/{key}"))
        .query("fields", &fields)
        .set("Authorization", &format!("Basic {auth}"))
        .call()
        .map_err(|_| anyhow!("Jira request failed. Check read permission and site"))?
        .into_json()?;
    let mut s = String::new();
    for field in ["summary", "description"].into_iter().chain(custom) {
        jira_text(&v["fields"][field], &mut s)
    }
    ensure!(!s.is_empty(), "no readable fields");
    Ok(s)
}

fn github(path: &str, pages: bool) -> Result<Value> {
    let mut cmd = Command::new("gh");
    cmd.args(["api", path]);
    if pages {
        cmd.args(["--paginate", "--slurp"]);
    }
    let out = cmd.output()?;
    ensure!(out.status.success(), "gh api failed. Check GitHub access");
    Ok(serde_json::from_slice(&out.stdout)?)
}
pub fn pull(start: &Event, repo: &str, number: u64) -> Result<Vec<Event>> {
    ensure!(
        repo.split('/').count() == 2
            && repo.split('/').all(|s| !s.is_empty()
                && s != ".."
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))),
        "expected owner/repo"
    );
    let path = format!("repos/{repo}/pulls/{number}");
    let p = github(&path, false)?;
    let pages = github(&format!("{path}/reviews?per_page=100"), true)?;
    let task = &start.task;
    let mut events = vec![Event::new(
        task,
        "pr.linked",
        json!({"repo":repo,"pr":number,"head":p["head"]["sha"],"base":p["base"]["sha"],"opened_at":p["created_at"]}),
    )];
    for page in pages.as_array().context("missing review pages")? {
        for r in page.as_array().context("invalid review page")? {
            let mut e = Event::new(
                task,
                "review.recorded",
                json!({"pr":number,"review":r["id"].to_string(),"state":r["state"],"commit":r["commit_id"]}),
            );
            e.at = r["submitted_at"].as_str().and_then(|s| s.parse().ok());
            e.actor = "reviewer".into();
            events.push(e)
        }
    }
    if p["merged"] == true {
        let sha = p["merge_commit_sha"]
            .as_str()
            .filter(|s| is_sha(s))
            .context("missing merge object")?;
        let head = &p["head"]["sha"];
        let parents = git(&["show", "-s", "--format=%P", sha]).unwrap_or_default();
        let parents: Vec<_> = parents.split_whitespace().collect();
        let comparable =
            parents.len() == 2 && parents[0] == start.field("base") && parents[1] == head;
        let mut e = Event::new(
            task,
            "pr.merged",
            json!({"pr":number,"result":sha,"head":head,"base":parents.first()}),
        );
        e.at = p["merged_at"].as_str().and_then(|s| s.parse().ok());
        events.push(e);
        if comparable && start.data["compare"] == true {
            events.push(checkpoint(start, sha, true)?);
        }
    }
    for e in &mut events {
        e.source = "github".into()
    }
    Ok(events)
}
