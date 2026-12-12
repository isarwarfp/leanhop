//! LeanHop public event, replay, storage and report APIs.
pub mod adapters;
pub mod advisor;
pub mod demo;
pub mod event;
pub mod integrations;
pub mod report;
pub mod store;
pub mod team;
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
