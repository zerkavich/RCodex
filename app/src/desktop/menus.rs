use super::*;
use std::{cell::{Cell, RefCell}, rc::Rc};
type MenuAction = Rc<dyn Fn(&mut Desktop, &mut Win, &mut Cx)>;
#[derive(Default)]
pub(super) struct MenuKeys {
    selected: Option<usize>,
    scroll: ScrollHandle,
    callbacks: RefCell<Vec<(usize, MenuAction)>>,
}
pub(super) fn menu_width(menu: Menu) -> f32 {
    match menu {
        Menu::Location | Menu::Speed | Menu::Working | Menu::ConfirmFull => 340.,
        Menu::Add => 540.,
        Menu::MarkRead | Menu::Activity | Menu::Sort => 294.,
        Menu::Panels | Menu::View | Menu::HeaderActions => 296.,
        Menu::Limits | Menu::Account | Menu::Models | Menu::Access | Menu::ComposerAccess => 282.,
        _ => 242.,
    }
}

#[derive(Clone, Copy)]
pub(super) enum ShareAnchor {
    Button(Bounds<Pixels>),
    ReplacedMenu(Point<Pixels>),
}

fn share_menu_position(
    anchor: ShareAnchor,
    menu_w: f32,
    width: f32,
    height: f32,
) -> (f32, f32) {
    let (x, y) = match anchor {
        ShareAnchor::Button(bounds) => (f32::from(bounds.right()) - menu_w, f32::from(bounds.bottom()) + 4.),
        ShareAnchor::ReplacedMenu(origin) => (f32::from(origin.x), f32::from(origin.y)),
    };
    (
        x.clamp(6., (width - menu_w - 6.).max(6.)),
        y.clamp(6., (height - 46.).max(6.)),
    )
}

