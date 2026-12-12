//! Small, loopback-only pilot. The host manages invitation and revocation.
use crate::{event::label, store::new_key, Store};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Read;
use tiny_http::{Method, Request, Response, Server};

fn hash(s: &str) -> String {
    crate::hex(&Sha256::digest(s))
}
pub fn invite(db: &mut Store, team: &str, member: &str) -> Result<String> {
    ensure!(label(team) && label(member), "invalid team or member");
    let key = new_key();
    db.0.execute(
        "INSERT INTO leanhop_members(token_hash,team,member) VALUES ($1,$2,$3)",
        &[&hash(&key), &team, &member],
    )?;
    Ok(key)
}
pub fn revoke(db: &mut Store, team: &str, member: &str) -> Result<()> {
    ensure!(
        db.0.execute(
            "DELETE FROM leanhop_members WHERE team=$1 AND member=$2",
            &[&team, &member]
        )? == 1,
        "member missing"
    );
    Ok(())
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Share {
    pub work: String,
    pub category: String,
    pub merged: bool,
    pub hops: u64,
    pub tokens: Option<u64>,
    pub checks: u64,
    pub passed: u64,
    pub corrections: u64,
}
pub fn summary(t: &Value, work: String) -> Result<Share> {
    // Reuse the same completeness logic as the dashboard, including advisor overhead.
    let total = t["workflow_tokens"].as_u64();
    Ok(Share {
        work,
        category: t["category"].as_str().context("category")?.into(),
        merged: t["status"] == "Merged",
        hops: t["hops"].as_u64().unwrap_or(0),
        tokens: total,
        checks: t["checks"].as_u64().unwrap_or(0),
        passed: t["passed"].as_u64().unwrap_or(0),
        corrections: t["corrections"].as_u64().unwrap_or(0),
    })
}
pub fn operation(store: &mut Store, token: &str, path: &str, body: &[u8]) -> Result<Value> {
    let mut tx = store.0.transaction()?;
    let key = hash(token);
    if path == "/register" {
        let next = new_key();
        ensure!(tx.execute("UPDATE leanhop_members SET active=true, token_hash=$1 WHERE token_hash=$2 AND NOT active",&[&hash(&next),&key])?==1,"invalid invitation");
        tx.commit()?;
        return Ok(json!({"member_token":next}));
    }
    let row = tx
        .query_opt(
            "SELECT team,member FROM leanhop_members WHERE token_hash=$1 AND active FOR SHARE",
            &[&key],
        )?
        .context("unauthorized")?;
    let team: String = row.get(0);
    let member: String = row.get(1);
    if path == "/share" {
        let s: Share = serde_json::from_slice(body)?;
        ensure!(
            label(&s.work)
                && label(&s.category)
                && s.passed <= s.checks
                && s.checks <= 1_000_000
                && s.corrections <= 1_000_000
                && s.hops <= 1_000_000
                && s.tokens.unwrap_or(0) <= 1_000_000_000_000,
            "invalid summary"
        );
        ensure!(tx.execute("INSERT INTO leanhop_shares(team,member,work,summary) VALUES ($1,$2,$3,$4) ON CONFLICT(team,work) DO UPDATE SET summary=EXCLUDED.summary WHERE leanhop_shares.member=EXCLUDED.member",&[&team,&member,&s.work,&serde_json::to_value(&s)?])?==1,"another member owns this delivery");
        tx.commit()?;
        return Ok(json!({"shared":true}));
    }
    ensure!(path == "/stats", "unsupported request");
    let rows=tx.query("SELECT jsonb_build_object('category',summary->>'category','members',count(distinct member),'tasks',count(*),'merged',count(*) FILTER(WHERE summary->>'merged'='true'),'mean_hops',round(avg((summary->>'hops')::numeric),1),'median_tokens',percentile_cont(.5) WITHIN GROUP(ORDER BY (summary->>'tokens')::float),'measured',count(summary->>'tokens'),'checks',sum((summary->>'checks')::numeric),'passed',sum((summary->>'passed')::numeric)) FROM leanhop_shares WHERE team=$1 GROUP BY summary->>'category' HAVING count(distinct member)>=3 ORDER BY summary->>'category'",&[&team])?;
    Ok(
        json!({"team":team,"minimum_members":3,"categories":rows.into_iter().map(|r|r.get::<_,Value>(0)).collect::<Vec<_>>()}),
    )
}
fn request(store: &mut Store, r: &mut Request) -> Result<Value> {
    ensure!(r.method() == &Method::Post, "POST only");
    let token = r
        .headers()
        .iter()
        .find(|h| h.field.equiv("Authorization"))
        .and_then(|h| h.value.as_str().strip_prefix("Bearer "))
        .context("missing credentials")?
        .to_owned();
    let mut buf = vec![];
    r.as_reader().take(8193).read_to_end(&mut buf)?;
    ensure!(buf.len() <= 8192, "large body");
    operation(store, &token, r.url(), &buf)
}
pub fn serve(store: &mut Store, port: u16) -> Result<()> {
    let server = Server::http(("127.0.0.1", port)).map_err(|e| anyhow::anyhow!("{e}"))?;
    eprintln!("Team pilot on 127.0.0.1:{port}");
    for mut r in server.incoming_requests() {
        let response = match request(store, &mut r) {
            Ok(v) => Response::from_string(v.to_string()),
            Err(_) => Response::from_string("Request rejected").with_status_code(403),
        };
        let _ = r.respond(response);
    }
    Ok(())
}
