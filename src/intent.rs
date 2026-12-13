//! Conservative exclusions. A match can justify showing a proposal, never applying it.
use crate::{
    matching::{mentions, words},
    Task,
};

const FORMATS: &[&[&str]] = &[
    &["csv", "comma separated values"],
    &["json"],
    &["jsonl", "ndjson"],
    &["yaml", "yml"],
    &["xml"],
    &["tsv"],
    &["xlsx", "xls", "excel"],
    &["pdf"],
    &["parquet"],
    &["avro"],
    &["html"],
    &["markdown"],
    &["plain text", "txt"],
    &["protobuf"],
];
const STORES: &[&[&str]] = &[
    &["postgres", "postgresql", "psql"],
    &["redis"],
    &["mysql"],
    &["mariadb"],
    &["sqlite", "sqlite3"],
    &["mongo", "mongodb"],
    &["dynamodb"],
    &["clickhouse"],
];

/// Distinguish an unspecified choice from a single choice and a mixed request.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Missing,
    One(usize),
    Mixed,
}

impl Choice {
    /// Count aliases as one choice. Distinct choices need a human to interpret their roles.
    fn read(draft: &[String], groups: &[&[&str]]) -> Self {
        let mut found = groups
            .iter()
            .enumerate()
            .filter(|(_, group)| group.iter().any(|phrase| mentions(draft, phrase)));
        match (found.next(), found.next()) {
            (None, _) => Self::Missing,
            (Some((index, _)), None) => Self::One(index),
            _ => Self::Mixed,
        }
    }

    /// Reject mismatches and ambiguous conversions rather than guessing input and output.
    fn conflicts(self, other: Self) -> bool {
        self == Self::Mixed
            || other == Self::Mixed
            || (self != Self::Missing && other != Self::Missing && self != other)
    }
}

/// Constraints extracted solely from the current prompt and its pinned goal.
pub struct Intent {
    format: Choice,
    store: Choice,
}

impl Intent {
    /// Require agreement on explicit constraints before considering even a single hint.
    pub fn check(draft: &[String], task: &Task) -> Result<Self, &'static str> {
        let target = words(&task.goal);
        let format = Choice::read(draft, FORMATS);
        let store = Choice::read(draft, STORES);
        let goal_format = Choice::read(&target, FORMATS);
        let goal_store = Choice::read(&target, STORES);
        if format.conflicts(goal_format) {
            return Err("format_conflict");
        }
        if store.conflicts(goal_store) {
            return Err("storage_conflict");
        }
        if [
            "only",
            "just",
            "solely",
            "exclusively",
            "strictly",
            "exactly",
            "except",
            "instead",
            "rather than",
            "switch",
            "replace",
            "remove",
            "stop",
            "drop",
            "strip",
            "exclude",
            "disable",
            "leave unchanged",
            "dry run",
            "read only",
            "don't",
            "dont",
            "mustn t",
            "cannot",
            "can t",
            "never",
            "avoid",
            "without",
            "not",
            "no",
            "skip",
            "ignore",
        ]
        .iter()
        .any(|p| mentions(draft, p))
        {
            return Err("explicit_constraint");
        }

        let is_import = mentions(draft, "import");
        let is_export = mentions(draft, "export");
        if (is_import && (is_export || mentions(&target, "export")))
            || (is_export && mentions(&target, "import"))
        {
            return Err("direction_conflict");
        }

        // A task key on its own can name the pinned work. A subject such as
        // "suppliers" is not a ticket ID and cannot authorize a missing format.
        let key = words(&task.id);
        let by_id = key.iter().any(|p| p.chars().any(|c| c.is_ascii_digit()))
            && draft.len() == key.len() + 1
            && draft[1..] == key
            && matches!(
                draft[0].as_str(),
                "implement" | "fix" | "build" | "resolve" | "test"
            );
        if !by_id
            && ((goal_format != Choice::Missing && format == Choice::Missing)
                || (goal_store != Choice::Missing && store == Choice::Missing))
        {
            return Err("ambiguous_target");
        }
        Ok(Self {
            format: if by_id { goal_format } else { format },
            store: if by_id { goal_store } else { store },
        })
    }

    /// A note or past check cannot introduce a new technology the request did not establish.
    pub fn permits(&self, text: &str) -> bool {
        let item = words(text);
        let format = Choice::read(&item, FORMATS);
        let store = Choice::read(&item, STORES);
        (format == Choice::Missing || format == self.format)
            && (store == Choice::Missing || store == self.store)
    }
}
