//! Remote launch targets: Local, WSL distro, or SSH host (`~/.ssh/config`).
use super::hidden;
use std::{env, fs, path::PathBuf, process::Command};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteTarget {
    Local,
    Wsl(String),
    Ssh(String),
}

impl RemoteTarget {
    pub fn label(&self) -> String {
        match self {
            Self::Local => "Local".into(),
            Self::Wsl(distro) => format!("WSL: {distro}"),
            Self::Ssh(host) => format!("SSH: {host}"),
        }
    }

    pub fn parse_spec(spec: &str) -> Self {
        let s = spec.trim();
        if let Some(d) = s.strip_prefix("wsl:")
            && !d.trim().is_empty()
        {
            return Self::Wsl(d.trim().to_owned());
        }
        if let Some(h) = s.strip_prefix("ssh:")
            && !h.trim().is_empty()
        {
            return Self::Ssh(h.trim().to_owned());
        }
        Self::Local
    }

    pub fn command_for(&self) -> Option<Command> {
        match self {
            Self::Local => None,
            Self::Wsl(distro) => {
                let mut cmd = hidden("wsl.exe");
                cmd.args(["-d", distro, "--", "codex", "app-server", "--listen", "stdio://"]);
                Some(cmd)
            }
            Self::Ssh(host) => {
                let mut cmd = hidden("ssh.exe");
                cmd.args([
                    "-o",
                    "BatchMode=yes",
                    "-o",
                    "ServerAliveInterval=15",
                    host,
                    "codex",
                    "app-server",
                    "--listen",
                    "stdio://",
                ]);
                Some(cmd)
            }
        }
    }
}

pub fn list_wsl_distros() -> Vec<String> {
    let Ok(out) = hidden("wsl.exe").args(["-l", "-q"]).output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    // wsl.exe prints UTF-16LE on Windows.
    let decoded = if out.stdout.len() >= 2 && out.stdout[1] == 0 {
        let u16s: Vec<u16> = out
            .stdout
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    decoded
        .lines()
        .map(|l| l.trim().trim_matches('\0').to_owned())
        .filter(|l| !l.is_empty())
        .collect()
}

pub fn parse_ssh_hosts(config_text: &str) -> Vec<String> {
    let mut hosts = Vec::new();
    for line in config_text.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        let mut parts = trimmed.split_whitespace();
        if let Some(key) = parts.next()
            && key.eq_ignore_ascii_case("Host")
        {
            for alias in parts {
                if !alias.contains('*') && !alias.contains('?') && !hosts.contains(&alias.to_owned()) {
                    hosts.push(alias.to_owned());
                }
            }
        }
    }
    hosts
}

pub fn list_ssh_hosts() -> Vec<String> {
    let Some(home) = env::var_os("USERPROFILE").map(PathBuf::from) else {
        return Vec::new();
    };
    let path = home.join(".ssh").join("config");
    fs::read_to_string(path)
        .map(|s| parse_ssh_hosts(&s))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ssh_hosts_and_remote_specs() {
        let cfg = "# comment\nHost *\n  ServerAliveInterval 60\nHost devbox prod-1\n  HostName 10.0.0.2\n";
        assert_eq!(parse_ssh_hosts(cfg), vec!["devbox", "prod-1"]);
        assert_eq!(RemoteTarget::parse_spec("wsl:Ubuntu"), RemoteTarget::Wsl("Ubuntu".into()));
        assert_eq!(RemoteTarget::parse_spec("ssh:devbox"), RemoteTarget::Ssh("devbox".into()));
        assert_eq!(RemoteTarget::parse_spec(""), RemoteTarget::Local);
    }
}
