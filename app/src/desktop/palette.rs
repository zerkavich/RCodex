//! Command menu shared by the title bar, sidebar and keyboard. A file hit is
//! only a navigation request. Document::open still checks directory boundaries.
use super::*;
use crate::model::Role;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Scope {
    #[default]
    All,
    Chats,
    Actions,
    Files,
    Text,
}
impl Scope {
    const ALL: [Self; 5] = [
        Self::All,
        Self::Chats,
        Self::Actions,
        Self::Files,
        Self::Text,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::All => tr("All"),
            Self::Chats => tr("Chats"),
            Self::Actions => tr("Actions"),
            Self::Files => tr("Files"),
            Self::Text => tr("Text"),
        }
    }
    fn placeholder(self) -> &'static str {
        match self {
            Self::All => tr("Поиск чатов, действий, файлов и текста…"),
            Self::Chats => tr("Search chats"),
            Self::Actions => tr("Search actions"),
            Self::Files => tr("Search files"),
            Self::Text => tr("Поиск по тексту всех чатов…"),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    New,
    WindowNew,
    WindowChat,
    Local,
    Temporary,
    Side,
    Open,
    NewProject,
    Picker,
    SearchFiles,
    SearchChats,
    Find,
    Settings,
    Keys,
    Appearance,
    Usage,
    Skills,
    Plugins,
    ArchiveList,
    Sidebar,
    Activity,
    FullView,
    Layout,
    Sources,
    History,
    Downloads,
    Files,
    Browser,
    Agents,
    Review,
    SwitchBranch,
    CreateBranch,
    Commit,
    Shell,
    Attach,
    Model,
    Speed,
    RaiseEffort,
    LowerEffort,
    Plan,
    Goal,
    Pin,
    CopyChat,
    CopyMarkdown,
    SaveMarkdown,
    CopyPath,
    CopyCode,
    Rename,
    Archive,
    Refresh,
    Back,
    Forward,
    SearchText,
}
#[derive(Debug, Clone)]
enum ResultAction {
    Do(Command),
    Thread(Thread),
    Tab(u64),
    File(String),
    TextHit(global_search::SearchHit),
    More(bool),
}
struct Hit {
    action: ResultAction,
    label: String,
    info: String,
    hotkey: &'static str,
    group: &'static str,
    icon: &'static str,
    snippet: Option<(String, std::ops::Range<usize>)>,
}
const ACTIONS: &[(Command, &str, &str, &str)] = &[
    (Command::New, "New chat", "square-pen", "Ctrl+N"),
    (Command::Open, "Open folder…", "folder-open", "Ctrl+O"),
    (Command::NewProject, "Create project", "folder-plus", ""),
    (Command::WindowNew, "New Window", "app-window", ""),
    (Command::WindowChat, "Open in New Window", "app-window", ""),
    (
        Command::Temporary,
        "New Temporary Chat",
        "message-circle-dashed",
        "Ctrl+Shift+N",
    ),
    (
        Command::Side,
        "Open side chat",
        "messages-square",
        "Ctrl+Alt+S",
    ),
    (
        Command::SearchFiles,
        "Search files…",
        "file-search",
        "Ctrl+P",
    ),
    (Command::Settings, "Settings", "settings", "Ctrl+,"),
    (Command::SearchChats, "Search chats…", "search", ""),
    (Command::Shell, "Open terminal", "square-terminal", "Ctrl+J"),
    (
        Command::Commit,
        "Commit or push",
        "git-commit-horizontal",
        "",
    ),
    (Command::SwitchBranch, "Switch branch", "git-branch", ""),
    (Command::CreateBranch, "Create branch", "git-branch", ""),
    (Command::Browser, "Open browser", "globe", ""),
    (
        Command::Layout,
        "Cycle workspace layout",
        "panels-top-left",
        "Ctrl+Shift+B",
    ),
    (Command::FullView, "Full view", "maximize-2", "Ctrl+Shift+F"),
    (Command::Activity, "Activity view", "activity", "Ctrl+Alt+U"),
    (Command::Agents, "View subagents", "users-round", ""),
    (
        Command::Review,
        "Открыть вкладку «Изменения»",
        "git-branch",
        "Ctrl+Shift+G",
    ),
    (Command::Sources, "Sources", "library", ""),
    (Command::History, "Browser history", "history", ""),
    (Command::Downloads, "Downloads", "download", ""),
    (
        Command::Files,
        "Toggle navigation panel",
        "folder",
        "Ctrl+Shift+E",
    ),
    (Command::Sidebar, "Toggle sidebar", "panel-left", "Ctrl+B"),
    (
        Command::Local,
        "New standalone chat",
        "message-square",
        "Ctrl+Alt+O",
    ),
    (
        Command::Picker,
        "Choose project",
        "folder-open",
        "Ctrl+Alt+Shift+O",
    ),
    (Command::Model, "Change model", "cpu", "Ctrl+Shift+M"),
    (Command::Attach, "Attach files…", "paperclip", "Ctrl+U"),
    (Command::Speed, "Change speed", "zap", ""),
    (
        Command::RaiseEffort,
        "Increase reasoning effort",
        "brain",
        "",
    ),
    (
        Command::LowerEffort,
        "Decrease reasoning effort",
        "brain",
        "",
    ),
    (
        Command::Plan,
        "Toggle plan mode",
        "list-checks",
        "Shift+Tab",
    ),
    (Command::Goal, "Chat goal", "target", ""),
    (Command::Find, "Find in chat", "search", "Ctrl+F"),
    (Command::Skills, "Skills", "blocks", ""),
    (Command::Plugins, "Apps and plugins", "puzzle", ""),
    (Command::Appearance, "Appearance", "palette", ""),
    (Command::Keys, "Keyboard shortcuts", "keyboard", "Ctrl+/"),
    (Command::Usage, "Usage", "chart-no-axes-column", ""),
    (Command::Rename, "Rename chat", "pencil", "Ctrl+Alt+R"),
    (Command::CopyMarkdown, "Copy as Markdown", "copy", ""),
    (Command::SaveMarkdown, "Save as Markdown…", "download", ""),
    (Command::CopyChat, "Copy chat link", "link", "Ctrl+Alt+L"),
    (
        Command::CopyPath,
        "Copy working directory",
        "copy",
        "Ctrl+Shift+C",
    ),
    (
        Command::CopyCode,
        "Copy last code block",
        "copy",
        "Ctrl+Shift+;",
    ),
    (Command::Pin, "Pin chat", "pin", "Ctrl+Alt+P"),
    (Command::Archive, "Archive chat", "archive", "Ctrl+Shift+A"),
    (
        Command::ArchiveList,
        "Archived chats",
        "archive-restore",
        "",
    ),
    (Command::Refresh, "Refresh chats", "refresh-cw", "Ctrl+R"),
    (Command::Back, "Go back", "arrow-left", "Ctrl+["),
    (Command::Forward, "Go forward", "arrow-right", "Ctrl+]"),
];
fn score(text: &str, q: &str) -> Option<u32> {
    if q.is_empty() {
        return Some(0);
    }
    let s = text.to_lowercase();
    if s == q {
        return Some(0);
    }
    if s.starts_with(q) {
        return Some(1);
    }
    if let Some(at) = s.find(q) {
        return Some(10 + at.min(300) as u32);
    }
    if q.split_whitespace().all(|word| s.contains(word)) {
        return Some(400);
    }
    let mut it = s.chars().enumerate();
    let mut last = 0;
    for c in q.chars().filter(|c| !c.is_whitespace()) {
        last = it.find(|&(_, x)| x == c)?.0
    }
    Some(600 + last.min(400) as u32)
}
fn last_code(text: &str) -> Option<String> {
    let mut active: Option<(char, usize, usize)> = None;
    let mut offset = 0;
    let mut out = None;
    for line in text.split_inclusive('\n') {
        let head = line.trim_start();
        if let Some((mark, n, from)) = active {
            if head.chars().take_while(|&c| c == mark).count() >= n
                && head.trim_start_matches(mark).trim().is_empty()
            {
                let code = text[from..offset].trim_end_matches(['\r', '\n']);
                if !code.is_empty() {
                    out = Some(code.into())
                }
                active = None
            }
        } else if let Some(mark @ ('~' | '`')) = head.chars().next() {
            let n = head.chars().take_while(|&c| c == mark).count();
            if n >= 3 {
                active = Some((mark, n, offset + line.len()))
            }
        }
        offset += line.len()
    }
    out
}
impl Desktop {
    pub(super) fn open_search(&mut self, scope: Scope, w: &mut Win, cx: &mut Cx) {
        self.show_modal(Modal::Search, w, cx);
        self.refresh_rollout_catalog(w, cx);
        self.set_scope(scope, w, cx)
    }
    pub(super) fn set_scope(&mut self, scope: Scope, w: &mut Win, cx: &mut Cx) {
        self.scope = scope;
        self.selected_index = 0;
        self.results_scroll = ScrollHandle::new();
        self.query.update(cx, |q, c| {
            q.set_placeholder(scope.placeholder(), w, c);
            q.focus(w, c)
        });
        self.search_generation += 1;
        let term = self.query.read(cx).value().trim().to_owned();
        self.query_palette(term.clone());
        if matches!(scope, Scope::All | Scope::Text) {
            self.schedule_global_search(term, w, cx);
        }
        cx.notify()
    }
    pub(super) fn query_palette(&mut self, term: String) {
        if matches!(self.scope, Scope::All | Scope::Chats) && self.session.term != term {
            self.session.search_for(term.clone())
        }
        let dir = self.chat().info.cwd.clone();
        if !dir.is_empty()
            && matches!(self.scope, Scope::All | Scope::Files)
            && (self.session.matches.root != dir || self.session.matches.query != term)
        {
            self.session.match_files(&dir, &term)
        }
    }
    pub(super) fn palette_key(&mut self, k: &Keystroke, w: &mut Win, cx: &mut Cx) -> bool {
        let key = k.key.as_str();
        let shift = k.modifiers.shift;
        if k.modifiers.control && key == "p" {
            self.set_scope(if shift { Scope::Actions } else { Scope::Files }, w, cx);
            return true;
        }
        if key == "tab" || key == "f6" {
            let options = Scope::ALL;
            let i = options.iter().position(|s| s == &self.scope).unwrap_or(0);
            self.set_scope(
                options[(i + if shift { options.len() - 1 } else { 1 }) % options.len()],
                w,
                cx,
            );
            return true;
        }
        if key == "enter" {
            if let Some(hit) = self.palette_hits(cx).get(self.selected_index) {
                self.activate_hit(hit.action.clone(), w, cx)
            }
            return true;
        }
        false
    }
    fn palette_hits(&self, cx: &App) -> Vec<Hit> {
        let q = self.query.read(cx).value().trim().to_lowercase();
        let all = self.scope == Scope::All;
        let mut hits = vec![];
        let mut seen = HashSet::new();
        let fresh = self.session.term.trim().to_lowercase() == q;
        let mut actions = Vec::new();
        let has_chat = self.session.stored();
        if all || self.scope == Scope::Actions {
            for &(command, label, icon, hotkey) in ACTIONS {
                if command == Command::NewProject && !self.session.projects.available {
                    continue;
                }
                if command == Command::Side && !self.session.can_side_chat() {
                    continue;
                }
                if !has_chat
                    && matches!(
                        command,
                        Command::WindowChat
                            | Command::Goal
                            | Command::Pin
                            | Command::Rename
                            | Command::Archive
                            | Command::CopyChat
                            | Command::CopyMarkdown
                            | Command::SaveMarkdown
                    )
                {
                    continue;
                }
                if (command == Command::Back && self.session.back.is_empty())
                    || (command == Command::Forward && self.session.forward.is_empty())
                {
                    continue;
                }
                let label = if command == Command::Pin
                    && self.prefs().pinned.contains(&self.session.active)
                {
                    tr("Unpin chat")
                } else {
                    tr(label)
                };
                let Some(rank) = score(label, &q) else {
                    continue;
                };
                actions.push((
                    rank,
                    Hit {
                        action: ResultAction::Do(command),
                        label: label.into(),
                        info: String::new(),
                        hotkey,
                        icon,
                        snippet: None,
                        group: if all && q.is_empty() {
                            tr("Quick actions")
                        } else {
                            tr("Actions")
                        },
                    },
                ))
            }
            actions.sort_by_key(|(rank, _)| *rank);
        }
        if all && !q.is_empty() {
            let mid = actions.len().min(4);
            hits.extend(actions.drain(..mid).map(|(_, a)| a))
        }
        if all || self.scope == Scope::Chats {
            let group = if q.is_empty() {
                tr("Recent chats")
            } else {
                tr("Chats")
            };
            let limit = if all {
                if q.is_empty() { 5 } else { 10 }
            } else {
                usize::MAX
            };
            for thread in self
                .session
                .search
                .iter()
                .filter(|_| !q.is_empty() && fresh)
                .chain(&self.session.threads)
                .chain(&self.session.archived)
                .chain(&self.global_search.rollouts)
            {
                if seen.len() >= limit {
                    break;
                }
                if !q.is_empty()
                    && !thread.title.to_lowercase().contains(&q)
                    && !thread.cwd.to_lowercase().contains(&q)
                    && (!fresh || thread.snippet.is_empty())
                    && !self
                        .session
                        .search
                        .iter()
                        .any(|s| fresh && s.id == thread.id)
                {
                    continue;
                }
                if !seen.insert(thread.id.clone()) {
                    continue;
                }
                let info = if !thread.snippet.is_empty() {
                    thread.snippet.clone()
                } else if projectless(&thread.cwd) {
                    short_time(thread.updated)
                } else {
                    format!(
                        "{}   {}",
                        self.session.projects.label(&thread.cwd),
                        short_time(thread.updated)
                    )
                };
                hits.push(Hit {
                    action: ResultAction::Thread(thread.clone()),
                    label: thread.title.clone(),
                    info,
                    group,
                    icon: if self.prefs().pinned.contains(&thread.id) {
                        "pin"
                    } else {
                        "message-square"
                    },
                    hotkey: "",
                    snippet: None,
                })
            }
            if all && seen.len() == limit {
                hits.push(Hit {
                    action: ResultAction::Do(Command::SearchChats),
                    label: tr("Show all chats").into(),
                    info: String::new(),
                    hotkey: "",
                    icon: "chevron-right",
                    group,
                    snippet: None,
                })
            } else if !all
                && !self.session.searching
                && !self.session.listing
                && if q.is_empty() {
                    self.session.more.is_some() || self.session.arch_more.is_some()
                } else {
                    fresh && self.session.search_more.is_some()
                }
            {
                hits.push(Hit {
                    action: ResultAction::More(self.session.more.is_none()),
                    label: tr("Load more chats").into(),
                    info: String::new(),
                    hotkey: "",
                    icon: "chevron-down",
                    group,
                    snippet: None,
                })
            }
        }
        if all {
            for tab in self.browser.tabs.iter().filter(|t| !t.url.is_empty()) {
                let label = tab.label();
                if score(&label, &q).is_some() || tab.url.to_lowercase().contains(&q) {
                    hits.push(Hit {
                        action: ResultAction::Tab(tab.id),
                        label,
                        info: browser::host(&tab.url),
                        hotkey: "",
                        group: tr("Browser tabs"),
                        icon: "globe",
                        snippet: None,
                    })
                }
            }
        }
        if (all && !q.is_empty()) || self.scope == Scope::Files {
            let dir = &self.chat().info.cwd;
            let lookup = &self.session.matches;
            if dir.is_empty() {
                if !all {
                    hits.push(Hit {
                        action: ResultAction::Do(Command::Picker),
                        label: tr("Choose a folder to search files").into(),
                        info: String::new(),
                        hotkey: "",
                        group: tr("Files"),
                        icon: "folder-open",
                        snippet: None,
                    })
                }
            } else if q.is_empty() {
                hits.push(Hit {
                    action: ResultAction::Do(Command::Files),
                    label: tr("Browse project files").into(),
                    info: self.session.projects.label(dir),
                    hotkey: "Ctrl+Shift+E",
                    group: tr("Files"),
                    icon: "folder",
                    snippet: None,
                })
            } else if lookup.root == *dir && lookup.query.to_lowercase() == q {
                for (rel, path) in lookup.files.iter().take(if all { 6 } else { 36 }) {
                    hits.push(Hit {
                        action: ResultAction::File(path.clone()),
                        label: file_name(rel),
                        info: rel.clone(),
                        group: tr("Files"),
                        icon: "file-text",
                        hotkey: "",
                        snippet: None,
                    })
                }
                if all && lookup.files.len() > 6 {
                    hits.push(Hit {
                        action: ResultAction::Do(Command::SearchFiles),
                        label: tr("Show all files").into(),
                        info: String::new(),
                        group: tr("Files"),
                        icon: "chevron-right",
                        hotkey: "Ctrl+P",
                        snippet: None,
                    })
                }
            }
        }
        if (all && !q.is_empty()) || self.scope == Scope::Text {
            let text_group = tr("Совпадения по тексту");
            let gs_matches = !self.global_search.term.is_empty()
                && self.global_search.term.trim().to_lowercase() == q;
            if gs_matches {
                let text_limit = if all { 5 } else { usize::MAX };
                for h in self.global_search.hits.iter().take(text_limit) {
                    let meta = match (h.date.is_empty(), h.project.is_empty()) {
                        (false, false) => format!("{} · {}", h.date, h.project),
                        (false, true) => h.date.clone(),
                        (true, false) => h.project.clone(),
                        (true, true) => String::new(),
                    };
                    hits.push(Hit {
                        action: ResultAction::TextHit(h.clone()),
                        label: h.title.clone(),
                        info: meta,
                        group: text_group,
                        icon: "search",
                        hotkey: "",
                        snippet: Some((h.snippet.clone(), h.highlight.clone())),
                    });
                }
                if all && self.global_search.hits.len() > text_limit {
                    hits.push(Hit {
                        action: ResultAction::Do(Command::SearchText),
                        label: tr("Показать все совпадения по тексту").into(),
                        info: format!("{}", self.global_search.hits.len()),
                        group: text_group,
                        icon: "chevron-right",
                        hotkey: "Ctrl+Shift+F",
                        snippet: None,
                    });
                }
            }
        }
        if !all || q.is_empty() {
            hits.extend(
                actions
                    .into_iter()
                    .take(if all { 5 } else { 100 })
                    .map(|(_, a)| a),
            )
        }
        hits
    }

