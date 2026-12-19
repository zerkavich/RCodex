use super::*;
use semver::Version;
use std::{collections::HashSet, ffi::OsStr, time::Instant};

fn version(path: &Path) -> Option<Version> {
    let mut child = hidden(path)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let Ok(job) = contain(&child) else {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                drop(job);
                let output = child.wait_with_output().ok()?;
                return str::from_utf8(&output.stdout)
                    .ok()?
                    .split_whitespace()
                    .find_map(|value| value.parse().ok());
            }
            Ok(Some(_)) => return None,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            _ => {
                drop(job);
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn bundled(path: &Path) -> impl Iterator<Item = PathBuf> {
    [
        "codex.exe",
        r"node_modules\@openai\codex\node_modules\@openai\codex-win32-x64\vendor\x86_64-pc-windows-msvc\bin\codex.exe",
        r"node_modules\@openai\codex\vendor\x86_64-pc-windows-msvc\bin\codex.exe",
        r"node_modules\@openai\codex\node_modules\@openai\codex-win32-x64\vendor\x86_64-pc-windows-msvc\codex\codex.exe",
        r"node_modules\@openai\codex-win32-x64\vendor\x86_64-pc-windows-msvc\bin\codex.exe",
        r"node_modules\@openai\codex-win32-x64\vendor\x86_64-pc-windows-msvc\codex\codex.exe",
    ]
    .into_iter()
    .map(|file| path.join(file))
    .filter(|path| path.is_file())
}

fn newest(
    candidates: impl IntoIterator<Item = PathBuf>,
    mut probe: impl FnMut(&Path) -> Option<Version>,
) -> Option<PathBuf> {
    let mut seen = HashSet::new();
    candidates
        .into_iter()
        .filter(|path| seen.insert(path.clone()))
        .filter_map(|path| {
            let version = probe(&path)?;
            let modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
            Some((version, modified, path))
        })
        .max()
        .map(|(_, _, path)| path)
}

fn installed() -> Vec<PathBuf> {
    let mut candidates: Vec<_> = crate::home_motion::codex_resources()
        .into_iter()
        .map(|path| path.join("codex.exe"))
        .collect();
    for root in [
        env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("WindowsApps")),
        env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Microsoft/WindowsApps")),
    ]
    .into_iter()
    .flatten()
    {
        for entry in package_entries(root, "OpenAI.Codex_") {
            candidates.push(entry.join("app/resources/codex.exe"));
        }
    }
    if let Some(home) = env::var_os("USERPROFILE").map(PathBuf::from) {
        for root in [".vscode/extensions", ".vscode-insiders/extensions"] {
            for extension in package_entries(home.join(root), "openai.chatgpt-") {
                candidates.push(extension.join("bin/windows-x86_64/codex.exe"));
                candidates.push(extension.join("codex.exe"));
            }
        }
    }
    if let Some(appdata) = env::var_os("APPDATA").map(PathBuf::from) {
        candidates.extend(bundled(&appdata.join("npm")));
    }
    candidates.retain(|path| path.is_file());
    candidates
}

fn package_entries(root: PathBuf, prefix: &str) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(move |entry| entry.file_name().to_string_lossy().starts_with(prefix))
        .map(|entry| entry.path())
}

fn discover(
    explicit: Option<&OsStr>,
    path: Option<&OsStr>,
    installed: impl FnOnce() -> Vec<PathBuf>,
    mut probe: impl FnMut(&Path) -> Option<Version>,
) -> Result<PathBuf> {
    if let Some(path) = explicit.map(PathBuf::from) {
        if path.is_absolute() && path.is_file() && probe(&path).is_some() {
            return Ok(path);
        }
        bail!("CODEX_RUST_CLI must point to a working absolute codex.exe path");
    }
    if let Some(path) = path
        && let Some(exe) = env::split_paths(path)
            .filter(|path| path.is_absolute())
            .flat_map(|path| bundled(&path).collect::<Vec<_>>())
            .find(|exe| probe(exe).is_some())
    {
        return Ok(exe);
    }
    newest(installed(), probe).context(
        "Cannot locate a working codex.exe. Install the Codex CLI or set CODEX_RUST_CLI to its absolute path and reconnect.",
    )
}

pub fn find_codex() -> Result<PathBuf> {
    discover(
        env::var_os("CODEX_RUST_CLI").as_deref(),
        env::var_os("PATH").as_deref(),
        installed,
        version,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_and_path_precede_installed_candidates() {
        let root = tempfile::tempdir().unwrap();
        let exe = root.path().join("codex.exe");
        fs::write(&exe, b"").unwrap();
        let fallback = || vec![PathBuf::from("fallback")];
        let working = |p: &Path| Some(Version::new(1, u64::from(p != exe), 0));
        assert_eq!(
            discover(Some(exe.as_os_str()), None, fallback, working).unwrap(),
            exe
        );
        assert_eq!(
            discover(None, Some(root.path().as_os_str()), fallback, working).unwrap(),
            exe
        );
        assert!(discover(Some(OsStr::new("relative.exe")), None, fallback, working).is_err());
        assert_eq!(
            discover(None, Some(root.path().as_os_str()), fallback, |p| {
                (p != exe).then(|| Version::new(1, 1, 0))
            })
            .unwrap(),
            Path::new("fallback")
        );
    }

    #[test]
    fn fallback_selects_latest_working_cli_version() {
        let selected = newest(
            ["stable", "older", "broken", "alpha"].map(PathBuf::from),
            |p| {
                match p.to_str()? {
                    "stable" => "0.10.0",
                    "older" => "0.9.0",
                    "alpha" => "0.11.0-alpha.5.1",
                    _ => return None,
                }
                .parse()
                .ok()
            },
        );
        assert_eq!(selected, Some(PathBuf::from("alpha")));
    }
}
