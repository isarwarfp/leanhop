//! Project completed captures into the existing report table. Payloads stay encrypted outside SQL.
use super::Run;
use anyhow::{ensure, Result};
use serde_json::Value;

impl Run {
    /// Serialize imports per task and refuse to replace a different run or prior event.
    pub fn sync(&self) -> Result<()> {
        ensure!(self.state.accepted, "only completed tasks can be indexed");
        let mut db = crate::history::database::local_connection()?;
        let mut tx = db.transaction()?;
        tx.batch_execute("SET LOCAL statement_timeout='10s';
        CREATE TABLE IF NOT EXISTS leanhop_events(
          ordinal BIGSERIAL PRIMARY KEY, task TEXT NOT NULL, event_id TEXT NOT NULL,
          source TEXT NOT NULL,stream TEXT NOT NULL,seq BIGINT NOT NULL,record JSONB NOT NULL,sealed BYTEA,
          UNIQUE(task,event_id),UNIQUE(task,source,stream,seq));
        CREATE TABLE IF NOT EXISTS leanhop_plans(
          task TEXT PRIMARY KEY,session_id TEXT NOT NULL,object_id TEXT NOT NULL,status TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS leanhop_conclusions(
          task TEXT PRIMARY KEY, session_id TEXT NOT NULL, outcome TEXT NOT NULL,
          commit_sha TEXT NOT NULL, stats JSONB NOT NULL, proposal_ref TEXT,
          recorded_at TIMESTAMPTZ NOT NULL DEFAULT now());")?;
        let task = &self.state.task;
        tx.query_one("SELECT pg_advisory_xact_lock(hashtext($1))", &[task])?;
        let previous = tx.query(
            "SELECT record FROM leanhop_events WHERE task=$1 ORDER BY ordinal LIMIT 10001",
            &[task],
        )?;
        ensure!(
            previous.len() <= self.events().len(),
            "task already has a longer history"
        );
        let insert=tx.prepare("INSERT INTO leanhop_events(task,event_id,source,stream,seq,record) VALUES ($1,$2,$3,$4,$5,$6)")?;
        for (i, e) in self.events().iter().enumerate() {
            let row = serde_json::to_value(e)?;
            if let Some(saved) = previous.get(i) {
                ensure!(
                    saved.try_get::<_, Value>(0)? == row,
                    "existing task has different evidence"
                );
            } else {
                tx.execute(
                    &insert,
                    &[task, &e.id, &e.source, &e.stream, &(e.seq as i64), &row],
                )?;
            }
        }
        let mut reference = None;
        if let Some(proposal) = self.proposal() {
            let id = self.vault.put(&serde_json::to_vec(proposal)?)?;
            let changed=tx.execute("INSERT INTO leanhop_plans(task,session_id,object_id,status) VALUES($1,$2,$3,'unvalidated')
              ON CONFLICT(task) DO UPDATE SET object_id=excluded.object_id,status=excluded.status
              WHERE leanhop_plans.session_id=excluded.session_id",&[task,&self.state.session,&id])?;
            ensure!(changed == 1, "conflicting strategy record");
            reference = Some(id);
        }
        let row = crate::reconstruct(self.events(), false)?.remove(0);
        let stats = &row["conclusion"];
        let commit = self
            .events()
            .iter()
            .find_map(|e| match e.kind.as_str() {
                "pr.merged" => Some(e.field("result")),
                "delivery.recorded" => Some(e.field("commit")),
                _ => None,
            })
            .ok_or_else(|| anyhow::anyhow!("missing delivery revision"))?;
        let changed=tx.execute("INSERT INTO leanhop_conclusions(task,session_id,outcome,commit_sha,stats,proposal_ref)
            VALUES ($1,$2,$3,$4,$5,$6)
            ON CONFLICT(task) DO UPDATE SET stats=excluded.stats,proposal_ref=excluded.proposal_ref
            WHERE leanhop_conclusions.session_id=excluded.session_id AND leanhop_conclusions.commit_sha=excluded.commit_sha",
            &[task,&self.state.session,&row["status"].as_str(),&commit,stats,&reference])?;
        ensure!(changed == 1, "conflicting case conclusion");
        tx.commit()?;
        Ok(())
    }
}
