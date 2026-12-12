//! CLI-only report output. Write by exclusive creation with owner-only access.
use anyhow::{Context, Result};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn save(path: &Path, data: &str) -> Result<()> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path).with_context(|| {
        format!(
            "cannot create {}. Choose a new filename in a writable directory",
            path.display()
        )
    })?;
    file.write_all(data.as_bytes())?;
    file.sync_all()?;
    Ok(())
}

pub fn html(out: Option<PathBuf>, open: bool, data: &str) -> Result<()> {
    let path = out.unwrap_or_else(|| {
        std::env::temp_dir().join(format!("leanhop-{}.html", uuid::Uuid::new_v4()))
    });
    if open {
        anyhow::ensure!(
            path.extension().is_some_and(|s| s == "html"),
            "use an .html filename with --open"
        );
    }
    save(&path, data)?;
    eprintln!("Report saved to {}", path.display());
    if open {
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else if cfg!(target_os = "windows") {
            "explorer.exe"
        } else {
            "xdg-open"
        };
        if !Command::new(opener)
            .arg(path.canonicalize()?)
            .status()
            .is_ok_and(|s| s.success())
        {
            eprintln!("Open the saved HTML file in a browser to view it.");
        }
    }
    Ok(())
}
