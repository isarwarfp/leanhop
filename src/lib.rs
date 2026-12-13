//! One local decision for a CLI, agent hook or MCP client.
//!
//! The operator reviews task and project wording before releasing it.
//! Imported history can select a check but cannot write its instructions.
//!
//! ```
//! let engine = leanhop::Assistant::demo()?;
//! let preview = engine.assist("Add a CSV export for suppliers.", 512)?;
//! assert!(preview.proposed_context.contains("leading zeros"));
//! assert_eq!(preview.suggestions.len(), 3);
//! # Ok::<(), anyhow::Error>(())
//! ```
mod assist;
mod event;
mod history;
mod intent;
mod review;
pub use review::Preview;
mod matching;
mod memory;
pub use memory::Lesson;
mod task;

pub use assist::{Advice, Assistant, Source, MAX_BYTES};
pub use history::{History, Recovery};
pub use task::Task;

/// Deterministic examples for the offline report.
pub mod demo;
mod record;
/// Read-only lifecycle reconstruction and prompt comparisons.
pub mod report;
mod trajectory;
pub use record::{parse_stream, Event};
pub use report::{dashboard, reconstruct};
pub mod tracking;
