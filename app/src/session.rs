use crate::{
    model::*,
    transport::{Client, Profile},
};
use async_channel::Receiver;
mod branches;
mod catalog;
pub mod extensions;
mod opening;
pub mod parity;
mod prediction;
mod refresh;
pub use prediction::Suggestion;
pub mod occurrences;
use occurrences::{Results, SearchRequest};
mod features;
mod queue;
mod temporary;
mod transcript;
pub mod usage;
use queue::QueueAction;
mod project_edit;
mod projects;
pub use project_edit::{ProjectEdit, ProjectResult};
pub mod agents;
mod attention;
pub use attention::UnreadSnapshot;
use catalog::{Catalog, CatalogRequest, Mention};
use features::{FeatureRequest, FileMatches};
pub use projects::windows_key;
use projects::{ProjectRequest, Projects};
use serde_json::{Value, json};
use std::{collections::HashMap, path::Path, time::Instant};

#[derive(Clone, Debug)]
enum Request {
    Init,
    Account,
    Models,
    Config,
    Prediction(String, String),
    Usage(usage::Read),
    Login,
    Logout,
    CancelLogin,
    Delete(String),
    Revert(String),
    ApproveGuardian,
    ReadThread(String),
    Workers(agents::Read),
    Extension(extensions::Operation),
    Parity(parity::ParityRequest),
    Plugins,
    Catalog(CatalogRequest),
    Feature(FeatureRequest),
    Project(ProjectRequest),
    Queue(String, QueueAction),
    Index {
        archived: bool,
        next: bool,
        term: Option<(String, u64)>,
        revision: u64,
    },
    Locate {
        id: String,
        revision: u64,
        startup: bool,
    },
    Latest {
        key: String,
        revision: u64,
        manual: bool,
    },
    Occurrences(SearchRequest),
    Transcript,
    History(String, bool, bool),
    Start(String),
    Resume(String),
    ResumeCompact(String),
    Send(String),
    Steer(String),
    Interrupt(String),
    Rename(String, String),
    Archive(String, bool, Option<Box<Thread>>),
    Fork(branches::Branch),
    EditedHistory(String, Box<branches::Edit>),
    PreparePlan(String),
    Compact(String),
}
#[derive(Debug, Clone, Default)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub path: String,
}

pub(crate) enum ArchiveOutcome {
    Archived(String),
    Restored,
    Failed(bool),
}

pub struct Session {
    pub(crate) archive_outcomes: std::collections::VecDeque<ArchiveOutcome>,
    pub config_speed: String,
    settings_version: u64,
    last_settings: Value,
    pub selection: opening::Selection,
    pub found: Results,
    reading: Option<transcript::Reading>,
    pub prefs: Settings,
    pub client: Client,
    calls: HashMap<u64, Request>,
    identity: Option<String>,
    pub account_epoch: u64,
    pub ready: bool,
    pub offline: bool,
    proxy_connected: bool,
    refresh_active_after_reconnect: bool,
    pub signed_in: bool,
    pub account_loaded: bool,
    pub login_id: Option<String>,
    pub proxy_provider: String,
    pub confirm_delete: Option<String>,
    pub guardian_pending: Option<(String, Value)>,
    pub account: String,
    pub plan: String,
    pub alerts: alerts::Events,
    pub workers: agents::Board,
    pub extensions: extensions::Inventory,
    pub parity: parity::ParityState,
    pub models: Vec<Model>,
    pub skills: Vec<Skill>,
    pub plugins: Vec<Mention>,
    pub catalog: Catalog,
    pub projects: Projects,
    pub matches: FileMatches,
    pub usage: usage::Usage,
    pub threads: Vec<Thread>,
    pub archived: Vec<Thread>,
    pub search: Vec<Thread>,
    pub term: String,
    pub search_more: Option<String>,
    search_version: u64,
    pub more: Option<String>,
    pub arch_more: Option<String>,
    pub searching: bool,
    pub listing: bool,
    pub chats: HashMap<String, Chat>,
    pub active: String,
    pub back: Vec<String>,
    pub forward: Vec<String>,
    pub banner: Option<String>,
    pub open_url: Option<String>,
    pub first_page: bool,
    retry_scheduled: bool,
    index_version: [u64; 2],
    seq: u64,
}
impl Session {
    pub fn new(profile: Profile) -> (Self, Receiver<Value>) {
        let (client, rx) = Client::launch_profile(profile);
        (Self::with_client(client, Settings::load()), rx)
    }
    pub fn sibling(&self) -> (Self, Receiver<Value>) {
        let (client, rx) = self.client.subscribe();
        let mut other = Self::with_client(client, self.prefs.clone());
        other.calls.clear();
        other.ready = true;
        other.bootstrap();
        (other, rx)
    }
    fn bootstrap(&mut self) {
        self.ask(
            Request::Account,
            "account/read",
            json!({"refreshToken":false}),
        );
        self.ask(
            Request::Config,
            "config/read",
            json!({"includeLayers":false}),
        );
        self.ask(Request::Models, "model/list", json!({}));
        self.sections(false);
        self.projects();
        self.index(false, false);
        if !self.client.is_fixture() {
            if !self.prefs.extra_skill_roots.is_empty() {
                self.sync_extra_skill_roots_silent();
            }
            self.skills();
            self.plugins();
            self.parity_list_plugins(false);
            self.server_status();
        }
    }
    pub fn with_client(client: Client, prefs: Settings) -> Self {
        crate::transport::set_allow_local_repl_in_daily(prefs.allow_local_repl_in_daily);
        let extra_skill_roots = prefs.extra_skill_roots.clone();
        let cua_allowed_apps = prefs.cua_allowed_apps.clone();
        let mut session = Self {
            archive_outcomes: Default::default(),
            config_speed: String::new(),
            settings_version: client.settings_revision(false),
            last_settings: json!(prefs),
            selection: Default::default(),
            found: Results::default(),
            reading: None,
            prefs,
            client,
            calls: HashMap::from([(1, Request::Init)]),
            identity: None,
            account_epoch: 0,
            ready: false,
            offline: false,
            proxy_connected: false,
            refresh_active_after_reconnect: false,
            signed_in: false,
            account_loaded: false,
            login_id: None,
            proxy_provider: String::new(),
            confirm_delete: None,
            guardian_pending: None,
            account: String::new(),
            plan: String::new(),
            alerts: Default::default(),
            workers: Default::default(),
            extensions: Default::default(),
            parity: parity::ParityState {
                extra_skill_roots,
                cua_allowed_apps,
                ..Default::default()
            },
            models: vec![],
            skills: vec![],
            plugins: vec![],
            catalog: Catalog::default(),
            projects: Projects::default(),
            matches: FileMatches::default(),
            usage: Default::default(),
            threads: vec![],
            archived: vec![],
            search: vec![],
            term: String::new(),
            search_version: 0,
            search_more: None,
            more: None,
            arch_more: None,
            searching: false,
            listing: false,
            chats: HashMap::new(),
            active: String::new(),
            back: vec![],
            forward: vec![],
            banner: None,
            open_url: None,
            first_page: false,
            retry_scheduled: false,
            index_version: [0; 2],
            seq: 0,
        };
        session.new_chat(String::new());
        if !session.client.is_fixture() {
            session.merge_local_extensions();
        }
        session
    }
    pub fn profile(&self) -> Profile {
        self.client.profile()
    }
    pub fn set_profile(&mut self, profile: Profile) -> Option<Receiver<Value>> {
        if self.profile() == profile {
            return None;
        }
        if self.client.multiple() {
            self.banner =
                Some("Close other windows to switch the shared connection profile.".into());
            return None;
        }
        Some(self.reconnect_with(profile))
    }
    pub fn proxy_connected(&self) -> bool {
        self.proxy_connected
    }
    pub fn reconnect(&mut self) -> Receiver<Value> {
        self.reconnect_with(self.profile())
    }
    fn reconnect_with(&mut self, profile: Profile) -> Receiver<Value> {
        let (client, rx) = self.client.replace(profile);
        self.projects.interrupted();
        self.stop_find();
        self.stop_transcript();
        self.client = client;
        self.ready = false;
        self.account_loaded = false;
        self.offline = false;
        self.proxy_connected = false;
        self.refresh_active_after_reconnect = true;
        self.banner = None;
        self.calls = HashMap::from([(1, Request::Init)]);
        self.archive_outcomes.clear();
        self.selection.cancel();
        self.alerts = Default::default();
        self.workers.reset();
        self.extensions = Default::default();
        self.skills.clear();
        self.catalog.loading_skills = false;
        self.catalog.loading_plugins = false;
        self.catalog.loading_apps = false;
        for chat in self.chats.values_mut() {
            if chat.busy() {
                chat.fail("Connection reset. Check the thread before sending again.".into())
            }
            chat.suggestion.dismiss();
            chat.reset_queue();
            chat.review_turn = false;
            chat.resumed = false;
            chat.turn = None;
            chat.started = None;
            chat.requests.clear();
            chat.loading = false;
            chat.history_error = None;
            chat.goal_pending = false;
        }
        self.usage = Default::default();
        self.listing = false;
        self.search_version += 1;
        self.search_more = None;
        self.searching = false;
        self.term.clear();
        self.search.clear();
        self.matches = FileMatches::default();
        rx
    }
    fn ask(&mut self, action: Request, method: &str, params: Value) {
        if !self.ready {
            self.banner = Some("Connect to your local Codex server first.".into());
            return;
        }
        let id = self.client.request(method, params);
        self.calls.insert(id, action);
    }
    pub fn save(&mut self) {
        if let Err(e) = self.save_preferences() {
            self.banner = Some(format!("{} {e}", crate::i18n::tr("Cannot save preferences:")));
        }
    }

