//! One set of task and history options for every transport.
mod conclude;
mod mcp;
mod output;
mod reports;
mod sidecar;
mod tracking;

use anyhow::{ensure, Context, Result};
use clap::{Args, Parser, Subcommand};
use leanhop::{Assistant, History, MAX_BYTES};
use std::fs::File;
use std::io::{self, BufReader, IsTerminal, Read};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    version,
    about,
    after_help = "Try: leanhop assist --demo\nPipe: leanhop assist --task task.json --format prompt < request.txt"
)]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Explicitly send an encrypted, completed vault to an S3-compatible destination.
    Archive {
        #[arg(long)]
        vault: PathBuf,
        #[arg(long)]
        to: String,
        #[arg(long)]
        endpoint: Option<String>,
    },
    /// Record editor observations and independent Git checkpoints from JSON Lines.
    Record(tracking::Record),
    /// List saved events or decrypt one selected artifact for local review.
    Inspect(tracking::Inspect),
    /// Check a GitHub PR and conclude only after a verified merge.
    Conclude(conclude::Conclude),
    /// Propose a shorter execution path from a completed task.
    Optimize(tracking::Optimize),
    /// Measure token use and compare paired prompts in an offline report.
    Report(reports::Report),
    /// Preview advice or write a prompt for any coding agent. Reads stdin.
    Assist {
        #[command(flatten)]
        source: Inputs,
        /// Choose a local explanation, agent text, combined prompt or structured preview.
        #[arg(long, value_enum, default_value = "preview")]
        format: output::Format,
        /// Review interactively, then write the prompt. Press Enter to decline.
        #[arg(long, conflicts_with_all=["format","approve"])]
        confirm: bool,
    },
    /// Return approved context to a UserPromptSubmit hook. Default is silent.
    Hook(Inputs),
    /// Work alongside your coding agent and answer its MCP context requests.
    Mcp(Inputs),
}

#[derive(Args)]
struct Inputs {
    /// Use the bundled supplier example with fictional approved history.
    #[arg(long, conflicts_with_all=["task","history","memory"])]
    demo: bool,
    /// Path to a trusted JSON brief. Only include wording approved for your agent.
    #[arg(long, value_name = "FILE")]
    task: Option<PathBuf>,
    /// An optional JSON list of reviewed project lessons. Only use a trusted file.
    #[arg(long, value_name = "FILE")]
    memory: Option<PathBuf>,
    /// Read a local LeanHop event export (JSON Lines).
    #[arg(long, value_name = "JSONL")]
    history: Option<PathBuf>,
    /// Read matching history from a local database via LEANHOP_DATABASE_URL.
    #[cfg(feature = "postgres")]
    #[arg(long,conflicts_with_all=["demo","history"])]
    postgres: bool,
    /// Release only the exact prompt and context pair reviewed locally. Omit to keep output unchanged.
    #[arg(long, value_name = "REVIEW_ID")]
    approve: Option<String>,
    /// Maximum added context in UTF-8 bytes, including labels. Zero disables additions.
    #[arg(long, default_value_t = 512)]
    max_bytes: usize,
}

impl Inputs {
    /// Load only the source the operator chose. Never discover files from the checkout.
    fn load(&self) -> Result<Assistant> {
        ensure!(
            self.max_bytes <= MAX_BYTES,
            "--max-bytes cannot exceed {MAX_BYTES}"
        );
        if self.demo {
            return Assistant::demo();
        }
        let path = self
            .task
            .as_ref()
            .context("choose --task FILE or try --demo")?;
        let body = bounded(File::open(path).context("open task file")?, 65_536)?;
        let task = serde_json::from_slice(&body).map_err(|e| {
            anyhow::anyhow!(
                "invalid task JSON at line {}, column {}. See examples/suppliers.json",
                e.line(),
                e.column()
            )
        })?;
        let mut history = History::default();
        #[cfg(feature = "postgres")]
        if self.postgres {
            history = History::from_postgres(&task)?;
        }
        if let Some(path) = &self.history {
            history = History::from_jsonl(BufReader::new(
                File::open(path).context("open history file")?,
            ))?;
        }
        let assistant = Assistant::new(task, history)?;
        let Some(path) = &self.memory else {
            return Ok(assistant);
        };
        let body = bounded(File::open(path).context("open project memory")?, 262_144)?;
        assistant.with_memory(serde_json::from_slice(&body).map_err(|e| {
            anyhow::anyhow!(
                "invalid memory JSON at line {}, column {}",
                e.line(),
                e.column()
            )
        })?)
    }
}

