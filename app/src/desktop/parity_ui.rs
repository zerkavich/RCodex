//! UI panels for extended Codex parity features:
//! Connections (Local/WSL/SSH, universal proxy, updater, diagnostics),
//! Automations & Inbox, Marketplace/Plugins/Apps, MCP OAuth/CRUD,
//! Extra Skill Roots, Providers/Features/Sandbox/Hooks/External Import,
//! and local PDF/HTML WebView2 preview + LaTeX (tectonic) compile.
use super::*;
use crate::{
    automations,
    desktop::settings::{category, record},
    transport::{self, RemoteTarget},
    updater,
};
use std::path::{Path, PathBuf};

pub(super) struct ParityUi {
    pub mcp_name: Entity<InputState>,
    pub mcp_target: Entity<InputState>,
    pub mcp_tool: Entity<InputState>,
    pub mcp_args: Entity<InputState>,
    pub cua_app: Entity<InputState>,
    pub marketplace_src: Entity<InputState>,
    pub skill_root: Entity<InputState>,
    pub provider_id: Entity<InputState>,
    pub provider_url: Entity<InputState>,
    pub auto_name: Entity<InputState>,
    pub auto_prompt: Entity<InputState>,
    pub auto_interval: Entity<InputState>,
    pub ssh_host: Entity<InputState>,
    pub thread_cmd: Entity<InputState>,
    pub remote_fs_path: Entity<InputState>,
    pub plugin_share_path: Entity<InputState>,
    pub wsl_distros: Vec<String>,
    pub ssh_hosts: Vec<String>,
    pub remotes_loaded: bool,
    pub update_status: Option<String>,
    pub update_url: Option<String>,
    pub confirm_fs_remove_path: Option<String>,
    pub confirm_reset_credit: bool,
    pub reset_credit_key: Option<String>,
    pub automations: automations::Store,
}

