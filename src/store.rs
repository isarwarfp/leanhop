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
        self.0
            .batch_execute(include_str!("../migrations/001.sql"))?;
        self.0
            .batch_execute(include_str!("../migrations/002.sql"))?;
        Ok(())
    }
    pub fn append(&mut self, events: &[Event]) -> Result<usize> {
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
    pub fn forget(&mut self, task: &str) -> Result<()> {
        ensure!(label(task), "invalid task");
        let mut tx = self.0.transaction()?;
        tx.query_one("SELECT pg_advisory_xact_lock(hashtext($1))", &[&task])?;
        ensure!(
            tx.execute("DELETE FROM leanhop_events WHERE task=$1", &[&task])? > 0,
            "unknown task"
        );
        tx.execute("INSERT INTO leanhop_deleted(task) VALUES($1)", &[&task])?;
        tx.commit()?;
        Ok(())
    }
}
