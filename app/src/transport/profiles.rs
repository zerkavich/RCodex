use anyhow::{Context, Result, bail};
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    #[default]
    Daily,
    Broke,
    Work,
    Custom(String),
}

impl Profile {
    pub const ALL: [Self; 3] = [Self::Daily, Self::Broke, Self::Work];
    pub fn name(&self) -> &str {
        match self {
            Self::Daily => "daily",
            Self::Broke => "broke",
            Self::Work => "work",
            Self::Custom(name) => name,
        }
    }
    pub fn label(&self) -> &str {
        match self {
            Self::Daily => "Daily",
            Self::Broke => "Broke",
            Self::Work => "Work",
            Self::Custom(name) => name,
        }
    }
    pub fn parse(s: &str) -> Result<Self> {
        Self::available().into_iter()
            .find(|p| p.name().eq_ignore_ascii_case(s))
            .with_context(|| format!("Unknown connection profile: {s}"))
    }

    pub fn available() -> Vec<Self> {
        let mut custom = Vec::new();
        for entry in fs::read_dir(codex_home()).into_iter().flatten().flatten() {
            if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
                continue;
            }
            let filename = entry.file_name();
            if let Some(name) = filename.to_str().and_then(|file| file.strip_suffix(".config.toml"))
                && custom_name(name).is_ok()
            {
                custom.push(Self::Custom(name.into()));
            }
        }
        custom.sort_by_cached_key(|profile| profile.name().to_lowercase());
        Self::ALL.into_iter().chain(custom).collect()
    }

    pub fn save(name: &str, model: &str, effort: &str, mcp: bool) -> Result<Self> {
        custom_name(name)?;
        anyhow::ensure!(!model.is_empty() && !model.chars().any(char::is_whitespace), "Enter a model ID.");
        anyhow::ensure!(matches!(effort, "low" | "medium" | "high" | "xhigh"), "Invalid reasoning level.");
        let home = codex_home();
        let base = fs::read_to_string(home.join("config.toml"))?;
        let base = base.trim_start_matches('\u{feff}').parse::<toml::Table>()?;
        let mut overlay = toml::Table::new();
        for (key, value) in [("model", model), ("model_reasoning_effort", effort)] {
            overlay.insert(key.into(), toml::Value::String(value.into()));
        }
        if !mcp && let Some(servers) = base.get("mcp_servers").and_then(toml::Value::as_table) {
            let disabled = servers.iter().map(|(name, server)| {
                let mut config = toml::Table::new();
                for key in ["command", "url"] {
                    if let Some(value) = server.get(key) {
                        config.insert(key.into(), value.clone());
                    }
                }
                config.insert("enabled".into(), toml::Value::Boolean(false));
                (name.clone(), toml::Value::Table(config))
            }).collect::<toml::Table>();
            overlay.insert("mcp_servers".into(), toml::Value::Table(disabled));
        }
        flatten(&overlay, &[], &mut Vec::new())?;
        let mut staged = tempfile::NamedTempFile::new_in(&home)?;
        use std::io::Write;
        staged.write_all(overlay.to_string().as_bytes())?;
        staged.persist_noclobber(home.join(format!("{name}.config.toml")))
            .context("Cannot save profile. Check whether the name is already in use.")?;
        Ok(Self::Custom(name.into()))
    }

    pub fn locked_model(&self) -> Option<(&'static str, &'static str)> {
        (*self == Self::Broke).then_some(("gpt-6.1-terra", "medium"))
    }
}

fn custom_name(name: &str) -> Result<()> {
    crate::workspace::document::new_name(name)?;
    anyhow::ensure!(
        !Profile::ALL.iter().any(|profile| profile.name().eq_ignore_ascii_case(name)) && format!("{name}.config.toml").encode_utf16().count() <= 255,
        "Choose a different profile name."
    );
    Ok(())
}

pub fn codex_home() -> PathBuf {
    env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"D:\.codex"))
}

#[derive(Clone, Debug)]
pub(super) struct LaunchConfig {
    profile: Profile,
    home: PathBuf,
    overrides: Vec<String>,
    pub provider_target: Option<(String, String)>,
}

fn detect_provider_target(
    base: &toml::Table,
    overlay: &toml::Table,
) -> Option<(String, String)> {
    let explicit = overlay
        .get("model_provider")
        .or_else(|| base.get("model_provider"))
        .and_then(toml::Value::as_str)
        .filter(|s| !s.is_empty());

    let extract_path = |table: &toml::Table, name: &str| -> Option<String> {
        table
            .get("model_providers")
            .and_then(toml::Value::as_table)
            .and_then(|p| p.get(name))
            .and_then(toml::Value::as_table)
            .and_then(|p| p.get("base_url"))
            .and_then(toml::Value::as_str)
            .and_then(|raw| url::Url::parse(raw).ok())
            .filter(|url| matches!(url.scheme(), "http" | "https"))
            .map(|url| url.path().trim_end_matches('/').to_owned())
    };

    if let Some(name) = explicit {
        // Respect explicit custom-profile override of the active provider's base_url.
        if extract_path(overlay, name).is_some() {
            return None;
        }
        if let Some(path) = extract_path(base, name) {
            return Some((name.to_owned(), path));
        }
    }

    if let Some(providers) = base.get("model_providers").and_then(toml::Value::as_table) {
        for (name, _) in providers {
            if extract_path(overlay, name).is_some() {
                continue;
            }
            if let Some(path) = extract_path(base, name) {
                return Some((name.clone(), path));
            }
        }
    }
    None
}

