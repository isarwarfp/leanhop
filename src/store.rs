use crate::event::{label, unique, Event};
use anyhow::{anyhow, ensure, Context, Result};
use chacha20poly1305::{
    aead::{Aead, OsRng, Payload},
    AeadCore, KeyInit, XChaCha20Poly1305, XNonce,
};
use postgres::{Client, NoTls};
use serde_json::Value;

pub fn new_key() -> String {
    use chacha20poly1305::aead::rand_core::RngCore;
    let mut key = [0u8; 32];
    OsRng.fill_bytes(&mut key);
    crate::hex(&key)
}
fn cipher() -> Result<XChaCha20Poly1305> {
    let key = std::env::var("LEANHOP_KEY").context("private history requires LEANHOP_KEY")?;
    ensure!(
        key.len() == 64 && key.is_ascii(),
        "expected 64 hex characters"
    );
    let bytes = (0..64)
        .step_by(2)
        .map(|i| u8::from_str_radix(&key[i..i + 2], 16))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(XChaCha20Poly1305::new_from_slice(&bytes).unwrap())
}
fn seal(text: &str, aad: &str) -> Result<Vec<u8>> {
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    let mut result = nonce.to_vec();
    result.extend(
        cipher()?
            .encrypt(
                &nonce,
                Payload {
                    msg: text.as_bytes(),
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| anyhow!("unable to encrypt"))?,
    );
    Ok(result)
}
fn open(bytes: &[u8], aad: &str) -> Result<String> {
    ensure!(bytes.len() >= 40, "invalid protected record");
    let body = cipher()?
        .decrypt(
            XNonce::from_slice(&bytes[..24]),
            Payload {
                msg: &bytes[24..],
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| anyhow!("unable to decrypt: check LEANHOP_KEY"))?;
    Ok(String::from_utf8(body)?)
}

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

    /// Store one metadata-only agent log with a caller-provided invocation ID.
    /// A retry with the same normalized evidence returns zero. Conflicting
    /// observations for that ID fail without changing the existing history.
    pub fn append_capture(&mut self, events: &[Event], id: &str) -> Result<usize> {
        use sha2::{Digest, Sha256};
        ensure!(label(id), "invalid capture ID");
        let first = events.first().context("missing events")?;
        ensure!(
            events
                .iter()
                .all(|e| e.task == first.task && e.text.is_none()),
            "expected one metadata-only task"
        );
        let turn = events
            .iter()
            .find(|e| e.kind == "turn.started")
            .and_then(|e| e.turn.as_ref())
            .context("missing turn")?;
        ensure!(
            events.iter().filter(|e| e.kind == "turn.started").count() == 1
                && events
                    .iter()
                    .all(|e| e.turn.as_ref().is_none_or(|t| t == turn)),
            "expected one turn"
        );
        let mut hash = Sha256::new();
        // Ignore local timestamps, random IDs and checkout changes on retry.
        for mut e in events.iter().filter(|e| e.source != "cli").cloned() {
            e.normalize()?;
            if e.kind == "usage.reported" && e.field("scope_id") == turn {
                e.data["scope_id"] = Value::Null;
            }
            let session = e.session.as_ref().filter(|s| *s != turn);
            hash.update(serde_json::to_vec(&(
                &e.source, session, &e.kind, &e.actor, &e.data,
            ))?);
        }
        let fingerprint = crate::hex(&hash.finalize());
        self.write(events, Some((id, &fingerprint)))
    }
    pub fn append(&mut self, events: &[Event]) -> Result<usize> {
        self.write(events, None)
    }
    fn write(&mut self, events: &[Event], receipt: Option<(&str, &str)>) -> Result<usize> {
        let mut batch = unique(events)?;
        let mut tx = self.0.transaction()?;
        let tasks = batch
            .iter()
            .map(|e| &e.task)
            .collect::<std::collections::BTreeSet<_>>();
        for task in tasks {
            tx.query_one("SELECT pg_advisory_xact_lock(hashtext($1))", &[task])?;
            ensure!(
                tx.query_opt("SELECT task FROM leanhop_deleted WHERE task=$1", &[task])?
                    .is_none(),
                "deleted task ID cannot be replayed"
            );
        }
        if let Some((id, digest)) = receipt {
            let task = &batch[0].task;
            if let Some(existing) = tx.query_opt(
                "SELECT fingerprint FROM leanhop_captures WHERE task=$1 AND capture_id=$2",
                &[task, &id],
            )? {
                ensure!(
                    existing.get::<_, String>(0) == digest,
                    "capture ID already used for different evidence"
                );
                return Ok(0);
            }
            tx.execute(
                "INSERT INTO leanhop_captures(task,capture_id,fingerprint) VALUES ($1,$2,$3)",
                &[task, &id, &digest],
            )?;
        }
        // Verify the existing key before adding more private text. Mixed-key
        // histories would be unreadable even with the original key.
        for task in batch
            .iter()
            .filter(|e| e.text.is_some())
            .map(|e| &e.task)
            .collect::<std::collections::BTreeSet<_>>()
        {
            if let Some(r)=tx.query_opt("SELECT event_id,sealed FROM leanhop_events WHERE task=$1 AND sealed IS NOT NULL ORDER BY ordinal LIMIT 1",&[task])?{
                let id:String=r.get(0);
                let body:Vec<u8>=r.get(1);
                open(&body,&format!("{task}\n{id}"))?;
            }
        }
        let mut count = 0;
        for e in &mut batch {
            e.normalize()?;
            let value = serde_json::to_value(&*e)?;
            let aad = format!("{}\n{}", e.task, e.id);
            let sealed = e.text.as_ref().map(|s| seal(s, &aad)).transpose()?;
            let stored=tx.execute("INSERT INTO leanhop_events (task,event_id,source,stream,seq,record,sealed) VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT DO NOTHING",&[&e.task,&e.id,&e.source,&e.stream,&(e.seq as i64),&value,&sealed])?;
            if stored == 0 {
                let row = tx
                    .query_opt(
                        "SELECT record,sealed FROM leanhop_events WHERE task=$1 AND event_id=$2",
                        &[&e.task, &e.id],
                    )?
                    .context("conflicting source position, task start or requirement revision")?;
                ensure!(row.get::<_, Value>(0) == value, "conflicting event id");
                let bytes: Option<Vec<u8>> = row.get(1);
                ensure!(
                    bytes.as_deref().map(|b| open(b, &aad)).transpose()? == e.text,
                    "conflicting private content"
                );
            }
            count += stored as usize;
        }
        tx.commit()?;
        Ok(count)
    }
    pub fn load(&mut self, task: Option<&str>, private: bool) -> Result<Vec<Event>> {
        let rows=self.0.query("SELECT record,CASE WHEN $2 THEN sealed END FROM leanhop_events WHERE $1::text IS NULL OR task=$1 ORDER BY ordinal",&[&task,&private])?;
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
