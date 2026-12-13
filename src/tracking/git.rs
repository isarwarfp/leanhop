//! Inspect Git without modifying the index, checkout, branches or remote.
use anyhow::{ensure, Context, Result};
use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
};

/// Use a minimal environment. A repository hook must never inherit LeanHop secrets.
fn run(root: &Path, args: &[&str], different: bool) -> Result<Vec<u8>> {
    let mut child = Command::new("git")
        .current_dir(root)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "--no-replace-objects",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "diff.noprefix=false",
            "-c",
            "diff.mnemonicPrefix=false",
        ])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut data = Vec::new();
    child
        .stdout
        .take()
        .unwrap()
        .take(32 * 1024 * 1024 + 1)
        .read_to_end(&mut data)?;
    let status = child.wait()?;
    ensure!(data.len() <= 32 * 1024 * 1024, "diff exceeds 32 MiB");
    ensure!(
        status.success() || (different && status.code() == Some(1)),
        "read-only Git observation failed"
    );
    Ok(data)
}
/// Require a repository root and an immutable clean baseline.
pub fn baseline(root: &Path) -> Result<String> {
    ensure!(
        run(root, &["rev-parse", "--show-prefix"], false)? == b"\n",
        "run at the Git root"
    );
    let id = head(root)?;
    ensure!(clean(root)?, "start with a clean checkout");
    Ok(id)
}
/// Resolve the current commit without interpreting user-supplied revision expressions.
pub fn head(root: &Path) -> Result<String> {
    Ok(
        String::from_utf8(run(root, &["rev-parse", "--verify", "HEAD"], false)?)?
            .trim()
            .to_owned(),
    )
}
/// Include nonignored untracked files when checking whether HEAD represents the workspace.
pub fn clean(root: &Path) -> Result<bool> {
    Ok(run(
        root,
        &["status", "--porcelain", "--untracked-files=normal"],
        false,
    )?
    .is_empty())
}
/// Verify full Git commit IDs from local hooks or external checkpoint integrations.
pub fn verify(root: &Path, base: &str, id: &str) -> Result<()> {
    ensure!(
        id.len() == base.len() && id.bytes().all(|b| b.is_ascii_hexdigit()),
        "use a full local commit ID"
    );
    run(root, &["merge-base", "--is-ancestor", base, id], false)?;
    Ok(())
}
/// Produce a base-relative patch. Git stores committed code. New text files need a separate diff.
pub fn diff(root: &Path, base: &str, commit: Option<&str>) -> Result<Vec<u8>> {
    let common = [
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        "--no-color",
        "--unified=3",
        "--src-prefix=a/",
        "--dst-prefix=b/",
    ];
    let mut args = vec!["diff"];
    args.extend(common);
    args.push(base);
    if let Some(id) = commit {
        verify(root, base, id)?;
        args.push(id);
    }
    args.push("--");
    let mut out = run(root, &args, false)?;
    if commit.is_none() {
        let files = run(
            root,
            &["ls-files", "--others", "--exclude-standard", "-z"],
            false,
        )?;
        for name in files.split(|&v| v == 0).filter(|v| !v.is_empty()) {
            let file = std::str::from_utf8(name).context("non-UTF8 file name")?;
            let path = root.join(file);
            ensure!(
                path.symlink_metadata()?.is_file() && path.canonicalize()?.starts_with(root),
                "unsupported untracked file"
            );
            let mut args = vec!["diff", "--no-index"];
            args.extend(common);
            args.extend(["--", "/dev/null", file]);
            let extra = run(root, &args, true)?;
            ensure!(
                out.len() + extra.len() <= 32 * 1024 * 1024,
                "combined diff exceeds 32 MiB"
            );
            out.extend(extra);
        }
    }
    Ok(out)
}

/// Opt-in public GitHub object fetch. Keep all local refs, FETCH_HEAD and the worktree intact.
pub(super) fn fetch_result(root: &Path, repo: &str, id: &str) -> Result<()> {
    let url = format!("https://github.com/{repo}.git");
    run(
        root,
        &[
            "-c",
            "protocol.allow=never",
            "-c",
            "protocol.https.allow=always",
            "-c",
            "credential.helper=",
            "fetch",
            "--no-tags",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            "--no-auto-maintenance",
            &url,
            id,
        ],
        false,
    )
    .context("fetch failed. Fetch the merge manually for private repositories")?;
    Ok(())
}