    pub(super) fn pin_active(&mut self) {
        if !self.session.stored() {
            return;
        }
        let id = &self.session.active;
        let pins = &mut self.session.prefs.pinned;
        if pins.contains(id) {
            pins.retain(|x| x != id)
        } else {
            pins.push(id.clone())
        }
        self.session.save()
    }
    pub(super) fn copy_block(&mut self, cx: &mut Cx) {
        if let Some(code) = self
            .chat()
            .messages
            .iter()
            .rev()
            .filter(|m| m.role == Role::Agent)
            .find_map(|m| last_code(&m.text))
        {
            clipboard(code, cx)
        } else {
            self.session.banner = Some(tr("No complete code block in the loaded messages.").into())
        }
    }
    pub(super) fn copy_link(&self, cx: &mut Cx) {
        if self.session.stored() {
            clipboard(format!("codex://threads/{}", self.session.active), cx)
        }
    }
    pub(super) fn model_menu(&mut self) {
        self.click_xy = (self.last_bounds.0 * 0.66, self.last_bounds.1 - 35.);
        self.popup(Menu::Models)
    }
    pub(super) fn toggle_panel(&mut self, panel: Panel, w: &mut Win, cx: &mut Cx) {
        if self.panel == Some(panel) {
            self.close_panel(w, cx)
        } else {
            self.open_panel(panel, w, cx)
        }
    }
    fn activate_hit(&mut self, action: ResultAction, w: &mut Win, cx: &mut Cx) {
        use Command::*;
        match action {
            ResultAction::Do(SearchFiles) => {
                self.set_scope(Scope::Files, w, cx);
                return;
            }
            ResultAction::Do(SearchChats) => {
                self.set_scope(Scope::Chats, w, cx);
                return;
            }
            ResultAction::Do(SearchText) => {
                self.set_scope(Scope::Text, w, cx);
                return;
            }
            ResultAction::More(archived) => {
                if self.query.read(cx).value().trim().is_empty() {
                    self.session.index(archived, true)
                } else {
                    self.session.load_more_search()
                }
                cx.notify();
                return;
            }
            _ => {}
        }
        self.dismiss(w, cx);
        match action {
            ResultAction::File(path) => {
                self.open_panel(Panel::Files, w, cx);
                self.open_files(Some(PathBuf::from(path)), w, cx)
            }
            ResultAction::Tab(id) => {
                if let Some(index) = self.browser.tabs.iter().position(|t| t.id == id) {
                    self.browser.select(index);
                    self.open_panel(Panel::Browser, w, cx);
                    self.reveal_tab(w, cx);
                    w.focus(&self.focus, cx);
                    self.sync_url(w, cx)
                }
            }
            ResultAction::Thread(thread) => self.switch_displayed(thread, w, cx),
            ResultAction::TextHit(hit) => self.open_global_search_hit(hit, w, cx),
            ResultAction::Do(command) => match command {
                WindowNew => self.launch_window(None, w, cx),
                WindowChat => self.launch_window(Some(self.session.active.clone()), w, cx),
                New | Local => self.new_chat(String::new(), w, cx),
                Temporary => self.temporary_chat(w, cx),
                Side => self.show_side_chat(false, w, cx),
                Sources => self.show_modal(Modal::Sources, w, cx),
                History => self.show_modal(Modal::History, w, cx),
                Downloads => self.show_modal(Modal::Downloads, w, cx),
                NewProject => self.create_project(w, cx),
                Open => self.picker(true, w, cx),
                Picker => self.show_modal(Modal::Project, w, cx),
                Attach => self.picker(false, w, cx),
                Find => self.open_finder(false, w, cx),
                Keys => self.open_keys(w, cx),
                Settings | Appearance | Usage => {
                    self.show_modal(Modal::Settings, w, cx);
                    if command == Appearance {
                        self.select_page(settings::Page::Appearance, cx)
                    }
                    if command == Usage {
                        self.select_page(settings::Page::Usage, cx)
                    }
                }
                Speed => {
                    self.click_xy = (self.last_bounds.0 * 0.66, self.last_bounds.1 - 35.);
                    self.popup(Menu::Speed)
                }
                RaiseEffort | LowerEffort => self.session.change_effort(command == RaiseEffort),
                Model => self.model_menu(),
                Plan => self.toggle_planning(w, cx),
                Goal => self.show_modal(Modal::Goal, w, cx),
                Skills => self.show_modal(Modal::Skills, w, cx),
                Plugins => self.show_modal(Modal::Plugins, w, cx),
                ArchiveList => self.show_modal(Modal::Archived, w, cx),
                Sidebar => self.toggle_sidebar(),
                Activity => self.toggle_priority_view(),
                FullView => self.full_view(w, cx),
                Layout => self.step_layout(w, cx),
                Browser => self.open_panel(Panel::Browser, w, cx),
                Files => self.open_panel(Panel::Files, w, cx),
                Commit => self.git_dialog(w, cx),
                SwitchBranch => self.branch_picker(w, cx),
                CreateBranch => self.branch_create(w, cx),
                Shell => self.open_panel(Panel::Terminal, w, cx),
                Agents => self.open_panel(Panel::Agents, w, cx),
                Review => self.open_panel(Panel::Review, w, cx),
                CopyMarkdown => self.session.request_transcript(false),
                SaveMarkdown => self.session.request_transcript(true),
                CopyPath => clipboard(self.cwd(), cx),
                CopyChat => self.copy_link(cx),
                CopyCode => self.copy_block(cx),
                Pin => self.pin_active(),
                Rename | Archive => {
                    self.target = self.session.active.clone();
                    self.show_modal(
                        if command == Rename {
                            Modal::Rename
                        } else {
                            Modal::ConfirmArchive
                        },
                        w,
                        cx,
                    )
                }
                Refresh => self.session.refresh(true),
                Back => self.navigate(true, w, cx),
                Forward => self.navigate(false, w, cx),
                SearchFiles | SearchChats | SearchText => {}
            },
            ResultAction::More(_) => {}
        }
        cx.notify()
    }
    pub(super) fn commit_palette(&mut self, w: &mut Win, cx: &mut Cx) {
        if let Some(hit) = self.palette_hits(cx).get(self.selected_index) {
            self.activate_hit(hit.action.clone(), w, cx)
        }
    }
    pub(super) fn palette(&self, width: f32, height: f32, cx: &mut Cx) -> Tile {
        let c = self.colors();
        let pane = (width - 40.).min(628.);
        let opacity = self.motion.dialog_opacity;
        let mut tabs = row()
            .flex_shrink_0()
            .w_full()
            .h(px(40.))
            .gap(px(4.))
            .px(px(13.));
        for (i, scope) in Scope::ALL.into_iter().enumerate() {
            let selected = scope == self.scope;
            tabs = tabs.child(
                tile(("scope", i), cx, move |t, w, cx| t.set_scope(scope, w, cx))
                    .rounded_full()
                    .px(px(12.))
                    .h(px(27.))
                    .text_size(px(13.))
                    .text_color(rgb(if selected { c.fg } else { c.muted }))
                    .when(selected, |s| {
                        s.bg(rgb(c.badge)).font_weight(FontWeight::MEDIUM)
                    })
                    .when(!selected, |s| {
                        s.hover(move |s| s.bg(rgb(c.raised)).text_color(rgb(c.fg)))
                    })
                    .child(scope.label()),
            )
        }
        let loading = matches!(self.scope, Scope::All | Scope::Chats) && self.session.searching
            || matches!(self.scope, Scope::All | Scope::Files) && self.session.matches.loading
            || matches!(self.scope, Scope::All | Scope::Text) && self.global_search.busy;
        let query_empty = self.query.read(cx).value().trim().is_empty();
        let hits = self.palette_hits(cx);
        let mut results = col()
            .id("palette-results")
            .track_scroll(&self.results_scroll)
            .h(px((height - 220.).clamp(120., 400.)))
            .overflow_y_scroll()
            .w_full()
            .py(px(6.))
            .px(px(8.));
        let mut prev = "";
        if hits.is_empty() {
            let msg = if loading {
                tr("Searching…")
            } else if self.scope == Scope::Text && query_empty {
                tr("Введите текст для поиска по всем локальным чатам")
            } else if self.scope == Scope::Files && self.session.matches.error.is_some() {
                tr("Unable to search files. Try again")
            } else {
                tr("No results")
            };
            results = results.child(
                col()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(c.muted))
                    .text_size(px(13.))
                    .child(msg),
            )
        }
        let light = self.prefs().light;
        let match_mark = HighlightStyle {
            background_color: Some(
                rgba(if light { 0xfde68aaa } else { 0xd9a13b44 }).into(),
            ),
            color: Some(rgb(if light { 0x451a03 } else { 0xfde68a }).into()),
            ..Default::default()
        };
        for (i, hit) in hits.into_iter().enumerate() {
            let mut item = col().w_full().flex_shrink_0();
            if prev != hit.group {
                item = item.child(
                    label(hit.group)
                        .text_color(rgb(c.muted))
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(12.))
                        .pt(px(if i == 0 { 4. } else { 12. }))
                        .pb(px(5.))
                        .pl(px(11.)),
                );
                prev = hit.group
            }
            let selected = i == self.selected_index;
            let action = hit.action;
            let row_id = SharedString::from(match &action {
                ResultAction::Thread(thread) => format!("palette-chat/{}", thread.id),
                ResultAction::TextHit(hit) => format!(
                    "palette-text/{}/{}/{}/{}",
                    hit.thread_id, hit.title_match, hit.highlight.start, hit.snippet,
                ),
                _ => format!("palette-hit/{i}"),
            });
            let row = if let Some((snippet, hl)) = hit.snippet {
                let snippet_el =
                    StyledText::new(snippet).with_highlights([(hl, match_mark)]);
                tile(row_id, cx, move |t, w, cx| {
                    t.activate_hit(action.clone(), w, cx)
                })
                .w_full()
                .flex_col()
                .items_start()
                .gap(px(2.))
                .rounded(px(10.))
                .px(px(11.))
                .py(px(7.))
                .when(selected, |s| s.bg(rgb(c.badge)))
                .when(!selected, |s| s.hover(move |s| s.bg(rgb(c.raised))))
                .child(
                    row()
                        .w_full()
                        .gap(px(8.))
                        .items_center()
                        .child(icon(hit.icon, 14., if selected { c.fg } else { c.subtle }))
                        .child(
                            label(hit.label)
                                .text_size(px(13.5))
                                .font_weight(FontWeight::MEDIUM)
                                .max_w(px(pane * 0.58)),
                        )
                        .child(space())
                        .when(!hit.info.is_empty(), |s| {
                            s.child(
                                label(hit.info)
                                    .text_size(px(11.5))
                                    .text_color(rgb(c.muted))
                                    .max_w(px(pane * 0.34)),
                            )
                        }),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .pl(px(22.))
                        .truncate()
                        .text_size(px(12.2))
                        .text_color(rgb(c.subtle))
                        .child(snippet_el),
                )
            } else {
                tile(row_id, cx, move |t, w, cx| {
                    t.activate_hit(action.clone(), w, cx)
                })
                .h(px(37.))
                .w_full()
                .rounded(px(10.))
                .gap(px(11.))
                .px(px(11.))
                .when(selected, |s| s.bg(rgb(c.badge)))
                .when(!selected, |s| s.hover(move |s| s.bg(rgb(c.raised))))
                .child(icon(hit.icon, 15., if selected { c.fg } else { c.subtle }))
                .child(
                    label(hit.label)
                        .text_size(px(14.))
                        .max_w(px(if hit.info.is_empty() {
                            pane - 180.
                        } else {
                            pane * 0.56
                        })),
                )
                .child(space())
                .when(!hit.info.is_empty(), |s| {
                    s.child(
                        label(hit.info)
                            .text_size(px(12.))
                            .text_color(rgb(c.muted))
                            .max_w(px(pane * 0.33)),
                    )
                })
                .when(!hit.hotkey.is_empty(), |s| {
                    s.child(
                        label(self.hint(hit.hotkey))
                            .text_size(px(12.))
                            .text_color(rgb(c.muted)),
                    )
                })
            };
            results = results.child(item.child(row))
        }
        let search = row()
            .w_full()
            .h(px(53.))
            .flex_shrink_0()
            .px(px(18.))
            .gap(px(9.))
            .child(icon("search", 19., c.subtle))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.query)
                        .appearance(false)
                        .bordered(false)
                        .aria_label(tr("Search chats, actions, and project files"))
                        .text_size(px(16.5)),
                ),
            )
            .when(loading, |s| s.child(self.spinner(82451, c.muted)))
            .child(
                tile("palette-close", cx, |t, w, cx| t.dismiss(w, cx))
                    .rounded_md()
                    .px(px(6.))
                    .border_1()
                    .border_color(rgb(c.border))
                    .text_color(rgb(c.muted))
                    .hover(move |s| s.bg(rgb(c.badge)))
                    .text_size(px(11.))
                    .child("Esc"),
            );
        let footer = row()
            .w_full()
            .h(px(42.))
            .flex_shrink_0()
            .px(px(12.))
            .gap(px(8.))
            .items_center()
            .child(tabs.flex_1().w_auto().h_auto().px_0())
            .when(width > 560., |s| {
                s.child(
                    label(tr("Tab · ↵"))
                        .flex_shrink_0()
                        .text_size(px(11.5))
                        .text_color(rgb(c.muted)),
                )
            });
        let card = col()
            .id("palette-card")
            .relative()
            .top(px((1. - opacity) * 10.))
            .occlude()
            .w(px(pane))
            .bg(rgb(c.pop))
            .rounded(px(19.))
            .border_1()
            .border_color(rgb(c.badge))
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(search)
            .child(line(c))
            .child(
                col()
                    .w_full()
                    .relative()
                    .child(results)
                    .child(typography::scrollbar(
                        &self.results_scroll,
                        self.prefs().light,
                    )),
            )
            .child(line(c))
            .child(footer);
        row()
            .id("palette-backdrop")
            .absolute()
            .inset_0()
            .size_full()
            .justify_center()
            .items_start()
            .pt(px((height * 0.11).clamp(40., 96.)))
            .opacity(opacity)
            .bg(rgba(0x00000065))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|t, _, w, cx| t.dismiss(w, cx)),
            )
            .child(card)
    }
}

#[cfg(test)]
mod tests {
    use super::{last_code, score};
    #[test]
    fn command_ranking_supports_keyboard_fuzzy_match() {
        assert!(score("Open terminal", "op") < score("Stop", "op"));
        assert!(score("Review changes", "rvchg").is_some());
        assert!(score("Open Files", "xyz").is_none())
    }
    #[test]
    fn copies_last_whole_fenced_block_only() {
        assert_eq!(
            last_code("```js\none\n```\n~~~rs\r\ntwo\r\n~~~\n```incomplete"),
            Some("two".into())
        );
        assert!(last_code("```bash\nfoo").is_none());
        assert_eq!(last_code("````txt\n```\n````"), Some("```".into()))
    }
}
