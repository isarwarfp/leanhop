//! Render a saved session, team summary or synthetic demo.
use super::{output, teams};
use anyhow::{ensure, Result};
use leanhop::{parse_stream, reconstruct, Store};
use serde_json::json;
use std::{fs::File, io::BufReader, path::PathBuf};

#[derive(clap::Args)]
pub(super) struct Demo {
    /// Save the demo here without launching a browser.
    #[arg(short, long)]
    out: Option<PathBuf>,
}

impl Demo {
    pub(super) fn execute(self) -> Result<()> {
        let Self { out } = self;
        let rows = reconstruct(&leanhop::demo::events()?, true)?;
        let open = out.is_none();
        output::html(out, open, &leanhop::dashboard(&rows, "Synthetic demo"))?;
        Ok(())
    }
}

#[derive(clap::Args)]
pub(super) struct Report {
    #[arg(long, conflicts_with_all = ["demo", "json"])]
    team: bool,
    #[arg(long)]
    task: Option<String>,
    #[arg(long, conflicts_with = "demo")]
    input: Option<PathBuf>,
    #[arg(long)]
    demo: bool,
    #[arg(long)]
    private: bool,
    #[arg(long)]
    json: bool,
    #[arg(short, long)]
    out: PathBuf,
}

impl Report {
    pub(super) fn execute(self) -> Result<()> {
        let Self {
            task,
            input,
            demo,
            private,
            json,
            out,
            team,
        } = self;
        let mut events = if demo {
            leanhop::demo::events()?
        } else if let Some(file) = input {
            parse_stream(BufReader::new(File::open(file)?))?
        } else {
            Store::connect()?.load(task.as_deref(), private)?
        };
        events.retain(|e| task.as_ref().is_none_or(|t| t == &e.task));
        ensure!(
            task.is_none() || !events.is_empty(),
            "no events for the requested task"
        );
        let rows = reconstruct(&events, private || demo)?;
        let mode = if demo {
            "Synthetic demo"
        } else if private {
            "Private history"
        } else {
            "Local report"
        };
        let stats = if team {
            Some(teams::request("stats", json!({}))?)
        } else {
            None
        };
        let data = if json {
            serde_json::to_string_pretty(&rows)?
        } else {
            leanhop::report::dashboard_with_team(&rows, mode, stats.as_ref())
        };
        output::save(&out, &data)?;
        eprintln!("{} tasks → {}", rows.len(), out.display());

        Ok(())
    }
}
