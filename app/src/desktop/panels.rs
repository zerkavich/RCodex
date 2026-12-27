use super::*;

fn summary_heading(title: &'static str, c: Colors) -> Div {
    row().w_full().h(px(30.)).flex_shrink_0().child(
        label(tr(title))
            .flex_1()
            .text_size(px(13.))
            .text_color(rgb(c.muted)),
    )
}

#[derive(Clone)]
struct MovedTab {
    tab: WorkspaceTab,
    title: String,
    icon_name: &'static str,
    width: f32,
    colors: Colors,
}
impl Render for MovedTab {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        row()
            .w(px(self.width))
            .h(px(28.))
            .px(px(10.))
            .gap(px(6.))
            .rounded(px(9.))
            .shadow_md()
            .bg(rgb(self.colors.raised))
            .text_color(rgb(self.colors.fg))
            .text_size(px(12.75))
            .child(icon(self.icon_name, 15., self.colors.subtle))
            .child(label(self.title.clone()).flex_1())
    }
}

fn panel_tab_meta(panel: Panel) -> (&'static str, &'static str) {
    match panel {
        Panel::Summary => ("Summary", "list-tree"),
        Panel::Sources => ("Sources", "sources-link"),
        Panel::Browser => ("New tab", "plus"),
        Panel::Terminal => ("Terminal", "square-terminal"),
        Panel::Files => ("Files", "folder"),
        Panel::Review => ("Изменения", "git-branch"),
        Panel::Side => ("Side chat", "message-square"),
        Panel::Agents => ("Subagents", "bot"),
    }
}
impl Desktop {
    fn open_mcp_settings(&mut self, w: &mut Win, cx: &mut Cx) {
        self.show_modal(Modal::Settings, w, cx);
        self.select_page(settings::Page::Mcp, cx);
    }

    fn create_output_prompt(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.panel.is_some() && (self.web_zoom || self.last_bounds.0 < 700.) {
            self.close_panel(w, cx);
        }
        self.insert_text(
            tr("Create a file and link it in your reply. ").to_owned(),
            w,
            cx,
        );
    }

    fn summary_panel(&self, c: Colors, cx: &mut Cx) -> Stateful<Div> {
        let mut outputs = col()
            .gap(px(3.))
            .child(summary_heading("Outputs", c).child(button(
                "add-output",
                "plus",
                tr("Create output"),
                c,
                cx,
                Self::create_output_prompt,
            )));
        let mut seen = HashSet::new();
        let links: Vec<_> = self
            .chat()
            .messages
            .iter()
            .rev()
            .filter(|m| !m.running)
            .flat_map(|m| m.linked_files.iter())
            .filter(|link| seen.insert(*link))
            .cloned()
            .collect();
        let cards = workspace::resources::cards(Path::new(&self.cwd()), &links);
        if cards.is_empty() {
            outputs = outputs.child(
                tile("create-output", cx, Self::create_output_prompt)
                    .h(px(31.))
                    .px(px(6.))
                    .rounded_md()
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .text_color(rgb(c.muted))
                    .text_size(px(13.))
                    .child(tr("Create output")),
            );
        }
        for (i, file) in cards.into_iter().enumerate() {
            outputs = outputs.child(
                tile(("summary-output", i), cx, move |t, w, cx| {
                    t.output_action(&file.href, resources::Action::Open, w, cx);
                })
                .w_full()
                .h(px(31.))
                .px(px(6.))
                .gap(px(7.))
                .rounded_md()
                .hover(move |s| s.bg(rgb(c.hover)))
                .child(icon("file-text", 15., c.muted))
                .child(label(file.name).flex_1().text_size(px(13.))),
            );
        }
        col()
            .id("summary")
            .w_full()
            .flex_1()
            .overflow_y_scroll()
            .px(px(16.))
            .py(px(12.))
            .gap(px(14.))
            .child(outputs)
            .child(
                col()
                    .child(summary_heading("Subagents", c))
                    .child(self.agents_summary(c, cx)),
            )
            .child(self.mcp_sources(true, c, cx))
    }

