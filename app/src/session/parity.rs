//! Extended app-server protocol state for full parity with official Codex Desktop:
//! plugin marketplace install/uninstall, MCP OAuth/CRUD, apps catalog, providers,
//! experimental features, Windows Sandbox readiness/setup, hooks, external agent import,
//! feedback saving, and local `codex_app` dynamic tool calls (`item/tool/call`).
use super::*;

#[derive(Clone, Debug)]
pub(super) enum ParityRequest {
    PluginList,
    PluginInstall(String),
    PluginUninstall(String),
    PluginReconcile,
    MarketplaceAdd(String),
    MarketplaceRemove(String),
    MarketplaceUpgrade,
    AppList,
    AppRead,
    McpOAuthLogin(String),
    ConfigWrite(String),
    ConfigRequirements,
    ProviderList,
    ProviderSetDefault(String),
    ProviderConfigWrite,
    ExperimentalList,
    ExperimentalToggle(String, bool),
    PermissionProfiles,
    SkillsExtraRoots,
    SkillsExtraRootsSync,
    SandboxReadiness,
    SandboxSetup,
    HooksList,
    ExternalDetect,
    ExternalImport,
    ExternalHistories,
    ExternalRecordHistory,
    FeedbackSave,
    FeedbackUpload,
    McpToolCall(String, String),
    McpResourceRead(String, String),
    ProviderCaps,
    ConfigBatchWrite(String),
    PluginSkillRead,
    #[allow(dead_code)]
    ThreadLoadedList,
    ThreadItemsList,
    ThreadShellCommand,
    ThreadAttachmentsList,
    ThreadAttachmentMutate(String),
    ThreadInjectItems,
    FsOp(String),
    CommandExec,
    #[allow(dead_code)]
    PluginShare(String),
    #[allow(dead_code)]
    AccountGatewayOAuth(String),
    #[allow(dead_code)]
    AccountMeta(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrowserAction {
    OpenUrl(String),
    Navigate(String),
    SelectTab(usize),
    ReadPage,
}

#[derive(Clone, Debug, Default)]
pub struct ParityState {
    pub marketplaces: Vec<MarketplaceEntry>,
    pub marketplace_errors: Vec<String>,
    pub catalog_plugins: Vec<CatalogPlugin>,
    pub plugins_loaded: bool,
    pub apps: Vec<AppEntry>,
    pub providers: Vec<ProviderEntry>,
    pub features: Vec<FeatureEntry>,
    pub permission_profiles: Vec<String>,
    pub hooks: Vec<HookEntry>,
    pub recent_hook_runs: Vec<String>,
    pub import_items: Vec<ImportItem>,
    pub import_history: Vec<String>,
    pub sandbox_ready: Option<bool>,
    pub sandbox_detail: String,
    pub sandbox_busy: bool,
    pub extra_skill_roots: Vec<String>,
    pub cua_allowed_apps: Vec<String>,
    pub open_browser_tabs: Vec<(usize, String, String)>,
    pub active_browser_text: String,
    pub pending_browser_actions: Vec<BrowserAction>,
    pub gateway_oauth_status: String,
    pub remote_control_status: String,
    pub mcp_last_output: Option<String>,
    pub provider_caps_note: String,
    pub loaded_threads: Vec<String>,
    pub shared_plugins: Vec<SharedPluginEntry>,
    pub workspace_messages: Vec<WorkspaceMessageEntry>,
    pub last_command_process_id: Option<String>,
    pub last_fs_watch_id: Option<String>,
    pub realtime_transcript: Vec<String>,
    pub realtime_active: bool,
    pub config_requirements_note: String,
    pub last_status: Option<String>,
    pub last_status_scope: &'static str,
    pub loading: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MarketplaceEntry {
    pub name: String,
    pub display_name: String,
    pub path: String,
    pub plugin_count: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogPlugin {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub marketplace: String,
    pub marketplace_path: String,
    pub description: String,
    pub installed: bool,
    pub enabled: bool,
}

#[derive(Clone, Debug, Default)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub installed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ProviderEntry {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub is_default: bool,
}

#[derive(Clone, Debug, Default)]
pub struct FeatureEntry {
    pub name: String,
    pub enabled: bool,
    pub description: String,
}

#[derive(Clone, Debug, Default)]
pub struct HookEntry {
    pub event: String,
    pub matcher: String,
    pub command: String,
    #[allow(dead_code)]
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SharedPluginEntry {
    pub remote_id: String,
    pub name: String,
    pub discoverability: String,
    pub local_path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkspaceMessageEntry {
    pub id: String,
    pub scope_id: String,
    pub body: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default)]
pub struct ImportItem {
    pub item_type: String,
    pub description: String,
    pub source: String,
    pub raw: Value,
}

impl ParityState {
    pub fn status_for(&self, scope: &str) -> Option<&str> {
        let s = self.last_status.as_deref()?;
        if s.is_empty() {
            return None;
        }
        if self.last_status_scope.is_empty() || self.last_status_scope == scope {
            Some(s)
        } else {
            None
        }
    }
}

impl Session {
    pub(crate) fn set_parity_status(&mut self, scope: &'static str, msg: String) {
        self.parity.last_status_scope = scope;
        self.parity.last_status = Some(msg);
    }
    pub fn parity_list_plugins(&mut self, force: bool) {
        if !self.ready {
            return;
        }
        self.parity.loading = true;
        let cwd = self.active_cwd_opt();
        let mut params = json!({"forceRefetch": force});
        if let Some(c) = cwd
            && Path::new(&c).is_absolute()
        {
            params["cwds"] = json!([c]);
        }
        self.ask(Request::Parity(ParityRequest::PluginList), "plugin/list", params);
    }

    pub fn parity_install_plugin(&mut self, plugin_name: String, marketplace_path: String, remote: String) {
        if !self.ready || plugin_name.trim().is_empty() {
            return;
        }
        let mut params = json!({"pluginName": plugin_name});
        if !marketplace_path.is_empty() {
            params["marketplacePath"] = json!(marketplace_path);
        }
        if !remote.is_empty() {
            params["remoteMarketplaceName"] = json!(remote);
        }
        self.set_parity_status("plugins", format!("{}: {plugin_name}…", crate::i18n::tr("Установка")));
        self.ask(
            Request::Parity(ParityRequest::PluginInstall(plugin_name)),
            "plugin/install",
            params,
        );
    }

    pub fn parity_uninstall_plugin(&mut self, plugin_id: String) {
        if !self.ready || plugin_id.trim().is_empty() {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::PluginUninstall(plugin_id.clone())),
            "plugin/uninstall",
            json!({"pluginId": plugin_id}),
        );
    }

    pub fn parity_reconcile_plugins(&mut self) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::PluginReconcile),
            "plugin/reconcile",
            json!({"reason": "manual"}),
        );
    }

