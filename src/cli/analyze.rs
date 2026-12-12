//! Read one turn from a file or a pipe and present the same analysis either way.
use super::output;
use anyhow::{ensure, Context, Result};
use leanhop::Analysis;
use std::{
    fs::File,
    io::{self, BufReader},
    path::PathBuf,
};
#[derive(clap::Args)]
pub(super) struct Analyze {
    /// Saved JSONL file. Omit to read a pipeline from stdin.
    file: Option<PathBuf>,
    /// Open the report in your browser.
    #[arg(long)]
    open: bool,
    #[arg(long, value_parser = leanhop::adapters::SUPPORTED_AGENTS)]
    agent: String,
    #[arg(long, default_value = "local")]
    task: String,
    /// Count one developer prompt.
    #[arg(long)]
    submitted: bool,
    /// Also save the standalone HTML dashboard to a new file.
    #[arg(short, long)]
    out: Option<PathBuf>,
    /// Emit the full task as JSON on stdout.
    #[arg(long)]
    json: bool,
}

impl Analyze {
    pub(super) fn execute(self) -> Result<()> {
        let Self {
            file,
            open,
            task,
            agent,
            submitted,
            out,
            json,
        } = self;
        let analysis = match file {
            Some(path) => leanhop::analyze(
                &task,
                &agent,
                submitted,
                BufReader::new(
                    File::open(&path).with_context(|| format!("read {}", path.display()))?,
                ),
            )?,
            None => {
                use std::io::IsTerminal;
                ensure!(
                    !io::stdin().is_terminal(),
                    "provide a saved JSONL file or pipe one agent invocation into this command"
                );
                leanhop::analyze(&task, &agent, submitted, io::stdin().lock())?
            }
        };
        if open || out.is_some() {
            output::html(out, open, &analysis.html())?;
        }
        if json {
            println!("{}", serde_json::to_string_pretty(analysis.task())?);
        } else {
            print_summary(&task, &analysis);
        }
        Ok(())
    }
}

fn print_summary(task: &str, analysis: &Analysis) {
    let t = &analysis.turn;
    let count = |v: Option<u64>| v.map_or_else(|| "unknown".to_owned(), |n| n.to_string());
    println!("{task} · {} · {} · model {}", t.agent, t.status, t.model);
    println!(
        "Tokens  {} input · {} output · {} workflow",
        count(t.input),
        count(t.output),
        count(analysis.workflow_tokens)
    );
    println!(
        "Activity  {} developer hops · {} tool completions · {} edits · {} gaps",
        u8::from(t.hop),
        t.tools,
        t.edits,
        analysis.gaps
    );
    if analysis.workflow_tokens.is_none() {
        println!("Incomplete coverage. No workflow total can be inferred.");
    }
}
