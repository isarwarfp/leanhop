//! Verify a GitHub merge independently of the editor and its untrusted event stream.
use super::{git, Run};
use crate::Event;
use anyhow::{bail, ensure, Context, Result};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::json;
use std::{
    io::Read,
    process::{Command, Stdio},
};

/// An explicit GitHub repository, pull number and immutable final PR head.
pub struct PullRequest {
    repo: String,
    number: u64,
    head: String,
}

#[derive(Deserialize)]
struct Pull {
    number: u64,
    repo: String,
    state: String,
    merged: bool,
    merged_at: Option<DateTime<Utc>>,
    head: String,
    result: Option<String>,
}
#[derive(Deserialize)]
struct Review {
    id: u64,
    state: String,
    commit_id: Option<String>,
    submitted_at: Option<DateTime<Utc>>,
}
/// Only a positive merge result is eligible for a conclusion.
pub enum Outcome {
    Open,
    Closed,
    Merged(Merge),
}
/// Constructed only from GitHub observations, never from editor JSON Lines.
pub struct Merge {
    pull: Pull,
    reviews: Vec<Review>,
}

/// Keep GitHub credentials in gh. Never forward the vault or model credentials.
fn get<T: serde::de::DeserializeOwned>(path: &str, filter: &str) -> Result<T> {
    let mut cmd = Command::new("gh");
    cmd.env_clear()
        .current_dir("/")
        .env("GH_PROMPT_DISABLED", "1");
    for key in ["PATH", "HOME", "GH_CONFIG_DIR", "GH_TOKEN", "GITHUB_TOKEN"] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    let mut child = cmd
        .args([
            "api",
            "--hostname",
            "github.com",
            "--method",
            "GET",
            path,
            "--jq",
            filter,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("install and sign in to the GitHub CLI (gh)")?;
    let mut data = Vec::new();
    child
        .stdout
        .take()
        .unwrap()
        .take(262145)
        .read_to_end(&mut data)?;
    let status = child.wait()?;
    ensure!(
        status.success() && data.len() <= 262144,
        "GitHub read failed. Check gh authentication and pull request access"
    );
    serde_json::from_slice(&data).context("invalid GitHub response")
}
/// Require a canonical GitHub SHA before using it as a Git argument.
fn sha(id: &str) -> bool {
    id.len() == 40
        && id
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
impl PullRequest {
    /// Reject expressions, URLs and ambiguous repository names.
    pub fn new(repo: &str, number: u64, head: &str) -> Result<Self> {
        ensure!(
            repo.len() <= 160
                && repo.split('/').count() == 2
                && repo.split('/').all(|s| !matches!(s, "" | "." | "..")
                    && s.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))),
            "expected OWNER/REPO"
        );
        ensure!(
            number > 0 && sha(head),
            "provide a positive PR number and full lowercase PR head SHA"
        );
        Ok(Self {
            repo: repo.to_lowercase(),
            number,
            head: head.into(),
        })
    }
    /// Poll one exact PR. Ignore the synthetic test merge SHA GitHub exposes while open.
    pub fn check(&self) -> Result<Outcome> {
        let path = format!("repos/{}/pulls/{}", self.repo, self.number);
        let mut p:Pull=get(&path,"{number,repo:.base.repo.full_name,state,merged,merged_at,head:.head.sha,result:.merge_commit_sha}")?;
        ensure!(
            p.number == self.number && p.repo.eq_ignore_ascii_case(&self.repo),
            "unexpected GitHub repository or PR"
        );
        ensure!(
            p.head == self.head,
            "PR head changed. Record the new work and verify the new SHA"
        );
        p.repo = self.repo.clone();
        match (p.state.as_str(), p.merged, p.merged_at) {
            ("open", false, None) => return Ok(Outcome::Open),
            ("closed", false, None) => return Ok(Outcome::Closed),
            ("closed", true, Some(_)) if p.result.as_deref().is_some_and(sha) => {}
            _ => bail!("inconsistent GitHub merge evidence"),
        }
        let mut reviews = Vec::new();
        for page in 1..=20 {
            let rows: Vec<Review> = get(
                &format!("{path}/reviews?per_page=100&page={page}"),
                "[.[] | {id,state,commit_id,submitted_at}]",
            )?;
            let more = rows.len() == 100;
            ensure!(rows.len() <= 100, "invalid review page");
            reviews.extend(rows);
            if !more {
                return Ok(Outcome::Merged(Merge { pull: p, reviews }));
            }
        }
        bail!("too many reviews to verify")
    }
}

impl Run {
    /// Require the last observed turn to match the PR head, even for squash or rebase merges.
    fn verify_head(&self, head: &str) -> Result<()> {
        ensure!(
            !self.active() && self.state.turn > 0 && self.state.base != head,
            "finish the final turn before concluding"
        );
        let last = self
            .events()
            .iter()
            .rev()
            .find(|e| e.kind == "checkpoint.recorded" && e.turn.is_some())
            .context("missing turn checkpoint")?;
        git::verify(&self.state.root, &self.state.base, head)
            .context("PR head must be available locally and descend from the task base")?;
        if last.field("revision") != head {
            ensure!(last.field("revision")=="workspace" && !last.field("stamp").is_empty() &&
            self.checkpoint(Some(head),None)?["stamp"]==last.data["stamp"],"the final checkpoint must match the PR head. Record the final commit before concluding");
        }
        Ok(())
    }

    /// Atomically record a verified outcome once, independently of any later model failure.
    pub fn merge(&mut self, evidence: Merge, fetch: bool) -> Result<bool> {
        let p = evidence.pull;
        let result = p.result.context("missing result SHA")?;
        let at = p.merged_at.context("missing merge timestamp")?;
        if self.state.accepted {
            ensure!(
                self.events().iter().any(|e| e.kind == "pr.merged"
                    && e.field("repo") == p.repo
                    && e.data["pr"] == p.number
                    && e.field("head") == p.head
                    && e.field("result") == result
                    && e.at == Some(at)),
                "this vault already has a different conclusion"
            );
            return Ok(false);
        }
        self.verify_head(&p.head)?;
        let root = &self.state.root;
        if fetch && git::verify(root, &self.state.base, &result).is_err() {
            git::fetch_result(root, &p.repo, &result)?;
        }
        git::verify(root, &self.state.base, &result).context(
            "fetch the merged revision into the local repository first and check task ancestry",
        )?;
        ensure!(result != self.state.base, "unexpected merge result");
        let target = self.checkpoint(Some(&result), None)?;
        let mut pending = Vec::new();
        for review in evidence.reviews {
            let (Some(time), Some(commit)) = (review.submitted_at, review.commit_id) else {
                continue;
            };
            if time > at || review.state == "PENDING" {
                continue;
            }
            ensure!(sha(&commit) && review.id > 0, "invalid GitHub review");
            let mut e = Event::new(
                &self.state.task,
                "review.recorded",
                json!({"pr":p.number,"review":review.id.to_string(),"state":review.state,"commit":commit}),
            );
            e.at = Some(time);
            pending.push(e);
        }
        pending.push(Event::new(
            &self.state.task,
            "checkpoint.recorded",
            target.clone(),
        ));
        let mut event = Event::new(
            &self.state.task,
            "pr.merged",
            json!({"repo":p.repo,"pr":p.number,"head":p.head,"result":result,"base":self.state.base}),
        );
        event.at = Some(at);
        pending.push(event);
        for event in &mut pending {
            event.source = "github".into();
            event.normalize()?;
        }
        let prior = self.state.events.clone();
        let write = (|| {
            self.compare_to(&target)?;
            self.state.events.extend(pending);
            self.state.accepted = true;
            self.save()
        })();
        if let Err(error) = write {
            self.state.events = prior;
            self.state.accepted = false;
            return Err(error);
        }
        Ok(true)
    }
}
