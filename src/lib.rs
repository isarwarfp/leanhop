//! Measure AI-assisted development from task to merge.
//!
//! Start with [analyze] for a single saved agent invocation. Use [parse_stream]
//! and [reconstruct] for normalized multi-turn sessions. [dashboard] creates a
//! standalone HTML report, and the default `full` feature provides optional local PostgreSQL history.
//! Reports omit private text by default. Metadata, including task and agent
//! identifiers, can still be sensitive.
pub mod analysis;
pub use analysis::{analyze, Analysis, Turn};
pub mod adapters;
#[cfg(feature = "full")]
pub mod advisor;
pub mod demo;
pub mod event;
#[cfg(feature = "full")]
pub mod integrations;
pub mod prompt;
pub mod report;
#[cfg(feature = "full")]
pub mod store;
#[cfg(feature = "full")]
pub mod team;
mod trajectory;
pub use event::{parse_stream, Event};
pub use report::{dashboard, reconstruct};
#[cfg(feature = "full")]
pub use store::Store;
pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(text, "{b:02x}").unwrap();
    }
    text
}
