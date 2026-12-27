//! Local settings window. Page selection and scrolling are independent of the chat.
use super::*;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Page {
    #[default]
    General,
    Account,
    Appearance,
    Notifications,
    Accessibility,
    Keys,
    Usage,
    Agent,
    Git,
    Browser,
    Plugins,
    Skills,
    Mcp,
    Connections,
    Automations,
    Storage,
    Archived,
}
const NAV: &[(Page, &str, &str, &str)] = &[
    (Page::General, "Общие", "settings-2", ""),
    (Page::Account, "Аккаунт", "user-round", ""),
    (Page::Appearance, "Оформление", "palette", ""),
    (Page::Notifications, "Уведомления", "bell", ""),
    (Page::Accessibility, "Accessibility", "accessibility", ""),
    (Page::Keys, "Горячие клавиши", "keyboard", ""),
    (Page::Usage, "Usage", "chart-no-axes-column", ""),
    (Page::Agent, "Agent", "square-terminal", "Coding"),
    (Page::Git, "Git", "git-branch", ""),
    (Page::Browser, "Браузер", "globe", ""),
    (
        Page::Plugins,
        "Приложения и плагины",
        "puzzle",
        "Интеграции",
    ),
    (Page::Skills, "Навыки", "blocks", ""),
    (Page::Mcp, "MCP servers", "server", ""),
    (Page::Connections, "Подключения", "globe", ""),
    (Page::Automations, "Автоматизации", "clock", ""),
    (Page::Storage, "Storage", "hard-drive", "Data"),
    (Page::Archived, "Archived chats", "archive", ""),
];
fn page_title(page: Page) -> &'static str {
    NAV.iter()
        .find(|v| v.0 == page)
        .map(|v| v.1)
        .unwrap_or(tr("Общие"))
}
pub(super) fn category(title: &str, c: Colors) -> Div {
    label(title.to_owned())
        .text_color(rgb(c.muted))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .mt(px(17.))
        .mb(px(7.))
        .flex_shrink_0()
}
pub(super) fn record(label_text: impl Into<String>, detail: impl Into<String>, c: Colors) -> Div {
    let detail = detail.into();
    row()
        .w_full()
        .flex_shrink_0()
        .min_h(px(58.))
        .py(px(12.))
        .gap(px(14.))
        .border_b_1()
        .border_color(rgb(c.border))
        .child(
            col()
                .flex_1()
                .gap(px(3.))
                .child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(21.))
                        .child(label_text.into()),
                )
                .when(!detail.is_empty(), |s| {
                    s.child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(18.))
                            .text_color(rgb(c.muted))
                            .child(detail),
                    )
                }),
        )
}
pub(super) fn toggle(
    id: &'static str,
    enabled: bool,
    c: Colors,
    cx: &mut Cx,
    action: impl Fn(&mut Desktop, &mut Win, &mut Cx) + 'static,
) -> Tile {
    tile(id, cx, action)
        .w(px(34.))
        .h(px(20.))
        .px(px(2.))
        .rounded_full()
        .flex_shrink_0()
        .bg(rgb(if enabled { c.fg } else { c.dim }))
        .hover(|s| s.opacity(0.88))
        .when(enabled, |s| s.justify_end())
        .child(
            div()
                .size(px(16.))
                .rounded_full()
                .bg(rgb(c.bg))
                .shadow_sm(),
        )
}
impl Desktop {
    pub(super) fn choose_language(&mut self, language: UiLanguage, w: &mut Win, cx: &mut Cx) {
        if self.prefs().ui_language != language {
            self.session.prefs.ui_language = language;
            self.refresh_language(w, cx);
            self.session.save();
        }
        cx.notify();
    }

    pub(super) fn refresh_language(&mut self, w: &mut Win, cx: &mut Cx) {
        crate::i18n::set(self.prefs().ui_language);
        let new_chat = self.session.is_new() && !self.chat().busy();
        self.editor.update(cx, |s, cx| {
            s.set_placeholder(
                tr(if new_chat {
                    "Поручите что угодно"
                } else {
                    "Работайте с Codex"
                }),
                w,
                cx,
            )
        });
        self.address.update(cx, |s, cx| {
            s.set_placeholder(tr("Search or enter URL"), w, cx)
        });
        self.answer
            .update(cx, |s, cx| s.set_placeholder(tr("Введите ответ"), w, cx));
        self.file_filter
            .update(cx, |s, cx| s.set_placeholder(tr("Filter files…"), w, cx));
        if matches!(self.modal, None | Some(Modal::Settings)) {
            self.query
                .update(cx, |s, cx| s.set_placeholder(tr("Поиск по чатам"), w, cx));
        }
        self.parity_ui
            .auto_name
            .update(cx, |s, cx| s.set_placeholder(tr("Название задачи"), w, cx));
        self.parity_ui.auto_prompt.update(cx, |s, cx| {
            s.set_placeholder(tr("Промпт по расписанию…"), w, cx)
        });
        for (input, text) in self.inspector.inputs.iter().zip([
            "Search skills",
            "Search apps and plugins",
            "Search MCP servers",
            "Search tools",
        ]) {
            input.update(cx, |s, cx| s.set_placeholder(tr(text), w, cx));
        }
        self.localize_solver(w, cx);
    }