    pub(crate) fn save_preferences(&mut self) -> std::io::Result<bool> {
        if cfg!(test) {
            return Ok(false);
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--qa") {
            return Ok(false);
        }
        let previous = self.client.settings_revision(false);
        self.prefs
            .changes(&self.last_settings, Settings::load())?
            .save()?;
        self.last_settings = json!(self.prefs);
        let revision = self.client.settings_revision(true);
        if previous == self.settings_version {
            self.settings_version = revision;
        }
        Ok(true)
    }
    pub fn settings_changed(&mut self) -> bool {
        let revision = self.client.settings_revision(false);
        if self.settings_version == revision {
            return false;
        }
        self.settings_version = revision;
        if cfg!(test) || cfg!(debug_assertions) && std::env::args().any(|a| a == "--qa") {
            return false;
        }
        let mut next = Settings::load();
        let p = &self.prefs;
        next.sidebar = p.sidebar;
        next.right = p.right;
        next.sidebar_hidden = p.sidebar_hidden;
        next.placement = p.placement.clone();
        self.last_settings = json!(next);
        self.prefs = next;
        true
    }
    pub fn recovery_scope(&self) -> Option<&str> {
        if !self.signed_in {
            return None;
        }
        self.identity.as_deref()
    }
    pub fn chat(&self) -> &Chat {
        &self.chats[&self.active]
    }
    pub fn chat_mut(&mut self) -> &mut Chat {
        self.chats
            .get_mut(&self.active)
            .expect("selected conversation")
    }
    pub fn is_new(&self) -> bool {
        self.active.starts_with('@')
    }
    pub fn name(&self) -> String {
        if !self.prefs.account_name.trim().is_empty() {
            return self.prefs.account_name.clone();
        }
        if !self.account_loaded && !self.offline {
            return "Connecting…".into();
        }
        if self.account.is_empty() {
            return if self.signed_in {
                "Аккаунт".into()
            } else {
                "Sign in".into()
            };
        }
        self.account
            .split('@')
            .next()
            .unwrap_or("Аккаунт")
            .to_owned()
    }
    pub fn new_chat(&mut self, cwd: String) {
        self.seq += 1;
        let key = format!("@{}", self.seq);
        let mut chat = Chat::new(Thread {
            title: "Новый чат".into(),
            cwd,
            model: self.prefs.model.clone(),
            effort: self.prefs.effort.clone(),
            ..Thread::default()
        });
        chat.loaded = true;
        if self.prefs.default_read_only {
            chat.access = Access::ReadOnly
        }
        if self.prefs.default_plan {
            chat.planning = Some(true)
        }
        self.chats.insert(key.clone(), chat);
        self.switch(key, true);
    }
    pub fn switch_thread(&mut self, thread: Thread) {
        self.switch_to(thread.id.clone(), Some(thread), true);
    }
    pub fn switch(&mut self, key: String, remember: bool) {
        self.switch_to(key, None, remember);
    }
    fn switch_to(&mut self, key: String, displayed: Option<Thread>, remember: bool) {
        self.selection.cancel();
        if self.active == key {
            if !self.chat().loaded {
                self.history(false);
            }
            return;
        }
        if !self.chats.contains_key(&key) {
            if let Some(meta) = self
                .threads
                .iter()
                .chain(&self.archived)
                .chain(&self.search)
                .find(|t| t.id == key)
                .cloned()
                .or(displayed)
            {
                let mut c = Chat::new(meta);
                if self.prefs.default_read_only {
                    c.access = Access::ReadOnly
                }
                if c.info.model.is_empty() {
                    c.info.model = self.prefs.model.clone()
                }
                if c.info.effort.is_empty() {
                    c.info.effort = self.prefs.effort.clone()
                }
                self.chats.insert(key.clone(), c);
            } else {
                return;
            }
        }
        if let Some(c) = self.chats.get_mut(&self.active) {
            c.suggestion.dismiss()
        }
        if remember && !self.active.is_empty() {
            self.back.push(self.active.clone());
            self.forward.clear();
        }
        self.stop_find();
        self.stop_transcript();
        self.active = key;
        self.chat_mut().unread = false;
        if !self.chat().loaded && !self.chat().loading {
            self.history(false)
        }
    }
    pub fn navigate(&mut self, prev: bool) {
        let key = if prev {
            self.back.pop()
        } else {
            self.forward.pop()
        };
        if let Some(k) = key {
            if prev {
                self.forward.push(self.active.clone())
            } else {
                self.back.push(self.active.clone())
            }
            self.switch(k, false)
        }
    }
    pub fn history(&mut self, older: bool) {
        if !self.stored() || self.chat().loading || !self.ready {
            return;
        }
        let cursor = if older {
            self.chat().older.clone()
        } else {
            None
        };
        if older && cursor.is_none() {
            return;
        }
        self.chat_mut().history_error = None;
        let chat = self.chat_mut();
        chat.history_generation = chat.history_generation.wrapping_add(1);
        chat.loading = true;
        self.ask(Request::History(self.active.clone(), older, false),"thread/turns/list",json!({"threadId":self.active,"itemsView":"full","limit":8,"sortDirection":"desc","cursor":cursor}))
    }
    pub fn index(&mut self, archived: bool, next: bool) {
        if !self.ready {
            return;
        }
        let cursor = if next {
            if archived {
                self.arch_more.clone()
            } else {
                self.more.clone()
            }
        } else {
            None
        };
        if next && cursor.is_none() {
            return;
        }
        self.listing = true;
        let i = usize::from(archived);
        self.index_version[i] += 1;
        self.ask(
            Request::Index {
                archived,
                next,
                term: None,
                revision: self.index_version[i],
            },
            "thread/list",
            json!({"currentAccountOnly":true,"archived":archived,
            "limit":100,"cursor":cursor,"sortKey":"updated_at","modelProviders":[]}),
        )
    }
    pub fn plugins(&mut self) {
        self.catalog.loading_plugins = true;
        self.catalog.loading_apps = true;
        self.ask(Request::Plugins, "plugin/installed", json!({}));
        self.ask(
            Request::Catalog(CatalogRequest::Apps),
            "app/installed",
            json!({"forceRefresh":false}),
        )
    }
    pub fn login(&mut self) {
        self.ask(
            Request::Login,
            "account/login/start",
            json!({"type":"chatgpt"}),
        )
    }
    pub fn cancel_login(&mut self) {
        if let Some(id) = self.login_id.take() {
            self.ask(
                Request::CancelLogin,
                "account/login/cancel",
                json!({"loginId": id}),
            );
        }
    }
    pub fn logout(&mut self) {
        self.ask(Request::Logout, "account/logout", json!({}));
    }
    pub fn delete_thread(&mut self, key: String) {
        if !self.ready || key.starts_with('@') {
            return;
        }
        self.confirm_delete = None;
        self.ask(
            Request::Delete(key.clone()),
            "thread/delete",
            json!({"threadId": key}),
        );
    }
    pub fn revert_turn(&mut self, key: String, before_turn_id: String) {
        if !self.ready || key.starts_with('@') || before_turn_id.is_empty() {
            return;
        }
        self.ask(
            Request::Revert(key.clone()),
            "thread/revert",
            json!({"threadId": key, "beforeTurnId": before_turn_id}),
        );
    }
    pub fn approve_guardian_denied(&mut self, key: String, event: Value) {
        if !self.ready || key.starts_with('@') {
            return;
        }
        self.ask(
            Request::ApproveGuardian,
            "thread/approveGuardianDeniedAction",
            json!({"threadId": key, "event": event}),
        );
    }
    pub fn read_thread(&mut self, key: String, include_turns: bool) {
        if !self.ready || key.starts_with('@') {
            return;
        }
        self.ask(
            Request::ReadThread(key.clone()),
            "thread/read",
            json!({"threadId": key, "includeTurns": include_turns}),
        );
    }
    pub fn rename(&mut self, key: String, title: String) {
        if title.trim().is_empty()
            || key.starts_with('@')
            || self.chats.get(&key).is_some_and(|v| v.temporary.is_some())
        {
            return;
        }
        self.ask(
            Request::Rename(key.clone(), title.clone()),
            "thread/name/set",
            json!({"threadId":key,"name":title}),
        )
    }
    pub fn archive(&mut self, key: String, archive: bool) {
        if !self.ready
            || key.starts_with('@')
            || self.chats.get(&key).is_some_and(|chat| chat.busy() || chat.temporary.is_some())
        {
            self.archive_outcomes.push_back(ArchiveOutcome::Failed(archive));
            return;
        }
        self.ask(
            Request::Archive(
                key.clone(),
                archive,
                self.chats.get(&key).map(|chat| &chat.info)
                    .or_else(|| self.threads.iter().chain(&self.archived).chain(&self.search)
                        .find(|thread| thread.id == key)).cloned().map(Box::new),
            ),
            if archive {
                "thread/archive"
            } else {
                "thread/unarchive"
            },
            json!({"threadId":key}),
        )
    }
    pub fn compact(&mut self) {
        self.compact_thread(self.active.clone());
    }

