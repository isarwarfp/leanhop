//! Optional local recording from a trusted editor bridge. No Git writes or automatic sharing.
mod archive;
#[cfg(feature = "postgres")]
mod database;
mod git;
pub mod github;
mod hooks;
mod ingest;
mod learn;
mod patch;
mod vault;
use crate::{Event, Task};
use anyhow::{ensure, Context, Result};
pub use ingest::Observation;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use vault::Vault;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "cli", derive(clap::ValueEnum))]
pub enum Privacy {
    Metadata,
    Changes,
    Full,
}

#[derive(Serialize, Deserialize)]
struct State {
    root: PathBuf,
    base: String,
    session: String,
    privacy: Privacy,
    task: String,
    turn: u32,
    open: bool,
    accepted: bool,
    events: Vec<Event>,
    client: Option<String>,
    proposal: Option<Value>,
}

/// A locked vault contains one task, with one active editor turn at a time.
pub struct Run {
    state: State,
    vault: Vault,
}

impl Run {
    /// Start clean. Never write vault data under the observed repository.
    pub fn start(
        root: &Path,
        dir: &Path,
        task: Task,
        privacy: Privacy,
        agent: &str,
        starting_revision: Option<&str>,
    ) -> Result<Self> {
        task.validate()?;
        let root = root.canonicalize()?;
        let parent = dir.parent().context("missing vault parent")?;
        let parent = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        }
        .canonicalize()?;
        ensure!(
            !parent.starts_with(&root),
            "keep the vault outside your checkout"
        );
        let head = git::baseline(&root)?;
        let base = starting_revision.unwrap_or(&head).to_owned();
        if starting_revision.is_some() {
            ensure!(
                head.len() == base.len() && base.bytes().all(|b| b.is_ascii_hexdigit()),
                "expected full starting revision"
            );
            git::verify(&root, &base, &head)?;
        }
        let session = Uuid::new_v4().to_string();
        let mut start = Event::new(
            &task.id,
            "task.started",
            json!({"repo":task.repo,"category":task.category,"clean":true,"base":base,"compare":privacy!=Privacy::Metadata}),
        );
        let mut begin = Event::new(&task.id, "session.started", json!({"agent":agent}));
        begin.session = Some(session.clone());
        if starting_revision.is_some() {
            start.data["time_basis"] = json!("import");
        }
        start.normalize()?;
        begin.normalize()?;
        let vault = Vault::open(dir, true)?;
        if privacy == Privacy::Full {
            start.data["artifact"] = json!(vault.put(&serde_json::to_vec(&task)?)?);
        }
        let run = Self {
            state: State {
                root,
                base,
                session,
                task: task.id,
                privacy,
                turn: 0,
                open: false,
                accepted: false,
                events: vec![start, begin],
                client: None,
                proposal: None,
            },
            vault,
        };
        run.save()?;
        Ok(run)
    }

    /// Resume a session after a hook exits, without allowing it to change the privacy policy.
    pub fn load(dir: &Path) -> Result<Self> {
        let vault = Vault::open(dir, false)?;
        let state = serde_json::from_slice(&vault.load()?)?;
        Ok(Self { vault, state })
    }
    /// Return normalized observations suitable for a private local report.
    pub fn events(&self) -> &[Event] {
        &self.state.events
    }
    /// Return the prior optimization proposal for local review only.
    pub fn proposal(&self) -> Option<&Value> {
        self.state.proposal.as_ref()
    }
    /// Persist only the small index. Payloads are encrypted separately.
    fn save(&self) -> Result<()> {
        ensure!(
            self.state.events.len() <= 10000,
            "task exceeds 10,000 events"
        );
        self.vault.save(&serde_json::to_vec(&self.state)?)
    }
    /// Read one explicitly selected artifact. The result can contain sensitive text.
    pub fn inspect(&self, index: usize) -> Result<Vec<u8>> {
        let event = self.events().get(index).context("unknown event index")?;
        if event.kind == "checkpoint.recorded" {
            return self.patch(&event.data);
        }
        let id = event.data["artifact"]
            .as_str()
            .context("no retained artifact for this event")?;
        self.vault.get(id)
    }
    /// Include private prompts only in an explicitly requested local export.
    pub fn for_report(&self, private: bool) -> Result<Vec<Event>> {
        let mut events = self.events().to_vec();
        if private {
            ensure!(
                self.state.privacy == Privacy::Full,
                "prompts require full recording"
            );
            for (i, e) in events
                .iter_mut()
                .enumerate()
                .filter(|(_, e)| e.kind == "prompt.submitted")
            {
                e.text = Some(String::from_utf8(self.inspect(i)?)?);
            }
        }
        Ok(events)
    }

    /// List metadata and replayable event numbers without opening private content.
    pub fn inventory(&self) -> Value {
        let items:Vec<_>=self.events().iter().enumerate().map(|(i,e)|json!({
            "index":i,"turn":e.turn,"kind":e.kind,"at":e.at,
            "available":e.data["artifact"].is_string() || e.kind=="checkpoint.recorded" && e.data["complete"]==true,
            "source":e.data["external_ref"],"distance_ppm":e.data["distance_ppm"]
        })).collect();
        json!({"task":self.state.task,"privacy":self.state.privacy,"accepted":self.state.accepted,"events":items,"proposal":self.state.proposal})
    }
}
