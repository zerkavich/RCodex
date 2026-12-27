//! Native find toolbar shared by conversations and the review pane.
use super::*;
use crate::model::Role;
use gpui_base::text::{RangeHighlight, TextViewState};
use std::{cell::RefCell, collections::HashMap, ops::Range};

struct MarkdownMatchView {
    state: Entity<TextViewState>,
    source: String,
    marks: Vec<RangeHighlight>,
}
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
    markdown: RefCell<HashMap<String, MarkdownMatchView>>,
}
impl Finder {
    pub fn new(w: &mut Win, cx: &mut Cx) -> Self {
        Self {
            input: cx.new(|c| InputState::new(w, c).placeholder(tr("Search chat…"))),
            place: None,
            revision: 0,
            last_shown: 0,
            earlier: ScrollHandle::new(),
            markdown: RefCell::default(),
        }
    }
}
pub(super) fn mark(active: bool) -> HighlightStyle {
    mark_in_theme(active, true)
}

fn mark_in_theme(active: bool, light: bool) -> HighlightStyle {
    let (fg, bg) = match (active, light) {
        (true, true) => (0x241700, 0xffc247),
        (false, true) => (0x352812, 0xf3e6ba),
        (true, false) => (0xfff9e6, 0x865800),
        (false, false) => (0xfff2d4, 0x4c3e29),
    };
    HighlightStyle {
        color: Some(rgb(fg).into()),
        background_color: Some(rgb(bg).into()),
        ..Default::default()
    }
}

fn match_styles(
    pattern: &regex::Regex,
    text: &str,
    active: Option<usize>,
    light: bool,
) -> Vec<(Range<usize>, HighlightStyle)> {
    pattern
        .find_iter(text)
        .take(2000)
        .enumerate()
        .map(|(i, m)| (m.range(), mark_in_theme(active == Some(i), light)))
        .collect()
}

pub(super) fn result_count_label(selected: usize, total: usize, more: bool) -> String {
    if total == 0 {
        return tr("0 результатов").to_owned();
    }
    let word = match (total % 10, total % 100) {
        (1, 11..=14) => "результатов",
        (1, _) => "результат",
        (2..=4, 11..=14) => "результатов",
        (2..=4, _) => "результата",
        _ => "результатов",
    };
    let suffix = if more { "+" } else { "" };
    if crate::i18n::current() == crate::i18n::UiLanguage::En {
        let en_word = if total == 1 { "result" } else { "results" };
        format!("{} / {total}{suffix} {en_word}", selected + 1)
    } else {
        format!("{} / {total}{suffix} {word}", selected + 1)
    }
}

pub(super) fn message_expand_keys(
    chat: &Chat,
    ix: usize,
    range: &std::ops::Range<usize>,
    compact_tools: bool,
) -> (Vec<String>, Vec<String>) {
    let mut insert = Vec::new();
    let mut remove = Vec::new();
    let Some(msg) = chat.messages.get(ix) else {
        return (insert, remove);
    };
    if let Some(turn) = msg.turn_id()
        && chat.completed_turns.contains_key(turn)
    {
        insert.push(format!("turn-work/{turn}"));
    }
    if msg.command.is_some() || matches!(msg.role, Role::Reasoning | Role::Tool) {
        let group = super::activity::work_groups(&chat.messages, range.clone())
            .into_iter()
            .find(|items| items.iter().any(|&(i, _)| i == ix))
            .map(|items| format!("commands/{}", items[0].1.id));
        let id = msg.id.clone();
        if compact_tools {
            if let Some(g) = group {
                insert.push(g);
            }
            insert.push(id);
        } else {
            if let Some(g) = group {
                remove.push(g);
            }
            remove.push(id);
        }
    }
    (insert, remove)
}
impl Desktop {
    pub(super) fn chat_match_styles(
        &self,
        src: super::conversation::ChatSource,
        id: &str,
        text: &str,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        self.fragment_match_styles(src, id, text, 0)
    }

    pub(super) fn fragment_match_styles(
        &self,
        src: super::conversation::ChatSource,
        id: &str,
        text: &str,
        preceding: usize,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        if src != super::conversation::ChatSource::Main || self.finder.place != Some(Where::Chat) {
            return Vec::new();
        }
        let found = &self.session.found;
        let active = found.active().filter(|hit| hit.id == id)
            .and_then(|hit| hit.ordinal.checked_sub(preceding));
        found.pattern().map_or_else(Vec::new, |re| {
            match_styles(re, text, active, self.prefs().light)
        })
    }

    pub(super) fn detail_match_styles(
        &self,
        src: super::conversation::ChatSource,
        msg: &Message,
        detail: &str,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        if src != super::conversation::ChatSource::Main || self.finder.place != Some(Where::Chat) {
            return Vec::new();
        }
        let found = &self.session.found;
        let Some(re) = found.pattern() else {
            return Vec::new();
        };
        let preceding = msg.command.as_deref().unwrap_or(&msg.text);
        let active = found.active().filter(|hit| hit.id == msg.id)
            .and_then(|hit| hit.ordinal.checked_sub(re.find_iter(preceding).count()));
        match_styles(re, detail, active, self.prefs().light)
    }