    fn compact_thread(&mut self, key: String) {
        use crate::i18n::tr;

        let Some(chat) = self.chats.get(&key) else { return };
        if key.starts_with('@') || chat.temporary.is_some() {
            self.banner = Some(tr("Send a message before compacting context.").into());
        } else if !self.client.writable(&key) {
            self.banner = Some(tr("Wait for the turn in the other window to finish.").into());
        } else if chat.busy() {
            self.banner = Some(tr("Finish the active turn first.").into());
        } else if self.calls.values().any(|request| {
            matches!(request, Request::ResumeCompact(id) | Request::Compact(id) if id == &key)
        }) {
            return;
        } else if !chat.loaded && !chat.resumed {
            if !chat.loading && self.active == key {
                self.history(false);
            }
            if let Some(Request::History(_, _, compact)) = self.calls.values_mut().find(|request| {
                matches!(request, Request::History(id, false, _) if id == &key)
            }) {
                *compact = true;
            } else {
                self.banner = Some(tr("Wait for the conversation to load.").into());
            }
        } else if chat.messages.is_empty() && chat.completed_turns.is_empty() && chat.older.is_none() {
            self.banner = Some(tr("Send a message before compacting context.").into());
        } else if chat.resumed {
            self.start_compact(key);
        } else {
            let args = json!({
                "threadId": key,
                "excludeTurns": true,
                "cwd": chat.info.cwd,
                "approvalPolicy": chat.access.policy(),
                "sandbox": chat.access.mode(),
            });
            self.ask(Request::ResumeCompact(key), "thread/resume", args);
        }
    }

    fn start_compact(&mut self, key: String) {
        use crate::i18n::tr;
        if !self.client.writable(&key) || self.chats.get(&key).is_none_or(Chat::busy) {
            self.banner = Some(tr("Finish the active turn first.").into());
            return;
        }
        self.ask(
            Request::Compact(key.clone()),
            "thread/compact/start",
            json!({"threadId": key}),
        );
    }

