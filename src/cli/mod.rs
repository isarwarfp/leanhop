//! Command routing. Offline commands never open a database connection.
mod advice;
mod analyze;
mod bridge;
mod capture;
mod editor;
mod links;
mod output;
mod reports;
mod tasks;
mod teams;

use anyhow::{ensure, Result};
use clap::{Parser, Subcommand};
use leanhop::{parse_stream, store, team, Store};
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    version,
    about,
    before_help = concat!(
        "Start here\n",
        "  leanhop demo                         Open a sample dashboard\n",
        "  leanhop analyze --agent codex --open run.jsonl\n",
        "                                       Inspect your own saved turn"
    )
)]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Suggest a better prompt. Read it on stdin to keep it out of shell history.
    Suggest(editor::Suggest),
    /// Print the setup command or JSON for a coding tool. Never edits settings.
    Connect(editor::Connect),
    /// Serve the read-only suggest_prompt MCP tool over stdio.
    Mcp(editor::Mcp),
    /// Handle a Codex or Claude Code UserPromptSubmit hook without blocking.
    Hook,
    /// Open an offline dashboard with 32 fictional tasks. No setup required.
    Demo(reports::Demo),
    /// Generate a local encryption key. Store it outside the checkout.
    Keygen,
    /// Create or update LeanHop tables on a local PostgreSQL database.
    Init,
    /// Start a task. With --private read its requirement from stdin.
    Start(tasks::Start),
    /// Import normalized events, transactionally and without raw text.
    Import { file: PathBuf },
    /// Execute Codex CLI once, reading the prompt from stdin.
    Run(capture::Run),
    /// Analyze one saved agent invocation on stdin without a database or network.
    Analyze(analyze::Analyze),
    /// Import one agent turn from JSONL on stdin. Set --submitted for a developer turn.
    Capture(capture::Capture),
    /// Record a named acceptance check.
    Check(tasks::Check),
    /// Record a correction or scope change. Private tasks accept details on stdin.
    Note(tasks::Note),
    /// Import selected fields from a Jira Cloud ticket into a private task.
    Jira(links::Jira),
    /// Read PR status and reviews using the authenticated gh CLI.
    Pr(links::Pr),
    /// Suggest a brief from earlier comparable tasks. For AI, supply a reviewed goal via stdin.
    Advise(advice::Advise),
    /// Create a self-contained HTML or JSON report. Use --input for database-free replay.
    Report(reports::Report),
    /// Record whether an identified recommendation was applied, accepted or declined.
    Feedback(advice::Feedback),
    /// Delete the selected task permanently and block re-import.
    Forget {
        task: String,
        #[arg(long)]
        confirm: String,
    },
    /// Create a single-use invitation. The printed token is secret.
    Invite { team: String, member: String },
    /// Remove a team member and their shared summaries.
    Revoke { team: String, member: String },
    /// Serve the local team pilot API.
    TeamServer {
        #[arg(long, default_value_t = 7685)]
        port: u16,
    },
    /// Redeem LEANHOP_TEAM_TOKEN as a one-time invitation.
    Register,
    /// Preview a minimized contribution. Use --send to publish to the local team server.
    Share(teams::Share),
    /// Read eligible team comparisons.
    TeamStats,
}

pub(crate) fn run() -> Result<ExitCode> {
    use Action::*;
    match Cli::parse().command {
        Suggest(cmd) => cmd.execute()?,
        Connect(cmd) => cmd.execute()?,
        Mcp(cmd) => cmd.execute()?,
        Hook => editor::hook(),
        Demo(cmd) => cmd.execute()?,
        Analyze(cmd) => cmd.execute()?,
        Report(cmd) => cmd.execute()?,
        Keygen => println!("{}", store::new_key()),
        Register => teams::register()?,
        TeamStats => teams::stats()?,
        Init => Store::connect()?.init()?,
        Start(cmd) => cmd.execute(&mut Store::connect()?)?,
        Import { file } => {
            let events = parse_stream(BufReader::new(File::open(file)?))?;
            tasks::record(&mut Store::connect()?, &events)?;
        }
        Run(cmd) => return cmd.execute(&mut Store::connect()?),
        Capture(cmd) => cmd.execute(&mut Store::connect()?)?,
        Check(cmd) => cmd.execute(&mut Store::connect()?)?,
        Note(cmd) => cmd.execute(&mut Store::connect()?)?,
        Pr(cmd) => cmd.execute(&mut Store::connect()?)?,
        Jira(cmd) => cmd.execute(&mut Store::connect()?)?,
        Advise(cmd) => cmd.execute(&mut Store::connect()?)?,
        Feedback(cmd) => cmd.execute(&mut Store::connect()?)?,
        Forget { task, confirm } => {
            ensure!(task == confirm, "confirm must match task ID");
            Store::connect()?.forget(&task)?;
        }
        Invite { team, member } => {
            println!("{}", team::invite(&mut Store::connect()?, &team, &member)?)
        }
        Revoke { team, member } => team::revoke(&mut Store::connect()?, &team, &member)?,
        TeamServer { port } => team::serve(&mut Store::connect()?, port)?,
        Share(cmd) => cmd.execute(&mut Store::connect()?)?,
    }
    Ok(ExitCode::SUCCESS)
}

fn stdin_text() -> Result<String> {
    let mut text = String::new();
    io::stdin().take(262145).read_to_string(&mut text)?;
    ensure!(
        text.len() <= 262144 && !text.trim().is_empty(),
        "provide 1–262144 bytes on stdin"
    );
    Ok(text)
}

#[test]
fn command_definitions_are_consistent() {
    use clap::CommandFactory;
    Cli::command().debug_assert();
}
