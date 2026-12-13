//! Separate developer diagnostics from text intended for an agent.
use anyhow::Result;
use leanhop::{Preview, Source};
use std::io::{self, Write};

pub const SAMPLE: &str = "Add a CSV export for suppliers.";

#[derive(Clone, Copy, clap::ValueEnum)]
pub(super) enum Format {
    /// Inspect the exact added text and the local reasons behind it.
    Preview,
    /// Emit approved context. Without matching approval, write zero bytes.
    Context,
    /// Preserve the original prompt. Only append explicitly approved context.
    Prompt,
    /// Emit a structured decision and local evidence, without the input prompt.
    Json,
}

/// Use exact bytes on both pipe formats, with no trailing newline or progress banners.
pub(super) fn write(
    format: Format,
    prompt: &str,
    result: &Preview,
    demo: bool,
    approval: Option<&str>,
) -> Result<()> {
    let mut out = io::stdout().lock();
    match format {
        Format::Context => out.write_all(result.approved_context(prompt, approval).as_bytes())?,
        Format::Prompt => out.write_all(result.render(prompt, approval).as_bytes())?,
        Format::Json => writeln!(out, "{}", serde_json::to_string(result)?)?,
        Format::Preview => {
            if demo && prompt == SAMPLE {
                writeln!(out, "Sample prompt\n{SAMPLE}\n")?
            }
            if result.proposed_context.is_empty() {
                let reason = match result.reason {
                    "format_conflict" => {
                        "The requested format and saved task conflict or involve multiple formats."
                    }
                    "storage_conflict" => "The storage choice differs or is ambiguous.",
                    "direction_conflict" => "Import and export instructions may conflict.",
                    "explicit_constraint" => {
                        "The prompt contains a restriction. Keep the original instructions."
                    }
                    "ambiguous_target" => "The prompt does not confirm the technology in the task.",
                    "unrelated_task" => "No matching topic or task ID.",
                    "task_closed" => "This task has already merged.",
                    "budget_too_small" => "The first suggestion exceeds the byte limit.",
                    "no_coding_request" => "No clear request to change code.",
                    _ => "No new compatible checks to propose.",
                };
                writeln!(out, "No context added. {reason}")?;
            } else {
                writeln!(
                    out,
                    "Proposed context for review ({} bytes)\n\n{}",
                    result.bytes, result.proposed_context
                )?;
                writeln!(out, "\nWhy LeanHop selected it (local only)")?;
                for item in &result.suggestions {
                    match &item.source {
                        Source::CurrentFailure { check } => {
                            writeln!(out, "- {check} last failed on this task.")?
                        }
                        Source::Criterion => {
                            writeln!(out, "- Matched an acceptance check in the task file.")?
                        }
                        Source::Goal => writeln!(out, "- Matched the current task goal.")?,
                        Source::ProjectNote { reference } => {
                            writeln!(out, "- Project note from {reference}.")?
                        }
                        Source::ApprovedHistory { check, evidence } => {
                            let pr = evidence[0].pr;
                            writeln!(
                                out,
                                "- {check} failed and later passed in approved PR #{pr}."
                            )?;
                            if evidence.len() > 1 {
                                writeln!(
                                    out,
                                    "  {} matching tasks had this pattern.",
                                    evidence.len()
                                )?;
                            }
                        }
                    }
                }
            }
            if let Some(id) = &result.review_id {
                writeln!(
                    out,
                    "\nTo accept, repeat the same input with --format prompt --approve {id}"
                )?;
            }
            writeln!(out, "\nLocal preview only. Nothing sent.")?;
        }
    }
    Ok(())
}

/// Show the proposed text on the terminal. Never consume approval from a pipe or agent.
pub(super) fn confirm(prompt: &str, preview: &Preview) -> Result<()> {
    let mut reply = String::new();
    if preview.review_id.is_some() {
        eprintln!(
            "\nProposed context\n{}\n\nInclude this text? [y/N]",
            preview.proposed_context
        );
        io::stdin().read_line(&mut reply)?;
    } else {
        eprintln!("Keeping the original prompt ({}).", preview.reason);
    }
    let id = if matches!(reply.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        preview.review_id.as_deref()
    } else {
        None
    };
    write(Format::Prompt, prompt, preview, false, id)
}
