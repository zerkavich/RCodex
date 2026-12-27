//! Lightweight GitHub Releases update checker & local diagnostic bundle exporter.
//! Uses Windows built-in `curl.exe` with short timeouts (zero new Cargo deps).
use crate::transport::{DATA, hidden};
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::{fs, path::PathBuf};

const RELEASES_API: &str = "https://api.github.com/repos/zerkavich/RCodex/releases/latest";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub url: String,
    pub has_update: bool,
}

pub fn parse_release_json(current: &str, body: &str) -> Result<UpdateInfo> {
    let v: Value = serde_json::from_str(body).context("Invalid GitHub release JSON")?;
    let tag = v["tag_name"].as_str().unwrap_or("").trim();
    if tag.is_empty() {
        bail!("No release tag found.");
    }
    let latest_clean = tag.trim_start_matches('v').split('-').next().unwrap_or(tag);
    let current_clean = current.trim_start_matches('v');
    let has_update = match (
        semver::Version::parse(latest_clean),
        semver::Version::parse(current_clean),
    ) {
        (Ok(lat), Ok(cur)) => lat > cur,
        _ => latest_clean != current_clean,
    };
    let url = v["html_url"]
        .as_str()
        .unwrap_or("https://github.com/zerkavich/RCodex/releases")
        .to_owned();
    Ok(UpdateInfo {
        current: current.to_owned(),
        latest: tag.to_owned(),
        url,
        has_update,
    })
}

pub fn check_latest_release() -> Result<UpdateInfo> {
    let output = hidden("curl.exe")
        .args([
            "-sS",
            "--max-time",
            "8",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: RCodex-Updater",
            RELEASES_API,
        ])
        .output()
        .context("curl.exe unavailable")?;
    if !output.status.success() {
        bail!("Could not reach GitHub Releases.");
    }
    let body = String::from_utf8_lossy(&output.stdout);
    parse_release_json(env!("CARGO_PKG_VERSION"), &body)
}

pub fn export_diagnostic_bundle(summary: &str) -> Result<PathBuf> {
    let dir = PathBuf::from(DATA).join("diagnostics");
    fs::create_dir_all(&dir)?;
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let path = dir.join(format!("rcodex-diag-{ts}.txt"));
    let last_err = fs::read_to_string(PathBuf::from(DATA).join("last-error.txt")).unwrap_or_default();
    let content = format!(
        "RCodex v{}\nTimestamp: {}\nOS: Windows\n\n=== Summary ===\n{summary}\n\n=== last-error.txt ===\n{last_err}\n",
        env!("CARGO_PKG_VERSION"),
        chrono::Local::now()
    );
    fs::write(&path, content)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_release_semver_cleanly() {
        let j = r#"{"tag_name":"v0.3.0","html_url":"https://github.com/zerkavich/RCodex/releases/tag/v0.3.0"}"#;
        let info = parse_release_json("0.2.0", j).unwrap();
        assert!(info.has_update);
        let same = parse_release_json("0.3.0", j).unwrap();
        assert!(!same.has_update);
    }
}