impl LaunchConfig {
    #[allow(dead_code)]
    pub fn load(profile: Profile) -> Result<Self> {
        Self::load_at_with_opts(profile, &codex_home(), false)
    }
    pub fn load_with_opts(profile: Profile, allow_local_repl: bool) -> Result<Self> {
        Self::load_at_with_opts(profile, &codex_home(), allow_local_repl)
    }
    #[allow(dead_code)]
    pub fn load_at(profile: Profile, home: &Path) -> Result<Self> {
        Self::load_at_with_opts(profile, home, false)
    }
    pub fn load_at_with_opts(profile: Profile, home: &Path, allow_local_repl: bool) -> Result<Self> {
        let read = |name: &str| {
            fs::read_to_string(home.join(name))
                .with_context(|| format!("Cannot read profile configuration {name}"))
        };
        let base = if profile == Profile::Work && !home.join("config.toml").is_file() {
            String::new()
        } else {
            read("config.toml")?
        };
        let daily = match &profile {
            Profile::Daily => read("daily.config.toml")?,
            Profile::Custom(name) => {
                custom_name(name)?;
                read(&format!("{name}.config.toml"))?
            }
            _ => String::new(),
        };
        let broke = if matches!(profile, Profile::Daily | Profile::Broke) {
            read("broke.config.toml")?
        } else {
            String::new()
        };
        let mut result =
            Self::from_texts_with_opts(profile, &base, &daily, &broke, allow_local_repl)?;
        result.home = home.to_path_buf();
        Ok(result)
    }

    #[allow(dead_code)]
    pub fn from_texts(profile: Profile, base: &str, daily: &str, broke: &str) -> Result<Self> {
        Self::from_texts_with_opts(profile, base, daily, broke, false)
    }

    pub fn from_texts_with_opts(
        profile: Profile,
        base: &str,
        daily: &str,
        broke: &str,
        allow_local_repl: bool,
    ) -> Result<Self> {
        let parse = |s: &str| {
            s.trim_start_matches('\u{feff}')
                .parse::<toml::Table>()
                .context("Invalid connection profile TOML")
        };
        let base = parse(base)?;
        let broke = parse(broke)?;
        let mut overlay = match profile {
            Profile::Daily | Profile::Custom(_) => parse(daily)?,
            Profile::Broke => broke.clone(),
            Profile::Work => toml::Table::new(),
        };
        let provider_target = detect_provider_target(&base, &overlay);
        if matches!(profile, Profile::Daily | Profile::Broke) {
            let mut names: BTreeSet<String> = ["autocad", "smeta-online", "cua_repl", "node_repl"]
                .into_iter()
                .map(str::to_owned)
                .collect();
            for source in [&base, &broke, &overlay] {
                if let Some(table) = source.get("mcp_servers").and_then(toml::Value::as_table) {
                    names.extend(table.keys().cloned());
                }
            }
            if profile == Profile::Broke {
                names.insert("context-mode".into());
            } else {
                names.remove("context-mode");
                if allow_local_repl {
                    names.remove("cua_repl");
                    names.remove("node_repl");
                }
            }
            let mut disabled = Vec::new();
            for name in names {
                let source = [&overlay, &broke, &base]
                    .into_iter()
                    .filter_map(|table| table.get("mcp_servers")?.get(&name)?.as_table())
                    .find(|server| server.contains_key("command") || server.contains_key("url"));
                let Some(source) = source else {
                    bail!(
                        "Missing transport for disabled MCP {name}; define command/url in the profile configuration"
                    );
                };
                let mut transport = toml::Table::new();
                for key in ["command", "url"] {
                    if let Some(v) = source.get(key) {
                        transport.insert(key.into(), v.clone());
                    }
                }
                if transport.is_empty() {
                    bail!("Missing command/url for disabled MCP {name}");
                }
                transport.insert("enabled".into(), toml::Value::Boolean(false));
                disabled.push((name, toml::Value::Table(transport)));
            }
            let servers = overlay
                .entry("mcp_servers")
                .or_insert_with(|| toml::Value::Table(toml::Table::new()))
                .as_table_mut()
                .context("mcp_servers must be a table")?;
            for (name, value) in disabled {
                servers.insert(name, value);
            }
        }
        if let Some((model, effort)) = profile.locked_model() {
            for (key, value) in [
                ("model", model),
                ("model_reasoning_effort", effort),
                ("plan_mode_reasoning_effort", effort),
            ] {
                overlay.insert(key.into(), toml::Value::String(value.into()));
            }
        }
        let mut overrides = Vec::new();
        flatten(&overlay, &[], &mut overrides)?;
        Ok(Self {
            profile,
            home: codex_home(),
            overrides,
            provider_target,
        })
    }

