//! Composer completions. Results are bound to a byte range and a chat, so
//! keyboard and mouse acceptance cannot attach an old result to another draft.
use super::*;
use std::ops::Range;
#[derive(Clone, PartialEq, Eq, Debug)]
struct Trigger {
    channel: char,
    query: String,
    span: Range<usize>,
}
fn trigger(text: &str, caret: usize) -> Option<Trigger> {
    let before = text.get(..caret)?;
    if text
        .get(caret..)?
        .chars()
        .next()
        .is_some_and(|ch| !ch.is_whitespace())
    {
        return None;
    }
    let word = before.split_whitespace().next_back()?;
    if !before.ends_with(word) {
        return None;
    }
    let start = before.len() - word.len();
    let channel = word.chars().next()?;
    let query = word.get(1..)?;
    if !matches!(channel, '@' | '$' | '/') || query.len() > 128 {
        return None;
    }
    if channel == '/'
        && (!text[..start].trim().is_empty()
            || !text[caret..].trim().is_empty()
            || query.contains(['/', '\\']))
    {
        return None;
    }
    if channel == '$' && query.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(Trigger {
        channel,
        query: query.into(),
        span: start..caret,
    })
}
#[derive(Clone)]
enum Pick {
    Command(&'static str),
    Prompt(String),
    File(String),
    Mention(String, String),
    Agent(String),
    Thread(String, String),
    AttachFiles,
    AttachAppshot(isize, String),
    ToggleGoal,
    TogglePlan,
    OpenSketch,
    SearchFiles,
}
#[derive(Clone)]
struct Candidate {
    section: &'static str,
    label: String,
    detail: String,
    right: String,
    right_kbd: bool,
    icon: Option<(&'static str, Option<u32>)>,
    plugin_icon: Option<(String, Option<String>, Option<u32>)>,
    appshot_icon: Option<std::sync::Arc<RenderImage>>,
    pick: Pick,
}
#[derive(Default)]
pub(super) struct Completions {
    trigger: Option<Trigger>,
    selected: usize,
    serial: u64,
    scroll: ScrollHandle,
    project: String,
    prompts: Vec<prompts::PromptTemplate>,
}
impl Completions {
    pub(super) fn close(&mut self) {
        self.trigger = None;
        self.serial = self.serial.wrapping_add(1);
        self.selected = 0
    }
}
const COMMANDS: &[(&str, &str, &str)] = &[
    ("/plan", "Toggle Plan mode", "list-checks"),
    ("/model", "Choose a model", "sparkles"),
    (
        "/permissions",
        "Change access for this chat",
        "shield-check",
    ),
    ("/goal", "Manage a chat goal", "target"),
    ("/skills", "Browse available skills", "blocks"),
    ("/plugins", "Choose an app or plugin", "puzzle"),
    ("/diff", "Review project changes", "git-branch"),
    ("/review", "Ask Codex to review code", "scan-search"),
    ("/files", "Open project files", "folder"),
    (
        "/agents",
        "View subagents in this conversation",
        "users-round",
    ),
    ("/mcp", "View MCP servers", "server"),
    ("/browser", "Open the browser", "globe"),
    ("/terminal", "Open the terminal", "square-terminal"),
    ("/status", "View context usage", "circle-dashed"),
    ("/compact", "Compact this conversation", "minimize-2"),
    ("/fork", "Fork this conversation", "git-fork"),
    ("/clear", "Start a chat in this folder", "square-pen"),
    ("/new", "Start a new chat", "square-plus"),
    ("/settings", "Open settings", "settings"),
    ("/help", "See keyboard shortcuts", "keyboard"),
];
impl Desktop {
    pub(super) fn expand_slash_prompt(&mut self, raw: &str) -> Option<(String, bool)> {
        let trimmed = raw.trim();
        let rest_start = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
        let first = &trimmed[..rest_start];
        if !first.starts_with('/') || first.len() < 2 || first[1..].contains(['/', '\\']) {
            return None;
        }
        let name = first[1..].to_ascii_lowercase();
        if prompts::is_builtin_collision(&name, COMMANDS) {
            return None;
        }
        let args = trimmed[rest_start..].trim();
        let cwd = self.cwd();
        let loaded = prompts::load_prompts(&cwd);
        let tpl = loaded.into_iter().find(|p| p.name == name)?;
        let keep_in_composer = args.is_empty() && tpl.body.contains("$ARGUMENTS");
        let expanded = prompts::substitute_arguments(&tpl.body, args);
        Some((expanded, keep_in_composer))
    }

