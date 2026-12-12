mod schema;

use anyhow::{ensure, Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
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
        ensure!(
            !self.kind.starts_with("turn.") || self.turn.is_some(),
            "turn identity required"
        );
        self.data = schema::clean_data(&self.kind, &self.data)?;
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
