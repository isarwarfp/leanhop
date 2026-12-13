//! Store a small manifest over reusable patch objects, or just a local commit ID.
use super::{git, Privacy, Run};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};

/// Count recognizable added Rust function declarations. Partial hunks can miss functions.
fn functions(text: &str) -> usize {
    let mut parser = tree_sitter::Parser::new();
    if parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .is_err()
    {
        return 0;
    }
    let Some(tree) = parser.parse(text, None) else {
        return 0;
    };
    let mut cursor = tree.walk();
    let mut count = 0;
    loop {
        if cursor.node().kind() == "function_item" {
            count += 1;
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return count;
            }
        }
    }
}

impl Run {
    /// Build a checkpoint relative to the immutable task baseline. Keep Git-backed code in Git.
    pub(super) fn checkpoint(
        &self,
        revision: Option<&str>,
        external: Option<&str>,
    ) -> Result<Value> {
        let state = &self.state;
        ensure!(
            state.events[0].field("time_basis") != "import" || revision.is_some(),
            "historical checkpoints require a commit"
        );
        let root = &state.root;
        let commit = match revision {
            Some(id) => Some(id.to_owned()),
            None if git::clean(root)? => Some(git::head(root)?),
            _ => None,
        };
        let patch = git::diff(root, &state.base, commit.as_deref())?;
        let stamp = self.vault.id(&patch);
        if state.open && commit.is_none() && external.is_none() {
            if let Some(old) = self
                .events()
                .iter()
                .rev()
                .take_while(|e| e.kind != "turn.started")
                .find(|e| {
                    e.kind == "checkpoint.recorded"
                        && e.field("revision") == "workspace"
                        && e.field("stamp") == stamp
                        && e.field("external_ref").is_empty()
                })
            {
                return Ok(old.data.clone());
            }
        }
        let mut data = json!({"base":state.base,"revision":commit.as_deref().unwrap_or("workspace"),
            "external_ref":external,"complete":false,"key_ref":self.vault.id(state.session.as_bytes())});
        let mut boundaries = vec![0];
        let mut keys = Vec::new();
        let mut complete = state.privacy != Privacy::Metadata;
        let mut offset = 0;
        let mut head = "";
        let mut added = 0;
        let mut removed = 0;
        let mut rust = String::new();
        let mut in_hunk = false;
        let mut files = 0;
        let text = match std::str::from_utf8(&patch) {
            Ok(text) => text,
            Err(_) => return Ok(data),
        };
        for raw in text.split_inclusive('\n') {
            let start = offset;
            offset += raw.len();
            let line = raw.trim_end_matches('\n');
            if line.starts_with("diff --git ") {
                if start > 0 {
                    boundaries.push(start);
                }
                head = line;
                let path = line.to_ascii_lowercase();
                if [
                    "/.env",
                    "/.ssh/",
                    "/.aws/",
                    "/id_rsa",
                    "/id_ed25519",
                    ".pem",
                    ".key",
                    "/.npmrc",
                    "/credentials",
                    "/secrets.",
                ]
                .iter()
                .any(|name| path.contains(name))
                {
                    complete = false;
                }
                files += 1;
                in_hunk = false;
                continue;
            }
            if line.starts_with("@@ ") {
                in_hunk = true;
                continue;
            }
            if !in_hunk {
                if line.starts_with("Binary files")
                    || line.ends_with(" 160000")
                    || line.ends_with(" 120000")
                {
                    complete = false;
                }
                continue;
            }
            if let Some(s) = line.strip_prefix('+') {
                added += 1;
                if head.ends_with(".rs") && rust.len() < 262144 && s.len() < 8192 {
                    rust.push_str(s);
                    rust.push('\n');
                }
            } else if line.starts_with('-') {
                removed += 1;
            } else {
                continue;
            }
            if complete && keys.len() < 50000 {
                keys.push(
                    self.vault
                        .id(format!("{}\0{head}\0{line}", state.session).as_bytes()),
                );
            }
        }
        data["files"] = json!(files);
        data["added"] = json!(added);
        data["removed"] = json!(removed);
        data["functions"] = json!(if rust.is_empty() { 0 } else { functions(&rust) });
        if !complete {
            return Ok(data);
        }
        data["complete"] = json!(true);
        data["stamp"] = json!(stamp);
        // Preserve large diffs for exact replay even when line-by-line scoring is too expensive.
        if added + removed <= 50000 {
            data["fingerprints"] = json!(self.vault.put(&serde_json::to_vec(&keys)?)?);
        }
        if commit.is_none() {
            let mut blobs = Vec::new();
            boundaries.push(patch.len());
            for span in boundaries.windows(2) {
                for chunk in patch[span[0]..span[1]].chunks(64 * 1024) {
                    blobs.push(self.vault.put(chunk)?);
                }
            }
            data["patch_ref"] = json!(self.vault.put(&serde_json::to_vec(&blobs)?)?);
        }
        Ok(data)
    }

    /// Reassemble the exact patch from encrypted chunks or verify a fresh diff of a Git reference.
    pub(super) fn patch(&self, d: &Value) -> Result<Vec<u8>> {
        ensure!(
            d["complete"] == true,
            "patch unavailable in this privacy mode or incomplete checkpoint"
        );
        let bytes = if let Some(id) = d["patch_ref"].as_str() {
            let ids: Vec<String> = serde_json::from_slice(&self.vault.get(id)?)?;
            let mut out = Vec::new();
            for name in ids {
                out.extend(self.vault.get(&name)?);
            }
            out
        } else {
            git::diff(
                &self.state.root,
                &self.state.base,
                Some(d["revision"].as_str().context("missing commit")?),
            )?
        };
        ensure!(
            d["stamp"] == self.vault.id(&bytes),
            "patch verification failed"
        );
        Ok(bytes)
    }

    /// Compare only compatible observations. Leave unmeasurable distances unknown.
    pub(super) fn compare_to(&mut self, accepted: &Value) -> Result<()> {
        let Some(id) = accepted["fingerprints"].as_str() else {
            return Ok(());
        };
        let keys: Value = serde_json::from_slice(&self.vault.get(id)?)?;
        for e in self
            .state
            .events
            .iter_mut()
            .filter(|e| e.kind == "checkpoint.recorded")
        {
            let Some(name) = e.data["fingerprints"].as_str() else {
                continue;
            };
            let before = serde_json::from_slice(&self.vault.get(name)?)?;
            if let Some((d, missing)) = crate::report::overlap(&before, &keys) {
                e.data["unmatched_lines"] = json!(missing);
                e.data["distance_ppm"] = json!((1_000_000.0 * d).round() as u64);
                e.data["target"] = accepted["revision"].clone();
            }
        }
        Ok(())
    }
}
