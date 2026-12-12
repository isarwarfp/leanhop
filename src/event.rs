use anyhow::{bail, ensure, Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Event {
    pub v: String,
    pub id: String,
    pub task: String,
    pub source: String,
    pub stream: String,
    pub seq: u64,
    pub at: Option<DateTime<Utc>>,
    pub received: DateTime<Utc>,
    pub kind: String,
    pub actor: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<String>,
    pub data: Value,
    // Plaintext exists only in memory. The database stores it separately.
    #[serde(skip)]
    pub text: Option<String>,
}

pub fn label(s: &str) -> bool {
    !s.trim().is_empty()
        && s.len() <= 160
        && s.chars()
            .all(|c| c.is_alphanumeric() || " ·._@+/:#-".contains(c))
}
impl Event {
    pub fn new(task: &str, kind: &str, data: Value) -> Self {
        let now = Utc::now();
        let id = Uuid::new_v4().to_string();
        Self {
            v: "0.1".into(),
            id: id.clone(),
            task: task.into(),
            stream: id,
            seq: 1,
            source: "cli".into(),
            at: Some(now),
            received: now,
            kind: kind.into(),
            actor: "system".into(),
            session: None,
            turn: None,
            refs: vec![],
            data,
            text: None,
        }
    }
    pub fn time(&self) -> DateTime<Utc> {
        self.at.unwrap_or(self.received)
    }
    pub fn with_turn(mut self, session: &str, turn: &str) -> Self {
        self.session = Some(session.into());
        self.turn = Some(turn.into());
        self
    }
    pub fn user(mut self, text: Option<String>) -> Self {
        self.actor = "developer".into();
        self.text = text;
        self
    }
    pub fn field(&self, name: &str) -> &str {
        self.data[name].as_str().unwrap_or("")
    }
    pub fn normalize(&mut self) -> Result<()> {
        ensure!(
            self.v == "0.1" && self.seq > 0 && self.seq <= i64::MAX as u64,
            "unsupported version or sequence"
        );
        for s in [
            &self.task,
            &self.id,
            &self.source,
            &self.stream,
            &self.actor,
        ]
        .into_iter()
        .chain(self.session.iter())
        .chain(self.turn.iter())
        .chain(self.refs.iter())
        {
            ensure!(label(s), "invalid identifier")
        }
        ensure!(
            self.session.is_some() || self.turn.is_none(),
            "turn without session"
        );
        let fields=match self.kind.as_str(){
 "task.started"=>"repo base clean private category brief compare",
 "issue.linked"=>"updated issue_ref",
 "requirement.recorded"=>"revision previous reason",
 "task.classified"=>"category brief",
 "session.started"=>"agent client_version native_ref state",
 "session.ended"=>"outcome",
 "prompt.submitted"=>"message origin revision classification",
 "turn.started"=>"requested_model time_basis",
 "turn.ended"=>"status",
 "model.observed"=>"model",
 "response.recorded"=>"status",
 "tool.started"|"tool.ended"=>"call category outcome",
 "edit.observed"=>"operation status call",
 "usage.reported"=>"scope scope_id basis semantics model input output reasoning cache_read cache_write series",
 "checkpoint.recorded"=>"revision base complete patch_ref added removed key_ref",
 "check.finished"=>"name target criterion result evidence",
 "intervention.recorded"=>"classification",
 "pr.linked"=>"repo pr head base opened_at",
 "review.recorded"=>"pr review state commit",
 "pr.merged"=>"pr result head base method",
 "capture.gap"=>"reason",
 "link.recorded"=>"relation",
 "suggestion.decided"|"suggestion.applied"=>"suggestion decision template",
 "advisor.used"=>"profile model input output status",
 _=>bail!("unsupported event kind")
 };
        let data = self
            .data
            .as_object()
            .context("event data must be an object")?;
        let mut clean = json!({});
        for key in fields.split_whitespace() {
            let value = if self.kind == "task.started" && matches!(key, "category" | "brief") {
                data.get(key).unwrap_or(&self.data["classification"][key])
            } else {
                &self.data[key]
            };
            if value.is_null() {
                continue;
            }
            match key {
                "clean" | "private" | "complete" | "compare" => {
                    ensure!(value.is_boolean(), "invalid flag")
                }
                "revision" if self.kind == "checkpoint.recorded" => {
                    ensure!(value.as_str().is_some_and(label), "invalid checkpoint")
                }
                "revision" | "previous" | "pr" | "input" | "output" | "reasoning"
                | "cache_read" | "cache_write" | "added" | "removed" => ensure!(
                    value.as_u64().is_some_and(|x| x <= 1_000_000_000_000),
                    "invalid counter"
                ),
                _ => ensure!(
                    value.as_str().is_some_and(label),
                    "invalid metadata field {key}"
                ),
            }
            clean[key] = value.clone();
        }
        if self.kind == "checkpoint.recorded" && self.data.get("keys").is_some() {
            let keys = self.data["keys"].as_array().context("invalid patch")?;
            ensure!(
                keys.len() <= 50000
                    && keys.iter().all(|v| {
                        v.as_str().is_some_and(|s| {
                            s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
                        })
                    }),
                "invalid line hashes"
            );
            clean["keys"] = self.data["keys"].clone();
        }
        ensure!(
            !self.kind.starts_with("turn.") || self.turn.is_some(),
            "turn identity required"
        );
        self.data = clean;
        Ok(())
    }
}
// Limit allocation before reading an entire untrusted JSONL record. A producer
// may continue after a long line, so drain that line before reading the next.
/// Read one JSONL record into a reusable buffer. Returns `None` at EOF
/// and `Some(false)` when the record exceeded the limit and was discarded.
pub fn read_record(
    reader: &mut impl std::io::BufRead,
    line: &mut Vec<u8>,
) -> std::io::Result<Option<bool>> {
    use std::io::{BufRead, Read};
    const LIMIT: usize = 4_000_000;
    line.clear();
    let size = reader
        .by_ref()
        .take((LIMIT + 1) as u64)
        .read_until(b'\n', line)?;
    if size == 0 {
        return Ok(None);
    }
    if line.last() == Some(&b'\n') {
        line.pop();
        return Ok(Some(true));
    }
    if size <= LIMIT {
        return Ok(Some(true));
    }
    reader.skip_until(b'\n')?;
    Ok(Some(false))
}

/// Decode and validate normalized JSON Lines. Unknown payload fields are discarded.
pub fn parse_stream(mut reader: impl std::io::BufRead) -> Result<Vec<Event>> {
    let mut out = vec![];
    let mut bytes = Vec::new();
    let mut n = 0;
    while let Some(within_limit) = read_record(&mut reader, &mut bytes)? {
        let line_number = n + 1;
        n += 1;
        ensure!(within_limit, "oversized record at line {line_number}");
        let line = std::str::from_utf8(&bytes)
            .with_context(|| format!("invalid encoding at line {line_number}"))?;
        if line.trim().is_empty() {
            continue;
        }
        let mut event: Event = serde_json::from_str(line)
            .map_err(|_| anyhow::anyhow!("invalid event at line {}", line_number))?;
        event
            .normalize()
            .with_context(|| format!("invalid record at line {}", line_number))?;
        out.push(event);
    }
    Ok(out)
}

pub fn unique(events: &[Event]) -> Result<Vec<Event>> {
    let mut ids = BTreeMap::new();
    let mut positions = BTreeMap::new();
    let mut result = vec![];
    for e in events {
        let position = (&e.task, &e.source, &e.stream, e.seq);
        if let Some(old) = positions.insert(position, e) {
            ensure!(old == e, "conflicting source position");
            continue;
        }
        ensure!(
            ids.insert((&e.task, &e.id), e).is_none(),
            "conflicting event id"
        );
        result.push(e.clone());
    }
    Ok(result)
}
