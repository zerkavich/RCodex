use super::*;
use std::{cell::RefCell, rc::Rc};
type MenuAction = Rc<dyn Fn(&mut Desktop, &mut Win, &mut Cx)>;
#[derive(Default)]
pub(super) struct MenuKeys {
    selected: Option<usize>,
    scroll: ScrollHandle,
    callbacks: RefCell<Vec<(usize, MenuAction)>>,
}
impl Desktop {
    pub(super) fn menu_key(&mut self, k: &Keystroke, w: &mut Win, cx: &mut Cx) -> bool {
        let key = k.key.as_str();
        if k.modifiers.control
            || k.modifiers.alt
            || !matches!(key, "tab" | "up" | "down" | "enter" | "space")
        {
            return false;
        }
        let actions = self.menu_keys.callbacks.borrow();
        let n = actions.len();
        if n == 0 {
            return true;
        }
        let prev = self.menu_keys.selected;
        if matches!(key, "enter" | "space") {
            // Avoid activating destructive entries without an explicit selection.
            let selected = prev
                .and_then(|i| actions.get(i))
                .map(|(_, cb)| Rc::clone(cb));
            drop(actions);
            if let Some(callback) = selected {
                self.menu = None;
                callback(self, w, cx)
            }
            return true;
        }
        let selected = if key == "up" || k.modifiers.shift {
            (prev.unwrap_or(0) + n - 1) % n
        } else {
            prev.map(|i| (i + 1) % n).unwrap_or(0)
        };
        self.menu_keys.selected = Some(selected);
        self.menu_keys.scroll.scroll_to_item(actions[selected].0);
        true
    }
    pub(super) fn menu_view(&self, menu: Menu, width: f32, height: f32, cx: &mut Cx) -> Tile {
        let c = self.colors();
        let wide: f32 = match menu {
            Menu::Location | Menu::Speed | Menu::Working | Menu::ConfirmFull => 340.,
            Menu::MarkRead | Menu::Activity | Menu::Sort => 294.,
            Menu::Limits | Menu::Account | Menu::Models | Menu::Access => 282.,
            _ => 242.,
        };
        let menu_w = wide.min(width - 14.);
        let mut children: Vec<AnyElement> = vec![];
        let mut total = 12.;
        self.menu_keys.callbacks.borrow_mut().clear();
        macro_rules! item {
            ($icon:expr,$name:expr,$key:expr,$action:expr) => {{
                let num = children.len();
                let title = ($name).to_string();
                let right = self.hint(&($key).to_string());
                let img: &'static str = $icon;
                let action: MenuAction = Rc::new($action);
                let index = self.menu_keys.callbacks.borrow().len();
                self.menu_keys
                    .callbacks
                    .borrow_mut()
                    .push((num, Rc::clone(&action)));
                let button = tile(("menu-option", num), cx, move |t, w, cx| action(t, w, cx))
                    .when(self.menu_keys.selected == Some(index), |s| {
                        s.bg(rgb(c.badge))
                    })
                    .gap(px(9.))
                    .w_full()
                    .h(px(33.))
                    .px(px(9.))
                    .flex_shrink_0()
                    .rounded(px(7.))
                    .hover(move |s| s.bg(rgb(c.badge)))
                    .child(icon(img, 15., c.subtle))
                    .child(label(title).flex_1())
                    .when(!right.is_empty(), |s| {
                        s.child(label(right).text_size(px(11.8)).text_color(rgb(c.muted)))
                    });
                children.push(button.into_any_element());
                total += 33.;
            }};
        }
        macro_rules! heading {
            ($s:expr) => {{
                children.push(
                    label($s)
                        .h(px(28.))
                        .pt(px(4.))
                        .mx(px(9.))
                        .text_size(px(12.))
                        .text_color(rgb(c.muted))
                        .flex_shrink_0()
                        .into_any_element(),
                );
                total += 28.;
            }};
        }
        macro_rules! bar {
            () => {{
                children.push(line(c).my(px(5.)).into_any_element());
                total += 11.;
            }};
        }
        macro_rules! option {
            ($val:expr) => {
                if $val { "check" } else { "minus" }
            };
        }
        let prefs = self.prefs();
        match menu {
            Menu::Output => {
                use resources::Action;
                if let Some(file) = self.find_output(&self.target) {
                    heading!(file.name);
                    if file.preview {
                        let href = self.target.clone();
                        item!("file-text", "Open file", "", move |t, w, cx| t
                            .output_action(&href, Action::Open, w, cx));
                    }
                    let href = self.target.clone();
                    item!(
                        "folder-open",
                        "Show in File Explorer",
                        "",
                        move |t, w, cx| t.output_action(&href, Action::Reveal, w, cx)
                    );
                    let href = self.target.clone();
                    item!("paperclip", "Attach to chat", "", move |t, w, cx| t
                        .output_action(&href, Action::Attach, w, cx));
                    let path = file.path.to_string_lossy().into_owned();
                    item!("copy", "Copy path", "", move |_, _, cx| clipboard(
                        path.clone(),
                        cx
                    ));
                    bar!();
                    let href = self.target.clone();
                    item!("download", "Download a copy", "", move |t, w, cx| t
                        .output_action(&href, Action::Save, w, cx));
                } else {
                    heading!("The file link has changed.")
                }
            }
            Menu::Attachment => {
                heading!(file_name(&self.target));
                item!("copy", "Copy path", "", |t, _, cx| clipboard(
                    t.target.clone(),
                    cx
                ));
                item!("folder-open", "Show in Explorer", "", |t, _, cx| cx
                    .reveal_path(Path::new(&t.target)));
                item!("x", "Remove attachment", "", |t, _, _| {
                    let target = t.target.clone();
                    t.session
                        .chat_mut()
                        .draft
                        .files
                        .retain(|item| item != &target)
                });
            }
            Menu::Terminal => {
                if self
                    .terminal
                    .as_ref()
                    .is_some_and(|term| term.grid.has_selection())
                {
                    item!("copy", "Copy", "Ctrl+C", Self::copy_terminal);
                } else {
                    item!("copy", "Copy screen", "Ctrl+Shift+C", Self::copy_terminal);
                }
                item!(
                    "clipboard",
                    "Paste as one line",
                    "Ctrl+V",
                    Self::paste_terminal
                );
                item!(
                    "search",
                    "Find in terminal",
                    "Ctrl+F",
                    Self::open_terminal_search
                );
                bar!();
                item!(
                    "square-terminal",
                    "New terminal",
                    "Ctrl+Shift+`",
                    Self::start_terminal
                );
            }
            Menu::FileMode => {
                use workspace::preview::Mode;
                heading!("Choose file view");
                for mode in [Mode::Source, Mode::Preview, Mode::Split] {
                    item!(
                        option!(self.files.mode() == Some(mode)),
                        mode.label(),
                        "",
                        move |t, w, cx| t.set_file_mode(mode, w, cx)
                    );
                }
            }
            Menu::DiffDisplay => {
                use workspace::diff_layout::Mode;
                heading!("Diff display");
                for (mode, name) in [
                    (Mode::Auto, "Auto"),
                    (Mode::Unified, "Unified diff"),
                    (Mode::Split, "Split diff"),
                ] {
                    item!(
                        option!(prefs.diff_mode == mode),
                        name,
                        "",
                        move |t, _, _| {
                            t.session.prefs.diff_mode = mode;
                            t.session.save()
                        }
                    );
                }
                bar!();
                item!(option!(prefs.diff_wrap), "Word wrap", "", |t, _, _| {
                    t.session.prefs.diff_wrap = !t.prefs().diff_wrap;
                    t.session.save()
                });
                item!(
                    option!(prefs.diff_symbols),
                    "Show diff symbols",
                    "",
                    |t, _, _| {
                        t.session.prefs.diff_symbols = !t.prefs().diff_symbols;
                        t.session.save()
                    }
                );
                item!(
                    option!(self.review.skip_generated),
                    "Filter generated files",
                    "",
                    |t, _, _| t.review.filter_generated()
                );
            }
            Menu::FileTools | Menu::FileEntry => {
                let context = menu == Menu::FileEntry;
                let path = if context {
                    PathBuf::from(&self.target)
                } else {
                    self.files.display_path()
                };
                let folder = self.files.known_folder(&path);
                let dir = if folder {
                    path.clone()
                } else {
                    path.parent()
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|| self.files.active_dir())
                };
                heading!(file_name(&path.to_string_lossy()));
                if context {
                    let p = path.clone();
                    item!(
                        if folder { "folder-open" } else { "file-text" },
                        "Open",
                        "",
                        move |t, w, cx| t.open_files(Some(p.clone()), w, cx)
                    );
                    let p = path.clone();
                    item!("paperclip", "Attach to chat", "", move |t, w, cx| {
                        t.attach(std::slice::from_ref(&p));
                        t.return_from_web(w, cx)
                    });
                    bar!();
                }
                if !context || folder {
                    let folder = dir.clone();
                    item!("file-plus", "New file…", "", move |t, w, cx| t
                        .prepare_file(Modal::NewFile, Some(folder.clone()), w, cx));
                    let folder = dir.clone();
                    item!("folder-plus", "New folder…", "", move |t, w, cx| t
                        .prepare_file(Modal::NewFolder, Some(folder.clone()), w, cx));
                }
                if !context && self.files.allow_copy() {
                    item!("copy-plus", "Save a copy…", "", |t, w, cx| t
                        .prepare_file(Modal::CopyFile, None, w, cx));
                }
                bar!();
                let p = path.to_string_lossy().into_owned();
                item!("copy", "Copy path", "", move |_, _, cx| clipboard(
                    p.clone(),
                    cx
                ));
                let rel = self.files.file_relative(&path);
                if !rel.is_empty() {
                    item!("copy", "Copy relative path", "", move |_, _, cx| clipboard(
                        rel.clone(),
                        cx
                    ));
                }
                item!("folder-open", "Show in Explorer", "", move |_, _, cx| cx
                    .open_with_system(&dir));
                item!("file-search", "Search files", "Ctrl+P", |t, w, cx| t
                    .open_search(palette::Scope::Files, w, cx));
            }
            Menu::File => {
                item!("app-window", "New Window", "", |t, w, cx| t
                    .launch_window(None, w, cx));
                item!("square-pen", "New chat", "Ctrl+N", |t, w, cx| t.new_chat(
                    String::new(),
                    w,
                    cx
                ));
                item!(
                    "message-circle-dashed",
                    "New Temporary Chat",
                    "Ctrl+Shift+N",
                    Self::temporary_chat
                );
                if self.session.projects.available {
                    item!("folder-plus", "New Project…", "", Self::create_project);
                }
                item!("folder-open", "Open project…", "Ctrl+O", |t, w, cx| t
                    .picker(true, w, cx));
                if self.session.catalog.available {
                    item!("layers", "New section…", "", |t, w, cx| {
                        t.target.clear();
                        t.show_modal(Modal::SectionNew, w, cx)
                    });
                }
                item!("search", "Open command menu", "Ctrl+K", |t, w, cx| t
                    .show_modal(Modal::Search, w, cx));
                item!("file-search", "Search files…", "Ctrl+P", |t, w, cx| t
                    .open_search(palette::Scope::Files, w, cx));
                bar!();
                item!("pencil", "Drafts", "", |t, w, cx| t.show_modal(
                    Modal::Drafts,
                    w,
                    cx
                ));
                item!("paperclip", "Attach files…", "Ctrl+U", |t, w, cx| t
                    .picker(false, w, cx));
                item!("archive", "Archived chats", "", |t, w, cx| t.show_modal(
                    Modal::Archived,
                    w,
                    cx
                ));
                bar!();
                item!("settings", "Settings", "Ctrl+,", |t, w, cx| t.show_modal(
                    Modal::Settings,
                    w,
                    cx
                ));
                item!("x", "Close window", "Alt+F4", |t, w, cx| t
                    .request_close(w, cx));
            }
            Menu::Edit => {
                for (icon, title, key) in [
                    ("undo-2", "Undo", "z"),
                    ("redo-2", "Redo", "y"),
                    ("scissors", "Cut", "x"),
                    ("copy", "Copy", "c"),
                    ("clipboard", "Paste", "v"),
                    ("text-select", "Select all", "a"),
                ] {
                    item!(
                        icon,
                        title,
                        format!("Ctrl+{}", key.to_uppercase()),
                        move |_, w, cx| {
                            w.defer(cx, move |w, cx| {
                                if let Ok(k) = Keystroke::parse(match key {
                                    "z" => "ctrl-z",
                                    "y" => "ctrl-y",
                                    "x" => "ctrl-x",
                                    "c" => "ctrl-c",
                                    "v" => "ctrl-v",
                                    _ => "ctrl-a",
                                }) {
                                    let _ = w.dispatch_keystroke(k, cx);
                                }
                            });
                        }
                    );
                }
                bar!();
                item!("search", "Find in chat", "Ctrl+F", |t, w, cx| t
                    .open_finder(false, w, cx));
            }
            Menu::View | Menu::Panels => {
                item!(
                    "panel-left",
                    if prefs.sidebar_hidden {
                        "Show sidebar"
                    } else {
                        "Hide sidebar"
                    },
                    "Ctrl+B",
                    |t, _, _| t.toggle_sidebar()
                );
                bar!();
                if self.session.can_side_chat() {
                    item!("messages-square", "Side chat", "Ctrl+Alt+S", |t, w, cx| t
                        .show_side_chat(false, w, cx));
                }
                item!("globe", "Browser", "", |t, w, cx| t.open_panel(
                    Panel::Browser,
                    w,
                    cx
                ));
                item!("folder", "Files", "Ctrl+Shift+E", |t, w, cx| t.open_panel(
                    Panel::Files,
                    w,
                    cx
                ));
                item!(
                    "git-commit-horizontal",
                    "Commit or push",
                    "",
                    Self::git_dialog
                );
                item!("git-branch", "Switch branch", "", Self::branch_picker);
                item!("library", "Sources", "", |t, w, cx| t.show_modal(
                    Modal::Sources,
                    w,
                    cx
                ));
                item!("users-round", "Subagents", "", |t, w, cx| t.open_panel(
                    Panel::Agents,
                    w,
                    cx
                ));
                item!(
                    "git-branch",
                    "Review changes",
                    "Ctrl+Shift+G",
                    |t, w, cx| t.open_panel(Panel::Review, w, cx)
                );
                item!("square-terminal", "Terminal", "Ctrl+J", |t, w, cx| t
                    .open_panel(Panel::Terminal, w, cx));
                if self.panel.is_some() {
                    item!("panel-right", "Close panel", "Ctrl+W", |t, w, cx| t
                        .close_panel(w, cx));
                }
                if menu == Menu::View {
                    item!(
                        "maximize-2",
                        if self.web_zoom {
                            "Exit full view"
                        } else {
                            "Enter full view"
                        },
                        "Ctrl+Shift+F",
                        Self::full_view
                    );
                    item!(
                        "panels-top-left",
                        "Cycle workspace layout",
                        "Ctrl+Shift+B",
                        Self::step_layout
                    );
                    item!(
                        if self.attention.active {
                            "check"
                        } else {
                            "activity"
                        },
                        "Activity view",
                        "Ctrl+Alt+U",
                        |t, _, _| t.toggle_priority_view()
                    );
                    bar!();
                    item!("zoom-in", "Zoom in", "Ctrl++", |t, w, cx| t
                        .zoom(0.05, w, cx));
                    item!("zoom-out", "Zoom out", "Ctrl+-", |t, w, cx| t
                        .zoom(-0.05, w, cx));
                    item!("scan", "Actual size", "Ctrl+0", |t, w, cx| t
                        .zoom(0., w, cx));
                    bar!();
                    item!("refresh-cw", "Refresh chats", "Ctrl+R", |t, _, _| t
                        .session
                        .refresh(true));
                }
            }
            Menu::Help => {
                item!("keyboard", "Keyboard shortcuts", "Ctrl+/", |t, w, cx| t
                    .open_keys(w, cx));
                item!("book-open", "Codex documentation", "", |t, w, cx| t
                    .open_url("https://developers.openai.com/codex/", w, cx));
                item!("external-link", "App server reference", "", |t, w, cx| t
                    .open_url(
                        "https://developers.openai.com/codex/app-server/",
                        w,
                        cx
                    ));
                item!("info", "About Codex Rust", "", |t, w, cx| t.show_modal(
                    Modal::About,
                    w,
                    cx
                ));
            }
            Menu::Product => {
                item!("check", "Codex", "Local", |t, w, cx| t.focus_editor(w, cx));
                item!("message-square", "ChatGPT", "↗", |t, w, cx| t.open_url(
                    "https://chatgpt.com/",
                    w,
                    cx
                ));
                item!(
                    "message-circle-dashed",
                    "New Temporary Chat",
                    "Ctrl+Shift+N",
                    Self::temporary_chat
                );
                item!("folder-open", "Open project…", "Ctrl+O", |t, w, cx| t
                    .picker(true, w, cx));
                bar!();
                item!("blocks", "Skills", "", |t, w, cx| t.show_modal(
                    Modal::Skills,
                    w,
                    cx
                ));
                item!("puzzle", "Apps and plugins", "", |t, w, cx| t.show_modal(
                    Modal::Plugins,
                    w,
                    cx
                ));
                item!("archive", "Archived chats", "", |t, w, cx| t.show_modal(
                    Modal::Archived,
                    w,
                    cx
                ));
                item!("settings", "Settings", "Ctrl+,", |t, w, cx| t.show_modal(
                    Modal::Settings,
                    w,
                    cx
                ));
            }
            Menu::Account => {
                heading!(if self.session.signed_in {
                    self.session.name()
                } else {
                    "Account".into()
                });
                if self.session.signed_in {
                    if !self.session.account.is_empty() {
                        heading!(self.session.account.clone());
                    }
                    heading!(format!("{} plan", self.session.plan));
                    for limit in self.session.usage.summaries() {
                        heading!(limit);
                    }
                    item!("user-round", "Profile", "", |t, w, cx| t.show_modal(
                        Modal::Profile,
                        w,
                        cx
                    ));
                } else {
                    item!("log-in", "Sign in with ChatGPT", "", |t, _, _| {
                        t.login_waiting = true;
                        t.session.login()
                    });
                }
                bar!();
                item!("settings", "Settings", "Ctrl+,", |t, w, cx| t.show_modal(
                    Modal::Settings,
                    w,
                    cx
                ));
                item!("archive", "Archived chats", "", |t, w, cx| t.show_modal(
                    Modal::Archived,
                    w,
                    cx
                ));
                item!(
                    "refresh-cw",
                    "Reconnect server",
                    "Ctrl+Shift+R",
                    |t, w, cx| t.reconnect(w, cx)
                );
                item!("info", "About Codex Rust", "", |t, w, cx| t.show_modal(
                    Modal::About,
                    w,
                    cx
                ));
            }
            Menu::MarkRead => {
                let n = self.attention.confirmation.len();
                heading!(if n == 1 {
                    "Mark 1 chat as read?".to_string()
                } else {
                    format!("Mark {n} chats as read?")
                });
                heading!("Only loaded chats are included.");
                bar!();
                item!("check-check", "Mark as read", "", |t, _, _| t
                    .confirm_clear_unreads());
                item!("x", "Cancel", "Esc", |t, _, _| t.attention.confirmation =
                    Default::default());
            }
            Menu::Activity => {
                heading!("Show");
                item!(
                    option!(prefs.activity_priority),
                    "Priority section",
                    "",
                    |t, _, _| {
                        t.session.prefs.activity_priority = !t.prefs().activity_priority;
                        t.session.save()
                    }
                );
                item!(option!(prefs.activity_pins), "Pinned", "", |t, _, _| {
                    t.session.prefs.activity_pins = !t.prefs().activity_pins;
                    t.session.save()
                });
                item!("rotate-ccw", "Restore defaults", "", |t, _, _| {
                    t.session.prefs.activity_priority = true;
                    t.session.prefs.activity_pins = true;
                    t.session.save()
                });
                bar!();
                item!("check-check", "Mark all as read", "Shift+Esc", |t, _, _| t
                    .request_clear_unreads());
                item!("refresh-cw", "Clear read chats", "", |t, _, _| {
                    t.attention.held.clear();
                    t.attention.capture(&t.session)
                });
                item!(
                    "panel-left",
                    "Turn off activity view",
                    "Ctrl+Alt+U",
                    |t, _, _| t.toggle_priority_view()
                );
            }
            Menu::Sort => {
                item!("folder-plus", "Open project…", "Ctrl+O", |t, w, cx| t
                    .picker(true, w, cx));
                if self.session.catalog.available {
                    item!("layers", "New section…", "", |t, w, cx| {
                        t.target.clear();
                        t.show_modal(Modal::SectionNew, w, cx)
                    });
                    bar!();
                }
                item!(
                    if self.attention.active {
                        "check"
                    } else {
                        "activity"
                    },
                    "Activity view",
                    "Ctrl+Alt+U",
                    |t, _, _| t.toggle_priority_view()
                );
                if self.attention.active {
                    item!(
                        "sliders-horizontal",
                        "Activity view options",
                        "",
                        |t, _, _| t.popup(Menu::Activity)
                    );
                }
                bar!();
                heading!("Group by");
                item!(option!(prefs.show_projects), "Projects", "", |t, _, _| {
                    t.session.prefs.show_projects = true;
                    t.session.save()
                });
                item!(option!(!prefs.show_projects), "Recents", "", |t, _, _| {
                    t.session.prefs.show_projects = false;
                    t.session.save()
                });
                bar!();
                heading!("Sort by");
                item!(
                    option!(!prefs.order.manual && prefs.newest_first),
                    "Last updated",
                    "",
                    |t, _, _| {
                        t.session.prefs.order.manual = false;
                        t.session.prefs.newest_first = true;
                        t.session.save()
                    }
                );
                item!(
                    option!(!prefs.order.manual && !prefs.newest_first),
                    "Oldest first",
                    "",
                    |t, _, _| {
                        t.session.prefs.order.manual = false;
                        t.session.prefs.newest_first = false;
                        t.session.save()
                    }
                );
                item!(
                    option!(prefs.order.manual),
                    "Manual order",
                    "",
                    |t, _, _| {
                        t.session.prefs.order.manual = true;
                        t.session.save()
                    }
                );
                if !prefs.order.chats.is_empty() || !prefs.order.folders.is_empty() {
                    item!("rotate-ccw", "Reset manual order", "", |t, _, _| {
                        t.session.prefs.order = Default::default();
                        t.session.save()
                    });
                }
                bar!();
                item!(
                    option!(prefs.show_times),
                    "Show timestamps",
                    "",
                    |t, _, _| {
                        t.session.prefs.show_times = !t.prefs().show_times;
                        t.session.save()
                    }
                );
            }
            Menu::Project => {
                let project = self.target.clone();
                heading!(self.session.projects.label(&project));
                if !project.starts_with("section/") {
                    item!("square-pen", "New chat here", "", |t, w, cx| t.new_chat(
                        t.target.clone(),
                        w,
                        cx
                    ));
                    item!("folder-open", "Open in Explorer", "", |t, _, cx| {
                        let path = Path::new(&t.target);
                        if path.is_dir() {
                            cx.open_with_system(path)
                        }
                    });
                    item!("copy", "Copy path", "", |t, _, cx| clipboard(
                        t.target.clone(),
                        cx
                    ));
                    if self.session.projects.available {
                        if self.session.projects.by_path(&self.target).is_some() {
                            item!("pencil", "Edit project…", "", Self::edit_project);
                        } else {
                            item!(
                                "folder-plus",
                                "Add project to Codex…",
                                "",
                                Self::edit_project
                            );
                        }
                    }
                    item!("eye-off", "Hide from sidebar", "", |t, _, _| {
                        t.session.prefs.hidden.insert(t.target.clone());
                        t.session.save()
                    });
                } else {
                    if self
                        .session
                        .catalog
                        .sections
                        .iter()
                        .any(|s| Some(s.id.as_str()) == project.strip_prefix("section/"))
                    {
                        item!("pencil", "Rename section", "", |t, w, cx| {
                            t.target = t.target.trim_start_matches("section/").into();
                            t.show_modal(Modal::SectionRename, w, cx)
                        });
                        item!("trash", "Remove section…", "", |t, w, cx| {
                            t.target = t.target.trim_start_matches("section/").into();
                            t.show_modal(Modal::SectionDelete, w, cx)
                        });
                    }
                    item!("chevrons-up-down", "Toggle section", "", |t, _, _| {
                        if !t.session.prefs.collapsed.remove(&t.target) {
                            t.session.prefs.collapsed.insert(t.target.clone());
                        }
                        t.session.save()
                    });
                }
            }
            Menu::MoveToProject => {
                heading!("Assign to project");
                let current = self
                    .session
                    .threads
                    .iter()
                    .find(|o| o.id == self.target)
                    .map(|o| o.project_id.as_str())
                    .unwrap_or("");
                for project in &self.session.projects.items {
                    let id = project.id.clone();
                    item!(
                        if current == id { "check" } else { "folder" },
                        project.name,
                        "",
                        move |t, _, _| t.session.set_project(&t.target, &id)
                    );
                }
                if !current.is_empty() {
                    bar!();
                    item!("minus", "Clear assignment", "", |t, _, _| t
                        .session
                        .set_project(&t.target, ""));
                }
                bar!();
                heading!("Working folder stays the same");
            }
            Menu::MoveToSection => {
                heading!("Move to section");
                let current = self
                    .session
                    .threads
                    .iter()
                    .find(|o| o.id == self.target)
                    .map(|o| o.section_id.as_str())
                    .unwrap_or("");
                for section in &self.session.catalog.sections {
                    let id = section.id.clone();
                    item!(
                        if current == id { "check" } else { "layers" },
                        section.name,
                        "",
                        move |t, _, _| t.session.move_thread(t.target.clone(), Some(id.clone()))
                    );
                }
                if self.session.catalog.more.is_some() {
                    item!("plus", "Load more", "", |t, _, _| {
                        t.session.sections(true);
                        t.popup(Menu::MoveToSection)
                    });
                }
                if !current.is_empty() {
                    item!("minus", "Remove from section", "", |t, _, _| t
                        .session
                        .move_thread(t.target.clone(), None));
                }
                bar!();
                item!("plus", "New section…", "", |t, w, cx| t.show_modal(
                    Modal::SectionNew,
                    w,
                    cx
                ));
            }
            Menu::Thread | Menu::Title => {
                let key = self.target.clone();
                if self
                    .session
                    .chats
                    .get(&key)
                    .is_some_and(|c| c.temporary.is_some())
                {
                    item!("x", "Close chat", "Ctrl+W", |t, w, cx| t
                        .request_temp_close(&t.chat().draft_id.clone(), w, cx));
                    bar!()
                } else if !key.starts_with('@') {
                    let pinned = prefs.pinned.contains(&key);
                    item!(
                        "pin",
                        if pinned { "Unpin" } else { "Pin chat" },
                        "",
                        move |t, _, _| {
                            if pinned {
                                t.session.prefs.pinned.retain(|v| v != &t.target)
                            } else {
                                t.session.prefs.pinned.push(t.target.clone())
                            }
                            t.session.save()
                        }
                    );
                    if let Some(receipt) = self.session.projects.receipts.get(&key) {
                        let rev = receipt.revision.clone();
                        let unread = self.session.unread(&key);
                        item!(
                            if unread { "check" } else { "circle" },
                            if unread {
                                "Mark as read"
                            } else {
                                "Mark as unread"
                            },
                            "",
                            move |t, _, _| t.session.mark_unread(&t.target, &rev, !unread)
                        );
                    }
                    item!("app-window", "Open in new window", "", |t, w, cx| t
                        .launch_window(Some(t.target.clone()), w, cx));
                    item!("pencil", "Rename", "", |t, w, cx| t.show_modal(
                        Modal::Rename,
                        w,
                        cx
                    ));
                    if !self.session.projects.items.is_empty() {
                        item!("folder", "Assign to project", "›", |t, _, _| t
                            .popup(Menu::MoveToProject));
                    }
                    if self.session.catalog.available {
                        item!("layers", "Move to section", "›", |t, _, _| t
                            .popup(Menu::MoveToSection));
                    }
                    item!("git-fork", "Fork conversation", "", |t, w, cx| {
                        if t.session.active != t.target {
                            t.switch(t.target.clone(), w, cx)
                        }
                        t.session.fork()
                    });
                    item!("copy", "Copy thread ID", "", |t, _, cx| clipboard(
                        t.target.clone(),
                        cx
                    ));
                    item!("archive", "Archive", "", |t, w, cx| t.show_modal(
                        Modal::ConfirmArchive,
                        w,
                        cx
                    ));
                    bar!();
                }
                if menu == Menu::Title {
                    if self.session.can_side_chat() {
                        item!(
                            "messages-square",
                            "Open side chat",
                            "Ctrl+Alt+S",
                            |t, w, cx| t.show_side_chat(false, w, cx)
                        );
                    }
                    if self.session.stored() {
                        item!("target", "Chat goal", "", |t, w, cx| t.show_modal(
                            Modal::Goal,
                            w,
                            cx
                        ));
                    }
                    item!("search", "Find in chat", "Ctrl+F", |t, w, cx| t
                        .open_finder(false, w, cx));
                    item!("folder-open", "Open folder", "", |t, _, cx| {
                        let path = t.cwd();
                        if Path::new(&path).is_dir() {
                            cx.open_with_system(Path::new(&path))
                        }
                    });
                    if self.chat().resumed {
                        item!("minimize-2", "Compact context", "", |t, _, _| t
                            .session
                            .compact());
                    }
                }
                item!("square-pen", "New chat", "Ctrl+N", |t, w, cx| t.new_chat(
                    String::new(),
                    w,
                    cx
                ));
            }
            Menu::Share => {
                if self.session.stored() {
                    item!("link", "Copy chat link", "Ctrl+Alt+L", |t, _, cx| t
                        .copy_link(cx));
                }
                if self.session.stored()
                    && !self.chat().info.archived
                    && crate::startup::valid(&self.session.active)
                {
                    let identity = self.session.active.clone();
                    item!(
                        "external-link",
                        "Open in installed app",
                        "↗",
                        move |t, _, cx| {
                            if t.session.active == identity
                                && t.session.stored()
                                && !t.chat().info.archived
                            {
                                cx.open_url(&format!("codex://threads/{identity}"))
                            }
                        }
                    );
                }
                if self.session.reading_transcript() {
                    item!("x", "Cancel export", "", |t, _, _| t
                        .session
                        .stop_transcript());
                } else if self.session.stored() {
                    item!("copy", "Copy as Markdown", "", |t, _, _| t
                        .session
                        .request_transcript(false));
                    item!("download", "Save as Markdown…", "", |t, _, _| t
                        .session
                        .request_transcript(true));
                }
                if self.session.stored() {
                    item!("link", "Copy thread ID", "", |t, _, cx| clipboard(
                        t.session.active.clone(),
                        cx
                    ));
                }
                item!("folder", "Copy folder path", "", |t, _, cx| clipboard(
                    t.cwd(),
                    cx
                ));
            }
            Menu::Add => {
                item!(
                    if self.chat().planning == Some(true) {
                        "check"
                    } else {
                        "list-checks"
                    },
                    "Plan mode",
                    "Shift+Tab",
                    |t, w, cx| t.toggle_planning(w, cx)
                );
                if self.session.can_side_chat() {
                    item!(
                        "messages-square",
                        "Open side chat",
                        "Ctrl+Alt+S",
                        |t, w, cx| t.show_side_chat(false, w, cx)
                    );
                }
                if self.session.stored() {
                    item!("target", "Chat goal", "", |t, w, cx| t.show_modal(
                        Modal::Goal,
                        w,
                        cx
                    ));
                }
                bar!();
                item!("paperclip", "Add files…", "", |t, w, cx| t
                    .picker(false, w, cx));
                item!("folder-open", "Browse project files", "", |t, w, cx| t
                    .open_panel(Panel::Files, w, cx));
                item!("blocks", "Skills", "", |t, w, cx| t.show_modal(
                    Modal::Skills,
                    w,
                    cx
                ));
                item!("puzzle", "Apps and plugins", "", |t, w, cx| t.show_modal(
                    Modal::Plugins,
                    w,
                    cx
                ));
                if self.browser.current().is_some_and(|t| !t.url.is_empty()) {
                    item!("globe", "Add current URL", "", |t, w, cx| t
                        .attach_url(w, cx));
                }
            }
            Menu::Location => {
                heading!("Where should this chat run?");
                let choices: [(&str, &str, &'static str, &'static str, MenuAction); 2] = [
                    (
                        "On your computer",
                        "Use the local Codex CLI in this folder",
                        "monitor",
                        "check",
                        Rc::new(|t, w, cx| t.focus_editor(w, cx)),
                    ),
                    (
                        "In the cloud",
                        "Open ChatGPT and choose Work in → Cloud",
                        "cloud",
                        "arrow-up-right",
                        Rc::new(|t, w, cx| {
                            t.open_url("https://chatgpt.com/", w, cx);
                            t.notify_success("Your draft and files stayed in this chat", cx)
                        }),
                    ),
                ];
                for (title, description, asset, status, action) in choices {
                    let num = children.len();
                    let index = self.menu_keys.callbacks.borrow().len();
                    self.menu_keys
                        .callbacks
                        .borrow_mut()
                        .push((num, Rc::clone(&action)));
                    let control = tile(("where-to-run", index), cx, move |t, w, cx| {
                        action(t, w, cx)
                    })
                    .h(px(57.))
                    .w_full()
                    .flex_shrink_0()
                    .px(px(10.))
                    .rounded(px(9.))
                    .gap(px(10.))
                    .when(self.menu_keys.selected == Some(index), |s| {
                        s.bg(rgb(c.badge))
                    })
                    .hover(move |v| v.bg(rgb(c.badge)))
                    .child(icon(asset, 17., c.subtle))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(1.))
                            .child(
                                label(title.to_owned())
                                    .text_size(px(13.5))
                                    .line_height(px(20.)),
                            )
                            .child(
                                label(description.to_owned())
                                    .text_size(px(12.))
                                    .line_height(px(17.))
                                    .text_color(rgb(c.muted)),
                            ),
                    )
                    .child(icon(status, 15., c.subtle));
                    children.push(control.into_any_element());
                    total += 57.;
                }
                bar!();
                item!("folder", "Choose project", "", |t, w, cx| t.show_modal(
                    Modal::Project,
                    w,
                    cx
                ));
                item!("copy", "Copy folder path", "", |t, _, cx| clipboard(
                    t.cwd(),
                    cx
                ));
            }
            Menu::Access => {
                heading!("Permissions");
                for (i, a) in [Access::ReadOnly, Access::Workspace, Access::Full]
                    .into_iter()
                    .enumerate()
                {
                    let ico = if a == self.chat().access {
                        "check"
                    } else {
                        ["eye", "shield", "shield-alert"][i]
                    };
                    item!(ico, a.title(), "", move |t, _, _| if a == Access::Full {
                        t.popup(Menu::ConfirmFull)
                    } else {
                        t.session.chat_mut().access = a.clone()
                    });
                }
            }
            Menu::ConfirmFull => {
                heading!("Allow full access for this chat?");
                children.push(div().px(px(9.)).py(px(7.)).text_color(rgb(c.subtle)).text_size(px(13.)).child("Codex can edit files outside the project and run commands without asking you. This applies to future turns in this chat.").into_any_element());
                total += 96.;
                item!("shield-alert", "Allow full access", "", |t, _, _| t
                    .session
                    .chat_mut()
                    .access =
                    Access::Full);
                item!("x", "Cancel", "", |_, _, _| {});
            }
            Menu::Models => {
                heading!("Model");
                for m in &self.session.models {
                    let id = m.id.clone();
                    item!(
                        if self.chat().info.model == m.id {
                            "check"
                        } else {
                            "circle"
                        },
                        m.label,
                        if m.is_default { "Default" } else { "" },
                        move |t, _, _| t.session.choose_model(id.clone())
                    );
                }
                if self.session.models.is_empty() {
                    item!("refresh-cw", "Reconnect", "", |t, w, cx| t.reconnect(w, cx));
                }
                bar!();
                item!(
                    "brain",
                    "Reasoning effort",
                    effort_label(&self.chat().info.effort),
                    |t, _, _| t.popup(Menu::Effort)
                );
                if self.session.model().is_some_and(|m| m.tiers.len() > 1) {
                    item!("zap", "Speed", self.session.speed_label(), |t, _, _| t
                        .popup(Menu::Speed));
                }
            }
            Menu::Speed => {
                heading!("Speed");
                let selected = self.session.tier().map(|tier| tier.id.as_str());
                if let Some(m) = self.session.model() {
                    for tier in &m.tiers {
                        let id = tier.id.clone();
                        let key = if id == "default" { "" } else { "More usage" };
                        item!(
                            if selected == Some(&id) {
                                "check"
                            } else if id == "default" {
                                "circle"
                            } else {
                                "zap"
                            },
                            tier.title,
                            key,
                            move |t, _, _| {
                                t.session.set_speed(Some(&id));
                            }
                        );
                        if !key.is_empty() {
                            children.push(
                                div()
                                    .flex_shrink_0()
                                    .w_full()
                                    .pl(px(33.))
                                    .pr(px(11.))
                                    .pb(px(6.))
                                    .text_color(rgb(c.muted))
                                    .text_size(px(12.))
                                    .line_height(px(17.))
                                    .child(tier.note.clone())
                                    .into_any_element(),
                            );
                            total += if tier.note.len() > 38 { 46. } else { 28. }
                        }
                    }
                }
                bar!();
                if self.chat().speed.selected.is_some() {
                    item!("rotate-ccw", "Use chat default", "", |t, _, _| {
                        t.session.set_speed(None);
                    });
                }
                children.push(div().flex_shrink_0().w_full().px(px(10.)).py(px(6.)).text_color(rgb(c.muted)).text_size(px(12.5)).line_height(px(18.)).child("Applies when you start a new turn in this chat and window. Queued messages use the server’s settings.").into_any_element());
                total += 75.;
            }
            Menu::Effort => {
                heading!("Reasoning effort");
                if let Some(model) = self.session.model() {
                    for id in &model.efforts {
                        let effort = id.clone();
                        item!(
                            option!(id == &self.chat().info.effort),
                            effort_label(id),
                            if id == &model.default_effort {
                                "Default"
                            } else {
                                ""
                            },
                            move |t, _, _| t.session.choose_effort(effort.clone())
                        );
                    }
                }
                if self.session.models.is_empty() {
                    heading!("Waiting for models…");
                }
            }
            Menu::ReviewTarget => {
                heading!("Request code review");
                if self.chat().info.cwd.is_empty() {
                    item!("folder", "Choose project…", "", |t, w, cx| t.show_modal(
                        Modal::Project,
                        w,
                        cx
                    ));
                } else if self.chat().busy() || self.chat().queue.pending {
                    heading!("Wait for the current turn to finish");
                } else {
                    for kind in ReviewKind::ALL {
                        item!(
                            match kind {
                                ReviewKind::Working => "file-diff",
                                ReviewKind::Base => "git-branch",
                                ReviewKind::Commit => "git-commit-horizontal",
                                ReviewKind::Instructions => "pencil",
                            },
                            kind.label(),
                            "",
                            move |t, w, cx| {
                                t.review_kind = kind;
                                t.show_modal(Modal::StartReview, w, cx)
                            }
                        );
                    }
                }
            }
            Menu::Tab => {
                item!("plus", "New tab to the right", "", |t, w, cx| t
                    .tab_to_right(false, w, cx));
                if let Some(i) = self.tab_target() {
                    item!("pencil", "Rename", "", |t, w, cx| t.show_modal(
                        Modal::RenameTab,
                        w,
                        cx
                    ));
                    if !self.browser.tabs[i].url.is_empty() {
                        item!(
                            "copy",
                            "Copy URL",
                            "",
                            |t, _, cx| if let Some(i) = t.tab_target() {
                                clipboard(t.browser.tabs[i].url.clone(), cx)
                            }
                        );
                        item!("copy-plus", "Duplicate", "", |t, w, cx| t
                            .tab_to_right(true, w, cx));
                        item!(
                            "external-link",
                            "Open in external browser",
                            "",
                            |t, _, cx| if let Some(i) = t.tab_target()
                                && browser::allowed(&t.browser.tabs[i].url)
                            {
                                cx.open_url(&t.browser.tabs[i].url)
                            }
                        );
                        let muted = self.browser.tabs[i].muted;
                        item!(
                            if muted { "volume-2" } else { "volume-x" },
                            if muted { "Unmute tab" } else { "Mute tab" },
                            "",
                            |t, _, _| if let Some(i) = t.tab_target() {
                                t.toggle_tab_mute(t.browser.tabs[i].id)
                            }
                        );
                        item!(
                            "refresh-cw",
                            "Reload",
                            "",
                            |t, _, _| if let Some(i) = t.tab_target()
                                && let Some(page) = &t.browser.tabs[i].view
                            {
                                page.reload()
                            }
                        );
                    }
                    if i + 1 < self.browser.tabs.len() {
                        item!(
                            "arrow-right-to-line",
                            "Close tabs to the right",
                            "",
                            |t, w, cx| if let Some(i) = t.tab_target() {
                                t.browser.close_after(i);
                                t.reveal_tab(w, cx);
                                t.sync_url(w, cx)
                            }
                        );
                    }
                    if self.browser.tabs.len() > 1 {
                        item!(
                            "copy-x",
                            "Close other tabs",
                            "Ctrl+Alt+W",
                            |t, w, cx| if let Some(i) = t.tab_target() {
                                t.browser.close_others(i);
                                t.reveal_tab(w, cx);
                                t.sync_url(w, cx)
                            }
                        );
                    }
                    bar!();
                    item!(
                        "x",
                        "Close tab",
                        "",
                        |t, w, cx| if let Some(i) = t.tab_target() {
                            t.close_tab(i, w, cx)
                        }
                    );
                }
                if !self.browser.closed.is_empty() {
                    item!("undo-2", "Reopen closed tab", "Ctrl+Shift+T", |t, w, cx| t
                        .reopen_tab(w, cx));
                }
            }
            Menu::Web => {
                item!(
                    "download",
                    if self.downloads.pending() {
                        "Downloads · Waiting"
                    } else {
                        "Downloads"
                    },
                    "",
                    |t, w, cx| t.show_modal(Modal::Downloads, w, cx)
                );
                if self
                    .browser
                    .current()
                    .is_some_and(|t| browser::allowed(&t.url))
                {
                    let marked = self
                        .browser
                        .current()
                        .is_some_and(|t| self.saved.library.items.iter().any(|b| b.url == t.url));
                    item!(
                        "bookmark",
                        if marked {
                            "Edit bookmark…"
                        } else {
                            "Bookmark this tab…"
                        },
                        "Ctrl+D",
                        Self::bookmark_current
                    );
                }
                item!("history", "History", "Ctrl+H", |t, w, cx| t.show_modal(
                    Modal::History,
                    w,
                    cx
                ));
                item!("book-marked", "Bookmark manager", "", |t, w, cx| t
                    .show_modal(Modal::Bookmarks, w, cx));
                bar!();
                if !self.browser.closed.is_empty() {
                    item!("undo-2", "Reopen closed tab", "Ctrl+Shift+T", |t, w, cx| t
                        .reopen_tab(w, cx));
                }
                item!("plus", "New tab", "Ctrl+T", |t, w, cx| t.add_tab(w, cx));
                if self
                    .browser
                    .current()
                    .is_some_and(|tab| !tab.url.is_empty())
                {
                    item!("copy", "Copy address", "", |t, _, cx| if let Some(tab) =
                        t.browser.current()
                    {
                        clipboard(tab.url.clone(), cx)
                    });
                    item!(
                        "external-link",
                        "Open in browser",
                        "",
                        |t, _, cx| if let Some(tab) = t.browser.current()
                            && browser::allowed(&tab.url)
                        {
                            cx.open_url(&tab.url)
                        }
                    );
                    item!("search", "Find in page", "Ctrl+F", Self::open_page_find);
                    item!(
                        "message-square",
                        "Annotate this page",
                        "Ctrl+Shift+.",
                        Self::toggle_annotation
                    );
                    item!("camera", "Attach page screenshot", "", |t, w, cx| t
                        .begin_web_tool(browser::Intent::Screenshot, w, cx));
                    item!("paperclip", "Add URL to chat", "", |t, w, cx| t
                        .attach_url(w, cx));
                    bar!();
                    item!("zoom-in", "Zoom in", "", |t, _, _| t.browser.scale(0.1));
                    item!("zoom-out", "Zoom out", "", |t, _, _| t.browser.scale(-0.1));
                    item!("scan", "Reset zoom", "", |t, _, _| t.browser.scale(0.));
                }
                item!("x", "Close tab", "Ctrl+W", |t, w, cx| t.close_tab(
                    t.browser.active,
                    w,
                    cx
                ));
            }
            Menu::Limits => {
                heading!("Usage");
                for limit in self.session.usage.windows.iter().flatten() {
                    let detail = usage::meter_row(limit, c, true);
                    children.push(detail.into_any_element());
                    total += 65.;
                }
                if self.session.usage.windows.iter().all(Option::is_none) {
                    for summary in self.session.usage.summaries() {
                        heading!(summary);
                    }
                }
                bar!();
                item!("chart-no-axes-column", "Manage usage", "", |t, w, cx| {
                    t.show_modal(Modal::Settings, w, cx);
                    t.select_page(settings::Page::Usage, cx)
                });
                item!("settings", "Settings", "Ctrl+,", |t, w, cx| t.show_modal(
                    Modal::Settings,
                    w,
                    cx
                ));
            }
            Menu::Usage => {
                let (used, max) = self.chat().usage;
                heading!("Context window");
                if !self.chat().info.branch.is_empty() {
                    heading!(format!("Branch · {}", self.chat().info.branch));
                }
                heading!(
                    if let Some(percent) = used.saturating_mul(100).checked_div(max) {
                        format!("{percent}% used · {used} / {max}")
                    } else {
                        "Available after the next turn".into()
                    }
                );
                if self.chat().resumed {
                    item!("minimize-2", "Compact context", "", |t, _, _| t
                        .session
                        .compact());
                }
            }
            Menu::Queued => {
                if let Some(i) = self
                    .chat()
                    .queue
                    .rows
                    .iter()
                    .position(|v| v.id == self.target)
                {
                    let row = self.chat().queue.rows[i].clone();
                    let edit = row.clone();
                    let up = row.clone();
                    let down = row.clone();
                    item!(
                        "pencil",
                        if row.editable() {
                            "Edit message"
                        } else {
                            "Preview message"
                        },
                        "",
                        move |t, w, cx| t.edit_queued_dialog(edit.clone(), w, cx)
                    );
                    if i > 0 {
                        item!("arrow-up", "Move up", "", move |t, _, _| t
                            .session
                            .reorder_queued(&up, -1));
                    }
                    if i + 1 < self.chat().queue.rows.len() {
                        item!("arrow-down", "Move down", "", move |t, _, _| t
                            .session
                            .reorder_queued(&down, 1));
                    }
                    bar!();
                    item!("trash", "Remove from queue", "", move |t, _, _| t
                        .session
                        .remove_queued(&row));
                }
            }
            Menu::Working => {
                heading!("Current turn");
                for (text, done) in &self.chat().plan {
                    heading!(format!("{}  {text}", if *done { "✓" } else { "○" }));
                }
                if self.chat().plan.is_empty() {
                    heading!("Waiting for Codex");
                }
                item!("square", "Stop", "Esc", |t, _, _| t
                    .session
                    .stop(t.session.active.clone()));
            }
        }
        let max_h = f32::min(total, height - 26.);
        let (x, y) = self.menu_xy;
        let x = (x - 12.).clamp(6., (width - menu_w - 6.).max(6.));
        let y = if y + max_h + 16. < height {
            y + 12.
        } else {
            (y - max_h - 10.).max(6.)
        };
        let enter = self.motion.menu_opacity;
        let dy = if y < self.menu_xy.1 { 5. } else { -5. };
        col()
            .id("popup-menu")
            .track_scroll(&self.menu_keys.scroll)
            .absolute()
            .opacity(enter)
            .left(px(x))
            .top(px(y + dy * (1. - enter)))
            .w(px(menu_w))
            .max_h(px(max_h))
            .overflow_y_scroll()
            .rounded(px(14.))
            .border_1()
            .border_color(rgb(c.badge))
            .bg(rgb(c.pop))
            .p(px(5.))
            .shadow_lg()
            .text_size(px(13.4))
            .text_color(rgb(c.fg))
            .occlude()
            .children(children)
            .on_mouse_down_out(cx.listener(|t, _, _, cx| {
                t.menu = None;
                cx.notify()
            }))
    }
}
