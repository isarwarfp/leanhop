//! Client calls to the loopback team pilot.
use anyhow::{Context, Result};
use leanhop::{reconstruct, team, Store};
use serde_json::{json, Value};

pub(super) fn request(path: &str, body: Value) -> Result<Value> {
    let port = std::env::var("LEANHOP_TEAM_PORT")
        .unwrap_or("7685".into())
        .parse::<u16>()?;
    let token = std::env::var("LEANHOP_TEAM_TOKEN")?;
    let response = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .post(&format!("http://127.0.0.1:{port}/{path}"))
        .set("Authorization", &format!("Bearer {token}"))
        .send_json(body)
        .map_err(|_| anyhow::anyhow!("team request failed"))?;
    Ok(response.into_json::<Value>()?)
}

pub(super) fn register() -> Result<()> {
    println!("{}", request("register", json!({}))?);
    Ok(())
}

pub(super) fn stats() -> Result<()> {
    println!(
        "{}",
        serde_json::to_string_pretty(&request("stats", json!({}))?)?
    );
    Ok(())
}

#[derive(clap::Args)]
pub(super) struct Share {
    task: String,
    work: String,
    #[arg(long)]
    send: bool,
}

impl Share {
    pub(super) fn execute(self, db: &mut Store) -> Result<()> {
        let tasks = reconstruct(&db.load(Some(&self.task), false)?, false)?;
        let task = tasks.first().context("unknown task")?;
        let summary = serde_json::to_value(team::summary(task, self.work)?)?;
        println!("{}", serde_json::to_string_pretty(&summary)?);
        if self.send {
            request("share", summary)?;
        }
        Ok(())
    }
}