pub(super) fn access_icon(access: &Access) -> &'static str {
    match access {
        Access::ReadOnly => "eye",
        Access::Workspace => "shield-check",
        Access::Full => "shield-alert",
    }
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
    pub(super) fn anchored_composer_menu(
        &self,
        menu: Menu,
        width: f32,
        height: f32,
        cx: &mut Cx,
    ) -> Option<Deferred> {
        let anchor = if menu == Menu::Add {
            self.composer_bounds.get()
        } else {
            self.composer_access_bounds.get()
        }.filter(|bounds| bounds.top() > px(16.))?;
        let card = self.menu_view(menu, width, height, cx);
        let gap_y = if menu == Menu::Add { 5. } else { 8. };
        Some(deferred(
            anchored()
                .anchor(Anchor::BottomLeft)
                .position(point(anchor.left(), anchor.top() - px(gap_y)))
                .child(card),
        ))
    }

    pub(super) fn menu_view(&self, menu: Menu, width: f32, height: f32, cx: &mut Cx) -> Tile {
        let c = self.colors();
        let add = (menu == Menu::Add)
            .then(|| self.composer_bounds.get())
            .flatten();
        let menu_w = add.map_or_else(
            || menu_width(menu).min((width - 14.).max(0.)),
            |bounds| f32::from(bounds.size.width),
        );
        let mut children: Vec<AnyElement> = vec![];
        let header_origin = Rc::new(Cell::new(None));
        let mut total = 12.;
        self.menu_keys.callbacks.borrow_mut().clear();
        macro_rules! item {
            ($icon:expr,$name:expr,$key:expr,$action:expr) => {
                item!($icon, $name, $key, $action, "")
            };
            ($icon:expr,$name:expr,$key:expr,$action:expr,$description:expr) => {{
                let description = $description;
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
                let row_height = if menu == Menu::Add { 34. } else { 33. };
                let button = tile(("menu-option", num), cx, move |t, w, cx| action(t, w, cx))
                    .when(self.menu_keys.selected == Some(index), |s| {
                        s.bg(rgb(c.pop_hover))
                    })
                    .gap(px(match menu {
                        Menu::Panels | Menu::View => 6.,
                        Menu::Add => 7.,
                        _ => 9.,
                    }))
                    .w_full()
                    .h(px(row_height))
                    .px(px(if menu == Menu::Add { 7. } else { 9. }))
                    .flex_shrink_0()
                    .rounded(px(if menu == Menu::Add { 8. } else { 7. }))
                    .hover(move |s| s.bg(rgb(c.pop_hover)))
                    .child(icon(img, 15., c.subtle))
                    .child(label(title).when(description.is_empty(), |s| s.flex_1()))
                    .when(!description.is_empty(), |s| {
                        s.child(
                            label(description)
                                .flex_1()
                                .text_size(px(12.))
                                .text_color(rgb(c.muted)),
                        )
                    })
                    .when(!right.is_empty(), |s| {
                        s.child(
                            label(right)
                                .flex_shrink_0()
                                .text_size(px(11.8))
                                .text_color(rgb(c.muted))
                                .when(menu == Menu::Add, |badge| {
                                    badge
                                        .rounded(px(5.))
                                        .px(px(5.))
                                        .py(px(2.))
                                        .bg(rgb(c.pop_border))
                                }),
                        )
                    });
                children.push(button.into_any_element());
                total += row_height;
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
            Menu::Message => {
                if let Some(message) = self.chat().messages.iter().find(|m| m.id == self.target) {
                    let text = message.text.clone();
                    item!("copy", tr("Copy"), "", move |_, _, cx| clipboard(
                        text.clone(),
                        cx
                    ));
                    let details_id = message.id.clone();
                    item!("info", tr("Request details"), "", move |t, w, cx| {
                        t.show_message_details(
                            conversation::ChatSource::Main,
                            details_id.clone(),
                            w,
                            cx,
                        );
                    });
                    if self.session.stored()
                        && !self.chat().info.archived
                        && message
                            .turn_id()
                            .is_some_and(|id| Some(id) != self.chat().turn.as_deref())
                    {
                        let id = message.id.clone();
                        item!("git-fork", tr("Branch in new chat"), "", move |t, _, _| {
                            t.session.branch(Some(&id));
                        });
                    }
                }
            }
            Menu::Output => {
                use resources::Action;
                if let Some(file) = self.find_output(&self.target) {
                    heading!(file.name);
                    if file.preview || resources::can_loopback_preview(&file.path) {
                        let href = self.target.clone();
                        item!(
                            "file-text",
                            tr("Открыть файл"),
                            "",
                            move |t, w, cx| t.output_action(&href, Action::Open, w, cx)
                        );
                    }
                    let href = self.target.clone();
                    item!(
                        "folder-open",
                        tr("Показать в проводнике"),
                        "",
                        move |t, w, cx| t.output_action(&href, Action::Reveal, w, cx)
                    );
                    let href = self.target.clone();
                    item!(
                        "paperclip",
                        tr("Прикрепить к чату"),
                        "",
                        move |t, w, cx| t.output_action(&href, Action::Attach, w, cx)
                    );
                    let path = file.path.to_string_lossy().into_owned();
                    item!(
                        "copy",
                        tr("Копировать путь"),
                        "",
                        move |_, _, cx| clipboard(path.clone(), cx)
                    );
                    bar!();
                    let href = self.target.clone();
                    item!(
                        "download",
                        tr("Скачать копию"),
                        "",
                        move |t, w, cx| t.output_action(&href, Action::Save, w, cx)
                    );
                } else {
                    heading!(tr("Ссылка на файл изменилась."))
                }
            }
            Menu::Attachment => {
                heading!(file_name(&self.target));
                item!(
                    "copy",
                    tr("Копировать путь"),
                    "",
                    |t, _, cx| { clipboard(t.target.clone(), cx) }
                );
                item!("folder-open", tr("Show in Explorer"), "", |t, _, cx| cx
                    .reveal_path(Path::new(&t.target)));
                item!("x", tr("Remove attachment"), "", |t, _, _| {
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
                    item!("copy", tr("Копировать"), "Ctrl+C", Self::copy_terminal);
                } else {
                    item!(
                        "copy",
                        tr("Copy screen"),
                        "Ctrl+Shift+C",
                        Self::copy_terminal
                    );
                }
                item!(
                    "clipboard",
                    tr("Paste as one line"),
                    "Ctrl+V",
                    Self::paste_terminal
                );
                item!(
                    "search",
                    tr("Find in terminal"),
                    "Ctrl+F",
                    Self::open_terminal_search
                );
                bar!();
                item!(
                    "square-terminal",
                    tr("New terminal"),
                    "Ctrl+Shift+`",
                    Self::start_terminal
                );
            }
            Menu::FileMode => {
                use workspace::preview::Mode;
                heading!(tr("Choose file view"));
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
                heading!(tr("Diff display"));
                for (mode, name) in [
                    (Mode::Auto, tr("Auto")),
                    (Mode::Unified, tr("Unified diff")),
                    (Mode::Split, tr("Split diff")),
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
                item!(option!(prefs.diff_wrap), tr("Word wrap"), "", |t, _, _| {
                    t.session.prefs.diff_wrap = !t.prefs().diff_wrap;
                    t.session.save()
                });
                item!(
                    option!(prefs.diff_symbols),
                    tr("Show diff symbols"),
                    "",
                    |t, _, _| {
                        t.session.prefs.diff_symbols = !t.prefs().diff_symbols;
                        t.session.save()
                    }
                );
                item!(
                    option!(self.review.skip_generated),
                    tr("Filter generated files"),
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
                        tr("Open"),
                        "",
                        move |t, w, cx| t.open_files(Some(p.clone()), w, cx)
                    );
                    let p = path.clone();
                    item!(
                        "paperclip",
                        tr("Прикрепить к чату"),
                        "",
                        move |t, w, cx| {
                            t.attach(std::slice::from_ref(&p));
                            t.return_from_web(w, cx)
                        }
                    );
                    bar!();
                }
                if !context || folder {
                    let folder = dir.clone();
                    item!("file-plus", tr("New file…"), "", move |t, w, cx| t
                        .prepare_file(Modal::NewFile, Some(folder.clone()), w, cx));
                    let folder = dir.clone();
                    item!("folder-plus", tr("New folder…"), "", move |t, w, cx| t
                        .prepare_file(Modal::NewFolder, Some(folder.clone()), w, cx));
                }
                if !context && self.files.allow_copy() {
                    item!("copy-plus", tr("Save a copy…"), "", |t, w, cx| t
                        .prepare_file(Modal::CopyFile, None, w, cx));
                }
                bar!();
                let p = path.to_string_lossy().into_owned();
                item!(
                    "copy",
                    tr("Копировать путь"),
                    "",
                    move |_, _, cx| clipboard(p.clone(), cx)
                );
                let rel = self.files.file_relative(&path);
                if !rel.is_empty() {
                    item!("copy", tr("Copy relative path"), "", move |_, _, cx| {
                        clipboard(rel.clone(), cx)
                    });
                }
                item!(
                    "folder-open",
                    tr("Show in Explorer"),
                    "",
                    move |_, _, cx| cx.open_with_system(&dir)
                );
                item!("file-search", tr("Search files"), "Ctrl+P", |t, w, cx| t
                    .open_search(palette::Scope::Files, w, cx));
            }
            Menu::File => {
                item!("app-window", tr("Новое окно"), "", |t, w, cx| t
                    .launch_window(None, w, cx));
                item!(
                    "square-pen",
                    tr("Новый чат"),
                    "Ctrl+N",
                    |t, w, cx| t.new_chat(String::new(), w, cx)
                );
                item!(
                    "message-circle-dashed",
                    tr("Новый временный чат"),
                    "Ctrl+Shift+N",
                    Self::temporary_chat
                );
                if self.session.projects.available {
                    item!("folder-plus", tr("Новый проект…"), "", Self::create_project);
                }
                item!(
                    "folder-open",
                    tr("Открыть проект…"),
                    "Ctrl+O",
                    |t, w, cx| t.picker(true, w, cx)
                );
                if self.session.catalog.available {
                    item!(
                        "layers",
                        tr("Новый раздел…"),
                        "",
                        |t, w, cx| {
                            t.target.clear();
                            t.show_modal(Modal::SectionNew, w, cx)
                        }
                    );
                }
                item!(
                    "search",
                    tr("Открыть меню команд"),
                    "Ctrl+K",
                    |t, w, cx| t.show_modal(Modal::Search, w, cx)
                );
                item!(
                    "file-search",
                    tr("Поиск файлов…"),
                    "Ctrl+P",
                    |t, w, cx| t.open_search(palette::Scope::Files, w, cx)
                );
                bar!();
                item!("pencil", tr("Черновики"), "", |t, w, cx| t
                    .show_modal(Modal::Drafts, w, cx));
                item!(
                    "paperclip",
                    tr("Прикрепить файлы…"),
                    "Ctrl+U",
                    |t, w, cx| t.picker(false, w, cx)
                );
                item!("archive", tr("Архив чатов"), "", |t, w, cx| t
                    .show_modal(Modal::Archived, w, cx));
                bar!();
                item!(
                    "settings",
                    tr("Настройки"),
                    "Ctrl+,",
                    |t, w, cx| t.show_modal(Modal::Settings, w, cx)
                );
                item!("x", tr("Закрыть окно"), "Alt+F4", |t, w, cx| t
                    .request_close(w, cx));
            }
            Menu::Edit => {
                for (icon, title, key) in [
                    ("undo-2", tr("Отменить"), "z"),
                    ("redo-2", tr("Повторить"), "y"),
                    ("scissors", tr("Вырезать"), "x"),
                    ("copy", tr("Копировать"), "c"),
                    ("clipboard", tr("Вставить"), "v"),
                    ("text-select", tr("Выделить всё"), "a"),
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
                item!(
                    "search",
                    tr("Найти в чате"),
                    "Ctrl+F",
                    |t, w, cx| t.open_finder(false, w, cx)
                );
            }
            Menu::View | Menu::Panels => {
                item!(
                    "panel-left",
                    if prefs.sidebar_hidden {
                        tr("Показать боковую панель")
                    } else {
                        tr("Скрыть боковую панель")
                    },
                    "Ctrl+B",
                    |t, _, _| t.toggle_sidebar()
                );
                bar!();
                if menu == Menu::Panels {
                    item!("list-tree", tr("Summary"), "", |t, w, cx| t.open_panel(
                        Panel::Summary,
                        w,
                        cx
                    ));
                }
                if self.session.can_side_chat() {
                    item!(
                        "messages-square",
                        tr("Дополнительный чат"),
                        "Ctrl+Alt+S",
                        |t, w, cx| t.show_side_chat(false, w, cx)
                    );
                }
                item!("globe", tr("Браузер"), "", |t, w, cx| t.open_panel(
                    Panel::Browser,
                    w,
                    cx
                ));
                item!("folder", tr("Файлы"), "Ctrl+Shift+E", |t, w, cx| t
                    .open_panel(Panel::Files, w, cx));
                item!(
                    "git-commit-horizontal",
                    tr("Коммит или отправка"),
                    "",
                    Self::git_dialog
                );
                item!(
                    "git-branch",
                    tr("Переключить ветку"),
                    "",
                    Self::branch_picker
                );
                item!("library", tr("Источники"), "", move |t, w, cx| {
                    if menu == Menu::Panels {
                        t.open_panel(Panel::Sources, w, cx);
                    } else {
                        t.show_modal(Modal::Sources, w, cx);
                    }
                });
                item!("users-round", tr("Субагенты"), "", |t, w, cx| t
                    .open_panel(Panel::Agents, w, cx));
                item!(
                    "git-branch",
                    tr("Изменения"),
                    "Ctrl+Shift+G",
                    |t, w, cx| t.open_panel(Panel::Review, w, cx)
                );
                item!(
                    "square-terminal",
                    tr("Терминал"),
                    "Ctrl+J",
                    |t, w, cx| t.open_panel(Panel::Terminal, w, cx)
                );
                if self.panel.is_some() {
                    item!(
                        "panel-right",
                        tr("Закрыть панель"),
                        "Ctrl+W",
                        |t, w, cx| t.close_panel(w, cx)
                    );
                }
                if menu == Menu::View {
                    item!(
                        "maximize-2",
                        if self.web_zoom {
                            tr("Выйти из полноэкранного режима")
                        } else {
                            tr("Полноэкранный режим")
                        },
                        "Ctrl+Shift+F",
                        Self::full_view
                    );
                    item!(
                        "panels-top-left",
                        tr("Переключить компоновку"),
                        "Ctrl+Shift+B",
                        Self::step_layout
                    );
                    item!(
                        if self.attention.active {
                            "check"
                        } else {
                            "activity"
                        },
                        tr("Активность"),
                        "Ctrl+Alt+U",
                        |t, _, _| t.toggle_priority_view()
                    );
                    bar!();
                    item!("zoom-in", tr("Увеличить"), "Ctrl++", |t, w, cx| t
                        .zoom(0.05, w, cx));
                    item!(
                        "zoom-out",
                        tr("Уменьшить"),
                        "Ctrl+-",
                        |t, w, cx| t.zoom(-0.05, w, cx)
                    );
                    item!(
                        "scan",
                        tr("Фактический размер"),
                        "Ctrl+0",
                        |t, w, cx| t.zoom(0., w, cx)
                    );
                    bar!();
                    item!("refresh-cw", tr("Refresh chats"), "Ctrl+R", |t, _, _| t
                        .session
                        .refresh(true));
                }
            }
            Menu::Help => {
                item!(
                    "keyboard",
                    tr("Горячие клавиши"),
                    "Ctrl+/",
                    |t, w, cx| t.open_keys(w, cx)
                );
                item!("book-open", tr("Codex documentation"), "", |t, w, cx| t
                    .open_url("https://developers.openai.com/codex/", w, cx));
                item!(
                    "external-link",
                    tr("App server reference"),
                    "",
                    |t, w, cx| t.open_url("https://developers.openai.com/codex/app-server/", w, cx)
                );
                item!("info", tr("О RCodex"), "", |t, w, cx| t.show_modal(
                    Modal::About,
                    w,
                    cx
                ));
            }
            Menu::Product => {
                item!("check", "Codex", tr("Local"), |t, w, cx| t
                    .focus_editor(w, cx));
                item!("message-square", "ChatGPT", "↗", |t, w, cx| t.open_url(
                    "https://chatgpt.com/",
                    w,
                    cx
                ));
                item!(
                    "message-circle-dashed",
                    tr("Новый временный чат"),
                    "Ctrl+Shift+N",
                    Self::temporary_chat
                );
                item!(
                    "folder-open",
                    tr("Открыть проект…"),
                    "Ctrl+O",
                    |t, w, cx| t.picker(true, w, cx)
                );
                bar!();
                item!("blocks", tr("Skills"), "", |t, w, cx| t.show_modal(
                    Modal::Skills,
                    w,
                    cx
                ));
                item!(
                    "puzzle",
                    tr("Приложения и плагины"),
                    "",
                    |t, w, cx| t.show_modal(Modal::Plugins, w, cx)
                );
                item!("archive", tr("Архив чатов"), "", |t, w, cx| t
                    .show_modal(Modal::Archived, w, cx));
                item!(
                    "settings",
                    tr("Настройки"),
                    "Ctrl+,",
                    |t, w, cx| t.show_modal(Modal::Settings, w, cx)
                );
            }
            Menu::Account => {
                heading!(if self.session.signed_in {
                    self.session.name()
                } else {
                    tr("Аккаунт").into()
                });
                if self.session.signed_in {
                    item!("user-round", tr("Profile"), "", |t, w, cx| {
                        t.show_modal(Modal::Settings, w, cx);
                        t.select_page(settings::Page::Account, cx);
                    });
                } else {
                    item!("log-in", tr("Sign in with ChatGPT"), "", |t, _, _| {
                        t.login_waiting = true;
                        t.session.login()
                    });
                }
                bar!();
                item!(
                    "settings",
                    tr("Настройки"),
                    "Ctrl+,",
                    |t, w, cx| t.show_modal(Modal::Settings, w, cx)
                );
                item!("archive", tr("Архив чатов"), "", |t, w, cx| t
                    .show_modal(Modal::Archived, w, cx));
                item!(
                    "refresh-cw",
                    tr("Reconnect server"),
                    "Ctrl+Shift+R",
                    |t, w, cx| t.reconnect(w, cx)
                );
                item!("info", tr("О RCodex"), "", |t, w, cx| t.show_modal(
                    Modal::About,
                    w,
                    cx
                ));
            }
            Menu::MarkRead => {
                let n = self.attention.confirmation.len();
                heading!(if n == 1 {
                    tr("Mark 1 chat as read?").to_string()
                } else {
                    crate::i18n::message("Mark {} chats as read?", n)
                });
                heading!(tr("Only loaded chats are included."));
                bar!();
                item!(
                    "check-check",
                    tr("Отметить прочитанным"),
                    "",
                    |t, _, _| t.confirm_clear_unreads()
                );
                item!("x", tr("Отмена"), "Esc", |t, _, _| t
                    .attention
                    .confirmation =
                    Default::default());
            }
            Menu::Activity => {
                heading!(tr("Show"));
                item!(
                    option!(prefs.activity_priority),
                    tr("Priority section"),
                    "",
                    |t, _, _| {
                        t.session.prefs.activity_priority = !t.prefs().activity_priority;
                        t.session.save()
                    }
                );
                item!(
                    option!(prefs.activity_pins),
                    tr("Закреплённые"),
                    "",
                    |t, _, _| {
                        t.session.prefs.activity_pins = !t.prefs().activity_pins;
                        t.session.save()
                    }
                );
                item!("rotate-ccw", tr("Restore defaults"), "", |t, _, _| {
                    t.session.prefs.activity_priority = true;
                    t.session.prefs.activity_pins = true;
                    t.session.save()
                });
                bar!();
                item!(
                    "check-check",
                    tr("Mark all as read"),
                    "Shift+Esc",
                    |t, _, _| t.request_clear_unreads()
                );
                item!("refresh-cw", tr("Clear read chats"), "", |t, _, _| {
                    t.attention.held.clear();
                    t.attention.capture(&t.session)
                });
                item!(
                    "panel-left",
                    tr("Turn off activity view"),
                    "Ctrl+Alt+U",
                    |t, _, _| t.toggle_priority_view()
                );
            }
            Menu::Sort => {
                item!(
                    "folder-plus",
                    tr("Открыть проект…"),
                    "Ctrl+O",
                    |t, w, cx| t.picker(true, w, cx)
                );
                if self.session.catalog.available {
                    item!(
                        "layers",
                        tr("Новый раздел…"),
                        "",
                        |t, w, cx| {
                            t.target.clear();
                            t.show_modal(Modal::SectionNew, w, cx)
                        }
                    );
                    bar!();
                }
                item!(
                    if self.attention.active {
                        "check"
                    } else {
                        "activity"
                    },
                    tr("Активность"),
                    "Ctrl+Alt+U",
                    |t, _, _| t.toggle_priority_view()
                );
                if self.attention.active {
                    item!(
                        "sliders-horizontal",
                        tr("Activity view options"),
                        "",
                        |t, _, _| t.popup(Menu::Activity)
                    );
                }
                bar!();
                heading!(tr("Group by"));
                item!(
                    option!(prefs.show_projects),
                    tr("Проекты"),
                    "",
                    |t, _, _| {
                        t.session.prefs.show_projects = true;
                        t.session.save()
                    }
                );
                item!(
                    option!(!prefs.show_projects),
                    tr("Недавние"),
                    "",
                    |t, _, _| {
                        t.session.prefs.show_projects = false;
                        t.session.save()
                    }
                );
                bar!();
                heading!(tr("Sort by"));
                item!(
                    option!(!prefs.order.manual && prefs.newest_first),
                    tr("Last updated"),
                    "",
                    |t, _, _| {
                        t.session.prefs.order.manual = false;
                        t.session.prefs.newest_first = true;
                        t.session.save()
                    }
                );
                item!(
                    option!(!prefs.order.manual && !prefs.newest_first),
                    tr("Сначала старые"),
                    "",
                    |t, _, _| {
                        t.session.prefs.order.manual = false;
                        t.session.prefs.newest_first = false;
                        t.session.save()
                    }
                );
                item!(
                    option!(prefs.order.manual),
                    tr("Manual order"),
                    "",
                    |t, _, _| {
                        t.session.prefs.order.manual = true;
                        t.session.save()
                    }
                );
                if !prefs.order.chats.is_empty() || !prefs.order.folders.is_empty() {
                    item!("rotate-ccw", tr("Reset manual order"), "", |t, _, _| {
                        t.session.prefs.order = Default::default();
                        t.session.save()
                    });
                }
                bar!();
                item!(
                    option!(prefs.show_times),
                    tr("Show timestamps"),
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
                    item!("square-pen", tr("New chat here"), "", |t, w, cx| t
                        .new_chat(t.target.clone(), w, cx));
                    item!(
                        "git-fork",
                        tr("Новый чат в worktree"),
                        "",
                        |t, w, cx| {
                            let dir = t.target.clone();
                            t.new_chat_in_worktree(dir, w, cx)
                        }
                    );
                    if self.linked_worktree_badge(&project).is_some() {
                        item!(
                            "git-merge",
                            tr("Перенести изменения в базовую ветку…"),
                            "",
                            |t, w, cx| {
                                let dir = t.target.clone();
                                t.request_worktree_action(dir, false, w, cx)
                            }
                        );
                        item!(
                            "trash",
                            tr("Удалить worktree…"),
                            "",
                            |t, w, cx| {
                                let dir = t.target.clone();
                                t.request_worktree_action(dir, true, w, cx)
                            }
                        );
                    }
                    item!(
                        "file-text",
                        tr("Открыть папку шаблонов"),
                        "",
                        |t, _, cx| {
                            let dir = t.target.clone();
                            t.open_prompts_folder(&dir, cx)
                        }
                    );
                    item!("folder-open", tr("Open in Explorer"), "", |t, _, cx| {
                        let path = Path::new(&t.target).to_owned();
                        t.open_in_explorer(&path, cx)
                    });
                    item!("vscode", tr("Открыть в VS Code"), "", |t, _, cx| {
                        let path = Path::new(&t.target).to_owned();
                        t.open_in_vscode(&path, cx)
                    });
                    item!(
                        "square-terminal",
                        tr("Открыть терминал"),
                        "",
                        |t, _, cx| {
                            let path = Path::new(&t.target).to_owned();
                            t.open_in_terminal(&path, cx)
                        }
                    );
                    item!(
                        "copy",
                        tr("Копировать путь"),
                        "",
                        |t, _, cx| { clipboard(t.target.clone(), cx) }
                    );
                    if self.session.projects.available {
                        if self.session.projects.by_path(&self.target).is_some() {
                            item!("pencil", tr("Edit project…"), "", Self::edit_project);
                        } else {
                            item!(
                                "folder-plus",
                                tr("Add project to Codex…"),
                                "",
                                Self::edit_project
                            );
                        }
                    }
                    item!("eye-off", tr("Hide from sidebar"), "", |t, _, _| {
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
                        item!("pencil", tr("Rename section"), "", |t, w, cx| {
                            t.target = t.target.trim_start_matches("section/").into();
                            t.show_modal(Modal::SectionRename, w, cx)
                        });
                        item!("trash", tr("Remove section…"), "", |t, w, cx| {
                            t.target = t.target.trim_start_matches("section/").into();
                            t.show_modal(Modal::SectionDelete, w, cx)
                        });
                    }
                    item!("chevrons-up-down", tr("Toggle section"), "", |t, _, _| {
                        if !t.session.prefs.collapsed.remove(&t.target) {
                            t.session.prefs.collapsed.insert(t.target.clone());
                        }
                        t.session.save()
                    });
                }
            }
            Menu::MoveToProject => {
                heading!(tr("Assign to project"));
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
                    item!("minus", tr("Clear assignment"), "", |t, _, _| t
                        .session
                        .set_project(&t.target, ""));
                }
                bar!();
                heading!(tr("Working folder stays the same"));
            }
            Menu::MoveToSection => {
                heading!(tr("Move to section"));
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
                    item!("plus", tr("Load more"), "", |t, _, _| {
                        t.session.sections(true);
                        t.popup(Menu::MoveToSection)
                    });
                }
                if !current.is_empty() {
                    item!("minus", tr("Remove from section"), "", |t, _, _| t
                        .session
                        .move_thread(t.target.clone(), None));
                }
                bar!();
                item!("plus", tr("Новый раздел…"), "", |t, w, cx| t
                    .show_modal(Modal::SectionNew, w, cx));
            }
            Menu::Thread | Menu::Title => {
                let key = self.target.clone();
                if self
                    .session
                    .chats
                    .get(&key)
                    .is_some_and(|c| c.temporary.is_some())
                {
                    item!("x", tr("Close chat"), "Ctrl+W", |t, w, cx| t
                        .request_temp_close(&t.chat().draft_id.clone(), w, cx));
                    bar!()
                } else if !key.starts_with('@') {
                    let pinned = prefs.pinned.contains(&key);
                    item!(
                        "pin",
                        if pinned {
                            tr("Открепить")
                        } else {
                            tr("Pin chat")
                        },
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
                                tr("Отметить прочитанным")
                            } else {
                                tr("Отметить непрочитанным")
                            },
                            "",
                            move |t, _, _| t.session.mark_unread(&t.target, &rev, !unread)
                        );
                    }
                    item!("app-window", tr("Open in new window"), "", |t, w, cx| t
                        .launch_window(Some(t.target.clone()), w, cx));
                    item!(
                        "pencil",
                        tr("Переименовать"),
                        "",
                        |t, w, cx| t.show_modal(Modal::Rename, w, cx)
                    );
                    if !self.session.projects.items.is_empty() {
                        item!("folder", tr("Assign to project"), "›", |t, _, _| t
                            .popup(Menu::MoveToProject));
                    }
                    if self.session.catalog.available {
                        item!("layers", tr("Move to section"), "›", |t, _, _| t
                            .popup(Menu::MoveToSection));
                    }
                    item!("git-fork", tr("Fork conversation"), "", |t, w, cx| {
                        if t.session.active != t.target {
                            t.switch(t.target.clone(), w, cx)
                        }
                        t.session.fork()
                    });
                    item!("copy", tr("Copy thread ID"), "", |t, _, cx| clipboard(
                        t.target.clone(),
                        cx
                    ));
                    item!("archive", tr("Архивировать"), "", |t, _, cx| t
                        .archive_thread(t.target.clone(), true, cx));
                    bar!();
                }
                if menu == Menu::Title {
                    if self.session.can_side_chat() {
                        item!(
                            "messages-square",
                            tr("Open side chat"),
                            "Ctrl+Alt+S",
                            |t, w, cx| t.show_side_chat(false, w, cx)
                        );
                    }
                    if self.session.stored() {
                        item!("target", tr("Chat goal"), "", |t, w, cx| t.show_modal(
                            Modal::Goal,
                            w,
                            cx
                        ));
                    }
                    item!(
                        "search",
                        tr("Найти в чате"),
                        "Ctrl+F",
                        |t, w, cx| t.open_finder(false, w, cx)
                    );
                    item!("folder-open", tr("Open folder"), "", |t, _, cx| {
                        let path = t.cwd();
                        if appshot::cached_is_dir(&path) {
                            cx.open_with_system(Path::new(&path))
                        }
                    });
                    if self.chat().resumed {
                        item!("minimize-2", tr("Compact context"), "", |t, _, _| t
                            .session
                            .compact());
                    }
                }
                item!(
                    "square-pen",
                    tr("Новый чат"),
                    "Ctrl+N",
                    |t, w, cx| t.new_chat(String::new(), w, cx)
                );
            }
            Menu::HeaderActions => {
                let cwd = self.cwd();
                let has_dir = !cwd.is_empty() && Path::new(&cwd).is_dir();
                let specs: &[(&str, &str, &str, bool)] = &[
                    ("vscode", "vscode", "Открыть в VS Code", has_dir),
                    ("explorer", "folder-open", "Открыть в Проводнике", has_dir),
                    ("review", "git-branch", "Изменения", true),
                    ("terminal", "square-terminal", "Терминал", true),
                    ("browser", "globe", "Браузер", true),
                    ("share", "upload", "Копировать", true),
                ];
                for (i, (key, sym, label_text, enabled)) in specs.iter().enumerate() {
                    let key_s = (*key).to_owned();
                    let pin_key = key_s.clone();
                    let pinned = prefs.pinned_header_buttons.iter().any(|p| p == key);
                    let enabled = *enabled;
                    let sym = *sym;
                    let tip_pin = if pinned {
                        tr("Убрать из шапки")
                    } else {
                        tr("Закрепить в шапке")
                    };
                    let anchor = header_origin.clone();
                    let row_el = row()
                        .w_full()
                        .h(px(32.))
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(4.))
                        .px(px(2.))
                        .rounded(px(7.))
                        .child(
                            tile(("header-act", i), cx, move |t, w, cx| {
                                t.menu = None;
                                match key_s.as_str() {
                                    "vscode" => {
                                        let dir = t.cwd();
                                        if !dir.is_empty() {
                                            t.open_in_vscode(Path::new(&dir), cx);
                                        }
                                    }
                                    "explorer" => {
                                        let dir = t.cwd();
                                        if !dir.is_empty() {
                                            t.open_in_explorer(Path::new(&dir), cx);
                                        }
                                    }
                                    "review" => t.open_panel(Panel::Review, w, cx),
                                    "terminal" => t.open_panel(Panel::Terminal, w, cx),
                                    "browser" => t.open_panel(Panel::Browser, w, cx),
                                    "share" => {
                                        t.share_menu_anchor = anchor.get().map(ShareAnchor::ReplacedMenu);
                                        t.popup(Menu::Share)
                                    }
                                    _ => {}
                                }
                            })
                            .flex_1()
                            .min_w_0()
                            .h(px(30.))
                            .px(px(7.))
                            .gap(px(9.))
                            .rounded(px(6.))
                            .when(!enabled, |s| s.opacity(0.45))
                            .hover(move |s| s.bg(rgb(c.pop_hover)))
                            .child(icon(sym, 15., c.subtle))
                            .child(
                                label(tr(label_text))
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.))
                                    .text_color(rgb(c.fg)),
                            ),
                        )
                        .child(
                            tile(("header-pin", i), cx, move |t, _, _| {
                                let pins = &mut t.session.prefs.pinned_header_buttons;
                                if let Some(pos) = pins.iter().position(|p| p == &pin_key) {
                                    pins.remove(pos);
                                } else {
                                    pins.push(pin_key.clone());
                                }
                                t.session.save();
                                t.menu = Some(Menu::HeaderActions);
                            })
                            .size(px(24.))
                            .flex_shrink_0()
                            .justify_center()
                            .rounded(px(6.))
                            .when(pinned, |s| s.bg(rgb(c.badge)))
                            .when(!pinned, |s| s.opacity(0.55))
                            .hover(move |s| s.bg(rgb(c.pop_hover)).opacity(1.))
                            .child(icon(
                                if pinned { "pin" } else { "pin-off" },
                                13.,
                                if pinned { c.fg } else { c.muted },
                            ))
                            .tooltip_show_delay(std::time::Duration::from_millis(200))
                            .tooltip(move |w, cx| fast_tooltip(tip_pin, Some(340.), c, c.bg == 0xffffff, w, cx)),
                        );
                    children.push(row_el.into_any_element());
                    total += 32.;
                }
                bar!();
                item!("list-tree", tr("Summary"), "", |t, w, cx| t.open_panel(
                    Panel::Summary,
                    w,
                    cx
                ));
                if self.session.can_side_chat() {
                    item!(
                        "messages-square",
                        tr("Дополнительный чат"),
                        "Ctrl+Alt+S",
                        |t, w, cx| t.show_side_chat(false, w, cx)
                    );
                }
                item!("folder", tr("Файлы"), "Ctrl+Shift+E", |t, w, cx| t
                    .open_panel(Panel::Files, w, cx));
                item!(
                    "git-commit-horizontal",
                    tr("Коммит или отправка"),
                    "",
                    Self::git_dialog
                );
                item!(
                    "git-branch",
                    tr("Переключить ветку"),
                    "",
                    Self::branch_picker
                );
                item!("library", tr("Источники"), "", |t, w, cx| t.open_panel(
                    Panel::Sources,
                    w,
                    cx
                ));
                item!("users-round", tr("Субагенты"), "", |t, w, cx| t
                    .open_panel(Panel::Agents, w, cx));
                if self.panel.is_some() {
                    bar!();
                    item!(
                        "panel-right",
                        tr("Закрыть панель"),
                        "Ctrl+W",
                        |t, w, cx| t.close_panel(w, cx)
                    );
                }
            }
            Menu::Share => {
                if self.session.stored() {
                    item!("link", tr("Copy chat link"), "Ctrl+Alt+L", |t, _, cx| t
                        .copy_link(cx));
                }
                if self.session.stored()
                    && !self.chat().info.archived
                    && crate::startup::valid(&self.session.active)
                {
                    let identity = self.session.active.clone();
                    item!(
                        "external-link",
                        tr("Open in installed app"),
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
                    item!("x", tr("Cancel export"), "", |t, _, _| t
                        .session
                        .stop_transcript());
                } else if self.session.stored() {
                    item!("copy", tr("Copy as Markdown"), "", |t, _, _| t
                        .session
                        .request_transcript(false));
                    item!("download", tr("Save as Markdown…"), "", |t, _, _| t
                        .session
                        .request_transcript(true));
                }
                if self.session.stored() {
                    item!("link", tr("Copy thread ID"), "", |t, _, cx| clipboard(
                        t.session.active.clone(),
                        cx
                    ));
                }
                item!("folder", tr("Copy folder path"), "", |t, _, cx| clipboard(
                    t.cwd(),
                    cx
                ));
            }
            Menu::Add => {
                let light = self.prefs().light;
                let row_hover = if light {
                    rgba(0x0000000c)
                } else {
                    rgb(0x3e3d3e)
                };
                let kbd_bg = if light {
                    rgba(0x00000010)
                } else {
                    rgb(0x4b4a4b)
                };
                let scale = self.last_scale;
                let add_heading = |text: &str, top_gap: f32| -> AnyElement {
                    label(text.to_owned())
                        .h(px(24.))
                        .mt(px(top_gap))
                        .pt(px(2.))
                        .mx(px(8.))
                        .text_size(px(12.))
                        .text_color(rgb(c.muted))
                        .flex_shrink_0()
                        .into_any_element()
                };
                let add_row = |num: usize,
                               selected: bool,
                               leading: Option<AnyElement>,
                               title: String,
                               desc: String,
                               right_kbd: String,
                               action: MenuAction,
                               cx: &mut Cx|
                 -> AnyElement {
                    let mut entry = tile(("menu-option", num), cx, move |t, w, cx| action(t, w, cx))
                        .when(selected, |s| s.bg(row_hover))
                        .gap(px(8.))
                        .w_full()
                        .h(px(29.))
                        .px(px(8.))
                        .flex_shrink_0()
                        .rounded(px(8.))
                        .hover(move |s| s.bg(row_hover));
                    if let Some(el) = leading {
                        entry = entry.child(el);
                    }
                    entry
                        .child(
                            label(title)
                                .text_size(px(13.))
                                .text_color(rgb(c.fg))
                                .when(desc.is_empty(), |s| s.flex_1()),
                        )
                        .when(!desc.is_empty(), |s| {
                            s.child(
                                label(desc)
                                    .flex_1()
                                    .text_size(px(12.5))
                                    .text_color(rgb(c.muted)),
                            )
                        })
                        .when(!right_kbd.is_empty(), |s| {
                            s.child(
                                label(right_kbd)
                                    .flex_shrink_0()
                                    .text_size(px(11.))
                                    .text_color(rgb(c.fg))
                                    .rounded_full()
                                    .px(px(7.))
                                    .py(px(1.5))
                                    .bg(kbd_bg),
                            )
                        })
                        .into_any_element()
                };
                let sym_slot = |sym: &'static str, sz: f32, col_hex: u32| -> AnyElement {
                    row()
                        .size(px(16.))
                        .justify_center()
                        .flex_shrink_0()
                        .child(icon(sym, sz, col_hex))
                        .into_any_element()
                };
                macro_rules! push_add {
                    ($leading:expr, $title:expr, $desc:expr, $right:expr, $action:expr) => {{
                        let num = children.len();
                        let index = self.menu_keys.callbacks.borrow().len();
                        let action: MenuAction = Rc::new($action);
                        self.menu_keys
                            .callbacks
                            .borrow_mut()
                            .push((num, Rc::clone(&action)));
                        let selected = self.menu_keys.selected == Some(index);
                        children.push(add_row(
                            num,
                            selected,
                            $leading,
                            ($title).to_string(),
                            ($desc).to_string(),
                            ($right).to_string(),
                            action,
                            cx,
                        ));
                        total += 29.;
                    }};
                }

                // Section 1: Добавить (exact 5 items matching official Codex Desktop 1:1)
                children.push(add_heading(tr("Добавить"), 0.));
                total += 24.;
                push_add!(
                    Some(sym_slot("paperclip", 15., c.subtle)),
                    tr("Файлы и папки"),
                    "",
                    self.hint("Ctrl+U"),
                    |t, w, cx| t.picker(false, w, cx)
                );
                if let Some(app) = self.appshot.clone() {
                    let app_icon = if let Some(rendered) = app.icon.clone() {
                        gpui::img(rendered)
                            .size(px(16.))
                            .rounded(px(3.))
                            .flex_shrink_0()
                            .into_any_element()
                    } else {
                        sym_slot("monitor", 15., c.subtle)
                    };
                    let app_title = format!("{} {}", tr("Прикрепить"), app.name);
                    let hwnd = app.hwnd;
                    let name_for_file = app.name.clone();
                    let card_icon = app.large_icon.clone().or(app.icon.clone());
                    push_add!(
                        Some(app_icon),
                        app_title,
                        "",
                        "",
                        move |t, w, cx| {
                            if let Some(path) = appshot::capture_window(hwnd, &name_for_file) {
                                let key = path.to_string_lossy().into_owned();
                                t.attached_appshots
                                    .insert(key, (name_for_file.clone(), card_icon.clone()));
                                t.attach(&[path]);
                                t.focus_editor(w, cx);
                            }
                            t.menu = None;
                            cx.notify();
                        }
                    );
                }
                let goal_active = self.chat().goal_mode || self.chat().goal.is_some();
                push_add!(
                    Some(sym_slot(
                        "goal-target",
                        15.5,
                        if goal_active { 0x60a5fa } else { c.subtle }
                    )),
                    tr("Цель"),
                    if goal_active {
                        tr("Четкая цель")
                    } else {
                        tr("Поставьте цель, к которой будете двигаться")
                    },
                    "",
                    |t, w, cx| t.toggle_goal_mode(w, cx)
                );
                let plan_on = self.chat().planning == Some(true);
                push_add!(
                    Some(sym_slot(
                        "plan-lightbulb",
                        15.5,
                        if plan_on { 0x60a5fa } else { c.subtle }
                    )),
                    tr("Режим планирования"),
                    if plan_on {
                        tr("Выключить режим «План»")
                    } else {
                        tr("Включить режим «План»")
                    },
                    "",
                    |t, w, cx| t.toggle_planning(w, cx)
                );
                push_add!(
                    Some(sym_slot("sketch-squiggle", 15.5, 0x14b885)),
                    tr("Рисовать"),
                    tr("Нарисовать эскиз"),
                    "",
                    |t, w, cx| t.show_modal(Modal::Sketch, w, cx)
                );

                // Section 2: Плагины
                let mut ordered_plugins: Vec<_> = self
                    .session
                    .plugins
                    .iter()
                    .chain(&self.session.catalog.apps)
                    .filter(|m| !m.name.eq_ignore_ascii_case("plan"))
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
                let extra_servers: Vec<_> = self
                    .session
                    .extensions
                    .servers
                    .iter()
                    .filter(|srv| {
                        !self
                            .session
                            .plugins
                            .iter()
                            .any(|p| p.name.eq_ignore_ascii_case(&srv.name))
                    })
                    .collect();
                if !ordered_plugins.is_empty() || !extra_servers.is_empty() {
                    children.push(add_heading(tr("Плагины"), 6.));
                    total += 30.;
                    for plug in ordered_plugins {
                        let pname = plug.name.clone();
                        let ppath = plug.path.clone();
                        let display = integrations::localized_plugin_name(&plug.name);
                        let icon_el = integrations::plugin_icon_element(
                            &plug.name,
                            plug.icon_path.as_deref(),
                            plug.brand_color,
                            16.,
                            scale,
                            c.subtle,
                        );
                        push_add!(
                            Some(icon_el),
                            display,
                            plug.description,
                            "",
                            move |t, w, cx| t.insert_plugin_or_mcp(&pname, &ppath, w, cx)
                        );
                    }
                    for srv in extra_servers {
                        let sname = srv.name.clone();
                        let spath = format!("mcp://{}", srv.name);
                        let desc = if srv.tools.is_empty() {
                            tr(&srv.runtime).to_owned()
                        } else {
                            format!("MCP · {} tools", srv.tools.len())
                        };
                        push_add!(
                            Some(sym_slot("mcp-badge", 15.5, 0xe08b26)),
                            srv.name,
                            desc,
                            "",
                            move |t, w, cx| t.insert_plugin_or_mcp(&sname, &spath, w, cx)
                        );
                    }
                }

                // Section 3: Агенты (custom agents from ~/.codex/agents/*.toml, icon-free like original)
                if !self.session.extensions.agents.is_empty() {
                    children.push(add_heading(tr("Агенты"), 6.));
                    total += 30.;
                    for agent in &self.session.extensions.agents {
                        let aid = agent.id.clone();
                        push_add!(
                            None,
                            agent.title,
                            agent.description,
                            "",
                            move |t, w, cx| t.insert_agent_mention(&aid, w, cx)
                        );
                    }
                }

                // Section 4: Файлы и чаты
                children.push(add_heading(tr("Файлы и чаты"), 6.));
                total += 30.;
                let num = children.len();
                let index = self.menu_keys.callbacks.borrow().len();
                let search_action: MenuAction =
                    Rc::new(|t, w, cx| t.show_modal(Modal::Search, w, cx));
                self.menu_keys
                    .callbacks
                    .borrow_mut()
                    .push((num, Rc::clone(&search_action)));
                let selected = self.menu_keys.selected == Some(index);
                children.push(
                    tile(("menu-option", num), cx, move |t, w, cx| {
                        search_action(t, w, cx)
                    })
                    .when(selected, |s| s.bg(row_hover))
                    .w_full()
                    .h(px(29.))
                    .px(px(8.))
                    .flex_shrink_0()
                    .rounded(px(8.))
                    .hover(move |s| s.bg(row_hover))
                    .child(
                        label(tr("Введите запрос для поиска файлов или чатов"))
                            .text_size(px(12.5))
                            .text_color(rgb(c.muted)),
                    )
                    .into_any_element(),
                );
                total += 29.;

                // Section 5: Режимы (Megabuild solvers + active browser URL, placed below so top viewport stays 1:1)
                children.push(add_heading(tr("Режимы"), 6.));
                total += 30.;
                push_add!(
                    Some(sym_slot("git-branch", 15., c.subtle)),
                    "Cascade",
                    tr("Автоэскалация по тесту"),
                    "",
                    |t, w, cx| t.open_hud_solver("cascade", w, cx)
                );
                push_add!(
                    Some(sym_slot("layers", 15., c.subtle)),
                    "Best-of-3",
                    tr("3 попытки с выбором лучшей"),
                    "",
                    |t, w, cx| t.open_hud_solver("best-of-3", w, cx)
                );
                if self.browser.current().is_some_and(|t| !t.url.is_empty()) {
                    push_add!(
                        Some(sym_slot("globe", 15., c.subtle)),
                        tr("Добавить текущий URL"),
                        "",
                        "",
                        |t, w, cx| t.attach_url(w, cx)
                    );
                }
            }
            Menu::Location => {
                heading!(tr("Where should this chat run?"));
                let choices: [(&str, &str, &'static str, &'static str, MenuAction); 2] = [
                    (
                        tr("On your computer"),
                        tr("Use the local Codex CLI in this folder"),
                        "monitor",
                        "check",
                        Rc::new(|t, w, cx| t.focus_editor(w, cx)),
                    ),
                    (
                        tr("In the cloud"),
                        tr("Open ChatGPT and choose Work in → Cloud"),
                        "cloud",
                        "arrow-up-right",
                        Rc::new(|t, w, cx| {
                            t.open_url("https://chatgpt.com/", w, cx);
                            t.notify_success(tr("Your draft and files stayed in this chat"), cx)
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
                    .hover(move |v| v.bg(rgb(c.pop_hover)))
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
                item!(
                    "folder",
                    tr("Выбрать проект"),
                    "",
                    |t, w, cx| t.show_modal(Modal::Project, w, cx)
                );
                item!("copy", tr("Copy folder path"), "", |t, _, cx| clipboard(
                    t.cwd(),
                    cx
                ));
            }
            Menu::Access | Menu::ComposerAccess => {
                heading!(tr("Разрешения"));
                for a in [Access::ReadOnly, Access::Workspace, Access::Full] {
                    let selected = if a == self.chat().access { "✓" } else { "" };
                    item!(access_icon(&a), a.title(), selected, move |t, _, _| if a == Access::Full {
                        t.popup(Menu::ConfirmFull)
                    } else {
                        t.session.chat_mut().access = a.clone()
                    });
                }
            }
            Menu::ConfirmFull => {
                heading!(tr("Allow full access for this chat?"));
                children.push(div().px(px(9.)).py(px(7.)).text_color(rgb(c.subtle)).text_size(px(13.)).child(tr("Codex can edit files outside the project and run commands without asking you. This applies to future turns in this chat.")).into_any_element());
                total += 96.;
                item!("shield-alert", tr("Allow full access"), "", |t, _, _| t
                    .session
                    .chat_mut()
                    .access =
                    Access::Full);
                item!("x", tr("Отмена"), "", |_, _, _| {});
            }
            Menu::Reasoning | Menu::ReasoningModels => {}
            Menu::Models => {
                heading!(tr("Модель"));
                for m in &self.session.models {
                    let id = m.id.clone();
                    item!(
                        if self.chat().info.model == m.id {
                            "check"
                        } else {
                            "circle"
                        },
                        m.label,
                        if m.is_default { tr("Default") } else { "" },
                        move |t, _, _| t.session.choose_model(id.clone())
                    );
                }
                if self.session.models.is_empty() {
                    item!("refresh-cw", tr("Reconnect"), "", |t, w, cx| t
                        .reconnect(w, cx));
                }
                bar!();
                item!(
                    "brain",
                    tr("Усилие"),
                    effort_label(&self.chat().info.effort),
                    |t, _, _| t.popup(Menu::Effort)
                );
                if self.session.model().is_some_and(|m| m.tiers.len() > 1) {
                    item!("zap", tr("Speed"), self.session.speed_label(), |t, _, _| t
                        .popup(Menu::Speed));
                }
            }
            Menu::Speed => {
                heading!(tr("Speed"));
                let selected = self.session.tier().map(|tier| tier.id.as_str());
                if let Some(m) = self.session.model() {
                    for tier in &m.tiers {
                        let id = tier.id.clone();
                        let key = if id == "default" {
                            ""
                        } else {
                            tr("More usage")
                        };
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
                    item!("rotate-ccw", tr("Use chat default"), "", |t, _, _| {
                        t.session.set_speed(None);
                    });
                }
                children.push(div().flex_shrink_0().w_full().px(px(10.)).py(px(6.)).text_color(rgb(c.muted)).text_size(px(12.5)).line_height(px(18.)).child(tr("Applies when you start a new turn in this chat and window. Queued messages use the server’s settings.")).into_any_element());
                total += 75.;
            }
            Menu::Effort => {
                heading!(tr("Усилие"));
                if let Some(model) = self.session.model() {
                    for id in &model.efforts {
                        let effort = id.clone();
                        item!(
                            option!(id == &self.chat().info.effort),
                            effort_label(id),
                            if id == &model.default_effort {
                                tr("Default")
                            } else {
                                ""
                            },
                            move |t, _, _| t.session.choose_effort(effort.clone())
                        );
                    }
                }
                if self.session.models.is_empty() {
                    heading!(tr("Waiting for models…"));
                }
            }
            Menu::ReviewTarget => {
                heading!(tr("Request code review"));
                if self.chat().info.cwd.is_empty() {
                    item!("folder", tr("Choose project…"), "", |t, w, cx| t
                        .show_modal(Modal::Project, w, cx));
                } else if self.chat().busy() || self.chat().queue.pending {
                    heading!(tr("Wait for the current turn to finish"));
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
                item!("plus", tr("New tab to the right"), "", |t, w, cx| t
                    .tab_to_right(false, w, cx));
                if let Some(i) = self.tab_target() {
                    item!(
                        "pencil",
                        tr("Переименовать"),
                        "",
                        |t, w, cx| t.show_modal(Modal::RenameTab, w, cx)
                    );
                    if !self.browser.tabs[i].url.is_empty() {
                        item!(
                            "copy",
                            tr("Copy URL"),
                            "",
                            |t, _, cx| if let Some(i) = t.tab_target() {
                                clipboard(t.browser.tabs[i].url.clone(), cx)
                            }
                        );
                        item!("copy-plus", tr("Duplicate"), "", |t, w, cx| t
                            .tab_to_right(true, w, cx));
                        item!(
                            "external-link",
                            tr("Open in external browser"),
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
                            if muted {
                                tr("Unmute tab")
                            } else {
                                tr("Mute tab")
                            },
                            "",
                            |t, _, _| if let Some(i) = t.tab_target() {
                                t.toggle_tab_mute(t.browser.tabs[i].id)
                            }
                        );
                        item!("refresh-cw", tr("Reload"), "", |t, _, _| if let Some(i) =
                            t.tab_target()
                            && let Some(page) = &t.browser.tabs[i].view
                        {
                            page.reload()
                        });
                    }
                    if i + 1 < self.browser.tabs.len() {
                        item!(
                            "arrow-right-to-line",
                            tr("Close tabs to the right"),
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
                            tr("Close other tabs"),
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
                        tr("Close tab"),
                        "",
                        |t, w, cx| if let Some(i) = t.tab_target() {
                            t.close_tab(i, w, cx)
                        }
                    );
                }
                if !self.browser.closed.is_empty() {
                    item!(
                        "undo-2",
                        tr("Reopen closed tab"),
                        "Ctrl+Shift+T",
                        |t, w, cx| t.reopen_tab(w, cx)
                    );
                }
            }
            Menu::Web => {
                item!(
                    "download",
                    if self.downloads.pending() {
                        tr("Downloads · Waiting")
                    } else {
                        tr("Downloads")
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
                            tr("Edit bookmark…")
                        } else {
                            tr("Bookmark this tab…")
                        },
                        "Ctrl+D",
                        Self::bookmark_current
                    );
                }
                item!("history", tr("History"), "Ctrl+H", |t, w, cx| t.show_modal(
                    Modal::History,
                    w,
                    cx
                ));
                item!("book-marked", tr("Bookmark manager"), "", |t, w, cx| t
                    .show_modal(Modal::Bookmarks, w, cx));
                bar!();
                if !self.browser.closed.is_empty() {
                    item!(
                        "undo-2",
                        tr("Reopen closed tab"),
                        "Ctrl+Shift+T",
                        |t, w, cx| t.reopen_tab(w, cx)
                    );
                }
                item!("plus", tr("New tab"), "Ctrl+T", |t, w, cx| t.add_tab(w, cx));
                if self
                    .browser
                    .current()
                    .is_some_and(|tab| !tab.url.is_empty())
                {
                    item!(
                        "copy",
                        tr("Copy address"),
                        "",
                        |t, _, cx| if let Some(tab) = t.browser.current() {
                            clipboard(tab.url.clone(), cx)
                        }
                    );
                    item!(
                        "external-link",
                        tr("Open in browser"),
                        "",
                        |t, _, cx| if let Some(tab) = t.browser.current()
                            && browser::allowed(&tab.url)
                        {
                            cx.open_url(&tab.url)
                        }
                    );
                    item!("search", tr("Find in page"), "Ctrl+F", Self::open_page_find);
                    item!(
                        "message-square",
                        tr("Annotate this page"),
                        "Ctrl+Shift+.",
                        Self::toggle_annotation
                    );
                    item!("camera", tr("Attach page screenshot"), "", |t, w, cx| t
                        .begin_web_tool(browser::Intent::Screenshot, w, cx));
                    item!("paperclip", tr("Add URL to chat"), "", |t, w, cx| t
                        .attach_url(w, cx));
                    bar!();
                    item!("zoom-in", tr("Увеличить"), "", |t, _, _| t
                        .browser
                        .scale(0.1));
                    item!("zoom-out", tr("Уменьшить"), "", |t, _, _| t
                        .browser
                        .scale(-0.1));
                    item!("scan", tr("Reset zoom"), "", |t, _, _| t.browser.scale(0.));
                }
                item!("x", tr("Close tab"), "Ctrl+W", |t, w, cx| t.close_tab(
                    t.browser.active,
                    w,
                    cx
                ));
            }
            Menu::Limits => {
                heading!(tr("Использование"));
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
                item!(
                    "chart-no-axes-column",
                    tr("Manage usage"),
                    "",
                    |t, w, cx| {
                        t.show_modal(Modal::Settings, w, cx);
                        t.select_page(settings::Page::Usage, cx)
                    }
                );
                item!(
                    "settings",
                    tr("Настройки"),
                    "Ctrl+,",
                    |t, w, cx| t.show_modal(Modal::Settings, w, cx)
                );
            }
            Menu::Usage => {
                let (used, max) = self.chat().usage;
                heading!(tr("Context window"));
                if !self.chat().info.branch.is_empty() {
                    heading!(format!("{} · {}", tr("Branch"), self.chat().info.branch));
                }
                heading!(
                    if let Some(percent) = used.saturating_mul(100).checked_div(max) {
                        format!("{} {percent}% · {used} / {max}", tr("Used"))
                    } else {
                        tr("Available after the next turn").into()
                    }
                );
                if self.chat().resumed {
                    item!("minimize-2", tr("Compact context"), "", |t, _, _| t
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
                            tr("Edit message")
                        } else {
                            tr("Preview message")
                        },
                        "",
                        move |t, w, cx| t.edit_queued_dialog(edit.clone(), w, cx)
                    );
                    if i > 0 {
                        item!("arrow-up", tr("Move up"), "", move |t, _, _| t
                            .session
                            .reorder_queued(&up, -1));
                    }
                    if i + 1 < self.chat().queue.rows.len() {
                        item!("arrow-down", tr("Move down"), "", move |t, _, _| t
                            .session
                            .reorder_queued(&down, 1));
                    }
                    bar!();
                    item!("trash", tr("Remove from queue"), "", move |t, _, _| t
                        .session
                        .remove_queued(&row));
                }
            }
            Menu::Working => {
                heading!(tr("Current turn"));
                for (text, done) in &self.chat().plan {
                    heading!(format!("{}  {text}", if *done { "✓" } else { "○" }));
                }
                if self.chat().plan.is_empty() {
                    heading!(tr("Waiting for Codex"));
                }
                item!("square", tr("Stop"), "Esc", |t, _, _| t
                    .session
                    .stop(t.session.active.clone()));
            }
        }
        let share_position = (menu == Menu::Share)
            .then_some(self.share_menu_anchor)
            .flatten()
            .map(|anchor| share_menu_position(anchor, menu_w, width, height));
        let max_h = if let Some((_, top)) = share_position {
            total.min((height - top - 6.).max(0.))
        } else if let Some(anchor) = add.or_else(|| {
            matches!(menu, Menu::ComposerAccess | Menu::ConfirmFull)
                .then(|| self.composer_access_bounds.get())
                .flatten()
        }) {
            total.min(320.).min((f32::from(anchor.top()) - 14.).max(0.))
        } else {
            total.min(height - 26.)
        };
        let (x, y) = self.menu_xy;
        let x = (x - 12.).clamp(6., (width - menu_w - 6.).max(6.));
        let y = if y + max_h + 16. < height {
            y + 12.
        } else {
            (y - max_h - 10.).max(6.)
        };
        let dy = if share_position.is_some() {
            0.
        } else if y < self.menu_xy.1 {
            5.
        } else {
            -5.
        };
        let (x, y) = share_position.unwrap_or((x, y));
        let enter = self.motion.menu_opacity;
        let top = y + dy * (1. - enter);
        if menu == Menu::HeaderActions {
            header_origin.set(Some(point(px(x), px(top))));
        }
        let is_add = menu == Menu::Add;
        let light = self.prefs().light;
        let add_bg = if light { 0xffffff } else { 0x2e2d2e };
        let add_inner_h = (max_h - 14.).max(40.);
        let add_scrollable = is_add && total > max_h + 1.;
        let pop_border = c.pop_border_rgba();
        let anchored_composer = matches!(menu, Menu::Add | Menu::ComposerAccess | Menu::ConfirmFull);
        let mut popup = col()
            .id("popup-menu")
            .opacity(enter)
            .when(anchored_composer, |popup| {
                popup.relative().top(px(5. * (1. - enter)))
            })
            .when(!anchored_composer, |popup| {
                popup.absolute().left(px(x)).top(px(top))
            })
            .w(px(menu_w))
            .max_h(px(max_h))
            .when(is_add, |popup| {
                popup
                    .overflow_hidden()
                    .py(px(6.))
                    .pl(px(6.))
                    .pr(px(if add_scrollable { 2. } else { 6. }))
            })
            .when(!is_add, |popup| popup.p(px(5.)))
            .rounded(px(if is_add { 16. } else { 14. }))
            .border_1()
            .border_color(pop_border)
            .bg(if is_add { c.pop_add_bg() } else { c.pop_bg() })
            .backdrop_blur(px(8.))
            .shadow_lg()
            .text_size(px(13.4))
            .text_color(rgb(c.fg))
            .when(self.menu.is_some(), |popup| popup.occlude())
            .on_mouse_down_out(cx.listener(move |t, event: &MouseDownEvent, _, cx| {
                if t.menu.is_none() {
                    return;
                }
                let trigger = match menu {
                    Menu::Share => match t.share_menu_anchor {
                        Some(ShareAnchor::Button(bounds)) => Some(bounds),
                        _ => None,
                    },
                    Menu::Add => t.composer_add_bounds.get(),
                    Menu::ComposerAccess | Menu::ConfirmFull => t.composer_access_bounds.get(),
                    _ => None,
                };
                if trigger.is_some_and(|bounds| bounds.contains(&event.position)) {
                    return;
                }
                t.menu = None;
                cx.notify()
            }));
        if is_add {
            let show_fade = add_scrollable
                && (self.menu_keys.scroll.max_offset().y + self.menu_keys.scroll.offset().y
                    > px(4.)
                    || self.menu_keys.scroll.max_offset().y <= px(0.5));
            popup = popup.child(
                col()
                    .relative()
                    .w_full()
                    .when(add_scrollable, |s| s.h(px(add_inner_h)))
                    .overflow_hidden()
                    .child(
                        col()
                            .id("add-menu-scroll")
                            .w_full()
                            .when(add_scrollable, |s| s.h_full().pr(px(12.)))
                            .when(!add_scrollable, |s| s.max_h(px(add_inner_h)))
                            .overflow_y_scroll()
                            .track_scroll(&self.menu_keys.scroll)
                            .children(children),
                    )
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
                                    linear_color_stop(rgba(add_bg << 8), 0.),
                                    linear_color_stop(rgba((add_bg << 8) | 0xf2), 1.),
                                )),
                        )
                    })
                    .when(add_scrollable, |s| {
                        s.child(typography::menu_scrollbar(&self.menu_keys.scroll, light))
                    }),
            );
        } else {
            popup = popup
                .track_scroll(&self.menu_keys.scroll)
                .overflow_y_scroll()
                .children(children);
        }
        popup
    }
}

#[cfg(test)]
mod tests {
    use super::{Bounds, ShareAnchor, point, px, share_menu_position, size};

    #[test]
    fn share_menu_aligns_to_button_and_clamps_to_window() {
        let anchor = ShareAnchor::Button(Bounds::new(point(px(290.), px(12.)), size(px(28.), px(28.))));
        assert_eq!(share_menu_position(anchor, 242., 460., 400.), (76., 44.));
        assert_eq!(share_menu_position(anchor, 242., 300., 80.), (52., 34.));
        let left = ShareAnchor::Button(Bounds::new(point(px(8.), px(12.)), size(px(28.), px(28.))));
        assert_eq!(share_menu_position(left, 242., 460., 400.), (6., 44.));
    }

    #[test]
    fn share_replaces_the_header_menu_at_its_rendered_origin() {
        let anchor = ShareAnchor::ReplacedMenu(point(px(160.), px(49.)));
        assert_eq!(share_menu_position(anchor, 242., 460., 400.), (160., 49.));
    }
}
