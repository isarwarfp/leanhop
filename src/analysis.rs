//! Database-free analysis of a single coding-agent invocation.
use crate::{adapters::Capture, dashboard, reconstruct};
use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::Value;
use std::io::BufRead;

/// Measured facts from one agent invocation. Missing usage is never zero-filled.
#[derive(Debug, Deserialize)]
pub struct Turn {
    pub agent: String,
    pub model: String,
    pub status: String,
    pub input: Option<u64>,
    pub output: Option<u64>,
    /// True only when the caller identifies a developer submission.
    pub hop: bool,
    /// Count of observed tool completions.
    pub tools: u64,
    pub edits: u64,
}

/// One replay with a typed summary and a report that can be exported offline.
#[derive(Debug)]
pub struct Analysis {
    pub turn: Turn,
    pub gaps: u64,
    pub workflow_tokens: Option<u64>,
    row: Value,
}
impl Analysis {
    /// Return the same task JSON schema as `leanhop report --json`.
    pub fn task(&self) -> &Value {
        &self.row
    }

    /// Render a standalone report. No connection or external assets are needed.
    pub fn html(&self) -> String {
        dashboard(std::slice::from_ref(&self.row), "Imported turn")
    }
}

/// Read a single saved invocation without a database or any network requests.
/// Use `submitted = true` only for a developer-initiated prompt. Input timing,
/// prompt contents, file paths and agent responses are not collected.
///
/// ```
/// use leanhop::analyze;
/// let log = br#"{"type":"turn.completed","usage":{"input_tokens":60,"output_tokens":5}}"#;
/// let run = analyze("bug-42", "codex", true, &log[..])?;
/// assert_eq!(run.workflow_tokens, Some(65));
/// assert_eq!(run.turn.input, Some(60));
/// assert!(run.turn.hop);
/// # Ok::<(), anyhow::Error>(())
/// ```
pub fn analyze(task: &str, agent: &str, submitted: bool, input: impl BufRead) -> Result<Analysis> {
    let events = Capture::from_log(task, agent, None, submitted, input)?;
    let mut row = reconstruct(&events, false)?.pop().context("missing task")?;
    // Only the time of this import is available.
    row["wall"] = Value::Null;
    let turn = serde_json::from_value(row["turns"][0].clone())?;
    let gaps = row["gaps"].as_u64().context("missing gap count")?;
    let workflow_tokens = row["workflow_tokens"].as_u64();
    Ok(Analysis {
        turn,
        gaps,
        workflow_tokens,
        row,
    })
}
