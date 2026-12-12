//! Explicit read-only pull request refresh using the authenticated gh CLI.
use super::git::{checkpoint, git, is_sha};
use crate::Event;
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::process::Command;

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