    pub fn model(&self) -> Option<&Model> {
        self.models
            .iter()
            .find(|m| m.id == self.chat().info.model)
            .or_else(|| self.models.iter().find(|m| m.is_default))
    }
    pub fn choose_model(&mut self, id: String) {
        if self.profile().locked_model().is_some() {
            return;
        }
        let mut effort = self.chat().info.effort.clone();
        if let Some(m) = self.models.iter().find(|m| m.id == id) {
            if !m.efforts.contains(&effort) {
                effort = m.default_effort.clone()
            }
            if let Some(c) = self.chats.get_mut(&self.active) {
                c.speed.reconcile(m)
            }
        }
        self.prefs.model = id.clone();
        self.chat_mut().info.model = id;
        self.choose_effort(effort)
    }
    pub fn choose_effort(&mut self, effort: String) {
        if self.profile().locked_model().is_some() {
            return;
        }
        self.prefs.effort = effort.clone();
        self.chat_mut().info.effort = effort;
        self.save()
    }
    fn ensure_model(&mut self) {
        if self.models.is_empty()
            || self
                .calls
                .values()
                .any(|req| matches!(req, Request::Config))
        {
            return;
        }
        let fallback = self
            .models
            .iter()
            .find(|m| m.is_default)
            .unwrap_or(&self.models[0]);
        let selected = self
            .models
            .iter()
            .find(|m| m.id == self.prefs.model)
            .unwrap_or(fallback);
        let changed = !self.prefs.model.is_empty() && selected.id != self.prefs.model;
        self.prefs.model = selected.id.clone();
        if !selected.efforts.contains(&self.prefs.effort) {
            self.prefs.effort = selected.default_effort.clone()
        }
        for (key, c) in &mut self.chats {
            if let Some(current) = self.models.iter().find(|m| m.id == c.info.model) {
                c.speed.reconcile(current)
            }
            if !key.starts_with('@') || c.busy() {
                continue;
            }
            let model = self
                .models
                .iter()
                .find(|m| m.id == c.info.model)
                .unwrap_or(selected);
            c.speed.reconcile(model);
            c.info.model = model.id.clone();
            if c.info.effort.is_empty() {
                c.info.effort = self.prefs.effort.clone()
            }
            if !model.efforts.contains(&c.info.effort) {
                c.info.effort = model.default_effort.clone()
            }
        }
        if changed {
            self.banner = Some(format!(
                "Saved model unavailable. Using {} for new chats.",
                selected.label
            ))
        }
    }
    pub fn submit(&mut self) {
        self.submit_for(self.active.clone())
    }
    pub fn send_answers(
        &mut self,
        slot: &str,
        question: &replies::Prompt,
        turn: &Option<String>,
    ) -> bool {
        let current = self.chat();
        if self.is_new()
            || current.draft_id != slot
            || current.active_prompt() != Some(question)
            || &current.turn != turn
            || current.review_turn
            || !self.client.writable(&self.active)
        {
            return false;
        }
        let batch = current.reply_batch();
        if batch.is_empty() {
            return false;
        }
        let key = self.active.clone();
        self.submit_impl(key, Some(batch), false);
        !self.chat().answers.sending.is_empty()
    }
    fn submit_for(&mut self, key: String) {
        self.submit_impl(key, None, false)
    }
    pub fn retry_last_turn(&mut self, key: String) {
        let Some(chat) = self.chats.get_mut(&key) else {
            return;
        };
        chat.pending_retry = None;
        chat.auto_retry_count = 0;
        if chat.draft.empty()
            && let Some(prev) = chat.last_failed_draft.clone()
        {
            chat.draft = prev;
        }
        self.submit_impl(key, None, false);
    }
    pub fn cancel_auto_retry(&mut self, key: &str) -> bool {
        if let Some(chat) = self.chats.get_mut(key)
            && chat.pending_retry.take().is_some()
        {
            chat.notice = Some("Автоповтор отменён.".into());
            true
        } else {
            false
        }
    }
    pub fn take_retry_scheduled(&mut self) -> bool {
        std::mem::take(&mut self.retry_scheduled)
    }
    pub fn poll_auto_retries(&mut self) -> bool {
        let now = std::time::Instant::now();
        let due: Vec<String> = self
            .chats
            .iter()
            .filter_map(|(k, c)| {
                c.pending_retry
                    .filter(|at| now >= *at)
                    .map(|_| k.clone())
            })
            .collect();
        let mut fired = false;
        for key in due {
            if let Some(chat) = self.chats.get_mut(&key) {
                chat.pending_retry = None;
                if chat.busy() {
                    continue;
                }
                if chat.draft.empty()
                    && let Some(prev) = chat.last_failed_draft.clone()
                {
                    chat.draft = prev;
                }
                if !chat.draft.empty() {
                    self.submit_impl(key, None, true);
                    fired = true;
                }
            }
        }
        fired
    }
    fn record_turn_failure(&mut self, key: String, err: String, rpc_fail: bool) {
        if let Some(c) = self.chats.get_mut(&key) {
            if rpc_fail {
                c.fail(err.clone());
            } else {
                if c.last_failed_draft.is_none() {
                    c.last_failed_draft = c.last_sent_draft.clone();
                }
                c.notice = Some(err.clone());
            }
            if c.last_failed_draft.is_some() && alerts::can_auto_retry(&err, c.auto_retry_count) {
                c.auto_retry_count += 1;
                c.pending_retry = Some(std::time::Instant::now() + alerts::AUTO_RETRY_DELAY);
                c.notice = Some(format!(
                    "{err} — автоповтор через 2.5 с… (Esc для отмены)"
                ));
                self.retry_scheduled = true;
            } else {
                c.pending_retry = None;
            }
        }
    }
    fn submit_impl(
        &mut self,
        key: String,
        replies: Option<Vec<replies::Reply>>,
        is_auto_retry: bool,
    ) {
        if !self.ready {
            self.banner = Some("Still connecting to Codex.".into());
            return;
        }
        let Some(chat) = self.chats.get_mut(&key) else {
            return;
        };
        if (replies.is_none() && chat.draft.empty())
            || chat.sending.is_some()
            || chat.pending_review.is_some()
            || chat.queue.dispatching
        {
            return;
        }
        if chat.info.archived {
            self.banner = Some("Restore this chat to continue.".into());
            return;
        }
        if !self.client.writable(&key) {
            self.banner =
                Some("This turn is running in another window. Send follow-ups there.".into());
            return;
        }
        if chat.loading {
            self.banner = Some("Wait for this chat to load.".into());
            return;
        }
        let new = key.starts_with('@');
        if chat.temporary.is_some() && !new && !chat.resumed {
            chat.notice = Some("This temporary chat expired. Start a new one to continue.".into());
            return;
        }
        if chat.info.cwd.is_empty() && new {
            match self.prefs.new_working_folder() {
                Ok(dir) => chat.info.cwd = dir,
                Err(err) => {
                    chat.notice = Some(err.to_string());
                    return;
                }
            }
        }
        if !Path::new(&chat.info.cwd).is_dir() {
            chat.notice = Some(
                "The working folder is unavailable. Choose an existing project folder.".into(),
            );
            return;
        }
        chat.suggestion.dismiss();
        chat.notice = None;
        chat.pending_retry = None;
        if !is_auto_retry && replies.is_none() {
            chat.auto_retry_count = 0;
            chat.last_failed_draft = None;
        }
        chat.auto_scroll = true;
        chat.timeline_revision += 1;
        let draft = if let Some(batch) = replies {
            let text = replies::Reply::wire(&batch);
            chat.answers.sending = batch;
            Draft {
                text,
                ..Default::default()
            }
        } else {
            chat.draft_version += 1;
            let taken = std::mem::take(&mut chat.draft);
            chat.last_sent_draft = Some(taken.clone());
            taken
        };
        let input = draft.input();
        chat.sending = Some(draft);
        if let Some(turn) = chat.turn.clone() {
            self.ask(
                Request::Steer(key.clone()),
                "turn/steer",
                json!({"threadId":key,"expectedTurnId":turn,"input":input}),
            );
            return;
        }
        chat.submission = Some(Submission {
            speed: chat.speed.selected.clone(),
            model: chat.info.model.clone(),
            effort: chat.info.effort.clone(),
            cwd: chat.info.cwd.clone(),
            access: chat.access.clone(),
            planning: chat.planning,
        });
        self.prepare_turn(key, new)
    }
    pub fn request_review(&mut self, target: Value) {
        if self.chat().temporary.is_some() {
            self.banner = Some("Start a code review in a saved chat.".into());
            return;
        }
        if !self.ready || self.chat().busy() || self.chat().loading || self.chat().info.archived {
            self.banner = Some("Choose an idle, connected chat to start a review.".into());
            return;
        }
        if !Path::new(&self.chat().info.cwd).is_dir() {
            self.banner = Some("Choose a project before starting a review.".into());
            return;
        }
        if self.prefs.detached_review {
            let path = self.chat().info.cwd.clone();
            let model = self.chat().info.model.clone();
            let effort = self.chat().info.effort.clone();
            self.new_chat(path);
            let fresh = self.chat_mut();
            fresh.info.model = model;
            fresh.info.effort = effort;
            fresh.access = Access::ReadOnly;
            fresh.planning = None;
        }
        let key = self.active.clone();
        let new = self.is_new();
        if !self.client.writable(&key) {
            self.banner = Some("Wait for the turn in the other window to finish.".into());
            return;
        }
        let chat = self.chat_mut();
        chat.notice = None;
        chat.pending_review = Some(target);
        chat.auto_scroll = true;
        self.prepare_turn(key, new)
    }
    fn prepare_turn(&mut self, key: String, new: bool) {
        let Some(chat) = self.chats.get_mut(&key) else {
            return;
        };
        chat.started = Some(Instant::now());
        chat.cancel_requested = false;
        chat.diff.clear();
        chat.plan.clear();
        let mut args = json!({"cwd":chat.info.cwd,"approvalPolicy":chat.access.policy(),"sandbox":chat.access.mode()});
        if !chat.info.model.is_empty() {
            args["model"] = json!(chat.info.model)
        }
        if new {
            if chat.temporary.is_some() {
                args["ephemeral"] = json!(true)
            }
            if let Some(parent) = chat.side_parent() {
                args["threadId"] = json!(parent);
                args["excludeTurns"] = json!(true);
                self.ask(Request::Start(key), "thread/fork", args);
                return;
            }
            if let Some(project) = self
                .projects
                .by_path(args["cwd"].as_str().unwrap_or_default())
            {
                args["projectId"] = json!(project.id)
            }
            args["dynamicTools"] = Self::dynamic_tools_spec();
            self.ask(Request::Start(key), "thread/start", args);
        } else if !chat.resumed {
            args["threadId"] = json!(key);
            args["excludeTurns"] = json!(true);
            self.ask(Request::Resume(key), "thread/resume", args);
        } else {
            self.start_turn(key)
        }
    }
    fn start_turn(&mut self, key: String) {
        let Some(c) = self.chats.get_mut(&key) else {
            return;
        };
        if !self.client.writable(&key) {
            c.fail("Wait for the other window to finish its turn.".into());
            return;
        }
        if c.cancel_requested {
            c.fail("Canceled before sending.".into());
            return;
        }
        if let Some(target) = &c.pending_review {
            let args = json!({"threadId":key,"delivery":"inline","target":target});
            self.ask(Request::Send(key), "review/start", args);
            return;
        }
        let (Some(d), Some(opts)) = (&c.sending, &c.submission) else {
            return;
        };
        if c.preparing_plan {
            let params = json!({"threadId":key,"markdown":d.text});
            self.ask(
                Request::PreparePlan(key),
                "thread/prepareApprovedPlan",
                params,
            );
            return;
        }
        let mut args = json!({"threadId":key,"input":d.input(),"approvalPolicy":opts.access.policy(),
            "sandboxPolicy":opts.access.sandbox(),"cwd":opts.cwd});
        if let Some(tier) = &opts.speed {
            args["serviceTierForTurn"] = json!(tier)
        }
        if !opts.model.is_empty() {
            args["model"] = json!(opts.model)
        }
        if !opts.effort.is_empty() {
            args["effort"] = json!(opts.effort)
        }
        if let Some(plan) = opts.planning {
            if opts.model.is_empty() {
                c.fail("Select a model before changing modes.".into());
                return;
            }
            let effort = (!opts.effort.is_empty()).then_some(&opts.effort);
            args["collaborationMode"] = json!({"mode":if plan{"plan"}else{"default"},
                "settings":{"model":opts.model,"reasoning_effort":effort,"developer_instructions":null}});
        }
        self.ask(Request::Send(key), "turn/start", args)
    }
    pub fn stop(&mut self, key: String) {
        if !self.client.writable(&key) {
            self.banner = Some("Use the window that started this turn to stop it.".into());
            return;
        }
        if let Some(c) = self.chats.get_mut(&key) {
            c.queue.paused = true;
            c.cancel_requested = true;
            if let Some(turn) = c.turn.clone() {
                self.ask(
                    Request::Interrupt(key.clone()),
                    "turn/interrupt",
                    json!({"threadId":key,"turnId":turn}),
                );
            }
        }
    }
    pub fn request_key(&self) -> Option<RequestKey> {
        self.chat()
            .requests
            .front()
            .map(|q| (self.active.clone(), q.id.clone(), q.index))
    }
    pub fn form_step(&mut self, expected: &RequestKey, action: FormAction) {
        if self.request_key().as_ref() != Some(expected) {
            return;
        }
        if let Some(q) = self.chat_mut().requests.front_mut()
            && let Some(form) = &mut q.form
        {
            form.step(&mut q.index, action)
        }
    }
    pub fn respond_if_current(&mut self, expected: &RequestKey, yes: bool, input: String) -> bool {
        if self.request_key().as_ref() != Some(expected) {
            return false;
        }
        self.answer(yes, input);
        true
    }
    pub fn grant_session(&mut self, expected: &RequestKey) -> bool {
        if self.request_key().as_ref() != Some(expected) {
            return false;
        }
        let Some(value) = self
            .chat()
            .requests
            .front()
            .and_then(Question::session_decision)
        else {
            return false;
        };
        let Some(request) = self.chat_mut().requests.pop_front() else {
            return false;
        };
        self.client.send(json!({"id":request.id,"result":value}));
        true
    }
    pub fn previous_question(&mut self, key: &RequestKey) {
        if self.request_key().as_ref() != Some(key) {
            return;
        }
        if let Some(q) = self.chat_mut().requests.front_mut()
            && q.method == "item/tool/requestUserInput"
            && q.index > 0
        {
            q.index -= 1;
            for item in list(&q.params, "questions").iter().skip(q.index + 1) {
                q.answers.remove(s(item, "id"));
            }
        }
    }
    pub fn answer(&mut self, yes: bool, input: String) {
        if yes && self.chat().requests.front().is_none_or(|q| !q.can_accept()) {
            return;
        }
        let Some(mut q) = self.chat_mut().requests.pop_front() else {
            return;
        };
        if q.method == "item/tool/requestUserInput" && yes {
            let id = s(q.item(), "id").to_owned();
            q.answers.insert(id, json!({"answers":[input]}));
            q.index += 1;
            if q.index < list(&q.params, "questions").len() {
                self.chat_mut().requests.push_front(q);
                return;
            }
        }
        let result = q.decision(yes);
        self.client.send(json!({"id":q.id,"result":result}));
    }