    pub fn parity_add_marketplace(&mut self, source: String) {
        let source = source.trim().to_owned();
        if !self.ready || source.is_empty() {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::MarketplaceAdd(source.clone())),
            "marketplace/add",
            json!({"source": source}),
        );
    }

    pub fn parity_remove_marketplace(&mut self, name: String) {
        let name = name.trim().to_owned();
        if !self.ready || name.is_empty() {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::MarketplaceRemove(name.clone())),
            "marketplace/remove",
            json!({"marketplaceName": name}),
        );
    }

    pub fn parity_upgrade_marketplaces(&mut self) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::MarketplaceUpgrade),
            "marketplace/upgrade",
            json!({}),
        );
    }

    pub fn parity_list_apps(&mut self, force: bool) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::AppList),
            "app/list",
            json!({"forceRefetch": force, "limit": 100}),
        );
    }

    pub fn parity_read_apps(&mut self, ids: Vec<String>) {
        if !self.ready || ids.is_empty() {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::AppRead),
            "app/read",
            json!({"appIds": ids, "includeTools": true}),
        );
    }

    pub fn parity_mcp_oauth_login(&mut self, name: String) {
        if !self.ready || name.trim().is_empty() {
            return;
        }
        self.set_parity_status("mcp", format!("{}: {name}…", crate::i18n::tr("Запуск OAuth")));
        self.ask(
            Request::Parity(ParityRequest::McpOAuthLogin(name.clone())),
            "mcpServer/oauth/login",
            json!({"name": name}),
        );
    }

    pub fn parity_add_mcp_server(&mut self, name: String, command: String, url: String) {
        let name = name.trim().to_owned();
        let command = command.trim().to_owned();
        let url = url.trim().to_owned();
        if !self.ready || name.is_empty() || (command.is_empty() && url.is_empty()) {
            return;
        }
        let mut server = serde_json::Map::new();
        if !url.is_empty() {
            server.insert("url".into(), json!(url));
        } else {
            let mut parts = command.split_whitespace();
            if let Some(cmd) = parts.next() {
                server.insert("command".into(), json!(cmd));
                let args: Vec<&str> = parts.collect();
                if !args.is_empty() {
                    server.insert("args".into(), json!(args));
                }
            }
        }
        server.insert("enabled".into(), json!(true));
        self.ask(
            Request::Parity(ParityRequest::ConfigWrite(format!("MCP {name} added"))),
            "config/value/write",
            json!({
                "keyPath": format!("mcp_servers.{name}"),
                "mergeStrategy": "replace",
                "value": Value::Object(server),
            }),
        );
    }

    pub fn parity_toggle_mcp_server(&mut self, name: String, enabled: bool) {
        if !self.ready || name.trim().is_empty() {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ConfigWrite(format!(
                "MCP {name} {}",
                if enabled { "enabled" } else { "disabled" }
            ))),
            "config/value/write",
            json!({
                "keyPath": format!("mcp_servers.{name}.enabled"),
                "mergeStrategy": "replace",
                "value": enabled,
            }),
        );
    }

    pub fn parity_remove_mcp_server(&mut self, name: String) {
        if !self.ready || name.trim().is_empty() {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ConfigWrite(format!("MCP {name} removed"))),
            "config/value/write",
            json!({
                "keyPath": format!("mcp_servers.{name}"),
                "mergeStrategy": "replace",
                "value": Value::Null,
            }),
        );
    }

    pub(super) fn sync_extra_skill_roots_silent(&mut self) {
        if !self.ready || self.prefs.extra_skill_roots.is_empty() {
            return;
        }
        let roots: Vec<String> = self
            .prefs
            .extra_skill_roots
            .iter()
            .filter(|r| Path::new(r.as_str()).is_absolute())
            .cloned()
            .collect();
        if roots.is_empty() {
            return;
        }
        self.parity.extra_skill_roots = roots.clone();
        self.ask(
            Request::Parity(ParityRequest::SkillsExtraRootsSync),
            "skills/extraRoots/set",
            json!({"extraRoots": roots}),
        );
    }

    pub fn parity_set_extra_skill_roots(&mut self, roots: Vec<String>) {
        let mut clean = Vec::new();
        for raw in roots {
            let trimmed = raw.trim().trim_matches('"').trim();
            if trimmed.is_empty() {
                continue;
            }
            if !Path::new(trimmed).is_absolute() {
                self.set_parity_status(
                    "skills",
                    format!("{}: {trimmed}", crate::i18n::tr("Укажите абсолютный путь")),
                );
                return;
            }
            if !clean.iter().any(|x: &String| x.eq_ignore_ascii_case(trimmed)) {
                clean.push(trimmed.to_owned());
            }
        }
        self.parity.extra_skill_roots = clean.clone();
        self.prefs.extra_skill_roots = clean.clone();
        self.save();
        if !self.ready {
            self.set_parity_status(
                "skills",
                crate::i18n::tr("Сохранено локально (применится при подключении).").to_owned(),
            );
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::SkillsExtraRoots),
            "skills/extraRoots/set",
            json!({"extraRoots": clean}),
        );
    }

    pub fn parity_load_providers(&mut self) {
        if !self.ready {
            return;
        }
        self.ask(Request::Parity(ParityRequest::ProviderList), "modelProvider/list", json!({}));
        self.ask(
            Request::Parity(ParityRequest::ConfigRequirements),
            "configRequirements/read",
            json!({}),
        );
    }

    pub fn parity_set_default_provider(&mut self, provider_id: String) {
        if !self.ready || provider_id.trim().is_empty() {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ProviderSetDefault(provider_id.clone())),
            "modelProvider/default/set",
            json!({"providerId": provider_id}),
        );
    }

    pub fn parity_write_provider_url(&mut self, provider_id: String, base_url: String) {
        if !self.ready || provider_id.trim().is_empty() || base_url.trim().is_empty() {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ProviderConfigWrite),
            "modelProvider/config/write",
            json!({
                "settings": {
                    "providerId": provider_id,
                    "baseUrl": base_url.trim(),
                }
            }),
        );
    }

    pub fn parity_load_features(&mut self) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ExperimentalList),
            "experimentalFeature/list",
            json!({"limit": 100}),
        );
        self.ask(
            Request::Parity(ParityRequest::PermissionProfiles),
            "permissionProfile/list",
            json!({"limit": 50}),
        );
    }

    pub fn parity_toggle_feature(&mut self, name: String, enabled: bool) {
        if !self.ready || name.trim().is_empty() {
            return;
        }
        let mut map = serde_json::Map::new();
        map.insert(name.clone(), json!(enabled));
        self.ask(
            Request::Parity(ParityRequest::ExperimentalToggle(name, enabled)),
            "experimentalFeature/enablement/set",
            json!({"enablement": Value::Object(map)}),
        );
    }

    pub fn parity_check_sandbox(&mut self) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::SandboxReadiness),
            "windowsSandbox/readiness",
            json!({}),
        );
    }

    pub fn parity_setup_sandbox(&mut self, elevated: bool) {
        if !self.ready || self.parity.sandbox_busy {
            return;
        }
        self.parity.sandbox_busy = true;
        let cwd = self.active_cwd_opt().unwrap_or_else(|| crate::transport::DEFAULT_PROJECT.to_owned());
        self.ask(
            Request::Parity(ParityRequest::SandboxSetup),
            "windowsSandbox/setupStart",
            json!({"mode": if elevated { "elevated" } else { "unelevated" }, "cwd": cwd}),
        );
    }

    pub fn parity_load_hooks(&mut self) {
        if !self.ready {
            return;
        }
        let cwds = self.active_cwd_opt().map(|c| vec![c]).unwrap_or_default();
        self.ask(
            Request::Parity(ParityRequest::HooksList),
            "hooks/list",
            json!({"cwds": cwds}),
        );
    }

    pub fn parity_detect_external_configs(&mut self) {
        if !self.ready {
            return;
        }
        let cwds = self.active_cwd_opt().map(|c| vec![c]);
        self.ask(
            Request::Parity(ParityRequest::ExternalDetect),
            "externalAgentConfig/detect",
            json!({"includeHome": true, "cwds": cwds}),
        );
        self.ask(
            Request::Parity(ParityRequest::ExternalHistories),
            "externalAgentConfig/import/readHistories",
            json!({}),
        );
    }

    pub fn parity_import_external_items(&mut self, items: Vec<Value>) {
        if !self.ready || items.is_empty() {
            return;
        }
        self.set_parity_status("agent", crate::i18n::tr("Импорт настроек внешних агентов…").to_owned());
        self.ask(
            Request::Parity(ParityRequest::ExternalImport),
            "externalAgentConfig/import",
            json!({"migrationItems": items}),
        );
    }

    pub fn parity_save_feedback(&mut self, save_path: String, reason: String) {
        if !self.ready || save_path.trim().is_empty() {
            return;
        }
        let tid = (!self.is_new()).then(|| self.active.clone());
        self.ask(
            Request::Parity(ParityRequest::FeedbackSave),
            "feedback/save",
            json!({
                "classification": "rcodex-diagnostic",
                "savePath": save_path,
                "includeLogs": true,
                "reason": reason,
                "threadId": tid,
            }),
        );
    }

    pub fn parity_upload_feedback(&mut self, classification: String, reason: String) {
        if !self.ready {
            return;
        }
        let tid = (!self.is_new()).then(|| self.active.clone());
        self.ask(
            Request::Parity(ParityRequest::FeedbackUpload),
            "feedback/upload",
            json!({
                "classification": if classification.trim().is_empty() { "rcodex-feedback" } else { classification.trim() },
                "includeLogs": true,
                "reason": reason,
                "threadId": tid,
            }),
        );
    }

    pub fn parity_call_mcp_tool(&mut self, server: String, tool: String, args_json: String) {
        if !self.ready || server.trim().is_empty() || tool.trim().is_empty() {
            return;
        }
        let arguments: Value = if args_json.trim().is_empty() {
            json!({})
        } else {
            match serde_json::from_str(&args_json) {
                Ok(v) => v,
                Err(e) => {
                    self.set_parity_status("mcp", format!("{}: {e}", crate::i18n::tr("Неверный JSON аргументов")));
                    return;
                }
            }
        };
        let tid = self.active.clone();
        self.ask(
            Request::Parity(ParityRequest::McpToolCall(server.clone(), tool.clone())),
            "mcpServer/tool/call",
            json!({
                "server": server,
                "tool": tool,
                "threadId": tid,
                "arguments": arguments,
            }),
        );
    }

    pub fn parity_read_mcp_resource(&mut self, server: String, uri: String) {
        if !self.ready || server.trim().is_empty() || uri.trim().is_empty() {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::McpResourceRead(server.clone(), uri.clone())),
            "mcpServer/resource/read",
            json!({
                "server": server,
                "uri": uri,
                "threadId": (!self.is_new()).then(|| self.active.clone()),
            }),
        );
    }

    pub fn parity_read_provider_caps(&mut self) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ProviderCaps),
            "modelProvider/capabilities/read",
            Value::Null,
        );
    }

    #[allow(dead_code)]
    pub fn parity_config_batch_write(&mut self, edits: Vec<Value>, label: String) {
        if !self.ready || edits.is_empty() {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ConfigBatchWrite(label)),
            "config/batchWrite",
            json!({ "edits": edits, "reloadUserConfig": true }),
        );
    }

    #[allow(dead_code)]
    pub fn parity_record_import_history(&mut self, provider_id: String, results: Vec<Value>) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ExternalRecordHistory),
            "externalAgentConfig/import/recordHistory",
            json!({ "providerId": provider_id, "itemTypeResults": results }),
        );
    }

    #[allow(dead_code)]
    pub fn parity_read_plugin_skill(&mut self, marketplace: String, plugin_id: String, skill: String) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::PluginSkillRead),
            "plugin/skill/read",
            json!({
                "remoteMarketplaceName": marketplace,
                "remotePluginId": plugin_id,
                "skillName": skill,
            }),
        );
    }

    #[allow(dead_code)]
    pub fn parity_list_loaded_threads(&mut self) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ThreadLoadedList),
            "thread/loaded/list",
            json!({ "limit": 50 }),
        );
    }

    #[allow(dead_code)]
    pub fn parity_list_thread_items(&mut self, thread_id: String, turn_id: Option<String>) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ThreadItemsList),
            "thread/items/list",
            json!({ "threadId": thread_id, "turnId": turn_id, "limit": 100 }),
        );
    }

    #[allow(dead_code)]
    pub fn parity_thread_shell_command(&mut self, thread_id: String, command: String) {
        if !self.ready || command.trim().is_empty() {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ThreadShellCommand),
            "thread/shellCommand",
            json!({ "threadId": thread_id, "command": command }),
        );
    }

    #[allow(dead_code)]
    pub fn parity_list_attachments(&mut self, thread_id: String) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ThreadAttachmentsList),
            "thread/attachment/list",
            json!({ "threadId": thread_id, "limit": 50 }),
        );
    }

    #[allow(dead_code)]
    pub fn parity_list_attachment_owners(&mut self) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ThreadAttachmentsList),
            "thread/attachmentOwner/list",
            json!({}),
        );
    }

    #[allow(dead_code)]
    pub fn parity_add_attachment(&mut self, thread_id: String, kind: String, key: String, payload: Value) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ThreadAttachmentMutate("added".into())),
            "thread/attachment/add",
            json!({ "threadId": thread_id, "attachmentType": kind, "identityKey": key, "payload": payload }),
        );
    }

    #[allow(dead_code)]
    pub fn parity_remove_attachment(&mut self, thread_id: String, kind: String, key: String) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ThreadAttachmentMutate("removed".into())),
            "thread/attachment/remove",
            json!({ "threadId": thread_id, "attachmentType": kind, "identityKey": key }),
        );
    }

    #[allow(dead_code)]
    pub fn parity_inject_items(&mut self, thread_id: String, items: Vec<Value>) {
        if !self.ready || items.is_empty() {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::ThreadInjectItems),
            "thread/inject_items",
            json!({ "threadId": thread_id, "items": items }),
        );
    }

    #[allow(dead_code)]
    pub fn parity_fs_op(&mut self, method: &'static str, params: Value) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::FsOp(method.to_owned())),
            method,
            params,
        );
    }

    #[allow(dead_code)]
    pub fn parity_fs_read_dir(&mut self, path: String) {
        self.parity_fs_op("fs/readDirectory", json!({ "path": path }));
    }
    #[allow(dead_code)]
    pub fn parity_fs_metadata(&mut self, path: String) {
        self.parity_fs_op("fs/getMetadata", json!({ "path": path }));
    }
    #[allow(dead_code)]
    pub fn parity_fs_read_file(&mut self, path: String) {
        self.parity_fs_op("fs/readFile", json!({ "path": path }));
    }
    #[allow(dead_code)]
    pub fn parity_fs_write_file(&mut self, path: String, data_base64: String) {
        self.parity_fs_op("fs/writeFile", json!({ "path": path, "dataBase64": data_base64 }));
    }
    #[allow(dead_code)]
    pub fn parity_fs_mkdir(&mut self, path: String) {
        self.parity_fs_op("fs/createDirectory", json!({ "path": path }));
    }
    #[allow(dead_code)]
    pub fn parity_fs_copy(&mut self, from: String, to: String) {
        self.parity_fs_op("fs/copy", json!({ "sourcePath": from, "destinationPath": to }));
    }
    #[allow(dead_code)]
    pub fn parity_fs_remove(&mut self, path: String) {
        self.parity_fs_op("fs/remove", json!({ "path": path }));
    }
    pub fn parity_fs_watch(&mut self, path: String) {
        if !self.ready || path.trim().is_empty() {
            return;
        }
        static WATCH_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = format!("rcodex-watch-{}", WATCH_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        self.parity.last_fs_watch_id = Some(id.clone());
        self.parity_fs_op("fs/watch", json!({ "path": path, "watchId": id }));
    }
    pub fn parity_fs_unwatch(&mut self, watch_id: String) {
        if !self.ready || watch_id.trim().is_empty() {
            return;
        }
        if self.parity.last_fs_watch_id.as_deref() == Some(watch_id.as_str()) {
            self.parity.last_fs_watch_id = None;
        }
        self.parity_fs_op("fs/unwatch", json!({ "watchId": watch_id }));
    }

    #[allow(dead_code)]
    pub fn parity_command_exec(&mut self, command: Vec<String>, cwd: Option<String>) {
        if !self.ready || command.is_empty() {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::CommandExec),
            "command/exec",
            json!({ "command": command, "cwd": cwd }),
        );
    }
    #[allow(dead_code)]
    pub fn parity_command_write(&mut self, process_id: String, data_base64: String) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::CommandExec),
            "command/exec/write",
            json!({ "processId": process_id, "deltaBase64": data_base64 }),
        );
    }
    #[allow(dead_code)]
    pub fn parity_command_resize(&mut self, process_id: String, rows: u16, cols: u16) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::CommandExec),
            "command/exec/resize",
            json!({ "processId": process_id, "size": { "rows": rows, "cols": cols } }),
        );
    }
    #[allow(dead_code)]
    pub fn parity_command_terminate(&mut self, process_id: String) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::CommandExec),
            "command/exec/terminate",
            json!({ "processId": process_id }),
        );
    }

    #[allow(dead_code)]
    pub fn parity_gateway_oauth_read(&mut self, params: Option<Value>) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::AccountGatewayOAuth("read".into())),
            "account/gatewayOAuth/read",
            params.unwrap_or(Value::Null),
        );
    }
    #[allow(dead_code)]
    pub fn parity_gateway_oauth_login(&mut self, params: Option<Value>) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::AccountGatewayOAuth("login".into())),
            "account/gatewayOAuth/login",
            params.unwrap_or(Value::Null),
        );
    }
    #[allow(dead_code)]
    pub fn parity_gateway_oauth_cancel(&mut self) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::AccountGatewayOAuth("cancel".into())),
            "account/gatewayOAuth/cancel",
            Value::Null,
        );
    }
    #[allow(dead_code)]
    pub fn parity_account_security_setup_read(&mut self) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::AccountMeta("securitySetup".into())),
            "account/securitySetup/read",
            Value::Null,
        );
    }
    #[allow(dead_code)]
    pub fn parity_account_workspace_messages_read(&mut self) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::AccountMeta("workspaceMessages".into())),
            "account/workspaceMessages/read",
            Value::Null,
        );
    }
    #[allow(dead_code)]
    pub fn parity_account_dismiss_org_message(&mut self, message_id: String, scope_id: String) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::AccountMeta("dismissOrgMessage".into())),
            "account/organizationMessages/dismiss",
            json!({ "messageId": message_id, "scopeId": scope_id }),
        );
    }
    #[allow(dead_code)]
    pub fn parity_account_consume_reset_credit(
        &mut self,
        idempotency_key: String,
        credit_id: Option<String>,
    ) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::AccountMeta("resetCredit".into())),
            "account/rateLimitResetCredit/consume",
            json!({ "idempotencyKey": idempotency_key, "creditId": credit_id }),
        );
    }
    #[allow(dead_code)]
    pub fn parity_account_send_credits_nudge(&mut self, credit_type: String) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::AccountMeta("creditsNudge".into())),
            "account/sendAddCreditsNudgeEmail",
            json!({ "creditType": credit_type }),
        );
    }
    #[allow(dead_code)]
    pub fn parity_plugin_share_list(&mut self) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::PluginShare("list".into())),
            "plugin/share/list",
            json!({}),
        );
    }
    #[allow(dead_code)]
    pub fn parity_plugin_share_checkout(&mut self, remote_plugin_id: String) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::PluginShare("checkout".into())),
            "plugin/share/checkout",
            json!({ "remotePluginId": remote_plugin_id }),
        );
    }
    #[allow(dead_code)]
    pub fn parity_plugin_share_delete(&mut self, remote_plugin_id: String) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::PluginShare("delete".into())),
            "plugin/share/delete",
            json!({ "remotePluginId": remote_plugin_id }),
        );
    }
    #[allow(dead_code)]
    pub fn parity_plugin_share_save(
        &mut self,
        plugin_path: String,
        discoverability: Option<String>,
        share_targets: Option<Value>,
        remote_plugin_id: Option<String>,
    ) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::PluginShare("save".into())),
            "plugin/share/save",
            json!({
                "pluginPath": plugin_path,
                "discoverability": discoverability,
                "shareTargets": share_targets,
                "remotePluginId": remote_plugin_id,
            }),
        );
    }
    #[allow(dead_code)]
    pub fn parity_plugin_share_update_targets(
        &mut self,
        remote_plugin_id: String,
        discoverability: Value,
        share_targets: Value,
    ) {
        if !self.ready {
            return;
        }
        self.ask(
            Request::Parity(ParityRequest::PluginShare("updateTargets".into())),
            "plugin/share/updateTargets",
            json!({
                "remotePluginId": remote_plugin_id,
                "discoverability": discoverability,
                "shareTargets": share_targets,
            }),
        );
    }

    pub fn parity_set_cua_allowed_apps(&mut self, apps: Vec<String>) {
        let mut clean = Vec::new();
        for raw in apps {
            let trimmed = raw.trim();
            if !trimmed.is_empty() && !clean.iter().any(|x: &String| x.eq_ignore_ascii_case(trimmed)) {
                clean.push(trimmed.to_owned());
            }
        }
        self.parity.cua_allowed_apps = clean.clone();
        self.prefs.cua_allowed_apps = clean;
        self.save();
        self.set_parity_status("agent", crate::i18n::tr("Список приложений Computer-Use сохранён.").to_owned());
    }

    fn active_cwd_opt(&self) -> Option<String> {
        let cwd = &self.chat().info.cwd;
        (!cwd.is_empty()).then(|| cwd.clone())
    }

    pub(super) fn parity_error(&mut self, op: ParityRequest, err: String) {
        self.parity.loading = false;
        if matches!(op, ParityRequest::PluginList) {
            self.parity.plugins_loaded = true;
        }
        if matches!(op, ParityRequest::SandboxSetup) {
            self.parity.sandbox_busy = false;
        }
        self.set_parity_status("", truncate(&err, 220));
        self.banner = Some(truncate(&err, 220));
    }

    pub(super) fn parity_result(&mut self, op: ParityRequest, r: &Value) {
        self.parity.loading = false;
        match op {
            ParityRequest::PluginList => {
                let (marketplaces, plugins, errors) = parse_plugin_list(r);
                self.parity.marketplaces = marketplaces;
                self.parity.catalog_plugins = plugins;
                self.parity.marketplace_errors = errors;
                self.parity.plugins_loaded = true;
            }
            ParityRequest::PluginInstall(name) => {
                self.set_parity_status("plugins", format!("{}: {name}", crate::i18n::tr("Плагин установлен")));
                self.plugins();
                self.parity_list_plugins(true);
            }
            ParityRequest::PluginUninstall(id) => {
                self.set_parity_status("plugins", format!("{}: {id}", crate::i18n::tr("Плагин удалён")));
                self.plugins();
                self.parity_list_plugins(true);
            }
            ParityRequest::PluginReconcile => {
                self.set_parity_status("plugins", crate::i18n::tr("Плагины сверены.").to_owned());
                self.plugins();
            }
            ParityRequest::MarketplaceAdd(src) => {
                self.set_parity_status("plugins", format!("{}: {src}", crate::i18n::tr("Маркетплейс добавлен")));
                self.parity_list_plugins(true);
            }
            ParityRequest::MarketplaceRemove(name) => {
                self.set_parity_status("plugins", format!("{}: {name}", crate::i18n::tr("Маркетплейс удалён")));
                self.parity_list_plugins(true);
            }
            ParityRequest::MarketplaceUpgrade => {
                self.set_parity_status("plugins", crate::i18n::tr("Маркетплейсы обновлены.").to_owned());
                self.parity_list_plugins(true);
            }
            ParityRequest::AppList => {
                self.parity.apps = list(r, "data")
                    .iter()
                    .map(|a| AppEntry {
                        id: s(a, "id").to_owned(),
                        name: s(a, "name").to_owned(),
                        description: one_line(s(a, "description"), 140),
                        installed: a["isInstalled"] == true
                            || a["installed"] == true
                            || a["isAccessible"] == true
                            || a["isEnabled"] == true,
                    })
                    .collect();
            }
            ParityRequest::AppRead => {
                self.set_parity_status("plugins", crate::i18n::tr("Данные приложения загружены.").to_owned());
            }
            ParityRequest::McpOAuthLogin(name) => {
                if let Some(url) = r["authorizationUrl"].as_str().or_else(|| r["authUrl"].as_str()) {
                    self.open_url = Some(url.to_owned());
                    self.set_parity_status("mcp", format!("{}: {name}.", crate::i18n::tr("Открыт вход OAuth")));
                } else {
                    self.set_parity_status("mcp", format!("{}: {name}.", crate::i18n::tr("Запущен вход OAuth")));
                }
            }
            ParityRequest::ConfigWrite(note) => {
                self.set_parity_status("mcp", note);
                self.reload_servers();
            }
            ParityRequest::ConfigRequirements => {
                let req = r.get("requirements").unwrap_or(r);
                self.parity.config_requirements_note = if req.is_null() {
                    String::new()
                } else {
                    truncate(&req.to_string(), 160)
                };
            }
            ParityRequest::ProviderList => {
                let default_id = s(r, "defaultProviderId");
                self.parity.providers = list(r, "providers")
                    .iter()
                    .chain(list(r, "data"))
                    .map(|p| {
                        let id = s(p, "id").to_owned();
                        ProviderEntry {
                            is_default: p["isDefault"] == true || (!default_id.is_empty() && id == default_id),
                            name: if s(p, "name").is_empty() { id.clone() } else { s(p, "name").to_owned() },
                            base_url: s(p, "baseUrl").to_owned(),
                            id,
                        }
                    })
                    .collect();
            }
            ParityRequest::ProviderSetDefault(id) => {
                self.set_parity_status("agent", format!("{}: {id}", crate::i18n::tr("Провайдер по умолчанию")));
                self.parity_load_providers();
            }
            ParityRequest::ProviderConfigWrite => {
                self.set_parity_status("agent", crate::i18n::tr("Настройки провайдера сохранены.").to_owned());
                self.parity_load_providers();
            }
            ParityRequest::ExperimentalList => {
                self.parity.features = list(r, "data")
                    .iter()
                    .map(|f| FeatureEntry {
                        name: s(f, "name").to_owned(),
                        enabled: f["enabled"] == true,
                        description: one_line(s(f, "description"), 120),
                    })
                    .collect();
            }
            ParityRequest::ExperimentalToggle(name, enabled) => {
                for f in &mut self.parity.features {
                    if f.name == name {
                        f.enabled = enabled;
                    }
                }
                self.parity.last_status_scope = "agent";
                self.parity.last_status = Some(format!(
                    "{name}: {}",
                    if enabled { "enabled" } else { "disabled" }
                ));
            }
            ParityRequest::PermissionProfiles => {
                self.parity.permission_profiles = list(r, "data")
                    .iter()
                    .map(|p| s(p, "name").to_owned())
                    .filter(|n| !n.is_empty())
                    .collect();
            }
            ParityRequest::SkillsExtraRoots => {
                self.set_parity_status("skills", crate::i18n::tr("Дополнительные папки навыков обновлены.").to_owned());
                self.read_skills(true);
            }
            ParityRequest::SkillsExtraRootsSync => {
                self.read_skills(true);
            }
            ParityRequest::SandboxReadiness => {
                let status = s(r, "status");
                let ready = r["ready"] == true
                    || r["isReady"] == true
                    || status.eq_ignore_ascii_case("ready");
                self.parity.sandbox_ready = Some(ready);
                self.parity.sandbox_detail = if !status.is_empty() {
                    status.to_owned()
                } else if ready {
                    "Ready".into()
                } else {
                    "Not configured".into()
                };
            }
            ParityRequest::SandboxSetup => {
                self.parity.sandbox_busy = r["started"] == true;
                self.set_parity_status("agent", crate::i18n::tr("Запущена настройка Windows Sandbox.").to_owned());
            }
            ParityRequest::HooksList => {
                self.parity.hooks = parse_hooks_list(r);
            }
            ParityRequest::ExternalDetect => {
                self.parity.import_items = list(r, "items")
                    .iter()
                    .chain(list(r, "migrationItems"))
                    .map(|it| ImportItem {
                        item_type: s(it, "itemType").to_owned(),
                        description: one_line(s(it, "description"), 120),
                        source: s(it, "source").to_owned(),
                        raw: it.clone(),
                    })
                    .collect();
            }
            ParityRequest::ExternalImport => {
                self.set_parity_status("agent", crate::i18n::tr("Импорт внешних настроек завершён.").to_owned());
                self.read_skills(true);
                self.plugins();
            }
            ParityRequest::ExternalHistories => {
                self.parity.import_history = list(r, "histories")
                    .iter()
                    .map(|h| format!("{} ({})", s(h, "source"), s(h, "importedAt")))
                    .collect();
            }
            ParityRequest::FeedbackSave => {
                self.set_parity_status("connections", crate::i18n::tr("Диагностический пакет сохранён.").to_owned());
            }
            ParityRequest::FeedbackUpload => {
                self.set_parity_status("connections", crate::i18n::tr("Диагностический пакет загружен.").to_owned());
            }
            ParityRequest::McpToolCall(srv, tool) => {
                let preview = truncate(&serde_json::to_string(r).unwrap_or_default(), 320);
                self.parity.mcp_last_output = Some(format!("{srv}.{tool}: {preview}"));
                self.set_parity_status("mcp", format!("MCP {srv}.{tool}: {}.", crate::i18n::tr("готово")));
            }
            ParityRequest::McpResourceRead(srv, uri) => {
                let preview = truncate(&serde_json::to_string(r).unwrap_or_default(), 320);
                self.parity.mcp_last_output = Some(format!("{srv} ({uri}): {preview}"));
                self.set_parity_status("mcp", format!("{}: {uri}.", crate::i18n::tr("Ресурс MCP прочитан")));
            }
            ParityRequest::ProviderCaps => {
                let preview = truncate(&serde_json::to_string(r).unwrap_or_default(), 200);
                self.parity.provider_caps_note = preview;
            }
            ParityRequest::ConfigBatchWrite(label) => {
                self.set_parity_status("agent", format!("{}: {label}", crate::i18n::tr("Конфигурация обновлена")));
            }
            ParityRequest::ExternalRecordHistory => {
                self.set_parity_status("agent", crate::i18n::tr("История импорта записана.").to_owned());
            }
            ParityRequest::PluginSkillRead => {
                let preview = truncate(&serde_json::to_string(r).unwrap_or_default(), 240);
                self.set_parity_status("agent", preview);
            }
            ParityRequest::ThreadLoadedList => {
                self.parity.loaded_threads = list(r, "data")
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect();
                self.set_parity_status("connections", format!("{}: {}", crate::i18n::tr("Загруженные сессии"), self.parity.loaded_threads.len()));
            }
            ParityRequest::ThreadItemsList | ParityRequest::ThreadShellCommand | ParityRequest::ThreadInjectItems => {
                self.set_parity_status("connections", truncate(&serde_json::to_string(r).unwrap_or_default(), 220));
            }
            ParityRequest::ThreadAttachmentsList => {
                self.set_parity_status("connections", truncate(&serde_json::to_string(r).unwrap_or_default(), 200));
            }
            ParityRequest::ThreadAttachmentMutate(action) => {
                let label = if action == "removed" {
                    crate::i18n::tr("Вложение удалено")
                } else {
                    crate::i18n::tr("Вложение добавлено")
                };
                self.set_parity_status(
                    "connections",
                    format!(
                        "{label}: {}",
                        truncate(&serde_json::to_string(r).unwrap_or_default(), 160)
                    ),
                );
            }
            ParityRequest::FsOp(method) => {
                self.set_parity_status("connections", format!("{method}: {}", truncate(&serde_json::to_string(r).unwrap_or_default(), 180)));
            }
            ParityRequest::CommandExec => {
                let pid = s(r, "processId");
                if !pid.is_empty() {
                    self.parity.last_command_process_id = Some(pid.to_owned());
                } else {
                    self.parity.last_command_process_id = None;
                }
                let out = s(r, "stdout");
                let err = s(r, "stderr");
                let summary = if !out.is_empty() || !err.is_empty() {
                    let code = r["exitCode"].as_i64().unwrap_or(0);
                    let body = if !err.is_empty() && out.is_empty() {
                        err
                    } else {
                        out
                    };
                    format!(
                        "{} {code}: {}",
                        crate::i18n::tr("код"),
                        truncate(body.trim(), 200)
                    )
                } else {
                    truncate(&serde_json::to_string(r).unwrap_or_default(), 220)
                };
                self.set_parity_status("connections", summary);
            }
            ParityRequest::PluginShare(op) => {
                match op.as_str() {
                    "list" => {
                        self.parity.shared_plugins = parse_shared_plugins(r);
                        self.parity.last_status_scope = "plugins";
                        self.parity.last_status = Some(format!(
                            "{}: {}", crate::i18n::tr("Общие плагины"),
                            self.parity.shared_plugins.len()
                        ));
                    }
                    "save" | "delete" | "checkout" | "updateTargets" => {
                        self.parity.last_status_scope = "plugins";
                        self.parity.last_status = Some(format!(
                            "plugin/share/{op}: {}",
                            truncate(&serde_json::to_string(r).unwrap_or_default(), 180)
                        ));
                        self.parity_plugin_share_list();
                    }
                    _ => {
                        self.parity.last_status_scope = "plugins";
                        self.parity.last_status = Some(format!(
                            "{op}: {}",
                            truncate(&serde_json::to_string(r).unwrap_or_default(), 200)
                        ));
                    }
                }
            }
            ParityRequest::AccountMeta(op) => match op.as_str() {
                "workspaceMessages" => {
                    self.parity.workspace_messages = parse_workspace_messages(r);
                    self.parity.last_status_scope = "account";
                    self.parity.last_status = Some(format!(
                        "{}: {}", crate::i18n::tr("Сообщения рабочего пространства"),
                        self.parity.workspace_messages.len()
                    ));
                }
                "dismissOrgMessage" => {
                    self.set_parity_status(
                        "account",
                        crate::i18n::tr("Сообщение скрыто.").to_owned(),
                    );
                    self.parity_account_workspace_messages_read();
                }
                _ => {
                    self.parity.last_status_scope = "account";
                    self.parity.last_status = Some(format!(
                        "{op}: {}",
                        truncate(&serde_json::to_string(r).unwrap_or_default(), 200)
                    ));
                }
            },
            ParityRequest::AccountGatewayOAuth(op) => {
                self.parity.last_status_scope = "account";
                self.parity.last_status = Some(format!(
                    "{op}: {}",
                    truncate(&serde_json::to_string(r).unwrap_or_default(), 200)
                ));
            }
        }
    }

    pub(super) fn handle_parity_notification(&mut self, method: &str, p: &Value) -> bool {
        match method {
            "mcpServer/oauthLogin/completed" => {
                let name = s(p, "name");
                let ok = p["success"] == true;
                let msg = if ok {
                    format!("{}: {name}", crate::i18n::tr("MCP OAuth подключён"))
                } else {
                    format!(
                        "{} ({name}): {}",
                        crate::i18n::tr("Ошибка MCP OAuth"),
                        s(p, "error")
                    )
                };
                self.set_parity_status("account", msg.clone());
                self.banner = Some(msg);
                self.server_status();
                true
            }
            "mcpServer/startupStatus/updated" => {
                let name = s(p, "name");
                let status = s(p, "status");
                if status == "failed" {
                    self.set_parity_status(
                        "mcp",
                        format!("{} {name}: {}", crate::i18n::tr("Ошибка MCP"), s(p, "error")),
                    );
                }
                true
            }
            "app/list/updated" => {
                self.parity.apps = list(p, "data")
                    .iter()
                    .map(|a| AppEntry {
                        id: s(a, "id").to_owned(),
                        name: s(a, "name").to_owned(),
                        description: one_line(s(a, "description"), 140),
                        installed: a["isInstalled"] == true
                            || a["installed"] == true
                            || a["isAccessible"] == true
                            || a["isEnabled"] == true,
                    })
                    .collect();
                true
            }
            "hook/started" | "hook/completed" => {
                let event = s(&p["run"], "eventName");
                let status = s(&p["run"], "status");
                let entry = format!("{method}: {event} ({status})");
                self.parity.recent_hook_runs.insert(0, entry);
                self.parity.recent_hook_runs.truncate(20);
                true
            }
            "windowsSandbox/setupCompleted" => {
                self.parity.sandbox_busy = false;
                let ok = p["success"] == true;
                self.parity.sandbox_ready = Some(ok);
                self.parity.sandbox_detail = if ok {
                    format!("{} ({})", crate::i18n::tr("Готово"), s(p, "mode"))
                } else {
                    format!("{}: {}", crate::i18n::tr("Ошибка"), s(p, "error"))
                };
                self.banner = Some(format!("Windows Sandbox: {}", self.parity.sandbox_detail));
                true
            }
            "externalAgentConfig/import/progress" | "externalAgentConfig/import/completed" => {
                let done = method.ends_with("completed");
                self.set_parity_status(
                    "agent",
                    crate::i18n::tr(if done {
                        "Внешний импорт настроек завершён."
                    } else {
                        "Importing external agent configs…"
                    })
                    .to_owned(),
                );
                true
            }
            "mcpServer/event/stream/notification" => {
                let sub = s(p, "subscriptionId");
                self.set_parity_status(
                    "mcp",
                    format!("{} ({sub})", crate::i18n::tr("Событие MCP")),
                );
                true
            }
            "modelProvider/authRecoveryStarted" | "modelProvider/authRecoveryCompleted" => {
                let provider = s(p, "provider");
                let msg = s(p, "message");
                let label = crate::i18n::tr(if method.ends_with("Started") {
                    "авторизация восстанавливается"
                } else {
                    "авторизация восстановлена"
                });
                self.set_parity_status(
                    "",
                    if msg.is_empty() {
                        format!("{} {provider}: {label}", crate::i18n::tr("Провайдер"))
                    } else {
                        format!("{} {provider}: {msg}", crate::i18n::tr("Провайдер"))
                    },
                );
                true
            }
            "command/exec/outputDelta" | "process/outputDelta" | "process/exited" => {
                if method == "process/exited" {
                    self.set_parity_status("connections", format!("{}: {}", crate::i18n::tr("Процесс завершён"), s(p, "processId")));
                }
                true
            }
            "fs/changed" => {
                let count = list(p, "changedPaths").len();
                let wid = s(p, "watchId");
                self.set_parity_status(
                    "connections",
                    format!("{}: {count} ({wid})", crate::i18n::tr("Изменено файлов")),
                );
                true
            }
            "thread/attachment/updated" => true,
            "thread/environment/connected" | "thread/environment/disconnected" => {
                let state = crate::i18n::tr(if method.ends_with("connected") {
                    "подключено"
                } else {
                    "отключено"
                });
                self.set_parity_status("connections", format!("{}: {state}", crate::i18n::tr("Окружение")));
                true
            }
            "fuzzyFileSearch/sessionUpdated" | "fuzzyFileSearch/sessionCompleted" => true,
            "thread/sample/textDelta" | "thread/search/partial" | "turn/moderationMetadata" => true,
            "thread/realtime/started" => {
                self.parity.realtime_active = true;
                self.set_parity_status("agent", format!("{} ({})", crate::i18n::tr("Realtime-сессия запущена"), s(p, "realtimeSessionId")));
                true
            }
            "thread/realtime/transcript/delta" | "thread/realtime/item/transcript/delta" => {
                let delta = s(p, "delta");
                if !delta.is_empty() {
                    self.parity.realtime_transcript.push(one_line(delta, 160));
                    if self.parity.realtime_transcript.len() > 60 {
                        let extra = self.parity.realtime_transcript.len() - 60;
                        self.parity.realtime_transcript.drain(..extra);
                    }
                }
                true
            }
            "thread/realtime/transcript/done"
            | "thread/realtime/itemAdded"
            | "thread/realtime/item/started"
            | "thread/realtime/item/completed"
            | "thread/realtime/outputAudio/delta"
            | "thread/realtime/sdp" => true,
            "thread/realtime/error" => {
                self.set_parity_status("agent", format!("{}: {}", crate::i18n::tr("Ошибка Realtime"), s(p, "message")));
                true
            }
            "thread/realtime/closed" => {
                self.parity.realtime_active = false;
                self.set_parity_status("agent", format!("{}: {}", crate::i18n::tr("Realtime закрыт"), s(p, "reason")));
                true
            }
            "account/gatewayOAuth/changed" => {
                let provider = s(p, "providerId");
                let status = s(p, "status");
                let msg = format!("Gateway OAuth {provider}: {status}");
                self.parity.gateway_oauth_status = msg.clone();
                self.set_parity_status("account", msg);
                true
            }
            "remoteControl/status/changed" => {
                let server = s(p, "serverName");
                let status = s(p, "status");
                let msg = format!("Remote Control ({server}): {status}");
                self.parity.remote_control_status = msg.clone();
                self.set_parity_status("agent", msg);
                true
            }
            _ => false,
        }
    }

    /// Dynamic tool specs registered on `thread/start` so models on any backend
    /// can discover and invoke RCodex's native `codex_app` tools without Electron pipes.
    pub(super) fn dynamic_tools_spec() -> Value {
        let tool = |name: &str, desc: &str, props: Value, required: &[&str]| {
            json!({
                "type": "function",
                "name": name,
                "description": desc,
                "deferLoading": false,
                "inputSchema": {
                    "type": "object",
                    "properties": props,
                    "required": required
                }
            })
        };
        json!([
            tool("list_threads", "List recent RCodex chats.", json!({}), &[]),
            tool("read_thread", "Read recent messages from an RCodex chat by thread_id.", json!({"thread_id": {"type": "string"}}), &["thread_id"]),
            tool("create_thread", "Open a new RCodex chat in optional cwd.", json!({"cwd": {"type": "string"}}), &[]),
            tool("create_side_chat", "Open a side chat attached to the current thread and optionally send a follow-up prompt.", json!({"prompt": {"type": "string"}}), &[]),
            tool("send_message_to_thread", "Send or queue a prompt into an existing RCodex thread.", json!({"thread_id": {"type": "string"}, "text": {"type": "string"}}), &["thread_id", "text"]),
            tool("handoff_thread", "Open a new chat seeded with a handoff prompt or summary.", json!({"cwd": {"type": "string"}, "prompt": {"type": "string"}, "summary": {"type": "string"}}), &[]),
            tool("update_running_summary", "Update the live progress label shown in RCodex activity status.", json!({"summary": {"type": "string"}}), &["summary"]),
            tool("update_up_next", "Update the brief upcoming-step hint shown in RCodex activity status.", json!({"text": {"type": "string"}}), &["text"]),
            tool("search_settings", "Search RCodex settings pages by keyword.", json!({"query": {"type": "string"}}), &[]),
            tool("search_mcp", "Search configured MCP servers and their tools.", json!({"query": {"type": "string"}}), &[]),
            tool("list_automations", "List scheduled local RCodex automations.", json!({}), &[]),
            tool("automation_update", "Create or update a local recurring RCodex automation.", json!({"name": {"type": "string"}, "prompt": {"type": "string"}, "interval_minutes": {"type": "integer"}}), &["name", "prompt"]),
            tool("browser_list_tabs", "List tabs open in RCodex's built-in WebView2 browser.", json!({}), &[]),
            tool("browser_open_url", "Open an HTTP/HTTPS URL in a new RCodex browser tab.", json!({"url": {"type": "string"}}), &["url"]),
            tool("browser_navigate", "Navigate the active RCodex browser tab to an HTTP/HTTPS URL.", json!({"url": {"type": "string"}}), &["url"]),
            tool("browser_select_tab", "Switch the active RCodex browser tab by index.", json!({"index": {"type": "integer"}}), &["index"]),
            tool("browser_read_page", "Read extracted text from the active RCodex browser tab.", json!({}), &[]),
            tool("list_cua_allowed_apps", "List Windows applications allowlisted for Computer Use.", json!({}), &[]),
        ])
    }

    /// Handles `item/tool/call` (`DynamicToolCall`) locally, acting as a native
    /// `codex_app` bridge without needing Electron's named pipe.
    pub(super) fn handle_dynamic_tool_call(&mut self, id: Value, params: &Value) -> bool {
        let tool = s(params, "tool");
        let args = &params["arguments"];
        let result_text = match tool {
            "list_threads" => {
                let items: Vec<Value> = self
                    .threads
                    .iter()
                    .take(30)
                    .map(|t| json!({"id": t.id, "title": t.title, "cwd": t.cwd, "updated": t.updated}))
                    .collect();
                Some(serde_json::to_string(&items).unwrap_or_default())
            }
            "read_thread" => {
                let tid = s(args, "thread_id");
                if let Some(chat) = self.chats.get(tid) {
                    let msgs: Vec<Value> = chat
                        .messages
                        .iter()
                        .take(50)
                        .map(|m| json!({"role": format!("{:?}", m.role), "text": truncate(&m.text, 500)}))
                        .collect();
                    Some(serde_json::to_string(&msgs).unwrap_or_default())
                } else {
                    self.read_thread(tid.to_owned(), false);
                    Some(json!({"status": "requested", "thread_id": tid}).to_string())
                }
            }
            "search_settings" => {
                let q = s(args, "query").to_lowercase();
                let pages = [
                    "General", "Account", "Appearance", "Notifications", "Accessibility",
                    "Keys", "Usage", "Agent", "Git", "Browser", "Plugins", "Skills",
                    "Mcp", "Storage", "Archived", "Connections", "Automations",
                ];
                let matched: Vec<&str> = pages
                    .into_iter()
                    .filter(|p| q.is_empty() || p.to_lowercase().contains(&q))
                    .collect();
                Some(serde_json::to_string(&matched).unwrap_or_default())
            }
            "update_running_summary" => {
                let summary = s(args, "summary");
                if !summary.is_empty()
                    && let Some(c) = self.chats.get_mut(s(params, "threadId"))
                {
                    c.live_phase = Some(one_line(summary, 96));
                }
                Some("ok".into())
            }
            "automation_update" => {
                let name = s(args, "name");
                let prompt = s(args, "prompt");
                let interval = args["interval_minutes"].as_u64().unwrap_or(60).max(5);
                if !name.is_empty() && !prompt.is_empty() {
                    let mut store = crate::automations::Store::load();
                    let cwd = self.active_cwd_opt().unwrap_or_else(|| crate::transport::DEFAULT_PROJECT.to_owned());
                    let task = store.upsert(name, prompt, &cwd, interval);
                    let _ = store.save();
                    Some(json!({"ok": true, "id": task.id}).to_string())
                } else {
                    Some(json!({"ok": false, "error": "name and prompt required"}).to_string())
                }
            }
            "create_thread" => {
                let cwd = s(args, "cwd");
                self.new_chat(cwd.to_owned());
                Some(json!({"ok": true, "active": self.active}).to_string())
            }
            "create_side_chat" => {
                let prompt = s(args, "prompt").to_owned();
                if let Some(slot) = self.side_chat(true) {
                    let sent = if !prompt.is_empty()
                        && let Some(c) = self.chats.get_mut(&slot)
                    {
                        c.draft.text = prompt;
                        self.submit_side(&slot);
                        true
                    } else {
                        false
                    };
                    Some(json!({"ok": true, "slot": slot, "sent": sent}).to_string())
                } else {
                    Some(json!({"ok": false, "error": "Side chat unavailable for current thread"}).to_string())
                }
            }
            "send_message_to_thread" => {
                let tid = s(args, "thread_id").to_owned();
                let text = s(args, "text").to_owned();
                if tid.is_empty() || text.is_empty() {
                    Some(json!({"ok": false, "error": "thread_id and text required"}).to_string())
                } else if let Some(c) = self.chats.get_mut(&tid) {
                    if c.busy() {
                        if c.queue.pending || c.turn.is_none() || c.cancel_requested {
                            Some(json!({"ok": false, "error": "thread busy or queue pending"}).to_string())
                        } else {
                            let mut draft = crate::model::Draft::default();
                            draft.text = text;
                            let params = json!({"threadId": tid, "clientUserMessageId": uuid::Uuid::new_v4().to_string(), "input": draft.input()});
                            c.queue.incoming = Some(draft);
                            c.queue.pending = true;
                            let _ = c;
                            self.ask(
                                Request::Queue(tid.clone(), QueueAction::Add),
                                "thread/queue/add",
                                params,
                            );
                            Some(json!({"ok": true, "thread_id": tid, "queued": true}).to_string())
                        }
                    } else {
                        c.draft.text = text;
                        let _ = c;
                        self.submit_for(tid.clone());
                        Some(json!({"ok": true, "thread_id": tid, "queued": false}).to_string())
                    }
                } else {
                    Some(json!({"ok": false, "error": "thread_id not loaded"}).to_string())
                }
            }
            "update_up_next" => {
                let next = s(args, "text");
                if !next.is_empty()
                    && let Some(c) = self.chats.get_mut(s(params, "threadId"))
                {
                    let label = one_line(next, 64);
                    c.live_phase = Some(match c.live_phase.take() {
                        Some(cur) if !cur.is_empty() => {
                            let head = cur.split(" · ").next().unwrap_or(&cur);
                            one_line(&format!("{head} · {label}"), 96)
                        }
                        _ => label,
                    });
                }
                Some("ok".into())
            }
            "search_mcp" => {
                let q = s(args, "query").to_lowercase();
                let hits: Vec<Value> = self
                    .extensions
                    .servers
                    .iter()
                    .filter(|srv| {
                        q.is_empty()
                            || srv.name.to_lowercase().contains(&q)
                            || srv.plugin.to_lowercase().contains(&q)
                            || srv.tools.iter().any(|(n, d)| {
                                n.to_lowercase().contains(&q) || d.to_lowercase().contains(&q)
                            })
                    })
                    .take(25)
                    .map(|srv| {
                        json!({
                            "name": srv.name,
                            "plugin": srv.plugin,
                            "runtime": srv.runtime,
                            "auth": srv.auth,
                            "tool_count": srv.tools.len(),
                        })
                    })
                    .collect();
                Some(serde_json::to_string(&hits).unwrap_or_default())
            }
            "list_automations" => {
                let store = crate::automations::Store::load();
                let items: Vec<Value> = store
                    .automations
                    .iter()
                    .map(|a| {
                        json!({
                            "id": a.id,
                            "name": a.name,
                            "interval_minutes": a.interval_minutes,
                            "enabled": a.enabled,
                            "cwd": a.cwd,
                        })
                    })
                    .collect();
                Some(serde_json::to_string(&items).unwrap_or_default())
            }
            "handoff_thread" => {
                let cwd = {
                    let arg = s(args, "cwd");
                    if arg.is_empty() {
                        self.active_cwd_opt().unwrap_or_default()
                    } else {
                        arg.to_owned()
                    }
                };
                let draft = {
                    let p = s(args, "prompt");
                    if !p.is_empty() { p } else { s(args, "summary") }
                }
                .to_owned();
                self.new_chat(cwd);
                if !draft.is_empty() {
                    self.chat_mut().draft.text = draft;
                }
                Some(json!({"ok": true, "active": self.active}).to_string())
            }
            "browser_list_tabs" => {
                let tabs: Vec<Value> = self
                    .parity
                    .open_browser_tabs
                    .iter()
                    .map(|(idx, title, url)| json!({"index": idx, "title": title, "url": url}))
                    .collect();
                Some(serde_json::to_string(&tabs).unwrap_or_default())
            }
            "browser_open_url" | "browser_navigate" => {
                let url = s(args, "url");
                if crate::browser::allowed(url) {
                    let act = if tool == "browser_open_url" {
                        BrowserAction::OpenUrl(url.to_owned())
                    } else {
                        BrowserAction::Navigate(url.to_owned())
                    };
                    self.parity.pending_browser_actions.push(act);
                    Some(json!({"ok": true, "url": url}).to_string())
                } else {
                    Some(json!({"ok": false, "error": "Only HTTP/HTTPS URLs are allowed"}).to_string())
                }
            }
            "browser_select_tab" => {
                let idx = args["index"].as_u64().unwrap_or(0) as usize;
                self.parity.pending_browser_actions.push(BrowserAction::SelectTab(idx));
                Some(json!({"ok": true, "index": idx}).to_string())
            }
            "browser_read_page" => {
                self.parity.pending_browser_actions.push(BrowserAction::ReadPage);
                Some(
                    json!({
                        "ok": true,
                        "text": self.parity.active_browser_text,
                        "note": "Queued refresh from active WebView2 tab."
                    })
                    .to_string(),
                )
            }
            "list_cua_allowed_apps" => {
                Some(serde_json::to_string(&self.parity.cua_allowed_apps).unwrap_or_default())
            }
            _ => None,
        };
        if let Some(text) = result_text {
            self.client.send(json!({
                "id": id,
                "result": {
                    "contentItems": [{"type": "inputText", "text": text}],
                    "success": true
                }
            }));
            true
        } else {
            false
        }
    }
}

