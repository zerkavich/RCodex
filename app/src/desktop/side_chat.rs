//! An independent right-hand conversation, scoped by its parent's thread ID.
//! The UI follows a stable draft identifier through the first server response.
use super::*;
use crate::model::Role;
use gpui_component::Sizable;
pub(super) struct SidePane {
    pub slot: String,
    pub input: Entity<TextareaState>,
    pub(super) scroll: ScrollHandle,
    tabs: ScrollHandle,
    revision: u64,
    loaded: u64,
}
impl SidePane {
    pub fn new(w: &mut Win, cx: &mut Cx, enter: bool) -> Self {
        Self {
            slot: String::new(),
            input: cx.new(|c| {
                TextareaState::new(w, c)
                    .placeholder(tr("Ask a follow-up"))
                    .auto_grow(1, 6)
                    .submit_on_enter(enter)
            }),
            scroll: ScrollHandle::new(),
            tabs: ScrollHandle::new(),
            revision: 0,
            loaded: 0,
        }
    }
}
impl Desktop {
    pub(super) fn temporary_chat(&mut self, w: &mut Win, cx: &mut Cx) {
        self.prev_scroll();
        self.home = Default::default();
        self.session.new_temporary();
        self.changed_thread(w, cx)
    }
    pub(super) fn show_side_chat(&mut self, new: bool, w: &mut Win, cx: &mut Cx) {
        self.menu = None;
        self.clear_modal();
        self.complete.close();
        if !new && self.side_thread().is_some() {
            let slot = self.side.slot.clone();
            self.select_side(&slot, w, cx);
            return;
        }
        if let Some(slot) = self.session.side_chat(new) {
            self.select_side(&slot, w, cx)
        }
        cx.notify()
    }
    pub(super) fn side_thread(&self) -> Option<(&str, &Chat)> {
        self.session
            .temporary_slot(&self.side.slot)
            .filter(|(_, c)| c.side_parent() == Some(self.session.active.as_str()))
    }
    fn side_tabs(&self) -> Vec<(u32, String, String, bool)> {
        let mut all = self
            .session
            .chats
            .values()
            .filter_map(|c| match &c.temporary {
                Some(Temporary::Side { parent, number }) if parent == &self.session.active => {
                    Some((
                        *number,
                        c.draft_id.clone(),
                        c.info.title.clone(),
                        c.unread || !c.requests.is_empty(),
                    ))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        all.sort_by_key(|v| v.0);
        all
    }
    pub(super) fn select_side(&mut self, slot: &str, w: &mut Win, cx: &mut Cx) {
        let Some((_, chat)) = self.session.temporary_slot(slot) else {
            return;
        };
        if chat.side_parent() != Some(self.session.active.as_str()) {
            return;
        }
        self.panel = Some(Panel::Side);
        self.web_zoom = false;
        self.motion.drawer_open = false;
        self.side.slot = slot.to_owned();
        self.side.loaded = u64::MAX;
        self.side.revision = u64::MAX;
        self.side.scroll = ScrollHandle::new();
        self.side.scroll.scroll_to_bottom();
        self.update_side(w, cx);
        if let Some(i) = self.side_tabs().iter().position(|(_, s, _, _)| s == slot) {
            self.side.tabs.scroll_to_item(i)
        }
        self.side.input.update(cx, |s, c| s.focus(w, c));
        cx.notify()
    }
    pub(super) fn clear_side(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.panel == Some(Panel::Side) {
            self.panel = None
        }
        if !self.side.slot.is_empty() {
            self.side.slot.clear();
            self.side.scroll = ScrollHandle::new();
            self.side.tabs = ScrollHandle::new();
            self.side.input.update(cx, |s, c| s.set_value("", w, c))
        }
    }
    pub(super) fn update_side(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.panel != Some(Panel::Side) {
            return;
        }
        let parent = &self.session.active;
        let Some(chat) = self
            .session
            .chats
            .values_mut()
            .find(|c| c.draft_id == self.side.slot && c.side_parent() == Some(parent))
        else {
            self.clear_side(w, cx);
            return;
        };
        chat.unread = false;
        if self.side.loaded != chat.draft_version {
            self.side.loaded = chat.draft_version;
            let text = chat.draft.text.clone();
            let submit = self.session.prefs.enter_submits(&text);
            self.side.input.update(cx, |s, c| {
                let n = text.len();
                s.set_submit_on_enter(submit, c);
                s.set_value(text, w, c);
                s.set_selected_range(n..n, c)
            })
        }
        if self.side.revision != chat.timeline_revision {
            let at_end =
                f32::from(self.side.scroll.max_offset().y + self.side.scroll.offset().y) < 42.;
            if at_end {
                self.side.scroll.scroll_to_bottom()
            }
            self.side.revision = chat.timeline_revision
        }
    }
    pub(super) fn side_input(&mut self, text: String) {
        if self.panel == Some(Panel::Side)
            && let Some(chat) = self.session.chats.values_mut().find(|c| {
                c.draft_id == self.side.slot
                    && c.side_parent() == Some(self.session.active.as_str())
            })
        {
            chat.draft.text = text
        }
    }
    fn side_main(&mut self, w: &mut Win, cx: &mut Cx) {
        if let Some((key, _)) = self.side_thread() {
            self.switch(key.to_owned(), w, cx)
        }
    }
    pub(super) fn send_side(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.panel != Some(Panel::Side) || self.modal.is_some() || self.menu.is_some() {
            return;
        }
        self.side_input(self.side.input.read(cx).value().to_string());
        self.session.submit_side(&self.side.slot);
        self.update_side(w, cx);
        self.side.scroll.scroll_to_bottom();
        self.side.input.update(cx, |s, c| s.focus(w, c));
        cx.notify()
    }
    pub(super) fn side_escape(&mut self, w: &mut Win, cx: &mut Cx) {
        if let Some((id, c)) = self.side_thread()
            && c.busy()
        {
            self.session.stop(id.to_owned())
        } else {
            self.close_panel(w, cx)
        }
    }
    pub(super) fn request_temp_close(&mut self, slot: &str, w: &mut Win, cx: &mut Cx) {
        let Some((_, chat)) = self.session.temporary_slot(slot) else {
            return;
        };
        if chat.busy() || !chat.requests.is_empty() {
            self.session.banner = Some("Finish or stop this conversation before closing.".into());
            return;
        }
        self.target = slot.into();
        if chat.messages.is_empty() && chat.draft.empty() {
            self.confirm_temp_close(w, cx)
        } else {
            self.show_modal(Modal::CloseTemporary, w, cx)
        }
    }
    pub(super) fn confirm_temp_close(&mut self, w: &mut Win, cx: &mut Cx) {
        let slot = self.target.clone();
        let primary = self.chat().draft_id == slot;
        if primary {
            self.prev_scroll()
        }
        self.clear_modal();
        self.menu = None;
        if self.session.release_temporary(&slot) {
            if primary {
                self.changed_thread(w, cx)
            } else if self.side.slot == slot {
                self.clear_side(w, cx);
                if let Some((_, other, _, _)) = self.side_tabs().last() {
                    self.select_side(other, w, cx)
                } else {
                    self.close_panel(w, cx)
                }
            } else {
                self.focus_editor(w, cx)
            }
        }
        cx.notify()
    }
    pub(super) fn side_header(&self, c: Colors, cx: &mut Cx) -> Div {
        let mut tabs = row()
            .id("side-tabs")
            .flex_initial()
            .min_w_0()
            .gap(px(3.))
            .overflow_x_scroll()
            .track_scroll(&self.side.tabs);
        for (i, slot, title, unread) in self.side_tabs() {
            let current = slot == self.side.slot;
            let selected = slot.clone();
            tabs = tabs.child(
                tile(("side-tab", i as usize), cx, move |t, w, cx| {
                    t.select_side(&selected, w, cx)
                })
                .flex_shrink_0()
                .h(px(29.))
                .gap(px(6.))
                .pl(px(9.))
                .pr(px(4.))
                .rounded(px(9.))
                .when(current, |s| s.bg(rgb(c.raised)))
                .when(!current, |s| s.hover(move |s| s.bg(rgb(c.hover))))
                .child(icon("messages-square", 14., c.subtle))
                .child(label(title).text_size(px(13.)))
                .when(unread, |s| {
                    s.child(div().size(px(6.)).rounded_full().bg(rgb(c.good)))
                })
                .child(
                    tile(("side-end", i as usize), cx, move |t, w, cx| {
                        t.request_temp_close(&slot, w, cx)
                    })
                    .size(px(20.))
                    .rounded(px(5.))
                    .justify_center()
                    .hover(move |s| s.bg(rgb(c.badge)))
                    .child(icon("x", 12., c.muted))
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(tr("Close side chat"), None, c, c.bg == 0xffffff, w, cx)),
                ),
            )
        }
        row()
            .flex_1()
            .min_w_0()
            .gap(px(4.))
            .child(tabs)
            .child(button(
                "side-new",
                "plus",
                "New side chat",
                c,
                cx,
                |t, w, cx| t.show_side_chat(true, w, cx),
            ))
            .child(space())
            .child(button(
                "side-primary",
                "arrow-up-left",
                "Open in main view",
                c,
                cx,
                Self::side_main,
            ))
    }
    pub(super) fn add_side_answer(&mut self, slot: &str, id: &str, w: &mut Win, cx: &mut Cx) {
        let Some((_, chat)) = self.side_thread().filter(|(_, chat)| chat.draft_id == slot) else {
            return;
        };
        let Some(message) = chat
            .messages
            .iter()
            .find(|m| m.id == id && matches!(m.role, Role::Agent | Role::Plan))
        else {
            return;
        };
        let text = message.text.clone();
        if text.is_empty() {
            return;
        }
        if self.last_bounds.0 < 700. {
            self.close_panel(w, cx)
        } else {
            self.web_zoom = false
        }
        let main = self.session.chat_mut();
        if !main.draft.text.is_empty() {
            main.draft.text.push_str("\n\n")
        }
        main.draft.text.push_str(&text);
        main.draft_version += 1;
        self.sync_editor(w, cx);
        self.focus_editor(w, cx);
        cx.notify()
    }
    pub(super) fn side_view(&self, width: f32, c: Colors, w: &Win, cx: &mut Cx) -> Div {
        let Some((key, chat)) = self.side_thread() else {
            return col().flex_1();
        };
        let id = key.to_owned();
        let slot = chat.draft_id.clone();
        let z = self.prefs().zoom;
        let body = (width - 36.).clamp(160., 700.);
        let mut stream = col()
            .id("side-stream")
            .flex_1()
            .w_full()
            .items_center()
            .overflow_y_scroll()
            .track_scroll(&self.side.scroll)
            .py(px(19.))
            .gap(px(20.))
            .text_size(px(14.25 * z))
            .line_height(px(22.75 * z));
        if chat.messages.is_empty() && !chat.busy() {
            stream = stream
                .child(space())
                .child(
                    col()
                        .w(px(body.min(325.)))
                        .px(px(6.))
                        .gap(px(7.))
                        .items_center()
                        .child(icon("messages-square", 25., c.muted))
                        .child(
                            label(tr("Side chat"))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(19.)),
                        )
                        .child(
                            div()
                                .text_center()
                                .text_color(rgb(c.muted))
                                .text_size(px(14.))
                                .child(tr("Ask a follow-up here without interrupting the main chat.")),
                        ),
                )
                .child(space())
        }
        let start = chat.messages.len().saturating_sub(chat.visible_messages);
        if start > 0 {
            let slot = slot.clone();
            stream = stream.child(pill(
                "side-earlier",
                tr("Load earlier messages"),
                false,
                c,
                cx,
                move |t, _, _| {
                    if let Some(c) = t.session.chats.values_mut().find(|c| c.draft_id == slot) {
                        c.visible_messages += 80
                    }
                },
            ))
        }
        for (i, m) in chat.messages.iter().enumerate().skip(start) {
            if m.text.is_empty() {
                continue;
            }
            let mut body_row = col().w(px(body)).flex_shrink_0();
            match m.role {
                Role::User => {
                    body_row = body_row.items_end().child(
                        div()
                            .rounded(px(19.))
                            .bg(rgb(self.prefs().accent))
                            .text_color(rgb(0xf5faf6))
                            .px(px(16.))
                            .py(px(10.))
                            .max_w(px(body * 0.74))
                            .child(typography::user_message_with_swatches(
                                i.wrapping_add(1_000_000),
                                &m.text,
                                self.prefs().zoom,
                                self.prefs().light,
                                0xf5faf6,
                                self.prefs().fonts.mono(),
                                |_| Vec::new(),
                            )),
                    )
                }
                Role::Agent | Role::Plan => {
                    let text = m.text.clone();
                    let from = slot.clone();
                    let item = m.id.clone();
                    let tx = self.browser.events.clone();
                    let parent = self.session.active.clone();
                    body_row = body_row
                        .child(
                            chat_markdown_style(
                                TextView::markdown(
                                    SharedString::from(format!("side-{slot}-{i}")),
                                    text.clone(),
                                )
                                .selectable(true)
                                .scrollable(false),
                                c,
                                self.prefs().zoom,
                                self.prefs().light,
                            )
                            .when(!self.motion.reduced, |v| {
                                v.motion(
                                    gpui_component::text::TextViewMotion::default()
                                        .with_stream_fade(Duration::from_millis(
                                            crate::motion::STREAM.duration() as u64,
                                        ))
                                        .with_stream_fade_easing(gpui_base::Easing::EaseOut),
                                )
                            })
                            .plugin(super::conversation::HexColorSwatches::new(
                                c,
                                self.prefs().zoom,
                                self.prefs().light,
                                self.prefs().fonts.mono(),
                            ))
                            .on_link_click(move |href, _, _, _| {
                                if browser::allowed(href.as_ref()) {
                                    let _ = tx.try_send(WebEvent::New(href.to_string()));
                                } else {
                                    let _ = tx.try_send(WebEvent::LocalLink(
                                        parent.clone(),
                                        href.to_string(),
                                    ));
                                }
                            }),
                        )
                        .child(
                            row()
                                .gap(px(6.))
                                .mt(px(5.))
                                .child(
                                    tile(("side-copy", i), cx, move |_, _, cx| {
                                        clipboard(text.clone(), cx)
                                    })
                                    .size(px(23.))
                                    .rounded_md()
                                    .justify_center()
                                    .hover(move |s| s.bg(rgb(c.raised)))
                                    .child(icon("copy", 13., c.muted))
                                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                                    .tooltip(move |w, cx| fast_tooltip(tr("Copy message"), None, c, c.bg == 0xffffff, w, cx)),
                                )
                                .child(
                                    tile(("side-to-chat", i), cx, move |t, w, cx| {
                                        t.add_side_answer(&from, &item, w, cx)
                                    })
                                    .h(px(24.))
                                    .rounded_md()
                                    .gap(px(5.))
                                    .px(px(5.))
                                    .text_color(rgb(c.muted))
                                    .hover(move |s| s.bg(rgb(c.raised)))
                                    .child(icon("corner-up-left", 13., c.muted))
                                    .child(label(tr("Add to chat")).text_size(px(12.5))),
                                ),
                        )
                }
                _ => {
                    if !self.prefs().show_work && matches!(m.role, Role::Tool | Role::Reasoning) {
                        continue;
                    }
                    let expanded = chat.expanded.contains(&m.id);
                    let key = id.clone();
                    let msg = m.id.clone();
                    let color = if m.failed || m.role == Role::Error {
                        c.bad
                    } else {
                        c.muted
                    };
                    body_row = body_row.child(
                        tile(("side-tool", i), cx, move |t, _, _| {
                            if let Some(c) = t.session.chats.get_mut(&key)
                                && !c.expanded.remove(&msg)
                            {
                                c.expanded.insert(msg.clone());
                            }
                        })
                        .w_full()
                        .gap(px(7.))
                        .child(icon("square-terminal", 14., color))
                        .child(label(m.text.clone()).flex_1().text_color(rgb(color)))
                        .when(!m.detail.is_empty(), |s| {
                            s.child(icon(
                                if expanded {
                                    "chevron-up"
                                } else {
                                    "chevron-down"
                                },
                                13.,
                                c.muted,
                            ))
                        }),
                    );
                    if expanded && !m.detail.is_empty() {
                        body_row = body_row.child(
                            div()
                                .id(("side-result", i))
                                .max_h(px(198.))
                                .overflow_y_scroll()
                                .rounded(px(10.))
                                .p(px(10.))
                                .bg(rgb(c.raised))
                                .font_family(self.prefs().fonts.mono())
                                .text_size(px(12.5))
                                .child(gpui_base::SelectableText::new(
                                    ("side-output", i),
                                    m.detail.clone(),
                                )),
                        )
                    }
                }
            }
            stream = stream.child(body_row)
        }
        if chat.busy() && chat.requests.is_empty() {
            stream = stream.child(
                label(tr("Working…"))
                    .text_color(rgb(c.muted))
                    .text_size(px(13.))
                    .flex_shrink_0(),
            )
        }
        let mut view = col().flex_1().items_center().pb(px(15.)).child(
            col()
                .relative()
                .w_full()
                .flex_1()
                .child(stream)
                .child(typography::scrollbar(&self.side.scroll, self.prefs().light)),
        );
        if let Some(error) = &chat.notice {
            view = view.child(
                div()
                    .id("side-error")
                    .w(px(body))
                    .max_h(px(85.))
                    .overflow_y_scroll()
                    .text_size(px(13.))
                    .text_color(rgb(c.bad))
                    .pb(px(8.))
                    .child(error.clone()),
            )
        }
        if !chat.requests.is_empty() {
            return view.child(
                col()
                    .w(px(body))
                    .bg(rgb(c.raised))
                    .rounded(px(16.))
                    .p(px(14.))
                    .gap(px(10.))
                    .child(label(tr("Your input is needed")))
                    .child(pill(
                        "side-respond",
                        "Review request",
                        true,
                        c,
                        cx,
                        Self::side_main,
                    )),
            );
        }
        let stop = chat.busy() && (chat.draft.empty() || chat.sending.is_some());
        let enabled = stop || !chat.draft.empty();
        let model = display_model(&chat.info.model);
        view.child(
            col()
                .w(px(body))
                .flex_shrink_0()
                .min_h(px(94.))
                .rounded(px(20.))
                .bg(rgb(c.compose))
                .border_1()
                .border_color(rgb(if self.prefs().light {
                    c.badge
                } else {
                    composer_border(false, self.side.input.focus_handle(cx).is_focused(w))
                }))
                .px(px(10.))
                .pt(px(9.))
                .pb(px(8.))
                .child(
                    div().min_h(px(44.)).child(
                        Textarea::new(&self.side.input)
                            .xsmall()
                            .appearance(false)
                            .bordered(false)
                            .aria_label(tr("Side chat"))
                            .text_size(px(14.5 * z))
                            .line_height(px(22. * z)),
                    ),
                )
                .child(
                    row()
                        .gap(px(8.))
                        .h(px(31.))
                        .pl(px(4.))
                        .child(icon("shield", 14., c.subtle))
                        .child(
                            label(chat.access.title())
                                .text_size(px(12.))
                                .text_color(rgb(c.subtle)),
                        )
                        .child(space())
                        .child(
                            label(model)
                                .max_w(px(body * 0.42))
                                .text_size(px(12.5))
                                .text_color(rgb(c.fg)),
                        )
                        .child(
                            tile("side-send", cx, move |t, w, cx| {
                                if stop {
                                    t.session.stop(id.clone())
                                } else {
                                    t.send_side(w, cx)
                                }
                            })
                            .size(px(28.))
                            .flex_shrink_0()
                            .rounded_full()
                            .justify_center()
                            .bg(rgb(if enabled {
                                c.fg
                            } else if self.prefs().light {
                                c.muted
                            } else {
                                0x8a8a8a
                            }))
                            .hover(|s| s.opacity(0.85))
                            .when(stop, |s| {
                                s.child(div().size(px(9.)).rounded(px(1.5)).bg(rgb(c.raised)))
                            })
                            .when(!stop, |s| s.child(icon("arrow-up", 17., c.bg)))
                            .tooltip_show_delay(std::time::Duration::from_millis(200))
.tooltip(move |w, cx| fast_tooltip(if stop { tr("Stop") } else { tr("Send") }, None, c, c.bg == 0xffffff, w, cx)),
                        ),
                ),
        )
    }
}