    fn mcp_sources(&self, compact: bool, c: Colors, cx: &mut Cx) -> Div {
        let mut list = col().gap(px(3.)).child(
            summary_heading(if compact { "Sources" } else { "MCP servers" }, c).child(button(
                "add-source",
                "plus",
                tr("MCP servers"),
                c,
                cx,
                Self::open_mcp_settings,
            )),
        );
        let inventory = &self.session.extensions;
        let servers = inventory
            .servers
            .iter()
            .filter(|server| {
                !compact
                    || server.runtime == "Connected"
                    || (server.runtime == "Configured"
                        && (!server.tools.is_empty()
                            || server.resources > 0
                            || server.templates > 0))
            })
            .take(if compact { 4 } else { usize::MAX });
        let mut empty = true;
        for (i, server) in servers.enumerate() {
            empty = false;
            let selection =
                integrations::Selection::Server(server.name.clone(), server.environment.clone());
            list = list.child(
                tile(("summary-server", i), cx, move |t, w, cx| {
                    t.open_mcp_settings(w, cx);
                    t.inspect(selection.clone(), w, cx);
                })
                .w_full()
                .h(px(31.))
                .px(px(6.))
                .gap(px(7.))
                .rounded_md()
                .hover(move |s| s.bg(rgb(c.hover)))
                .child(icon("mcp-badge", 14., MCP_ACCENT))
                .child(label(server.name.clone()).flex_1().text_size(px(13.)))
                .when(!compact, |s| {
                    s.child(
                        label(tr(&server.runtime).to_owned())
                            .text_size(px(12.))
                            .text_color(rgb(c.muted)),
                    )
                }),
            );
        }
        if let Some(error) = &inventory.server_error {
            list = list.child(
                div()
                    .px(px(6.))
                    .py(px(4.))
                    .text_size(px(13.))
                    .text_color(rgb(c.bad))
                    .child(tr(error).to_owned()),
            );
        } else if empty {
            list = list.child(
                label(tr(if inventory.reading {
                    "Loading…"
                } else {
                    "No MCP servers connected"
                }))
                .px(px(6.))
                .py(px(4.))
                .text_size(px(13.))
                .text_color(rgb(c.muted)),
            );
        }
        if compact {
            list = list.child(
                tile("all-sources", cx, |t, w, cx| {
                    t.open_panel(Panel::Sources, w, cx);
                })
                .self_start()
                .h(px(29.))
                .px(px(6.))
                .gap(px(7.))
                .rounded_md()
                .text_size(px(13.))
                .text_color(rgb(c.muted))
                .hover(move |s| s.bg(rgb(c.hover)))
                .child(icon("sources-link", 14., c.muted))
                .child(tr("Show all")),
            );
        }
        list.flex_shrink_0()
    }

    fn sources_panel(&self, c: Colors, cx: &mut Cx) -> Stateful<Div> {
        let entries = self.chat().sources();
        let mut out = col()
            .id("sources-panel")
            .w_full()
            .flex_1()
            .overflow_y_scroll()
            .px(px(16.))
            .py(px(12.))
            .gap(px(3.))
            .child(self.mcp_sources(false, c, cx));
        if !self.session.plugins.is_empty() || !self.session.skills.is_empty() {
            out = out
                .child(summary_heading("Плагины и MCP", c).mt(px(11.)))
                .child(
                    tile("sources-plugins", cx, |t, w, cx| {
                        t.open_integrations_page(settings::Page::Plugins, w, cx)
                    })
                    .w_full()
                    .flex_shrink_0()
                    .h(px(31.))
                    .px(px(6.))
                    .gap(px(7.))
                    .rounded_md()
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .child(icon("puzzle", 15., c.subtle))
                    .child(label(tr("Плагины")).flex_1().text_size(px(13.)))
                    .child(
                        label(self.session.plugins.len().to_string())
                            .text_size(px(12.))
                            .text_color(rgb(c.muted)),
                    ),
                )
                .child(
                    tile("sources-skills", cx, |t, w, cx| {
                        t.open_integrations_page(settings::Page::Skills, w, cx)
                    })
                    .w_full()
                    .flex_shrink_0()
                    .h(px(31.))
                    .px(px(6.))
                    .gap(px(7.))
                    .rounded_md()
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .child(icon("blocks", 15., c.purple))
                    .child(label(tr("Навыки")).flex_1().text_size(px(13.)))
                    .child(
                        label(self.session.skills.len().to_string())
                            .text_size(px(12.))
                            .text_color(rgb(c.muted)),
                    ),
                );
        }
        if !entries.is_empty() {
            out = out.child(summary_heading("Chat sources", c).mt(px(11.)));
        }
        for (i, entry) in entries.into_iter().enumerate() {
            let key = entry.key();
            out = out.child(
                tile(("summary-source", i), cx, move |t, w, cx| {
                    t.open_source(&key, w, cx);
                })
                .w_full()
                .flex_shrink_0()
                .h(px(31.))
                .px(px(6.))
                .gap(px(7.))
                .rounded_md()
                .hover(move |s| s.bg(rgb(c.hover)))
                .child(icon(entry.kind.icon(), 15., c.muted))
                .child(label(entry.title).flex_1().text_size(px(13.))),
            );
        }
        out
    }

