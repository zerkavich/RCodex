//! Managed integrations reported by the local app-server. Keep only presentation
//! metadata. Endpoints, tool parameter schemas and secrets never enter settings.
use super::*;
use std::collections::HashSet;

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
#[derive(Default)]
pub struct Inventory {
    pub skills: Vec<Installed>,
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
                self.plugins.push(Plugin {
                    key,
                    marketplace: marketplace.to_owned(),
                    manifest: s(market, "path").into(),
                    name: s(item, "name").into(),
                    description: truncate(s(ui, "longDescription"), 4000),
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
                    inv.reading = false
                } else if inv.cursors.len() >= 50 || !inv.cursors.insert(cursor.into()) {
                    inv.reading = false;
                    inv.server_error = Some("Showing part of the server list.".into())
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
