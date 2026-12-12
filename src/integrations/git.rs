//! Compare tracked changes without storing source lines.
use crate::Event;
use anyhow::{ensure, Context, Result};
use hmac::{Hmac, KeyInit, Mac};
use serde_json::json;
use sha2::Sha256;
use std::process::Command;

pub(super) fn git(args: &[&str]) -> Result<String> {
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
pub(super) fn is_sha(s: &str) -> bool {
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
    let signer =
        Hmac::<Sha256>::new_from_slice(key.as_bytes()).context("invalid comparison key")?;
    let mut tag = signer.clone();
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
    let complete =
        commit || git(&["ls-files", "--others", "--exclude-standard", "--", ":/"])?.is_empty();
    let lines = fingerprint(&patch, &start.task, &signer, complete);
    Ok(Event::new(
        &start.task,
        "checkpoint.recorded",
        json!({
            "revision": revision,
            "base": base,
            "complete": lines.complete,
            "keys": lines.keys,
            "key_ref": key_ref,
            "added": lines.added,
            "removed": lines.removed,
        }),
    ))
}

struct PatchLines {
    complete: bool,
    keys: Vec<String>,
    added: usize,
    removed: usize,
}

fn fingerprint(patch: &str, task: &str, signer: &Hmac<Sha256>, mut complete: bool) -> PatchLines {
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
        let mut mac = signer.clone();
        mac.update(format!("leanhop-v1\0{task}\0{path}\0{line}").as_bytes());
        keys.push(crate::hex(&mac.finalize().into_bytes()));
    }
    PatchLines {
        complete,
        keys,
        added: adds,
        removed: deletes,
    }
}
