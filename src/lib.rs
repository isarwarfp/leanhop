//! Measure AI-assisted development from task to merge.
//!
//! Start with [analyze] for a single saved agent invocation. Use [parse_stream]
//! and [reconstruct] for normalized multi-turn sessions. [dashboard] creates a
//! standalone HTML report, and [Store] provides optional local PostgreSQL history.
//! Reports omit private text by default. Metadata, including task and agent
//! identifiers, can still be sensitive.
pub mod analysis;
pub use analysis::{analyze, Analysis, Turn};
pub mod adapters;
pub mod advisor;
pub mod demo;
pub mod event;
pub mod integrations;
pub mod report;
pub mod store;
pub mod team;
mod trajectory;
pub use event::{parse_stream, Event};
pub use report::{dashboard, reconstruct};
pub use store::Store;
pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(text, "{b:02x}").unwrap();
    }
    text
}