    pub fn configure(&self, command: &mut Command) {
        command
            .env("CODEX_HOME", &self.home)
            .env("CODEX_PROFILE", self.profile.name());
        for value in &self.overrides {
            command.args(["-c", value]);
        }
    }
}

fn flatten(table: &toml::Table, prefix: &[String], output: &mut Vec<String>) -> Result<()> {
    for (key, value) in table {
        if key.is_empty()
            || !key
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
        {
            bail!("Profile key cannot be represented by Codex -c: {key}");
        }
        let mut path = prefix.to_vec();
        path.push(key.clone());
        if let Some(table) = value.as_table() {
            flatten(table, &path, output)?;
        } else {
            // Codex splits this path literally; TOML-quoted key segments are not accepted.
            let key = path.join(".");
            output.push(format!("{key}={value}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: &str = "model='old'\n[mcp_servers.autocad]\ncommand='C:\\path with space\\cad.exe'\n[mcp_servers.smeta-online]\ncommand='smeta'\n[mcp_servers.cua_repl]\ncommand='cua'\n[mcp_servers.node_repl]\ncommand='node'\n[mcp_servers.context-mode]\ncommand='context'\n";
    #[test]
    fn profile_overrides_are_roundtrippable_and_preserve_transport() {
        let c = LaunchConfig::from_texts(
            Profile::Broke,
            BASE,
            "",
            "model='gpt-6.1-terra'\nmodel_reasoning_effort='medium'\n[agents]\nmax_threads=1",
        )
        .unwrap();
        assert!(c.overrides.contains(&"model=\"gpt-6.1-terra\"".into()));
        assert!(
            c.overrides
                .contains(&"model_reasoning_effort=\"medium\"".into())
        );
        for value in &c.overrides {
            let _: toml::Table = value.parse().unwrap();
        }
        assert!(
            c.overrides
                .iter()
                .any(|s| s.contains("context-mode") && s.ends_with("enabled=false"))
        );
        assert!(c.overrides.iter().any(|s| s.contains("path with space")));
        assert!(c.overrides.iter().any(|s| s.contains("max_threads")));
        assert!(!c.overrides.iter().any(|s| s.contains("--profile")));
    }
    #[test]
    fn daily_keeps_context_and_work_has_no_overrides() {
        let base = BASE.split_once("[mcp_servers.context-mode]").unwrap().0;
        let daily = LaunchConfig::from_texts(
            Profile::Daily,
            base,
            "model='daily'",
            "[mcp_servers.context-mode]\ncommand='placeholder'\nenabled=false",
        )
        .unwrap();
        assert!(!daily.overrides.iter().any(|v| v.contains("context-mode")));
        assert!(daily.overrides.contains(&"model=\"daily\"".into()));
        let work = LaunchConfig::from_texts(Profile::Work, BASE, "", "").unwrap();
        assert!(work.overrides.is_empty());
    }
    #[test]
    fn disabled_override_without_transport_uses_global_command() {
        let c = LaunchConfig::from_texts(
            Profile::Daily,
            BASE,
            "[mcp_servers.autocad]\nenabled=false",
            "",
        )
        .unwrap();
        assert!(
            c.overrides
                .iter()
                .any(|s| s.contains("autocad.command=") && s.contains("path with space"))
        );
        assert!(LaunchConfig::from_texts(Profile::Daily, BASE, "['bad.key']\na=1", "").is_err());
    }
    #[test]
    fn missing_disabled_transport_is_error() {
        assert!(LaunchConfig::from_texts(Profile::Broke, "model='x'", "", "").is_err());
    }
    #[test]
    fn allow_local_repl_keeps_cua_and_node_repl_enabled_in_daily() {
        let base = "model='x'\n[mcp_servers.autocad]\ncommand='cad.exe'\n[mcp_servers.smeta-online]\ncommand='smeta.exe'\n[mcp_servers.cua_repl]\ncommand='node.exe'\n[mcp_servers.node_repl]\ncommand='node.exe'\n";
        let cfg = LaunchConfig::from_texts_with_opts(Profile::Daily, base, "", "", true).unwrap();
        let joined = cfg.overrides.join("\n");
        assert!(joined.contains("mcp_servers.autocad.enabled=false"));
        assert!(joined.contains("mcp_servers.smeta-online.enabled=false"));
        assert!(!joined.contains("mcp_servers.cua_repl.enabled=false"));
        assert!(!joined.contains("mcp_servers.node_repl.enabled=false"));
    }
    #[test]
    fn detects_universal_active_provider_and_respects_overlay() {
        let base = "model_provider='myproxy'\n[model_providers.myproxy]\nbase_url='https://api.example.com/v1/responses/'\n";
        let cfg = LaunchConfig::from_texts(Profile::Work, base, "", "").unwrap();
        assert_eq!(
            cfg.provider_target,
            Some(("myproxy".into(), "/v1/responses".into()))
        );
        let custom = LaunchConfig::from_texts(
            Profile::Custom("alt".into()),
            base,
            "[model_providers.myproxy]\nbase_url='https://override.example.com/v2'",
            "",
        )
        .unwrap();
        assert_eq!(custom.provider_target, None);
    }
}