    pub(super) fn run_command(&mut self, cmd: &str, w: &mut Win, cx: &mut Cx) -> bool {
        let (width, height) = self.last_bounds;
        self.click_xy = (
            width * 0.5,
            if self.session.is_new() {
                height * 0.5
            } else {
                height - 85.
            },
        );
        self.complete.close();
        match cmd {
            "/new" => self.new_chat(String::new(), w, cx),
            "/clear" => self.new_chat(self.chat().info.cwd.clone(), w, cx),
            "/compact" => self.session.compact(),
            "/fork" => self.session.fork(),
            "/skills" => self.show_modal(Modal::Skills, w, cx),
            "/plugins" | "/apps" => self.show_modal(Modal::Plugins, w, cx),
            "/plan" => self.toggle_planning(w, cx),
            "/goal" => self.show_modal(Modal::Goal, w, cx),
            "/model" => self.popup(Menu::Models),
            "/permissions" => self.popup(Menu::ComposerAccess),
            "/review" => self.popup(Menu::ReviewTarget),
            "/agents" => self.open_panel(Panel::Agents, w, cx),
            "/mcp" => {
                self.show_modal(Modal::Settings, w, cx);
                self.select_page(settings::Page::Mcp, cx)
            }
            "/diff" => self.open_panel(Panel::Review, w, cx),
            "/browser" => self.open_panel(Panel::Browser, w, cx),
            "/terminal" => self.open_panel(Panel::Terminal, w, cx),
            "/files" => self.open_panel(Panel::Files, w, cx),
            "/status" => self.popup(Menu::Usage),
            "/help" => self.open_keys(w, cx),
            "/settings" => self.show_modal(Modal::Settings, w, cx),
            _ => return false,
        }
        true
    }
    pub(super) fn update_completions(&mut self, w: &mut Win, cx: &mut Cx) {
        let field = self.editor.read(cx);
        let next = if field.is_composing() {
            None
        } else {
            trigger(self.chat().draft.text.as_str(), field.cursor())
        };
        if self.complete.trigger == next {
            return;
        }
        let prior = self.complete.trigger.as_ref().map(|t| t.channel);
        self.complete.close();
        let Some(input) = next else { return };
        let root = self.chat().info.cwd.clone();
        let query = input.query.clone();
        let serial = self.complete.serial;
        self.complete.scroll = ScrollHandle::new();
        let channel = input.channel;
        self.complete.trigger = Some(input);
        if channel == '/' {
            if prior != Some('/') || self.complete.project != root {
                self.complete.project = root.clone();
                self.complete.prompts = prompts::load_prompts(&root);
            }
            return;
        }
        if !self.session.ready {
            return;
        }
        if channel == '@' && prior != Some('@') {
            if !self.session.client.is_fixture() {
                let icon_px = (16. * self.last_scale.max(1.)).round().clamp(16., 48.) as u32;
                self.appshot = appshot::detect_target(icon_px);
                if self.session.plugins.is_empty()
                    || self.session.extensions.agents.is_empty()
                {
                    self.session.merge_local_extensions();
                }
            }
            if !self.session.catalog.loading_apps
                && !self.session.catalog.loading_plugins
                && self.session.plugins.is_empty()
                && self.session.catalog.apps.is_empty()
            {
                self.session.plugins()
            }
        }
        if (prior != Some(channel) || self.complete.project != root)
            && (!self.session.catalog.loading_skills || self.complete.project != root)
        {
            self.complete.project = root.clone();
            self.session.skills();
        }
        if channel == '@' && !root.is_empty() && !query.is_empty() {
            let key = self.session.active.clone();
            cx.spawn_in(w, async move |weak, ctx| {
                ctx.background_executor()
                    .timer(Duration::from_millis(130))
                    .await;
                let _ = weak.update(ctx, |t, cx| {
                    if t.complete.serial == serial
                        && t.session.active == key
                        && t.chat().info.cwd == root
                    {
                        t.session.match_files(&root, &query);
                        cx.notify()
                    }
                });
            })
            .detach()
        }
    }
    fn candidates(&self) -> Vec<Candidate> {
        let Some(trigger) = &self.complete.trigger else {
            return vec![];
        };
        let q = trigger.query.to_lowercase();
        let mut items = Vec::new();
        let matches = |s: &str| q.is_empty() || s.to_lowercase().contains(&q);
        if trigger.channel == '/' {
            for &(command, detail, icon) in COMMANDS {
                if self.session.is_new() && matches!(command, "/fork" | "/compact" | "/goal") {
                    continue;
                }
                if matches(command) || matches(detail) {
                    items.push(Candidate {
                        section: "",
                        label: command.into(),
                        detail: detail.into(),
                        right: String::new(),
                        right_kbd: false,
                        icon: Some((icon, None)),
                        plugin_icon: None,
                        appshot_icon: None,
                        pick: Pick::Command(command),
                    })
                }
            }
            items.sort_by_key(|c| !c.label[1..].starts_with(&q));
            let mut prompt_items = Vec::new();
            for tpl in &self.complete.prompts {
                let cmd_label = format!("/{}", tpl.name);
                if matches(&cmd_label)
                    || matches(&tpl.title)
                    || matches(&tpl.description)
                {
                    let collides = prompts::is_builtin_collision(&tpl.name, COMMANDS);
                    let detail = if collides {
                        format!("[коллизия] {}", tpl.description)
                    } else if tpl.title != tpl.name && !tpl.description.is_empty() {
                        format!("{} — {}", tpl.title, tpl.description)
                    } else {
                        tpl.description.clone()
                    };
                    let right = if collides {
                        "конфликт"
                    } else if tpl.is_project {
                        "проект"
                    } else {
                        "шаблон"
                    };
                    prompt_items.push(Candidate {
                        section: "Шаблоны",
                        label: cmd_label,
                        detail,
                        right: right.into(),
                        right_kbd: false,
                        icon: Some((if collides { "triangle-alert" } else { "file-text" }, None)),
                        plugin_icon: None,
                        appshot_icon: None,
                        pick: Pick::Prompt(tpl.body.clone()),
                    });
                }
            }
            prompt_items.sort_by_key(|c| !c.label[1..].starts_with(&q));
            items.extend(prompt_items);
            return items;
        }
        if trigger.channel == '@' {
            // Section 1: Добавить (1:1 with official Codex @ / + menu)
            let files_title = tr("Файлы и папки");
            if matches(files_title) || matches("files") {
                items.push(Candidate {
                    section: "Добавить",
                    label: files_title.into(),
                    detail: String::new(),
                    right: self.hint("Ctrl+U"),
                    right_kbd: true,
                    icon: Some(("paperclip", None)),
                    plugin_icon: None,
                    appshot_icon: None,
                    pick: Pick::AttachFiles,
                });
            }
            if let Some(app) = &self.appshot {
                let app_label = format!("{} {}", tr("Прикрепить"), app.name);
                if matches(&app_label) || matches(&app.name) || matches("attach") {
                    items.push(Candidate {
                        section: "Добавить",
                        label: app_label,
                        detail: String::new(),
                        right: String::new(),
                        right_kbd: false,
                        icon: Some(("monitor", None)),
                        plugin_icon: None,
                        appshot_icon: app.icon.clone(),
                        pick: Pick::AttachAppshot(app.hwnd, app.name.clone()),
                    });
                }
            }
            let goal_active = self.chat().goal_mode || self.chat().goal.is_some();
            let goal_title = tr("Цель");
            if matches(goal_title) || matches("goal") {
                items.push(Candidate {
                    section: "Добавить",
                    label: goal_title.into(),
                    detail: if goal_active {
                        tr("Четкая цель").into()
                    } else {
                        tr("Поставьте цель, к которой будете двигаться").into()
                    },
                    right: String::new(),
                    right_kbd: false,
                    icon: Some(("goal-target", goal_active.then_some(0x60a5fa))),
                    plugin_icon: None,
                    appshot_icon: None,
                    pick: Pick::ToggleGoal,
                });
            }
            let plan_on = self.chat().planning == Some(true);
            let plan_title = tr("Режим планирования");
            if matches(plan_title) || matches("plan") {
                items.push(Candidate {
                    section: "Добавить",
                    label: plan_title.into(),
                    detail: if plan_on {
                        tr("Выключить режим «План»").into()
                    } else {
                        tr("Включить режим «План»").into()
                    },
                    right: String::new(),
                    right_kbd: false,
                    icon: Some(("plan-lightbulb", plan_on.then_some(0x60a5fa))),
                    plugin_icon: None,
                    appshot_icon: None,
                    pick: Pick::TogglePlan,
                });
            }
            let sketch_title = tr("Рисовать");
            if matches(sketch_title) || matches("sketch") || matches("draw") {
                items.push(Candidate {
                    section: "Добавить",
                    label: sketch_title.into(),
                    detail: tr("Нарисовать эскиз").into(),
                    right: String::new(),
                    right_kbd: false,
                    icon: Some(("sketch-squiggle", Some(0x14b885))),
                    plugin_icon: None,
                    appshot_icon: None,
                    pick: Pick::OpenSketch,
                });
            }

            // Section 2: Плагины
            let mut ordered_plugins: Vec<_> = self
                .session
                .plugins
                .iter()
                .chain(&self.session.catalog.apps)
                .filter(|v| {
                    !v.name.eq_ignore_ascii_case("plan")
                        && (matches(&v.name)
                            || matches(&integrations::localized_plugin_name(&v.name))
                            || matches(&v.description))
                })
                .collect();
            ordered_plugins.sort_by_key(|m| {
                let rank = match m.name.to_ascii_lowercase().as_str() {
                    "browser" => 0u8,
                    "computer use" | "computer-use" => 1,
                    "visualize" => 2,
                    "context-mode" => 3,
                    "ponytail" => 4,
                    _ => 5,
                };
                (rank, m.name.to_lowercase())
            });
            for x in ordered_plugins {
                items.push(Candidate {
                    section: "Плагины",
                    label: integrations::localized_plugin_name(&x.name),
                    detail: x.description.clone(),
                    right: String::new(),
                    right_kbd: false,
                    icon: Some((
                        if x.path.starts_with("app://") {
                            "blocks"
                        } else {
                            integrations::plugin_icon(&x.name)
                        },
                        None,
                    )),
                    plugin_icon: (!x.path.starts_with("app://"))
                        .then(|| (x.name.clone(), x.icon_path.clone(), x.brand_color)),
                    appshot_icon: None,
                    pick: Pick::Mention(x.name.clone(), x.path.clone()),
                })
            }
            for srv in self.session.extensions.servers.iter().filter(|srv| {
                !self
                    .session
                    .plugins
                    .iter()
                    .any(|p| p.name.eq_ignore_ascii_case(&srv.name))
                    && matches(&srv.name)
            }) {
                let desc = if srv.tools.is_empty() {
                    tr(&srv.runtime).to_owned()
                } else {
                    format!("MCP · {} tools", srv.tools.len())
                };
                items.push(Candidate {
                    section: "Плагины",
                    label: srv.name.clone(),
                    detail: desc,
                    right: String::new(),
                    right_kbd: false,
                    icon: Some(("mcp-badge", Some(0xe08b26))),
                    plugin_icon: None,
                    appshot_icon: None,
                    pick: Pick::Mention(srv.name.clone(), format!("mcp://{}", srv.name)),
                });
            }

            // Section 3: Агенты (icon-free like official Codex)
            for agent in self
                .session
                .extensions
                .agents
                .iter()
                .filter(|a| matches(&a.id) || matches(&a.title) || matches(&a.description))
            {
                items.push(Candidate {
                    section: "Агенты",
                    label: agent.title.clone(),
                    detail: agent.description.clone(),
                    right: String::new(),
                    right_kbd: false,
                    icon: None,
                    plugin_icon: None,
                    appshot_icon: None,
                    pick: Pick::Agent(agent.id.clone()),
                })
            }

            // Section 4: Файлы и чаты (matching files + past chat sessions like official Codex)
            let results = &self.session.matches;
            let mut added_file_or_chat = false;
            if !q.is_empty()
                && results.query == trigger.query
                && results.root == self.chat().info.cwd
                && !results.files.is_empty()
            {
                for (rel, path) in results.files.iter().take(12) {
                    items.push(Candidate {
                        section: "Файлы и чаты",
                        label: file_name(path),
                        detail: rel.clone(),
                        right: String::new(),
                        right_kbd: false,
                        icon: Some(("file", None)),
                        plugin_icon: None,
                        appshot_icon: None,
                        pick: Pick::File(path.clone()),
                    });
                    added_file_or_chat = true;
                }
            }
            if !q.is_empty() {
                for thread in self
                    .session
                    .threads
                    .iter()
                    .filter(|t| {
                        t.id != self.session.active && !t.archived && matches(&t.title)
                    })
                    .take(10)
                {
                    let caption = thread.title.trim();
                    if caption.is_empty() {
                        continue;
                    }
                    items.push(Candidate {
                        section: "Файлы и чаты",
                        label: caption.to_owned(),
                        detail: String::new(),
                        right: String::new(),
                        right_kbd: false,
                        icon: Some(("message-circle", None)),
                        plugin_icon: None,
                        appshot_icon: None,
                        pick: Pick::Thread(thread.id.clone(), caption.to_owned()),
                    });
                    added_file_or_chat = true;
                }
            }
            if q.is_empty() && !added_file_or_chat {
                items.push(Candidate {
                    section: "Файлы и чаты",
                    label: String::new(),
                    detail: tr("Введите запрос для поиска файлов или чатов").into(),
                    right: String::new(),
                    right_kbd: false,
                    icon: None,
                    plugin_icon: None,
                    appshot_icon: None,
                    pick: Pick::SearchFiles,
                });
            }
            items.truncate(64);
            return items;
        }
        for skill in self.session.skills.iter().filter(|s| {
            matches(&s.name)
                || matches(&s.description)
                || matches(&crate::session::extensions::humanize_slug(&s.name))
        }) {
            let meta = self
                .session
                .extensions
                .skills
                .iter()
                .find(|inst| inst.path == skill.path);
            let nice_skill = meta
                .filter(|m| !m.title.is_empty())
                .map(|m| m.title.clone())
                .unwrap_or_else(|| crate::session::extensions::humanize_slug(&skill.name));
            let (display_label, source_right) = match meta {
                Some(m) if m.source == "Plugin" && !m.plugin.is_empty() => {
                    let (plug_short, market) =
                        m.plugin.split_once('@').unwrap_or((&m.plugin, ""));
                    let plug_title = crate::session::extensions::humanize_slug(plug_short);
                    let src = if market == "openai-bundled" || market == "openai-primary-runtime" {
                        tr("Встроенный").to_owned()
                    } else {
                        format!("{} {plug_title}", tr("Из"))
                    };
                    (format!("{plug_title}: {nice_skill}"), src)
                }
                Some(m) if m.source == "System" => (nice_skill, tr("Встроенный").to_owned()),
                Some(m) if m.source == "Project" => (nice_skill, tr("Проект").to_owned()),
                Some(m) if m.source == "Managed" => {
                    (nice_skill, tr("Установлено администратором").to_owned())
                }
                _ => (nice_skill, tr("Локальный файл").to_owned()),
            };
            items.push(Candidate {
                section: "",
                label: display_label,
                detail: skill.description.clone(),
                right: source_right,
                right_kbd: false,
                icon: Some(("skill-cube", None)),
                plugin_icon: None,
                appshot_icon: None,
                pick: Pick::Mention(skill.name.clone(), skill.path.clone()),
            })
        }
        if !q.is_empty() {
            items.sort_by_key(|c| {
                let v = c.label.trim_start_matches('$').to_lowercase();
                (v != q, !v.starts_with(&q))
            })
        } else if trigger.channel == '$' {
            items.sort_by_cached_key(|c| c.label.to_lowercase());
        }
        items.truncate(60);
        items
    }
    fn accept_candidate(&mut self, serial: u64, pick: Pick, w: &mut Win, cx: &mut Cx) {
        if serial != self.complete.serial {
            return;
        }
        let Some(active) = self.complete.trigger.clone() else {
            return;
        };
        let input = self.editor.read(cx);
        if input.is_composing() || trigger(&input.value(), input.cursor()) != Some(active.clone()) {
            self.complete.close();
            return;
        }
        if let Pick::File(ref path) = pick {
            let root = PathBuf::from(self.cwd());
            let file = Path::new(path);
            if !file.is_file()
                || !root
                    .canonicalize()
                    .ok()
                    .zip(file.canonicalize().ok())
                    .is_some_and(|(r, p)| p.starts_with(r))
            {
                self.session.chat_mut().notice =
                    Some("This file is no longer in the project.".into());
                self.complete.close();
                return;
            }
        }
        self.complete.close();
        self.editor.update(cx, |s, c| {
            s.set_selected_range(active.span, c);
            s.replace("", w, c);
            s.focus(w, c)
        });
        self.session.chat_mut().draft.text = self.editor.read(cx).value().to_string();
        match pick {
            Pick::Command(cmd) => {
                self.run_command(cmd, w, cx);
            }
            Pick::Prompt(body) => {
                self.editor.update(cx, |s, c| {
                    s.replace(&body, w, c);
                    s.focus(w, c)
                });
                self.session.chat_mut().draft.text = self.editor.read(cx).value().to_string();
            }
            Pick::Mention(name, path) => {
                let items = &mut self.session.chat_mut().draft.skills;
                if !items.iter().any(|x| x.1 == path) {
                    items.push((name, path))
                }
            }
            Pick::Agent(id) => {
                self.insert_agent_mention(&id, w, cx);
            }
            Pick::Thread(id, title) => {
                let path = format!("thread://{id}");
                let items = &mut self.session.chat_mut().draft.skills;
                if !items.iter().any(|x| x.1 == path) {
                    items.push((title, path));
                }
            }
            Pick::File(path) => self.attach(&[path.into()]),
            Pick::AttachFiles => self.picker(false, w, cx),
            Pick::AttachAppshot(hwnd, name) => {
                let card_icon = self
                    .appshot
                    .as_ref()
                    .filter(|a| a.hwnd == hwnd)
                    .and_then(|a| a.large_icon.clone().or_else(|| a.icon.clone()));
                if let Some(path) = appshot::capture_window(hwnd, &name) {
                    let key = path.to_string_lossy().into_owned();
                    self.attached_appshots.insert(key, (name, card_icon));
                    self.attach(&[path]);
                }
            }
            Pick::ToggleGoal => self.toggle_goal_mode(w, cx),
            Pick::TogglePlan => self.toggle_planning(w, cx),
            Pick::OpenSketch => self.show_modal(Modal::Sketch, w, cx),
            Pick::SearchFiles => self.show_modal(Modal::Search, w, cx),
        }
        cx.notify()
    }
    pub(super) fn completion_key(&mut self, k: &Keystroke, w: &mut Win, cx: &mut Cx) -> bool {
        if self.complete.trigger.is_none()
            || self.modal.is_some()
            || self.menu.is_some()
            || !self.editor.focus_handle(cx).is_focused(w)
            || self.editor.read(cx).is_composing()
        {
            return false;
        }
        let key = k.key.as_str();
        if key == "escape" {
            self.complete.close();
            return true;
        }
        if k.modifiers.control
            || k.modifiers.alt
            || k.modifiers.shift
            || !matches!(key, "up" | "down" | "tab" | "enter")
        {
            if matches!(key, "left" | "right" | "home" | "end") {
                self.complete.close()
            }
            return false;
        }
        let choices = self.candidates();
        let n = choices.len();
        if n == 0 {
            return false;
        }
        match key {
            "up" => self.complete.selected = (self.complete.selected + n - 1) % n,
            "down" => self.complete.selected = (self.complete.selected + 1) % n,
            _ => {
                self.accept_candidate(
                    self.complete.serial,
                    choices[self.complete.selected.min(n - 1)].pick.clone(),
                    w,
                    cx,
                );
                return true;
            }
        }
        self.complete.scroll.scroll_to_item(self.complete.selected);
        true
    }
    pub(super) fn suggestions(&self, width: f32, cx: &mut Cx) -> Option<Tile> {
        let token = self.complete.trigger.as_ref()?;
        if self.modal.is_some() || self.menu.is_some() {
            return None;
        }
        let c = self.colors();
        let light = self.prefs().light;
        let pop_bg = if light { 0xffffff } else { 0x2e2d2e };
        let pop_border = if light {
            rgba(0x00000018)
        } else {
            rgb(0x3f3e3f)
        };
        let row_hover = if light {
            rgba(0x0000000c)
        } else {
            rgb(0x3e3d3e)
        };
        let matches = self.candidates();
        let new = self.session.is_new() && !self.chat().busy();
        let h = if new {
            (self.last_bounds.1 * 0.5 - 102.).clamp(76., 320.)
        } else {
            (self.last_bounds.1 - 220.).clamp(76., 320.)
        };
        let inner_h = (h - 14.).max(40.);
        let kbd_bg = if light {
            rgba(0x00000010)
        } else {
            rgb(0x4b4a4b)
        };
        let mut approx_h = 0.0f32;
        let mut prev_sec = "";
        for item in &matches {
            if !item.section.is_empty() && item.section != prev_sec {
                approx_h += if prev_sec.is_empty() { 24. } else { 30. };
                prev_sec = item.section;
            }
            approx_h += 29.;
        }
        let scrollable = !matches.is_empty() && approx_h > inner_h;
        let mut box_ = col()
            .id("typeahead")
            .absolute()
            .left_0()
            .bottom(relative(1.))
            .mb(px(5.))
            .w(px(width))
            .max_h(px(h))
            .overflow_hidden()
            .occlude()
            .shadow_lg()
            .py(px(6.))
            .pl(px(6.))
            .pr(px(if scrollable { 2. } else { 6. }))
            .rounded(px(16.))
            .bg(rgb(pop_bg))
            .border_1()
            .border_color(pop_border)
            .on_mouse_down(MouseButton::Left, |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation()
            })
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.complete.close();
                cx.notify()
            }));
        if matches.is_empty() {
            if token.channel == '/' {
                return None;
            }
            let waiting = self.session.catalog.loading_skills
                || token.channel == '@'
                    && (self.session.catalog.loading_apps
                        || self.session.catalog.loading_plugins
                        || self.session.matches.loading);
            box_ = box_.child(
                label(if waiting {
                    tr("Поиск…")
                } else {
                    tr("Ничего не найдено")
                })
                .p(px(8.))
                .text_color(rgb(c.muted)),
            );
        } else {
            let match_count = matches.len();
            let mut list = col()
                .id("suggestions")
                .w_full()
                .when(scrollable, |s| s.h_full().pr(px(12.)))
                .when(!scrollable, |s| s.max_h(px(inner_h)))
                .overflow_y_scroll()
                .track_scroll(&self.complete.scroll);
            let selected = self.complete.selected.min(match_count - 1);
            let serial = self.complete.serial;
            let scale = self.last_scale;
            let mut active_section = "";
            for (i, item) in matches.into_iter().enumerate() {
                if !item.section.is_empty() && item.section != active_section {
                    let top_gap = if active_section.is_empty() { 0. } else { 6. };
                    active_section = item.section;
                    list = list.child(
                        label(tr(active_section).to_owned())
                            .h(px(24.))
                            .mt(px(top_gap))
                            .pt(px(2.))
                            .mx(px(8.))
                            .text_size(px(12.))
                            .text_color(rgb(c.muted))
                            .flex_shrink_0(),
                    );
                }
                let pick = item.pick;
                let mut entry = tile(("suggestion", i), cx, move |t, w, cx| {
                    t.accept_candidate(serial, pick.clone(), w, cx)
                })
                .w_full()
                .flex_shrink_0()
                .h(px(29.))
                .rounded(px(8.))
                .gap(px(8.))
                .px(px(8.))
                .when(i == selected, |s| s.bg(row_hover))
                .hover(move |s| s.bg(row_hover));
                if let Some(rendered) = item.appshot_icon {
                    entry = entry.child(
                        gpui::img(rendered)
                            .size(px(16.))
                            .rounded(px(3.))
                            .flex_shrink_0(),
                    );
                } else if let Some((pname, ipath, color)) = item.plugin_icon {
                    entry = entry.child(integrations::plugin_icon_element(
                        &pname,
                        ipath.as_deref(),
                        color,
                        16.,
                        scale,
                        c.muted,
                    ));
                } else if let Some((sym, custom_col)) = item.icon {
                    entry = entry.child(
                        row()
                            .size(px(16.))
                            .justify_center()
                            .flex_shrink_0()
                            .child(icon(sym, 15.5, custom_col.unwrap_or(c.subtle))),
                    );
                }
                if !item.label.is_empty() {
                    entry = entry.child(
                        label(item.label)
                            .text_size(px(13.))
                            .text_color(rgb(c.fg))
                            .when(item.detail.is_empty(), |s| s.flex_1()),
                    );
                }
                entry = entry
                    .when(!item.detail.is_empty(), |s| {
                        s.child(
                            label(item.detail)
                                .flex_1()
                                .text_size(px(12.5))
                                .text_color(rgb(c.muted)),
                        )
                    })
                    .when(!item.right.is_empty(), |s| {
                        s.child(
                            label(item.right)
                                .flex_shrink_0()
                                .when(item.right_kbd, |b| {
                                    b.text_size(px(11.))
                                        .text_color(rgb(c.fg))
                                        .rounded_full()
                                        .px(px(7.))
                                        .py(px(1.5))
                                        .bg(kbd_bg)
                                })
                                .when(!item.right_kbd, |b| {
                                    b.text_size(px(12.)).text_color(rgb(c.muted))
                                }),
                        )
                    });
                list = list.child(entry);
            }
            let show_fade = scrollable
                && (self.complete.scroll.max_offset().y + self.complete.scroll.offset().y > px(4.)
                    || self.complete.scroll.max_offset().y <= px(0.5));
            box_ = box_.child(
                col()
                    .relative()
                    .w_full()
                    .when(scrollable, |s| s.h(px(inner_h)))
                    .overflow_hidden()
                    .child(list)
                    .when(show_fade, |s| {
                        s.child(
                            div()
                                .absolute()
                                .bottom_0()
                                .left_0()
                                .right(px(12.))
                                .h(px(22.))
                                .bg(linear_gradient(
                                    180.,
                                    linear_color_stop(rgba(pop_bg << 8), 0.),
                                    linear_color_stop(rgba((pop_bg << 8) | 0xf2), 1.),
                                )),
                        )
                    })
                    .when(scrollable, |s| {
                        s.child(typography::menu_scrollbar(&self.complete.scroll, light))
                    }),
            )
        }
        Some(box_)
    }
}

#[cfg(test)]
mod tests {
    use super::trigger;
    #[test]
    fn composer_tokens_are_scoped_to_words_and_utf8_boundaries() {
        assert_eq!(trigger("hello @mod", 10).unwrap().span, 6..10);
        assert_eq!(trigger("س @ت", "س @ت".len()).unwrap().query, "ت");
        assert_eq!(trigger("use $tool now", 9).unwrap().channel, '$');
        for value in [
            "user@example.com",
            "code /path",
            "/src/ui.rs",
            "hello @z ",
            "$44",
            "λ",
        ] {
            assert!(trigger(value, value.len()).is_none(), "{value}")
        }
        assert!(trigger("@á", 2).is_none());
        assert!(trigger("@file", 3).is_none());
        assert_eq!(trigger("/model", 6).unwrap().query, "model")
    }
}