impl ParityUi {
    pub(super) fn new(w: &mut Win, cx: &mut Cx) -> Self {
        Self {
            mcp_name: cx.new(|c| InputState::new(w, c).placeholder("server-name")),
            mcp_target: cx.new(|c| InputState::new(w, c).placeholder(tr("command args… OR https://…"))),
            mcp_tool: cx.new(|c| InputState::new(w, c).placeholder(tr("tool_name OR resource://uri"))),
            mcp_args: cx.new(|c| InputState::new(w, c).placeholder(r#"{"key":"value"}"#)),
            cua_app: cx.new(|c| InputState::new(w, c).placeholder("Excel, Notepad, Chrome…")),
            marketplace_src: cx.new(|c| InputState::new(w, c).placeholder(tr("owner/repo or local path"))),
            skill_root: cx.new(|c| InputState::new(w, c).placeholder(r"D:\my-skills")),
            provider_id: cx.new(|c| InputState::new(w, c).placeholder("provider_id")),
            provider_url: cx.new(|c| InputState::new(w, c).placeholder("https://api.example.com/v1")),
            auto_name: cx.new(|c| InputState::new(w, c).placeholder(tr("Название задачи"))),
            auto_prompt: cx.new(|c| InputState::new(w, c).placeholder(tr("Промпт по расписанию…"))),
            auto_interval: cx.new(|c| {
                let mut s = InputState::new(w, c).placeholder("60");
                s.set_value("60", w, c);
                s
            }),
            ssh_host: cx.new(|c| InputState::new(w, c).placeholder(tr("user@host or ~/.ssh/config alias"))),
            thread_cmd: cx.new(|c| InputState::new(w, c).placeholder(tr("Команда shell или exec…"))),
            remote_fs_path: cx.new(|c| InputState::new(w, c).placeholder(tr("Путь для fs/*…"))),
            plugin_share_path: cx.new(|c| InputState::new(w, c).placeholder(tr("Путь к плагину…"))),
            wsl_distros: Vec::new(),
            ssh_hosts: Vec::new(),
            remotes_loaded: false,
            update_status: None,
            update_url: None,
            confirm_fs_remove_path: None,
            confirm_reset_credit: false,
            reset_credit_key: None,
            automations: automations::Store::load(),
        }
    }
}

fn pill_id(
    id: impl Into<ElementId>,
    t: &str,
    primary: bool,
    c: Colors,
    cx: &mut Cx,
    f: impl Fn(&mut Desktop, &mut Win, &mut Cx) + 'static,
) -> Tile {
    let (bg, fg) = if primary {
        (c.fg, c.bg)
    } else {
        (c.badge, c.fg)
    };
    tile(id, cx, f)
        .rounded_full()
        .justify_center()
        .px(px(14.))
        .h(px(32.))
        .flex_shrink_0()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .bg(rgb(bg))
        .text_color(rgb(fg))
        .hover(|s| s.opacity(0.85))
        .child(t.to_owned())
}

fn input_box(entity: &Entity<InputState>, label_text: &'static str, c: Colors) -> Div {
    row()
        .flex_1()
        .min_w(px(120.))
        .h(px(34.))
        .px(px(10.))
        .rounded(px(9.))
        .border_1()
        .border_color(rgb(c.border))
        .bg(rgb(c.bg))
        .child(
            div().min_w_0().flex_1().child(
                Input::new(entity)
                    .appearance(false)
                    .bordered(false)
                    .text_size(px(13.5))
                    .aria_label(tr(label_text)),
            ),
        )
}

impl Desktop {
    pub(super) fn refresh_remote_targets(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.parity_ui.remotes_loaded {
            return;
        }
        self.parity_ui.remotes_loaded = true;
        let work = cx.background_executor().spawn(async move {
            (
                transport::remote::list_wsl_distros(),
                transport::remote::list_ssh_hosts(),
            )
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let (wsl, ssh) = work.await;
            let _ = weak.update_in(ctx, |t, _, cx| {
                t.parity_ui.wsl_distros = wsl;
                t.parity_ui.ssh_hosts = ssh;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn switch_remote_target(&mut self, spec: String, w: &mut Win, cx: &mut Cx) {
        transport::set_remote_target(spec);
        self.dismiss(w, cx);
        self.reconnect(w, cx);
    }

    pub(super) fn check_rcodex_updates(&mut self, w: &mut Win, cx: &mut Cx) {
        self.parity_ui.update_status = Some(tr("Проверка обновлений…").into());
        cx.notify();
        let work = cx
            .background_executor()
            .spawn(async move { updater::check_latest_release() });
        cx.spawn_in(w, async move |weak, ctx| {
            let res = work.await;
            let _ = weak.update_in(ctx, |t, _, cx| {
                match res {
                    Ok(info) if info.has_update => {
                        t.parity_ui.update_status = Some(format!(
                            "{}: {} ({} v{})",
                            tr("Доступна новая версия"),
                            info.latest,
                            tr("текущая"),
                            info.current
                        ));
                        t.parity_ui.update_url = Some(info.url);
                    }
                    Ok(info) => {
                        t.parity_ui.update_status =
                            Some(format!("{} (v{}).", tr("У вас последняя версия"), info.current));
                        t.parity_ui.update_url = Some(info.url);
                    }
                    Err(e) => {
                        t.parity_ui.update_status = Some(e.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn export_diagnostics(&mut self, w: &mut Win, cx: &mut Cx) {
        let summary = format!(
            "ready={} signed_in={} profile={} remote={} proxy={} provider={}",
            self.session.ready,
            self.session.signed_in,
            self.session.profile().name(),
            transport::current_remote_target().label(),
            self.session.proxy_connected(),
            self.session.proxy_provider,
        );
        let work = cx
            .background_executor()
            .spawn(async move { updater::export_diagnostic_bundle(&summary) });
        cx.spawn_in(w, async move |weak, ctx| {
            let res = work.await;
            let _ = weak.update_in(ctx, |t, _, cx| {
                match res {
                    Ok(path) => {
                        t.session.parity_save_feedback(
                            path.to_string_lossy().into_owned(),
                            "manual diagnostic export".into(),
                        );
                        t.notify_success(format!("{}: {}", tr("Сохранено"), path.display()), cx);
                    }
                    Err(e) => t.session.banner = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn tick_automations(&mut self, cx: &mut Cx) {
        if !self.session.ready {
            return;
        }
        let now = chrono::Utc::now().timestamp();
        let due = self.parity_ui.automations.take_due(now);
        if due.is_empty() {
            return;
        }
        let _ = self.parity_ui.automations.save();
        for task in due {
            self.session.new_chat(task.cwd);
            self.session.chat_mut().draft.text = task.prompt;
            self.session.submit();
        }
        cx.notify();
    }

    pub(super) fn run_automation_now(&mut self, id: &str, w: &mut Win, cx: &mut Cx) {
        let found = self
            .parity_ui
            .automations
            .automations
            .iter()
            .find(|a| a.id == id)
            .cloned();
        if let Some(task) = found {
            self.dismiss(w, cx);
            self.session.new_chat(task.cwd);
            self.session.chat_mut().draft.text = task.prompt;
            self.session.submit();
            cx.notify();
        }
    }

    pub(super) fn open_preview_url(&mut self, url: &str, w: &mut Win, cx: &mut Cx) {
        if self.modal.is_some() {
            self.dismiss(w, cx);
        }
        self.prefer_full_view(Panel::Browser);
        self.motion.drawer_open = false;
        self.menu = None;
        self.panel = Some(Panel::Browser);
        if self.browser.current().is_none_or(|t| !t.url.is_empty()) {
            self.browser.add();
        }
        self.browser.navigate(url);
        self.sync_workspace_tabs();
        self.reveal_tab(w, cx);
        w.focus(&self.focus, cx);
        self.sync_url(w, cx);
        cx.notify();
    }

    pub(super) fn preview_local_file_in_browser(
        &mut self,
        path: &Path,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        match crate::workspace::artifact_preview::register_file(path) {
            Ok(url) => self.open_preview_url(&url, w, cx),
            Err(e) => self.session.banner = Some(format!("{} {e}", tr("Cannot preview file:"))),
        }
    }

    pub(super) fn preview_office_file_in_browser(
        &mut self,
        path: PathBuf,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        self.notify_success(tr("Подготовка предпросмотра Office…"), cx);
        let work = cx
            .background_executor()
            .spawn(async move { crate::workspace::artifact_preview::register_office_preview(&path) });
        cx.spawn_in(w, async move |weak, ctx| {
            let res = work.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                match res {
                    Ok(url) => t.open_preview_url(&url, w, cx),
                    Err(e) => t.session.banner = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn drain_browser_actions(&mut self, w: &mut Win, cx: &mut Cx) {
        self.session.parity.open_browser_tabs = self
            .browser
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| (i, t.label(), t.url.clone()))
            .collect();
        if self.session.parity.pending_browser_actions.is_empty() {
            return;
        }
        let actions: Vec<_> = self.session.parity.pending_browser_actions.drain(..).collect();
        for act in actions {
            match act {
                crate::session::parity::BrowserAction::OpenUrl(url) => {
                    self.open_preview_url(&url, w, cx);
                }
                crate::session::parity::BrowserAction::Navigate(url) => {
                    self.prefer_full_view(Panel::Browser);
                    self.panel = Some(Panel::Browser);
                    if self.browser.tabs.is_empty() {
                        self.browser.add();
                    }
                    self.browser.navigate(&url);
                    self.sync_url(w, cx);
                }
                crate::session::parity::BrowserAction::SelectTab(idx) => {
                    if idx < self.browser.tabs.len() {
                        self.prefer_full_view(Panel::Browser);
                        self.panel = Some(Panel::Browser);
                        self.browser.select(idx);
                        self.sync_workspace_tabs();
                        self.sync_url(w, cx);
                    }
                }
                crate::session::parity::BrowserAction::ReadPage => {
                    if let Some(page) = self.browser.view() {
                        page.read_text();
                    }
                }
            }
        }
        cx.notify();
    }

    pub(super) fn compile_latex_file(&mut self, path: PathBuf, w: &mut Win, cx: &mut Cx) {
        self.notify_success(tr("Компиляция LaTeX…"), cx);
        let work = cx.background_executor().spawn(async move {
            let parent = path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."));
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("output");
            let pdf_path = parent.join(format!("{stem}.pdf"));

            let try_cmd = |bin: &str, args: &[&str]| -> bool {
                transport::hidden(bin)
                    .current_dir(&parent)
                    .args(args)
                    .status()
                    .is_ok_and(|s| s.success())
            };

            let path_str = path.to_string_lossy().into_owned();
            let ok = try_cmd("tectonic.exe", &[&path_str])
                || try_cmd("pdflatex.exe", &["-interaction=nonstopmode", &path_str]);
            if ok && pdf_path.is_file() {
                Ok(pdf_path)
            } else {
                anyhow::bail!("{}", tr("Не найден tectonic / pdflatex или ошибка сборки LaTeX."))
            }
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let res = work.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                match res {
                    Ok(pdf) => {
                        t.notify_success(format!("{}: {}", tr("Собран PDF"), pdf.display()), cx);
                        t.preview_local_file_in_browser(&pdf, w, cx);
                    }
                    Err(e) => t.session.banner = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn parity_account_section(&self, c: Colors, cx: &mut Cx) -> Div {
        let mut out = col().w_full().gap(px(0.));
        out = out.child(category(tr("Безопасность и корпоративные функции"), c));
        if let Some(status) = self.session.parity.status_for("account")
            && !status.is_empty()
        {
            out = out.child(record(tr("Последний ответ сервера"), status.to_owned(), c));
        }
        out = out.child(
            record(
                tr("Настройки безопасности"),
                tr("Проверить состояние account/securitySetup/read."),
                c,
            )
            .child(pill(
                "account-security-check",
                tr("Проверить"),
                false,
                c,
                cx,
                |t, _, cx| {
                    t.session.parity_account_security_setup_read();
                    cx.notify();
                },
            )),
        );
        out = out.child(
            record(
                tr("Сообщения рабочего пространства"),
                tr("Запросить уведомления организации (account/workspaceMessages/read)."),
                c,
            )
            .child(pill(
                "account-workspace-msgs",
                tr("Обновить"),
                false,
                c,
                cx,
                |t, _, cx| {
                    t.session.parity_account_workspace_messages_read();
                    cx.notify();
                },
            )),
        );
        for (i, msg) in self.session.parity.workspace_messages.iter().take(10).enumerate() {
            let msg_id = msg.id.clone();
            let scope_id = msg.scope_id.clone();
            let title = if msg.kind.is_empty() {
                msg.id.clone()
            } else {
                format!("{} · {}", msg.kind, msg.id)
            };
            let mut row_el = record(title, msg.body.clone(), c);
            if !scope_id.is_empty() {
                row_el = row_el.child(pill_id(
                    ("ws-msg-dismiss", i),
                    tr("Скрыть"),
                    false,
                    c,
                    cx,
                    move |t, _, cx| {
                        t.session
                            .parity_account_dismiss_org_message(msg_id.clone(), scope_id.clone());
                        cx.notify();
                    },
                ));
            }
            out = out.child(row_el);
        }
        out = out.child(
            record(
                tr("Запрос кредитов"),
                tr("Отправить напоминание администратору о пополнении кредитов."),
                c,
            )
            .child(pill(
                "account-credits-nudge",
                tr("Отправить"),
                false,
                c,
                cx,
                |t, _, cx| {
                    t.session.parity_account_send_credits_nudge("credits".into());
                    cx.notify();
                },
            )),
        );
        let mut reset_row = record(
            tr("Сброс лимита"),
            tr("Повторно использует доступный кредит сброса лимита."),
            c,
        );
        if self.parity_ui.confirm_reset_credit {
            reset_row = reset_row
                .child(
                    pill(
                        "account-reset-credit-confirm",
                        tr("Подтвердить"),
                        true,
                        c,
                        cx,
                        |t, _, cx| {
                            static RESET_SEQ: std::sync::atomic::AtomicU64 =
                                std::sync::atomic::AtomicU64::new(1);
                            let key = t.parity_ui.reset_credit_key.take().unwrap_or_else(|| {
                                let ns = std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .map(|d| d.as_nanos())
                                    .unwrap_or(0);
                                let seq = RESET_SEQ
                                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                format!("rcodex-reset-{ns}-{seq}")
                            });
                            t.parity_ui.confirm_reset_credit = false;
                            t.session.parity_account_consume_reset_credit(key, None);
                            cx.notify();
                        },
                    ),
                )
                .child(
                    pill(
                        "account-reset-credit-cancel",
                        tr("Отмена"),
                        false,
                        c,
                        cx,
                        |t, _, cx| {
                            t.parity_ui.confirm_reset_credit = false;
                            t.parity_ui.reset_credit_key = None;
                            cx.notify();
                        },
                    )
                    .ml(px(6.)),
                );
        } else {
            reset_row = reset_row.child(pill(
                "account-reset-credit",
                tr("Сбросить лимит"),
                false,
                c,
                cx,
                |t, _, cx| {
                    static RESET_KEY_SEQ: std::sync::atomic::AtomicU64 =
                        std::sync::atomic::AtomicU64::new(1);
                    let ns = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or(0);
                    let seq = RESET_KEY_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    t.parity_ui.reset_credit_key = Some(format!("rcodex-reset-{ns}-{seq}"));
                    t.parity_ui.confirm_reset_credit = true;
                    t.session.set_parity_status(
                        "account",
                        tr("Потратить доступный кредит сброса лимита?").to_owned(),
                    );
                    cx.notify();
                },
            ));
        }
        out = out.child(reset_row);
        let oauth_detail = if self.session.parity.gateway_oauth_status.is_empty() {
            tr("Статус account/gatewayOAuth не запрашивался.").to_owned()
        } else {
            self.session.parity.gateway_oauth_status.to_owned()
        };
        out = out.child(
            record("Gateway OAuth", oauth_detail, c)
                .child(pill(
                    "gw-oauth-read",
                    tr("Статус"),
                    false,
                    c,
                    cx,
                    |t, _, cx| {
                        t.session.parity_gateway_oauth_read(None);
                        cx.notify();
                    },
                ))
                .child(
                    pill(
                        "gw-oauth-login",
                        tr("Войти"),
                        true,
                        c,
                        cx,
                        |t, _, cx| {
                            t.session.parity_gateway_oauth_login(None);
                            cx.notify();
                        },
                    )
                    .ml(px(6.)),
                )
                .child(
                    pill(
                        "gw-oauth-cancel",
                        tr("Отмена"),
                        false,
                        c,
                        cx,
                        |t, _, cx| {
                            t.session.parity_gateway_oauth_cancel();
                            cx.notify();
                        },
                    )
                    .ml(px(6.)),
                ),
        );
        out
    }

    pub(super) fn parity_connections_page(&self, c: Colors, cx: &mut Cx) -> Div {
        let mut out = col().w_full().flex_shrink_0().gap(px(4.));
        if let Some(status) = self.session.parity.status_for("connections") {
            out = out.child(record(tr("Статус"), status.to_owned(), c));
        }
        let current = transport::current_remote_target();
        out = out.child(category(tr("Среда выполнения app-server"), c));
        out = out.child(
            record(
                tr("Текущее подключение"),
                current.label(),
                c,
            )
            .child(pill("remote-local", tr("Local"), current == RemoteTarget::Local, c, cx, |t, w, cx| {
                t.switch_remote_target(String::new(), w, cx)
            }))
            .child(
                pill("remote-scan", tr("Найти WSL/SSH"), false, c, cx, |t, w, cx| {
                    t.parity_ui.remotes_loaded = false;
                    t.refresh_remote_targets(w, cx);
                })
                .ml(px(6.)),
            ),
        );

        let proxy_desc = if self.session.proxy_connected() {
            let prov = if self.session.proxy_provider.is_empty() {
                "auto"
            } else {
                self.session.proxy_provider.as_str()
            };
            format!("{} ({prov})", tr("Подключён"))
        } else {
            tr("Выключен (универсальный провайдер из config.toml / RCODEX_PROXY_URL)").to_owned()
        };
        out = out.child(record(tr("Прокси"), proxy_desc, c));

        if !self.parity_ui.wsl_distros.is_empty() {
            out = out.child(category("WSL", c));
            for (i, d) in self.parity_ui.wsl_distros.iter().enumerate() {
                let spec = format!("wsl:{d}");
                let active = current == RemoteTarget::Wsl(d.clone());
                out = out.child(
                    record(d.clone(), "wsl.exe -d … codex app-server", c).child(pill_id(
                        ("wsl-conn", i),
                        if active { tr("Активно") } else { tr("Подключить") },
                        active,
                        c,
                        cx,
                        move |t, w, cx| t.switch_remote_target(spec.clone(), w, cx),
                    )),
                );
            }
        }

        out = out.child(category("SSH", c));
        out = out.child(
            row()
                .w_full()
                .flex_shrink_0()
                .gap(px(8.))
                .py(px(6.))
                .child(input_box(&self.parity_ui.ssh_host, "SSH host", c))
                .child(pill(
                    "ssh-connect",
                    tr("Подключить SSH"),
                    false,
                    c,
                    cx,
                    |t, w, cx| {
                        let host = t.parity_ui.ssh_host.read(cx).value().trim().to_owned();
                        if !host.is_empty() {
                            t.switch_remote_target(format!("ssh:{host}"), w, cx);
                        }
                    },
                )),
        );
        for (i, h) in self.parity_ui.ssh_hosts.iter().enumerate() {
            let spec = format!("ssh:{h}");
            let active = current == RemoteTarget::Ssh(h.clone());
            out = out.child(
                record(h.clone(), "ssh … codex app-server", c).child(pill_id(
                    ("ssh-known", i),
                    if active { tr("Активно") } else { tr("Подключить") },
                    active,
                    c,
                    cx,
                    move |t, w, cx| t.switch_remote_target(spec.clone(), w, cx),
                )),
            );
        }

        out = out.child(category(tr("Сессии и вложения app-server"), c));
        let loaded_detail = if self.session.parity.loaded_threads.is_empty() {
            tr("Нажмите «Обновить», чтобы запросить активные сессии в памяти.").to_owned()
        } else {
            let preview: Vec<&str> = self
                .session
                .parity
                .loaded_threads
                .iter()
                .take(3)
                .map(String::as_str)
                .collect();
            format!(
                "{}: {}",
                self.session.parity.loaded_threads.len(),
                preview.join(", ")
            )
        };
        out = out.child(
            record(tr("Загруженные сессии"), loaded_detail, c).child(pill(
                "loaded-threads-refresh",
                tr("Обновить"),
                false,
                c,
                cx,
                |t, _, cx| {
                    t.session.parity_list_loaded_threads();
                    cx.notify();
                },
            )),
        );
        let active_tid = self.session.active.clone();
        let active_tid_items = active_tid.clone();
        let active_tid_sh = active_tid.clone();
        let active_tid_inj = active_tid.clone();
        out = out.child(
            record(
                tr("Вложения текущего чата"),
                tr("Запросить постоянные вложения через thread/attachment/list."),
                c,
            )
            .child(pill(
                "thread-attachments-refresh",
                tr("Проверить"),
                false,
                c,
                cx,
                move |t, _, cx| {
                    if !active_tid.is_empty() {
                        t.session.parity_list_attachments(active_tid.clone());
                    } else {
                        t.session.parity_list_attachment_owners();
                    }
                    cx.notify();
                },
            )),
        );
        let mut cmd_row = row()
            .w_full()
            .flex_wrap()
            .flex_shrink_0()
            .gap(px(8.))
            .py(px(6.))
            .child(input_box(&self.parity_ui.thread_cmd, tr("Команда shell или exec"), c))
            .child(pill(
                "thread-items-list",
                tr("Элементы"),
                false,
                c,
                cx,
                move |t, _, cx| {
                    if !active_tid_items.is_empty() {
                        t.session.parity_list_thread_items(active_tid_items.clone(), None);
                        cx.notify();
                    }
                },
            ))
            .child(pill(
                "thread-shell-run",
                tr("В чате"),
                false,
                c,
                cx,
                move |t, _, cx| {
                    let cmd = t.parity_ui.thread_cmd.read(cx).value().trim().to_owned();
                    if !active_tid_sh.is_empty() && !cmd.is_empty() {
                        t.session
                            .parity_thread_shell_command(active_tid_sh.clone(), cmd);
                        cx.notify();
                    }
                },
            ))
            .child(pill(
                "thread-inject-item",
                tr("В историю"),
                false,
                c,
                cx,
                move |t, _, cx| {
                    let text = t.parity_ui.thread_cmd.read(cx).value().trim().to_owned();
                    if !active_tid_inj.is_empty() && !text.is_empty() {
                        t.session.parity_inject_items(
                            active_tid_inj.clone(),
                            vec![serde_json::json!({
                                "type": "message",
                                "role": "user",
                                "content": [{ "type": "input_text", "text": text }]
                            })],
                        );
                        cx.notify();
                    }
                },
            ))
            .child(pill("cmd-exec-run", "Exec", false, c, cx, |t, _, cx| {
                let cmd = t.parity_ui.thread_cmd.read(cx).value().trim().to_owned();
                if !cmd.is_empty() {
                    let argv = match transport::current_remote_target() {
                        RemoteTarget::Local => vec!["cmd".into(), "/C".into(), cmd],
                        RemoteTarget::Wsl(_) | RemoteTarget::Ssh(_) => {
                            vec!["sh".into(), "-lc".into(), cmd]
                        }
                    };
                    t.session.parity_command_exec(argv, None);
                    cx.notify();
                }
            }));
        if let Some(pid) = self.session.parity.last_command_process_id.clone() {
            let pid_in = pid.clone();
            let pid_rs = pid.clone();
            cmd_row = cmd_row
                .child(pill("cmd-exec-write", tr("Ввод"), false, c, cx, move |t, _, cx| {
                    use base64::Engine;
                    let text = t.parity_ui.thread_cmd.read(cx).value().to_string();
                    if !text.is_empty() {
                        let line = format!("{text}\n");
                        let b64 = base64::engine::general_purpose::STANDARD.encode(line.as_bytes());
                        t.session.parity_command_write(pid_in.clone(), b64);
                        cx.notify();
                    }
                }))
                .child(pill("cmd-exec-resize", "120×40", false, c, cx, move |t, _, cx| {
                    t.session.parity_command_resize(pid_rs.clone(), 40, 120);
                    cx.notify();
                }))
                .child(pill("cmd-exec-stop", tr("Остановить"), false, c, cx, move |t, _, cx| {
                    t.session.parity_command_terminate(pid.clone());
                    t.session.parity.last_command_process_id = None;
                    cx.notify();
                }));
        }
        out = out.child(cmd_row);
        let mut fs_row = row()
            .w_full()
            .flex_wrap()
            .flex_shrink_0()
            .gap(px(8.))
            .py(px(6.))
            .child(input_box(&self.parity_ui.remote_fs_path, tr("Путь для fs/*"), c))
                .child(pill("fs-read-dir", tr("Список"), false, c, cx, |t, _, cx| {
                    let path = t.parity_ui.remote_fs_path.read(cx).value().trim().to_owned();
                    if !path.is_empty() {
                        t.session.parity_fs_read_dir(path);
                        cx.notify();
                    }
                }))
                .child(pill("fs-stat", tr("Инфо"), false, c, cx, |t, _, cx| {
                    let path = t.parity_ui.remote_fs_path.read(cx).value().trim().to_owned();
                    if !path.is_empty() {
                        t.session.parity_fs_metadata(path);
                        cx.notify();
                    }
                }))
                .child(pill("fs-mkdir", tr("Папка"), false, c, cx, |t, _, cx| {
                    let path = t.parity_ui.remote_fs_path.read(cx).value().trim().to_owned();
                    if !path.is_empty() {
                        t.session.parity_fs_mkdir(path);
                        cx.notify();
                    }
                }))
                .child(pill("fs-read-file", tr("Прочесть"), false, c, cx, |t, _, cx| {
                    let path = t.parity_ui.remote_fs_path.read(cx).value().trim().to_owned();
                    if !path.is_empty() {
                        t.session.parity_fs_read_file(path);
                        cx.notify();
                    }
                }))
                .child(pill("fs-watch", tr("Следить"), false, c, cx, |t, _, cx| {
                    let path = t.parity_ui.remote_fs_path.read(cx).value().trim().to_owned();
                    if !path.is_empty() {
                        t.session.parity_fs_watch(path);
                        cx.notify();
                    }
                }));
        if let Some(wid) = self.session.parity.last_fs_watch_id.clone() {
            fs_row = fs_row.child(pill("fs-unwatch", tr("Не следить"), false, c, cx, move |t, _, cx| {
                t.session.parity_fs_unwatch(wid.clone());
                cx.notify();
            }));
        }
        let pending_rm = self.parity_ui.confirm_fs_remove_path.clone();
        let current_rm = self.parity_ui.remote_fs_path.read(cx).value().trim().to_owned();
        if !current_rm.is_empty() && pending_rm.as_deref() == Some(current_rm.as_str()) {
            let rm_target = current_rm;
            fs_row = fs_row
                .child(pill("fs-remove-confirm", tr("Точно?"), true, c, cx, move |t, _, cx| {
                    t.parity_ui.confirm_fs_remove_path = None;
                    t.session.parity_fs_remove(rm_target.clone());
                    cx.notify();
                }))
                .child(pill("fs-remove-cancel", tr("Отмена"), false, c, cx, |t, _, cx| {
                    t.parity_ui.confirm_fs_remove_path = None;
                    cx.notify();
                }));
        } else {
            fs_row = fs_row.child(pill("fs-remove", tr("Удалить"), false, c, cx, |t, _, cx| {
                let path = t.parity_ui.remote_fs_path.read(cx).value().trim().to_owned();
                if !path.is_empty() {
                    t.parity_ui.confirm_fs_remove_path = Some(path);
                    cx.notify();
                }
            }));
        }
        out = out.child(fs_row);

        out = out.child(category(tr("Обновления и диагностика"), c));
        let upd_detail = self
            .parity_ui
            .update_status
            .clone()
            .unwrap_or_else(|| format!("v{} · GitHub Releases (zerkavich/RCodex)", env!("CARGO_PKG_VERSION")));
        let mut upd_row = record(tr("Обновление RCodex"), upd_detail, c).child(pill(
            "check-updates",
            tr("Проверить"),
            false,
            c,
            cx,
            Self::check_rcodex_updates,
        ));
        if let Some(url) = self.parity_ui.update_url.clone() {
            upd_row = upd_row.child(
                pill("open-release", tr("Открыть"), false, c, cx, move |t, w, cx| {
                    t.dismiss(w, cx);
                    t.open_url(&url, w, cx);
                })
                .ml(px(6.)),
            );
        }
        out = out.child(upd_row);
        out = out.child(
            record(
                tr("Диагностический отчёт"),
                tr("Сохранить сводку состояния и last-error.txt + вызвать feedback/save."),
                c,
            )
            .child(pill(
                "export-diag",
                tr("Экспорт"),
                false,
                c,
                cx,
                Self::export_diagnostics,
            ))
            .child(
                pill(
                    "upload-feedback",
                    tr("Загрузить"),
                    false,
                    c,
                    cx,
                    |t, _, cx| {
                        t.session.parity_upload_feedback(
                            "rcodex-feedback".into(),
                            "Uploaded from RCodex Settings".into(),
                        );
                        cx.notify();
                    },
                )
                .ml(px(6.)),
            ),
        );
        let last = self.session.parity.status_for("connections");
        if !self.session.parity.gateway_oauth_status.is_empty()
            && last != Some(self.session.parity.gateway_oauth_status.as_str())
        {
            out = out.child(record(
                "Gateway OAuth",
                self.session.parity.gateway_oauth_status.to_owned(),
                c,
            ));
        }
        if !self.session.parity.remote_control_status.is_empty()
            && last != Some(self.session.parity.remote_control_status.as_str())
        {
            out = out.child(record(
                "Remote Control",
                self.session.parity.remote_control_status.to_owned(),
                c,
            ));
        }
        out
    }

    pub(super) fn parity_automations_page(&self, c: Colors, cx: &mut Cx) -> Div {
        let mut out = col().w_full().flex_shrink_0().gap(px(4.));
        out = out.child(category(tr("Новая задача по расписанию"), c));
        out = out.child(
            row()
                .w_full()
                .flex_shrink_0()
                .gap(px(8.))
                .py(px(6.))
                .child(input_box(&self.parity_ui.auto_name, "Name", c))
                .child(
                    row()
                        .w(px(110.))
                        .h(px(34.))
                        .px(px(10.))
                        .gap(px(4.))
                        .flex_shrink_0()
                        .rounded(px(9.))
                        .border_1()
                        .border_color(rgb(c.border))
                        .bg(rgb(c.bg))
                        .child(
                            Input::new(&self.parity_ui.auto_interval)
                                .appearance(false)
                                .bordered(false)
                                .aria_label(tr("Interval minutes")),
                        )
                        .child(
                            label(if crate::i18n::current() == crate::i18n::UiLanguage::Ru {
                                "мин"
                            } else {
                                "min"
                            })
                                .text_size(px(11.5))
                                .text_color(rgb(c.muted))
                                .flex_shrink_0(),
                        ),
                ),
        );
        out = out.child(
            row()
                .w_full()
                .flex_shrink_0()
                .gap(px(8.))
                .py(px(6.))
                .child(input_box(&self.parity_ui.auto_prompt, "Prompt", c))
                .child(pill(
                    "auto-add",
                    tr("Добавить"),
                    true,
                    c,
                    cx,
                    |t, w, cx| {
                        let name = t.parity_ui.auto_name.read(cx).value().trim().to_owned();
                        let prompt = t.parity_ui.auto_prompt.read(cx).value().trim().to_owned();
                        let mins = t
                            .parity_ui
                            .auto_interval
                            .read(cx)
                            .value()
                            .trim()
                            .parse::<u64>()
                            .unwrap_or(60)
                            .max(1);
                        if !name.is_empty() && !prompt.is_empty() {
                            let cwd = t.cwd();
                            t.parity_ui.automations.upsert(&name, &prompt, &cwd, mins);
                            let _ = t.parity_ui.automations.save();
                            t.parity_ui.auto_name.update(cx, |s, c| s.set_value("", w, c));
                            t.parity_ui.auto_prompt.update(cx, |s, c| s.set_value("", w, c));
                            cx.notify();
                        }
                    },
                )),
        );

        out = out.child(category(tr("Активные автоматизации"), c));
        if self.parity_ui.automations.automations.is_empty() {
            out = out.child(record(tr("Нет задач"), tr("Создай задачу выше — RCodex выполнит её автоматически, пока открыт."), c));
        }
        for (i, a) in self.parity_ui.automations.automations.iter().enumerate() {
            let id_toggle = a.id.clone();
            let id_run = a.id.clone();
            let id_del = a.id.clone();
            let detail = format!("{} {} {} · {}", tr("Каждые"), a.interval_minutes, tr("мин"), a.prompt);
            out = out.child(
                record(a.name.clone(), detail, c)
                    .child(pill_id(
                        ("auto-run", i),
                        tr("Запустить"),
                        false,
                        c,
                        cx,
                        move |t, w, cx| t.run_automation_now(&id_run, w, cx),
                    ))
                    .child(
                        pill_id(
                            ("auto-toggle", i),
                            if a.enabled { tr("Пауза") } else { tr("Вкл") },
                            a.enabled,
                            c,
                            cx,
                            move |t, _, cx| {
                                t.parity_ui.automations.toggle(&id_toggle);
                                let _ = t.parity_ui.automations.save();
                                cx.notify();
                            },
                        )
                        .ml(px(6.)),
                    )
                    .child(
                        pill_id(
                            ("auto-del", i),
                            tr("Удалить"),
                            false,
                            c,
                            cx,
                            move |t, _, cx| {
                                t.parity_ui.automations.remove(&id_del);
                                let _ = t.parity_ui.automations.save();
                                cx.notify();
                            },
                        )
                        .ml(px(6.)),
                    ),
            );
        }

        let unread = self.parity_ui.automations.unread_count();
        out = out.child(
            row()
                .w_full()
                .items_center()
                .child(category(&format!("Inbox ({unread})"), c))
                .child(space())
                .when(unread > 0, |s| {
                    s.child(pill("inbox-read", tr("Прочитать всё"), false, c, cx, |t, _, cx| {
                        t.parity_ui.automations.mark_all_read();
                        let _ = t.parity_ui.automations.save();
                        cx.notify();
                    }))
                }),
        );
        if self.parity_ui.automations.inbox.is_empty() {
            out = out.child(record(tr("Нет сообщений"), tr("Результаты запущенных задач появятся здесь."), c));
        }
        for item in self.parity_ui.automations.inbox.iter().take(12) {
            out = out.child(record(
                if item.read { item.title.clone() } else { format!("• {}", item.title) },
                item.body.clone(),
                c,
            ));
        }
        out
    }

    pub(super) fn parity_plugins_section(&self, c: Colors, cx: &mut Cx) -> Div {
        let mut out = col().w_full().flex_shrink_0().gap(px(4.));
        if let Some(status) = self.session.parity.status_for("plugins") {
            out = out.child(record(tr("Статус"), status.to_owned(), c));
        }
        out = out.child(category(tr("Маркетплейсы"), c));
        out = out.child(
            row()
                .w_full()
                .flex_shrink_0()
                .gap(px(8.))
                .py(px(6.))
                .child(input_box(&self.parity_ui.marketplace_src, "Marketplace", c))
                .child(pill("mp-add", tr("Добавить"), true, c, cx, |t, w, cx| {
                    let src = t.parity_ui.marketplace_src.read(cx).value().trim().to_owned();
                    t.session.parity_add_marketplace(src);
                    t.parity_ui.marketplace_src.update(cx, |s, c| s.set_value("", w, c));
                    cx.notify();
                })),
        );
        out = out.child(
            row()
                .w_full()
                .flex_shrink_0()
                .gap(px(8.))
                .pb(px(6.))
                .child(pill("mp-refresh", tr("Обновить"), false, c, cx, |t, _, cx| {
                    t.session.parity_list_plugins(true);
                    cx.notify();
                }))
                .child(pill("mp-upgrade", tr("Обновить все"), false, c, cx, |t, _, cx| {
                    t.session.parity_upgrade_marketplaces();
                    cx.notify();
                }))
                .child(pill("mp-reconcile", tr("Сверить"), false, c, cx, |t, _, cx| {
                    t.session.parity_reconcile_plugins();
                    cx.notify();
                })),
        );
        for err in self.session.parity.marketplace_errors.iter().take(10) {
            out = out.child(
                record(tr("Ошибка маркетплейса"), err.clone(), c).text_color(rgb(c.bad)),
            );
        }
        if self.session.parity.marketplaces.is_empty() {
            let msg = if !self.session.ready {
                tr("Подключение к codex app-server…")
            } else if self.session.parity.loading || !self.session.parity.plugins_loaded {
                tr("Загрузка маркетплейсов…")
            } else {
                tr("Маркетплейсы не найдены. Добавьте owner/repo или локальный путь, либо нажмите «Обновить».")
            };
            out = out.child(record(tr("Список маркетплейсов пуст"), msg, c));
        } else {
            for (i, mp) in self.session.parity.marketplaces.iter().enumerate() {
                let mp_name = mp.name.clone();
                let title = if mp.display_name.is_empty() {
                    mp.name.clone()
                } else {
                    mp.display_name.clone()
                };
                let loc = if mp.path.is_empty() {
                    "Remote".to_owned()
                } else {
                    mp.path.clone()
                };
                let detail = format!("{} · {} {} · {}", mp.name, mp.plugin_count, tr("плагинов"), loc);
                out = out.child(record(title, detail, c).child(pill_id(
                    ("mp-rm", i),
                    tr("Удалить"),
                    false,
                    c,
                    cx,
                    move |t, _, cx| {
                        t.session.parity_remove_marketplace(mp_name.clone());
                        cx.notify();
                    },
                )));
            }
        }

        out = out.child(category(tr("Каталог плагинов"), c));
        if self.session.parity.catalog_plugins.is_empty() {
            let msg = if !self.session.ready {
                tr("Подключение к codex app-server…")
            } else if self.session.parity.loading || !self.session.parity.plugins_loaded {
                tr("Загрузка каталога плагинов…")
            } else {
                tr("В подключённых маркетплейсах нет доступных плагинов.")
            };
            out = out.child(record(tr("Каталог пуст"), msg, c));
        }
        for (i, p) in self.session.parity.catalog_plugins.iter().take(60).enumerate() {
            let pname = p.name.clone();
            let mp_path = p.marketplace_path.clone();
            let mp = p.marketplace.clone();
            let pid = p.id.clone();
            let installed = p.installed;
            let title = if p.display_name.is_empty() {
                p.name.clone()
            } else {
                p.display_name.clone()
            };
            let detail = match (installed, p.enabled, p.description.is_empty()) {
                (true, false, true) => tr("Установлен · отключён").to_owned(),
                (true, false, false) => format!("{} · {}", tr("Установлен · отключён"), p.description),
                _ => p.description.clone(),
            };
            out = out.child(
                record(format!("{title} · {}", p.marketplace), detail, c).child(
                    pill_id(
                        ("cat-plug", i),
                        if installed { tr("Удалить") } else { tr("Установить") },
                        !installed,
                        c,
                        cx,
                        move |t, _, cx| {
                            if installed {
                                t.session.parity_uninstall_plugin(pid.clone());
                            } else {
                                t.session.parity_install_plugin(pname.clone(), mp_path.clone(), mp.clone());
                            }
                            cx.notify();
                        },
                    ),
                ),
            );
        }

        out = out.child(category(tr("Общие плагины"), c));
        out = out.child(
            record(
                tr("Поделиться плагинами"),
                tr("Запросить список опубликованных/общих плагинов (plugin/share/list)."),
                c,
            )
            .child(pill(
                "plugin-share-list",
                tr("Обновить"),
                false,
                c,
                cx,
                |t, _, cx| {
                    t.session.parity_plugin_share_list();
                    cx.notify();
                },
            )),
        );
        out = out.child(
            row()
                .w_full()
                .flex_shrink_0()
                .gap(px(8.))
                .py(px(6.))
                .child(input_box(
                    &self.parity_ui.plugin_share_path,
                    tr("Путь к плагину"),
                    c,
                ))
                .child(pill(
                    "plugin-share-save",
                    tr("Опубликовать"),
                    false,
                    c,
                    cx,
                    |t, w, cx| {
                        let path = t
                            .parity_ui
                            .plugin_share_path
                            .read(cx)
                            .value()
                            .trim()
                            .to_owned();
                        if !path.is_empty() {
                            t.session.parity_plugin_share_save(path, None, None, None);
                            t.parity_ui
                                .plugin_share_path
                                .update(cx, |s, c| s.set_value("", w, c));
                            cx.notify();
                        }
                    },
                )),
        );
        for (i, sp) in self.session.parity.shared_plugins.iter().take(20).enumerate() {
            let rid_co = sp.remote_id.clone();
            let rid_vis = sp.remote_id.clone();
            let rid_del = sp.remote_id.clone();
            let is_listed = sp.discoverability.eq_ignore_ascii_case("LISTED");
            let next_vis = if is_listed { "PRIVATE" } else { "LISTED" };
            let detail = if sp.local_path.is_empty() {
                format!("{} · {}", sp.remote_id, sp.discoverability)
            } else {
                format!("{} · {}", sp.discoverability, sp.local_path)
            };
            out = out.child(
                record(sp.name.clone(), detail, c)
                    .child(pill_id(
                        ("plugin-share-co", i),
                        tr("Подключить"),
                        false,
                        c,
                        cx,
                        move |t, _, cx| {
                            t.session.parity_plugin_share_checkout(rid_co.clone());
                            cx.notify();
                        },
                    ))
                    .child(
                        pill_id(
                            ("plugin-share-vis", i),
                            if is_listed {
                                tr("Скрыть")
                            } else {
                                tr("В список")
                            },
                            false,
                            c,
                            cx,
                            move |t, _, cx| {
                                t.session.parity_plugin_share_update_targets(
                                    rid_vis.clone(),
                                    serde_json::json!(next_vis),
                                    serde_json::json!([]),
                                );
                                cx.notify();
                            },
                        )
                        .ml(px(6.)),
                    )
                    .child(
                        pill_id(
                            ("plugin-share-del", i),
                            tr("Удалить"),
                            false,
                            c,
                            cx,
                            move |t, _, cx| {
                                t.session.parity_plugin_share_delete(rid_del.clone());
                                cx.notify();
                            },
                        )
                        .ml(px(6.)),
                    ),
            );
        }

        if !self.session.parity.apps.is_empty() {
            out = out.child(category(tr("Приложения"), c));
            for (i, a) in self.session.parity.apps.iter().take(25).enumerate() {
                let id = a.id.clone();
                out = out.child(
                    record(a.name.clone(), a.description.clone(), c).child(pill_id(
                        ("app-read", i),
                        if a.installed { tr("Подробно") } else { tr("Инфо") },
                        a.installed,
                        c,
                        cx,
                        move |t, _, cx| {
                            t.session.parity_read_apps(vec![id.clone()]);
                            cx.notify();
                        },
                    )),
                );
            }
        }
        out
    }

    pub(super) fn parity_mcp_section(&self, c: Colors, cx: &mut Cx) -> Div {
        let mut out = col().w_full().flex_shrink_0().gap(px(4.));
        out = out.child(category(tr("Добавить MCP-сервер"), c));
        if let Some(status) = self.session.parity.status_for("mcp") {
            out = out.child(record(tr("Статус"), status.to_owned(), c));
        }
        out = out.child(
            row()
                .w_full()
                .flex_shrink_0()
                .gap(px(8.))
                .pt(px(6.))
                .child(input_box(&self.parity_ui.mcp_name, "MCP name", c))
                .child(pill("mcp-add", tr("Добавить"), true, c, cx, |t, w, cx| {
                    let name = t.parity_ui.mcp_name.read(cx).value().trim().to_owned();
                    let target = t.parity_ui.mcp_target.read(cx).value().trim().to_owned();
                    if !name.is_empty() && !target.is_empty() {
                        if target.starts_with("http://") || target.starts_with("https://") {
                            t.session.parity_add_mcp_server(name, String::new(), target);
                        } else {
                            t.session.parity_add_mcp_server(name, target, String::new());
                        }
                        t.parity_ui.mcp_name.update(cx, |s, c| s.set_value("", w, c));
                        t.parity_ui.mcp_target.update(cx, |s, c| s.set_value("", w, c));
                        cx.notify();
                    }
                })),
        );
        out = out.child(
            row()
                .w_full()
                .flex_shrink_0()
                .pb(px(6.))
                .child(input_box(&self.parity_ui.mcp_target, "Command or URL", c)),
        );
        for (i, srv) in self.session.extensions.servers.iter().enumerate() {
            let name_oauth = srv.name.clone();
            let name_on = srv.name.clone();
            let name_del = srv.name.clone();
            let disabled = srv.runtime == "Disabled";
            out = out.child(
                record(srv.name.clone(), format!("{} · {}", srv.runtime, srv.auth), c)
                    .child(pill_id(
                        ("mcp-oauth", i),
                        "OAuth",
                        false,
                        c,
                        cx,
                        move |t, _, cx| {
                            t.session.parity_mcp_oauth_login(name_oauth.clone());
                            cx.notify();
                        },
                    ))
                    .child(
                        pill_id(
                            ("mcp-tog", i),
                            if disabled { tr("Вкл") } else { tr("Выкл") },
                            disabled,
                            c,
                            cx,
                            move |t, _, cx| {
                                t.session.parity_toggle_mcp_server(name_on.clone(), disabled);
                                cx.notify();
                            },
                        )
                        .ml(px(6.)),
                    )
                    .child(
                        pill_id(
                            ("mcp-del", i),
                            tr("Удалить"),
                            false,
                            c,
                            cx,
                            move |t, _, cx| {
                                t.session.parity_remove_mcp_server(name_del.clone());
                                cx.notify();
                            },
                        )
                        .ml(px(6.)),
                    ),
            );
        }
        out = out.child(category(tr("Вызов инструмента / чтение ресурса MCP"), c));
        out = out.child(
            row()
                .w_full()
                .flex_shrink_0()
                .gap(px(8.))
                .pt(px(6.))
                .child(input_box(&self.parity_ui.mcp_name, "Server name", c))
                .child(pill("mcp-call-tool", tr("Вызвать"), true, c, cx, |t, _, cx| {
                    let srv = t.parity_ui.mcp_name.read(cx).value().trim().to_owned();
                    let tool = t.parity_ui.mcp_tool.read(cx).value().trim().to_owned();
                    let args = t.parity_ui.mcp_args.read(cx).value().trim().to_owned();
                    t.session.parity_call_mcp_tool(srv, tool, args);
                    cx.notify();
                }))
                .child(pill("mcp-read-res", tr("Ресурс"), false, c, cx, |t, _, cx| {
                    let srv = t.parity_ui.mcp_name.read(cx).value().trim().to_owned();
                    let uri = t.parity_ui.mcp_tool.read(cx).value().trim().to_owned();
                    t.session.parity_read_mcp_resource(srv, uri);
                    cx.notify();
                })),
        );
        out = out.child(
            row()
                .w_full()
                .flex_shrink_0()
                .gap(px(8.))
                .pb(px(6.))
                .child(input_box(&self.parity_ui.mcp_tool, "Tool or URI", c))
                .child(input_box(&self.parity_ui.mcp_args, "JSON args", c)),
        );
        if let Some(output) = &self.session.parity.mcp_last_output {
            out = out.child(record(tr("Последний ответ MCP"), output.clone(), c));
        }
        out
    }

    pub(super) fn parity_skills_section(&self, c: Colors, cx: &mut Cx) -> Div {
        let mut out = col().w_full().flex_shrink_0().gap(px(4.));
        out = out.child(category(tr("Дополнительные папки навыков"), c));
        if let Some(status) = self.session.parity.status_for("skills") {
            out = out.child(record(tr("Статус"), status.to_owned(), c));
        }
        out = out.child(
            row()
                .w_full()
                .flex_shrink_0()
                .gap(px(8.))
                .py(px(6.))
                .child(input_box(&self.parity_ui.skill_root, "Skill root", c))
                .child(pill("skill-root-add", tr("Добавить"), true, c, cx, |t, w, cx| {
                    let root = t.parity_ui.skill_root.read(cx).value().trim().to_owned();
                    if !root.is_empty() {
                        let mut roots = t.session.parity.extra_skill_roots.clone();
                        if !roots.contains(&root) {
                            roots.push(root);
                        }
                        t.session.parity_set_extra_skill_roots(roots);
                        t.parity_ui.skill_root.update(cx, |s, c| s.set_value("", w, c));
                        cx.notify();
                    }
                })),
        );
        if self.session.parity.extra_skill_roots.is_empty() {
            out = out.child(record(
                tr("Дополнительные папки не добавлены"),
                tr("Стандартные папки (проект, CODEX_HOME/skills, ~/.agents/skills и плагины) подключаются автоматически."),
                c,
            ));
        } else {
            for (i, r) in self.session.parity.extra_skill_roots.iter().enumerate() {
                let rm = r.clone();
                out = out.child(
                    record(r.clone(), "", c).child(pill_id(
                        ("skill-root-rm", i),
                        tr("Убрать"),
                        false,
                        c,
                        cx,
                        move |t, _, cx| {
                            let mut roots = t.session.parity.extra_skill_roots.clone();
                            roots.retain(|x| x != &rm);
                            t.session.parity_set_extra_skill_roots(roots);
                            cx.notify();
                        },
                    )),
                );
            }
        }
        let mut active_roots: Vec<String> = Vec::new();
        for skill in &self.session.extensions.skills {
            let p = Path::new(&skill.path);
            let root = p
                .parent()
                .and_then(Path::parent)
                .or_else(|| p.parent())
                .map(|d| d.to_string_lossy().into_owned());
            if let Some(r) = root
                && !r.is_empty()
                && !active_roots.iter().any(|x| x.eq_ignore_ascii_case(&r))
            {
                active_roots.push(r);
            }
        }
        active_roots.sort();
        if !active_roots.is_empty() {
            out = out.child(category(tr("Подключённые сейчас папки навыков"), c));
            for (i, r) in active_roots.iter().take(8).enumerate() {
                let open_dir = r.clone();
                out = out.child(record(r.clone(), "", c).child(pill_id(
                    ("skill-root-open", i),
                    tr("Открыть"),
                    false,
                    c,
                    cx,
                    move |_, _, cx| cx.open_with_system(Path::new(&open_dir)),
                )));
            }
        }
        out
    }

    pub(super) fn parity_agent_section(&self, c: Colors, cx: &mut Cx) -> Div {
        let mut out = col().w_full().flex_shrink_0().gap(px(4.));
        if let Some(status) = self.session.parity.status_for("agent") {
            out = out.child(record(tr("Статус"), status.to_owned(), c));
        }

        // Windows Sandbox
        out = out.child(category("Windows Sandbox", c));
        if let Some((tid, event)) = self.session.guardian_pending.clone() {
            out = out.child(
                record(
                    tr("Заблокированное действие Guardian"),
                    tr("Разрешить выполнение действия в последнем предупреждении."),
                    c,
                )
                .child(pill("guardian-approve", tr("Одобрить"), true, c, cx, move |t, _, cx| {
                    t.session.approve_guardian_denied(tid.clone(), event.clone());
                    cx.notify();
                })),
            );
        }
        let sb_detail = if self.session.parity.sandbox_detail.is_empty() {
            tr("Проверка готовности песочницы Codex.").to_owned()
        } else {
            self.session.parity.sandbox_detail.clone()
        };
        out = out.child(
            record("Windows Sandbox", sb_detail, c)
                .child(pill("sb-check", tr("Проверить"), false, c, cx, |t, _, cx| {
                    t.session.parity_check_sandbox();
                    cx.notify();
                }))
                .child(
                    pill("sb-setup", tr("Настроить"), self.session.parity.sandbox_ready != Some(true), c, cx, |t, _, cx| {
                        t.session.parity_setup_sandbox(false);
                        cx.notify();
                    })
                    .ml(px(6.)),
                ),
        );

        // Providers
        out = out.child(category(tr("Провайдеры моделей"), c));
        out = out.child(
            row()
                .w_full()
                .flex_shrink_0()
                .gap(px(8.))
                .pt(px(6.))
                .child(input_box(&self.parity_ui.provider_id, "Provider ID", c))
                .child(pill("prov-save", tr("Сохранить"), true, c, cx, |t, _, cx| {
                    let id = t.parity_ui.provider_id.read(cx).value().trim().to_owned();
                    let url = t.parity_ui.provider_url.read(cx).value().trim().to_owned();
                    t.session.parity_write_provider_url(id, url);
                    cx.notify();
                }))
                .child(pill("prov-reload", tr("Обновить"), false, c, cx, |t, _, cx| {
                    t.session.parity_load_providers();
                    t.session.parity_read_provider_caps();
                    cx.notify();
                })),
        );
        if !self.session.parity.provider_caps_note.is_empty() {
            out = out.child(record(
                tr("Возможности провайдера"),
                self.session.parity.provider_caps_note.clone(),
                c,
            ));
        }
        out = out.child(
            row()
                .w_full()
                .flex_shrink_0()
                .pb(px(6.))
                .child(input_box(&self.parity_ui.provider_url, "Base URL", c)),
        );
        if self.session.parity.providers.is_empty() {
            out = out.child(record(tr("Нет сохранённых провайдеров"), "", c));
        }
        for (i, p) in self.session.parity.providers.iter().take(20).enumerate() {
            let pid = p.id.clone();
            out = out.child(
                record(p.name.clone(), p.base_url.clone(), c).child(pill_id(
                    ("prov-def", i),
                    if p.is_default { tr("По умолчанию") } else { tr("Выбрать") },
                    p.is_default,
                    c,
                    cx,
                    move |t, _, cx| {
                        t.session.parity_set_default_provider(pid.clone());
                        cx.notify();
                    },
                )),
            );
        }

        // Experimental features
        out = out.child(category(tr("Экспериментальные флаги"), c));
        if self.session.parity.features.is_empty() {
            out = out.child(
                record(tr("Нет экспериментальных флагов"), "", c).child(pill(
                    "feat-reload",
                    tr("Обновить"),
                    false,
                    c,
                    cx,
                    |t, _, cx| {
                        t.session.parity_load_features();
                        cx.notify();
                    },
                )),
            );
        } else {
            for (i, f) in self.session.parity.features.iter().take(25).enumerate() {
                let name = f.name.clone();
                let next = !f.enabled;
                out = out.child(
                    record(f.name.clone(), f.description.clone(), c).child(pill_id(
                        ("exp-feat", i),
                        if f.enabled { tr("Вкл") } else { tr("Выкл") },
                        f.enabled,
                        c,
                        cx,
                        move |t, _, cx| {
                            t.session.parity_toggle_feature(name.clone(), next);
                            cx.notify();
                        },
                    )),
                );
            }
        }

        // Daily REPL toggle & Computer-Use per-app allowlist
        out = out.child(category(tr("Профиль Daily и Computer Use"), c));
        let repl_on = self.prefs().allow_local_repl_in_daily;
        out = out.child(
            record(
                tr("Разрешить cua_repl / node_repl в Daily"),
                tr("Применяется после переподключения профиля."),
                c,
            )
            .child(pill(
                "daily-repl-toggle",
                if repl_on { tr("Вкл") } else { tr("Выкл") },
                repl_on,
                c,
                cx,
                |t, _, cx| {
                    let next = !t.prefs().allow_local_repl_in_daily;
                    t.session.prefs.allow_local_repl_in_daily = next;
                    transport::set_allow_local_repl_in_daily(next);
                    t.session.save();
                    t.notify_success(
                        if next {
                            tr("cua_repl и node_repl разрешены в Daily (перезапустите профиль)")
                        } else {
                            tr("cua_repl и node_repl отключены в Daily (перезапустите профиль)")
                        },
                        cx,
                    );
                    cx.notify();
                },
            )),
        );
        out = out.child(
            row()
                .w_full()
                .flex_shrink_0()
                .gap(px(8.))
                .py(px(6.))
                .child(input_box(&self.parity_ui.cua_app, "App name", c))
                .child(pill("cua-app-add", tr("Добавить"), true, c, cx, |t, w, cx| {
                    let name = t.parity_ui.cua_app.read(cx).value().trim().to_owned();
                    if !name.is_empty() {
                        let mut apps = t.session.parity.cua_allowed_apps.clone();
                        apps.push(name);
                        t.session.parity_set_cua_allowed_apps(apps);
                        t.parity_ui.cua_app.update(cx, |s, c| s.set_value("", w, c));
                        cx.notify();
                    }
                })),
        );
        if self.session.parity.cua_allowed_apps.is_empty() {
            out = out.child(record(
                tr("Нет разрешённых приложений Computer Use"),
                tr("Добавьте имя окна или процесса для автодопуска."),
                c,
            ));
        } else {
            for (i, app) in self.session.parity.cua_allowed_apps.iter().enumerate() {
                let target = app.clone();
                out = out.child(
                    record(app.clone(), tr("Разрешено для Computer Use"), c).child(pill_id(
                        ("cua-app-del", i),
                        tr("Удалить"),
                        false,
                        c,
                        cx,
                        move |t, _, cx| {
                            let apps: Vec<String> = t
                                .session
                                .parity
                                .cua_allowed_apps
                                .iter()
                                .filter(|a| !a.eq_ignore_ascii_case(&target))
                                .cloned()
                                .collect();
                            t.session.parity_set_cua_allowed_apps(apps);
                            cx.notify();
                        },
                    )),
                );
            }
        }
        if self.session.parity.realtime_active || !self.session.parity.realtime_transcript.is_empty() {
            out = out.child(category("Realtime", c));
            out = out.child(record(
                if self.session.parity.realtime_active {
                    tr("Активно")
                } else {
                    tr("Завершено")
                },
                self.session
                    .parity
                    .realtime_transcript
                    .iter()
                    .rev()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" · "),
                c,
            ));
        }

        // Hooks
        out = out.child(category(tr("Hooks"), c));
        if self.session.parity.hooks.is_empty() {
            out = out.child(
                record(tr("Нет настроенных хуков"), "", c).child(pill(
                    "hooks-reload",
                    tr("Обновить"),
                    false,
                    c,
                    cx,
                    |t, _, cx| {
                        t.session.parity_load_hooks();
                        cx.notify();
                    },
                )),
            );
        } else {
            for h in self.session.parity.hooks.iter().take(15) {
                out = out.child(record(format!("{} · {}", h.event, h.matcher), h.command.clone(), c));
            }
        }
        for run in self.session.parity.recent_hook_runs.iter().take(5) {
            out = out.child(record(run.clone(), "", c));
        }

        // External Agent Config Import (Claude Code / Cursor)
        out = out.child(category(tr("Импорт из Claude Code / Cursor"), c));
        out = out.child(
            record(
                tr("Импорт инструкций, скиллов, плагинов и хуков"),
                format!("{}: {}", tr("Найдено элементов"), self.session.parity.import_items.len()),
                c,
            )
            .child(pill("ext-detect", tr("Найти"), false, c, cx, |t, _, cx| {
                t.session.parity_detect_external_configs();
                cx.notify();
            }))
            .when(!self.session.parity.import_items.is_empty(), |s| {
                s.child(
                    pill("ext-import", tr("Импортировать всё"), true, c, cx, |t, _, cx| {
                        let items = t
                            .session
                            .parity
                            .import_items
                            .iter()
                            .map(|it| it.raw.clone())
                            .collect();
                        t.session.parity_import_external_items(items);
                        cx.notify();
                    })
                    .ml(px(6.)),
                )
            }),
        );
        for it in self.session.parity.import_items.iter().take(15) {
            out = out.child(record(
                format!("{} · {}", it.item_type, it.source),
                it.description.clone(),
                c,
            ));
        }
        if !self.session.parity.import_history.is_empty() {
            out = out.child(category(tr("История импорта"), c));
            for h in self.session.parity.import_history.iter().take(10) {
                out = out.child(record(h.clone(), "", c));
            }
        }
        out
    }
}
