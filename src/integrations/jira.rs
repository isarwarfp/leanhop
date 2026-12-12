//! Fetch selected Jira Cloud fields for a private task on explicit request.
use anyhow::{anyhow, ensure, Context, Result};
use serde_json::Value;

fn jira_text(v: &Value, s: &mut String) {
    if let Some(t) = v.as_str().or(v["text"].as_str()) {
        s.push_str(t);
        s.push(' ')
    }
    if let Some(items) = v["content"].as_array() {
        for i in items {
            jira_text(i, s)
        }
    }
}

pub fn jira(site: &str, key: &str, custom: Option<&str>) -> Result<String> {
    ensure!(
        site.ends_with(".atlassian.net")
            && site
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c)),
        "expected a Jira Cloud hostname"
    );
    ensure!(
        key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'),
        "invalid ticket"
    );
    let mut fields = "summary,description,updated".to_string();
    if let Some(f) = custom {
        ensure!(
            f.starts_with("customfield_") && f[12..].bytes().all(|c| c.is_ascii_digit()),
            "invalid custom field"
        );
        fields.push(',');
        fields.push_str(f)
    }
    use base64::Engine;
    let token = std::env::var("LEANHOP_JIRA_TOKEN")
        .context("set LEANHOP_JIRA_TOKEN to a Jira API token")?;
    let email = std::env::var("LEANHOP_JIRA_EMAIL").context("set LEANHOP_JIRA_EMAIL")?;
    let auth = base64::engine::general_purpose::STANDARD.encode(format!("{email}:{token}"));
    let v: Value = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .get(&format!("https://{site}/rest/api/3/issue/{key}"))
        .query("fields", &fields)
        .set("Authorization", &format!("Basic {auth}"))
        .call()
        .map_err(|_| anyhow!("Jira request failed. Check read permission and site"))?
        .into_json()?;
    let mut s = String::new();
    for field in ["summary", "description"].into_iter().chain(custom) {
        jira_text(&v["fields"][field], &mut s)
    }
    ensure!(!s.is_empty(), "no readable fields");
    Ok(s)
}
