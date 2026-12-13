//! A foreground watcher avoids inbound webhooks, CI secrets and unattended background installs.
use super::tracking::endpoint;
use anyhow::{ensure, Context, Result};
use leanhop::tracking::{
    github::{Outcome, PullRequest},
    Run,
};
use serde_json::json;
use std::{path::PathBuf, time::Duration};

#[derive(clap::Args)]
pub(super) struct Conclude {
    #[arg(long)]
    vault: PathBuf,
    /// Exact GitHub OWNER/REPO of the base repository.
    #[arg(long)]
    repo: String,
    #[arg(long)]
    pr: u64,
    /// Full expected final PR branch SHA, before squash or rebase.
    #[arg(long)]
    head: String,
    /// Stay in the foreground and recheck an open PR every minute.
    #[arg(long)]
    watch: bool,
    /// Fetch a missing public GitHub merge object without updating the checkout.
    #[arg(long)]
    fetch: bool,
    /// Opt in to a single model attempt on first verified delivery.
    #[arg(long)]
    model: Option<String>,
    /// Include private excerpts for a local model and a full vault only.
    #[arg(long, requires = "model")]
    with_text: bool,
    #[cfg(feature = "postgres")]
    /// Store the statistics and an encrypted proposal reference in local PostgreSQL.
    #[arg(long)]
    postgres: bool,
}
impl Conclude {
    /// Release the vault between polls so editor hooks can continue recording.
    pub fn execute(self) -> Result<()> {
        let pr = PullRequest::new(&self.repo, self.pr, &self.head)?;
        let run = Run::load(&self.vault)?;
        ensure!(
            !self.with_text || run.events()[0].data["artifact"].is_string(),
            "private analysis requires a full vault"
        );
        drop(run);
        let merge = loop {
            match pr.check()? {
                Outcome::Open if self.watch => std::thread::sleep(Duration::from_secs(60)),
                Outcome::Open => {
                    println!("{}", json!({"state":"open","concluded":false}));
                    return Ok(());
                }
                Outcome::Closed => {
                    println!(
                        "{}",
                        json!({"state":"closed_without_merge","concluded":false})
                    );
                    return Ok(());
                }
                Outcome::Merged(m) => break m,
            }
        };
        let mut run = Run::load(&self.vault)?;
        let first = run.merge(merge, self.fetch)?;
        if run.proposal().is_none() {
            run.optimize(None, &endpoint(), false)?;
        }
        let result = if first && self.model.is_some() {
            run.optimize(self.model.as_deref(), &endpoint(), self.with_text)
        } else {
            Ok(())
        };
        #[cfg(feature = "postgres")]
        if self.postgres {
            run.sync()?;
        }
        let row = leanhop::reconstruct(run.events(), false)?.remove(0);
        println!(
            "{}",
            serde_json::to_string_pretty(
                &json!({"state":"merged","new":first,"stats":row["conclusion"],"proposal":run.proposal()})
            )?
        );
        result.context(
            "merge saved. Review the rules fallback and explicitly retry the model with optimize",
        )
    }
}
