//! Explicit upload of sealed objects. No remote storage is contacted by the recorder.
use super::Run;
use anyhow::{ensure, Context, Result};
use rusty_s3::{Bucket, Credentials, S3Action, UrlStyle};
use std::time::Duration;

impl Run {
    /// Upload immutable encrypted blobs first. Publish the sealed index only after every PUT succeeds.
    pub fn archive(&self, destination: &str, endpoint: Option<&str>) -> Result<()> {
        ensure!(self.state.accepted, "finish the task first");
        let prefix = destination
            .strip_prefix("s3://")
            .context("expected s3://bucket/prefix")?
            .trim_end_matches('/');
        ensure!(
            !prefix.is_empty()
                && !prefix.starts_with('/')
                && !prefix.contains("..")
                && prefix
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._/".contains(&b)),
            "invalid S3 destination"
        );
        let (name, path) = prefix.split_once('/').unwrap_or((prefix, ""));
        let region = std::env::var("AWS_REGION").unwrap_or_else(|_| "us-east-1".into());
        ensure!(
            region
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-'),
            "invalid region"
        );
        let aws = format!("https://s3.{region}.amazonaws.com");
        let url = endpoint.unwrap_or(&aws);
        let local = url
            .strip_prefix("http://127.0.0.1:")
            .is_some_and(|p| p.parse::<u16>().is_ok());
        ensure!(
            local || url.starts_with("https://"),
            "use a loopback or HTTPS endpoint"
        );
        let bucket = Bucket::new(url.parse()?, UrlStyle::Path, name.to_owned(), region)?;
        let creds =
            Credentials::from_env().context("set AWS_ACCESS_KEY_ID and AWS_SECRET_ACCESS_KEY")?;
        let client = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(60))
            .build();
        let upload = |name: &str| -> Result<()> {
            let key = format!("{path}/{}/{name}", self.state.session);
            let url = bucket
                .put_object(Some(&creds), key.trim_start_matches('/'))
                .sign(Duration::from_secs(300));
            let bytes = std::fs::read(self.vault.root.join(name))?;
            let resp = client
                .put(url.as_str())
                .send_bytes(&bytes)
                .map_err(|_| anyhow::anyhow!("encrypted object upload failed"))?;
            ensure!((200..300).contains(&resp.status()), "S3 upload rejected");
            Ok(())
        };
        for entry in std::fs::read_dir(self.vault.root.join("objects"))? {
            let item = entry?;
            let name = item.file_name();
            let id = name.to_str().context("invalid object name")?;
            self.vault.get(id)?;
            upload(&format!("objects/{id}"))?;
        }
        upload("index.lh")?;
        println!("s3://{prefix}/{}", self.state.session);
        Ok(())
    }
}