    pub fn event(&mut self, v: Value) {
        let update = v.get("id").is_some()
            || matches!(
                v.get("method").and_then(Value::as_str),
                Some("turn/completed" | "thread/closed" | "thread/archived" | "thread/deleted")
            );
        self.handle_event(v);
        if update {
            self.client
                .release_idle(|key| self.chats.get(key).is_some_and(Chat::busy))
        }
    }
    fn handle_event(&mut self, mut v: Value) {
        if v.get("method").is_some() {
            let method = s(&v, "method").to_owned();
            let p = v["params"].take();
            if !v["id"].is_null() {
                self.server_request(v["id"].take(), method, p)
            } else {
                self.notification(&method, p)
            }
            return;
        }
        let Some(req) = v["id"].as_u64().and_then(|id| self.calls.remove(&id)) else {
            return;
        };
        if let Request::Index {
            term: None,
            revision,
            archived,
            ..
        } = &req
            && *revision != self.index_version[usize::from(*archived)]
        {
            return;
        }
        if !v["error"].is_null() {
            let err = truncate(s(&v["error"], "message"), 1400);
            match req {
                Request::Locate {
                    id,
                    revision,
                    startup,
                } => self.found_thread(id, revision, startup, &Value::Null),
                Request::Prediction(key, source) => self.prediction_error(&key, &source),
                Request::Init => {
                    self.offline = true;
                    self.banner = Some(err)
                }
                Request::Account => {
                    self.account_loaded = true;
                    self.banner = Some(err)
                }
                Request::Workers(op) => self.worker_result(op, None),
                Request::Extension(op) => self.extension_error(op),
                Request::Parity(op) => self.parity_error(op, err),
                Request::Plugins => {
                    self.catalog.loading_plugins = false;
                    self.banner = Some(err)
                }
                Request::Catalog(req) => self.catalog_error(req, err),
                Request::Project(req) => self.project_error(req, err),
                Request::Queue(key, req) => self.queue_error(&key, req, err),
                Request::Feature(req) => self.feature_error(req, err),
                Request::Index { term, .. } => {
                    if let Some((term, version)) = term {
                        if term != self.term || version != self.search_version {
                            return;
                        }
                        self.searching = false
                    } else {
                        self.listing = false
                    }
                    self.banner = Some(err)
                }
                Request::Latest {
                    key,
                    manual,
                    revision,
                } => {
                    if manual
                        && let Some(c) = self.chats.get_mut(&key)
                        && !c.busy()
                        && c.timeline_revision == revision
                    {
                        c.notice = Some(err)
                    }
                }
                Request::Occurrences(req) => self.occurrence_reply(req, None),
                Request::Transcript => {
                    self.stop_transcript();
                    self.banner = Some(format!("{} {err}", crate::i18n::tr("Cannot export this conversation.")))
                }
                Request::History(k, older, compact) => {
                    if let Some(chat) = self.chats.get_mut(&k) {
                        chat.loading = false;
                        chat.history_error = Some(older);
                    }
                    if compact { self.banner = Some(err); }
                }
                Request::EditedHistory(k, _) => {
                    if let Some(chat) = self.chats.get_mut(&k) {
                        chat.loading = false;
                        chat.notice = Some(err)
                    }
                }
                Request::Interrupt(k) => {
                    if let Some(chat) = self.chats.get_mut(&k) {
                        chat.cancel_requested = false;
                        chat.notice = Some(err)
                    }
                }
                Request::Start(k)
                | Request::Resume(k)
                | Request::Send(k)
                | Request::Steer(k)
                | Request::PreparePlan(k) => {
                    self.record_turn_failure(k, err, true);
                }
                Request::Archive(_, archive, _) => {
                    self.archive_outcomes.push_back(ArchiveOutcome::Failed(archive));
                }
                Request::Config => self.ensure_model(),
                Request::Usage(read) => self.usage.response(read, None),
                _ => self.banner = Some(err),
            }
            return;
        }
        let r = v["result"].take();
        match req {
            Request::Prediction(..) => {}
            Request::Init => {
                self.ready = true;
                self.offline = false;
                self.client.send(json!({"method":"initialized"}));
                self.bootstrap();
            }
            Request::Account => {
                self.account_loaded = true;
                self.signed_in = !r["account"].is_null() || r["requiresOpenaiAuth"] == false;
                self.account = s(&r["account"], "email").to_owned();
                self.plan = effort_label(s(&r["account"], "planType"));
                let next = format!(
                    "{}|{}|{}|{}|{}",
                    self.signed_in,
                    s(&r["account"], "type"),
                    self.account,
                    s(&r, "userId"),
                    s(&r["workspaceRouting"], "chatgptAccountId")
                );
                if self
                    .identity
                    .replace(next.clone())
                    .is_some_and(|old| old != next)
                {
                    self.reset_identity()
                }
                if std::mem::take(&mut self.refresh_active_after_reconnect) && self.signed_in {
                    self.refresh(true);
                }
            }
            Request::Login => {
                self.login_id = r["loginId"].as_str().map(str::to_owned);
                if let Some(url) = r["authUrl"].as_str() {
                    self.open_url = Some(url.into())
                }
            }
            Request::CancelLogin => {
                self.login_id = None;
            }
            Request::Logout => {
                self.login_id = None;
                self.signed_in = false;
                self.account.clear();
                self.plan.clear();
                self.identity = None;
                self.reset_identity();
                self.new_chat(String::new());
            }
            Request::Delete(key) => {
                self.forget(&key);
            }
            Request::Revert(key) => {
                if self.active == key {
                    self.history(false);
                }
            }
            Request::ApproveGuardian => {
                self.guardian_pending = None;
                self.banner = Some(crate::i18n::tr("Действие одобрено.").into());
            }
            Request::ReadThread(key) => {
                if let Some(thread) = r.get("thread") {
                    let parsed = Thread::parse(thread);
                    if !parsed.title.is_empty() {
                        self.title(&key, &parsed.title);
                    }
                }
            }
            Request::Usage(read) => self.usage.response(read, Some(&r)),
            Request::Config => {
                self.config_speed = s(&r["config"], "service_tier").into();
                if self.profile() != Profile::Broke {
                    let model = s(&r["config"], "model");
                    let effort = s(&r["config"], "model_reasoning_effort");
                    if !model.is_empty() {
                        self.prefs.model = model.into();
                    }
                    if !effort.is_empty() {
                        self.prefs.effort = effort.into();
                    }
                    let custom = matches!(self.profile(), Profile::Custom(_));
                    for (key, chat) in &mut self.chats {
                        if (key.starts_with('@') || custom) && !chat.busy() {
                            if !model.is_empty() {
                                chat.info.model = model.into();
                            }
                            if !effort.is_empty() {
                                chat.info.effort = effort.into();
                            }
                        }
                    }
                }
                self.ensure_model();
            }
            Request::Models => {
                self.models = list(&r, "data").iter().map(Model::parse).collect();
                self.ensure_model()
            }
            Request::Workers(op) => self.worker_result(op, Some(&r)),
            Request::Extension(op) => self.extension_result(op, &r),
            Request::Parity(op) => self.parity_result(op, &r),
            Request::Plugins => self.parse_plugins(&r),
            Request::Catalog(req) => self.catalog_result(req, &r),
            Request::Project(req) => self.project_result(req, &r),
            Request::Queue(key, req) => self.queue_result(&key, req, &r),
            Request::Feature(req) => self.feature_result(req, &r),
            Request::Locate {
                id,
                revision,
                startup,
            } => self.found_thread(id, revision, startup, &r),
            Request::Latest { key, revision, .. } => self.latest(&key, revision, &r),
            Request::Index {
                archived,
                next,
                term,
                ..
            } => {
                if let Some(states) = r["readStates"].as_object() {
                    for (key, state) in states {
                        self.projects.receipt(key, state)
                    }
                }
                let mut incoming: Vec<Thread> = list(&r, "data")
                    .iter()
                    .map(Thread::parse)
                    .filter(|m| !m.id.is_empty())
                    .collect();
                if let Some((term, version)) = term {
                    if term == self.term && version == self.search_version {
                        self.search = incoming;
                        self.searching = false;
                        self.search_more = None
                    }
                    return;
                }
                self.listing=self.calls.values().any(|q|matches!(q,Request::Index{term:None,revision,archived,..} if self.index_version[usize::from(*archived)]==*revision));
                if archived {
                    for t in &mut incoming {
                        t.archived = true
                    }
                }
                self.sync_thread_names(&incoming);
                let next_cursor = r["nextCursor"].as_str().map(Into::into);
                let prior_cursor = if archived {
                    self.arch_more.clone()
                } else {
                    self.more.clone()
                };
                let paged = !next
                    && next_cursor.is_some()
                    && if archived {
                        self.archived.len() > 100
                    } else {
                        self.threads.len() > 100
                    };
                let target = if archived {
                    self.arch_more = next_cursor;
                    &mut self.archived
                } else {
                    self.more = next_cursor;
                    self.first_page = true;
                    &mut self.threads
                };
                if !next {
                    for item in target
                        .iter()
                        .filter(|t| self.chats.get(&t.id).is_some_and(Chat::busy))
                    {
                        if !incoming.iter().any(|t| t.id == item.id) {
                            incoming.insert(0, item.clone())
                        }
                    }
                    if paged {
                        let seen = incoming
                            .iter()
                            .map(|x| x.id.clone())
                            .collect::<std::collections::HashSet<_>>();
                        let cutoff = incoming.last().map_or(0, |v| v.updated);
                        incoming.extend(
                            target
                                .drain(..)
                                .filter(|t| !seen.contains(&t.id) && t.updated <= cutoff),
                        );
                    }
                    *target = incoming;
                    if paged {
                        if archived {
                            self.arch_more = prior_cursor
                        } else {
                            self.more = prior_cursor
                        }
                    }
                } else {
                    for item in incoming {
                        if !target.iter().any(|t| t.id == item.id) {
                            target.push(item)
                        }
                    }
                }
            }
            Request::Occurrences(req) => self.occurrence_reply(req, Some(&r)),
            Request::Transcript => self.transcript_page(&r),
            Request::History(key, _, compact) => {
                if let Some(c) = self.chats.get_mut(&key) {
                    if !c.loaded
                        && c.turn.is_none()
                        && self.client.multiple()
                        && let Some((turn, start)) = self.client.running(&key)
                    {
                        c.turn = Some(turn);
                        c.started = Some(start)
                    }
                    c.merge_older(&r)
                }
                if compact { self.compact_thread(key); }
            }
            Request::Start(old) => {
                let mut meta = Thread::parse(&r["thread"]);
                if meta.id.is_empty() {
                    if let Some(c) = self.chats.get_mut(&old) {
                        c.fail("No thread ID returned.".into())
                    }
                    return;
                }
                if self.chats.contains_key(&meta.id) || meta.id.starts_with('@') {
                    if let Some(c) = self.chats.get_mut(&old) {
                        c.fail("The server returned an existing chat. Nothing was sent.".into())
                    }
                    return;
                }
                if let Some(c) = self.chats.get_mut(&old)
                    && c.temporary.is_some()
                    && (r["thread"]["ephemeral"] != true || !r["thread"]["path"].is_null())
                {
                    c.fail("The server did not confirm temporary mode. Nothing was sent.".into());
                    self.client
                        .request("thread/unsubscribe", json!({"threadId":meta.id}));
                    return;
                }
                if let Some(mut c) = self.chats.remove(&old) {
                    let key = meta.id.clone();
                    if meta.cwd.is_empty() {
                        meta.cwd = c.info.cwd.clone()
                    }
                    meta.model = c.info.model.clone();
                    meta.effort = c.info.effort.clone();
                    if c.pending_review.is_some() {
                        meta.title = "Code review".into()
                    }
                    if let Some(draft) = &c.sending {
                        let title = one_line(&draft.text, 70);
                        if !title.is_empty() {
                            meta.title = title
                        }
                    }
                    if c.temporary.is_some() {
                        meta.title = c.info.title.clone()
                    }
                    c.info = meta.clone();
                    c.resumed = true;
                    c.speed.observe(&r);
                    if c.temporary.is_none() {
                        self.threads.retain(|t| t.id != key);
                        self.threads.insert(0, meta)
                    }
                    self.chats.insert(key.clone(), c);
                    for item in self
                        .back
                        .iter_mut()
                        .chain(&mut self.forward)
                        .chain(std::iter::once(&mut self.active))
                    {
                        if *item == old {
                            *item = key.clone()
                        }
                    }
                    self.start_turn(key)
                }
            }
            Request::Resume(key) => {
                if let Some(c) = self.chats.get_mut(&key) {
                    c.resumed = true;
                    c.speed.observe(&r)
                }
                self.start_turn(key)
            }
            Request::ResumeCompact(key) => {
                if let Some(chat) = self.chats.get_mut(&key) {
                    chat.resumed = true;
                    chat.speed.observe(&r);
                }
                self.start_compact(key);
            }
            Request::Send(key) => {
                let mut cancel = false;
                if let Some(c) = self.chats.get_mut(&key) {
                    if !c.answers.sending.is_empty() {
                        c.answers.finish()
                    }
                    c.sending = None;
                    c.submission = None;
                    let review = c.pending_review.take().is_some();
                    let id = s(&r["turn"], "id");
                    if !id.is_empty()
                        && c.last_finished.as_deref() != Some(id)
                        && (review || c.turn.as_ref().is_none_or(|cur| cur == id))
                    {
                        c.review_turn = review;
                        c.turn = Some(id.into());
                        cancel = c.cancel_requested;
                    }
                }
                if cancel {
                    self.stop(key.clone())
                }
                if let Some(i) = self.threads.iter().position(|t| t.id == key) {
                    let mut t = self.threads.remove(i);
                    t.updated = chrono::Utc::now().timestamp();
                    self.threads.insert(0, t);
                }
            }
            Request::Steer(key) => {
                if let Some(c) = self.chats.get_mut(&key) {
                    if !c.answers.sending.is_empty() {
                        c.answers.finish()
                    }
                    c.sending = None
                }
            }
            Request::Interrupt(_) => {}
            Request::Rename(k, title) => self.title(&k, &title),
            Request::Archive(k, archive, snapshot) => {
                let mut thread = snapshot.map(|thread| *thread);
                if self.active == k && archive {
                    self.new_chat(String::new())
                }
                if let Some(chat) = self.chats.get_mut(&k) {
                    chat.info.archived = archive;
                    chat.resumed = false;
                    thread = Some(chat.info.clone());
                }
                self.threads.retain(|t| t.id != k);
                self.archived.retain(|t| t.id != k);
                self.search.retain(|t| t.id != k);
                if let Some(mut thread) = thread {
                    thread.archived = archive;
                    let dest = if archive { &mut self.archived } else { &mut self.threads };
                    let pos = dest.partition_point(|t| t.updated >= thread.updated);
                    dest.insert(pos, thread);
                }
                self.index(false, false);
                self.index(true, false);
                self.archive_outcomes.push_back(if archive {
                    ArchiveOutcome::Archived(k)
                } else {
                    ArchiveOutcome::Restored
                });
            }
            Request::Fork(branch) => self.forked(branch, &r),
            Request::EditedHistory(id, edit) => self.finish_edit(&id, *edit, &r),
            Request::PreparePlan(key) => self.prepared(key, &r),
            Request::Compact(_) => self.banner = Some(crate::i18n::tr("Compacting context…").into()),
        }
    }
    fn reset_identity(&mut self) {
        self.stop_transcript();
        self.account_epoch += 1;
        self.archive_outcomes.clear();
        self.chats.clear();
        self.active.clear();
        self.back.clear();
        self.forward.clear();
        self.threads.clear();
        self.search.clear();
        self.archived.clear();
        self.term.clear();
        self.search_version += 1;
        self.search_more = None;
        self.more = None;
        self.arch_more = None;
        self.first_page = false;
        self.listing = false;
        self.searching = false;
        self.selection.cancel();
        self.alerts = Default::default();
        self.workers.reset();
        self.extensions = Default::default();
        self.skills.clear();
        self.plugins.clear();
        self.catalog = Catalog::default();
        self.projects = Projects::default();
        self.matches = FileMatches::default();
        self.usage = Default::default();
        self.models.clear();
        self.banner = None;
        self.calls
            .retain(|_, req| matches!(req, Request::Config | Request::Account));
        self.prefs.account_name.clear();
        self.prefs.pinned.clear();
        self.prefs.order = Default::default();
        self.new_chat(String::new());
        self.ask(Request::Models, "model/list", json!({}));
        self.sections(false);
        self.projects();
        self.index(false, false);
    }
    fn forget(&mut self, key: &str) {
        self.selection.cancel();
        self.threads.retain(|t| t.id != key);
        self.archived.retain(|t| t.id != key);
        self.search.retain(|t| t.id != key);
        self.projects.receipts.remove(key);
        self.chats.remove(key);
        self.prefs.pinned.retain(|id| id != key);
        self.prefs.order.chats.retain(|id| id != key);
        if self.active == key {
            self.active.clear();
            self.new_chat(String::new())
        }
        self.back.retain(|id| id != key);
        self.forward.retain(|id| id != key);
    }
    fn title(&mut self, k: &str, title: &str) {
        if title.is_empty() {
            return;
        }
        for item in self
            .threads
            .iter_mut()
            .chain(&mut self.archived)
            .chain(&mut self.search)
            .filter(|t| t.id == k)
        {
            item.title = title.into()
        }
        if let Some(c) = self.chats.get_mut(k) {
            c.info.title = title.into()
        }
    }
    fn server_request(&mut self, id: Value, method: String, params: Value) {
        let thread = if !s(&params, "threadId").is_empty() {
            s(&params, "threadId")
        } else {
            s(&params, "conversationId")
        };
        if matches!(
            method.as_str(),
            "item/tool/requestUserInput"
                | "item/commandExecution/requestApproval"
                | "item/fileChange/requestApproval"
                | "item/permissions/requestApproval"
                | "mcpServer/elicitation/request"
                | "execCommandApproval"
                | "applyPatchApproval"
        ) && let Some(c) = self.chats.get_mut(thread)
        {
            if thread != self.active {
                c.unread = true
            }
            let form = if method == "mcpServer/elicitation/request" {
                Form::parse(&params)
            } else {
                None
            };
            if c.requests.iter().any(|r| r.id == id) {
                return;
            }
            self.alerts.add(
                c,
                if matches!(
                    method.as_str(),
                    "item/tool/requestUserInput" | "mcpServer/elicitation/request"
                ) {
                    alerts::Kind::Question
                } else {
                    alerts::Kind::Approval
                },
                id.clone(),
            );
            c.requests.push_back(Question {
                form,
                id,
                method,
                params,
                index: 0,
                answers: HashMap::new(),
            });
            return;
        }
        if method == "item/tool/call" && self.handle_dynamic_tool_call(id.clone(), &params) {
            return;
        }
        if matches!(
            method.as_str(),
            "account/chatgptAuthTokens/refresh" | "attestation/generate"
        ) {
            let msg = format!("OpenAI-internal request `{method}` is not supported by an external client.");
            self.parity.last_status = Some(msg.clone());
            self.client.send(json!({"id": id, "error": {"code": -32601, "message": msg}}));
            return;
        }
        self.client.send(json!({"id":id,"error":{"code":-32601,"message":"This client cannot fulfill this request."}}))
    }
    fn notification(&mut self, method: &str, p: Value) {
        if self.handle_parity_notification(method, &p) {
            return;
        }
        if self.workers.parent == self.active {
            self.workers.observe(method, &p)
        }
        let key = s(&p, "threadId");
        match method {
            "local/disconnected" => {
                self.projects.interrupted();
                self.selection.cancel();
                self.alerts = Default::default();
                self.offline = true;
                self.ready = false;
                self.proxy_connected = false;
                self.usage = Default::default();
                self.banner = Some(s(&p, "message").into());
                for chat in self.chats.values_mut() {
                    if chat.busy() {
                        chat.fail("Connection lost. Check the thread before sending again.".into())
                    }
                    chat.suggestion.dismiss();
                    chat.reset_queue();
                    chat.review_turn = false;
                    chat.turn = None;
                    chat.live_phase = None;
                    chat.started = None;
                    chat.loading = false;
                    chat.goal_pending = false;
                    chat.requests.clear();
                    chat.resumed = false;
                }
                return;
            }
            "local/proxyConnected" => {
                self.proxy_connected = p["connected"] == true;
                self.proxy_provider = s(&p, "provider").to_owned();
                return;
            }
            "skills/changed" => {
                if !self.extensions.cwd.is_empty() && self.extensions.changing.is_none() {
                    self.read_skills(true)
                }
                return;
            }
            "account/rateLimits/updated" => {
                self.usage.parse(&p, true);
                return;
            }
            "thread/prediction/updated" => {
                self.prediction_updated(key, &p);
                return;
            }
            "project/changed" => {
                self.projects();
                return;
            }
            "thread/queue/changed" => {
                self.load_queue(key);
                return;
            }
            "thread/project/updated" => {
                self.update_project(key, s(&p, "projectId"));
                return;
            }
            "thread/status/changed" => {
                self.workers.status(key, &p["status"]);
                self.update_status(key, &p["status"]);
                if let Some(chat) = self.chats.get_mut(key)
                    && let Some(phase) = extract_server_phase(&p)
                {
                    chat.live_phase = Some(phase);
                }
                return;
            }
            "thread/readState/changed" => {
                self.projects.receipt(key, &p["readState"]);
                if let Some(chat) = self.chats.get_mut(key) {
                    chat.unread = false
                }
                return;
            }
            "thread/section/changed" => {
                let id = s(&p, "sectionId");
                self.update_section(key, id);
                if !id.is_empty() && !self.catalog.sections.iter().any(|c| c.id == id) {
                    self.sections(false)
                }
                return;
            }
            "thread/name/updated" => {
                self.title(key, s(&p, "threadName"));
                return;
            }
            "account/login/completed" | "account/updated" => {
                self.ask(
                    Request::Account,
                    "account/read",
                    json!({"refreshToken":false}),
                );
                self.index(false, false);
                return;
            }
            "thread/deleted" => {
                self.forget(key);
                return;
            }
            "thread/unarchived" => {
                self.archived.retain(|t| t.id != key);
                if let Some(c) = self.chats.get_mut(key) {
                    c.info.archived = false;
                }
                self.index(false, false);
                return;
            }
            "thread/started" => {
                if let Some(t) = p.get("thread").map(Thread::parse).filter(|t| !t.id.is_empty())
                    && !self.threads.iter().any(|x| x.id == t.id)
                {
                    self.threads.insert(0, t);
                }
                return;
            }
            "thread/reverted" => {
                if self.active == key {
                    self.history(false);
                }
                return;
            }
            "thread/compacted" => {
                self.banner = Some(crate::i18n::tr("Контекст сжат.").into());
                return;
            }
            "configWarning" | "deprecationNotice" => {
                let summary = s(&p, "summary");
                let details = s(&p, "details");
                if !summary.is_empty() {
                    let msg = if details.is_empty() {
                        summary.to_owned()
                    } else {
                        format!("{summary}: {details}")
                    };
                    self.banner = Some(truncate(&msg, 240));
                }
                return;
            }
            "warning" | "guardianWarning" => {
                let msg = s(&p, "message");
                if method == "guardianWarning" && !p["event"].is_null() && !key.is_empty() {
                    self.guardian_pending = Some((key.to_owned(), p["event"].clone()));
                }
                if !msg.is_empty() {
                    if let Some(c) = self.chats.get_mut(key) {
                        c.notice = Some(truncate(msg, 320));
                    } else {
                        self.banner = Some(truncate(msg, 240));
                    }
                }
                return;
            }
            "windows/worldWritableWarning" => {
                let count = p["samplePaths"].as_array().map(Vec::len).unwrap_or(0)
                    + p["extraCount"].as_u64().unwrap_or(0) as usize;
                if count > 0 {
                    self.banner = Some(format!("{}: {count} {}", crate::i18n::tr("Sandbox"), crate::i18n::tr("world-writable path(s) detected.")));
                }
                return;
            }
            "thread/archived" => {
                self.selection.cancel();
                self.threads.retain(|t| t.id != key);
                if let Some(c) = self.chats.get_mut(key) {
                    c.info.archived = true
                }
                return;
            }
            "thread/closed" => {
                if let Some(c) = self.chats.get_mut(key) {
                    c.resumed = false
                }
                return;
            }
            _ => {}
        }
        let Some(c) = self.chats.get_mut(key) else {
            return;
        };
        let turn_id = if s(&p, "turnId").is_empty() {
            c.turn.clone().unwrap_or_default()
        } else {
            s(&p, "turnId").to_owned()
        };
        let scoped = item_key(&turn_id, s(&p, "itemId"));
        let item = scoped.as_str();
        match method {
            "thread/settings/updated" => c.speed.observe(&p["threadSettings"]),
            "thread/goal/updated" => c.update_goal(&p["goal"]),
            "thread/goal/cleared" => c.update_goal(&Value::Null),
            "turn/started" => {
                let id = s(&p["turn"], "id");
                if id.is_empty() || c.last_finished.as_deref() == Some(id) {
                    return;
                }
                // review/start returns the parent turn ID. Some server builds
                // announce a different worker in turn/started, then complete the parent.
                if c.review_turn && c.turn.as_deref() != Some(id) {
                    return;
                }
                c.suggestion.dismiss();
                c.timeline_revision += 1;
                let interrupted_id = format!("interrupted-{id}");
                c.messages.retain(|m| m.id != interrupted_id);
                if c.work_started.as_ref().is_none_or(|(turn, _)| turn != id) {
                    c.work_started = Some((id.to_owned(), Instant::now()));
                }
                c.live_phase = extract_server_phase(&p["turn"]);
                c.turn = Some(id.into());
                c.started.get_or_insert_with(Instant::now);
            }
            "turn/status/updated" | "turn/progress" => {
                if let Some(phase) = extract_server_phase(&p)
                    .or_else(|| extract_server_phase(&p["turn"]))
                {
                    c.live_phase = Some(phase);
                }
            }
            "turn/completed" => {
                let id = s(&p["turn"], "id");
                if c.turn.as_deref().is_some_and(|turn| turn != id) {
                    return;
                }
                let turn_status = s(&p["turn"], "status");
                let has_final_answer = !id.is_empty()
                    && c.messages
                        .iter()
                        .any(|m| m.turn_id() == Some(id) && m.is_answer());
                let controlled =
                    c.cancel_requested || c.turn.as_deref() == Some(id) || self.client.controls(key);
                if turn_status != "completed" || c.cancel_requested {
                    c.queue.paused = true
                }
                let suggest = c.turn.as_deref() == Some(id)
                    && !c.review_turn
                    && !c.cancel_requested
                    && turn_status == "completed";
                let elapsed = c
                    .work_started
                    .take()
                    .filter(|(turn, _)| turn == id)
                    .map(|(_, started)| started.elapsed());
                if !id.is_empty() && (turn_status == "completed" || has_final_answer) {
                    let interrupted_id = format!("interrupted-{id}");
                    c.messages.retain(|m| m.id != interrupted_id);
                    let now_ms = chrono::Utc::now().timestamp_millis();
                    let turn_tokens = p["turn"]["usage"]["totalTokens"]
                        .as_u64()
                        .or_else(|| p["turn"]["tokenUsage"]["last"]["totalTokens"].as_u64())
                        .filter(|n| *n > 0)
                        .or_else(|| (c.usage.0 > 0).then_some(c.usage.0));
                    if let Some(answer) = c
                        .messages
                        .iter_mut()
                        .rev()
                        .find(|m| m.turn_id() == Some(id) && m.is_answer())
                    {
                        if answer.timestamp.is_none() {
                            answer.timestamp = Some(now_ms);
                        }
                        if answer.tokens.is_none() {
                            answer.tokens = turn_tokens;
                        }
                    }
                    c.completed_turns
                        .entry(id.to_owned())
                        .and_modify(|duration| *duration = duration.or(elapsed))
                        .or_insert(elapsed);
                    let meta_entry = c
                        .rollout_meta
                        .get_or_insert_with(HashMap::new)
                        .entry(id.to_owned())
                        .or_default();
                    if meta_entry.completed_ms.is_none() {
                        meta_entry.completed_ms = Some(now_ms);
                    }
                    if meta_entry.elapsed.is_none() {
                        meta_entry.elapsed = elapsed;
                    }
                    crate::model::parse_usage_into(&p["turn"]["tokenUsage"]["last"], meta_entry);
                    crate::model::parse_usage_into(&p["turn"]["usage"], meta_entry);
                    if meta_entry.tokens.is_none() {
                        meta_entry.tokens = turn_tokens;
                    }
                    c.timeline_revision += 1;
                }
                c.last_finished = Some(id.to_owned());
                if !id.is_empty() && !c.cancel_requested && self.client.controls(key) {
                    match turn_status {
                        "completed" => self.alerts.add(c, alerts::Kind::Complete, id.into()),
                        "failed" => self.alerts.add(c, alerts::Kind::Failed, id.into()),
                        _ => {}
                    }
                }
                c.review_turn = false;
                c.turn = None;
                c.live_phase = None;
                c.started = None;
                c.requests.clear();
                let was_cancelled = std::mem::replace(&mut c.cancel_requested, false);
                // A steer can be rejected after the original turn completed. Keep its
                // draft until the matching response arrives so it remains recoverable.
                if key != self.active {
                    c.unread = true
                }
                let has_queue = !c.queue.rows.is_empty() || c.queue.incoming.is_some();
                match turn_status {
                    "failed" => {
                        let msg = s(&p["turn"]["error"], "message").to_owned();
                        let key_owned = key.to_owned();
                        self.record_turn_failure(key_owned, msg, false);
                    }
                    "completed" => {
                        if let Some(c) = self.chats.get_mut(key) {
                            c.last_sent_draft = None;
                            c.last_failed_draft = None;
                            c.pending_retry = None;
                            c.auto_retry_count = 0;
                        }
                    }
                    "interrupted" if !has_final_answer && (was_cancelled || controlled) => {
                        c.push(Message::new(
                            &format!("interrupted-{id}"),
                            Role::Info,
                            "Turn interrupted",
                        ))
                    }
                    _ => {}
                }
                if has_queue {
                    self.load_queue(key)
                } else if suggest {
                    self.suggest(key, id)
                }
            }
            "item/started" | "item/completed" => {
                if let Some(mut m) = Message::parse(&p["item"]) {
                    m.id = item_key(&turn_id, &m.id);
                    if m.timestamp.is_none() {
                        m.timestamp = Some(chrono::Utc::now().timestamp_millis());
                    }
                    if method == "item/completed" {
                        m.running = false;
                        if m.is_answer() && s(&p["item"], "phase") == "final_answer" {
                            c.live_phase = None;
                        }
                    } else if matches!(s(&p["item"], "type"), "sleep" | "webSearch") {
                        m.running = true;
                        m.text = m
                            .text
                            .replacen("Waited", "Waiting", 1)
                            .replacen("Searched", "Searching", 1)
                            .replacen("Opened", "Opening", 1)
                    }
                    if m.role == Role::Reasoning {
                        if let Some(phase) = extract_reasoning_phase(&m.text) {
                            c.live_phase = Some(phase);
                        }
                    } else if let Some(phase) = extract_server_phase(&p["item"]) {
                        c.live_phase = Some(phase);
                    }
                    let ask = m.questions.first().map(|p| p.id.clone());
                    self.workers.on_parent_item(key, &m);
                    c.push(m);
                    if let Some(id) = ask {
                        self.alerts
                            .add(c, alerts::Kind::Question, json!({"asyncQuestion":id}))
                    }
                }
            }
            "item/fileChange/patchUpdated" => {
                if let Some(msg) = c
                    .messages
                    .iter_mut()
                    .rev()
                    .find(|m| m.id == item && m.edits.is_some() && m.running)
                {
                    msg.changed_files(list(&p, "changes"));
                    msg.output_revision += 1;
                    c.timeline_revision += 1
                }
            }
            "item/agentMessage/delta" => c.delta(item, Role::Agent, s(&p, "delta")),
            "item/plan/delta" => c.delta(item, Role::Plan, s(&p, "delta")),
            "item/reasoning/summaryTextDelta" | "item/reasoning/textDelta" => {
                c.delta(item, Role::Reasoning, s(&p, "delta"));
                if let Some(phase) = c
                    .messages
                    .iter()
                    .rev()
                    .find(|m| m.id == item)
                    .and_then(|m| extract_reasoning_phase(&m.text))
                {
                    c.live_phase = Some(phase);
                }
            }
            "item/reasoning/summaryPartAdded" => {
                c.delta(item, Role::Reasoning, "\n\n");
            }
            "item/commandExecution/terminalInteraction" => {
                let stdin = s(&p, "stdin");
                if !stdin.is_empty() {
                    c.delta(item, Role::Tool, &format!("\n> {stdin}"));
                }
            }
            "item/autoApprovalReview/started" => {
                c.live_phase = Some(crate::i18n::tr("Проверка безопасности…").into());
            }
            "item/autoApprovalReview/completed" => {
                let source = s(&p, "decisionSource");
                if !source.is_empty() {
                    c.live_phase = Some(format!("Review: {source}"));
                }
            }
            "autoApprovalReview/strictReviewRequired" => {
                c.notice = Some(crate::i18n::tr("Требуется строгая проверка безопасности действия.").into());
            }
            "model/safetyBuffering/updated" | "model/verification" => {}
            "item/mcpToolCall/progress" => {
                let message = s(&p, "message");
                if !message.is_empty() {
                    c.live_phase = Some(one_line(message, 96));
                    c.delta(item, Role::Tool, &format!("\n{message}"))
                }
            }
            "item/commandExecution/outputDelta" | "item/fileChange/outputDelta" => {
                c.delta(item, Role::Tool, s(&p, "delta"))
            }
            "turn/diff/updated" => c.diff = s(&p, "diff").into(),
            "turn/plan/updated" => {
                c.plan = list(&p, "plan")
                    .iter()
                    .map(|v| (s(v, "step").into(), v["status"] == "completed"))
                    .collect()
            }
            "thread/tokenUsage/updated" => {
                let u = &p["tokenUsage"];
                let used = u["last"]["totalTokens"].as_u64().unwrap_or_default();
                c.usage = (used, u["modelContextWindow"].as_u64().unwrap_or_default());
                if let Some(turn_id) = c
                    .turn
                    .as_deref()
                    .or(c.last_finished.as_deref())
                    .map(str::to_owned)
                {
                    let meta_entry = c
                        .rollout_meta
                        .get_or_insert_with(HashMap::new)
                        .entry(turn_id.clone())
                        .or_default();
                    crate::model::parse_usage_into(&u["last"], meta_entry);
                    if used > 0
                        && let Some(answer) = c
                            .messages
                            .iter_mut()
                            .rev()
                            .find(|m| m.turn_id() == Some(turn_id.as_str()) && m.is_answer())
                    {
                        answer.tokens = Some(used);
                    }
                }
            }
            "serverRequest/resolved" => c.requests.retain(|q| q.id != p["requestId"]),
            "error" => {
                if p["willRetry"] != true {
                    c.notice = Some(s(&p["error"], "message").into())
                }
            }
            "model/rerouted" => {
                let model = s(&p, "toModel");
                if !model.is_empty() {
                    c.info.model = model.into()
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod polish_tests {
    use super::*;

    #[test]
    fn compact_resumes_historical_chat_without_starting_a_turn() {
        let (client, rx) = Client::test_channel();
        let mut session = Session::with_client(client, Settings::default());
        session.ready = true;
        session.compact();
        assert!(session.banner.is_some());
        assert!(rx.try_recv().is_err());

        let mut chat = Chat::new(Thread { id: "history".into(), ..Default::default() });
        chat.loaded = true;
        chat.messages.push(Message::new("first", Role::User, "Hello"));
        session.chats.insert("history".into(), chat);
        session.active = "history".into();
        session.compact();
        let resume = rx.try_recv().unwrap();
        assert_eq!(resume["method"], "thread/resume");
        assert_eq!(resume["params"]["threadId"], "history");
        session.compact();
        assert!(rx.try_recv().is_err());
        session.event(json!({"id": resume["id"], "result": {}}));
        let compact = rx.try_recv().unwrap();
        assert_eq!(compact["method"], "thread/compact/start");
        assert_eq!(compact["params"]["threadId"], "history");
        assert!(session.chat().resumed);
    }

    #[test]
    fn compact_queued_until_history_arrives() {
        let (client, rx) = Client::test_channel();
        let mut session = Session::with_client(client, Settings::default());
        session.ready = true;
        session.threads.push(Thread { id: "history".into(), ..Default::default() });
        session.switch("history".into(), true);
        let history = rx.try_recv().unwrap();
        assert_eq!(history["method"], "thread/turns/list");
        session.compact();
        assert!(rx.try_recv().is_err());
        session.chat_mut().messages.push(Message::new("first", Role::User, "Hello"));
        session.event(json!({"id": history["id"], "result": {"data": [], "nextCursor": "older"}}));
        assert_eq!(rx.try_recv().unwrap()["method"], "thread/resume");
    }

    #[test]
    fn archive_outcome_supports_undo_after_server_notification() {
        let (client, rx) = Client::test_channel();
        let mut session = Session::with_client(client, Settings::default());
        session.ready = true;
        let thread = Thread { id: "history".into(), title: "Test".into(), ..Default::default() };
        session.threads.push(thread);
        session.archive("history".into(), true);
        let archive = rx.try_recv().unwrap();
        assert_eq!(archive["method"], "thread/archive");
        session.event(json!({"method": "thread/archived", "params": {"threadId": "history"}}));
        session.event(json!({"id": archive["id"], "result": {}}));
        assert!(matches!(session.archive_outcomes.pop_front(), Some(ArchiveOutcome::Archived(key)) if key == "history"));
        assert!(session.threads.is_empty());
        assert_eq!(session.archived[0].id, "history");
        while rx.try_recv().is_ok() {}
        session.archive("history".into(), false);
        let restore = rx.try_recv().unwrap();
        assert_eq!(restore["method"], "thread/unarchive");
        session.event(json!({"id": restore["id"], "result": {}}));
        assert!(matches!(session.archive_outcomes.pop_front(), Some(ArchiveOutcome::Restored)));
        assert_eq!(session.threads[0].id, "history");
    }
}
