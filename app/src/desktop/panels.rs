use super::*;
#[derive(Clone)]
struct MovedTab {
    id: u64,
    title: String,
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
            .child(icon("globe", 15., self.colors.subtle))
            .child(label(self.title.clone()).flex_1())
    }
}
impl Desktop {
    pub(super) fn cwd(&self) -> String {
        if self.chat().info.cwd.is_empty() {
            self.prefs().chat_root().into()
        } else {
            self.chat().info.cwd.clone()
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
        let panel = self.motion.retained_panel.unwrap_or(Panel::Browser);
        let name = match panel {
            Panel::Browser => "Browser",
            Panel::Terminal => "Terminal",
            Panel::Files => "Files",
            Panel::Review => "Review",
            Panel::Side => "Side chat",
            Panel::Agents => "Subagents",
        };
        let mut header = row()
            .w_full()
            .h(px(45.))
            .flex_shrink_0()
            .pl(px(8.))
            .pr(px(14.))
            .gap(px(4.));
        let full = self.web_zoom || self.last_bounds.0 < 700.;
        if full && width >= 510. {
            header = header.child(self.workspace_chat_tab(c, cx))
        }
        if panel == Panel::Browser {
            let mut tabs = row()
                .id("tabs")
                .track_scroll(&self.web_tabs)
                .flex_initial()
                .min_w_0()
                .gap(px(3.))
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
            let tw = ((width - 177. - if full { 76. } else { 0. })
                / (self.browser.tabs.len().max(1) as f32))
                .clamp(94., 238.);
            for (i, tab) in self.browser.tabs.iter().enumerate() {
                let active = i == self.browser.active;
                let title = tab.label();
                let id = tab.id;
                let name = if browser::host(&tab.url) == "github.com" {
                    "github"
                } else {
                    "globe"
                };
                let tab_fill = if self.prefs().light {
                    c.raised
                } else {
                    0x292a2b
                };
                let tab_text = c.strong();
                let fade = |bg: u32| {
                    linear_gradient(
                        90.,
                        linear_color_stop(rgba(bg << 8), 0.),
                        linear_color_stop(rgb(bg), 1.),
                    )
                };
                let group = SharedString::from(format!("web-tab-{i}"));
                let label_view = div()
                    .relative()
                    .top(px(-1.32))
                    .min_w_0()
                    .flex_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(13.))
                    .child(title.clone())
                    .child(
                        div()
                            .absolute()
                            // Bleed through the clip edge so fractional Windows
                            // scaling can't expose the next glyph after the fade.
                            .right(px(if active { -0.8 } else { 0. }))
                            .top_0()
                            .bottom_0()
                            .w(px(if active { 16.6 } else { 18.5 }))
                            .max_w_full()
                            .bg(fade(if active { tab_fill } else { c.bg }))
                            .group_hover(group.clone(), move |s| s.bg(fade(c.hover))),
                    );
                tabs = tabs.child(
                    tile(("tab", i), cx, move |t, w, cx| {
                        if let Some(i) = t.browser.tabs.iter().position(|v| v.id == id) {
                            t.browser.select(i);
                            w.focus(&t.focus, cx);
                            t.sync_url(w, cx);
                            t.reveal_tab(w, cx)
                        }
                    })
                    .on_drag(
                        MovedTab {
                            id,
                            title: title.clone(),
                            width: tw,
                            colors: c,
                        },
                        |tab, _, _, cx| cx.new(|_| tab.clone()),
                    )
                    .drag_over::<MovedTab>(move |style, drag, _, _| {
                        if drag.id == id {
                            style
                        } else {
                            style
                                .bg(rgb(c.badge))
                                .border_1()
                                .border_color(rgb(c.subtle))
                        }
                    })
                    .on_drop(cx.listener(move |t, drag: &MovedTab, w, cx| {
                        if t.browser.move_tab(drag.id, id) {
                            t.reveal_tab(w, cx);
                            cx.notify()
                        }
                        cx.stop_propagation()
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |t, e: &MouseDownEvent, _, cx| {
                            t.click_xy = (e.position.x.into(), e.position.y.into());
                            t.target = id.to_string();
                            t.popup(Menu::Tab);
                            cx.stop_propagation();
                            cx.notify()
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |t, _, w, cx| {
                            if let Some(i) = t.browser.tabs.iter().position(|tab| tab.id == id) {
                                t.close_tab(i, w, cx)
                            }
                            cx.stop_propagation()
                        }),
                    )
                    .w(px(tw))
                    .h(px(28.))
                    .flex_shrink_0()
                    .gap(px(4.))
                    .pl(px(if active { 10.8 } else { 10. }))
                    .pr(px(6.))
                    .rounded(px(9.))
                    .group(group.clone())
                    .text_color(rgb(if active { tab_text } else { c.muted }))
                    .when(active, |s| s.bg(rgb(tab_fill)))
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .when(tab.loading, |v| {
                        v.child(self.spinner(1_000_000 + i, c.subtle))
                    })
                    .when(!tab.loading, |v| {
                        if let Some(image) = &tab.favicon {
                            v.child(
                                img(image.clone())
                                    .size(px(16.))
                                    .flex_shrink_0()
                                    .object_fit(ObjectFit::Contain),
                            )
                        } else {
                            v.child(icon(
                                name,
                                16.,
                                if name == "github" { c.fg } else { c.subtle },
                            ))
                        }
                    })
                    .child(label_view)
                    .when(tab.muted || tab.playing, |s| {
                        s.child(
                            tile(("tab-volume", i), cx, move |t, _, _| t.toggle_tab_mute(id))
                                .size(px(17.))
                                .justify_center()
                                .rounded_md()
                                .child(icon(
                                    if tab.muted { "volume-x" } else { "volume-2" },
                                    14.,
                                    c.subtle,
                                )),
                        )
                    })
                    .child(
                        tile(("close-tab", i), cx, move |t, w, cx| t.close_tab(i, w, cx))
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
                    .tooltip(move |w, cx| Tooltip::new(title.clone()).build(w, cx)),
                )
            }
            header = header
                .child(tabs)
                .child(
                    button("add-tab", "plus", "New tab  Ctrl+T", c, cx, |t, w, cx| {
                        t.add_tab(w, cx)
                    })
                    .ml(px(0.65))
                    .relative()
                    .top(px(-0.8)),
                )
                .child(space());
        } else if panel == Panel::Side {
            header = header.child(self.side_header(c, cx))
        } else {
            header = header
                .child(
                    tile("panel-name", cx, |t, _, _| t.popup(Menu::Panels))
                        .gap(px(7.))
                        .rounded_md()
                        .h(px(28.))
                        .px(px(8.))
                        .hover(move |s| s.bg(rgb(c.raised)))
                        .child(
                            label(name)
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(icon("chevron-down", 12., c.muted)),
                )
                .child(space());
            if panel == Panel::Review {
                header = header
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
                    ))
            } else if panel == Panel::Agents {
                header = header.child(button(
                    "refresh-agents",
                    "refresh-cw",
                    "Refresh subagents",
                    c,
                    cx,
                    |t, _, _| {
                        if t.session.workers.selected.is_empty() {
                            t.session.load_agents()
                        } else {
                            t.session.agent_history(false)
                        }
                    },
                ))
            } else if panel == Panel::Files {
                header = header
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
                    ))
            } else if panel == Panel::Terminal {
                header = header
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
                    ))
            }
        }
        header = header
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
                    .mr(px(2.4)),
                )
            })
            .child(
                button(
                    "close-panel",
                    "panel-right",
                    self.hint("Hide tabs  Ctrl+Alt+B"),
                    c,
                    cx,
                    |t, w, cx| t.close_panel(w, cx),
                )
                .bg(rgb(c.raised))
                .rounded_full(),
            );
        let mut out = col()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .border_l_1()
            .border_t_1()
            .border_color(rgb(c.border))
            .bg(rgb(c.bg))
            .overflow_hidden()
            .child(header)
            .child(line(c).bg(rgb(if self.prefs().light {
                c.border
            } else {
                0x3c3c3d
            })));
        match panel {
            Panel::Browser => out = out.child(self.browser_toolbar(width, w, cx)),
            Panel::Review => out = out.child(self.review_view(width, cx)),
            Panel::Agents => out = out.child(self.agents_panel(width, c, cx)),
            Panel::Side => out = out.child(self.side_view(width, c, cx)),
            Panel::Files => out = out.child(self.files_view(width, cx)),
            Panel::Terminal => {
                if self.terminal.is_some() {
                    out = out.child(self.terminal_tabs(cx)).child(self.terminal_view(
                        width,
                        height - 82.,
                        w,
                        cx,
                    ))
                } else {
                    out = out.child(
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
                            )),
                    )
                }
            }
        }
        out
    }
    fn browser_toolbar(&self, width: f32, w: &Win, cx: &mut Cx) -> Div {
        let c = self.colors();
        let tab = self.browser.current();
        let input = Input::new(&self.address)
            .appearance(false)
            .bordered(false)
            .aria_label("Search files or enter a URL")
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
                        button("web-reload", "refresh-cw", "Reload", c, cx, |t, _, _| {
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
            pane = pane.child(div().p(px(22.)).text_color(rgb(c.bad)).child(err.clone()))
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
