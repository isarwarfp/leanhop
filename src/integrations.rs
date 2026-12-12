//! Explicit connectors for a local checkout, pull requests and requirements.
mod git;
mod github;
mod jira;

pub use git::{baseline, checkpoint};
pub use github::pull;
pub use jira::jira;
