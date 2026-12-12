//! Offline advice is always available. Requesting model feedback is opt-in.
use super::{stdin_text, tasks::record};
use anyhow::{Context, Result};
use leanhop::{advisor, reconstruct, Event, Store};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

#[derive(clap::Args)]
pub(super) struct Advise {
    task: String,
    #[arg(long)]
    config: Option<PathBuf>,
    #[arg(long)]
    send: bool,
    #[arg(long)]
    allow_host: Option<String>,
}

impl Advise {
    pub(super) fn execute(self, db: &mut Store) -> Result<()> {
        let rows = reconstruct(&db.load(None, false)?, false)?;
        let current = rows
            .iter()
            .find(|t| t["id"] == self.task)
            .context("unknown task")?;
        let config: Value = match self.config {
            Some(path) => serde_json::from_slice(&fs::read(path)?)?,
            None => serde_json::from_str(include_str!("../../examples/leanhop.example.json"))?,
        };
        let options = &config["recommendations"];
        let name = options["profile"].as_str().context("missing profile")?;
        let limit = options["max_history_tasks"].as_u64().unwrap_or(5) as usize;
        let mut input = advisor::evidence(&rows, current, limit);
        println!("{}", serde_json::to_string_pretty(&advisor::rules(&input))?);
        if name == "rules" {
            return Ok(());
        }
        let profile = &options["profiles"][name];
        let host = self.allow_host.as_deref();
        let endpoint = advisor::endpoint(profile, host)?;
        input["goal"] = json!(stdin_text()?);
        eprintln!(
            "Destination: {endpoint}\n{}",
            serde_json::to_string_pretty(&input)?
        );
        if !self.send {
            eprintln!("Preview only. Use --send with the same reviewed input to request advice.");
            return Ok(());
        }
        let result = advisor::ask(profile, options, &input, host);
        let event = record_response(&self.task, name, &profile["model"], result)?;
        record(db, &[event])
    }
}

fn record_response(
    task: &str,
    profile: &str,
    model: &Value,
    result: Result<(Value, Value)>,
) -> Result<Event> {
    let (status, usage) = match result {
        Ok((output, usage)) => {
            println!("{}", serde_json::to_string_pretty(&output)?);
            ("success", usage)
        }
        Err(_) => {
            eprintln!("Advisor unavailable or invalid. Using rules.");
            ("unavailable", Value::Null)
        }
    };
    Ok(Event::new(
        task,
        "advisor.used",
        json!({
            "status": status,
            "model": model,
            "profile": profile,
            "input": usage["prompt_tokens"],
            "output": usage["completion_tokens"]
        }),
    ))
}

#[derive(clap::Args)]
pub(super) struct Feedback {
    task: String,
    suggestion: String,
    #[arg(value_parser = ["applied", "accepted", "declined"])]
    decision: String,
}

impl Feedback {
    pub(super) fn execute(self, db: &mut Store) -> Result<()> {
        db.task_start(&self.task)?;
        let kind = if self.decision == "applied" {
            "suggestion.applied"
        } else {
            "suggestion.decided"
        };
        let event = Event::new(
            &self.task,
            kind,
            json!({
                "suggestion": self.suggestion,
                "decision": self.decision
            }),
        )
        .user(None);
        record(db, &[event])
    }
}