    pub(super) fn matching_markdown(
        &self,
        src: super::conversation::ChatSource,
        id: &str,
        text: &str,
        cx: &mut Cx,
    ) -> Option<TextView> {
        let spans = self.chat_match_styles(src, id, text);
        if spans.is_empty() {
            return None;
        }
        let mut views = self.finder.markdown.borrow_mut();
        let entry = views.entry(id.to_owned()).or_insert_with(|| MarkdownMatchView {
            state: cx.new(|cx| TextViewState::markdown(text, cx)),
            source: text.to_owned(),
            marks: Vec::new(),
        });
        if entry.source != text {
            entry.state.update(cx, |state, cx| state.set_text(text, cx));
            entry.source = text.to_owned();
            entry.marks.clear();
        }
        let rendered = entry.state.read(cx).rendered_text();
        if rendered.source() == text {
            let marks: Vec<_> = spans.into_iter().filter_map(|(source, style)| {
                let range = rendered.range_for_source(source)?;
                Some(RangeHighlight::new(range, style.background_color?))
            }).collect();
            if marks != entry.marks && entry.state.update(cx, |state, cx| {
                state.set_range_highlights(marks.iter().cloned(), cx).is_ok()
            }) {
                entry.marks = marks;
            }
        }
        Some(TextView::new(&entry.state))
    }

    pub(super) fn clear_finder(&mut self) {
        if self.finder.place.take().is_some() {
            self.finder.revision += 1;
            self.finder.markdown.get_mut().clear();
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
    pub(super) fn open_finder_with_target(
        &mut self,
        term: String,
        target_msg_id: Option<String>,
        w: &mut Win,
        cx: &mut Cx,
    ) {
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
        if let Some(msg_id) = target_msg_id {
            self.session.select_hit_by_message(&msg_id);
        }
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
        if let Some(turn) = self.chat().messages[ix].turn_id().map(str::to_owned)
            && self.chat().completed_turns.contains_key(&turn)
        {
            let key = format!("turn-work/{turn}");
            self.session.chat_mut().expanded.insert(key.clone());
            self.motion.force_ui_disclosure_open(&key);
        }
        let start = n.saturating_sub(self.visible_messages);
        let rows = self.chat().timeline(start, self.prefs().show_work, Some(ix));
        let Some((count, range)) = rows.iter().enumerate().find_map(|(i, row)| match row {
            crate::model::TimelineRow::Message(range, _) if range.contains(&ix) => Some((i, range)),
            _ => None,
        }) else {
            return;
        };
        let (to_insert, to_remove) =
            message_expand_keys(self.chat(), ix, range, self.prefs().compact_tools);
        for key in to_insert {
            self.session.chat_mut().expanded.insert(key.clone());
            self.motion.force_ui_disclosure_open(&key);
        }
        for key in to_remove {
            self.session.chat_mut().expanded.remove(&key);
        }
        let head = self.chat().history_error.is_some();
        self.chat_scroll
            .scroll_to_top_of_item(count + usize::from(head))
    }
    pub(super) fn finder_bar(&self, width: f32, c: Colors, cx: &mut Cx) -> Div {
        let diff = self.finder.place == Some(Where::Diff);
        let results = &self.session.found;
        let query_empty = self.finder.input.read(cx).value().trim().is_empty();
        let progress = if query_empty {
            String::new()
        } else if diff {
            self.review.search_progress()
        } else if results.term.is_empty() || (results.pending && results.hits.is_empty()) {
            "…".into()
        } else {
            result_count_label(
                results.selected,
                results.hits.len(),
                results.more.is_some() || results.capped,
            )
        };
        let card_w = (width - 28.).clamp(210., 300.);
        let top_row = row()
            .w_full()
            .h(px(38.))
            .flex_shrink_0()
            .px(px(10.))
            .gap(px(6.))
            .items_center()
            .child(icon("search", 14., c.muted))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.finder.input)
                        .appearance(false)
                        .bordered(false)
                        .text_size(px(13.))
                        .aria_label(if diff {
                            "Find in diff"
                        } else {
                            tr("Find in chat")
                        }),
                ),
            )
            .child(
                div()
                    .w(px(1.))
                    .h(px(16.))
                    .flex_shrink_0()
                    .bg(rgb(c.border)),
            )
            .child(
                tile("find-close", cx, Self::exit_find)
                    .size(px(24.))
                    .flex_shrink_0()
                    .rounded_md()
                    .justify_center()
                    .items_center()
                    .text_color(rgb(c.muted))
                    .hover(move |s| s.bg(rgb(c.hover)).text_color(rgb(c.fg)))
                    .child(icon("x", 14., c.muted))
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(tr("Close find  Esc"), None, c, c.bg == 0xffffff, w, cx)),
            );
        let bottom_row = row()
            .w_full()
            .h(px(32.))
            .flex_shrink_0()
            .px(px(8.))
            .gap(px(2.))
            .items_center()
            .child(
                tile("find-earlier", cx, |t, _, _| t.change_hit(true))
                    .size(px(24.))
                    .flex_shrink_0()
                    .rounded_md()
                    .justify_center()
                    .items_center()
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .child(icon("chevron-up", 14., c.subtle))
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(tr("Previous result  Shift+Enter"), None, c, c.bg == 0xffffff, w, cx)),
            )
            .child(
                tile("find-later", cx, |t, _, _| t.change_hit(false))
                    .size(px(24.))
                    .flex_shrink_0()
                    .rounded_md()
                    .justify_center()
                    .items_center()
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .child(icon("chevron-down", 14., c.subtle))
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(tr("Next result  Enter"), None, c, c.bg == 0xffffff, w, cx)),
            )
            .child(space())
            .when(!diff && results.loading_turn, |s| {
                s.child(label(tr("Loading…")).text_size(px(11.5)).text_color(rgb(c.muted)))
            })
            .when(!progress.is_empty(), |s| {
                let active_tip = (!diff).then(|| results.active().map(|h| h.excerpt.clone())).flatten();
                s.child(
                    label(progress)
                        .id("find-count")
                        .flex_shrink_0()
                        .pr(px(4.))
                        .text_size(px(12.))
                        .text_color(rgb(c.muted))
                        .when_some(active_tip, |l, tip| {
                            l.tooltip_show_delay(std::time::Duration::from_millis(200))
                                .tooltip(move |w, cx| fast_tooltip(tip.clone(), Some(340.), c, c.bg == 0xffffff, w, cx))
                        }),
                )
            });
        if diff {
            return col()
                .w_full()
                .flex_shrink_0()
                .px(px(8.))
                .py(px(6.))
                .border_b_1()
                .border_color(rgb(c.border))
                .child(
                    col()
                        .w_full()
                        .rounded(px(12.))
                        .bg(rgb(c.pop))
                        .border_1()
                        .border_color(rgb(c.border))
                        .overflow_hidden()
                        .child(top_row)
                        .child(line(c))
                        .child(bottom_row),
                );
        }
        col()
            .w(px(card_w))
            .flex_shrink_0()
            .rounded(px(14.))
            .bg(rgb(c.pop))
            .border_1()
            .border_color(rgb(c.border))
            .shadow_lg()
            .overflow_hidden()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(top_row)
            .child(line(c))
            .child(bottom_row)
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
            let spans = match_styles(
                re,
                &m.text,
                (m.id == hit.id).then_some(hit.ordinal),
                self.prefs().light,
            );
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

