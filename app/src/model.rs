pub mod agents;
pub mod alerts;
mod approval;
pub mod commands;
pub mod edits;
mod form;
pub mod order;
pub mod picture;
mod queue;
pub mod replies;
mod review;
pub mod sources;
pub mod speed;
use crate::transport::{DATA, DEFAULT_PROJECT};
pub use form::{Form, FormAction};
pub use queue::{Queue, Queued};
pub use review::ReviewKind;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    io::{Read, Seek, SeekFrom},
    ops::Range,
    path::Path,
    time::{Duration, Instant},
};

pub fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}
pub fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}
pub fn truncate(text: &str, n: usize) -> String {
    let mut chars = text.chars();
    let mut short: String = chars.by_ref().take(n).collect();
    if chars.next().is_some() {
        short.push('…')
    }
    short
}
pub fn one_line(v: &str, limit: usize) -> String {
    truncate(
        &v.split_whitespace()
            .take(limit)
            .collect::<Vec<_>>()
            .join(" "),
        limit,
    )
}
pub fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
pub fn effort_label(s: &str) -> String {
    use crate::i18n::tr;
    match s {
        "none" => tr("Ничего").into(),
        "minimal" => tr("Минимальное").into(),
        "low" => tr("Лёгкое").into(),
        "medium" => tr("Среднее").into(),
        "high" => tr("Высокое").into(),
        "xhigh" => tr("Очень высокое").into(),
        "max" => "Max".into(),
        "ultra" => "Ultra".into(),
        "persistent" => "Persistent".into(),
        "" => tr("По умолчанию").into(),
        s => {
            let mut c = s.chars();
            c.next().unwrap().to_uppercase().to_string() + c.as_str()
        }
    }
}
pub fn display_model(id: &str) -> String {
    let mut parts = id.split('-');
    if parts.next() == Some("gpt") {
        let number = parts.next().unwrap_or_default();
        let rest = parts.map(effort_label).collect::<Vec<_>>().join(" ");
        format!("GPT-{number} {rest}").trim().to_string()
    } else if id.is_empty() {
        "Model".into()
    } else {
        id.to_owned()
    }
}
mod folders;
pub use folders::is_scratch as projectless;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Fonts {
    pub interface: String,
    pub content: String,
    pub code: String,
    pub size: u8,
}
impl Default for Fonts {
    fn default() -> Self {
        Self {
            interface: String::new(),
            content: String::new(),
            code: String::new(),
            size: 13,
        }
    }
}
impl Fonts {
    pub fn ui(&self) -> gpui::SharedString {
        if self.interface.is_empty() {
            "Segoe UI".into()
        } else {
            self.interface.clone().into()
        }
    }
    pub fn mono(&self) -> gpui::SharedString {
        if self.code.is_empty() {
            "Consolas".into()
        } else {
            self.code.clone().into()
        }
    }
    pub fn body(&self) -> gpui::SharedString {
        if self.content.is_empty() {
            self.ui()
        } else {
            self.content.clone().into()
        }
    }
    pub fn scale(&self) -> f32 {
        self.size as f32 / 13.
    }
    fn sanitize(&mut self) {
        self.size = self.size.clamp(10, 18);
        for field in [&mut self.interface, &mut self.content, &mut self.code] {
            if field.len() > 192
                || field.starts_with(['@', '.'])
                || field.chars().any(char::is_control)
            {
                field.clear()
            }
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub ui_language: crate::i18n::UiLanguage,
    pub markdown_view: crate::workspace::preview::Mode,
    pub predictions: bool,
    pub chats_folder: String,
    pub full_default: bool,
    pub detached_review: bool,
    pub fonts: Fonts,
    pub alerts: alerts::Preferences,
    pub shortcuts: crate::keymap::Assignments,
    pub remember_window: bool,
    pub minimize_to_tray: bool,
    pub hotkey_enabled: bool,
    pub hotkey: String,
    pub remember_last: bool,
    #[serde(default)]
    pub startup_default_applied: bool,
    pub last_thread_id: Option<String>,
    pub placement: Option<crate::placement::Placement>,
    pub remember_tabs: bool,
    pub bookmarks_bar: crate::browser::library::Bar,
    pub new_tab_tools: Vec<String>,
    pub show_context: bool,
    pub hud_pricing: crate::hud::PricingConfig,
    pub hud_pinned: bool,
    pub hud_pos: Option<(f32, f32)>,
    pub focus_refresh: bool,
    pub remember_drafts: bool,
    pub queue_default: bool,
    pub system_theme: bool,
    pub grayscale: bool,
    pub default_plan: bool,
    pub default_read_only: bool,
    pub diff_symbols: bool,
    pub internal_links: bool,
    pub sidebar: f32,
    pub right: f32,
    pub sidebar_hidden: bool,
    pub projects: Vec<String>,
    pub diff_mode: crate::workspace::diff_layout::Mode,
    pub diff_wrap: bool,
    pub order: order::Order,
    pub activity_priority: bool,
    pub activity_pins: bool,
    pub pinned: Vec<String>,
    pub collapsed: HashSet<String>,
    pub hidden: HashSet<String>,
    pub model: String,
    pub effort: String,
    pub zoom: f32,
    pub show_projects: bool,
    pub pinned_header_buttons: Vec<String>,
    pub account_name: String,
    pub avatar_image: Option<u64>,
    pub avatar_color: u32,
    pub limit_project_threads: usize,
    pub word_wrap: bool,
    pub accent: u32,
    pub light: bool,
    pub send_enter: bool,
    pub ctrl_multiline: bool,
    pub compact_tools: bool,
    pub reduce_motion: bool,
    pub show_times: bool,
    pub newest_first: bool,
    pub show_work: bool,
    #[serde(default)]
    pub extra_skill_roots: Vec<String>,
    #[serde(default)]
    pub allow_local_repl_in_daily: bool,
    #[serde(default)]
    pub cua_allowed_apps: Vec<String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            ui_language: Default::default(),
            markdown_view: Default::default(),
            predictions: false,
            chats_folder: String::new(),
            full_default: false,
            detached_review: false,
            fonts: Default::default(),
            alerts: Default::default(),
            diff_mode: Default::default(),
            diff_wrap: true,
            order: Default::default(),
            activity_priority: true,
            activity_pins: true,
            shortcuts: Default::default(),
            remember_window: true,
            minimize_to_tray: true,
            hotkey_enabled: true,
            hotkey: "Alt+Shift+C".to_owned(),
            remember_last: true,
            startup_default_applied: true,
            last_thread_id: None,
            placement: None,
            remember_tabs: false,
            bookmarks_bar: Default::default(),
            new_tab_tools: Vec::new(),
            show_context: true,
            hud_pricing: Default::default(),
            hud_pinned: false,
            hud_pos: None,
            focus_refresh: true,
            remember_drafts: true,
            queue_default: false,
            system_theme: false,
            grayscale: true,
            default_plan: false,
            default_read_only: false,
            diff_symbols: true,
            internal_links: true,
            sidebar: 405.,
            right: 649.,
            sidebar_hidden: false,
            projects: vec![],
            pinned: vec![],
            collapsed: HashSet::new(),
            hidden: HashSet::new(),
            model: String::new(),
            effort: String::new(),
            zoom: 1.,
            show_projects: true,
            pinned_header_buttons: Vec::new(),
            account_name: String::new(),
            avatar_image: None,
            avatar_color: 0xa43e35,
            limit_project_threads: 8,
            word_wrap: true,
            accent: 0x383838,
            light: false,
            send_enter: true,
            ctrl_multiline: false,
            compact_tools: true,
            reduce_motion: false,
            show_times: false,
            newest_first: true,
            show_work: true,
            extra_skill_roots: Vec::new(),
            allow_local_repl_in_daily: false,
            cua_allowed_apps: Vec::new(),
        }
    }
}
impl Settings {
    pub fn enter_submits(&self, text: &str) -> bool {
        self.send_enter && (!self.ctrl_multiline || !text.contains(['\n', '\r']))
    }
    pub fn enter_label(&self) -> &'static str {
        crate::i18n::tr(if !self.send_enter {
            "Ctrl+Enter always"
        } else if self.ctrl_multiline {
            "Ctrl+Enter for multiline prompts"
        } else {
            "Enter"
        })
    }
    pub fn cycle_enter(&mut self) {
        (self.send_enter, self.ctrl_multiline) = if !self.send_enter {
            (true, false)
        } else if self.ctrl_multiline {
            (false, false)
        } else {
            (true, true)
        }
    }
    pub(crate) fn migrate_startup(&mut self) {
        if !self.startup_default_applied {
            self.remember_last = true;
            self.startup_default_applied = true;
        }
    }
    pub fn load() -> Self {
        let mut prefs: Self = fs::read(format!(r"{DATA}\preferences.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        prefs.migrate_startup();
        if prefs.accent == 0x2c6732 {
            prefs.accent = 0x383838;
        }
        crate::keymap::sanitize(&mut prefs.shortcuts);
        prefs.fonts.sanitize();
        prefs.sidebar = prefs.sidebar.clamp(240., 520.);
        prefs.right = prefs.right.clamp(280., 1400.);
        prefs.zoom = prefs.zoom.clamp(0.75, 1.5);
        prefs.limit_project_threads = prefs.limit_project_threads.clamp(1, 50);
        prefs.hud_pos = prefs
            .hud_pos
            .filter(|(x, y)| x.is_finite() && y.is_finite());
        prefs.last_thread_id = prefs
            .last_thread_id
            .filter(|id| crate::startup::valid(id));
        prefs
    }
    /// Apply just the fields that changed in this window. A resize cannot
    /// silently undo a preference changed from a different window.
    pub fn changes(&self, before: &Value, mut disk: Self) -> std::io::Result<Self> {
        let current = serde_json::to_value(self)?;
        let mut target = serde_json::to_value(&disk)?;
        for (field, value) in current.as_object().unwrap() {
            if before.get(field) != Some(value) {
                target[field] = value.clone()
            }
        }
        disk = serde_json::from_value(target)?;
        Ok(disk)
    }
    pub fn save(&self) -> std::io::Result<()> {
        let tmp = format!(r"{DATA}\preferences-{}.tmp", std::process::id());
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, format!(r"{DATA}\preferences.json"))
    }
}
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub tiers: Vec<speed::Tier>,
    pub default_tier: String,
    pub id: String,
    pub label: String,
    pub efforts: Vec<String>,
    pub default_effort: String,
    pub is_default: bool,
}
impl Model {
    pub fn parse(v: &Value) -> Self {
        let id = s(v, "model");
        Self {
            tiers: speed::Tier::advertised(v),
            default_tier: s(v, "defaultServiceTier").into(),
            id: id.into(),
            label: if id.starts_with("gpt-") {
                display_model(id)
            } else {
                s(v, "displayName").into()
            },
            efforts: {
                let mut seen = HashSet::new();
                list(v, "supportedReasoningEfforts")
                    .iter()
                    .map(|a| s(a, "reasoningEffort").trim())
                    .filter(|effort| !effort.is_empty() && seen.insert(*effort))
                    .map(str::to_owned)
                    .collect()
            },
            default_effort: s(v, "defaultReasoningEffort").trim().into(),
            is_default: v["isDefault"] == true,
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Thread {
    pub id: String,
    pub path: String,
    pub title: String,
    pub cwd: String,
    pub updated: i64,
    pub model: String,
    pub effort: String,
    pub project_id: String,
    pub active: bool,
    pub waiting: bool,
    pub snippet: String,
    pub section: String,
    pub section_id: String,
    pub archived: bool,
    pub branch: String,
}
impl Thread {
    pub fn set_status(&mut self, status: &Value) {
        self.active = s(status, "type") == "active";
        self.waiting = self.active && !list(status, "activeFlags").is_empty();
    }
    pub fn parse(v: &Value) -> Self {
        let name = s(v, "name").trim();
        let title = if !name.is_empty() {
            one_line(name, 160)
        } else if !s(v, "preview").is_empty() {
            one_line(s(v, "preview"), 84)
        } else {
            "Новый чат".into()
        };
        Self {
            id: s(v, "id").into(),
            path: s(v, "path").into(),
            title,
            cwd: s(v, "cwd").trim_start_matches(r"\\?\").into(),
            updated: v["updatedAt"].as_i64().unwrap_or_default(),
            model: s(v, "model").into(),
            effort: s(v, "reasoningEffort").into(),
            snippet: String::new(),
            section: s(&v["section"], "name").into(),
            section_id: s(&v["section"], "id").into(),
            archived: false,
            branch: s(&v["gitInfo"], "branch").into(),
            project_id: s(v, "projectId").into(),
            active: s(&v["status"], "type") == "active",
            waiting: !list(&v["status"], "activeFlags").is_empty(),
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Access {
    ReadOnly,
    #[default]
    Workspace,
    Full,
}
impl Access {
    pub fn mode(&self) -> &'static str {
        match self {
            Self::ReadOnly => "read-only",
            Self::Workspace => "workspace-write",
            Self::Full => "danger-full-access",
        }
    }
    pub fn title(&self) -> &'static str {
        crate::i18n::tr(match self {
            Self::ReadOnly => "Только чтение",
            Self::Workspace => "Стандартный доступ",
            Self::Full => "Полный доступ",
        })
    }
    pub fn policy(&self) -> &'static str {
        if *self == Self::Full {
            "never"
        } else {
            "on-request"
        }
    }
    pub fn sandbox(&self) -> Value {
        match self {
            Self::ReadOnly => json!({"type":"readOnly","networkAccess":false}),
            Self::Workspace => {
                json!({"type":"workspaceWrite","networkAccess":false,"writableRoots":[]})
            }
            Self::Full => json!({"type":"dangerFullAccess"}),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Role {
    User,
    Agent,
    Tool,
    Reasoning,
    Plan,
    Error,
    Info,
}
#[derive(Clone, Debug)]
pub struct Message {
    pub plain_user: bool,
    pub linked_files: Vec<String>,
    pub sources: Option<Box<sources::Context>>,
    pub questions: Vec<replies::Prompt>,
    pub replies: Vec<replies::Reply>,
    pub id: String,
    pub role: Role,
    commentary: bool,
    pub text: String,
    pub detail: String,
    pub running: bool,
    pub failed: bool,
    pub activity: commands::Category,
    pub elapsed_ms: Option<u64>,
    pub workers: Vec<agents::Worker>,
    pub edits: Option<std::sync::Arc<edits::Set>>,
    pub images: Vec<picture::Picture>,
    pub viewed_image: bool,
    pub worker_action: Option<&'static str>,
    pub command: Option<String>,
    pub exit_code: Option<i64>,
    pub output_revision: u64,
    pub timestamp: Option<i64>,
    pub tokens: Option<u64>,
}
pub fn item_key(turn: &str, item: &str) -> String {
    if turn.is_empty() || item.is_empty() {
        item.to_owned()
    } else {
        format!("{turn}/{item}")
    }
}
impl Message {
    pub fn turn_id(&self) -> Option<&str> {
        self.id.split_once('/').map(|(turn, _)| turn)
    }
    pub fn is_answer(&self) -> bool {
        self.role == Role::Agent
            && !self.commentary
            && !self.running
            && self.questions.is_empty()
            && !self.text.trim().is_empty()
    }
    pub fn new(id: &str, role: Role, text: impl Into<String>) -> Self {
        Self {
            viewed_image: false,
            worker_action: None,
            plain_user: false,
            linked_files: vec![],
            sources: None,
            questions: vec![],
            replies: vec![],
            id: id.into(),
            role,
            commentary: false,
            text: text.into(),
            detail: String::new(),
            running: false,
            failed: false,
            activity: Default::default(),
            elapsed_ms: None,
            workers: vec![],
            edits: None,
            images: vec![],
            command: None,
            exit_code: None,
            output_revision: 0,
            timestamp: None,
            tokens: None,
        }
    }
    // Keep the recent part of a stream, including the final error or exit summary.
    // Drop a batch at a time so many tiny writes don't shift the buffer on every delta.
    fn append_output(&mut self, chunk: &str) {
        const CAP: usize = 96 * 1024;
        const KEEP: usize = 80 * 1024;
        const MARK: &str = "[… earlier output omitted …]\n";
        if chunk.is_empty() {
            return;
        }
        self.output_revision = self.output_revision.wrapping_add(1);
        if self.detail.len().saturating_add(chunk.len()) > CAP {
            if chunk.len() >= KEEP {
                let tail = &chunk[chunk.ceil_char_boundary(chunk.len() - KEEP)..];
                self.detail.clear();
                self.detail.push_str(MARK);
                self.detail.push_str(tail);
                return;
            }
            let split = self
                .detail
                .ceil_char_boundary(self.detail.len() - (KEEP - chunk.len()));
            self.detail.replace_range(..split, MARK);
        }
        self.detail.push_str(chunk);
    }
    pub fn parse(v: &Value) -> Option<Self> {
        let id = s(v, "id");
        let mut m = Self::new(id, Role::Tool, "");
        m.running = matches!(s(v, "status"), "inProgress" | "running");
        m.failed = matches!(s(v, "status"), "failed" | "declined" | "denied");
        m.timestamp = ["completedAt", "createdAt", "startedAt", "timestamp"]
            .into_iter()
            .find_map(|key| timestamp_ms(&v[key]))
            .or_else(|| {
                ["completedAtMs", "createdAtMs", "startedAtMs"]
                    .into_iter()
                    .find_map(|key| v[key].as_i64())
            });
        m.tokens = v["usage"]["totalTokens"]
            .as_u64()
            .or_else(|| v["tokenUsage"]["totalTokens"].as_u64())
            .or_else(|| v["tokenUsage"]["last"]["totalTokens"].as_u64())
            .filter(|n| *n > 0);
        match s(v, "type") {
            "userMessage" => {
                m.role = Role::User;
                let mut lines = vec![];
                for part in list(v, "content") {
                    match s(part, "type") {
                        "text" => lines.push(s(part, "text").to_owned()),
                        "localImage" => {
                            if picture::previewable(s(part, "path")) {
                                m.images
                                    .push(picture::Picture::Local(s(part, "path").into()));
                            }
                            lines.push(format!("▧ {}", file_name(s(part, "path"))))
                        }
                        "image" => {
                            if m.images.len() < 12
                                && let Some(pic) = picture::Picture::inline(s(part, "url"), false)
                            {
                                m.images.push(pic)
                            }
                            lines.push("▧ Image".into())
                        }
                        "audio" | "localAudio" => lines.push("Audio".into()),
                        "skill" => lines.push(format!("{}{}", "$", s(part, "name"))),
                        "mention" => lines.push(format!("@{}", s(part, "name"))),
                        _ => {}
                    }
                }
                m.text = lines.join("\n");
                m.plain_user = matches!(list(v,"content"),[item] if s(item,"type")=="text"&&list(item,"text_elements").is_empty()&&list(item,"textElements").is_empty())
                    && !m.text.contains("Referenced local file:");
                if let Some(replies) = replies::Reply::read(&m.text) {
                    m.plain_user = false;
                    m.text = replies::Reply::display(&replies);
                    m.replies = replies;
                }
            }
            "agentMessage" => {
                m.role = Role::Agent;
                m.commentary = s(v, "phase") == "commentary";
                m.text = s(v, "text").into();
                m.questions = replies::Prompt::read(v);
                if matches!(s(v, "phase"), "" | "final_answer") && !m.running {
                    m.linked_files = crate::workspace::resources::file_links(&m.text);
                }
            }
            "plan" => {
                m.role = Role::Plan;
                m.text = s(v, "text").into();
            }
            "reasoning" => {
                m.role = Role::Reasoning;
                m.text = list(v, "summary")
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("\n");
                if m.text.is_empty() {
                    return None;
                }
            }
            "commandExecution" => m.shell_item(v),
            "fileChange" => m.changed_files(list(v, "changes")),
            "mcpToolCall" | "dynamicToolCall" | "functionCallOutput" => m.tool_result(v),
            "sleep" => {
                let ms = v["durationMs"].as_u64().unwrap_or(0);
                m.text = if ms >= 1000 {
                    format!("Waited {}s", ms / 1000)
                } else {
                    format!("Waited {ms}ms")
                };
                m.detail = "Paused between checks".into()
            }
            "collabAgentToolCall" | "subAgentActivity" => m.record_workers(v),
            "webSearch" => m.web_search(v),
            "imageView" => {
                m.viewed_image = true;
                m.text = format!("Viewed {}", file_name(s(v, "path")));
                m.detail = s(v, "path").into();
                if picture::previewable(&m.detail) {
                    m.images.push(picture::Picture::Local(m.detail.clone()))
                }
            }
            "imageGeneration" => m.generated(v),
            "contextCompaction" => {
                m.role = Role::Info;
                m.text = "Context automatically compacted".into();
            }
            "enteredReviewMode" => {
                m.role = Role::Info;
                m.text = format!("Reviewing {}", s(v, "review"))
            }
            "exitedReviewMode" => {
                m.role = Role::Tool;
                m.text = "Review complete".into();
                m.detail = s(v, "review").into();
            }
            _ => return None,
        }
        Some(m)
    }
}

/// The list and Find must agree on the position of each visible item.
pub fn is_work_step(m: &Message) -> bool {
    matches!(m.role, Role::Tool | Role::Reasoning)
        && !m.viewed_image
        && m.images.is_empty()
        && m.questions.is_empty()
        && m.replies.is_empty()
}

pub const WORKER_MESSAGE: &str = "Message sent to {}";

pub fn is_worker_message(m: &Message) -> bool {
    m.worker_action == Some(WORKER_MESSAGE)
}

pub fn is_worker_step(m: &Message) -> bool {
    m.worker_action.is_some()
}

pub fn is_worker_update(message: &Message) -> bool {
    matches!(
        message.worker_action,
        Some("Updated {}" | "Waited for {}" | "Waiting for {}")
    )
}

pub fn extract_reasoning_phase(text: &str) -> Option<String> {
    let mut latest = None;
    let mut rest = text;
    while let Some(start) = rest.find("**") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("**") else {
            break;
        };
        let heading = one_line(after[..end].trim(), 96);
        if !heading.is_empty() {
            latest = Some(heading);
        }
        rest = &after[end + 2..];
    }
    latest
}

pub fn extract_server_phase(value: &Value) -> Option<String> {
    for key in ["phase", "statusText", "title", "progressMessage"] {
        let raw = s(value, key).trim();
        if raw.is_empty()
            || matches!(
                raw,
                "active"
                    | "idle"
                    | "inProgress"
                    | "running"
                    | "completed"
                    | "failed"
                    | "interrupted"
                    | "commentary"
                    | "final_answer"
                    | "notLoaded"
                    | "shutdown"
            )
        {
            continue;
        }
        let cleaned = one_line(raw, 96);
        if !cleaned.is_empty() {
            return Some(cleaned);
        }
    }
    None
}

pub fn timeline_runs(
    messages: &[Message],
    start: usize,
    show_work: bool,
) -> Vec<std::ops::Range<usize>> {
    let mut runs = Vec::new();
    let mut index = start;
    while index < messages.len() {
        let m = &messages[index];
        if is_worker_update(m)
            || (!show_work && m.images.is_empty() && matches!(m.role, Role::Tool | Role::Reasoning))
            || (m.text.trim().is_empty()
                && m.questions.is_empty()
                && m.images.is_empty()
                && !is_worker_step(m))
        {
            index += 1;
            continue;
        }
        let from = index;
        index += 1;
        if m.viewed_image || is_work_step(m) {
            while index < messages.len()
                && if m.viewed_image {
                    messages[index].viewed_image && messages[index].turn_id() == m.turn_id()
                } else {
                    is_work_step(&messages[index]) && messages[index].turn_id() == m.turn_id()
                }
            {
                index += 1
            }
        }
        runs.push(from..index)
    }
    runs
}

#[derive(Debug, PartialEq, Eq)]
pub enum TimelineRow<'a> {
    Message(Range<usize>, bool),
    Work {
        turn: &'a str,
        expanded: bool,
        elapsed: Option<Duration>,
    },
}

fn timestamp_ms(value: &Value) -> Option<i64> {
    value
        .as_str()
        .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
        .map(|time| time.timestamp_millis())
        .or_else(|| {
            let epoch = value.as_i64()?;
            if epoch >= 100_000_000_000 {
                Some(epoch)
            } else {
                epoch.checked_mul(1000)
            }
        })
}

fn timestamp_span(times: impl IntoIterator<Item = i64>) -> Option<Duration> {
    let (first, last) = times
        .into_iter()
        .fold((i64::MAX, i64::MIN), |(first, last), time| {
            (first.min(time), last.max(time))
        });
    let millis = u64::try_from(last.checked_sub(first)?).ok()?;
    (millis > 0).then(|| Duration::from_millis(millis))
}

fn work_duration(turn: &Value) -> Option<Duration> {
    turn["durationMs"]
        .as_u64()
        .filter(|ms| *ms > 0)
        .map(Duration::from_millis)
        .or_else(|| {
            timestamp_span(
                std::iter::once(turn)
                    .chain(list(turn, "items"))
                    .flat_map(|event| {
                        ["startedAt", "completedAt", "timestamp"]
                            .into_iter()
                            .filter_map(|key| timestamp_ms(&event[key]))
                            .chain(
                                ["startedAtMs", "completedAtMs"]
                                    .into_iter()
                                    .filter_map(|key| event[key].as_i64()),
                            )
                    }),
            )
        })
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TurnMeta {
    pub elapsed: Option<Duration>,
    pub started_ms: Option<i64>,
    pub completed_ms: Option<i64>,
    pub tokens: Option<u64>,
    pub input_tokens: Option<u64>,
    pub cached_input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub reasoning_output_tokens: Option<u64>,
}

pub fn parse_usage_into(v: &Value, meta: &mut TurnMeta) {
    let pick = |snake: &str, camel: &str| {
        v[snake]
            .as_u64()
            .or_else(|| v[camel].as_u64())
            .filter(|n| *n > 0)
    };
    if let Some(total) = pick("total_tokens", "totalTokens") {
        meta.tokens = Some(total);
    }
    if let Some(input) = pick("input_tokens", "inputTokens") {
        meta.input_tokens = Some(input);
    }
    if let Some(cached) = pick("cached_input_tokens", "cachedInputTokens") {
        meta.cached_input_tokens = Some(cached);
    }
    if let Some(output) = pick("output_tokens", "outputTokens") {
        meta.output_tokens = Some(output);
    }
    if let Some(reasoning) = pick("reasoning_output_tokens", "reasoningOutputTokens") {
        meta.reasoning_output_tokens = Some(reasoning);
    }
}

fn rollout_meta(input: &str) -> HashMap<String, TurnMeta> {
    let mut bounds: HashMap<String, (i64, i64)> = HashMap::new();
    let mut usage_map: HashMap<String, TurnMeta> = HashMap::new();
    let mut current_turn: Option<String> = None;
    for line in input.lines() {
        if !line.contains("\"event_msg\"") {
            continue;
        }
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if s(&event, "type") != "event_msg" {
            continue;
        }
        let payload = &event["payload"];
        let turn = s(payload, "turn_id");
        if !turn.is_empty() {
            current_turn = Some(turn.to_owned());
            for time in timestamp_ms(&event["timestamp"])
                .into_iter()
                .chain(payload["started_at_ms"].as_i64())
                .chain(payload["completed_at_ms"].as_i64())
            {
                let (first, last) = bounds.entry(turn.to_owned()).or_insert((time, time));
                *first = (*first).min(time);
                *last = (*last).max(time);
            }
        }
        if s(payload, "type") == "token_count" {
            let target = if !turn.is_empty() {
                Some(turn)
            } else {
                current_turn.as_deref()
            };
            if let Some(turn_key) = target {
                let last = &payload["info"]["last_token_usage"];
                let fallback = &payload["info"]["total_token_usage"];
                let src = if last["total_tokens"].as_u64().is_some_and(|n| n > 0)
                    || last["input_tokens"].as_u64().is_some_and(|n| n > 0)
                {
                    last
                } else {
                    fallback
                };
                let mut parsed = TurnMeta::default();
                parse_usage_into(src, &mut parsed);
                if parsed.tokens.is_some()
                    || parsed.input_tokens.is_some()
                    || parsed.output_tokens.is_some()
                {
                    usage_map.insert(turn_key.to_owned(), parsed);
                }
            }
        }
    }
    let mut out = HashMap::new();
    for (id, (first, last)) in bounds {
        let mut meta = usage_map.remove(&id).unwrap_or_default();
        meta.elapsed = timestamp_span([first, last]);
        meta.started_ms = Some(first);
        meta.completed_ms = Some(last);
        out.insert(id, meta);
    }
    for (id, meta) in usage_map {
        out.insert(id, meta);
    }
    out
}

#[cfg(test)]
fn rollout_spans(input: &str) -> HashMap<String, Duration> {
    rollout_meta(input)
        .into_iter()
        .filter_map(|(id, meta)| meta.elapsed.map(|elapsed| (id, elapsed)))
        .collect()
}

fn local_rollout_meta(thread: &Thread) -> Option<HashMap<String, TurnMeta>> {
    let path = Path::new(&thread.path).canonicalize().ok()?;
    let name = path.file_stem()?.to_str()?;
    let home = crate::transport::codex_home();
    if thread.id.is_empty()
        || path.extension()?.to_str()? != "jsonl"
        || !name.starts_with("rollout-")
        || !name.ends_with(&thread.id)
        || !["sessions", "archived_sessions"].iter().any(|dir| {
            home.join(dir)
                .canonicalize()
                .is_ok_and(|root| path.starts_with(root))
        })
    {
        return None;
    }
    let mut file = fs::File::open(path).ok()?;
    // shortcut: read the recent 2 MiB once per chat, use a background index if older pages need full rollout coverage.
    const TAIL: u64 = 2 * 1024 * 1024;
    let offset = file.metadata().ok()?.len().saturating_sub(TAIL);
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut bytes = Vec::new();
    file.take(TAIL).read_to_end(&mut bytes).ok()?;
    Some(rollout_meta(&String::from_utf8_lossy(&bytes)))
}

#[cfg(test)]
mod turn_work_tests {
    use super::*;

    #[test]
    fn completed_turn_hides_only_intermediate_steps_and_can_reveal_a_hit() {
        let mut chat = Chat::default();
        chat.merge_older(&json!({"data": [{
            "id": "turn",
            "status": "completed",
            "items": [
                {"id": "a", "type": "userMessage", "content": [{"type": "text", "text": "Question"}]},
                {"id": "b", "type": "agentMessage", "phase": "commentary", "text": "Working"},
                {"id": "c", "type": "agentMessage", "phase": "final_answer", "text": "Answer"},
                {"id": "d", "type": "reasoning", "summary": ["Last step"]}
            ],
            "startedAt": "2026-12-20T12:00:00Z",
            "completedAt": "2026-12-20T12:00:54Z"
        }]}));
        let elapsed = Some(Duration::from_secs(54));
        assert_eq!(
            chat.timeline(2, true, None),
            [
                TimelineRow::Message(0..1, false),
                TimelineRow::Work {
                    turn: "turn",
                    expanded: false,
                    elapsed
                },
                TimelineRow::Message(2..3, true),
            ]
        );
        assert_eq!(
            chat.timeline(0, true, Some(1)),
            [
                TimelineRow::Message(0..1, false),
                TimelineRow::Work {
                    turn: "turn",
                    expanded: true,
                    elapsed
                },
                TimelineRow::Message(1..2, false),
                TimelineRow::Message(3..4, false),
                TimelineRow::Message(2..3, true),
            ]
        );
        chat.messages.remove(1);
        assert_eq!(
            chat.timeline(0, false, None),
            [
                TimelineRow::Message(0..1, false),
                TimelineRow::Message(1..2, true),
            ]
        );
        chat.turn = Some("turn".into());
        assert!(
            chat.timeline(0, true, None)
                .iter()
                .all(|row| matches!(row, TimelineRow::Message(_, false)))
        );
    }

    #[test]
    fn rollout_meta_extracts_token_breakdown_and_timestamps() {
        let meta = rollout_meta(concat!(
            r#"{"timestamp":"2026-12-20T12:00:00Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t1"}}"#,
            "\n",
            r#"{"timestamp":"2026-12-20T12:00:12Z","type":"event_msg","payload":{"type":"token_count","turn_id":"t1","info":{"last_token_usage":{"total_tokens":4200,"input_tokens":3100,"cached_input_tokens":2000,"output_tokens":900,"reasoning_output_tokens":200}}}}"#,
            "\n",
            r#"{"timestamp":"2026-12-20T12:00:15Z","type":"event_msg","payload":{"type":"task_complete","turn_id":"t1"}}"#
        ));
        let t1 = meta.get("t1").expect("t1 meta");
        assert_eq!(t1.elapsed, Some(Duration::from_secs(15)));
        assert_eq!(t1.tokens, Some(4200));
        assert_eq!(t1.input_tokens, Some(3100));
        assert_eq!(t1.cached_input_tokens, Some(2000));
        assert_eq!(t1.output_tokens, Some(900));
        assert_eq!(t1.reasoning_output_tokens, Some(200));
        assert!(t1.started_ms.is_some());
        assert!(t1.completed_ms.is_some());
    }

    #[test]
    fn rollout_work_times_are_scoped_to_turns() {
        let spans = rollout_spans(concat!(
            r#"{"timestamp":"2026-12-20T12:00:00Z","type":"event_msg","payload":{"type":"task_started","turn_id":"a"}}"#,
            "\n",
            r#"{"timestamp":"2026-12-20T12:04:00Z","type":"event_msg","payload":{"type":"task_started","turn_id":"b"}}"#,
            "\n",
            r#"{"timestamp":"2026-12-20T12:00:23Z","type":"event_msg","payload":{"type":"task_complete","turn_id":"a"}}"#,
        ));
        assert_eq!(
            spans,
            HashMap::from([("a".to_owned(), Duration::from_secs(23))])
        );
    }

    #[test]
    fn reasoning_phase_extracts_latest_completed_heading() {
        assert_eq!(
            extract_reasoning_phase("**Checking activity.rs**\nDetails\n**Checking changes.rs**"),
            Some("Checking changes.rs".into())
        );
        assert_eq!(extract_reasoning_phase("**Checking"), None);
        assert_eq!(extract_reasoning_phase("Plain text"), None);
        assert_eq!(extract_server_phase(&json!({"phase": "final_answer"})), None);
        assert_eq!(
            extract_server_phase(&json!({"statusText": "Checking diff…"})),
            Some("Checking diff…".into())
        );
    }

    #[test]
    fn interrupted_status_suppressed_for_active_or_answered_turns() {
        let mut active_chat = Chat::default();
        active_chat.info.active = true;
        active_chat.merge_older(&json!({"data": [{
            "id": "live",
            "status": "interrupted",
            "items": [{"id": "u", "type": "userMessage", "content": [{"type": "text", "text": "Hi"}]}]
        }]}));
        assert!(!active_chat.messages.iter().any(|m| m.text == "Turn interrupted"));

        let mut answered = Chat::default();
        answered.merge_older(&json!({"data": [{
            "id": "done",
            "status": "interrupted",
            "items": [
                {"id": "u", "type": "userMessage", "content": [{"type": "text", "text": "Hi"}]},
                {"id": "a", "type": "agentMessage", "phase": "final_answer", "text": "Done."}
            ]
        }]}));
        assert!(!answered.messages.iter().any(|m| m.text == "Turn interrupted"));
        assert!(answered.completed_turns.contains_key("done"));

        let mut real = Chat::default();
        real.merge_older(&json!({"data": [{
            "id": "stop",
            "status": "interrupted",
            "items": [{"id": "u", "type": "userMessage", "content": [{"type": "text", "text": "Hi"}]}]
        }]}));
        assert!(real.messages.iter().any(|m| m.text == "Turn interrupted"));
    }
}

pub const PASTED_TEXT_PREFIX: &str = "pasted-text-";
const MAX_PASTED_TEXT_INLINE_BYTES: u64 = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PastedTextBlock {
    pub name: String,
    pub path: String,
    pub body: String,
    pub truncated: bool,
}

/// Extract `Pasted text (<name>): ... Referenced local file: <path>` blocks
/// from a sent user message so the UI can render compact collapsible chips
/// while preserving the full payload sent to the model.
pub fn parse_pasted_text_blocks(raw: &str) -> (String, Vec<PastedTextBlock>) {
    const MARKER: &str = "Pasted text (";
    const TRUNC_SUFFIX: &str = ", preview truncated):";
    const PLAIN_SUFFIX: &str = "):";
    const REF_SEP: &str = "\n\nReferenced local file: ";

    let mut out = String::new();
    let mut blocks = Vec::new();
    let mut rest = raw;

    while let Some(pos) = rest.find(MARKER) {
        let before = &rest[..pos];
        let at_boundary = before.is_empty() || before.ends_with('\n');
        let after_marker = &rest[pos + MARKER.len()..];
        let header_end = after_marker.find('\n');
        let parsed = header_end.filter(|_| at_boundary).and_then(|nl| {
            let header = &after_marker[..nl];
            let (name, truncated) = if let Some(n) = header.strip_suffix(TRUNC_SUFFIX) {
                (n, true)
            } else if let Some(n) = header.strip_suffix(PLAIN_SUFFIX) {
                (n, false)
            } else {
                return None;
            };
            if !name.starts_with(PASTED_TEXT_PREFIX) || !name.to_ascii_lowercase().ends_with(".txt")
            {
                return None;
            }
            let content = &after_marker[nl + 1..];
            let ref_pos = content.find(REF_SEP)?;
            let mut body = &content[..ref_pos];
            if truncated {
                body = body.strip_suffix("\n…").unwrap_or(body);
            }
            let after_ref = &content[ref_pos + REF_SEP.len()..];
            let path_len = after_ref.find("\n\n").unwrap_or(after_ref.len());
            let path = after_ref[..path_len].trim();
            if path.is_empty() {
                return None;
            }
            let block = PastedTextBlock {
                name: name.to_owned(),
                path: path.to_owned(),
                body: body.to_owned(),
                truncated,
            };
            let next_rest = &after_ref[path_len..];
            Some((block, next_rest))
        });
        if let Some((block, next_rest)) = parsed {
            out.push_str(before.trim_end_matches('\n'));
            blocks.push(block);
            let trimmed_next = next_rest.trim_start_matches('\n');
            if !out.is_empty() && !trimmed_next.is_empty() {
                out.push_str("\n\n");
            }
            rest = trimmed_next;
        } else {
            let step = pos + MARKER.len();
            out.push_str(&rest[..step]);
            rest = &rest[step..];
        }
    }
    out.push_str(rest);
    if blocks.is_empty() {
        return (raw.to_owned(), blocks);
    }
    (out.trim().to_owned(), blocks)
}

/// Extract standalone `Referenced local file: <path>` lines from a user message
/// (with or without leading blank lines) so the UI renders clean file cards instead
/// of raw path text.
pub fn parse_referenced_files(raw: &str) -> (String, Vec<String>) {
    const PREFIX: &str = "Referenced local file: ";
    let mut kept = Vec::new();
    let mut files = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(path) = trimmed.strip_prefix(PREFIX) {
            let clean = path.trim();
            if !clean.is_empty() {
                files.push(clean.to_owned());
                continue;
            }
        }
        kept.push(line);
    }
    if files.is_empty() {
        return (raw.to_owned(), files);
    }
    (kept.join("\n").trim().to_owned(), files)
}

/// Human-friendly title for display only (keeps raw server title intact for RPCs).
pub fn display_thread_title(raw: &str) -> String {
    let (body, files) = parse_referenced_files(raw);
    if files.is_empty() {
        return raw.to_owned();
    }
    if !body.is_empty() {
        return body;
    }
    let first = Path::new(&files[0])
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or(&files[0]);
    if files.len() > 1 {
        format!("{first} (+{})", files.len() - 1)
    } else {
        first.to_owned()
    }
}

pub fn is_pasted_text_path(path: &str) -> bool {
    let p = Path::new(path);
    let ext_ok = p
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("txt"));
    let stem_ok = p
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.starts_with(PASTED_TEXT_PREFIX));
    ext_ok && stem_ok
}

fn read_pasted_text_block(file: &str) -> Option<String> {
    let path = Path::new(file);
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("pasted-text.txt");
    let handle = fs::File::open(path).ok()?;
    let limit = MAX_PASTED_TEXT_INLINE_BYTES;
    let mut buf = Vec::new();
    handle.take(limit + 1).read_to_end(&mut buf).ok()?;
    let truncated = buf.len() as u64 > limit;
    if truncated {
        buf.truncate(limit as usize);
        while !buf.is_empty() && std::str::from_utf8(&buf).is_err() {
            buf.pop();
        }
    }
    let body = String::from_utf8_lossy(&buf);
    if truncated {
        Some(format!(
            "Pasted text ({name}, preview truncated):\n{body}\n…\n\nReferenced local file: {file}"
        ))
    } else {
        Some(format!(
            "Pasted text ({name}):\n{body}\n\nReferenced local file: {file}"
        ))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Draft {
    pub text: String,
    pub files: Vec<String>,
    pub skills: Vec<(String, String)>,
}
impl Draft {
    pub fn empty(&self) -> bool {
        self.text.trim().is_empty() && self.files.is_empty() && self.skills.is_empty()
    }
    pub fn input(&self) -> Value {
        let mut content = vec![];
        let mut text = self.text.trim().to_string();
        for file in &self.files {
            let ext = Path::new(file)
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if matches!(
                ext.as_str(),
                "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp"
            ) {
                content.push(json!({"type":"localImage","path":file}));
            } else if matches!(ext.as_str(), "wav" | "mp3" | "m4a" | "ogg" | "flac") {
                content.push(json!({"type":"localAudio","path":file}));
            } else if is_pasted_text_path(file) {
                if let Some(block) = read_pasted_text_block(file) {
                    if !text.is_empty() {
                        text.push_str("\n\n");
                    }
                    text.push_str(&block);
                } else {
                    if !text.is_empty() {
                        text.push_str("\n\n");
                    }
                    text.push_str(&format!("Referenced local file: {file}"));
                }
            } else {
                if !text.is_empty() {
                    text.push_str("\n\n");
                }
                text.push_str(&format!("Referenced local file: {file}"))
            }
        }
        let mut mention_prefixes = Vec::new();
        let mut thread_refs = Vec::new();
        for (name, path) in &self.skills {
            if path.starts_with("mcp://") || path.starts_with("agent://") {
                let tok = format!("@{name}");
                if !text.split_whitespace().any(|w| w == tok)
                    && !mention_prefixes.contains(&tok)
                {
                    mention_prefixes.push(tok);
                }
            } else if let Some(tid) = path.strip_prefix("thread://") {
                thread_refs.push(format!("Referenced chat \"{name}\" (codex://threads/{tid})"));
            }
        }
        if !mention_prefixes.is_empty() {
            let prefix = mention_prefixes.join(" ");
            if text.is_empty() {
                text = prefix;
            } else {
                text = format!("{prefix} {text}");
            }
        }
        for tref in thread_refs {
            if text.is_empty() {
                text = tref;
            } else {
                text.push_str(&format!("\n\n{tref}"));
            }
        }
        if !text.is_empty() {
            content.insert(0, json!({"type":"text","text":text,"text_elements":[]}))
        }
        for (name, path) in &self.skills {
            if path.starts_with("mcp://")
                || path.starts_with("agent://")
                || path.starts_with("thread://")
            {
                continue;
            }
            let kind = if path.starts_with("app://") || path.starts_with("plugin://") {
                "mention"
            } else {
                "skill"
            };
            content.push(json!({"type":kind,"name":name,"path":path}))
        }
        Value::Array(content)
    }
}
#[derive(Debug)]
pub struct Question {
    pub form: Option<Form>,
    pub id: Value,
    pub method: String,
    pub params: Value,
    pub index: usize,
    pub answers: HashMap<String, Value>,
}
impl Question {
    pub fn item(&self) -> &Value {
        &self.params["questions"][self.index]
    }
    pub fn describe(&self) -> (String, String) {
        let p = &self.params;
        let server = s(p, "serverName");
        let name = if server.is_empty() {
            "Connected tool"
        } else {
            server
        };
        let message = if !s(p, "message").is_empty() {
            s(p, "message")
        } else {
            s(p, "description")
        };
        (format!("{name} needs your input"), message.into())
    }
    pub fn decision(&self, yes: bool) -> Value {
        match self.method.as_str() {
            "execCommandApproval" | "applyPatchApproval" => {
                json!({"decision":if yes{"approved"}else{"denied"}})
            }
            "item/permissions/requestApproval" => {
                json!({"permissions":if yes{self.params["permissions"].clone()}else{json!({})},"scope":"turn"})
            }
            "item/tool/requestUserInput" => json!({"answers":self.answers}),
            "mcpServer/elicitation/request" => {
                if yes && self.can_accept() {
                    json!({"action":"accept","content":self.form.as_ref().map(|f|&f.values),"_meta":null})
                } else {
                    json!({"action":"decline","content":null,"_meta":null})
                }
            }
            "item/commandExecution/requestApproval"
                if !yes
                    && !list(&self.params, "availableDecisions").is_empty()
                    && !list(&self.params, "availableDecisions")
                        .iter()
                        .any(|d| d == "decline") =>
            {
                json!({"decision":"cancel"})
            }
            _ => json!({"decision":if yes{"accept"}else{"decline"}}),
        }
    }
}
pub type RequestKey = (String, Value, usize);

#[derive(Debug, Clone)]
pub struct Submission {
    pub speed: Option<String>,
    pub model: String,
    pub effort: String,
    pub cwd: String,
    pub access: Access,
    pub planning: Option<bool>,
}
#[derive(Debug, Default, Clone)]
pub struct Goal {
    pub objective: String,
    pub status: String,
    pub tokens: u64,
    pub seconds: u64,
    pub budget: Option<u64>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Temporary {
    Scratch,
    Side { parent: String, number: u32 },
}
#[derive(Debug, Default)]
pub struct Chat {
    pub answers: replies::Answers,
    pub speed: speed::Choice,
    pub suggestion: crate::session::Suggestion,
    pub temporary: Option<Temporary>,
    pub timeline_revision: u64,
    pub history_generation: u64,
    pub draft_id: String,
    pub preparing_plan: bool,
    pub review_turn: bool,
    pub pending_review: Option<Value>,
    pub queue: Queue,
    pub planning: Option<bool>,
    pub goal_mode: bool,
    pub goal: Option<Goal>,
    pub goal_pending: bool,
    pub goal_version: u64,
    pub goal_error: Option<String>,
    pub submission: Option<Submission>,
    pub last_finished: Option<String>,
    pub visible_messages: usize,
    pub info: Thread,
    pub messages: Vec<Message>,
    pub draft: Draft,
    pub sending: Option<Draft>,
    pub last_sent_draft: Option<Draft>,
    pub last_failed_draft: Option<Draft>,
    pub pending_retry: Option<Instant>,
    pub auto_retry_count: u8,
    pub loaded: bool,
    pub loading: bool,
    pub history_error: Option<bool>,
    pub resumed: bool,
    pub older: Option<String>,
    pub turn: Option<String>,
    pub live_phase: Option<String>,
    pub started: Option<Instant>,
    pub work_started: Option<(String, Instant)>,
    pub completed_turns: HashMap<String, Option<Duration>>,
    pub rollout_meta: Option<HashMap<String, TurnMeta>>,
    pub access: Access,
    pub requests: VecDeque<Question>,
    pub expanded: HashSet<String>,
    pub diff: String,
    pub usage: (u64, u64),
    pub notice: Option<String>,
    pub plan: Vec<(String, bool)>,
    pub cancel_requested: bool,
    pub unread: bool,
    pub scroll_y: f32,
    pub auto_scroll: bool,
    pub draft_version: u64,
}
impl Chat {
    pub fn side_parent(&self) -> Option<&str> {
        match &self.temporary {
            Some(Temporary::Side { parent, .. }) => Some(parent),
            _ => None,
        }
    }
    pub fn update_goal(&mut self, v: &Value) {
        self.goal_version = self.goal_version.wrapping_add(1);
        self.goal_error = None;
        self.goal = (!v.is_null() && !s(v, "objective").is_empty()).then(|| Goal {
            objective: s(v, "objective").into(),
            status: s(v, "status").into(),
            tokens: v["tokensUsed"].as_u64().unwrap_or(0),
            seconds: v["timeUsedSeconds"].as_u64().unwrap_or(0),
            budget: v["tokenBudget"].as_u64(),
        })
    }
    pub fn new(info: Thread) -> Self {
        Self {
            info,
            draft_id: uuid::Uuid::new_v4().to_string(),
            auto_scroll: true,
            visible_messages: 80,
            ..Self::default()
        }
    }
    pub fn busy(&self) -> bool {
        self.sending.is_some()
            || self.turn.is_some()
            || self.pending_review.is_some()
            || self.queue.dispatching
    }
    pub fn push(&mut self, m: Message) {
        self.timeline_revision += 1;
        if let Some(old) = self
            .messages
            .iter_mut()
            .rev()
            .find(|v| v.id == m.id && !m.id.is_empty())
        {
            let mut m = m;
            m.output_revision = old.output_revision.wrapping_add(1);
            if m.detail.is_empty() {
                m.detail = std::mem::take(&mut old.detail)
            }
            if m.questions.is_empty() && m.role == Role::Agent {
                m.questions = std::mem::take(&mut old.questions)
            }
            if m.timestamp.is_none() {
                m.timestamp = old.timestamp
            }
            if m.tokens.is_none() {
                m.tokens = old.tokens
            }
            *old = m
        } else {
            self.messages.push(m)
        }
    }
    pub fn delta(&mut self, id: &str, role: Role, delta: &str) {
        self.timeline_revision += 1;
        if let Some(msg) = self.messages.iter_mut().rev().find(|m| m.id == id) {
            if role == Role::Tool {
                msg.append_output(delta)
            } else {
                msg.text.push_str(delta)
            }
        } else if role != Role::Tool {
            self.messages.push(Message::new(id, role, delta))
        }
    }
    pub fn timeline(
        &self,
        start: usize,
        show_work: bool,
        reveal: Option<usize>,
    ) -> Vec<TimelineRow<'_>> {
        self.timeline_with_retaining(start, show_work, reveal, |_| false)
    }
    pub fn timeline_with_retaining(
        &self,
        mut start: usize,
        show_work: bool,
        reveal: Option<usize>,
        keep_open: impl Fn(&str) -> bool,
    ) -> Vec<TimelineRow<'_>> {
        let messages = &self.messages;
        if let Some(turn) = messages.get(start).and_then(Message::turn_id)
            && self.completed_turns.contains_key(turn)
        {
            while start > 0 && messages[start - 1].turn_id() == Some(turn) {
                start -= 1;
            }
        }
        let runs = timeline_runs(messages, start, show_work);
        let mut rows = Vec::new();
        for group in
            runs.chunk_by(|a, b| messages[a.start].turn_id() == messages[b.start].turn_id())
        {
            let turn = messages[group[0].start].turn_id();
            let completed = turn
                .filter(|id| Some(*id) != self.turn.as_deref())
                .and_then(|id| self.completed_turns.get(id).map(|elapsed| (id, *elapsed)));
            if let Some((turn, elapsed)) = completed
                && let Some(final_answer) = group.iter().rfind(|r| messages[r.start].is_answer())
            {
                let is_step = |range: &Range<usize>| {
                    range != final_answer
                        && matches!(
                            messages[range.start].role,
                            Role::Agent | Role::Plan | Role::Tool | Role::Reasoning
                        )
                };
                let steps: Vec<_> = group.iter().filter(|r| is_step(r)).cloned().collect();
                for range in group.iter().filter(|r| !is_step(r)) {
                    let answer = range == final_answer;
                    if answer && !steps.is_empty() {
                        let expanded = self.expanded.contains(&format!("turn-work/{turn}"))
                            || reveal.is_some_and(|i| steps.iter().any(|step| step.contains(&i)));
                        rows.push(TimelineRow::Work {
                            turn,
                            expanded,
                            elapsed,
                        });
                        if expanded || keep_open(turn) {
                            rows.extend(
                                steps
                                    .iter()
                                    .cloned()
                                    .map(|step| TimelineRow::Message(step, false)),
                            );
                        }
                    }
                    rows.push(TimelineRow::Message(range.clone(), answer));
                }
            } else {
                rows.extend(group.iter().cloned().map(|r| TimelineRow::Message(r, false)));
            }
        }
        rows
    }
    pub fn merge_older(&mut self, resp: &Value) {
        self.timeline_revision += 1;
        let mut more = Vec::new();
        let mut seen: HashSet<_> = self.messages.iter().map(|m| m.id.clone()).collect();
        let mut running: HashMap<_, _> = self
            .messages
            .iter()
            .enumerate()
            .filter(|(_, m)| m.running)
            .map(|(i, m)| (m.id.clone(), i))
            .collect();
        let turns = list(resp, "data");
        for (idx_from_newest, turn) in turns.iter().enumerate().rev() {
            let turn_id = s(turn, "id");
            let status = s(turn, "status");
            let interrupted_id = (!turn_id.is_empty()).then(|| format!("interrupted-{turn_id}"));
            let meta = if !turn_id.is_empty() {
                self.rollout_meta
                    .get_or_insert_with(|| local_rollout_meta(&self.info).unwrap_or_default())
                    .get(turn_id)
                    .copied()
            } else {
                None
            };
            let turn_started = timestamp_ms(&turn["startedAt"])
                .or_else(|| timestamp_ms(&turn["createdAt"]))
                .or_else(|| turn["startedAtMs"].as_i64())
                .or_else(|| meta.and_then(|m| m.started_ms));
            let turn_completed = timestamp_ms(&turn["completedAt"])
                .or_else(|| timestamp_ms(&turn["timestamp"]))
                .or_else(|| turn["completedAtMs"].as_i64())
                .or_else(|| meta.and_then(|m| m.completed_ms));
            let turn_tokens = turn["usage"]["totalTokens"]
                .as_u64()
                .or_else(|| turn["tokenUsage"]["last"]["totalTokens"].as_u64())
                .or_else(|| turn["tokenUsage"]["totalTokens"].as_u64())
                .filter(|n| *n > 0)
                .or_else(|| meta.and_then(|m| m.tokens));
            if !turn_id.is_empty() {
                let entry = self
                    .rollout_meta
                    .get_or_insert_with(HashMap::new)
                    .entry(turn_id.to_owned())
                    .or_default();
                if entry.started_ms.is_none() {
                    entry.started_ms = turn_started;
                }
                if entry.completed_ms.is_none() {
                    entry.completed_ms = turn_completed;
                }
                parse_usage_into(&turn["tokenUsage"]["last"], entry);
                parse_usage_into(&turn["usage"], entry);
                if entry.tokens.is_none() {
                    entry.tokens = turn_tokens;
                }
            }
            if !turn_id.is_empty() && status == "completed" {
                let duration = self.completed_turns.entry(turn_id.to_owned()).or_default();
                if duration.is_none() {
                    *duration = work_duration(turn).or_else(|| meta.and_then(|m| m.elapsed));
                }
            }
            let mut turn_has_final_answer = false;
            let mut turn_has_running = false;
            let mut turn_items = Vec::new();
            for item in list(turn, "items") {
                if let Some(mut msg) = Message::parse(item) {
                    if msg.is_answer() && s(item, "phase") == "final_answer" {
                        turn_has_final_answer = true;
                    }
                    if msg.running {
                        turn_has_running = true;
                    }
                    if msg.timestamp.is_none() {
                        msg.timestamp = if msg.role == Role::User {
                            turn_started.or(turn_completed)
                        } else {
                            turn_completed.or(turn_started)
                        };
                    }
                    msg.id = item_key(turn_id, &msg.id);
                    turn_items.push(msg);
                }
            }
            if let Some(tokens) = turn_tokens
                && let Some(answer) = turn_items.iter_mut().rev().find(|m| m.is_answer())
                && answer.tokens.is_none()
            {
                answer.tokens = Some(tokens);
            }
            for msg in turn_items {
                if !msg.running
                    && let Some(i) = running.remove(&msg.id)
                {
                    self.messages[i] = msg;
                    continue;
                }
                if msg.id.is_empty() || seen.insert(msg.id.clone()) {
                    more.push(msg)
                }
            }
            if let Some(id) = &interrupted_id
                && (matches!(status, "completed" | "inProgress") || turn_has_final_answer)
            {
                self.messages.retain(|m| &m.id != id);
            }
            if status == "failed" {
                let err = s(&turn["error"], "message");
                if !err.is_empty() {
                    let id = format!("failed-{turn_id}");
                    if seen.insert(id.clone()) {
                        more.push(Message::new(&id, Role::Error, err))
                    }
                }
            } else if status == "interrupted" {
                if turn_has_final_answer || self.completed_turns.contains_key(turn_id) {
                    if !turn_id.is_empty() {
                        let duration = self.completed_turns.entry(turn_id.to_owned()).or_default();
                        if duration.is_none() {
                            *duration = work_duration(turn);
                        }
                    }
                } else if self.turn.as_deref() == Some(turn_id)
                    || (idx_from_newest == 0 && (self.info.active || turn_has_running))
                {
                    // Active or in-flight turn reported transiently as interrupted.
                } else if let Some(id) = interrupted_id
                    && seen.insert(id.clone())
                {
                    more.push(Message::new(&id, Role::Info, "Turn interrupted"))
                }
            }
        }
        if self.loaded {
            self.visible_messages += more.len()
        }
        more.append(&mut self.messages);
        self.messages = more;
        self.older = resp["nextCursor"].as_str().map(Into::into);
        self.loaded = true;
        self.loading = false;
    }
    pub fn restore_draft(&mut self, mut d: Draft) {
        if !self.draft.empty() {
            d.text.push_str(&format!("\n{}", self.draft.text));
            d.files.append(&mut self.draft.files);
            d.skills.append(&mut self.draft.skills);
        }
        self.draft = d;
        self.draft_version += 1;
    }
    pub fn reset_queue(&mut self) {
        if let Some(draft) = self.queue.reset() {
            self.restore_draft(draft);
            self.notice =
                Some("Delivery was not confirmed. Check the queue before sending again.".into())
        }
    }
    pub fn fail(&mut self, msg: String) {
        self.notice = Some(msg);
        self.preparing_plan = false;
        self.submission = None;
        self.pending_review = None;
        if !self.answers.sending.is_empty() {
            self.answers.sending.clear();
            self.sending = None;
        } else if let Some(d) = self.sending.take() {
            self.last_failed_draft = Some(d.clone());
            self.restore_draft(d)
        } else if let Some(d) = self.last_sent_draft.clone() {
            self.last_failed_draft = Some(d);
        }
        if self.turn.is_none() {
            self.started = None
        }
        self.cancel_requested = false;
        self.loading = false;
    }
}

#[cfg(test)]
mod draft_tests {
    use super::Draft;

    #[test]
    fn draft_input_serializes_inline_plugin_skill_mcp_and_agent_mentions() {
        let draft = Draft {
            text: "check layout".into(),
            files: vec![],
            skills: vec![
                ("Browser".into(), "plugin://browser@openai-bundled".into()),
                ("context-mode".into(), "mcp://context-mode".into()),
                ("junior".into(), "agent://junior".into()),
                ("Полировать UI".into(), "thread://thr_42".into()),
                ("humanizer-ru".into(), r"D:\skills\humanizer-ru\SKILL.md".into()),
            ],
        };
        let arr = draft.input();
        let items = arr.as_array().unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0]["type"], "text");
        assert_eq!(
            items[0]["text"],
            "@context-mode @junior check layout\n\nReferenced chat \"Полировать UI\" (codex://threads/thr_42)"
        );
        assert_eq!(items[1]["type"], "mention");
        assert_eq!(items[1]["path"], "plugin://browser@openai-bundled");
        assert_eq!(items[2]["type"], "skill");
        assert_eq!(items[2]["name"], "humanizer-ru");
    }
}