pub(super) fn parse_plugin_list(r: &Value) -> (Vec<MarketplaceEntry>, Vec<CatalogPlugin>, Vec<String>) {
    let mut marketplaces = Vec::new();
    let mut out = Vec::new();
    for mp in list(r, "marketplaces") {
        let mp_name = s(mp, "name");
        let mp_display = mp
            .get("interface")
            .map(|iface| s(iface, "displayName"))
            .filter(|v| !v.is_empty())
            .unwrap_or(mp_name);
        let mp_path = s(mp, "path");
        let plugins = list(mp, "plugins");
        marketplaces.push(MarketplaceEntry {
            name: mp_name.to_owned(),
            display_name: mp_display.to_owned(),
            path: mp_path.to_owned(),
            plugin_count: plugins.len(),
        });
        for p in plugins {
            let name = s(p, "name");
            let iface = p.get("interface");
            let display_name = iface
                .map(|i| s(i, "displayName"))
                .filter(|v| !v.is_empty())
                .unwrap_or(name);
            let desc_raw = iface
                .map(|i| s(i, "shortDescription"))
                .filter(|v| !v.is_empty())
                .or_else(|| iface.map(|i| s(i, "longDescription")).filter(|v| !v.is_empty()))
                .unwrap_or_else(|| s(p, "description"));
            out.push(CatalogPlugin {
                id: s(p, "id").to_owned(),
                name: name.to_owned(),
                display_name: display_name.to_owned(),
                marketplace: mp_name.to_owned(),
                marketplace_path: mp_path.to_owned(),
                description: one_line(desc_raw, 160),
                installed: p["installed"] == true,
                enabled: p["enabled"] == true,
            });
        }
    }
    if marketplaces.is_empty() {
        for p in list(r, "data") {
            let name = s(p, "name");
            out.push(CatalogPlugin {
                id: s(p, "id").to_owned(),
                name: name.to_owned(),
                display_name: name.to_owned(),
                marketplace: s(p, "marketplaceName").to_owned(),
                marketplace_path: s(p, "marketplacePath").to_owned(),
                description: one_line(s(p, "description"), 160),
                installed: p["installed"] == true,
                enabled: p["enabled"] == true,
            });
        }
    }
    let errors = list(r, "marketplaceLoadErrors")
        .iter()
        .filter_map(|e| {
            let msg = s(e, "message").trim();
            if msg.is_empty() {
                return None;
            }
            let path = s(e, "marketplacePath").trim();
            Some(if path.is_empty() {
                msg.to_owned()
            } else {
                format!("{path}: {msg}")
            })
        })
        .collect();
    (marketplaces, out, errors)
}

