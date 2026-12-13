//! Offline reports never call an agent or write to project history.
use anyhow::{ensure, Context, Result};
use leanhop::{dashboard, parse_stream, reconstruct, report::compare};
use std::{
    fs::File,
    io::{BufReader, Write},
    path::PathBuf,
};

#[derive(clap::Args)]
#[command(group(clap::ArgGroup::new("source").required(true).multiple(false)))]
pub(super) struct Report {
    /// Use fictional tasks, including matched prompt comparisons.
    #[arg(long, group = "source")]
    demo: bool,
    /// Read a recorded task without embedding private prompts or patches.
    #[arg(long, group = "source")]
    vault: Vec<PathBuf>,
    /// Include sensitive prompt text from a full vault in this export.
    #[arg(long, requires = "vault")]
    show_prompts: bool,
    /// Include the private generated conclusion without revealing the recorded prompts.
    #[arg(long, requires = "vault")]
    show_conclusion: bool,
    /// Read normalized LeanHop 0.1 JSON Lines.
    #[arg(long, group = "source")]
    input: Option<PathBuf>,
    /// Read an existing local event table without fetching encrypted text.
    #[cfg(feature = "postgres")]
    #[arg(long, group = "source")]
    postgres: bool,
    /// Limit the report to a single task ID.
    #[arg(long, conflicts_with = "pairs")]
    task: Option<String>,
    /// Match baseline and assisted run IDs using an explicit JSON manifest.
    #[arg(long, conflicts_with = "demo")]
    pairs: Option<PathBuf>,
    /// Write task rows as JSON instead of offline HTML.
    #[arg(long)]
    json: bool,
    /// Create a new local file. Existing reports are never overwritten.
    #[arg(short, long)]
    out: PathBuf,
}

impl Report {
    /// Load a bounded snapshot and keep the same privacy policy across both output formats.
    pub(super) fn execute(self) -> Result<()> {
        let mut proposals = std::collections::BTreeMap::new();
        let mut events = if self.demo {
            let mut events = leanhop::demo::events()?;
            events.extend(parse_stream(
                include_bytes!("../../examples/trials.jsonl").as_slice(),
            )?);
            events
        } else if !self.vault.is_empty() {
            let mut selected = Vec::new();
            for path in self.vault {
                let run = leanhop::tracking::Run::load(&path)?;
                let id = run.events()[0].task.clone();
                ensure!(
                    proposals.insert(id, run.proposal().cloned()).is_none(),
                    "vault task IDs must be distinct"
                );
                selected.extend(run.for_report(self.show_prompts)?);
                ensure!(selected.len() <= 10_000, "select fewer vaults");
            }
            selected
        } else if let Some(input) = self.input {
            let file = File::open(input)?;
            ensure!(
                file.metadata()?.len() <= 64 * 1024 * 1024,
                "split exports larger than 64 MiB"
            );
            leanhop::report::from_jsonl(BufReader::new(file), self.task.as_deref())?
        } else {
            #[cfg(feature = "postgres")]
            {
                leanhop::report::from_postgres(self.task.as_deref())?
            }
            #[cfg(not(feature = "postgres"))]
            {
                anyhow::bail!("choose --input or --demo")
            }
        };
        if let Some(id) = &self.task {
            events.retain(|e| &e.task == id);
        }
        ensure!(!events.is_empty(), "no events matched the report");
        let mut rows = reconstruct(&events, self.demo || self.show_prompts)?;
        drop(events);
        if self.show_prompts || self.show_conclusion {
            for row in &mut rows {
                if let Some(Some(proposal)) = row["id"].as_str().and_then(|id| proposals.get(id)) {
                    row["trajectory"]["proposal"] = proposal.clone();
                }
            }
        }
        let pairs = if let Some(path) = self.pairs {
            Some(super::bounded(File::open(path)?, 1_048_576)?)
        } else if self.demo && self.task.is_none() {
            Some(include_bytes!("../../examples/pairs.json").to_vec())
        } else {
            None
        };
        if let Some(pairs) = pairs {
            let manifest: Vec<_> =
                serde_json::from_slice(&pairs).context("invalid comparison manifest")?;
            ensure!(!manifest.is_empty(), "empty comparison manifest");
            compare(&mut rows, &manifest)?;
        }
        let mode = if self.demo {
            "Synthetic demo"
        } else if self.show_prompts {
            "Private prompts"
        } else if self.show_conclusion {
            "Private conclusion"
        } else {
            "Local report"
        };
        let data = if self.json {
            serde_json::to_string_pretty(&rows)?
        } else {
            dashboard(&rows, mode)
        };
        let mut out = File::options();
        out.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            out.mode(0o600);
        }
        out.open(&self.out)
            .context("choose a new output file")?
            .write_all(data.as_bytes())?;
        eprintln!("{} tasks → {}", rows.len(), self.out.display());
        Ok(())
    }
}