    pub(super) fn cwd(&self) -> String {
        if self.chat().info.cwd.is_empty() {
            self.prefs().chat_root().into()
        } else {
            self.chat().info.cwd.clone()
        }
    }
    pub(super) fn open_in_explorer(&mut self, path: &Path, cx: &mut Cx) {
        if path.is_dir() {
            cx.open_with_system(path);
        } else {
            cx.reveal_path(path);
        }
    }
    pub(super) fn open_in_vscode(&mut self, path: &Path, cx: &mut Cx) {
        if !path.exists() {
            self.session.banner = Some(tr("Путь не найден.").into());
            cx.notify();
            return;
        }
        let target = path.to_owned();
        #[cfg(windows)]
        let launched = {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            std::process::Command::new("code.cmd")
                .arg(&target)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .or_else(|_| {
                    std::process::Command::new("code")
                        .arg(&target)
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn()
                })
        };
        #[cfg(not(windows))]
        let launched = std::process::Command::new("code").arg(&target).spawn();
        if launched.is_err() {
            self.session.banner = Some(tr("VS Code (code) не найден в PATH.").into());
            cx.notify();
        }
    }
    pub(super) fn open_in_terminal(&mut self, dir: &Path, cx: &mut Cx) {
        let folder = if dir.is_dir() {
            dir.to_owned()
        } else {
            dir.parent().unwrap_or(dir).to_owned()
        };
        if !folder.is_dir() {
            self.session.banner = Some(tr("Папка проекта не найдена.").into());
            cx.notify();
            return;
        }
        #[cfg(windows)]
        let launched = std::process::Command::new("wt.exe")
            .args(["-d"])
            .arg(&folder)
            .spawn()
            .or_else(|_| {
                std::process::Command::new("powershell.exe")
                    .arg("-NoExit")
                    .current_dir(&folder)
                    .spawn()
            });
        #[cfg(not(windows))]
        let launched = std::process::Command::new("sh")
            .current_dir(&folder)
            .spawn();
        if launched.is_err() {
            self.session.banner = Some(tr("Не удалось запустить терминал.").into());
            cx.notify();
        }
    }
    pub(super) fn render_panel(
        &mut self,
        width: f32,
        height: f32,
        w: &mut Win,
        cx: &mut Cx,
    ) -> Div {
        let c = self.colors();
        self.sync_workspace_tabs();
        let panel = self.motion.retained_panel.unwrap_or(Panel::Browser);
        let mut header = row()
            .w_full()
            .h(px(45.))
            .flex_shrink_0()
            .pl(px(8.))
            .pr(px(10.))
            .gap(px(4.));
        let full = self.web_zoom || self.last_bounds.0 < 700.;
        if full && width >= 510. {
            header = header.child(self.workspace_chat_tab(c, cx))
        }
        let mut tabs = row()
            .id("tabs")
            .track_scroll(&self.web_tabs)
            .flex_initial()
            .min_w_0()
            .gap(px(2.))
            .overflow_x_scroll()
            .on_scroll(cx.listener(|t, e: &ScrollEvent, _, cx| {
                let d = e.delta.pixel_delta(px(22.));
                if d.x == px(0.) && t.web_tabs.max_offset().x > px(0.) {
                    let x =
                        (t.web_tabs.offset().x + d.y).clamp(-t.web_tabs.max_offset().x, px(0.));
                    t.web_tabs.set_offset(point(x, px(0.)));
                    cx.stop_propagation();
                    cx.notify()
                }
            }));
        let tab_list = if self.workspace_tabs.is_empty() {
            vec![WorkspaceTab::Panel(panel)]
        } else {
            self.workspace_tabs.clone()
        };
        let active_idx = self.active_workspace_tab.min(tab_list.len().saturating_sub(1));
        let reserved = 148. + if full { 76. } else { 0. };
        let tw = ((width - reserved) / (tab_list.len().max(1) as f32)).clamp(96., 184.);
        let tab_fill = if self.prefs().light {
            c.raised
        } else {
            c.selected
        };
        let tab_text = c.strong();
        let fade = |bg: u32| {
            linear_gradient(
                90.,
                linear_color_stop(rgba(bg << 8), 0.),
                linear_color_stop(rgb(bg), 1.),
            )
        };
        for (i, wtab) in tab_list.iter().copied().enumerate() {
            let active = i == active_idx;
            let prev_active = i > 0 && (i - 1) == active_idx;
            if i > 0 && !active && !prev_active {
                tabs = tabs.child(
                    div()
                        .w(px(1.))
                        .h(px(14.))
                        .mx(px(1.))
                        .flex_shrink_0()
                        .bg(c.surface_border()),
                );
            }
            let (title, icon_name, icon_color, browser_meta) = match wtab {
                WorkspaceTab::Browser(id) => {
                    if let Some(bt) = self.browser.tabs.iter().find(|t| t.id == id) {
                        let blank = bt.url.is_empty();
                        let title = if blank {
                            tr("New tab").to_owned()
                        } else {
                            bt.label()
                        };
                        let iname = if blank {
                            "plus"
                        } else if browser::host(&bt.url) == "github.com" {
                            "github"
                        } else {
                            "globe"
                        };
                        let icolor = if iname == "github" {
                            c.fg
                        } else if active {
                            tab_text
                        } else {
                            c.muted
                        };
                        (
                            title,
                            iname,
                            icolor,
                            Some((id, bt.loading, bt.favicon.clone(), bt.muted, bt.playing)),
                        )
                    } else {
                        (tr("New tab").to_owned(), "plus", c.muted, None)
                    }
                }
                WorkspaceTab::Panel(p) => {
                    let (raw_title, iname) = panel_tab_meta(p);
                    let icolor = if p == Panel::Sources {
                        if active { MCP_ACCENT } else { c.muted }
                    } else if active {
                        tab_text
                    } else {
                        c.muted
                    };
                    (tr(raw_title).to_owned(), iname, icolor, None)
                }
            };
            let group = SharedString::from(format!("ws-tab-{i}"));
            let label_view = div()
                .relative()
                .top(px(-0.8))
                .min_w_0()
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(13.))
                .when(!active, |s| {
                    s.group_hover(group.clone(), |s| s.pr(px(20.)))
                })
                .child(title.clone())
                .child(
                    div()
                        .absolute()
                        .right_0()
                        .top_0()
                        .bottom_0()
                        .w(px(if active { 12. } else { 14. }))
                        .max_w_full()
                        .bg(fade(if active { tab_fill } else { c.bg }))
                        .group_hover(group.clone(), move |s| s.bg(fade(c.hover))),
                );
            let mut item = tile(("tab", i), cx, move |t, w, cx| {
                t.select_workspace_tab(i, w, cx)
            })
            .on_drag(
                MovedTab {
                    tab: wtab,
                    title: title.clone(),
                    icon_name,
                    width: tw,
                    colors: c,
                },
                |tab, _, _, cx| cx.new(|_| tab.clone()),
            )
            .drag_over::<MovedTab>(move |style, drag, _, _| {
                if drag.tab == wtab {
                    style
                } else {
                    style
                        .bg(rgb(c.badge))
                        .border_1()
                        .border_color(rgb(c.subtle))
                }
            })
            .on_drop(cx.listener(move |t, drag: &MovedTab, w, cx| {
                if t.move_workspace_tab(drag.tab, wtab) {
                    t.reveal_tab(w, cx);
                    cx.notify()
                }
                cx.stop_propagation()
            }))
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |t, _, w, cx| {
                    t.close_workspace_tab(i, w, cx);
                    cx.stop_propagation()
                }),
            )
            .w(px(tw))
            .h(px(28.))
            .flex_shrink_0()
            .overflow_hidden()
            .gap(px(5.))
            .pl(px(if active { 9. } else { 9. }))
            .pr(px(6.))
            .rounded(px(9.))
            .group(group.clone())
            .text_color(rgb(if active { tab_text } else { c.muted }))
            .when(active, |s| s.bg(rgb(tab_fill)))
            .hover(move |s| s.bg(rgb(c.hover)));

            if let Some((bid, loading, favicon, muted, playing)) = browser_meta {
                item = item
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |t, e: &MouseDownEvent, _, cx| {
                            t.click_xy = (e.position.x.into(), e.position.y.into());
                            t.target = bid.to_string();
                            t.popup(Menu::Tab);
                            cx.stop_propagation();
                            cx.notify()
                        }),
                    )
                    .when(loading, |v| v.child(self.spinner(1_000_000 + i, c.subtle)))
                    .when(!loading, |v| {
                        if let Some(image) = favicon {
                            v.child(
                                img(image)
                                    .size(px(15.))
                                    .flex_shrink_0()
                                    .object_fit(ObjectFit::Contain),
                            )
                        } else {
                            v.child(icon(icon_name, 14.5, icon_color))
                        }
                    })
                    .child(label_view)
                    .when(muted || playing, |s| {
                        s.child(
                            tile(("tab-volume", i), cx, move |t, _, _| t.toggle_tab_mute(bid))
                                .size(px(17.))
                                .justify_center()
                                .rounded_md()
                                .child(icon(
                                    if muted { "volume-x" } else { "volume-2" },
                                    13.5,
                                    c.subtle,
                                )),
                        )
                    });
            } else {
                item = item
                    .child(icon(icon_name, 15., icon_color))
                    .child(label_view);
            }

            item = item
                .child(
                    tile(("close-tab", i), cx, move |t, w, cx| {
                        t.close_workspace_tab(i, w, cx)
                    })
                    .size(px(18.))
                    .justify_center()
                    .rounded_md()
                    .when(!active, |s| {
                        s.absolute()
                            .right(px(4.))
                            .opacity(0.)
                            .bg(rgb(c.hover))
                            .group_hover(group, |s| s.opacity(1.))
                    })
                    .hover(move |s| s.bg(rgb(c.badge)))
                    .child(icon("x", 12., c.muted)),
                )
                .tooltip_show_delay(std::time::Duration::from_millis(200))
                .tooltip(move |w, cx| fast_tooltip(title.clone(), Some(340.), c, c.bg == 0xffffff, w, cx));
            tabs = tabs.child(item);
        }
        header = header
            .child(tabs)
            .child(
                button("add-tab", "plus", tr("New tab"), c, cx, |t, w, cx| {
                    t.add_tab(w, cx)
                })
                .ml(px(1.)),
            )
            .child(space())
            .when(self.last_bounds.0 >= 700., |s| {
                s.child(
                    button(
                        "expand",
                        if full { "minimize-2" } else { "maximize-2" },
                        self.hint(if full {
                            "Exit full view  Ctrl+Shift+F"
                        } else {
                            "Enter full view  Ctrl+Shift+F"
                        }),
                        c,
                        cx,
                        Self::full_view,
                    )
                    .mr(px(1.)),
                )
            })
            .child(self.panel_menu_button("right-panel-menu", c, cx))
            .child(
                self.right_panel_toggle("close-panel", c, cx)
                    .bg(rgb(c.raised))
                    .rounded_full(),
            );
        let mut out = col()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .relative()
            .border_l_1()
            .border_t_1()
            .border_color(c.surface_border())
            .bg(rgb(c.bg))
            .overflow_hidden()
            .child(header)
            .child(line(c));
        // Secondary context bar for panels with dedicated actions (Review, Files, Terminal, Side, Subagent detail)
        if panel == Panel::Side {
            out = out
                .child(
                    row()
                        .w_full()
                        .h(px(36.))
                        .flex_shrink_0()
                        .px(px(10.))
                        .gap(px(4.))
                        .child(self.side_header(c, cx)),
                )
                .child(line(c));
        } else if panel == Panel::Agents
            && self.session.workers.parent == self.session.active
            && let Some(worker) = self.session.workers.current()
        {
            let status = worker.status;
            let details = super::agents::subtitle(worker);
            let details = if details.is_empty() {
                worker.role.clone()
            } else {
                details
            };
            let title = self.worker_display_title(worker);
            out = out
                .child(
                    row()
                        .w_full()
                        .h(px(36.))
                        .flex_shrink_0()
                        .px(px(10.))
                        .gap(px(6.))
                        .child(button(
                            "agent-back",
                            "arrow-left",
                            tr("Back to subagents"),
                            c,
                            cx,
                            Self::workers_back,
                        ))
                        .child(
                            super::agents::agent_icon(
                                &title,
                                16.,
                                self.prefs().light,
                                self.last_scale,
                            )
                            .id("worker-header-icon")
                            .tooltip_show_delay(std::time::Duration::from_millis(200))
                            .tooltip(move |w, cx| fast_tooltip(tr(status.label()), Some(340.), c, c.bg == 0xffffff, w, cx)),
                        )
                        .child(
                            label(title)
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(if self.prefs().light { c.fg } else { 0xecebec }))
                                .min_w_0()
                                .flex_1(),
                        )
                        .when(width >= 360. && !details.is_empty(), |s| {
                            s.child(
                                label(details)
                                    .text_color(rgb(c.muted))
                                    .max_w(px(width * 0.36))
                                    .text_size(px(12.)),
                            )
                        })
                        .child(button(
                            "refresh-agents",
                            "refresh-cw",
                            "Refresh subagents",
                            c,
                            cx,
                            |t, _, _| t.session.agent_history(false),
                        )),
                )
                .child(line(c));
        } else if panel == Panel::Review {
            let cwd = self.cwd();
            let has_cwd = !cwd.is_empty() && Path::new(&cwd).is_dir();
            out = out
                .child(
                    row()
                        .w_full()
                        .h(px(34.))
                        .flex_shrink_0()
                        .px(px(10.))
                        .gap(px(4.))
                        .when(has_cwd && width > 300., |s| {
                            let code_dir = cwd.clone();
                            let exp_dir = cwd.clone();
                            let term_dir = cwd.clone();
                            s.child(button(
                                "review-open-vscode",
                                "vscode",
                                tr("Открыть в VS Code"),
                                c,
                                cx,
                                move |t, _, cx| t.open_in_vscode(Path::new(&code_dir), cx),
                            ))
                            .child(button(
                                "review-open-explorer",
                                "folder-open",
                                tr("Открыть в Проводнике"),
                                c,
                                cx,
                                move |t, _, cx| t.open_in_explorer(Path::new(&exp_dir), cx),
                            ))
                            .child(button(
                                "review-open-terminal",
                                "square-terminal",
                                tr("Открыть терминал в папке проекта"),
                                c,
                                cx,
                                move |t, _, cx| t.open_in_terminal(Path::new(&term_dir), cx),
                            ))
                        })
                        .child(space())
                        .when(width > 331., |s| {
                            s.child(button(
                                "find-git",
                                "search",
                                "Find in diff  Ctrl+F",
                                c,
                                cx,
                                |t, w, cx| t.open_finder(true, w, cx),
                            ))
                        })
                        .child(button(
                            "commit-git",
                            "git-commit-horizontal",
                            "Commit or push",
                            c,
                            cx,
                            Self::git_dialog,
                        ))
                        .child(button(
                            "code-review",
                            "scan-search",
                            "Request a code review",
                            c,
                            cx,
                            |t, _, _| t.popup(Menu::ReviewTarget),
                        ))
                        .child(button(
                            "refresh-git",
                            "refresh-cw",
                            "Refresh changes",
                            c,
                            cx,
                            |t, w, cx| t.refresh_review(w, cx),
                        )),
                )
                .child(line(c));
        } else if panel == Panel::Files {
            out = out
                .child(
                    row()
                        .w_full()
                        .h(px(34.))
                        .flex_shrink_0()
                        .px(px(10.))
                        .gap(px(4.))
                        .child(space())
                        .when(width >= 380., |s| {
                            s.child(button(
                                "open-folder",
                                "folder-open",
                                "Show in Explorer",
                                c,
                                cx,
                                |t, _, cx| cx.open_with_system(&t.files.active_dir()),
                            ))
                        })
                        .child(button(
                            "refresh-folder",
                            "refresh-cw",
                            "Refresh",
                            c,
                            cx,
                            Self::refresh_files,
                        ))
                        .child(button(
                            "file-tools",
                            "ellipsis",
                            "File actions",
                            c,
                            cx,
                            |t, _, _| t.popup(Menu::FileTools),
                        )),
                )
                .child(line(c));
        } else if panel == Panel::Terminal {
            out = out
                .child(
                    row()
                        .w_full()
                        .h(px(34.))
                        .flex_shrink_0()
                        .px(px(10.))
                        .gap(px(4.))
                        .child(space())
                        .child(button(
                            "term-plus",
                            "plus",
                            "New terminal  Ctrl+Shift+`",
                            c,
                            cx,
                            Self::start_terminal,
                        ))
                        .when(width >= 365., |s| {
                            s.child(button(
                                "search-term",
                                "search",
                                "Find in terminal  Ctrl+F",
                                c,
                                cx,
                                Self::open_terminal_search,
                            ))
                        })
                        .child(button(
                            "copy-term",
                            "copy",
                            "Copy selection or screen  Ctrl+Shift+C",
                            c,
                            cx,
                            Self::copy_terminal,
                        ))
                        .child(button(
                            "kill-term",
                            "trash",
                            "End terminal session",
                            c,
                            cx,
                            Self::end_current_terminal,
                        )),
                )
                .child(line(c));
        }
        let content: AnyElement = match panel {
            Panel::Summary => self.summary_panel(c, cx).into_any_element(),
            Panel::Sources => self.sources_panel(c, cx).into_any_element(),
            Panel::Browser => self.browser_toolbar(width, w, cx).into_any_element(),
            Panel::Review => self.review_view(width, cx).into_any_element(),
            Panel::Agents => self.agents_panel(width, c, w, cx).into_any_element(),
            Panel::Side => self.side_view(width, c, w, cx).into_any_element(),
            Panel::Files => self.files_view(width, cx).into_any_element(),
            Panel::Terminal => {
                if self.terminal.is_some() {
                    col()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(self.terminal_tabs(cx))
                        .child(self.terminal_view(width, height - 82., w, cx))
                        .into_any_element()
                } else {
                    col()
                        .flex_1()
                        .justify_center()
                        .items_center()
                        .gap(px(12.))
                        .px(px(18.))
                        .child(icon("square-terminal", 24., c.muted))
                        .child(
                            label(self.cwd())
                                .max_w_full()
                                .text_size(px(12.5))
                                .text_color(rgb(c.muted)),
                        )
                        .child(pill(
                            "open-terminal",
                            "New terminal",
                            true,
                            c,
                            cx,
                            Self::start_terminal,
                        ))
                        .into_any_element()
                }
            }
        };
        if self.motion.reduced {
            out.child(content)
        } else {
            let tab_anim_id = SharedString::from(format!("ws-tab-{panel:?}-{}", self.active_workspace_tab));
            out.child(
                col()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(content)
                    .with_animation(
                        tab_anim_id,
                        Animation::new(Duration::from_millis(140))
                            .with_easing(crate::motion::bezier_enter),
                        |el, t| el.relative().top(px((1. - t) * 4.)).opacity(0.62 + 0.38 * t),
                    ),
            )
        }
    }
    fn browser_toolbar(&self, width: f32, w: &Win, cx: &mut Cx) -> Div {
        let c = self.colors();
        let tab = self.browser.current();
        let input = Input::new(&self.address)
            .appearance(false)
            .bordered(false)
            .aria_label(tr("Search files or enter a URL"))
            .text_size(px(13.));
        let reading = !self.address.focus_handle(cx).is_focused(w);
        let mut action_bar = row()
            .w_full()
            .h(px(48.))
            .pl(px(7.6))
            .pr(px(7.2))
            .gap(px(6.4))
            .flex_shrink_0()
            .child(
                row()
                    .h(px(33.))
                    .rounded_full()
                    .bg(rgb(c.raised))
                    .px(px(4.6))
                    .child(
                        button("web-back", "arrow-left", "Back", c, cx, |t, _, _| {
                            if let Some(v) = t.browser.view() {
                                v.go_back()
                            }
                        })
                        .opacity(if tab.is_some_and(|t| t.can_back) {
                            1.
                        } else {
                            0.28
                        })
                        .rounded_full(),
                    )
                    .child(
                        button("web-fwd", "arrow-right", "Forward", c, cx, |t, _, _| {
                            if let Some(v) = t.browser.view() {
                                v.go_forward()
                            }
                        })
                        .opacity(if tab.is_some_and(|t| t.can_forward) {
                            1.
                        } else {
                            0.28
                        })
                        .rounded_full(),
                    )
                    .child(div().h(px(15.)).w(px(1.)).mx(px(2.)).bg(rgb(c.badge)))
                    .child(
                        button("web-reload", "refresh-cw", tr("Reload"), c, cx, |t, _, _| {
                            if let Some(v) = t.browser.view() {
                                v.reload()
                            }
                        })
                        .rounded_full(),
                    ),
            )
            .child(
                button(
                    "web-attach",
                    "square-dashed-mouse-pointer",
                    if self.browser.selecting() {
                        "Cancel selection  Esc"
                    } else {
                        "Select an element to add to chat"
                    },
                    c,
                    cx,
                    |t, w, cx| t.begin_web_tool(browser::Intent::Element, w, cx),
                )
                .size(px(33.))
                .mr(px(1.6))
                .bg(rgb(if self.browser.selecting() {
                    self.prefs().accent
                } else {
                    c.raised
                }))
                .rounded_full(),
            )
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .h(px(33.))
                    .px(px(9.))
                    .bg(rgb(c.raised))
                    .rounded_full()
                    .overflow_hidden()
                    .child(
                        div()
                            .w_full()
                            .relative()
                            .top(px(0.8))
                            .left(px(if reading { -0.8 } else { 0. }))
                            .child(if reading {
                                input.text_center()
                            } else {
                                input.text_left()
                            }),
                    ),
            )
            .child(div().w(px((width - 554.).clamp(0., 59.6))).flex_shrink_0())
            .child(
                button(
                    "web-chat",
                    "message-square",
                    if self.current_annotation() {
                        "Exit annotation mode  Esc"
                    } else {
                        "Point at items to ask about or change   Ctrl+Shift+."
                    },
                    c,
                    cx,
                    Self::toggle_annotation,
                )
                .size(px(33.))
                .mr(px(-1.6))
                .bg(rgb(if self.current_annotation() {
                    0x2469e9
                } else {
                    c.raised
                }))
                .rounded_full(),
            );
        action_bar = action_bar.child(
            button(
                "web-more",
                "ellipsis",
                "Browser options",
                c,
                cx,
                |t, _, _| t.popup(Menu::Web),
            )
            .size(px(33.))
            .bg(rgb(c.raised))
            .rounded_full(),
        );
        let mut pane = col()
            .flex_1()
            .w_full()
            .child(action_bar)
            .when(self.bookmarks_shown(), |s| {
                s.child(self.bookmarks_strip(c, cx))
            })
            .when(self.find_page.tab.is_some(), |s| {
                s.child(self.page_find_bar(width, c, cx))
            })
            .child(line(c));
        if let Some(err) = tab.and_then(|tab| tab.error.as_ref()) {
            pane = pane.child(div().p(px(22.)).text_color(rgb(c.bad)).child(tr(err).to_owned()))
        } else if tab.is_none_or(|t| t.url.is_empty()) {
            pane = pane.child(self.start_page(width, cx))
        }
        pane
    }
    pub(super) fn attach_url(&mut self, w: &mut Win, cx: &mut Cx) {
        if let Some(tab) = self.browser.current()
            && !tab.url.is_empty()
        {
            let url = tab.url.clone();
            self.insert_text(format!("{url} "), w, cx)
        }
        self.return_from_web(w, cx)
    }
    fn terminal_view(&mut self, width: f32, height: f32, w: &Win, cx: &mut Cx) -> Tile {
        let c = self.colors();
        let mut out = col()
            .id("pty")
            .flex_1()
            .w_full()
            .bg(rgb(0x141415))
            .overflow_hidden()
            .p(px(9.))
            .cursor_text()
            .track_focus(&self.term_focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|t, _, w, cx| w.focus(&t.term_focus, cx)),
            )
            .on_scroll(cx.listener(|t, e: &ScrollEvent, _, cx| {
                if let Some(term) = t.terminal.as_mut() {
                    let delta = f32::from(e.delta.pixel_delta(px(19.)).y);
                    term.scroll((delta / 15.).round() as isize);
                    cx.notify()
                }
            }));
        let metric = terminal_tools::Metrics::get(self, cx);
        let searching = self.terminal_searching();
        let f = self.prefs().fonts.clone();
        let was = self.terminal.as_ref().map(|t| t.parser.screen().size());
        let Some(term) = self.terminal.as_mut() else {
            return out;
        };
        term.resize(
            ((height - 51.) / metric.line) as u16,
            ((width - 22.) / metric.cell) as u16,
        );
        if searching && Some(term.parser.screen().size()) != was {
            self.refresh_terminal_matches(cx)
        }
        out = out.child(self.terminal_bar(c, cx));
        let Some(term) = self.terminal.as_ref() else {
            return out;
        };
        let screen = term.parser.screen();
        let (rows, cols) = screen.size();
        let cursor = screen.cursor_position();
        let mut surface = col().relative().w_full().flex_1().overflow_hidden();
        if term.closed {
            out = out.child(pill(
                "restart-term",
                "Restart terminal",
                false,
                c,
                cx,
                Self::restart_terminal,
            ))
        }
        let focused = self.term_focus.is_focused(w);
        for r in 0..rows {
            let mut text = String::new();
            let mut spans = vec![];
            let mut last = None;
            let mut start = 0;
            for col in 0..cols {
                let Some(cell) = screen.cell(r, col) else {
                    continue;
                };
                if cell.is_wide_continuation() {
                    continue;
                }

                let cursor_here = focused
                    && screen.scrollback() == 0
                    && !screen.hide_cursor()
                    && cursor == (r, col);
                let mut style = term_style(cell, cursor_here);
                if let Some(mark) = term.grid.mark(r, col, screen.scrollback(), searching) {
                    use workspace::terminal_text::Mark;
                    let (fg, bg) = match mark {
                        Mark::Selection => (0xf8fbff, 0x244e7c),
                        Mark::Current => (0x171718, 0xf5b954),
                        Mark::Highlight => (0xfff2dc, 0x754726),
                    };
                    style.background_color = Some(rgb(bg).into());
                    style.color = Some(rgb(fg).into());
                    style.fade_out = None
                }
                if last != Some(style) {
                    if let Some(style) = last {
                        spans.push((start..text.len(), style));
                    }
                    last = Some(style);
                    start = text.len();
                }
                if cell.contents().is_empty() {
                    text.push(' ')
                } else {
                    text.push_str(cell.contents())
                }
            }
            if let Some(style) = last {
                spans.push((start..text.len(), style))
            }
            surface = surface.child(
                div()
                    .h(px(metric.line))
                    .flex_shrink_0()
                    .w_full()
                    .font_family(f.mono())
                    .font_weight(FontWeight::NORMAL)
                    .text_size(px(f.size as f32))
                    .line_height(px(metric.line))
                    .whitespace_nowrap()
                    .child(StyledText::new(text).with_highlights(spans)),
            )
        }
        out.child(surface.child(self.terminal_selection(metric, cx)))
    }
}
fn term_style(cell: &vt100::Cell, cursor: bool) -> HighlightStyle {
    let mut fg = workspace::ansi(cell.fgcolor());
    let mut bg = if cell.bgcolor() == vt100::Color::Default {
        0x141415
    } else {
        workspace::ansi(cell.bgcolor())
    };
    if cell.inverse() {
        std::mem::swap(&mut fg, &mut bg)
    }
    if cursor {
        fg = 0x181818;
        bg = 0xfafafa
    }
    HighlightStyle {
        color: Some(rgb(fg).into()),
        background_color: (bg != 0x141415).then(|| rgb(bg).into()),
        font_weight: cell.bold().then_some(FontWeight::BOLD),
        font_style: cell.italic().then_some(FontStyle::Italic),
        underline: cell.underline().then(|| UnderlineStyle {
            thickness: px(1.),
            ..Default::default()
        }),
        fade_out: cell.dim().then_some(0.4),
        ..Default::default()
    }
}