pub(super) fn parse_hooks_list(r: &Value) -> Vec<HookEntry> {
    let mut hooks = Vec::new();
    let push_one = |out: &mut Vec<HookEntry>, entry: &Value| {
        let event = {
            let e = s(entry, "eventName");
            if e.is_empty() { s(entry, "event") } else { e }
        };
        let command = {
            let c = s(entry, "command");
            if !c.is_empty() {
                c
            } else {
                let st = s(entry, "statusMessage");
                if !st.is_empty() { st } else { s(entry, "sourcePath") }
            }
        };
        let source = {
            let src = s(entry, "source");
            if src.is_empty() { s(entry, "sourcePath") } else { src }
        };
        if !event.is_empty() || !command.is_empty() {
            out.push(HookEntry {
                event: event.to_owned(),
                matcher: s(entry, "matcher").to_owned(),
                command: one_line(command, 120),
                source: source.to_owned(),
            });
        }
    };
    for entry in list(r, "hooks") {
        push_one(&mut hooks, entry);
    }
    for entry in list(r, "data") {
        if let Some(nested) = entry.get("hooks").and_then(Value::as_array) {
            for h in nested {
                push_one(&mut hooks, h);
            }
        } else {
            push_one(&mut hooks, entry);
        }
    }
    hooks
}

