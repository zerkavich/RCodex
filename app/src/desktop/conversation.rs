use super::*;
use crate::model::Role;
use gpui_component::Sizable;
impl Desktop {
    pub(super) fn conversation(&self, width: f32, rounded: bool, w: &Win, cx: &mut Cx) -> Div {
        let c = self.colors();
        let z = self.prefs().zoom;
        let margin = if width < 460. { 16. } else { 28. };
        let body_w = (width - margin * 2.).clamp(160., 768.);
        let chat = self.chat();
        let new = self.session.is_new() && !chat.busy();
        let mut pane = col()
            .h_full()
            .w(px(width))
            .flex_shrink_0()
            .overflow_hidden()
            .bg(rgb(c.bg))
            .border_color(rgb(c.border))
            .border_t_1()
            .border_l_1()
            .when(rounded, |s| s.rounded_tl(px(12.)));
        let title = if new && chat.temporary.is_none() {
            "New chat"
        } else {
            &chat.info.title
        };
        let mut top = row()
            .h(px(45.))
            .flex_shrink_0()
            .w_full()
            .pl(px(9.))
            .pr(px(10.))
            .gap(px(4.));
        if width > 600. && self.panel.is_none() {
            top = top
                .child(
                    tile("conversation-title", cx, |t, _, _| {
                        t.target = t.session.active.clone();
                        t.popup(Menu::Title)
                    })
                    .h(px(29.))
                    .max_w(px(width * 0.58))
                    .rounded_md()
                    .px(px(8.))
                    .gap(px(8.))
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .child(
                        label(title.to_string())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(13.5 * z)),
                    )
                    .child(icon("chevron-down", 12., c.subtle)),
                )
                .child(space());
        } else {
            top = top.child(space()).child(
                tile("conversation-title", cx, |t, _, _| {
                    t.target = t.session.active.clone();
                    t.popup(Menu::Title)
                })
                .h(px(29.))
                .rounded_md()
                .pl(px(6.))
                .pr(px(10.))
                .gap(px(8.))
                .max_w(px((width * 0.373).max(95.)))
                .mr(px(6.))
                .hover(move |s| s.bg(rgb(c.hover)))
                .child(
                    label(title.to_string())
                        .relative()
                        .top(px(-0.8))
                        .left(px(0.8))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(13. * z)),
                )
                .child(icon("chevron-down", 12., c.subtle)),
            )
        }
        if width > 660. && self.panel.is_none() {
            top = top
                .child(button(
                    "git",
                    "git-branch",
                    self.hint("Review changes  Ctrl+Shift+G"),
                    c,
                    cx,
                    |t, w, cx| t.open_panel(Panel::Review, w, cx),
                ))
                .child(button(
                    "shell",
                    "square-terminal",
                    self.hint("Terminal  Ctrl+J"),
                    c,
                    cx,
                    |t, w, cx| t.open_panel(Panel::Terminal, w, cx),
                ))
                .child(button(
                    "browse",
                    "globe",
                    self.hint("Browser  Ctrl+Shift+B"),
                    c,
                    cx,
                    |t, w, cx| t.open_panel(Panel::Browser, w, cx),
                ));
        }
        top = top
            .child(button(
                "share",
                "upload",
                "Share or copy",
                c,
                cx,
                |t, _, _| t.popup(Menu::Share),
            ))
            .child(button(
                "panels",
                "list-tree",
                "Open a panel",
                c,
                cx,
                |t, _, _| t.popup(Menu::Panels),
            ));
        pane = pane.child(top);
        if !new {
            pane = pane.child(line(c).bg(rgb(if self.prefs().light {
                c.border
            } else {
                0x3c3c3d
            })))
        }
        if self.finder.place == Some(find_chat::Where::Chat) {
            pane = pane.child(self.finder_bar(width, c, cx))
        }
        if let Some(issue) = self.session.banner.as_deref().or(chat.notice.as_deref()) {
            pane = pane.child(
                row()
                    .w_full()
                    .py(px(9.))
                    .px(px(14.))
                    .bg(rgb(c.raised))
                    .gap(px(8.))
                    .flex_shrink_0()
                    .child(icon("circle-alert", 16., c.bad))
                    .child(
                        div()
                            .id("notice")
                            .max_h(px(108.))
                            .overflow_y_scroll()
                            .flex_1()
                            .text_size(px(13. * z))
                            .child(issue.to_owned()),
                    )
                    .when(self.session.offline, |s| {
                        s.child(pill("reconnect", "Retry", true, c, cx, |t, w, cx| {
                            t.reconnect(w, cx)
                        }))
                    })
                    .child(button("dismiss-error", "x", "Dismiss", c, cx, |t, _, _| {
                        t.session.banner = None;
                        t.session.chat_mut().notice = None
                    })),
            )
        }
        if chat.temporary.is_some() {
            pane = pane.child(
                row()
                    .w_full()
                    .gap(px(8.))
                    .h(px(35.))
                    .flex_shrink_0()
                    .px(px(14.))
                    .text_color(rgb(c.muted))
                    .child(icon("message-circle-dashed", 15., c.muted))
                    .child(
                        label("Temporary · Chat and draft won’t be saved to history.")
                            .flex_1()
                            .text_size(px(12.5)),
                    )
                    .child(button(
                        "close-temp",
                        "x",
                        "Close this chat",
                        c,
                        cx,
                        |t, w, cx| t.request_temp_close(&t.chat().draft_id.clone(), w, cx),
                    )),
            );
        }
        if new {
            let project = &chat.info.cwd;
            let project_name = if project.is_empty() {
                "Choose project".to_string()
            } else {
                self.session.projects.label(project)
            };
            let checkout = self.branch_button(body_w, c, cx);
            let project_max = if checkout.is_some() {
                body_w * 0.42
            } else {
                body_w * 0.58
            };
            let h = self.last_bounds.1;
            let occupied = chat.draft.text.lines().count() > 5
                || chat.draft.text.len() > 320
                || !chat.draft.files.is_empty();
            return pane.child(
                col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .pb(px(if h < 530. { 5. } else { 38. }))
                    .overflow_hidden()
                    .when(h > 475. || !occupied, |v| {
                        v.child(self.welcome(
                            body_w,
                            (!project.is_empty()).then_some(project_name.clone()),
                            cx,
                        ))
                    })
                    .child(self.composer(body_w, cx))
                    .child(
                        row()
                            .mt(px(8.))
                            .w(px(body_w))
                            .gap(px(5.))
                            .pl(px(3.))
                            .child(
                                tile("project-picker", cx, |t, w, cx| {
                                    t.show_modal(Modal::Project, w, cx)
                                })
                                .h(px(30.))
                                .max_w(px(project_max))
                                .px(px(7.))
                                .rounded_md()
                                .gap(px(7.))
                                .text_color(rgb(c.muted))
                                .hover(move |s| s.bg(rgb(c.hover)))
                                .child(icon("folder", 14., c.muted))
                                .child(label(project_name).text_size(px(13. * z)))
                                .child(icon(
                                    "chevron-down",
                                    12.,
                                    c.muted,
                                )),
                            )
                            .child(space())
                            .children(checkout)
                            .child(
                                tile("where", cx, |t, _, _| t.popup(Menu::Location))
                                    .tooltip(|w, cx| {
                                        Tooltip::new("Choose where to run this chat").build(w, cx)
                                    })
                                    .gap(px(6.))
                                    .h(px(28.))
                                    .rounded_md()
                                    .px(px(6.))
                                    .hover(move |s| s.bg(rgb(c.hover)))
                                    .child(icon("monitor", 14., c.muted))
                                    .child(
                                        label("Local")
                                            .text_size(px(13. * z))
                                            .text_color(rgb(c.muted)),
                                    ),
                            ),
                    ),
            );
        }
        let mut timeline = col()
            .id("timeline")
            .w_full()
            .flex_1()
            .items_center()
            .overflow_y_scroll()
            .track_scroll(&self.chat_scroll)
            .on_scroll(cx.listener(|t, e: &ScrollEvent, w, cx| {
                t.width_anchor = None;
                if e.delta.pixel_delta(px(20.)).y > px(0.) {
                    t.session.chat_mut().auto_scroll = false
                }
                let weak = cx.weak_entity();
                w.on_next_frame(move |_, cx| {
                    let _ = weak.update(cx, |t, cx| {
                        t.session.chat_mut().auto_scroll = t.at_end();
                        cx.notify()
                    });
                });
            }))
            .pt(px(14.))
            .pb(px(18.));
        let start = chat.messages.len().saturating_sub(self.visible_messages);
        if chat.loading {
            timeline = timeline.child(
                label("Loading messages…")
                    .text_size(px(13.))
                    .text_color(rgb(c.muted))
                    .flex_shrink_0()
                    .mb(px(16.)),
            )
        } else if chat.older.is_some() || start > 0 {
            timeline = timeline.child(
                pill(
                    "more-messages",
                    "Load earlier messages",
                    false,
                    c,
                    cx,
                    move |t, _, _| t.load_earlier(start),
                )
                .mb(px(20.)),
            )
        } else if !chat.loaded {
            timeline = timeline.child(pill(
                "retry-history",
                "Reload history",
                false,
                c,
                cx,
                |t, _, _| t.session.history(false),
            ))
        }
        for range in timeline_runs(&chat.messages, start, self.prefs().show_work) {
            let ix = range.start;
            let found =
                self.finder.place == Some(find_chat::Where::Chat)
                    && self.session.found.active().is_some_and(|hit| {
                        chat.messages[range.clone()].iter().any(|m| m.id == hit.id)
                    });
            let row = if !chat.messages[ix].questions.is_empty()
                || !chat.messages[ix].replies.is_empty()
            {
                self.question_message(&chat.messages[ix], ix, body_w - 22., cx)
            } else if !chat.messages[ix].workers.is_empty() {
                self.worker_message(&chat.messages[ix], ix, body_w - 22., cx)
            } else if let Some(edits) = chat.messages[ix].edits.as_deref() {
                self.edit_message(&chat.messages[ix], edits, ix, body_w - 22., cx)
            } else if chat.messages[ix].command.is_some() {
                self.commands(range, body_w - 22., cx)
            } else {
                self.message(&chat.messages[ix], ix, body_w - 22., w, cx)
            };
            timeline = timeline.child(row.when(found, |s| {
                s.relative().child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(-10.))
                        .w(px(3.))
                        .bg(rgb(0xdd993b))
                        .rounded_full(),
                )
            }));
        }
        if chat.turn.is_some()
            && chat.requests.is_empty()
            && chat.messages.last().is_none_or(|m| m.role == Role::User)
        {
            timeline = timeline.child(self.thinking(body_w - 22., w))
        }
        if let Some(draft) = &chat.sending
            && chat.answers.sending.is_empty()
        {
            let m = Message::new("sending", Role::User, &draft.text);
            timeline = timeline.child(self.message(&m, usize::MAX - 1, body_w - 22., w, cx))
        }
        let earlier = self.earlier_results(body_w - 22., c);
        let rail = earlier.is_none();
        let surface =
            col().flex_1().w_full().relative().child(
                earlier.unwrap_or_else(|| col().flex_1().relative().w_full().child(timeline)),
            );
        let view = cx.weak_entity();
        let finish = |bottom: Div| {
            pane.child(surface.child(bottom).when(rail, |s| {
                s.child(scroll::rail(
                    "main-scrollbar",
                    &self.chat_scroll,
                    true,
                    self.prefs().light,
                    Some(view),
                ))
            }))
        };
        let lift = self.motion.composer_offset * ((self.last_bounds.1 - 81.) * 0.5 - 55.).max(0.);
        let mut bottom = col()
            .flex_shrink_0()
            .w_full()
            .items_center()
            .pb(px(15. + lift));
        if !chat.auto_scroll && chat.requests.is_empty() {
            bottom = bottom.child(
                button(
                    "to-bottom",
                    "arrow-down",
                    "Jump to latest",
                    c,
                    cx,
                    |t, _, _| {
                        t.session.chat_mut().auto_scroll = true;
                        t.chat_scroll.scroll_to_bottom()
                    },
                )
                .bg(rgb(c.raised))
                .rounded_full()
                .mb(px(6.)),
            )
        }
        if chat.requests.is_empty()
            && let Some(status) = self.goal_indicator(body_w, cx)
        {
            bottom = bottom.child(status)
        }
        if let Some(q) = chat.requests.front() {
            bottom = bottom.child(self.approval(q, body_w, cx))
        } else if let Some(card) = self.reply_view(body_w, c, cx) {
            bottom = bottom.child(card)
        } else if chat.busy() {
            let seconds = chat.started.map(|x| x.elapsed().as_secs()).unwrap_or(0);
            let duration = if seconds >= 60 {
                format!("{}m {}s", seconds / 60, seconds % 60)
            } else {
                format!("{seconds}s")
            };
            let text = if !self.session.client.writable(&self.session.active) {
                "Working in another window"
            } else if chat.cancel_requested {
                "Stopping"
            } else if chat.turn.is_none() {
                "Starting"
            } else {
                "Working"
            };
            bottom = bottom.child(
                tile("working", cx, |t, _, _| t.popup(Menu::Working))
                    .px(px(11.))
                    .gap(px(8.))
                    .h(px(33.5))
                    .rounded_full()
                    .mb(px(8.))
                    .bg(rgb(if self.prefs().light {
                        c.badge
                    } else {
                        0x353637
                    }))
                    .border_1()
                    .border_color(rgb(c.border))
                    .child(self.pulse(c.purple))
                    .child(
                        label(text)
                            .relative()
                            .top(px(-0.55))
                            .text_size(px(13. * z))
                            .font_weight(FontWeight(450.)),
                    )
                    .child(
                        label(duration)
                            .text_size(px(12.5 * z))
                            .text_color(rgb(c.subtle)),
                    ),
            )
        }
        if chat.requests.is_empty()
            && let Some(queue) = self.queued_messages(body_w, cx)
        {
            bottom = bottom.child(queue)
        }
        if (!chat.requests.is_empty() || self.reply_key().is_some())
            && (self.last_bounds.1 < 540.
                || chat.draft.text.len() > 140
                || chat.draft.text.lines().count() > 2
                || !chat.draft.files.is_empty())
        {
            return finish(
                bottom.child(
                    row()
                        .w(px(body_w))
                        .h(px(30.))
                        .gap(px(6.))
                        .child(
                            label(if chat.draft.empty() {
                                "Waiting for your response"
                            } else {
                                "Your draft is preserved"
                            })
                            .flex_1()
                            .text_size(px(12.5))
                            .text_color(rgb(c.muted)),
                        )
                        .child(button(
                            "prompt-stop",
                            "square",
                            "Stop turn",
                            c,
                            cx,
                            |t, _, _| t.session.stop(t.session.active.clone()),
                        )),
                ),
            );
        }
        finish(bottom.child(self.composer(body_w, cx)))
    }
    fn message(&self, m: &Message, i: usize, width: f32, w: &Win, cx: &mut Cx) -> Div {
        let c = self.colors();
        let z = self.prefs().zoom;
        if let Some(view) = self.revision_view(m, width, cx) {
            return view;
        }
        let group = SharedString::from(format!("bubble-{i}"));
        let inner = col()
            .w(px(width))
            .flex_shrink_0()
            .group(group.clone())
            .text_size(px(14.1 * z))
            .line_height(px(22.75 * z));
        let is_user = m.role == Role::User;
        let mut inner = inner.when(
            matches!(m.role, Role::User | Role::Plan | Role::Agent),
            |v| v.font_family(self.prefs().fonts.body()),
        );
        if !m.images.is_empty() {
            if is_user {
                inner = inner.items_end()
            }
            inner = inner.child(self.media_strip(
                &m.images,
                i,
                if is_user { width * 0.7 } else { width },
                is_user,
                cx,
            ))
        }
        let txt = m.text.clone();
        let id = m.id.clone();
        let open = self.chat().expanded.contains(&id);
        match m.role {
            Role::User => {
                let key = format!("user-expanded/{id}");
                let excerpt = revise::excerpt(
                    &txt,
                    width * 0.70 - 32.,
                    14.1 * z,
                    self.prefs().fonts.body(),
                    w,
                );
                let expanded = self.chat().expanded.contains(&key)
                    || (self.finder.place == Some(find_chat::Where::Chat)
                        && self
                            .session
                            .found
                            .active()
                            .is_some_and(|hit| hit.id == m.id));
                let mut shown =
                    col()
                        .gap(px(7.))
                        .child(if let Some(part) = excerpt.filter(|_| !expanded) {
                            div().child(typography::user_message(
                                ("user-text", i),
                                &format!("{part}…"),
                            ))
                        } else {
                            div().child(typography::user_message(("user-text", i), &txt))
                        });
                if excerpt.is_some() {
                    shown = shown.child(
                        tile(("show-user", i), cx, move |t, _, _| {
                            let expanded = &mut t.session.chat_mut().expanded;
                            if !expanded.remove(&key) {
                                expanded.insert(key.clone());
                            }
                        })
                        .text_size(px(14.1 * z))
                        .gap(px(4.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(if expanded { "Show less" } else { "Show more" })
                        .child(icon(
                            if expanded {
                                "chevron-up"
                            } else {
                                "chevron-down"
                            },
                            13.,
                            0xf5faf6,
                        )),
                    )
                }
                inner = inner.items_end().child(
                    div()
                        .bg(rgb(self.prefs().accent))
                        .text_color(rgb(0xf5faf6))
                        .px(px(16.))
                        .pt(px(10.))
                        .pb(px(10.8))
                        .rounded(px(20.))
                        .max_w(px(width * 0.70))
                        .min_w(px(24.))
                        .child(shown),
                )
            }
            Role::Agent | Role::Plan => {
                let tx = self.browser.events.clone();
                let source_key = self.session.active.clone();
                let source = TextView::markdown(
                    SharedString::from(format!("answer-{}-{i}", self.session.active)),
                    txt.clone(),
                )
                .selectable(true)
                .scrollable(false)
                .code_block_actions(move |block, _, _| {
                    let text = block.code();
                    row()
                        .id(("copy-code", i))
                        .cursor_pointer()
                        .size(px(26.))
                        .rounded_md()
                        .justify_center()
                        .hover(move |s| s.bg(rgb(c.badge)))
                        .child(icon("copy", 14., c.subtle))
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            clipboard(text.to_string(), cx)
                        })
                        .tooltip(|w, cx| Tooltip::new("Copy code").build(w, cx))
                })
                .when(!self.motion.reduced, |v| {
                    v.motion(
                        gpui_component::text::TextViewMotion::default()
                            .with_stream_fade(Duration::from_millis(
                                crate::motion::STREAM.duration() as u64,
                            ))
                            .with_stream_fade_easing(gpui_base::Easing::EaseOut),
                    )
                })
                .on_link_click(move |href, _, _, _| {
                    if browser::allowed(href.as_ref()) {
                        let _ = tx.try_send(WebEvent::New(href.to_string()));
                    } else {
                        let _ =
                            tx.try_send(WebEvent::LocalLink(source_key.clone(), href.to_string()));
                    }
                });
                if m.role == Role::Plan {
                    let id = m.id.clone();
                    let can_apply = self.session.stored()
                        && !self.chat().busy()
                        && !self.chat().loading
                        && !self.chat().info.archived
                        && self.session.ready
                        && !m.running;
                    let mut card = col()
                        .w_full()
                        .gap(px(11.))
                        .px(px(15.))
                        .py(px(14.))
                        .rounded(px(15.))
                        .bg(rgb(c.raised))
                        .border_1()
                        .border_color(rgb(c.badge))
                        .child(
                            row()
                                .gap(px(8.))
                                .text_size(px(13.))
                                .text_color(rgb(c.muted))
                                .child(icon("list-checks", 15., c.muted))
                                .child("Plan"),
                        )
                        .child(div().w_full().child(source));
                    if can_apply {
                        card = card.child(
                            row().justify_end().child(
                                tile(("approve-plan", i), cx, move |t, w, cx| {
                                    t.show_plan(id.clone(), w, cx)
                                })
                                .rounded_full()
                                .px(px(14.))
                                .h(px(31.))
                                .text_size(px(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .bg(rgb(c.fg))
                                .text_color(rgb(c.bg))
                                .hover(|s| s.opacity(0.85))
                                .child("Implement plan"),
                            ),
                        )
                    }
                    inner = inner.child(card)
                } else {
                    inner = inner.child(div().w_full().child(source));
                    if let Some(files) = self.outputs(m, i, width, cx) {
                        inner = inner.child(files)
                    }
                }
            }
            Role::Info | Role::Error => {
                return inner.mb(px(15.)).child(
                    div()
                        .text_color(rgb(if m.role == Role::Error {
                            c.bad
                        } else {
                            c.muted
                        }))
                        .text_size(px(13. * z))
                        .child(txt),
                );
            }
            Role::Tool | Role::Reasoning => {
                let (name, text) = if m.role == Role::Reasoning {
                    ("brain", "Thinking".to_owned())
                } else if txt.starts_with("Edited") || txt.starts_with("Editing") {
                    ("file-pen-line", txt)
                } else if txt.starts_with("Search") {
                    ("search", txt)
                } else if txt.starts_with("Open") {
                    ("globe", txt)
                } else if txt.starts_with("Wait") {
                    ("clock", txt)
                } else if txt.starts_with("Viewed") {
                    ("image", txt)
                } else if m.sources.as_ref().is_some_and(|r| r.tool.is_some())
                    || txt.starts_with("Used")
                {
                    ("blocks", txt)
                } else {
                    ("square-terminal", txt)
                };
                let detail = if m.role == Role::Reasoning {
                    m.text.clone()
                } else {
                    m.detail.clone()
                };
                let compact = self.prefs().compact_tools;
                let tint = if m.failed {
                    c.bad
                } else if m.running {
                    c.subtle
                } else {
                    c.muted
                };
                let mut wrap = inner.px(px(1.)).mb(px(14. * z)).child(
                    tile(("tool", i), cx, move |t, _, _| {
                        let set = &mut t.session.chat_mut().expanded;
                        if !set.remove(&id) {
                            set.insert(id.clone());
                        }
                    })
                    .w_full()
                    .h(px(24. * z))
                    .gap(px(9.))
                    .text_color(rgb(tint))
                    .hover(move |s| s.text_color(rgb(c.fg)))
                    .child(icon(name, 14., tint))
                    .child(label(text).flex_1().text_size(px(14. * z)))
                    .child(
                        div()
                            .opacity(if open { 1. } else { 0. })
                            .group_hover(group, |s| s.opacity(1.))
                            .child(icon(
                                if open { "chevron-up" } else { "chevron-down" },
                                13.,
                                c.muted,
                            )),
                    ),
                );
                if (open == compact) && !detail.is_empty() {
                    let copy = detail.clone();
                    wrap = wrap.child(
                        col()
                            .w_full()
                            .bg(rgb(c.raised))
                            .border_1()
                            .border_color(rgb(c.border))
                            .rounded(px(10.))
                            .mt(px(6.))
                            .py(px(6.))
                            .child(
                                row()
                                    .px(px(8.))
                                    .child(
                                        label("Details")
                                            .text_size(px(12.))
                                            .text_color(rgb(c.muted)),
                                    )
                                    .child(space())
                                    .child(
                                        tile(("copy-tool", i), cx, move |_, _, cx| {
                                            clipboard(copy.clone(), cx)
                                        })
                                        .child(icon("copy", 13., c.muted)),
                                    ),
                            )
                            .child(
                                div()
                                    .id(("tool-body", i))
                                    .max_h(px(295.))
                                    .overflow_y_scroll()
                                    .px(px(10.))
                                    .py(px(5.))
                                    .font_family(self.prefs().fonts.mono())
                                    .text_size(px(12.5 * z * self.prefs().fonts.scale()))
                                    .line_height(px(18. * z * self.prefs().fonts.scale()))
                                    .child(gpui_base::SelectableText::new(
                                        ("tool-detail", i),
                                        detail,
                                    )),
                            ),
                    )
                }
                if open == compact
                    && let Some(links) = self.page_results(m, i, c, cx)
                {
                    wrap = wrap.child(links)
                }
                return wrap;
            }
        }
        let mut actions = row()
            .gap(px(1.))
            .h(px(25.))
            .mt(px(if is_user { 2.2 } else { 3. }))
            .opacity(0.)
            .group_hover(group, |s| s.opacity(1.));
        let copy = txt.clone();
        actions = actions.child(
            tile(("copy-msg", i), cx, move |_, _, cx| {
                clipboard(copy.clone(), cx)
            })
            .size(px(24.))
            .justify_center()
            .rounded_md()
            .hover(move |s| s.bg(rgb(c.raised)))
            .child(icon("copy", 13., c.muted))
            .tooltip(|w, cx| Tooltip::new("Copy message").build(w, cx)),
        );
        if !m.running
            && !self.chat().info.archived
            && self.session.stored()
            && m.id
                .split_once('/')
                .is_some_and(|(turn, _)| Some(turn) != self.chat().turn.as_deref())
        {
            let branch = m.id.clone();
            let tip = if is_user {
                "Edit in a new branch"
            } else {
                "Branch in new chat"
            };
            actions = actions.child(
                tile(("branch-msg", i), cx, move |t, _, _| {
                    t.session.branch(Some(&branch))
                })
                .size(px(24.))
                .rounded_md()
                .justify_center()
                .hover(move |s| s.bg(rgb(c.raised)))
                .child(icon("git-fork", 13., c.muted))
                .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx)),
            )
        }
        if is_user && self.session.editable_message(m) && !self.revision.visible() {
            let mid = m.id.clone();
            actions = actions.child(
                tile(("revise-msg", i), cx, move |t, w, cx| {
                    t.begin_revision(&mid, w, cx)
                })
                .size(px(24.))
                .rounded_md()
                .justify_center()
                .hover(move |s| s.bg(rgb(c.raised)))
                .child(icon("pencil", 13., c.muted))
                .tooltip(|w, cx| Tooltip::new("Edit message").build(w, cx)),
            )
        } else if is_user {
            actions = actions.child(
                tile(("reuse-msg", i), cx, move |t, w, cx| {
                    t.insert_text(txt.clone(), w, cx)
                })
                .size(px(24.))
                .rounded_md()
                .justify_center()
                .hover(move |s| s.bg(rgb(c.raised)))
                .child(icon("pencil", 13., c.muted))
                .tooltip(|w, cx| Tooltip::new("Reuse in composer").build(w, cx)),
            )
        }
        inner
            .child(actions)
            .mb(px(if is_user { 17.29 } else { 6. }))
    }

    fn composer(&self, width: f32, cx: &mut Cx) -> Div {
        let c = self.colors();
        let z = self.prefs().zoom;
        let chat = self.chat();
        let mut compose = col()
            .w(px(width))
            .flex_shrink_0()
            .min_h(px(98.))
            .bg(rgb(c.compose))
            .border_1()
            .border_color(rgb(if self.prefs().light {
                0xd8d8d8
            } else {
                0x3c3c3d
            }))
            .rounded(px(22.))
            .pt(px(11.))
            .pb(px(6.))
            .px(px(8.))
            .when(self.prefs().light, |s| s.shadow_sm());
        if chat.planning == Some(true) {
            compose = compose.child(
                row().w_full().pb(px(6.)).pl(px(4.)).child(
                    tile("exit-planning", cx, |t, w, cx| t.toggle_planning(w, cx))
                        .h(px(25.))
                        .px(px(8.))
                        .rounded(px(7.))
                        .gap(px(6.))
                        .bg(rgb(c.raised))
                        .text_color(rgb(c.purple))
                        .text_size(px(12.5))
                        .hover(move |s| s.bg(rgb(c.badge)))
                        .child(icon("list-checks", 14., c.purple))
                        .child("Plan mode")
                        .child(icon("x", 12., c.muted)),
                ),
            )
        }
        if !chat.draft.files.is_empty() || !chat.draft.skills.is_empty() {
            let mut files = row()
                .id("draft-files")
                .gap(px(6.))
                .overflow_x_scroll()
                .w_full()
                .flex_shrink_0()
                .pb(px(5.));
            for (i, path) in chat.draft.files.iter().enumerate() {
                let path = path.clone();
                let remove = path.clone();
                files = files.child(
                    tile(("attachment", i), cx, move |t, w, cx| {
                        if media::can_preview(&path) {
                            t.show_gallery(vec![picture::Picture::Local(path.clone())], 0, w, cx)
                        } else {
                            t.target = path.clone();
                            t.popup(Menu::Attachment)
                        }
                    })
                    .flex_shrink_0()
                    .max_w(px(220.))
                    .rounded(px(9.))
                    .h(px(32.))
                    .bg(rgb(c.raised))
                    .px(px(8.))
                    .gap(px(7.))
                    .when(media::can_preview(&chat.draft.files[i]), |s| {
                        s.child(
                            img(PathBuf::from(&chat.draft.files[i]))
                                .size(px(24.))
                                .rounded_md()
                                .object_fit(ObjectFit::Cover),
                        )
                    })
                    .when(!media::can_preview(&chat.draft.files[i]), |s| {
                        s.child(icon("paperclip", 13., c.muted))
                    })
                    .child(label(file_name(&chat.draft.files[i])).text_size(px(12.)))
                    .child(
                        tile(("drop-attachment", i), cx, move |t, _, _| {
                            t.session
                                .chat_mut()
                                .draft
                                .files
                                .retain(|item| item != &remove)
                        })
                        .size(px(17.))
                        .flex_shrink_0()
                        .justify_center()
                        .rounded_full()
                        .hover(move |s| s.bg(rgb(c.badge)))
                        .child(icon("x", 13., c.muted)),
                    ),
                )
            }
            for (i, (name, _)) in chat.draft.skills.iter().enumerate() {
                files = files.child(
                    tile(("skill", i), cx, move |t, _, _| {
                        t.session.chat_mut().draft.skills.remove(i);
                    })
                    .flex_shrink_0()
                    .rounded(px(9.))
                    .h(px(32.))
                    .bg(rgb(c.raised))
                    .px(px(8.))
                    .gap(px(7.))
                    .child(icon("blocks", 13., c.purple))
                    .child(label(name.clone()).text_size(px(12.)))
                    .child(icon("x", 13., c.muted)),
                )
            }
            compose = compose.child(files)
        }
        compose = compose.child(
            div()
                .relative()
                .w_full()
                .min_h(px(48.))
                .flex_shrink_0()
                .child(
                    self.with_file_paste(Textarea::new(&self.editor).xsmall(), cx)
                        .appearance(false)
                        .bordered(false)
                        .aria_label("Work with Codex")
                        .text_size(px(13.96 * z))
                        .line_height(px(22. * z))
                        .pl(px(0.3))
                        .pr(px(1.7))
                        .pt(px(0.8))
                        .pb(px(3.2)),
                )
                .children(self.prediction_view(width, c, cx)),
        );
        if self.dictation.active() {
            return compose.child(self.voice_controls(width, cx));
        }
        let shield = match chat.access {
            Access::Workspace => "shield-check",
            Access::ReadOnly => "shield",
            Access::Full => "composer-shield",
        };
        let shield_color = match chat.access {
            Access::Full => {
                if self.prefs().light {
                    0xd65a07
                } else {
                    0xe45324
                }
            }
            _ => c.subtle,
        };
        let model = self
            .session
            .model()
            .filter(|m| m.id == chat.info.model)
            .map(|m| m.label.clone())
            .unwrap_or_else(|| display_model(&chat.info.model));
        let effort = effort_label(&chat.info.effort);
        let active = !chat.draft.empty();
        let stop = chat.busy() && (!active || chat.sending.is_some());
        let follow = chat.turn.is_some() && active && !stop;
        let queue = self.prefs().queue_default && chat.temporary.is_none();
        let mut controls = row().w_full().h(px(31.)).flex_shrink_0().gap(px(1.));
        controls = controls
            .child(
                button(
                    "add",
                    "composer-add",
                    "Add files and tools",
                    c,
                    cx,
                    |t, _, _| t.popup(Menu::Add),
                )
                .text_color(rgb(c.fg))
                .rounded_full(),
            )
            .child(
                tile("access", cx, |t, _, _| t.popup(Menu::Access))
                    .rounded_full()
                    .px(px(7.2))
                    .h(px(28.))
                    .gap(px(6.))
                    .flex_shrink_0()
                    .hover(move |s| s.bg(rgb(c.badge)))
                    .child(icon(shield, 14.8, shield_color))
                    .when(width > 595., |s| {
                        s.child(
                            label(chat.access.title())
                                .text_size(px(12. * z))
                                .text_color(rgb(shield_color)),
                        )
                        .child(icon("chevron-down", 11., c.muted))
                    })
                    .tooltip(|w, cx| Tooltip::new("Permissions").build(w, cx)),
            );
        controls = controls.child(space());
        if width > 315. && self.prefs().show_context && chat.usage.1 > 0 {
            controls = controls.child(self.context_indicator(c, cx).mr(px(2.2)))
        }
        if self.session.tier().is_some_and(|tier| tier.id != "default") {
            let tip = format!("Speed · {}", self.session.speed_label());
            controls = controls.child(
                button("tier", "zap", tip, c, cx, |t, _, _| t.popup(Menu::Speed)).size(px(23.)),
            )
        }
        controls = controls
            .child(
                tile("model", cx, |t, _, _| t.popup(Menu::Models))
                    .h(px(28.))
                    .min_w_0()
                    .rounded_md()
                    .pl(px(5.))
                    .pr(px(2.))
                    .hover(move |s| s.bg(rgb(c.badge)))
                    .child(
                        label(model)
                            .relative()
                            .left(px(-0.1))
                            .text_color(rgb(c.strong()))
                            .font_weight(FontWeight(478.))
                            .text_size(px(13.12 * z)),
                    )
                    .tooltip(|w, cx| Tooltip::new("Model").build(w, cx)),
            )
            .child(
                tile("effort", cx, |t, _, _| t.popup(Menu::Effort))
                    .h(px(28.))
                    .rounded_md()
                    .pr(px(16.5))
                    .pl(px(0.))
                    .gap(px(4.))
                    .min_w_0()
                    .hover(move |s| s.bg(rgb(c.badge)))
                    .child(
                        label(effort)
                            .text_size(px(12.8 * z))
                            .font_weight(FontWeight(410.))
                            .text_color(rgb(if chat.info.effort == "persistent" {
                                if self.prefs().light {
                                    c.purple
                                } else {
                                    0xbe95fa
                                }
                            } else {
                                c.subtle
                            })),
                    )
                    .when(width > 420., |s| {
                        s.child(icon("chevron-down", 12., c.muted))
                    })
                    .tooltip(|w, cx| Tooltip::new("Reasoning effort").build(w, cx)),
            )
            .when(!follow, |s| {
                s.child(
                    button(
                        "dictate",
                        "composer-mic",
                        self.hint("Dictate  Ctrl+Shift+D"),
                        c,
                        cx,
                        Self::dictate,
                    )
                    .rounded_full()
                    .text_color(rgb(c.fg)),
                )
            })
            .when(follow && chat.temporary.is_none(), |s| {
                let help = if queue {
                    format!("Steer now  {}", self.queue_shortcut())
                } else {
                    format!("Queue follow-up  {}", self.queue_shortcut())
                };
                s.child(
                    tile("alternate-send", cx, |t, w, cx| t.alternate_send(w, cx))
                        .size(px(28.))
                        .justify_center()
                        .flex_shrink_0()
                        .rounded_full()
                        .hover(move |s| s.bg(rgb(c.selected)))
                        .child(icon(if queue { "arrow-up" } else { "clock" }, 15., c.fg))
                        .tooltip(move |w, cx| Tooltip::new(help.clone()).build(w, cx)),
                )
            })
            .child(
                tile("submit", cx, move |t, w, cx| {
                    if stop {
                        t.session.stop(t.session.active.clone())
                    } else {
                        t.send(w, cx)
                    }
                })
                .size(px(28.))
                .ml(px(6.5))
                .mr(px(-0.8))
                .rounded_full()
                .flex_shrink_0()
                .justify_center()
                .bg(rgb(if active || stop { c.strong() } else { c.muted }))
                .hover(|s| s.opacity(0.85))
                .when(stop, |s| {
                    s.child(div().size(px(9.)).rounded(px(1.3)).bg(rgb(c.raised)))
                })
                .when(!stop, |s| {
                    s.child(icon(
                        if follow && queue { "clock" } else { "arrow-up" },
                        17.,
                        c.bg,
                    ))
                })
                .tooltip(move |w, cx| {
                    Tooltip::new(if stop {
                        "Stop  Esc"
                    } else if follow && queue {
                        "Queue follow-up"
                    } else if follow {
                        "Steer now"
                    } else {
                        "Send"
                    })
                    .build(w, cx)
                }),
            );
        let mut wrap = col()
            .relative()
            .w(px(width))
            .flex_shrink_0()
            .child(compose.child(controls));
        if let Some(suggestions) = self.suggestions(width, cx) {
            wrap = wrap.child(suggestions)
        }
        wrap
    }
}
