//! Managed integrations reported by the local app-server. Keep only presentation
//! metadata. Endpoints, tool parameter schemas and secrets never enter settings.
use super::*;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub(super) enum Operation {
    Skills(u64),
    Set(String, bool),
    Servers(u64),
    Reload,
    Plugin(u64, String),
}
#[derive(Clone, Default)]
pub struct Installed {
    pub name: String,
    pub detail: String,
    pub path: String,
    pub title: String,
    pub source: String,
    pub prompt: String,
    pub enabled: bool,
    pub plugin: String,
}
#[derive(Clone, Default)]
pub struct Plugin {
    pub key: String,
    pub name: String,
    pub marketplace: String,
    pub manifest: String,
    pub publisher: String,
    pub version: String,
    pub description: String,
    pub brand_color: Option<u32>,
    pub icon_path: Option<String>,
    pub capabilities: Vec<String>,
    pub starters: Vec<String>,
    pub skills: Vec<String>,
    pub servers: Vec<String>,
    pub apps: Vec<String>,
    pub loaded: bool,
}
#[derive(Clone, Default)]
pub struct Server {
    pub name: String,
    pub plugin: String,
    pub environment: String,
    pub runtime: String,
    pub auth: String,
    pub tools: Vec<(String, String)>,
    pub resources: usize,
    pub templates: usize,
    pub failed: bool,
}
impl Server {
    fn parse(v: &Value) -> Option<Self> {
        let name = s(v, "name");
        if name.trim().is_empty() {
            return None;
        }
        let mut tools = vec![];
        if let Some(obj) = v["tools"].as_object() {
            for (name, item) in obj.iter().take(5000) {
                tools.push((name.clone(), one_line(s(item, "description"), 640)))
            }
        }
        tools.sort_by_cached_key(|v| v.0.to_lowercase());
        let runtime = match s(v, "runtimeStatus") {
            "notStarted" => "Not started",
            "starting" => "Starting",
            "connected" => "Connected",
            "authenticationRequired" => "Authentication required",
            "failed" => "Failed",
            "cancelled" => "Canceled",
            "disabled" => "Disabled",
            _ => "Configured",
        };
        let auth = match s(v, "authStatus") {
            "notLoggedIn" => "Sign-in required",
            "bearerToken" => "Token",
            "oAuth" => "OAuth",
            "unsupported" => "No sign-in",
            _ => "",
        };
        Some(Self {
            name: name.to_owned(),
            plugin: s(v, "pluginId").into(),
            environment: s(v, "environmentId").into(),
            runtime: runtime.into(),
            auth: auth.into(),
            tools,
            resources: list(v, "resources").len(),
            templates: list(v, "resourceTemplates").len(),
            failed: !v["toolsError"].is_null(),
        })
    }
}
#[derive(Clone, Default)]
pub struct CustomAgent {
    pub id: String,
    pub title: String,
    pub description: String,
}
#[derive(Default)]
pub struct Inventory {
    pub skills: Vec<Installed>,
    pub agents: Vec<CustomAgent>,
    pub cwd: String,
    pub problems: usize,
    pub changing: Option<String>,
    pub skill_error: Option<String>,
    pub servers: Vec<Server>,
    pub reading: bool,
    pub reloading: bool,
    pub server_error: Option<String>,
    pub plugins: Vec<Plugin>,
    pub detail: Option<String>,
    pub plugin_error: Option<String>,
    skill_epoch: u64,
    mcp_epoch: u64,
    detail_epoch: u64,
    cursors: HashSet<String>,
}
fn strings(v: &Value, key: &str) -> Vec<String> {
    list(v, key)
        .iter()
        .filter_map(|x| x.as_str().map(|s| one_line(s, 512)))
        .take(100)
        .collect()
}
fn names(v: &Value, key: &str) -> Vec<String> {
    list(v, key)
        .iter()
        .map(|x| s(x, "name"))
        .filter(|x| !x.is_empty())
        .take(100)
        .map(str::to_owned)
        .collect()
}
impl Inventory {
    pub(super) fn installed(&mut self, r: &Value) {
        self.detail_epoch += 1;
        self.detail = None;
        self.plugin_error = None;
        self.plugins.clear();
        for market in list(r, "marketplaces") {
            let marketplace = s(market, "name");
            for item in list(market, "plugins")
                .iter()
                .filter(|v| v["installed"] == true && v["enabled"] != false)
            {
                let ui = &item["interface"];
                let key = plugin_key(marketplace, item);
                if self.plugins.iter().any(|p| p.key == key) {
                    continue;
                }
                let version = if !s(item, "localVersion").is_empty() {
                    s(item, "localVersion")
                } else {
                    s(item, "version")
                };
                let short_name = s(item, "name");
                let icon_path = [s(ui, "composerIcon"), s(ui, "logo")]
                    .into_iter()
                    .find(|p| !p.is_empty() && Path::new(p).is_file())
                    .map(str::to_owned);
                self.plugins.push(Plugin {
                    key,
                    marketplace: marketplace.to_owned(),
                    manifest: s(market, "path").into(),
                    name: short_name.into(),
                    description: truncate(s(ui, "longDescription"), 4000),
                    brand_color: parse_hex_color(s(ui, "brandColor"))
                        .or_else(|| default_plugin_color(short_name)),
                    icon_path,
                    publisher: one_line(s(ui, "developerName"), 150),
                    version: version.into(),
                    capabilities: strings(ui, "capabilities"),
                    starters: strings(ui, "defaultPrompt"),
                    ..Default::default()
                })
            }
        }
    }
}
pub(super) fn plugin_key(market: &str, v: &Value) -> String {
    let id = s(v, "id");
    if id.contains('@') {
        format!("plugin://{id}")
    } else {
        format!("plugin://{}@{market}", s(v, "name"))
    }
}
impl Session {
    fn skills_folder(&self) -> String {
        let dir = self.chat().info.cwd.as_str();
        if dir.is_empty() {
            self.prefs.chat_root().into()
        } else {
            dir.into()
        }
    }
    pub fn skills(&mut self) {
        self.read_skills(false)
    }
    pub fn read_skills(&mut self, force: bool) {
        if !self.ready {
            return;
        }
        let cwd = self.skills_folder();
        let inv = &mut self.extensions;
        if inv.cwd != cwd {
            self.skills.clear();
            inv.skills.clear();
            inv.problems = 0
        }
        inv.cwd = cwd.clone();
        inv.skill_epoch += 1;
        inv.skill_error = None;
        let version = inv.skill_epoch;
        self.catalog.loading_skills = true;
        self.ask(
            Request::Extension(Operation::Skills(version)),
            "skills/list",
            json!({"cwds":[cwd],"forceReload":force}),
        )
    }
    pub fn change_skill(&mut self, path: &str, enable: bool) {
        let inv = &self.extensions;
        if !self.ready
            || self.catalog.loading_skills
            || inv.changing.is_some()
            || self.skills_folder() != inv.cwd
        {
            return;
        }
        let Some(skill) = inv
            .skills
            .iter()
            .find(|sk| sk.path == path && sk.enabled != enable)
        else {
            return;
        };
        if !Path::new(&skill.path).is_absolute() {
            return;
        }
        self.extensions.changing = Some(path.into());
        self.extensions.skill_error = None;
        self.ask(
            Request::Extension(Operation::Set(path.to_owned(), enable)),
            "skills/config/write",
            json!({"path":path,"enabled":enable}),
        )
    }
    fn got_skills(&mut self, epoch: u64, r: &Value) {
        if self.extensions.skill_epoch != epoch {
            return;
        }
        self.catalog.loading_skills = false;
        if self.skills_folder() != self.extensions.cwd {
            self.skills.clear();
            self.extensions.skills.clear();
            return;
        }
        let data = list(r, "data");
        let mut seen = HashSet::new();
        let mut found = vec![];
        let mut errors = 0;
        for group in data {
            if !s(group, "cwd").is_empty()
                && windows_key(s(group, "cwd")) != windows_key(&self.extensions.cwd)
            {
                continue;
            }
            errors += list(group, "errors").len();
            for v in list(group, "skills") {
                let name = s(v, "name");
                let path = s(v, "path");
                let ui = &v["interface"];
                if name.is_empty() || path.is_empty() || !seen.insert(windows_key(path)) {
                    continue;
                }
                let plugin = s(v, "pluginId");
                let scope = if !plugin.is_empty() {
                    "Plugin"
                } else {
                    match s(v, "scope") {
                        "user" => "Personal",
                        "repo" => "Project",
                        "admin" => "Managed",
                        _ => "System",
                    }
                };
                found.push(Installed {
                    name: name.into(),
                    path: path.into(),
                    title: one_line(s(ui, "displayName"), 160),
                    detail: truncate(s(v, "description"), 2400),
                    enabled: v["enabled"] != false,
                    source: scope.into(),
                    plugin: plugin.into(),
                    prompt: truncate(s(ui, "defaultPrompt"), 1200),
                })
            }
        }
        found.sort_by_cached_key(|sk| sk.name.to_lowercase());
        self.skills = found
            .iter()
            .filter(|sk| sk.enabled)
            .map(|sk| Skill {
                name: sk.name.clone(),
                description: one_line(&sk.detail, 180),
                path: sk.path.clone(),
            })
            .collect();
        self.extensions.problems = errors;
        self.extensions.skills = found;
        if !self.client.is_fixture() {
            self.merge_local_skills();
        }
    }
    pub fn server_status(&mut self) {
        if !self.ready || self.extensions.reloading {
            return;
        }
        let inv = &mut self.extensions;
        inv.mcp_epoch += 1;
        inv.servers.clear();
        inv.cursors.clear();
        inv.reading = true;
        inv.server_error = None;
        self.server_page(None)
    }
    fn server_page(&mut self, cursor: Option<String>) {
        let version = self.extensions.mcp_epoch;
        let mut params = json!({"cursor":cursor,"limit":40,"detail":"full"});
        if !self.is_new() && self.chat().resumed {
            params["threadId"] = self.active.clone().into()
        }
        self.ask(
            Request::Extension(Operation::Servers(version)),
            "mcpServerStatus/list",
            params,
        )
    }
    pub fn reload_servers(&mut self) {
        if !self.ready || self.extensions.reading || self.extensions.reloading {
            return;
        }
        self.extensions.reloading = true;
        self.extensions.server_error = None;
        self.ask(
            Request::Extension(Operation::Reload),
            "config/mcpServer/reload",
            Value::Null,
        )
    }
    pub fn inspect_plugin(&mut self, key: &str) {
        if !self.ready {
            return;
        }
        let inv = &mut self.extensions;
        let Some(p) = inv.plugins.iter().find(|p| p.key == key && !p.loaded) else {
            return;
        };
        let mut params = json!({"pluginName":p.name});
        if p.manifest.is_empty() {
            params["remoteMarketplaceName"] = p.marketplace.clone().into()
        } else {
            params["marketplacePath"] = p.manifest.clone().into()
        }
        inv.detail = Some(key.to_owned());
        inv.plugin_error = None;
        inv.detail_epoch += 1;
        let epoch = inv.detail_epoch;
        self.ask(
            Request::Extension(Operation::Plugin(epoch, key.into())),
            "plugin/read",
            params,
        )
    }
    pub(super) fn extension_error(&mut self, op: Operation) {
        let inv = &mut self.extensions;
        match op {
            Operation::Skills(epoch) if epoch == inv.skill_epoch => {
                self.catalog.loading_skills = false;
                inv.skill_error = Some("Couldn’t load skills. Try refreshing the list.".into())
            }
            Operation::Set(..) => {
                inv.changing = None;
                inv.skill_error =
                    Some("Codex couldn’t save this setting. The skill may be managed.".into())
            }
            Operation::Servers(e) if e == inv.mcp_epoch => {
                inv.reading = false;
                inv.server_error = Some("Couldn’t retrieve all MCP servers.".into())
            }
            Operation::Reload => {
                inv.reloading = false;
                inv.server_error = Some("Couldn’t reload the server configuration.".into())
            }
            Operation::Plugin(e, _) if e == inv.detail_epoch => {
                inv.detail = None;
                inv.plugin_error = Some("Additional plugin information is unavailable.".into())
            }
            _ => {}
        }
    }
    pub(super) fn extension_result(&mut self, op: Operation, r: &Value) {
        match op {
            Operation::Skills(epoch) => self.got_skills(epoch, r),
            Operation::Set(path, enable) => {
                let inv = &mut self.extensions;
                if inv.changing.as_deref() != Some(&path) {
                    return;
                }
                inv.changing = None;
                self.read_skills(true);
                if r["effectiveEnabled"] != enable {
                    self.extensions.skill_error=Some("The effective setting differs from your choice. Check managed configuration.".into())
                }
            }
            Operation::Reload => {
                self.extensions.reloading = false;
                self.server_status()
            }
            Operation::Servers(e) => {
                let inv = &mut self.extensions;
                if inv.mcp_epoch != e {
                    return;
                }
                for server in list(r, "data").iter().filter_map(Server::parse) {
                    if let Some(entry) = inv
                        .servers
                        .iter_mut()
                        .find(|v| v.name == server.name && v.environment == server.environment)
                    {
                        *entry = server
                    } else {
                        inv.servers.push(server)
                    }
                }
                inv.servers.sort_by_cached_key(|s| s.name.to_lowercase());
                let cursor = s(r, "nextCursor");
                if cursor.is_empty() {
                    inv.reading = false;
                    if !self.client.is_fixture() {
                        self.merge_local_plugins_and_mcp();
                    }
                } else if inv.cursors.len() >= 50 || !inv.cursors.insert(cursor.into()) {
                    inv.reading = false;
                    inv.server_error = Some("Showing part of the server list.".into());
                    if !self.client.is_fixture() {
                        self.merge_local_plugins_and_mcp();
                    }
                } else {
                    self.server_page(Some(cursor.into()))
                }
            }
            Operation::Plugin(e, key) => {
                let inv = &mut self.extensions;
                if inv.detail_epoch != e {
                    return;
                }
                inv.detail = None;
                let Some(p) = inv.plugins.iter_mut().find(|v| v.key == key) else {
                    return;
                };
                let body = &r["plugin"];
                if body.is_null()
                    || !s(&body["summary"], "name").is_empty()
                        && s(&body["summary"], "name") != p.name
                {
                    inv.plugin_error =
                        Some("Plugin information changed. Refresh installed plugins.".into());
                    return;
                }
                if !s(body, "description").is_empty() {
                    p.description = truncate(s(body, "description"), 4000)
                }
                p.skills = names(body, "skills");
                p.servers = strings(body, "mcpServers");
                p.apps = names(body, "apps");
                p.loaded = true;
            }
        }
    }
}