pub(super) fn parse_shared_plugins(r: &Value) -> Vec<SharedPluginEntry> {
    list(r, "data")
        .iter()
        .filter_map(|item| {
            let plugin = if item["plugin"].is_object() {
                &item["plugin"]
            } else {
                item
            };
            let ctx = &plugin["shareContext"];
            let remote_id = first_nonempty(&[
                s(plugin, "remotePluginId"),
                s(ctx, "remotePluginId"),
                s(plugin, "id"),
            ]);
            if remote_id.is_empty() {
                return None;
            }
            let name = first_nonempty(&[
                s(plugin, "name"),
                s(plugin, "id"),
                &remote_id,
            ]);
            let discoverability = first_nonempty(&[
                s(ctx, "discoverability"),
                s(plugin, "discoverability"),
                "PRIVATE",
            ]);
            let local_path = s(item, "localPluginPath").to_owned();
            Some(SharedPluginEntry {
                remote_id,
                name,
                discoverability,
                local_path,
            })
        })
        .collect()
}

pub(super) fn parse_workspace_messages(r: &Value) -> Vec<WorkspaceMessageEntry> {
    let mut out = Vec::new();
    for msg in list(r, "messages") {
        let id = first_nonempty(&[s(msg, "messageId"), s(msg, "id")]);
        if id.is_empty() {
            continue;
        }
        let body = first_nonempty(&[s(msg, "messageBody"), s(msg, "body"), s(msg, "title")]);
        let scope_id = first_nonempty(&[s(msg, "scopeId"), s(&r["gateway"], "scopeId")]);
        let kind = first_nonempty(&[s(msg, "messageType"), s(msg, "type")]);
        out.push(WorkspaceMessageEntry {
            id,
            scope_id,
            body,
            kind,
        });
    }
    out
}

