//! Optional read-only access to the existing local event table.
use super::History;
use crate::Task;
use anyhow::{ensure, Context, Result};
use postgres::{config::Host, NoTls};
use std::time::Duration;

impl History {
    /// Read a bounded snapshot over loopback or a local socket. No migration or key required.
    pub fn from_postgres(task: &Task) -> Result<Self> {
        task.validate()?;
        let mut db = local_connection()?;
        let mut tx = db.build_transaction().read_only(true).start()?;
        tx.batch_execute("SET LOCAL statement_timeout = '2s'")?;
        let mut history = Self::default();
        let rows = tx.query(
            include_str!("history.sql"),
            &[&task.id, &task.repo, &task.category],
        )?;
        ensure!(
            rows.len() <= 10_000,
            "too many history records, use a smaller export"
        );
        for row in rows {
            history.push(serde_json::from_value(row.try_get(0)?)?)?;
        }
        tx.commit()?;
        Ok(history)
    }
}

/// Reuse the same loopback restriction for every reader of local history.
pub(crate) fn local_connection() -> Result<postgres::Client> {
    let mut cfg = std::env::var("LEANHOP_DATABASE_URL")
        .context("set LEANHOP_DATABASE_URL")?
        .parse::<postgres::Config>()
        .context("invalid database configuration")?;
    for host in cfg.get_hosts() {
        if let Host::Tcp(addr) = host {
            ensure!(
                matches!(addr.as_str(), "localhost" | "127.0.0.1" | "::1"),
                "only a local database is supported"
            );
        }
    }
    ensure!(
        cfg.get_hostaddrs().iter().all(|a| a.is_loopback()),
        "only a local database is supported"
    );
    Ok(cfg.connect_timeout(Duration::from_secs(2)).connect(NoTls)?)
}