#[cfg(test)]
mod tests {
    use super::{message_expand_keys, result_count_label};
    use crate::model::{Chat, Message, Role};
    use std::time::Duration;

    #[test]
    fn styles_current_match_by_utf8_ordinal_in_both_themes() {
        let re = crate::session::occurrences::literal("тест", false).unwrap();
        let text = "Тест 😀 тест";
        for light in [true, false] {
            let spans = super::match_styles(&re, text, Some(1), light);
            assert_eq!(spans.len(), 2);
            assert_eq!(&text[spans[0].0.clone()], "Тест");
            assert_eq!(&text[spans[1].0.clone()], "тест");
            assert_ne!(spans[0].1.background_color, spans[1].1.background_color);
            assert!(spans.iter().all(|(_, style)| style.color.is_some()));
        }
    }

    #[test]
    fn formats_russian_result_count_pluralization() {
        assert_eq!(result_count_label(0, 0, false), "0 результатов");
        assert_eq!(result_count_label(0, 1, false), "1 / 1 результат");
        assert_eq!(result_count_label(1, 3, false), "2 / 3 результата");
        assert_eq!(result_count_label(2, 5, false), "3 / 5 результатов");
        assert_eq!(result_count_label(0, 11, false), "1 / 11 результатов");
        assert_eq!(result_count_label(0, 21, true), "1 / 21+ результат");
    }

    #[test]
    fn expands_collapsed_turn_work_and_command_group_for_match() {
        let mut chat = Chat::default();
        let mut cmd = Message::new("turn-42/cmd-1", Role::Tool, "cargo check");
        cmd.command = Some("cargo check".into());
        let ans = Message::new("turn-42/ans-1", Role::Agent, "Done");
        chat.messages = vec![cmd, ans];
        chat.completed_turns
            .insert("turn-42".into(), Some(Duration::from_secs(5)));

        let (insert, remove) = message_expand_keys(&chat, 0, &(0..1), true);
        assert!(insert.contains(&"turn-work/turn-42".to_owned()));
        assert!(insert.contains(&"commands/turn-42/cmd-1".to_owned()));
        assert!(insert.contains(&"turn-42/cmd-1".to_owned()));
        assert!(remove.is_empty());

        let (insert2, remove2) = message_expand_keys(&chat, 0, &(0..1), false);
        assert!(insert2.contains(&"turn-work/turn-42".to_owned()));
        assert!(remove2.contains(&"commands/turn-42/cmd-1".to_owned()));
        assert!(remove2.contains(&"turn-42/cmd-1".to_owned()));
    }
}
