//! Narrow projection of LeanHop 0.1 events. Prompts, answers, ciphertext and
//! patches are never part of the assistance API.
use anyhow::{ensure, Result};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize, Debug, PartialEq)]
pub(crate) struct Event {
    v: String,
    pub task: String,
    pub id: String,
    pub kind: String,
    pub at: Option<DateTime<Utc>>,
    pub received: DateTime<Utc>,
    pub data: Value,
}

impl Event {
    /// Validate the normalized envelope without requiring unrelated activity fields.
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.v == "0.1"
                && !self.task.is_empty()
                && !self.id.is_empty()
                && self.data.is_object(),
            "invalid event or unsupported schema"
        );
        Ok(())
    }

    /// Order observations by occurrence time, falling back to receipt time.
    pub fn time(&self) -> DateTime<Utc> {
        self.at.unwrap_or(self.received)
    }

    /// Read a label without ever treating it as model-facing instructions.
    pub fn field(&self, key: &str) -> &str {
        self.data[key].as_str().unwrap_or("")
    }
}
