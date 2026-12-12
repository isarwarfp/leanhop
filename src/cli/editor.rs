//! Interactive prompt feedback and editor entry points.
use super::{bridge, stdin_text};
use anyhow::Result;
use std::io;

pub(super) fn hook() {
    let input = stdin_text().unwrap_or_default();
    println!("{}", bridge::hook(&input));
}

#[derive(clap::Args)]
pub(super) struct Connect {
    #[arg(value_parser = ["codex", "claude", "cursor", "hook", "mcp"])]
    client: String,
}

impl Connect {
    pub(super) fn execute(self) -> Result<()> {
        println!("{}", bridge::setup(&self.client));
        Ok(())
    }
}

#[derive(clap::Args)]
pub(super) struct Mcp {
    /// Enable aggregate history for this repository only.
    #[arg(long)]
    repo: Option<String>,
}

impl Mcp {
    pub(super) fn execute(self) -> Result<()> {
        bridge::serve(
            io::stdin().lock(),
            io::stdout().lock(),
            self.repo.as_deref(),
        )
    }
}

#[derive(clap::Args)]
pub(super) struct Suggest {
    /// Opt into aggregate evidence for this project in local PostgreSQL.
    #[arg(long)]
    repo: Option<String>,
    /// Override the inferred category to match your own taxonomy.
    #[arg(long)]
    category: Option<String>,
    #[arg(long)]
    json: bool,
}

impl Suggest {
    pub(super) fn execute(self) -> Result<()> {
        let Self {
            repo,
            category,
            json,
        } = self;
        use std::io::IsTerminal;
        let input = if io::stdin().is_terminal() {
            eprintln!("What do you want to build? Type your prompt and press return.");
            let mut line = String::new();
            io::stdin().read_line(&mut line)?;
            line
        } else {
            stdin_text()?
        };
        let draft = bridge::proposal(input.trim_end(), repo.as_deref(), category.as_deref())?;
        if json {
            println!("{}", serde_json::to_string_pretty(&draft)?);
        } else {
            if draft.history.merged > 0 {
                eprintln!(
                    "{} similar merged tasks · {} had failed checks · {} had scope changes",
                    draft.history.merged,
                    draft.history.with_failed_check,
                    draft.history.with_scope_change
                );
            }
            if draft.additions.is_empty() {
                eprintln!("Your prompt already covers scope and checks.");
            } else {
                eprintln!("Suggested prompt · review before use");
            }
            println!("{}", draft.candidate);
        }
        Ok(())
    }
}