pub(crate) fn parse_hex_color(raw: &str) -> Option<u32> {
    let hex = raw.trim().strip_prefix('#')?;
    (hex.len() == 6)
        .then(|| u32::from_str_radix(hex, 16).ok())
        .flatten()
}

pub(crate) fn default_plugin_color(name: &str) -> Option<u32> {
    match name.to_ascii_lowercase().as_str() {
        "context-mode" => Some(0xf59e0b),
        "ponytail" => Some(0x8b5cf6),
        "browser" => Some(0x013b7b),
        "chrome" => Some(0x10a37f),
        "computer-use" => Some(0x2563eb),
        "visualize" => Some(0x0169cc),
        "plan" => Some(0x10a37f),
        "documents" => Some(0x2563eb),
        "pdf" => Some(0xdc2626),
        "presentations" => Some(0xc43e1c),
        "spreadsheets" => Some(0x107c41),
        "template-creator" => Some(0x10a37f),
        "deep-research" => Some(0x4f46e5),
        "latex" => Some(0x2563eb),
        _ => None,
    }
}

fn strip_verbatim(raw: &str) -> PathBuf {
    let cleaned = raw
        .trim()
        .strip_prefix(r"\\?\")
        .or_else(|| raw.trim().strip_prefix("//?/"))
        .unwrap_or(raw.trim());
    PathBuf::from(cleaned)
}

pub(crate) fn parse_skill_frontmatter(text: &str) -> (String, String) {
    let content = text.trim_start_matches('\u{feff}');
    let mut name = String::new();
    let mut description = String::new();
    let mut lines = content.lines();
    if lines.next().is_some_and(|l| l.trim() == "---") {
        let mut active_key: Option<&str> = None;
        for line in lines {
            let trimmed = line.trim();
            if trimmed == "---" || trimmed == "..." {
                break;
            }
            if line.starts_with([' ', '\t']) && active_key == Some("description") {
                if !trimmed.is_empty() {
                    if !description.is_empty() {
                        description.push(' ');
                    }
                    description.push_str(trimmed);
                }
                continue;
            }
            active_key = None;
            if let Some((key, rest)) = line.split_once(':') {
                let key = key.trim();
                let val = rest.trim().trim_matches(['"', '\'']).trim();
                match key {
                    "name" if name.is_empty() => name = val.to_owned(),
                    "description" if description.is_empty() => {
                        if matches!(val, ">" | "|" | ">-" | "|-") {
                            active_key = Some("description");
                        } else {
                            description = val.to_owned();
                            if description.is_empty() {
                                active_key = Some("description");
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if description.is_empty() {
        for line in content.lines() {
            let t = line.trim();
            if !t.is_empty() && !t.starts_with('#') && t != "---" {
                description = one_line(t, 220);
                break;
            }
        }
    }
    (one_line(&name, 120), one_line(&description, 280))
}

#[derive(Default)]
pub(crate) struct LocalDiscovery {
    pub plugins: Vec<Plugin>,
    pub mentions: Vec<Mention>,
    pub servers: Vec<Server>,
    pub disabled_skills: HashSet<String>,
    pub plugin_skill_dirs: Vec<(String, PathBuf)>,
}

fn is_raster_icon(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| {
                ext.eq_ignore_ascii_case("png")
                    || ext.eq_ignore_ascii_case("webp")
                    || ext.eq_ignore_ascii_case("jpg")
                    || ext.eq_ignore_ascii_case("jpeg")
            })
}

fn resolve_plugin_icon_path(plugin_dir: &Path, ui: &Value, short: &str) -> Option<String> {
    for rel in [s(ui, "composerIcon"), s(ui, "logo"), s(ui, "logoDark")] {
        if rel.is_empty() {
            continue;
        }
        let candidate = if Path::new(rel).is_absolute() {
            PathBuf::from(rel)
        } else {
            plugin_dir.join(rel.trim_start_matches("./"))
        };
        if is_raster_icon(&candidate) {
            return Some(candidate.to_string_lossy().into_owned());
        }
    }
    let slug_png = format!("assets/{short}.png");
    for rel in [
        "assets/composer-icon.png",
        "assets/app-icon.png",
        "assets/codex-icon.png",
        "assets/icon.png",
        "assets/logo.png",
        "assets/google-chrome-composer.png",
        slug_png.as_str(),
    ] {
        let candidate = plugin_dir.join(rel);
        if is_raster_icon(&candidate) {
            return Some(candidate.to_string_lossy().into_owned());
        }
    }
    None
}

fn read_plugin_manifest(plugin_root: &Path) -> Option<(PathBuf, Value)> {
    for rel in [
        ".codex-plugin/plugin.json",
        ".claude-plugin/plugin.json",
        "plugin.json",
    ] {
        let path = plugin_root.join(rel);
        if path.is_file()
            && let Ok(text) = fs::read_to_string(&path)
            && let Ok(val) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
        {
            return Some((path, val));
        }
    }
    None
}

fn resolve_marketplace_plugin_dir(
    market_root: &Path,
    plugin_name: &str,
    bundled_fallback: Option<&Path>,
) -> Option<PathBuf> {
    let manifest = market_root.join(".agents/plugins/marketplace.json");
    if manifest.is_file()
        && let Ok(text) = fs::read_to_string(&manifest)
        && let Ok(val) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
    {
        for entry in list(&val, "plugins") {
            if s(entry, "name").eq_ignore_ascii_case(plugin_name) {
                let rel = s(&entry["source"], "path");
                if !rel.is_empty() {
                    let candidate = market_root.join(rel.trim_start_matches("./"));
                    if candidate.is_dir() {
                        return Some(candidate);
                    }
                }
            }
        }
    }
    for candidate in [
        market_root.join("plugins").join(plugin_name),
        market_root.join(plugin_name),
    ] {
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    if let Some(bundled) = bundled_fallback {
        let candidate = bundled.join(plugin_name);
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    None
}

pub(crate) fn discover_local_config(
    codex_home: &Path,
    bundled_plugins: Option<&Path>,
) -> LocalDiscovery {
    let mut out = LocalDiscovery::default();
    let cfg_path = codex_home.join("config.toml");
    let Ok(raw) = fs::read_to_string(&cfg_path) else {
        return out;
    };
    let Ok(table) = raw.trim_start_matches('\u{feff}').parse::<toml::Table>() else {
        return out;
    };

    if let Some(skills_cfg) = table
        .get("skills")
        .and_then(toml::Value::as_table)
        .and_then(|t| t.get("config"))
        .and_then(toml::Value::as_array)
    {
        for item in skills_cfg {
            if item.get("enabled").and_then(toml::Value::as_bool) == Some(false)
                && let Some(path) = item.get("path").and_then(toml::Value::as_str)
            {
                out.disabled_skills.insert(windows_key(path));
            }
        }
    }

    let mut marketplaces: HashMap<String, PathBuf> = HashMap::new();
    if let Some(markets) = table.get("marketplaces").and_then(toml::Value::as_table) {
        for (name, val) in markets {
            if let Some(source) = val.get("source").and_then(toml::Value::as_str) {
                marketplaces.insert(name.clone(), strip_verbatim(source));
            }
        }
    }

    if let Some(plugins_tbl) = table.get("plugins").and_then(toml::Value::as_table) {
        for (full_id, val) in plugins_tbl {
            if val.get("enabled").and_then(toml::Value::as_bool) == Some(false) {
                continue;
            }
            let Some((short, market)) = full_id.split_once('@') else {
                continue;
            };
            let market_dir = marketplaces
                .get(market)
                .cloned()
                .unwrap_or_else(|| codex_home.join("integrations").join(market));
            let bundled = (market == "openai-bundled").then_some(bundled_plugins).flatten();
            let Some(plugin_dir) = resolve_marketplace_plugin_dir(&market_dir, short, bundled)
            else {
                continue;
            };
            let Some((manifest_path, manifest)) = read_plugin_manifest(&plugin_dir) else {
                continue;
            };
            let ui = &manifest["interface"];
            let display = s(ui, "displayName");
            let short_desc = s(ui, "shortDescription");
            let long_desc = s(ui, "longDescription");
            let top_desc = s(&manifest, "description");
            // Skip internal/headless runtime glue plugins that lack a user-facing interface block.
            if ui.is_null() || (display.is_empty() && short_desc.is_empty()) {
                continue;
            }
            let summary = if !short_desc.is_empty() {
                short_desc
            } else if !top_desc.is_empty() {
                top_desc
            } else {
                long_desc
            };
            let title = if display.is_empty() { short } else { display };
            let color = parse_hex_color(s(ui, "brandColor"))
                .or_else(|| default_plugin_color(short));
            let icon_path = resolve_plugin_icon_path(&plugin_dir, ui, short);
            let key = format!("plugin://{full_id}");
            let mut skill_names = Vec::new();
            let skills_rel = s(&manifest, "skills");
            if !skills_rel.is_empty() {
                let skills_dir = plugin_dir.join(skills_rel.trim_start_matches("./"));
                if skills_dir.is_dir() {
                    if let Ok(entries) = fs::read_dir(&skills_dir) {
                        for entry in entries.flatten() {
                            let p = entry.path();
                            if p.is_dir()
                                && p.join("SKILL.md").is_file()
                                && let Some(n) = p.file_name().and_then(|x| x.to_str())
                            {
                                skill_names.push(n.to_owned());
                            }
                        }
                    }
                    out.plugin_skill_dirs.push((full_id.clone(), skills_dir));
                }
            }
            let mut mcp_names = Vec::new();
            if let Some(obj) = manifest.get("mcpServers").and_then(Value::as_object) {
                mcp_names.extend(obj.keys().cloned());
            } else if let Some(rel) = manifest.get("mcpServers").and_then(Value::as_str) {
                let mcp_path = plugin_dir.join(rel.trim_start_matches("./"));
                if let Ok(text) = fs::read_to_string(&mcp_path)
                    && let Ok(val) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
                {
                    if let Some(obj) = val.get("mcpServers").and_then(Value::as_object) {
                        mcp_names.extend(obj.keys().cloned());
                    } else if let Some(obj) = val.as_object() {
                        mcp_names.extend(obj.keys().cloned());
                    }
                }
            }
            out.mentions.push(Mention {
                name: title.to_owned(),
                description: one_line(summary, 180),
                path: key.clone(),
                brand_color: color,
                icon_path: icon_path.clone(),
            });
            out.plugins.push(Plugin {
                key,
                name: short.to_owned(),
                marketplace: market.to_owned(),
                manifest: manifest_path.to_string_lossy().into_owned(),
                publisher: one_line(s(ui, "developerName"), 150),
                version: s(&manifest, "version").to_owned(),
                description: truncate(
                    if !long_desc.is_empty() { long_desc } else { summary },
                    4000,
                ),
                brand_color: color,
                icon_path,
                capabilities: strings(ui, "capabilities"),
                starters: strings(ui, "defaultPrompt"),
                skills: skill_names,
                servers: mcp_names,
                apps: Vec::new(),
                loaded: true,
            });
        }
    }

    if let Some(servers_tbl) = table.get("mcp_servers").and_then(toml::Value::as_table) {
        for (name, val) in servers_tbl {
            if val.get("enabled").and_then(toml::Value::as_bool) == Some(false) {
                continue;
            }
            // Internal browser/CUA runtime worker is not a user-facing MCP integration.
            if name.eq_ignore_ascii_case("node_repl") {
                continue;
            }
            out.servers.push(Server {
                name: name.clone(),
                plugin: String::new(),
                environment: String::new(),
                runtime: "Configured".into(),
                auth: String::new(),
                tools: Vec::new(),
                resources: 0,
                templates: 0,
                failed: false,
            });
        }
    }

    out.mentions.sort_by_key(|m| m.name.to_lowercase());
    out.plugins.sort_by_key(|p| p.name.to_lowercase());
    out.servers.sort_by_key(|s| s.name.to_lowercase());
    out
}

fn scan_skills_root(
    root: &Path,
    scope: &str,
    plugin_id: &str,
    disabled: &HashSet<String>,
    seen: &mut HashSet<String>,
    out: &mut Vec<Installed>,
) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let dir_name = entry.file_name().to_string_lossy().into_owned();
        if dir_name.starts_with('.') {
            continue;
        }
        let skill_file = dir.join("SKILL.md");
        if !skill_file.is_file() {
            continue;
        }
        let path_str = skill_file.to_string_lossy().into_owned();
        let key = windows_key(&path_str);
        if !seen.insert(key.clone()) {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&skill_file) else {
            continue;
        };
        let (parsed_name, detail) = parse_skill_frontmatter(&raw);
        let name = if parsed_name.is_empty() {
            dir_name
        } else {
            parsed_name
        };
        if name.is_empty() {
            continue;
        }
        out.push(Installed {
            name: name.clone(),
            detail,
            path: path_str,
            title: String::new(),
            source: scope.to_owned(),
            prompt: String::new(),
            enabled: !disabled.contains(&key),
            plugin: plugin_id.to_owned(),
        });
    }
}

pub(crate) fn humanize_slug(raw: &str) -> String {
    raw.split(['-', '_', ' '])
        .filter(|part| !part.is_empty())
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "cli" => "CLI".to_owned(),
            "url" => "URL".to_owned(),
            "pdf" => "PDF".to_owned(),
            "ai" => "AI".to_owned(),
            "mcp" => "MCP".to_owned(),
            "ui" => "UI".to_owned(),
            "pr" => "PR".to_owned(),
            "ru" => "Ru".to_owned(),
            "with" | "and" | "or" | "of" | "to" | "for" | "in" | "the" => part.to_lowercase(),
            _ => {
                let mut ch = part.chars();
                match ch.next() {
                    Some(first) => first.to_uppercase().to_string() + ch.as_str(),
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn discover_local_agents(cwd: &str, codex_home: &Path) -> Vec<CustomAgent> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut dirs = Vec::new();
    if !cwd.is_empty() {
        dirs.push(Path::new(cwd).join(".codex/agents"));
    }
    dirs.push(codex_home.join("agents"));
    for dir in dirs {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file()
                || path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_none_or(|ext| !ext.eq_ignore_ascii_case("toml"))
            {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(tbl) = raw.trim_start_matches('\u{feff}').parse::<toml::Table>() else {
                continue;
            };
            let fallback_id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            let id = tbl
                .get("name")
                .and_then(toml::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(fallback_id);
            if id.is_empty() || !seen.insert(id.to_ascii_lowercase()) {
                continue;
            }
            let desc = tbl
                .get("description")
                .and_then(toml::Value::as_str)
                .map(|d| one_line(d, 220))
                .unwrap_or_default();
            out.push(CustomAgent {
                id: id.to_owned(),
                title: humanize_slug(id),
                description: desc,
            });
        }
    }
    out.sort_by_cached_key(|a| a.title.to_lowercase());
    out
}

pub(crate) fn discover_local_skills(
    cwd: &str,
    codex_home: &Path,
    user_home: Option<&Path>,
    disabled: &HashSet<String>,
    plugin_skill_dirs: &[(String, PathBuf)],
) -> Vec<Installed> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    if !cwd.is_empty() {
        let base = Path::new(cwd);
        scan_skills_root(&base.join(".codex/skills"), "Project", "", disabled, &mut seen, &mut found);
        scan_skills_root(&base.join(".agents/skills"), "Project", "", disabled, &mut seen, &mut found);
    }
    let home_skills = codex_home.join("skills");
    scan_skills_root(&home_skills, "Personal", "", disabled, &mut seen, &mut found);
    scan_skills_root(&home_skills.join(".system"), "System", "", disabled, &mut seen, &mut found);
    if let Some(uh) = user_home {
        let u_skills = uh.join(".codex/skills");
        if windows_key(&u_skills.to_string_lossy()) != windows_key(&home_skills.to_string_lossy()) {
            scan_skills_root(&u_skills, "Personal", "", disabled, &mut seen, &mut found);
            scan_skills_root(&u_skills.join(".system"), "System", "", disabled, &mut seen, &mut found);
        }
        scan_skills_root(&uh.join(".agents/skills"), "Personal", "", disabled, &mut seen, &mut found);
    }
    for (plugin_id, dir) in plugin_skill_dirs {
        scan_skills_root(dir, "Plugin", plugin_id, disabled, &mut seen, &mut found);
    }
    found.sort_by_cached_key(|sk| sk.name.to_lowercase());
    found
}

impl Session {
    pub(crate) fn merge_local_extensions(&mut self) {
        self.merge_local_plugins_and_mcp();
        self.merge_local_skills();
        self.merge_local_agents();
    }

    pub(crate) fn merge_local_agents(&mut self) {
        let home = crate::transport::codex_home();
        let cwd = self.skills_folder();
        self.extensions.agents = discover_local_agents(&cwd, &home);
    }

    pub(crate) fn merge_local_plugins_and_mcp(&mut self) {
        let home = crate::transport::codex_home();
        let bundled = crate::home_motion::codex_resources()
            .into_iter()
            .map(|p| p.join("plugins/openai-bundled/plugins"))
            .find(|p| p.is_dir());
        let local = discover_local_config(&home, bundled.as_deref());
        for plug in local.plugins {
            if let Some(existing) = self.extensions.plugins.iter_mut().find(|existing| {
                existing.key.eq_ignore_ascii_case(&plug.key)
                    || existing.name.eq_ignore_ascii_case(&plug.name)
            }) {
                if existing.icon_path.is_none() {
                    existing.icon_path = plug.icon_path;
                }
                if existing.brand_color.is_none() {
                    existing.brand_color = plug.brand_color;
                }
            } else {
                self.extensions.plugins.push(plug);
            }
        }
        for mention in local.mentions {
            if let Some(existing) = self.plugins.iter_mut().find(|existing| {
                existing.path.eq_ignore_ascii_case(&mention.path)
                    || existing.name.eq_ignore_ascii_case(&mention.name)
            }) {
                if existing.icon_path.is_none() {
                    existing.icon_path = mention.icon_path;
                }
                if existing.brand_color.is_none() {
                    existing.brand_color = mention.brand_color;
                }
            } else {
                self.plugins.push(mention);
            }
        }
        if let Some(bundled_dir) = bundled.as_deref() {
            let probe = |slug: &str| {
                let dir = bundled_dir.join(slug);
                if dir.is_dir() {
                    let manifest_ui = read_plugin_manifest(&dir)
                        .map(|(_, val)| val["interface"].clone())
                        .unwrap_or(Value::Null);
                    resolve_plugin_icon_path(&dir, &manifest_ui, slug)
                } else {
                    None
                }
            };
            for plug in &mut self.extensions.plugins {
                if plug.icon_path.is_none() {
                    plug.icon_path = probe(&plug.name);
                }
            }
            for mention in &mut self.plugins {
                if mention.icon_path.is_none() {
                    let slug = mention
                        .path
                        .strip_prefix("plugin://")
                        .and_then(|s| s.split_once('@').map(|(n, _)| n))
                        .map(str::to_owned)
                        .unwrap_or_else(|| mention.name.to_ascii_lowercase().replace(' ', "-"));
                    mention.icon_path = probe(&slug);
                }
            }
        }
        self.plugins.sort_by_key(|m| m.name.to_lowercase());
        for srv in local.servers {
            if !self
                .extensions
                .servers
                .iter()
                .any(|existing| existing.name.eq_ignore_ascii_case(&srv.name))
            {
                self.extensions.servers.push(srv);
            }
        }
        self.extensions
            .servers
            .sort_by_cached_key(|s| s.name.to_lowercase());
    }

    pub(crate) fn merge_local_skills(&mut self) {
        let home = crate::transport::codex_home();
        let bundled = crate::home_motion::codex_resources()
            .into_iter()
            .map(|p| p.join("plugins/openai-bundled/plugins"))
            .find(|p| p.is_dir());
        let local_cfg = discover_local_config(&home, bundled.as_deref());
        let user_home = std::env::var_os("USERPROFILE").map(PathBuf::from);
        let cwd = self.skills_folder();
        if self.extensions.cwd.is_empty() {
            self.extensions.cwd = cwd.clone();
        }
        let discovered = discover_local_skills(
            &cwd,
            &home,
            user_home.as_deref(),
            &local_cfg.disabled_skills,
            &local_cfg.plugin_skill_dirs,
        );
        for sk in discovered {
            let key = windows_key(&sk.path);
            let exists = self.extensions.skills.iter().any(|existing| {
                windows_key(&existing.path) == key || existing.name.eq_ignore_ascii_case(&sk.name)
            });
            if !exists {
                self.extensions.skills.push(sk);
            }
        }
        self.extensions
            .skills
            .sort_by_cached_key(|sk| sk.name.to_lowercase());
        self.skills = self
            .extensions
            .skills
            .iter()
            .filter(|sk| sk.enabled)
            .map(|sk| Skill {
                name: sk.name.clone(),
                description: one_line(&sk.detail, 180),
                path: sk.path.clone(),
            })
            .collect();
    }
}

#[cfg(debug_assertions)]
impl Session {
    pub fn example_inventory(&mut self) {
        self.catalog.loading_skills = false;
        self.catalog.loading_apps = false;
        self.catalog.loading_plugins = false;
        self.extensions.cwd = self.skills_folder();
        self.got_skills(self.extensions.skill_epoch,&json!({"data":[{"skills":[
            {"name":"layout-check","interface":{"displayName":"Layout check","defaultPrompt":"Compare the current window at desktop and compact widths."},"path":r"D:\Sample\skills\layout-check\SKILL.md","scope":"repo","enabled":true,"description":"Compare the same screen at several sizes and check alignment, wrapping and keyboard focus."},
            {"name":"review-branch","interface":{"displayName":"Review branch"},"path":r"D:\Sample\skills\review-branch\SKILL.md","scope":"repo","enabled":true,"description":"Inspect the change set against a local base branch."},
            {"name":"notes","interface":{"displayName":"Release notes"},"scope":"user","enabled":true,"description":"Summarize recent commits for a public release.","path":r"D:\Sample\skills\notes\SKILL.md"},
            {"name":"draft-guide","interface":{"displayName":"Draft a guide"},"scope":"user","enabled":false,"description":"Turn a working example into a step-by-step guide.","path":r"D:\Sample\skills\draft-guide\SKILL.md"},
            {"name":"screen-capture","interface":{"displayName":"Capture a window"},"scope":"user","pluginId":"sample@local","description":"Save a picture of one app window.","path":r"D:\Sample\skills\screen-capture\SKILL.md"}
        ]}]}));
        self.parse_plugins(&json!({"marketplaces":[{"name":"local","plugins":[
            {"installed":true,"enabled":true,"id":"sample@local","name":"sample","localVersion":"1.1","interface":{"displayName":"Window capture","developerName":"Example","shortDescription":"Capture and compare local windows.","longDescription":"Capture an app window and compare its layout with a previous version. Review the screenshot before sharing.","defaultPrompt":["Compare the compact and wide views.","Capture the open project window."]}},
            {"installed":true,"enabled":true,"id":"slides@local","name":"slides","interface":{"displayName":"Presentation tools","shortDescription":"Build slides and speaker notes from a document."}},
            {"installed":true,"enabled":true,"id":"charts@local","name":"charts","interface":{"displayName":"Charts","shortDescription":"Visualize a local spreadsheet."}}
        ]}]}));
        let p = &mut self.extensions.plugins[0];
        p.loaded = true;
        p.skills = vec!["Capture a window".into()];
        p.servers = vec!["window_capture".into()];
        self.extensions.servers=[
            json!({"name":"documentation","runtimeStatus":"connected","tools":{"search":{"description":"Find pages matching a question."},"open_page":{"description":"Read a documentation page by its title."},"list_sections":{"description":"Show available documentation sections."}},"resources":[0,1]}),
            json!({"name":"project_notes","runtimeStatus":"notStarted"}),
            json!({"name":"window_capture","pluginId":"sample@local","runtimeStatus":"connected","tools":{"snapshot":{"description":"Capture the current window."}}}),
        ].iter().filter_map(Server::parse).collect();
        self.extensions.reading = false;
    }
}

#[cfg(test)]
mod discovery_tests {
    use super::*;

    #[test]
    fn parses_skill_frontmatter_and_fallback_body() {
        let md = "---\nname: humanizer-ru\ndescription: \"Remove AI patterns from Russian prose.\"\n---\n# Title\nBody";
        assert_eq!(
            parse_skill_frontmatter(md),
            (
                "humanizer-ru".into(),
                "Remove AI patterns from Russian prose.".into()
            )
        );
        let folded = "---\nname: ctx-stats\ndescription: >\n  Show context savings\n  and session stats.\n---\n";
        assert_eq!(
            parse_skill_frontmatter(folded),
            (
                "ctx-stats".into(),
                "Show context savings and session stats.".into()
            )
        );
        let plain = "# Heading\nFirst paragraph line.";
        assert_eq!(
            parse_skill_frontmatter(plain),
            (String::new(), "First paragraph line.".into())
        );
    }

    #[test]
    fn discovers_local_plugins_mcp_and_skills_respecting_disabled() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("codex-home");
        let proj = tmp.path().join("project");
        let market = home.join("integrations/context-mode/marketplace");
        let plug_dir = market.join("plugins/claude-code");
        fs::create_dir_all(market.join(".agents/plugins")).unwrap();
        fs::create_dir_all(plug_dir.join(".codex-plugin")).unwrap();
        fs::create_dir_all(plug_dir.join("assets")).unwrap();
        fs::write(plug_dir.join("assets/composer-icon.png"), b"\x89PNG").unwrap();
        fs::create_dir_all(plug_dir.join("codex/skills/ctx-stats")).unwrap();
        fs::create_dir_all(home.join("skills/humanizer-ru")).unwrap();
        fs::create_dir_all(home.join("skills/.system/openai-docs")).unwrap();
        fs::create_dir_all(proj.join(".codex/skills/repo-check")).unwrap();

        fs::write(
            market.join(".agents/plugins/marketplace.json"),
            r#"{"name":"context-mode","plugins":[{"name":"context-mode","source":{"source":"local","path":"./plugins/claude-code"}}]}"#,
        )
        .unwrap();
        fs::write(
            plug_dir.join(".codex-plugin/plugin.json"),
            r#"{"name":"context-mode","version":"2.2.18","description":"Context window saver","interface":{"displayName":"context-mode"},"skills":"./codex/skills/"}"#,
        )
        .unwrap();
        fs::write(
            plug_dir.join("codex/skills/ctx-stats/SKILL.md"),
            "---\nname: ctx-stats\ndescription: Session stats\n---\n",
        )
        .unwrap();
        let disabled_skill_path = home.join("skills/humanizer-ru/SKILL.md");
        fs::write(
            &disabled_skill_path,
            "---\nname: humanizer-ru\ndescription: Humanize Russian text\n---\n",
        )
        .unwrap();
        fs::write(
            home.join("skills/.system/openai-docs/SKILL.md"),
            "---\nname: openai-docs\ndescription: Official OpenAI docs\n---\n",
        )
        .unwrap();
        fs::write(
            proj.join(".codex/skills/repo-check/SKILL.md"),
            "---\nname: repo-check\ndescription: Verify repository invariants\n---\n",
        )
        .unwrap();

        let cfg = format!(
            r#"
[[skills.config]]
path = '{}'
enabled = false

[marketplaces.context-mode]
source_type = "local"
source = '{}'

[plugins."context-mode@context-mode"]
enabled = true

[mcp_servers.autocad]
command = "autocad-mcp.exe"

[mcp_servers.node_repl]
command = "node_repl.exe"
"#,
            disabled_skill_path.display(),
            market.display()
        );
        fs::write(home.join("config.toml"), cfg).unwrap();

        let local = discover_local_config(&home, None);
        assert_eq!(local.mentions.len(), 1);
        assert_eq!(local.mentions[0].name, "context-mode");
        assert_eq!(local.mentions[0].brand_color, Some(0xf59e0b));
        assert!(
            local.mentions[0]
                .icon_path
                .as_deref()
                .is_some_and(|p| p.ends_with("composer-icon.png"))
        );
        assert_eq!(local.servers.len(), 1);
        assert_eq!(local.servers[0].name, "autocad");

        let skills = discover_local_skills(
            proj.to_str().unwrap(),
            &home,
            None,
            &local.disabled_skills,
            &local.plugin_skill_dirs,
        );
        let by_name: HashMap<_, _> = skills.iter().map(|s| (s.name.as_str(), s)).collect();
        assert_eq!(by_name["repo-check"].source, "Project");
        assert!(by_name["repo-check"].enabled);
        assert_eq!(by_name["humanizer-ru"].source, "Personal");
        assert!(!by_name["humanizer-ru"].enabled);
        assert_eq!(by_name["openai-docs"].source, "System");
        assert!(by_name["openai-docs"].enabled);
        assert_eq!(by_name["ctx-stats"].source, "Plugin");
        assert_eq!(by_name["ctx-stats"].plugin, "context-mode@context-mode");

        fs::create_dir_all(home.join("agents")).unwrap();
        fs::write(
            home.join("agents/sol_flash_builder.toml"),
            "name = \"sol_flash_builder\"\ndescription = \"Implement bundle\"\n",
        )
        .unwrap();
        let agents = discover_local_agents(proj.to_str().unwrap(), &home);
        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0].id, "sol_flash_builder");
        assert_eq!(agents[0].title, "Sol Flash Builder");
        assert_eq!(agents[0].description, "Implement bundle");
    }
}