fn first_nonempty(candidates: &[&str]) -> String {
    candidates
        .iter()
        .find(|v| !v.trim().is_empty())
        .map(|v| (*v).to_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plugin_list_marketplaces_interfaces_and_errors() {
        let payload = json!({
            "marketplaces": [
                {
                    "name": "empty-mp",
                    "path": "D:\\mp\\empty",
                    "interface": { "displayName": "Empty Marketplace" },
                    "plugins": []
                },
                {
                    "name": "openai-bundled",
                    "path": "D:\\mp\\bundled",
                    "plugins": [
                        {
                            "id": "browser@openai-bundled",
                            "name": "browser",
                            "installed": true,
                            "enabled": false,
                            "interface": {
                                "displayName": "Browser Tool",
                                "shortDescription": "Inspect live web pages"
                            }
                        }
                    ]
                }
            ],
            "marketplaceLoadErrors": [
                { "marketplacePath": "D:\\bad", "message": "manifest missing" }
            ]
        });
        let (mps, plugins, errors) = parse_plugin_list(&payload);
        assert_eq!(mps.len(), 2);
        assert_eq!(mps[0].display_name, "Empty Marketplace");
        assert_eq!(mps[0].plugin_count, 0);
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].display_name, "Browser Tool");
        assert_eq!(plugins[0].description, "Inspect live web pages");
        assert!(plugins[0].installed && !plugins[0].enabled);
        assert_eq!(errors, vec!["D:\\bad: manifest missing"]);
    }

    #[test]
    fn parses_nested_hooks_list_response() {
        let payload = json!({
            "data": [
                {
                    "cwd": "D:\\CodexRust",
                    "hooks": [
                        {
                            "eventName": "pre_tool_use",
                            "matcher": "Bash",
                            "sourcePath": "D:\\.codex\\hooks.json",
                            "statusMessage": "Run context filter"
                        }
                    ]
                }
            ]
        });
        let hooks = parse_hooks_list(&payload);
        assert_eq!(hooks.len(), 1);
        assert_eq!(hooks[0].event, "pre_tool_use");
        assert_eq!(hooks[0].matcher, "Bash");
        assert_eq!(hooks[0].command, "Run context filter");
    }

    #[test]
    fn settings_json_defaults_extra_skill_roots() {
        let parsed: crate::model::Settings = serde_json::from_str(r#"{"ui_language":"ru"}"#).unwrap();
        assert!(parsed.extra_skill_roots.is_empty());
        assert!(!parsed.allow_local_repl_in_daily);
        assert!(parsed.cua_allowed_apps.is_empty());
    }

    #[test]
    fn browser_bridge_queues_http_urls_and_rejects_unsafe_schemes() {
        let (client, _rx) = crate::transport::Client::test_channel();
        let mut session = crate::session::Session::with_client(client, Settings::default());
        assert!(session.handle_dynamic_tool_call(
            json!(1),
            &json!({"tool": "browser_open_url", "arguments": {"url": "https://example.com"}})
        ));
        assert!(session.handle_dynamic_tool_call(
            json!(2),
            &json!({"tool": "browser_navigate", "arguments": {"url": "file:///C:/Windows/win.ini"}})
        ));
        assert_eq!(session.parity.pending_browser_actions.len(), 1);
        assert_eq!(
            session.parity.pending_browser_actions[0],
            BrowserAction::OpenUrl("https://example.com".into())
        );
    }

    #[test]
    fn handles_realtime_auth_recovery_and_mcp_event_notifications() {
        let (client, _rx) = crate::transport::Client::test_channel();
        let mut session = crate::session::Session::with_client(client, Settings::default());
        assert!(session.handle_parity_notification(
            "modelProvider/authRecoveryStarted",
            &json!({"provider": "openai", "message": "refreshing"})
        ));
        assert!(session.handle_parity_notification(
            "mcpServer/event/stream/notification",
            &json!({"subscriptionId": "sub-1"})
        ));
        assert!(session.handle_parity_notification(
            "thread/realtime/started",
            &json!({"realtimeSessionId": "rt-42"})
        ));
        assert!(session.parity.realtime_active);
        assert!(session.handle_parity_notification(
            "thread/realtime/transcript/delta",
            &json!({"delta": "hello"})
        ));
        assert_eq!(session.parity.realtime_transcript, vec!["hello"]);
        assert!(session.handle_parity_notification(
            "thread/realtime/closed",
            &json!({"reason": "done"})
        ));
        assert!(!session.parity.realtime_active);
        assert!(session.handle_parity_notification(
            "account/gatewayOAuth/changed",
            &json!({"providerId": "gw", "status": "connected"})
        ));
        assert!(session.parity.gateway_oauth_status.contains("connected"));
        assert!(session.handle_parity_notification(
            "remoteControl/status/changed",
            &json!({"serverName": "rc", "status": "offline", "installationId": "i1"})
        ));
        assert!(session.parity.remote_control_status.contains("offline"));
        assert!(session.handle_dynamic_tool_call(
            json!(3),
            &json!({"tool": "browser_read_page", "arguments": {}})
        ));
        assert!(session.parity.pending_browser_actions.contains(&BrowserAction::ReadPage));
    }

    #[test]
    fn dynamic_tools_spec_covers_all_local_handlers() {
        let spec = super::Session::dynamic_tools_spec();
        let arr = spec.as_array().expect("dynamicTools array");
        assert!(arr.len() >= 18);
        let names: Vec<&str> = arr.iter().filter_map(|t| t["name"].as_str()).collect();
        for t in arr {
            assert_eq!(t["type"], "function");
            assert!(t["description"].as_str().is_some_and(|s| !s.is_empty()));
            assert_eq!(t["inputSchema"]["type"], "object");
        }
        for required in [
            "create_side_chat",
            "send_message_to_thread",
            "update_up_next",
            "browser_read_page",
            "list_cua_allowed_apps",
        ] {
            assert!(names.contains(&required), "missing spec for {required}");
        }
        let (client, _rx) = crate::transport::Client::test_channel();
        let mut session = crate::session::Session::with_client(client, Settings::default());
        let tid = session.active.clone();
        assert!(session.handle_dynamic_tool_call(
            json!(4),
            &json!({"tool": "update_running_summary", "threadId": tid, "arguments": {"summary": "Building"}})
        ));
        assert!(session.handle_dynamic_tool_call(
            json!(5),
            &json!({"tool": "update_up_next", "threadId": tid, "arguments": {"text": "Tests"}})
        ));
        assert_eq!(
            session.chat().live_phase.as_deref(),
            Some("Building · Tests")
        );
    }

    #[test]
    fn parses_shared_plugins_and_workspace_messages_schemas() {
        let shared = super::parse_shared_plugins(&json!({
            "data": [
                {
                    "localPluginPath": "D:\\plugins\\demo",
                    "plugin": {
                        "id": "demo-local",
                        "name": "Demo Plugin",
                        "remotePluginId": "rem_123",
                        "shareContext": {
                            "remotePluginId": "rem_123",
                            "discoverability": "LISTED"
                        }
                    }
                }
            ]
        }));
        assert_eq!(shared.len(), 1);
        assert_eq!(shared[0].remote_id, "rem_123");
        assert_eq!(shared[0].name, "Demo Plugin");
        assert_eq!(shared[0].discoverability, "LISTED");
        assert_eq!(shared[0].local_path, "D:\\plugins\\demo");

        let msgs = super::parse_workspace_messages(&json!({
            "featureEnabled": true,
            "gateway": { "scopeId": "org_42" },
            "messages": [
                {
                    "messageId": "m_1",
                    "messageBody": "Maintenance tonight",
                    "messageType": "NOTICE"
                }
            ]
        }));
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].id, "m_1");
        assert_eq!(msgs[0].scope_id, "org_42");
        assert_eq!(msgs[0].body, "Maintenance tonight");
        assert_eq!(msgs[0].kind, "NOTICE");

        let mut st = super::ParityState::default();
        st.last_status = Some("Shared plugins: 2".into());
        st.last_status_scope = "plugins";
        assert_eq!(st.status_for("plugins"), Some("Shared plugins: 2"));
        assert_eq!(st.status_for("account"), None);
        st.last_status_scope = "";
        assert_eq!(st.status_for("account"), Some("Shared plugins: 2"));

        let (client, _rx) = crate::transport::Client::test_channel();
        let mut session = crate::session::Session::with_client(client, Settings::default());
        assert!(session.handle_parity_notification(
            "account/gatewayOAuth/changed",
            &json!({"providerId": "gw1", "status": "ok"})
        ));
        assert_eq!(
            session.parity.status_for("account"),
            Some("Gateway OAuth gw1: ok")
        );
        assert_eq!(session.parity.status_for("agent"), None);
    }
}