    fn choose_chat_folder(&mut self, w: &mut Win, cx: &mut Cx) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr("Choose folder").into()),
        });
        let account = self.session.account_epoch;
        cx.spawn_in(w, async move |weak, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.first()
                && path.is_absolute()
                && path.is_dir()
            {
                let _ = weak.update_in(cx, |t, _, cx| {
                    if t.session.account_epoch != account || t.modal != Some(Modal::Settings) {
                        return;
                    }
                    if let Some(value) = path.to_str() {
                        t.session.prefs.chats_folder = value.into();
                        t.session.save();
                        t.terminal.show(&t.cwd());
                        cx.notify()
                    }
                });
            }
        })
        .detach()
    }
    pub(super) fn cycle_enter(&mut self, cx: &mut Cx) {
        self.session.prefs.cycle_enter();
        for editor in [&self.editor, &self.side.input] {
            let submit = self.prefs().enter_submits(&editor.read(cx).value());
            editor.update(cx, |s, c| s.set_submit_on_enter(submit, c));
        }
        self.session.save();
        cx.notify()
    }
    pub(super) fn apply_theme(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.prefs().system_theme {
            self.session.prefs.light = matches!(
                w.appearance(),
                WindowAppearance::Light | WindowAppearance::VibrantLight
            )
        }
        Theme::change(
            if self.prefs().light {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            },
            Some(w),
            cx,
        );
        let light = self.prefs().light;
        let f = &self.prefs().fonts;
        let theme = Theme::global_mut(cx);
        theme.colors.foreground = rgb(if light { 0x191919 } else { 0xd8d7d8 }).into();
        theme.colors.muted_foreground = rgb(if light { 0x77787a } else { 0x7d7a7d }).into();
        theme.font_family = f.ui();
        theme.mono_font_family = f.mono();
        theme.mono_font_size = px(f.size as f32);
        Theme::sync_base(cx);
        #[cfg(windows)]
        {
            // `adjust_grayscale_coverage` adds `amount/100 * a * (1 - a)` dilation;
            // 0 preserves unmodified DirectWrite grayscale strokes matching Electron/Chromium.
            let amount = 0u8;
            #[cfg(debug_assertions)]
            let amount = std::env::args()
                .skip_while(|s| s != "--qa-contrast")
                .nth(1)
                .and_then(|v| v.parse::<u8>().ok())
                .unwrap_or(amount);
            gpui::set_windows_grayscale_contrast(amount);
            let mica = super::mica_supported();
            super::sync_dwm_window(w, !self.prefs().light, mica);
            w.set_background_appearance(if mica {
                WindowBackgroundAppearance::MicaBackdrop
            } else {
                WindowBackgroundAppearance::Opaque
            });
        }
        cx.set_text_rendering_mode(if self.prefs().grayscale {
            TextRenderingMode::Grayscale
        } else {
            TextRenderingMode::PlatformDefault
        });
        cx.notify()
    }
    pub(super) fn select_page(&mut self, page: Page, cx: &mut Cx) {
        self.inspector.clear();
        self.fonts.face = None;
        self.key_editor.clear();
        self.settings_page = page;
        self.settings_scroll = ScrollHandle::new();
        if self.session.ready {
            match page {
                Page::Mcp => self.session.server_status(),
                Page::Plugins => {
                    self.session.plugins();
                    self.session.parity_list_plugins(false);
                    self.session.parity_list_apps(false);
                }
                Page::Skills => self.session.skills(),
                Page::Agent => {
                    self.session.parity_load_providers();
                    self.session.parity_load_features();
                    self.session.parity_check_sandbox();
                    self.session.parity_load_hooks();
                }
                Page::Usage => self.session.load_activity(),
                Page::Archived => self.session.index(true, false),
                _ => {}
            }
        }
        cx.notify()
    }
    pub(super) fn settings_dialog(&self, width: f32, height: f32, cx: &mut Cx) -> Tile {
        let c = self.colors();
        let p = self.prefs();
        let page = self.settings_page;
        let ww = (width * 0.92).min(1200.);
        let wh = (height * 0.85).min(784.);
        let compact = ww < 710.;
        let sidebar = if compact {
            58.
        } else {
            (ww / 3.).min(p.sidebar.min(275.))
        };
        let area = ww - sidebar;
        let pad = if compact { 15. } else { 24. };
        let mut nav = col()
            .id("settings-nav")
            .w(px(sidebar))
            .h_full()
            .flex_shrink_0()
            .pt(px(12.))
            .px(px(9.))
            .bg(rgb(if p.light { 0xf6f6f6 } else { 0x1f2022 }))
            .rounded_tl(px(19.))
            .rounded_bl(px(19.))
            .border_r_1()
            .border_color(rgb(c.border))
            .child(
                row()
                    .h(px(42.))
                    .flex_shrink_0()
                    .gap(px(7.))
                    .px(px(4.))
                    .child(button(
                        "settings-back",
                        "arrow-left",
                        tr("Back to chat"),
                        c,
                        cx,
                        |t, w, cx| t.dismiss(w, cx),
                    ))
                    .when(!compact, |s| {
                        s.child(
                            label(tr("Настройки"))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(15.)),
                        )
                    }),
            );
        let mut nav_items = col()
            .id("settings-options")
            .w_full()
            .flex_1()
            .overflow_y_scroll()
            .gap(px(2.))
            .pt(px(8.))
            .pb(px(12.));
        for (i, &(dest, title, glyph, heading)) in NAV.iter().enumerate() {
            let (title, heading) = (tr(title), tr(heading));
            if !heading.is_empty() {
                nav_items = nav_items.child(if compact {
                    line(c).my(px(8.))
                } else {
                    category(heading, c).mx(px(10.))
                })
            }
            nav_items = nav_items.child(
                tile(("nav", i), cx, move |t, _, cx| t.select_page(dest, cx))
                    .w_full()
                    .flex_shrink_0()
                    .gap(px(10.))
                    .rounded(px(9.))
                    .h(px(34.))
                    .px(px(11.))
                    .when(page == dest, |s| {
                        s.bg(rgb(c.selected)).text_color(rgb(c.fg))
                    })
                    .when(page != dest, |s| {
                        s.text_color(rgb(c.subtle))
                            .hover(move |s| s.bg(rgb(c.hover)))
                    })
                    .child(icon(glyph, 16., if page == dest { c.fg } else { c.subtle }))
                    .when(!compact, |s| s.child(label(title).text_size(px(14.))))
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(title, Some(340.), c, c.bg == 0xffffff, w, cx)),
            )
        }
        nav = nav.child(nav_items);
        let mut content = col()
            .id(("preference-page", page as usize))
            .track_scroll(&self.settings_scroll)
            .w_full()
            .flex_1()
            .overflow_y_scroll()
            .pb(px(36.))
            .px(px(pad));
        macro_rules! setting {
            ($id:literal,$title:expr,$detail:expr,$field:ident) => {{
                content = content.child(record($title, $detail, c).child(toggle(
                    $id,
                    p.$field,
                    c,
                    cx,
                    |t, _, _| {
                        t.session.prefs.$field = !t.prefs().$field;
                        t.session.save()
                    },
                )))
            }};
        }
        macro_rules! action {
            ($id:literal,$title:expr,$detail:expr,$value:expr,$callback:expr) => {{
                content = content.child(
                    record($title, $detail, c).child(pill($id, $value, false, c, cx, $callback)),
                )
            }};
        }
        match page {
            Page::General => {
                let mut language = record(tr("Язык"), tr("Укажите язык интерфейса клиента."), c);
                for option in UiLanguage::ALL {
                    language = language.child(pill(
                        if option == UiLanguage::Ru {
                            "language-ru"
                        } else {
                            "language-en"
                        },
                        option.name(),
                        p.ui_language == option,
                        c,
                        cx,
                        move |t, w, cx| t.choose_language(option, w, cx),
                    ));
                }
                content = content.child(language);
                content = content.child(category(tr("Window"), c)).child(
                    record(
                        tr("Remember window position"),
                        tr("Restore size, monitor and maximized state on launch."),
                        c,
                    )
                    .child(toggle(
                        "remember-window",
                        p.remember_window,
                        c,
                        cx,
                        |t, _, _| {
                            t.session.prefs.remember_window = !t.prefs().remember_window;
                            if !t.prefs().remember_window {
                                t.session.prefs.placement = None
                            }
                            t.session.save()
                        },
                    )),
                );
                action!(
                    "start-screen",
                    tr("Start screen"),
                    tr("Choose what opens when you launch the app."),
                    if p.remember_last {
                        tr("Last item")
                    } else {
                        tr("New chat")
                    },
                    |t, _, _| t.toggle_start_screen()
                );
                setting!(
                    "workspace-default",
                    tr("Full view by default"),
                    tr("Open content tabs in full view when you open a panel."),
                    full_default
                );
                let mut location =
                    record(tr("Folder for chats outside projects"), p.chat_root(), c).child(pill(
                        "chat-location",
                        tr("Choose"),
                        false,
                        c,
                        cx,
                        Self::choose_chat_folder,
                    ));
                if !p.chats_folder.is_empty() {
                    location = location.child(button(
                        "chat-location-default",
                        "rotate-ccw",
                        tr("Reset to the default folder"),
                        c,
                        cx,
                        |t, _, _| {
                            t.session.prefs.chats_folder.clear();
                            t.session.save();
                            t.terminal.show(&t.cwd())
                        },
                    ))
                }
                content = content.child(location);
                content = content.child(category(tr("Composer"), c));
                let choices = if compact && p.ctrl_multiline {
                    tr("Multiline")
                } else {
                    p.enter_label()
                };
                action!(
                    "enter-send",
                    tr("Enter behavior"),
                    if compact {
                        p.enter_label()
                    } else {
                        tr("Choose when Enter sends a prompt or inserts a new line.")
                    },
                    choices,
                    |t, _, cx| t.cycle_enter(cx)
                );
                content=content.child(record(tr("Show predictions"),if self.chat().suggestion.unavailable{tr("Predictions are unavailable for this chat. Turn off and on to retry.")}else{tr("Ask Codex for a suggested follow-up after a reply. May use your account allowance. Press Tab to add it to your draft.")},c)
                    .child(toggle("show-predictions",p.predictions,c,cx,|t,_,_|t.session.toggle_predictions())));
                setting!(
                    "context-meter",
                    tr("Показывать контекст"),
                    tr("See how close the current chat is to its context limit."),
                    show_context
                );
                setting!(
                    "follow-up",
                    tr("Queue follow-ups"),
                    if p.ctrl_multiline {
                        "Ctrl+Shift+Enter switches behavior for multiline prompts. Ctrl+Enter switches it for one line."
                    } else if p.send_enter {
                        tr("While working, Ctrl+Enter uses the other behavior.")
                    } else {
                        tr("While working, Ctrl+Shift+Enter uses the other behavior.")
                    },
                    queue_default
                );
                action!(
                    "review-delivery",
                    tr("Review delivery"),
                    tr("Start /review in this chat or launch a separate read-only review chat."),
                    if p.detached_review {
                        tr("Detached")
                    } else {
                        tr("Inline")
                    },
                    |t, _, _| {
                        t.session.prefs.detached_review = !t.prefs().detached_review;
                        t.session.save()
                    }
                );
                setting!(
                    "default-plan",
                    tr("Start in Plan mode"),
                    tr("Ask Codex to plan before implementing in new chats."),
                    default_plan
                );
                content = content.child(category(tr("Sidebar"), c));
                setting!(
                    "projects",
                    tr("Group by project"),
                    tr("Show project folders above recent chats."),
                    show_projects
                );
                content = content.child(
                    record(
                        tr("Manual order"),
                        tr("Drag chats within a group to reorder them."),
                        c,
                    )
                    .child(toggle(
                        "manual-order",
                        p.order.manual,
                        c,
                        cx,
                        |t, _, _| {
                            t.session.prefs.order.manual = !t.prefs().order.manual;
                            t.session.save()
                        },
                    )),
                );
                if !p.order.manual {
                    setting!(
                        "recent-first",
                        tr("Newest first"),
                        tr("Order chats by their most recent activity."),
                        newest_first
                    );
                }
                setting!(
                    "focus-refresh",
                    tr("Refresh chats when returning"),
                    tr("Check for updates from other Codex windows."),
                    focus_refresh
                );
                setting!(
                    "show-times",
                    tr("Show timestamps"),
                    tr("Display the age of each chat in the sidebar."),
                    show_times
                );
                content = content.child(
                    record(
                        tr("Chats per project"),
                        tr("Show more chats by expanding a folder."),
                        c,
                    )
                    .child(button(
                        "count-down",
                        "minus",
                        tr("Show fewer chats"),
                        c,
                        cx,
                        |t, _, _| {
                            t.session.prefs.limit_project_threads =
                                t.prefs().limit_project_threads.saturating_sub(1).max(1);
                            t.session.save()
                        },
                    ))
                    .child(label(p.limit_project_threads.to_string()).text_size(px(13.)))
                    .child(button(
                        "count-up",
                        "plus",
                        tr("Show more chats"),
                        c,
                        cx,
                        |t, _, _| {
                            t.session.prefs.limit_project_threads =
                                (t.prefs().limit_project_threads + 1).min(50);
                            t.session.save()
                        },
                    )),
                );
                action!(
                    "layout-reset",
                    tr("Reset layout"),
                    tr("Restore sidebar and panel widths and show hidden projects."),
                    tr("Сбросить"),
                    |t, _, _| {
                        let p = &mut t.session.prefs;
                        p.hidden.clear();
                        p.collapsed.clear();
                        p.sidebar = 405.;
                        p.right = 649.;
                        p.sidebar_hidden = false;
                        p.zoom = 1.;
                        t.session.save()
                    }
                );
            }
            Page::Account => {
                content = content.child(category(tr("Profile"), c));
                content = content.child(self.avatar_settings(cx));
                if self.session.signed_in {
                    let info = if self.session.account.is_empty() {
                        tr("Connected to the local Codex server").to_owned()
                    } else {
                        self.session.account.clone()
                    };
                    action!(
                        "profile",
                        self.session.name(),
                        info,
                        tr("Edit name"),
                        |t, w, cx| t.show_modal(Modal::Profile, w, cx)
                    );
                    action!(
                        "account-usage",
                        tr("Subscription"),
                        self.session.plan.clone(),
                        tr("Usage"),
                        |t, _, cx| t.select_page(Page::Usage, cx)
                    );
                    action!(
                        "sign-out",
                        tr("Выход из аккаунта"),
                        tr("Завершить текущую сессию Codex и очистить состояние окна."),
                        tr("Выйти"),
                        |t, _, cx| {
                            t.login_waiting = false;
                            t.session.logout();
                            cx.notify();
                        }
                    );
                } else {
                    action!(
                        "sign-in",
                        tr("Connect your account"),
                        tr("Continue in your browser with the Codex sign-in flow."),
                        tr("Sign in"),
                        |t, _, _| {
                            t.login_waiting = true;
                            t.session.login()
                        }
                    );
                    if self.login_waiting {
                        action!(
                            "cancel-sign-in",
                            tr("Ожидание входа…"),
                            tr("Отменить текущий запрос авторизации в браузере."),
                            tr("Отменить"),
                            |t, _, cx| {
                                t.login_waiting = false;
                                t.session.cancel_login();
                                cx.notify();
                            }
                        );
                    }
                }
                content = content.child(category(tr("Local connection"), c));
                action!(
                    "client-info",
                    "RCodex",
                    format!(
                        "Independent Windows client  ·  v{}",
                        env!("CARGO_PKG_VERSION")
                    ),
                    tr("О программе"),
                    |t, w, cx| t.show_modal(Modal::About, w, cx)
                );
                action!(
                    "server-info",
                    tr("Codex app server"),
                    if self.session.ready {
                        tr("Connected")
                    } else {
                        tr("Disconnected")
                    },
                    tr("Reconnect"),
                    |t, w, cx| {
                        t.dismiss(w, cx);
                        t.reconnect(w, cx)
                    }
                );
                content = content.child(self.parity_account_section(c, cx));
            }
            Page::Appearance if self.fonts.face.is_some() => {}
            Page::Appearance => {
                content = content.child(category(tr("Тема"), c));
                let mut choices = row().w_full().gap(px(11.)).py(px(9.)).flex_shrink_0();
                for (i, name) in [tr("Светлая"), tr("Тёмная"), tr("System")]
                    .into_iter()
                    .enumerate()
                {
                    let active = if i == 2 {
                        p.system_theme
                    } else {
                        !p.system_theme && p.light == (i == 0)
                    };
                    let light = i == 0 || (i == 2 && p.light);
                    let base = if light { 0xffffff } else { 0x171819 };
                    let nav = if light { 0xf1f1f4 } else { 0x25272d };
                    let ink = if light { 0xd2d4d9 } else { 0x46494e };
                    choices = choices.child(
                        tile(("mode", i), cx, move |t, w, cx| {
                            t.session.prefs.system_theme = i == 2;
                            t.session.prefs.light = i == 0;
                            t.apply_theme(w, cx);
                            t.session.save()
                        })
                        .flex_1()
                        .flex_col()
                        .gap(px(6.))
                        .min_w_0()
                        .child(
                            row()
                                .items_stretch()
                                .overflow_hidden()
                                .w_full()
                                .h(px(if compact { 66. } else { 91. }))
                                .rounded(px(11.))
                                .border_2()
                                .border_color(rgb(if active { c.fg } else { c.border }))
                                .bg(rgb(base))
                                .child(
                                    col()
                                        .w(relative(0.28))
                                        .bg(rgb(nav))
                                        .rounded_tl(px(9.))
                                        .rounded_bl(px(9.))
                                        .px(px(6.))
                                        .pt(px(12.))
                                        .gap(px(6.))
                                        .children((0..3).map(move |_| {
                                            div().w_full().h(px(3.)).rounded_full().bg(rgb(ink))
                                        })),
                                )
                                .child(
                                    col()
                                        .flex_1()
                                        .p(px(9.))
                                        .gap(px(6.))
                                        .child(
                                            row().justify_end().child(
                                                div()
                                                    .w(relative(0.57))
                                                    .h(px(12.))
                                                    .rounded_full()
                                                    .bg(rgb(p.accent)),
                                            ),
                                        )
                                        .child(
                                            div()
                                                .w(relative(0.8))
                                                .h(px(3.))
                                                .rounded_full()
                                                .bg(rgb(ink)),
                                        )
                                        .child(
                                            div()
                                                .w(relative(0.6))
                                                .h(px(3.))
                                                .rounded_full()
                                                .bg(rgb(ink)),
                                        )
                                        .child(space())
                                        .child(
                                            div().w_full().h(px(12.)).rounded_full().bg(rgb(nav)),
                                        ),
                                ),
                        )
                        .child(
                            label(name).text_size(px(13.)).text_color(rgb(if active {
                                c.fg
                            } else {
                                c.muted
                            })),
                        ),
                    )
                }
                content = content.child(choices);
                let mut colors = record(tr("Accent color"), tr("Color of your messages."), c);
                let mut dots = row().gap(px(if compact { 4. } else { 9. }));
                for (i, color) in [0x383838, 0x3b82f6, 0x374a73, 0x225f65, 0x614387, 0x914827]
                    .into_iter()
                    .enumerate()
                {
                    dots = dots.child(
                        tile(("color", i), cx, move |t, _, _| {
                            t.session.prefs.accent = color;
                            t.session.save()
                        })
                        .size(px(if compact { 21. } else { 25. }))
                        .rounded_full()
                        .bg(rgb(color))
                        .justify_center()
                        .when(color == p.accent, |s| s.child(icon("check", 14., 0xffffff))),
                    )
                }
                colors = colors.child(dots);
                content = content.child(colors).child(category(tr("Text"), c));
                content = content.child(
                    record(tr("UI font size"), tr("Adjust chat and interface text."), c)
                        .child(button(
                            "smaller",
                            "minus",
                            tr("Smaller"),
                            c,
                            cx,
                            |t, w, cx| t.zoom(-0.05, w, cx),
                        ))
                        .child(
                            tile("reset-font", cx, |t, w, cx| t.zoom(0., w, cx))
                                .child(label(format!("{:.0}%", p.zoom * 100.)).text_size(px(13.))),
                        )
                        .child(button("larger", "plus", tr("Larger"), c, cx, |t, w, cx| {
                            t.zoom(0.05, w, cx)
                        })),
                );
                content = content.child(self.font_settings(compact, c, cx));
                content = content.child(
                    record(
                        tr("Font smoothing"),
                        tr("Use grayscale anti-aliasing for text."),
                        c,
                    )
                    .child(toggle(
                        "font-smoothing",
                        p.grayscale,
                        c,
                        cx,
                        |t, w, cx| {
                            t.session.prefs.grayscale = !t.prefs().grayscale;
                            t.apply_theme(w, cx);
                            t.session.save()
                        },
                    )),
                );
                content = content.child(
                    record(
                        tr("Wrap long lines"),
                        tr("Wrap source files in the editor."),
                        c,
                    )
                    .child(toggle(
                        "code-wrap",
                        p.word_wrap,
                        c,
                        cx,
                        Self::set_wrap,
                    )),
                );
                setting!(
                    "show-tools",
                    tr("Show tool activity"),
                    tr("Include commands, file changes, and progress."),
                    show_work
                );
                setting!(
                    "fold-tools",
                    tr("Collapse tool details"),
                    tr("Expand an activity to see its output."),
                    compact_tools
                );
            }
            Page::Notifications => {
                content = content.child(self.notifications_view(area - pad * 2., c, cx))
            }
            Page::Accessibility => {
                content = content.child(category(tr("Motion"), c));
                setting!(
                    "reduce-motion",
                    tr("Reduce motion"),
                    tr(
                        "Skip panel transitions, animated icons, and streaming text effects. Windows motion preferences also apply."
                    ),
                    reduce_motion
                );
                content = content.child(category(tr("Reading"), c));
                setting!(
                    "activity-visible",
                    tr("Show tool activity"),
                    tr("Keep commands and file changes in the conversation."),
                    show_work
                );
                action!(
                    "accessibility-size",
                    tr("Text size"),
                    format!("{:.0}% of the default size", p.zoom * 100.),
                    tr("Adjust"),
                    |t, _, cx| t.select_page(Page::Appearance, cx)
                );
                action!(
                    "keyboard-list",
                    tr("Keyboard controls"),
                    tr("See shortcuts for the composer, panels, and browser."),
                    tr("Shortcuts"),
                    |t, _, cx| t.select_page(Page::Keys, cx)
                );
            }
            Page::Keys => content = content.child(self.shortcut_list(c, cx)),
            Page::Usage => {
                content = content.child(category(tr("Rate limits"), c));
                let usage = &self.session.usage;
                if usage.windows.iter().all(Option::is_none) {
                    for message in usage.summaries() {
                        content = content.child(record(tr("Usage"), message, c))
                    }
                }
                for limit in usage.windows.iter().flatten() {
                    content = content.child(usage::meter_row(limit, c, false))
                }
                if usage.server_allowed == Some(false) {
                    content = content.child(record(
                        tr("Included usage"),
                        tr("The server reports that included usage is currently unavailable."),
                        c,
                    ))
                }
                for (name, limit) in &usage.other {
                    content = content
                        .child(category(name, c))
                        .child(usage::meter_row(limit, c, false))
                }
                action!(
                    "usage-refresh",
                    tr("Account usage"),
                    tr("Values are reported by your account."),
                    tr("Refresh"),
                    |t, _, _| t.session.load_activity()
                );
                if let Some(activity) = &usage.activity {
                    content = content
                        .child(category(tr("Token usage history"), c))
                        .child(usage::chart(activity, area - 2. * pad, c))
                } else if usage.loading_activity {
                    content = content.child(record(tr("Token usage history"), tr("Loading…"), c))
                }
                content = content.child(category(tr("Current chat"), c));
                let (used, max) = self.chat().usage;
                let context = if max > 0 {
                    format!("{used} of {max} tokens used")
                } else {
                    tr("Available after a turn in this chat.").into()
                };
                content = content.child(record(tr("Context window"), context, c));
                {
                    let snap = self.hud.reader.snapshot();
                    let pricing = &p.hud_pricing;
                    let is_official = pricing.mode == crate::hud::PricingMode::Official;
                    let day_sav = snap.today.savings_vs_official(pricing);
                    let ses_sav = snap.session.savings_vs_official(pricing);
                    let img_rate = pricing.effective_image_rate();
                    let savings_green = if self.prefs().light { 0x15803d } else { 0x86cfa0 };
                    let savings_warn = if self.prefs().light { 0xb45309 } else { 0xf59e0b };
                    let savings_line = |title: &str,
                                        sav: crate::hud::SavingsSummary,
                                        images: u64|
                     -> Div {
                        let detail = if sav.official <= 0.0 && images == 0 {
                            format!(
                                "{} {} · {} $0.00",
                                title,
                                crate::hud::format_usd(sav.current),
                                tr("Официально:")
                            )
                        } else if sav.saved > 1e-9 {
                            format!(
                                "{} {} · {} {} · {} {} (−{:.0}%)",
                                title,
                                crate::hud::format_usd(sav.current),
                                tr("Официально:"),
                                crate::hud::format_usd(sav.official),
                                tr("Экономия:"),
                                crate::hud::format_usd(sav.saved),
                                sav.percent.abs()
                            )
                        } else if sav.saved < -1e-9 {
                            format!(
                                "{} {} · {} {} · {} +{} (+{:.0}%)",
                                title,
                                crate::hud::format_usd(sav.current),
                                tr("Официально:"),
                                crate::hud::format_usd(sav.official),
                                tr("Разница:"),
                                crate::hud::format_usd(sav.saved),
                                sav.percent.abs()
                            )
                        } else {
                            format!(
                                "{} {} · {} {}",
                                title,
                                crate::hud::format_usd(sav.current),
                                tr("Официально:"),
                                crate::hud::format_usd(sav.official)
                            )
                        };
                        let img_note = (images > 0).then(|| {
                            format!(
                                " · {} {} ({})",
                                images,
                                tr("изобр."),
                                crate::hud::format_usd(images as f64 * img_rate)
                            )
                        });
                        div()
                            .w_full()
                            .flex_shrink_0()
                            .child(
                                label(format!(
                                    "{detail}{}",
                                    img_note.as_deref().unwrap_or("")
                                ))
                                .text_size(px(12.))
                                .line_height(px(18.))
                                .text_color(rgb(if sav.saved > 1e-9 {
                                    savings_green
                                } else if sav.saved < -1e-9 {
                                    savings_warn
                                } else {
                                    c.muted
                                })),
                            )
                    };

                    let selected_slug = self.hud.price_model.clone();
                    let mut slugs: Vec<String> = pricing
                        .base_table()
                        .iter()
                        .map(|(s, _)| (*s).to_owned())
                        .collect();
                    for m in &self.session.models {
                        let s = m.id.trim().to_ascii_lowercase();
                        if !s.is_empty() && !slugs.contains(&s) {
                            slugs.push(s);
                        }
                    }
                    for k in pricing.overrides.keys() {
                        if !k.is_empty() && !slugs.contains(k) {
                            slugs.push(k.clone());
                        }
                    }

                    content = content.child(category(tr("Прайсинг моделей HUD"), c));
                    content = content.child(
                        row()
                            .w_full()
                            .flex_shrink_0()
                            .gap(px(6.))
                            .pb(px(10.))
                            .child(pill(
                                "hud-mode-official",
                                tr("Официальные цены"),
                                is_official,
                                c,
                                cx,
                                |t, w, cx| {
                                    t.set_hud_pricing_mode(
                                        crate::hud::PricingMode::Official,
                                        w,
                                        cx,
                                    )
                                },
                            ))
                            .child(pill(
                                "hud-mode-custom",
                                tr("Пользовательские цены"),
                                !is_official,
                                c,
                                cx,
                                |t, w, cx| {
                                    t.set_hud_pricing_mode(
                                        crate::hud::PricingMode::Custom,
                                        w,
                                        cx,
                                    )
                                },
                            )),
                    );
                    content = content.child(
                        col()
                            .w_full()
                            .flex_shrink_0()
                            .gap(px(4.))
                            .px(px(12.))
                            .py(px(10.))
                            .mb(px(10.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(rgb(c.border))
                            .bg(rgb(c.raised))
                            .child(
                                label(tr("Сколько сэкономил"))
                                    .flex_shrink_0()
                                    .text_size(px(11.5))
                                    .line_height(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(c.fg)),
                            )
                            .child(savings_line(tr("Сегодня:"), day_sav, snap.today.images))
                            .child(savings_line(tr("Сессия:"), ses_sav, snap.session.images))
                            .child(
                                div()
                                    .w_full()
                                    .flex_shrink_0()
                                    .pt(px(2.))
                                    .child(
                                        label(format!(
                                            "{} {} {} · {}: {}  ·  {} {} {} · {}: {}",
                                            tr("Сегодня:"),
                                            tr("Запись в кэш"),
                                            crate::hud::format_tokens(snap.today.cache_write),
                                            crate::hud::IMAGE_MODEL_SLUG,
                                            snap.today.images,
                                            tr("Сессия:"),
                                            tr("Запись в кэш"),
                                            crate::hud::format_tokens(snap.session.cache_write),
                                            crate::hud::IMAGE_MODEL_SLUG,
                                            snap.session.images,
                                        ))
                                        .text_size(px(11.5))
                                        .line_height(px(16.))
                                        .text_color(rgb(c.muted)),
                                    ),
                            ),
                    );

                    // Unified compact pricing table (`Модель | Ввод $ | Выход $ | Чтение кэша $ | Запись в кэш $`)
                    let header_row = row()
                        .w_full()
                        .flex_shrink_0()
                        .h(px(30.))
                        .px(px(12.))
                        .gap(px(10.))
                        .bg(rgb(c.raised))
                        .border_b_1()
                        .border_color(rgb(c.border))
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(c.muted))
                        .child(div().flex_1().min_w(px(140.)).child(tr("Модель")))
                        .child(div().w(px(76.)).flex_shrink_0().text_right().child(tr("Ввод $")))
                        .child(div().w(px(76.)).flex_shrink_0().text_right().child(tr("Выход $")))
                        .child(
                            div()
                                .w(px(100.))
                                .flex_shrink_0()
                                .text_right()
                                .child(tr("Чтение кэша $")),
                        )
                        .child(
                            div()
                                .w(px(102.))
                                .flex_shrink_0()
                                .text_right()
                                .child(tr("Запись в кэш $")),
                        );

                    let diff_accent = if self.prefs().light {
                        0x004f99
                    } else {
                        0x99ceff
                    };
                    let model_rows = slugs.into_iter().enumerate().map(|(idx, slug)| {
                        let is_sel = slug == selected_slug;
                        let is_ovr = pricing.overrides.contains_key(&slug);
                        let rates = pricing.rates_for(&slug);
                        let [in_diff, out_diff, read_diff, write_diff] =
                            pricing.rates_diff(&slug);
                        let fmt = |val: Option<f64>| {
                            val.map(crate::hud::format_rate)
                                .unwrap_or_else(|| "—".to_owned())
                        };
                        let bg = if is_sel { c.selected } else { c.bg };
                        let fg = if is_sel { c.strong() } else { c.fg };
                        let dot_color = if self.prefs().light { 0xd97706 } else { 0xf59e0b };
                        let slug_label = slug.clone();
                        tile(("hud-model-row", idx), cx, move |t, w, cx| {
                            t.select_hud_pricing_model(&slug, w, cx)
                        })
                        .w_full()
                        .flex_shrink_0()
                        .h(px(28.))
                        .px(px(12.))
                        .gap(px(10.))
                        .border_b_1()
                        .border_color(rgb(c.border))
                        .bg(rgb(bg))
                        .text_size(px(11.5))
                        .text_color(rgb(fg))
                        .hover(move |s| s.bg(rgb(c.hover)))
                        .child(
                            row()
                                .flex_1()
                                .min_w(px(140.))
                                .gap(px(6.))
                                .child(label(slug_label).truncate())
                                .when(is_ovr, |s| {
                                    s.child(
                                        div()
                                            .size(px(6.))
                                            .rounded_full()
                                            .flex_shrink_0()
                                            .bg(rgb(dot_color)),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .w(px(76.))
                                .flex_shrink_0()
                                .text_right()
                                .when(in_diff, |s| s.text_color(rgb(diff_accent)))
                                .child(fmt(rates.map(|r| r.input))),
                        )
                        .child(
                            div()
                                .w(px(76.))
                                .flex_shrink_0()
                                .text_right()
                                .when(out_diff, |s| s.text_color(rgb(diff_accent)))
                                .child(fmt(rates.map(|r| r.output))),
                        )
                        .child(
                            div()
                                .w(px(100.))
                                .flex_shrink_0()
                                .text_right()
                                .when(read_diff, |s| s.text_color(rgb(diff_accent)))
                                .child(fmt(rates.map(|r| r.cache_read))),
                        )
                        .child(
                            div()
                                .w(px(102.))
                                .flex_shrink_0()
                                .text_right()
                                .when(write_diff, |s| s.text_color(rgb(diff_accent)))
                                .child(fmt(rates.map(|r| r.cache_write))),
                        )
                    });

                    let image_row = row()
                        .w_full()
                        .flex_shrink_0()
                        .h(px(28.))
                        .px(px(12.))
                        .gap(px(10.))
                        .bg(rgb(c.raised))
                        .text_size(px(11.5))
                        .text_color(rgb(c.muted))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(140.))
                                .text_color(rgb(c.fg))
                                .child(format!("{} ({})", crate::hud::IMAGE_MODEL_SLUG, tr("за картинку"))),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_right()
                                .text_color(rgb(c.fg))
                                .child(format!("${} / {}", crate::hud::format_rate(img_rate), tr("шт."))),
                        );

                    content = content.child(
                        col()
                            .w_full()
                            .flex_shrink_0()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(rgb(c.border))
                            .overflow_hidden()
                            .child(header_row)
                            .children(model_rows)
                            .child(image_row),
                    );

                    content = content.child(
                        row()
                            .w_full()
                            .flex_shrink_0()
                            .pt(px(12.))
                            .justify_between()
                            .child(
                                label(format!(
                                    "{} · $/1M{}",
                                    selected_slug,
                                    if pricing.overrides.contains_key(&selected_slug) {
                                        " · изм."
                                    } else {
                                        ""
                                    }
                                ))
                                .text_size(px(11.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(c.fg)),
                            ),
                    );
                    content = content.child(
                        row()
                            .w_full()
                            .flex_shrink_0()
                            .gap(px(8.))
                            .py(px(6.))
                            .child(
                                col()
                                    .flex_1()
                                    .gap(px(3.))
                                    .child(
                                        label(tr("Ввод $"))
                                            .text_size(px(11.5))
                                            .text_color(rgb(c.muted)),
                                    )
                                    .child(Input::new(&self.hud.price_in)),
                            )
                            .child(
                                col()
                                    .flex_1()
                                    .gap(px(3.))
                                    .child(
                                        label(tr("Выход $"))
                                            .text_size(px(11.5))
                                            .text_color(rgb(c.muted)),
                                    )
                                    .child(Input::new(&self.hud.price_out)),
                            )
                            .child(
                                col()
                                    .flex_1()
                                    .gap(px(3.))
                                    .child(
                                        label(tr("Чтение кэша $"))
                                            .text_size(px(11.5))
                                            .text_color(rgb(c.muted)),
                                    )
                                    .child(Input::new(&self.hud.price_cache_read)),
                            )
                            .child(
                                col()
                                    .flex_1()
                                    .gap(px(3.))
                                    .child(
                                        label(tr("Запись в кэш $"))
                                            .text_size(px(11.5))
                                            .text_color(rgb(c.muted)),
                                    )
                                    .child(Input::new(&self.hud.price_cache_write)),
                            )
                            .child(
                                col()
                                    .w(px(108.))
                                    .flex_shrink_0()
                                    .gap(px(3.))
                                    .child(
                                        label("gpt-image-2 $")
                                            .text_size(px(11.5))
                                            .text_color(rgb(c.muted)),
                                    )
                                    .child(Input::new(&self.hud.price_image)),
                            ),
                    );
                    content = content.child(
                        row()
                            .w_full()
                            .flex_shrink_0()
                            .justify_end()
                            .gap(px(6.))
                            .pt(px(4.))
                            .pb(px(12.))
                            .child(pill(
                                "hud-pricing-apply",
                                tr("Применить"),
                                true,
                                c,
                                cx,
                                |t, _, cx| t.apply_hud_pricing(cx),
                            ))
                            .child(pill(
                                "hud-pricing-reset-one",
                                tr("Сбросить модель"),
                                false,
                                c,
                                cx,
                                |t, w, cx| t.reset_hud_pricing_model(w, cx),
                            ))
                            .child(pill(
                                "hud-pricing-reset-all",
                                tr("Сбросить все"),
                                false,
                                c,
                                cx,
                                |t, w, cx| t.reset_all_hud_pricing(w, cx),
                            )),
                    );
                }
            }
            Page::Agent => {
                content = content.child(category(tr("Model"), c));
                action!(
                    "agent-model",
                    tr("Model"),
                    display_model(&self.chat().info.model),
                    tr("Change"),
                    |t, _, _| t.popup(Menu::Models)
                );
                action!(
                    "agent-effort",
                    tr("Reasoning effort"),
                    effort_label(&self.chat().info.effort),
                    tr("Change"),
                    |t, _, _| t.popup(Menu::Effort)
                );
                if self.session.model().is_some_and(|m| m.tiers.len() > 1) {
                    action!(
                        "agent-speed",
                        tr("Speed"),
                        tr("Faster replies can use more of your allowance."),
                        &self.session.speed_label(),
                        |t, _, _| t.popup(Menu::Speed)
                    );
                }
                content = content.child(category(tr("Permissions"), c));
                action!(
                    "agent-access",
                    tr("Current chat"),
                    self.chat().access.title(),
                    tr("Change"),
                    |t, _, _| t.popup(Menu::Access)
                );
                setting!(
                    "read-only-default",
                    tr("Start chats in read-only mode"),
                    tr(
                        "New chats can read your project. Editing requires a change of permissions."
                    ),
                    default_read_only
                );
                content = content.child(category(tr("Activity"), c));
                setting!(
                    "agent-plan",
                    tr("Plan mode for new chats"),
                    tr("Toggle with Shift+Tab in the composer."),
                    default_plan
                );
                setting!(
                    "agent-compact",
                    tr("Collapse tool details"),
                    tr("Click any command to view its output."),
                    compact_tools
                );
                content = content.child(self.parity_agent_section(c, cx));
            }
            Page::Git => {
                content = content.child(category(tr("Current project"), c));
                action!(
                    "git-review",
                    tr("Review changes"),
                    self.cwd(),
                    tr("Изменения"),
                    |t, w, cx| t.open_panel(Panel::Review, w, cx)
                );
                action!(
                    "git-commit",
                    tr("Commit or push"),
                    tr("Review staged files before creating a commit."),
                    tr("Open"),
                    Self::git_dialog
                );
                action!(
                    "git-fetch",
                    tr("Fetch (получить ссылки)"),
                    tr("Обновить информацию об удалённых ветках без слияния."),
                    tr("Fetch"),
                    |t, w, cx| t.run_git_utility("fetch", w, cx)
                );
                action!(
                    "git-pull",
                    tr("Pull (--ff-only)"),
                    tr("Безопасно подтянуть изменения с удалённой ветки."),
                    tr("Pull"),
                    |t, w, cx| t.run_git_utility("pull", w, cx)
                );
                action!(
                    "git-stash",
                    tr("Stash (спрятать изменения)"),
                    tr("Сохранить текущие незакоммиченные правки во временный стек."),
                    tr("Stash"),
                    |t, w, cx| t.run_git_utility("stash", w, cx)
                );
                action!(
                    "git-stash-pop",
                    tr("Stash Pop (вернуть)"),
                    tr("Восстановить последнее сохранение из stash."),
                    tr("Pop"),
                    |t, w, cx| t.run_git_utility("stash_pop", w, cx)
                );
                action!(
                    "git-pr-view",
                    tr("Pull Request (GitHub CLI)"),
                    tr("Открыть PR текущей ветки или проверить статус через gh."),
                    tr("Открыть PR"),
                    |t, w, cx| t.run_git_utility("pr", w, cx)
                );
                action!(
                    "git-pr-create",
                    tr("Создать Draft PR"),
                    tr("Создать черновик Pull Request для текущей ветки через gh."),
                    tr("Создать PR"),
                    |t, w, cx| t.run_git_utility("pr_create", w, cx)
                );
                action!(
                    "git-files",
                    tr("Project files"),
                    tr("Browse files or edit an open tab."),
                    tr("Open"),
                    |t, w, cx| t.open_panel(Panel::Files, w, cx)
                );
                action!(
                    "git-terminal",
                    "PowerShell",
                    tr("Open a local terminal for this workspace."),
                    tr("Open"),
                    |t, w, cx| t.open_panel(Panel::Terminal, w, cx)
                );
                setting!(
                    "diff-wrap",
                    tr("Word wrap"),
                    tr("Wrap long lines in code review."),
                    diff_wrap
                );
                setting!(
                    "diff-markers",
                    tr("Show diff symbols"),
                    tr("Show plus and minus signs beside changed lines."),
                    diff_symbols
                );
            }
            Page::Browser => {
                content = content.child(category(tr("Web pages"), c));
                action!(
                    "browser-open",
                    tr("In-app browser"),
                    tr("Open a page beside this conversation."),
                    tr("Open"),
                    |t, w, cx| t.open_panel(Panel::Browser, w, cx)
                );
                action!(
                    "download-manager",
                    tr("Downloads"),
                    tr(
                        "Ask before saving browser files to D. Clearing the list leaves your files on disk."
                    ),
                    tr("Manage"),
                    |t, w, cx| t.show_modal(Modal::Downloads, w, cx)
                );
                setting!(
                    "open-links",
                    tr("Open links in Codex"),
                    tr("Open web links from chat in the browser panel."),
                    internal_links
                );
                content=content.child(record(tr("Remember tabs after restart"),tr("Save tab URLs and names with each chat on this PC. Pages load when opened. Turning this off removes the saved tab list for this account."),c)
                    .child(toggle("remember-tabs",p.remember_tabs,c,cx,|t,_,_|{
                        let enabled=!t.prefs().remember_tabs;
                        let Some(identity)=t.session.recovery_scope()else{t.tabs_error=Some(tr("Sign in to save tabs by chat.").into());return};
                        if let Err(e)=t.browser.connect_tabs(identity,&t.session.active).and_then(|_|if enabled{t.browser.sync_tabs(&t.session.chats)}else{t.browser.forget_saved_tabs()}){
                            t.tabs_error=Some(e.to_string());return
                        }
                        t.tabs_error=None;t.session.prefs.remember_tabs=enabled;t.session.save()
                    })));
                if let Some(e) = &self.tabs_error {
                    content = content.child(
                        div()
                            .py(px(8.))
                            .text_size(px(13.))
                            .text_color(rgb(c.bad))
                            .child(e.clone()),
                    )
                }
                action!(
                    "browser-history",
                    tr("History"),
                    tr("Recent pages in this window."),
                    tr("View"),
                    |t, w, cx| t.show_modal(Modal::History, w, cx)
                );
                action!(
                    "bookmark-manager",
                    tr("Bookmarks"),
                    tr("Saved in this app’s local browser profile."),
                    tr("Manage"),
                    |t, w, cx| t.show_modal(Modal::Bookmarks, w, cx)
                );
                action!(
                    "bookmark-bar",
                    tr("Bookmarks bar"),
                    p.bookmarks_bar.title(),
                    tr("Change"),
                    |t, _, _| {
                        t.session.prefs.bookmarks_bar = t.prefs().bookmarks_bar.next();
                        t.session.save()
                    }
                );
                action!(
                    "storage-web",
                    tr("Website data"),
                    format!(r"{DATA}\browser"),
                    tr("Open folder"),
                    |_, _, cx| cx.open_with_system(&Path::new(DATA).join("browser"))
                );
                if !self.browser.tabs.is_empty() {
                    content = content.child(category(tr("Open tabs"), c));
                    for (i, tab) in self.browser.tabs.iter().enumerate() {
                        let title = tab.label();
                        content = content.child(
                            tile(("settings-tab", i), cx, move |t, w, cx| {
                                t.browser.select(i);
                                t.open_panel(Panel::Browser, w, cx)
                            })
                            .w_full()
                            .h(px(40.))
                            .gap(px(10.))
                            .px(px(8.))
                            .flex_shrink_0()
                            .rounded(px(8.))
                            .hover(move |s| s.bg(rgb(c.raised)))
                            .child(icon("globe", 14., c.muted))
                            .child(label(if title.is_empty() {
                                tr("New tab").into()
                            } else {
                                title
                            })),
                        )
                    }
                }
            }
            Page::Mcp | Page::Plugins | Page::Skills => {
                content = content.child(self.integrations_view(c, cx));
                if self.inspector.selection.is_none() {
                    content = content.child(match page {
                        Page::Plugins => self.parity_plugins_section(c, cx),
                        Page::Mcp => self.parity_mcp_section(c, cx),
                        _ => self.parity_skills_section(c, cx),
                    });
                }
            }
            Page::Connections => {
                content = content.child(self.parity_connections_page(c, cx));
            }
            Page::Automations => {
                content = content.child(self.parity_automations_page(c, cx));
            }
            Page::Storage => {
                content = content.child(category(tr("On this PC"), c));
                setting!(
                    "recover-drafts",
                    tr("Save drafts on this PC"),
                    tr(
                        "Protect unsent drafts with Windows for your signed-in account. Existing saved drafts remain available when this is off."
                    ),
                    remember_drafts
                );
                action!(
                    "drafts",
                    tr("Drafts"),
                    if self.shelf.connected() {
                        tr("Reopen unsent messages. Attachments stay in their original locations.")
                    } else {
                        tr("Only in memory until you sign in with a ChatGPT account.")
                    },
                    tr("Manage"),
                    |t, w, cx| t.show_modal(Modal::Drafts, w, cx)
                );
                action!(
                    "prefs-folder",
                    tr("App data"),
                    DATA,
                    tr("Open"),
                    |_, _, cx| cx.open_with_system(Path::new(DATA))
                );
                action!(
                    "prompts-folder",
                    tr("Открыть папку шаблонов"),
                    tr("Глобальные пользовательские .md-шаблоны для меню /"),
                    tr("Open"),
                    |t, _, cx| t.open_global_prompts_folder(cx)
                );
                action!(
                    "project-folder",
                    tr("New chats without a project"),
                    p.chat_root(),
                    tr("Open"),
                    |t, _, cx| cx.open_with_system(Path::new(t.prefs().chat_root()))
                );
                action!(
                    "archive-browser",
                    tr("Archived chats"),
                    tr("Find or restore an archived conversation."),
                    tr("Manage"),
                    |t, _, cx| t.select_page(Page::Archived, cx)
                );
                content = content.child(record(
                    tr("Chat history"),
                    tr("Your installed Codex CLI manages your account and conversation history."),
                    c,
                ));
            }
            Page::Archived => {
                action!(
                    "archived-browse",
                    tr("Archived chats"),
                    tr("Restore a chat to continue it in your sidebar."),
                    tr("Search"),
                    |t, w, cx| t.show_modal(Modal::Archived, w, cx)
                );
                if self.session.archived.is_empty() {
                    content = content.child(category(
                        if self.session.listing {
                            tr("Loading…")
                        } else {
                            tr("No archived chats")
                        },
                        c,
                    ))
                }
                for (i, chat) in self.session.archived.iter().enumerate() {
                    let key = chat.id.clone();
                    let del_key = chat.id.clone();
                    let armed = self.session.confirm_delete.as_deref() == Some(del_key.as_str());
                    content = content.child(
                        record(chat.title.clone(), short_time(chat.updated), c)
                            .child(
                                tile(("restore", i), cx, move |t, _, cx| {
                                    t.archive_thread(key.clone(), false, cx)
                                })
                                .rounded_full()
                                .py(px(5.))
                                .px(px(12.))
                                .bg(rgb(c.badge))
                                .child(tr("Restore")),
                            )
                            .child(
                                tile(("delete-archived", i), cx, move |t, _, cx| {
                                    if t.session.confirm_delete.as_deref() == Some(del_key.as_str())
                                    {
                                        t.session.delete_thread(del_key.clone());
                                    } else {
                                        t.session.confirm_delete = Some(del_key.clone());
                                    }
                                    cx.notify();
                                })
                                .ml(px(6.))
                                .rounded_full()
                                .py(px(5.))
                                .px(px(12.))
                                .bg(rgb(if armed { c.bad } else { c.badge }))
                                .text_color(rgb(if armed { 0xffffff } else { c.bad }))
                                .child(if armed {
                                    tr("Точно удалить?")
                                } else {
                                    tr("Удалить")
                                }),
                            ),
                    )
                }
                if self.session.arch_more.is_some() {
                    content = content.child(
                        pill("older-archive", tr("Load more"), false, c, cx, |t, _, _| {
                            t.session.index(true, true)
                        })
                        .mt(px(12.)),
                    )
                }
            }
        }
        let panel = col()
            .w(px(area))
            .h_full()
            .child(
                row()
                    .pt(px(if compact { 24. } else { 40. }))
                    .pb(px(8.))
                    .px(px(pad))
                    .flex_shrink_0()
                    .gap(px(7.))
                    .child(
                        label(tr(page_title(page)))
                            .flex_1()
                            .text_size(px(if compact { 22. } else { 28. }))
                            .line_height(px(35.))
                            .font_weight(FontWeight::NORMAL),
                    )
                    .child(
                        button("settings-x", "x", tr("Close  Esc"), c, cx, |t, w, cx| {
                            t.dismiss(w, cx)
                        })
                        .rounded_full(),
                    ),
            )
            .when(
                matches!(page, Page::Mcp | Page::Plugins | Page::Skills),
                |s| s.child(self.integrations_bar(c, cx).px(px(pad))),
            )
            .when(page == Page::Keys, |s| {
                s.child(self.shortcut_toolbar(compact, c, cx).px(px(pad)))
            })
            .child(if let Some(face) = self.fonts.face {
                self.font_view(face, compact, c, cx)
            } else {
                col()
                    .relative()
                    .flex_1()
                    .w_full()
                    .child(content)
                    .child(typography::scrollbar(&self.settings_scroll, p.light))
            });
        let card = row()
            .id("settings-surface")
            .relative()
            .top(px(10. * (1. - self.motion.dialog_opacity)))
            .w(px(ww))
            .h(px(wh))
            .overflow_hidden()
            .rounded(px(20.))
            .shadow_lg()
            .occlude()
            .items_stretch()
            .border_1()
            .border_color(rgb(c.border))
            .bg(rgb(if p.light { 0xffffff } else { 0x252526 }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(nav)
            .child(panel);
        row()
            .id("settings-overlay")
            .absolute()
            .inset_0()
            .size_full()
            .justify_center()
            .opacity(self.motion.dialog_opacity)
            .bg(rgba(0x0000002e))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|t, _, w, cx| t.dismiss(w, cx)),
            )
            .child(card)
    }
}
