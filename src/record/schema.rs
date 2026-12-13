//! Keep only validated metadata. Unknown fields never reach storage or reports.
use super::label;
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};

/// Describe the metadata permitted for each supported event kind.
fn allowed_fields(kind: &str) -> Result<&'static [&'static str]> {
    Ok(match kind {
        "task.started" => &[
            "repo",
            "base",
            "clean",
            "private",
            "category",
            "brief",
            "compare",
            "artifact",
            "time_basis",
        ],
        "issue.linked" => &["updated", "issue_ref"],
        "requirement.recorded" => &["revision", "previous", "reason"],
        "task.classified" => &["category", "brief"],
        "session.started" => &["agent", "client_version", "native_ref", "state"],
        "session.ended" => &["outcome"],
        "prompt.submitted" => &[
            "message",
            "origin",
            "revision",
            "classification",
            "artifact",
        ],
        "turn.started" => &["requested_model", "time_basis"],
        "turn.ended" => &["status"],
        "model.observed" => &["model"],
        "response.recorded" => &["status", "artifact"],
        "delivery.recorded" => &["commit"],
        "tool.started" | "tool.ended" => &["call", "category", "outcome"],
        "edit.observed" => &["operation", "status", "call"],
        "usage.reported" => &[
            "scope",
            "scope_id",
            "basis",
            "semantics",
            "model",
            "input",
            "output",
            "reasoning",
            "cache_read",
            "cache_write",
            "series",
        ],
        "checkpoint.recorded" => &[
            "revision",
            "base",
            "complete",
            "patch_ref",
            "fingerprints",
            "stamp",
            "files",
            "functions",
            "distance_ppm",
            "unmatched_lines",
            "target",
            "external_ref",
            "added",
            "removed",
            "key_ref",
        ],
        "check.finished" => &["name", "target", "criterion", "result", "evidence"],
        "intervention.recorded" => &["classification"],
        "pr.linked" => &["repo", "pr", "head", "base", "opened_at"],
        "review.recorded" => &["pr", "review", "state", "commit"],
        "pr.merged" => &["repo", "pr", "result", "head", "base", "method"],
        "capture.gap" => &["reason"],
        "link.recorded" => &["relation"],
        "suggestion.decided" | "suggestion.applied" => &["suggestion", "decision", "template"],
        "advisor.used" => &["profile", "model", "input", "output", "status"],
        _ => bail!("unsupported event kind"),
    })
}

/// Validate counters and labels before retaining the permitted fields.
pub(super) fn clean_data(kind: &str, payload: &Value) -> Result<Value> {
    let fields = allowed_fields(kind)?;
    let data = payload
        .as_object()
        .context("event data must be an object")?;
    let mut clean = json!({});
    for &key in fields {
        let value = if kind == "task.started" && matches!(key, "category" | "brief") {
            data.get(key).unwrap_or(&payload["classification"][key])
        } else {
            &payload[key]
        };
        if value.is_null() {
            continue;
        }
        match key {
            "clean" | "private" | "complete" | "compare" => {
                ensure!(value.is_boolean(), "invalid flag")
            }
            "revision" if kind == "checkpoint.recorded" => {
                ensure!(value.as_str().is_some_and(label), "invalid checkpoint")
            }
            "revision" | "previous" | "pr" | "input" | "output" | "reasoning" | "cache_read"
            | "cache_write" | "added" | "removed" | "files" | "functions" | "distance_ppm"
            | "unmatched_lines" => {
                ensure!(
                    value.as_u64().is_some_and(|x| x <= 1_000_000_000_000),
                    "invalid counter"
                )
            }
            _ => ensure!(
                value.as_str().is_some_and(label),
                "invalid metadata field {key}"
            ),
        }
        clean[key] = value.clone();
    }
    if kind == "checkpoint.recorded" && payload.get("keys").is_some() {
        let keys = payload["keys"].as_array().context("invalid patch")?;
        ensure!(
            keys.len() <= 50000
                && keys.iter().all(|v| {
                    v.as_str()
                        .is_some_and(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
                }),
            "invalid line hashes"
        );
        clean["keys"] = payload["keys"].clone();
    }
    Ok(clean)
}
