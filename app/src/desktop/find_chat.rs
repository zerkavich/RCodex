//! Native find toolbar shared by conversations and the review pane.
use super::*;
use crate::model::Role;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Where {
    Chat,
    Diff,
}
pub(super) struct Finder {
    pub input: Entity<InputState>,
    pub place: Option<Where>,
    revision: u64,
    last_shown: u64,
    earlier: ScrollHandle,
}
impl Finder {
    pub fn new(w: &mut Win, cx: &mut Cx) -> Self {
        Self {
            input: cx.new(|c| InputState::new(w, c).placeholder("Search chat…")),
            place: None,
            revision: 0,
            last_shown: 0,
            earlier: ScrollHandle::new(),
        }
    }
}
pub(super) fn mark(active: bool) -> HighlightStyle {
    HighlightStyle {
        color: Some(rgb(0x251700).into()),
        background_color: Some(rgb(if active { 0xffb647 } else { 0xf5dc80 }).into()),
        ..Default::default()
    }
}
impl Desktop {
    pub(super) fn clear_finder(&mut self) {
        if self.finder.place.take().is_some() {
            self.finder.revision += 1;
            self.session.stop_find();
            self.review.clear_search();
        }
    }
    pub(super) fn open_finder(&mut self, diff: bool, w: &mut Win, cx: &mut Cx) {
        self.menu = None;
        self.clear_modal();
        self.stop_finding();
        self.complete.close();
        let place = if diff && self.panel == Some(Panel::Review) {
            Where::Diff
        } else {
            Where::Chat
        };
        if place == Where::Chat {
            self.web_zoom = false;
            if self.last_bounds.0 < 700. {
                self.panel = None
            }
        }
        if self.finder.place != Some(place) {
            self.clear_finder();
            self.finder.place = Some(place);
            self.finder.input.update(cx, |s, c| {
                s.set_placeholder(
                    if place == Where::Chat {
                        "Search chat…"
                    } else {
                        "Search diff…"
                    },
                    w,
                    c,
                );
                s.set_value("", w, c)
            })
        }
        self.finder.input.update(cx, |s, c| {
            s.focus(w, c);
            s.select_all(w, c)
        });
        cx.notify()
    }
    pub(super) fn open_finder_with_term(&mut self, term: String, w: &mut Win, cx: &mut Cx) {
        self.open_finder(false, w, cx);
        if term.trim().is_empty() {
            return;
        }
        self.finder.revision += 1;
        self.finder.input.update(cx, |s, c| {
            s.set_value(term.clone(), w, c);
            s.select_all(w, c)
        });
        self.session.find_in_chat(term);
        self.reveal_result();
        cx.notify()
    }
    pub(super) fn finder_changed(&mut self, term: String, w: &mut Win, cx: &mut Cx) {
        let Some(place) = self.finder.place else {
            return;
        };
        self.finder.revision += 1;
        let revision = self.finder.revision;
        self.session.stop_find();
        if place == Where::Diff {
            self.review.search_diff(term);
            cx.notify();
            return;
        }
        if !term.trim().is_empty() {
            cx.spawn_in(w, async move |weak, ctx| {
                ctx.background_executor()
                    .timer(Duration::from_millis(130))
                    .await;
                let _ = weak.update(ctx, |t, cx| {
                    if t.finder.revision == revision && t.finder.place == Some(Where::Chat) {
                        t.session.find_in_chat(term);
                        cx.notify()
                    }
                });
            })
            .detach()
        }
        cx.notify()
    }
    fn change_hit(&mut self, previous: bool) {
        match self.finder.place {
            Some(Where::Diff) => self.review.move_result(previous),
            Some(Where::Chat) => self.session.move_find(previous),
            None => {}
        }
    }
    fn exit_find(&mut self, w: &mut Win, cx: &mut Cx) {
        self.clear_finder();
        self.focus_editor(w, cx);
        if self.chat().auto_scroll {
            self.chat_scroll.scroll_to_bottom()
        }
        cx.notify()
    }
    pub(super) fn finder_key(&mut self, key: &Keystroke, w: &mut Win, cx: &mut Cx) -> bool {
        if self.finder.place.is_none() || self.menu.is_some() || self.modal.is_some() {
            return false;
        }
        let focused = self.finder.input.focus_handle(cx).is_focused(w);
        match key.key.as_str() {
            "escape" if focused || self.focus.is_focused(w) => self.exit_find(w, cx),
            "enter" if focused => self.change_hit(key.modifiers.shift),
            "f3" => self.change_hit(key.modifiers.shift),
            "f" if focused && key.modifiers.control => {
                self.finder.input.update(cx, |s, c| s.select_all(w, c))
            }
            _ => return false,
        }
        true
    }
    pub(super) fn reveal_result(&mut self) {
        if self.finder.place == Some(Where::Diff) && self.panel != Some(Panel::Review) {
            self.clear_finder()
        }
        if self.finder.place != Some(Where::Chat)
            || self.finder.last_shown == self.session.found.version
        {
            return;
        }
        self.finder.last_shown = self.session.found.version;
        let Some(hit) = self.session.found.active() else {
            return;
        };
        if let Some(page) = &self.session.found.earlier {
            self.finder.earlier = ScrollHandle::new();
            if let Some(i) = page.iter().position(|m| m.id == hit.id) {
                self.finder.earlier.scroll_to_top_of_item(i)
            }
            return;
        }
        let Some(ix) = self.chat().messages.iter().position(|m| m.id == hit.id) else {
            return;
        };
        self.reveal_message(ix)
    }
    pub(super) fn reveal_message(&mut self, ix: usize) {
        let n = self.chat().messages.len();
        if ix >= n {
            return;
        }
        self.visible_messages = self.visible_messages.max(n.saturating_sub(ix));
        self.width_anchor = None;
        self.earlier_anchor = None;
        self.session.chat_mut().auto_scroll = false;
        if self.finder.place != Some(Where::Chat)
            && let Some(turn) = self.chat().messages[ix].turn_id()
            && self.chat().completed_turns.contains_key(turn)
        {
            let key = format!("turn-work/{turn}");
            self.session.chat_mut().expanded.insert(key);
        }
        let start = n.saturating_sub(self.visible_messages);
        let rows = self.chat().timeline(
            start,
            self.prefs().show_work,
            (self.finder.place == Some(Where::Chat)).then_some(ix),
        );
        let Some((count, range)) = rows.iter().enumerate().find_map(|(i, row)| match row {
            crate::model::TimelineRow::Message(range, _) if range.contains(&ix) => Some((i, range)),
            _ => None,
        }) else {
            return;
        };
        if self.chat().messages[ix].command.is_some() {
            let group = super::activity::work_groups(&self.chat().messages, range.clone())
                .into_iter()
                .find(|items| items.iter().any(|&(i, _)| i == ix))
                .map(|items| format!("commands/{}", items[0].1.id));
            let id = self.chat().messages[ix].id.clone();
            if self.prefs().compact_tools {
                self.session.chat_mut().expanded.extend(group.into_iter().chain([id]))
            } else {
                if let Some(group) = group {
                    self.session.chat_mut().expanded.remove(&group);
                }
                self.session.chat_mut().expanded.remove(&id);
            }
        }
        let head = self.chat().history_error.is_some();
        self.chat_scroll
            .scroll_to_top_of_item(count + usize::from(head))
    }
    pub(super) fn finder_bar(&self, width: f32, c: Colors, cx: &mut Cx) -> Div {
        let diff = self.finder.place == Some(Where::Diff);
        let results = &self.session.found;
        let progress = if self.finder.input.read(cx).value().trim().is_empty() {
            String::new()
        } else if diff {
            self.review.search_progress()
        } else if results.term.is_empty() || results.pending && results.hits.is_empty() {
            "…".into()
        } else if results.hits.is_empty() {
            "0 results".into()
        } else {
            format!(
                "{} / {}{}",
                results.selected + 1,
                results.hits.len(),
                if results.more.is_some() || results.capped {
                    "+"
                } else {
                    ""
                }
            )
        };
        let mut bar = col()
            .w_full()
            .flex_shrink_0()
            .items_center()
            .py(px(6.))
            .px(px(8.))
            .border_b_1()
            .border_color(rgb(c.border));
        bar = bar.child(
            row()
                .w_full()
                .max_w(px(770.))
                .h(px(32.))
                .gap(px(3.))
                .child(
                    row()
                        .h(px(31.))
                        .rounded(px(10.))
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.))
                        .bg(rgb(c.raised))
                        .px(px(9.))
                        .when(width > 350., |s| s.child(icon("search", 14., c.muted)))
                        .child(
                            div().flex_1().min_w_0().child(
                                Input::new(&self.finder.input)
                                    .appearance(false)
                                    .bordered(false)
                                    .text_size(px(13.))
                                    .aria_label(if diff { "Find in diff" } else { tr("Find in chat") }),
                            ),
                        )
                        .child(
                            label(progress)
                                .text_size(px(12.))
                                .text_color(rgb(c.muted))
                                .max_w(px(82.)),
                        ),
                )
                .child(button(
                    "find-earlier",
                    "chevron-up",
                    "Previous result  Shift+Enter",
                    c,
                    cx,
                    |t, _, _| t.change_hit(true),
                ))
                .child(button(
                    "find-later",
                    "chevron-down",
                    "Next result  Enter",
                    c,
                    cx,
                    |t, _, _| t.change_hit(false),
                ))
                .child(button(
                    "find-close",
                    "x",
                    "Close find  Esc",
                    c,
                    cx,
                    Self::exit_find,
                )),
        );
        if !diff && let Some(hit) = results.active() {
            let txt = StyledText::new(hit.excerpt.clone())
                .with_highlights([(hit.highlight.clone(), mark(true))]);
            let hint = if results.loading_turn {
                tr("Loading…")
            } else if results.missing {
                tr("Preview")
            } else if results.earlier.is_some() {
                "Earlier in chat"
            } else if results.local_only {
                "Loaded messages"
            } else {
                ""
            };
            bar = bar.child(
                row()
                    .w_full()
                    .max_w(px(770.))
                    .gap(px(9.))
                    .px(px(6.))
                    .pt(px(4.))
                    .text_size(px(12.5))
                    .text_color(rgb(c.subtle))
                    .when(!hint.is_empty() && width > 400., |s| {
                        s.child(label(hint).flex_shrink_0().text_color(rgb(c.muted)))
                    })
                    .child(div().min_w_0().flex_1().truncate().child(txt)),
            )
        } else if !diff && results.local_only && !results.term.is_empty() {
            bar = bar.child(
                label("Only loaded messages could be searched.")
                    .text_size(px(12.))
                    .text_color(rgb(c.muted))
                    .pt(px(5.)),
            )
        }
        bar
    }
    pub(super) fn earlier_results(&self, width: f32, c: Colors) -> Option<Div> {
        if self.finder.place != Some(Where::Chat) {
            return None;
        }
        let results = &self.session.found;
        let messages = results.earlier.as_ref()?;
        let re = results.pattern()?;
        let hit = results.active()?;
        let mut viewport = col()
            .id("earlier-turn")
            .w_full()
            .flex_1()
            .items_center()
            .track_scroll(&self.finder.earlier)
            .overflow_y_scroll()
            .pt(px(12.))
            .pb(px(148.))
            .gap(px(18.));
        for (i, m) in messages.iter().enumerate() {
            let user = m.role == Role::User;
            let name = match m.role {
                Role::User => tr("You"),
                Role::Agent => "Codex",
                Role::Plan => tr("Plan"),
                Role::Reasoning => tr("Reasoning"),
                _ => tr("Activity"),
            };
            let spans = re
                .find_iter(&m.text)
                .take(2000)
                .enumerate()
                .map(|(n, r)| (r.range(), mark(m.id == hit.id && n == hit.ordinal)));
            viewport = viewport.child(
                col()
                    .w(px(width))
                    .flex_shrink_0()
                    .gap(px(6.))
                    .child(label(name).text_color(rgb(c.muted)).text_size(px(12.5)))
                    .child(
                        div()
                            .w_full()
                            .p(px(12.))
                            .rounded(px(14.))
                            .bg(rgb(if user { self.prefs().accent } else { c.raised }))
                            .text_color(rgb(if user { 0xffffff } else { c.fg }))
                            .text_size(px(14. * self.prefs().zoom))
                            .line_height(px(22. * self.prefs().zoom))
                            .child(
                                gpui_base::SelectableText::new(
                                    ("earlier-result", i),
                                    m.text.clone(),
                                )
                                .highlights(spans),
                            ),
                    ),
            )
        }
        Some(
            col()
                .w_full()
                .relative()
                .flex_1()
                .child(viewport)
                .child(typography::scrollbar(
                    &self.finder.earlier,
                    self.prefs().light,
                )),
        )
    }
}