/// Read one framed input without allocating unbounded memory.
fn bounded(reader: impl Read, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= limit, "input exceeds {limit} bytes");
    Ok(bytes)
}

/// Interactive use reads one line. Pipelines preserve all original whitespace.
fn prompt(sample: bool) -> Result<String> {
    let stdin = io::stdin();
    if stdin.is_terminal() {
        if sample {
            return Ok(output::SAMPLE.into());
        }
        eprintln!("Type a prompt and press Enter.");
        let mut line = String::new();
        stdin.read_line(&mut line)?;
        return Ok(line.trim_end_matches(['\n', '\r']).to_owned());
    }
    let bytes = bounded(stdin.lock(), 65_536)?;
    if sample && bytes.is_empty() {
        return Ok(output::SAMPLE.into());
    }
    String::from_utf8(bytes).context("prompt must be UTF-8")
}

/// Match submissions only. A missing database, malformed request or empty decision must not block chat.
fn hook(source: &Inputs) -> Option<serde_json::Value> {
    let bytes = bounded(io::stdin().lock(), 262_144).ok()?;
    let approval = source.approve.as_deref()?;
    let request: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    if request["hook_event_name"] != "UserPromptSubmit" {
        return None;
    }
    let text = request["prompt"].as_str()?;
    let preview = source.load().ok()?.assist(text, source.max_bytes).ok()?;
    let context = preview.approved_context(text, Some(approval));
    (!context.is_empty()).then(|| {
        serde_json::json!({"hookSpecificOutput":{
            "hookEventName":"UserPromptSubmit","additionalContext":context
        }})
    })
}

/// Keep all three interfaces on the same local decision engine.
pub fn run() -> Result<()> {
    match Cli::parse().command {
        Action::Archive {
            vault,
            to,
            endpoint,
        } => leanhop::tracking::Run::load(&vault)?.archive(&to, endpoint.as_deref()),
        Action::Conclude(args) => args.execute(),
        Action::Record(args) => args.execute(),
        Action::Inspect(args) => args.execute(),
        Action::Optimize(args) => args.execute(),
        Action::Report(report) => report.execute(),
        Action::Assist {
            source,
            format,
            confirm,
        } => {
            let engine = source.load()?;
            if confirm {
                ensure!(
                    io::stdin().is_terminal() && io::stderr().is_terminal(),
                    "--confirm requires a terminal for input and review"
                );
            }
            let sample = source.demo
                && !confirm
                && matches!(format, output::Format::Preview | output::Format::Json);
            let text = prompt(sample)?;
            let result = engine.assist(&text, source.max_bytes)?;
            if confirm {
                return output::confirm(&text, &result);
            }
            output::write(
                format,
                &text,
                &result,
                source.demo,
                source.approve.as_deref(),
            )
        }
        Action::Hook(source) => {
            println!("{}", hook(&source).unwrap_or_else(|| serde_json::json!({})));
            Ok(())
        }
        Action::Mcp(source) => {
            ensure!(
                source.max_bytes <= MAX_BYTES,
                "--max-bytes cannot exceed {MAX_BYTES}"
            );
            let mut service = sidecar::Sidecar::start(source);
            mcp::serve(io::stdin().lock(), io::stdout().lock(), &mut service)
        }
    }
}

/// Validate option names and feature-specific conflicts in every CLI build.
#[test]
fn cli_contract() {
    use clap::CommandFactory;
    Cli::command().debug_assert();
}
