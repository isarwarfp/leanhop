//! Loopback PostgreSQL history. Mutations and capture receipts share a transaction.
mod append;
mod capture;
mod crypto;

use crate::{event::label, Event};
use anyhow::{ensure, Context, Result};
pub use crypto::new_key;
use crypto::open;
use postgres::{Client, NoTls};

pub struct Store(pub(crate) Client);
impl Store {
    pub fn connect() -> Result<Self> {
        let url = std::env::var("LEANHOP_DATABASE_URL")
            .context("set LEANHOP_DATABASE_URL to your local PostgreSQL connection string")?;
        let cfg = url
            .parse::<postgres::Config>()
            .context("invalid database configuration")?;
        for host in cfg.get_hosts() {
            if let postgres::config::Host::Tcp(addr) = host {
                ensure!(
                    matches!(addr.as_str(), "localhost" | "127.0.0.1" | "::1"),
                    "only a local database is supported"
                )
            }
        }
        ensure!(
            cfg.get_hostaddrs().iter().all(|x| x.is_loopback()),
            "only a local database is supported"
        );
        Ok(Self(
            cfg.connect(NoTls)
                .context("could not connect to local PostgreSQL")?,
        ))
    }

    pub fn init(&mut self) -> Result<()> {
        let mut tx = self.0.transaction()?;
        tx.batch_execute(include_str!("../migrations/001.sql"))?;
        tx.batch_execute(include_str!("../migrations/002.sql"))?;
        tx.batch_execute(include_str!("../migrations/003.sql"))?;
        tx.commit()?;
        Ok(())
    }

    /// Check for any existing task data without loading a potentially large history.
    pub fn has_events(&mut self, task: &str) -> Result<bool> {
        Ok(self
            .0
            .query_one(
                "SELECT EXISTS(SELECT 1 FROM leanhop_events WHERE task=$1)",
                &[&task],
            )?
            .get(0))
    }

    /// Fetch only the immutable start metadata. Never fetch encrypted contents here.
    pub fn task_start(&mut self, task: &str) -> Result<Event> {
        let row = self
            .0
            .query_opt(
                "SELECT record FROM leanhop_events
             WHERE task = $1 AND record->>'kind' = 'task.started'",
                &[&task],
            )?
            .context("task not found")?;
        Ok(serde_json::from_value(row.get(0))?)
    }

    pub fn load(&mut self, task: Option<&str>, private: bool) -> Result<Vec<Event>> {
        let rows = self.0.query(
            "SELECT record, CASE WHEN $2 THEN sealed END
             FROM leanhop_events
             WHERE $1::text IS NULL OR task = $1
             ORDER BY ordinal",
            &[&task, &private],
        )?;
        rows.into_iter()
            .map(|r| {
                let mut e: Event = serde_json::from_value(r.get(0))?;
                if let Some(bytes) = r.get::<_, Option<Vec<u8>>>(1) {
                    e.text = Some(open(&bytes, &format!("{}\n{}", e.task, e.id))?)
                }
                Ok(e)
            })
            .collect()
    }

    /// Only aggregates for completed tasks in one configured project are exposed
    /// to the prompt helper. Never fetch the sealed text or previous task IDs.
    pub fn prompt_history(&mut self, repo: &str, category: &str) -> Result<crate::prompt::History> {
        let row = self.0.query_one(
            include_str!("../queries/prompt_history.sql"),
            &[&repo, &category],
        )?;
        Ok(crate::prompt::History {
            merged: row.get::<_, i64>(0) as u64,
            with_failed_check: row.get::<_, i64>(1) as u64,
            with_scope_change: row.get::<_, i64>(2) as u64,
        })
    }

    pub fn forget(&mut self, task: &str) -> Result<()> {
        ensure!(label(task), "invalid task");
        let mut tx = self.0.transaction()?;
        tx.query_one("SELECT pg_advisory_xact_lock(hashtext($1))", &[&task])?;
        ensure!(
            tx.execute("DELETE FROM leanhop_events WHERE task=$1", &[&task])? > 0,
            "unknown task"
        );
        tx.execute("DELETE FROM leanhop_captures WHERE task=$1", &[&task])?;
        tx.execute("INSERT INTO leanhop_deleted(task) VALUES($1)", &[&task])?;
        tx.commit()?;
        Ok(())
    }
}
