//! Non-blocking questions. Each chat owns its answer drafts independently
//! of the normal composer. An option fills in text and never sends by itself.
use super::*;
use crate::model::replies::Prompt;
use gpui_component::Sizable;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Key {
    slot: String,
    prompt: Prompt,
    turn: Option<String>,
}
pub(super) struct Field {
    pub(super) input: Entity<TextareaState>,
    key: Option<Key>,
    scroll: ScrollHandle,
}
impl Field {
    pub(super) fn new(w: &mut Win, cx: &mut Cx) -> Self {
        Self {
            input: cx.new(|cx| {
                TextareaState::new(w, cx)
                    .auto_grow(1, 4)
                    .placeholder(tr("Reply…"))
                    .submit_on_enter(false)
            }),
            key: None,
            scroll: ScrollHandle::new(),
        }
    }
}
impl Desktop {
    pub(super) fn reply_key(&self) -> Option<Key> {
        let chat = self.chat();
        if self.session.is_new()
            || chat.loading
            || chat.review_turn
            || !self.session.ready
            || !self.session.client.writable(&self.session.active)
        {
            return None;
        }
        let prompt = chat.active_prompt()?.clone();
        Some(Key {
            slot: chat.draft_id.clone(),
            prompt,
            turn: chat.turn.clone(),
        })
    }
    pub(super) fn bind_replies(&self, w: &mut Win, cx: &mut Cx) {
        cx.subscribe_in(
            &self.response.input,
            w,
            |t, field, event: &InputEvent, w, cx| {
                let Some(key) = t.response.key.clone() else {
                    return;
                };
                if t.reply_key().as_ref() != Some(&key) {
                    return;
                }
                match event {
                    InputEvent::Change => {
                        let value = field.read(cx).value().to_string();
                        let answers = &mut t.session.chat_mut().answers;
                        answers.drafts.insert(key.prompt.id.clone(), value);
                        answers.skipped.remove(&key.prompt.id);
                        cx.notify()
                    }
                    InputEvent::PressEnter {
                        secondary: true, ..
                    } if t.modal.is_none()
                        && t.menu.is_none()
                        && field.focus_handle(cx).is_focused(w) =>
                    {
                        t.reply_next(&key, w, cx)
                    }
                    _ => {}
                }
            },
        )
        .detach()
    }
    pub(super) fn update_reply(&mut self, w: &mut Win, cx: &mut Cx) {
        let key = self.reply_key();
        if self.response.key == key {
            return;
        }
        let gone = key.is_none();
        let data = key
            .as_ref()
            .and_then(|key| {
                let id = &key.prompt.id;
                self.chat()
                    .answers
                    .drafts
                    .get(id)
                    .cloned()
                    .or_else(|| self.chat().answer_of(id).map(str::to_owned))
            })
            .unwrap_or_default();
        self.response.key = key;
        self.response.scroll = ScrollHandle::new();
        let was_focused = self.response.input.focus_handle(cx).is_focused(w);
        self.response.input.update(cx, |state, c| {
            let end = data.len();
            state.set_value(data, w, c);
            state.set_selected_range(end..end, c)
        });
        if gone && was_focused {
            self.focus_editor(w, cx)
        }
    }
    fn reply_fill(&mut self, key: &Key, value: &str, w: &mut Win, cx: &mut Cx) {
        if self.reply_key().as_ref() != Some(key) {
            return;
        }
        let id = key.prompt.id.clone();
        let answers = &mut self.session.chat_mut().answers;
        answers.skipped.remove(&id);
        answers.drafts.insert(id, value.to_owned());
        self.response.input.update(cx, |input, c| {
            let end = value.len();
            input.set_value(value.to_string(), w, c);
            input.set_selected_range(end..end, c);
            input.focus(w, c)
        });
        cx.notify()
    }
    fn show_question(&mut self, slot: &str, prompt: &Prompt, w: &mut Win, cx: &mut Cx) {
        if self.chat().draft_id != slot || !self.chat().prompts().contains(&prompt) {
            return;
        }
        let answers = &mut self.session.chat_mut().answers;
        answers.selected = Some(prompt.id.clone());
        answers.skipped.remove(&prompt.id);
        self.update_reply(w, cx);
        cx.notify()
    }
    fn skip_reply(&mut self, key: &Key, w: &mut Win, cx: &mut Cx) {
        if self.reply_key().as_ref() != Some(key) {
            return;
        }
        let reply = &mut self.session.chat_mut().answers;
        reply.selected = None;
        reply.skipped.insert(key.prompt.id.clone());
        if self.chat().active_prompt().is_none()
            && let Some(previous) = self.chat().reply_batch().last()
        {
            let prev = previous.question_item_id.clone();
            self.session.chat_mut().answers.selected = Some(prev)
        }
        self.update_reply(w, cx);
        cx.notify()
    }
    fn unanswered(&self, key: &Key) -> Option<Prompt> {
        let chat = self.chat();
        chat.prompts()
            .into_iter()
            .find(|p| {
                p.id != key.prompt.id
                    && !chat.answers.skipped.contains(&p.id)
                    && chat.answer_of(&p.id).is_none()
                    && chat
                        .answers
                        .drafts
                        .get(&p.id)
                        .is_none_or(|s| s.trim().is_empty())
            })
            .cloned()
    }
    fn reply_next(&mut self, key: &Key, w: &mut Win, cx: &mut Cx) {
        if self.reply_key().as_ref() != Some(key) || self.response.key.as_ref() != Some(key) {
            return;
        }
        if let Some(next) = self.unanswered(key)
            && !self.response.input.read(cx).value().trim().is_empty()
        {
            self.show_question(&key.slot, &next, w, cx)
        } else if !self.chat().reply_batch().is_empty()
            && self.session.send_answers(&key.slot, &key.prompt, &key.turn)
        {
            self.update_reply(w, cx);
            self.chat_scroll.scroll_to_bottom();
            self.focus_editor(w, cx)
        }
        cx.notify()
    }
    pub(super) fn reply_view(&self, width: f32, c: Colors, cx: &mut Cx) -> Option<Div> {
        let key = self.reply_key()?;
        if self.response.key.as_ref() != Some(&key) {
            return None;
        }
        let chat = self.chat();
        let prompt = &key.prompt;
        let all = chat.prompts();
        let i = all.iter().position(|q| *q == prompt)?;
        let count = all.len();
        let typed = self.response.input.read(cx).value();
        let selected = typed.trim();
        let mut title = row()
            .w_full()
            .gap(px(6.))
            .text_size(px(12.5))
            .text_color(rgb(c.muted))
            .child(icon("circle-question-mark", 15., c.subtle))
            .child(tr("Question"))
            .child(space());
        if count > 1 {
            let next = all[(i + 1) % count].clone();
            let prev = all[(i + count - 1) % count].clone();
            let a = key.slot.clone();
            let b = a.clone();
            title = title
                .child(
                    button(
                        "previous-question",
                        "chevron-left",
                        "Previous question",
                        c,
                        cx,
                        move |t, w, cx| t.show_question(&a, &prev, w, cx),
                    )
                    .size(px(21.)),
                )
                .child(format!("{} of {count}", i + 1))
                .child(
                    button(
                        "next-question",
                        "chevron-right",
                        "Next question",
                        c,
                        cx,
                        move |t, w, cx| t.show_question(&b, &next, w, cx),
                    )
                    .size(px(21.)),
                )
        }
        let height = (self.last_bounds.1 * 0.33).clamp(90., 300.);
        let mut body = col()
            .id("question-options")
            .track_scroll(&self.response.scroll)
            .w_full()
            .overflow_y_scroll()
            .max_h(px(height))
            .gap(px(5.))
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(5.))
                    .pb(px(3.))
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(gpui_base::SelectableText::new(
                        "question-title",
                        prompt.title.clone(),
                    )),
            );
        for (ix, option) in prompt.options.iter().enumerate() {
            let active = selected == option.trim();
            let chosen = option.clone();
            let btn = key.clone();
            body = body.child(
                tile(("reply-choice", ix), cx, move |t, w, cx| {
                    t.reply_fill(&btn, &chosen, w, cx)
                })
                .flex_shrink_0()
                .w_full()
                .min_h(px(31.))
                .py(px(6.))
                .px(px(8.))
                .gap(px(9.))
                .rounded(px(8.))
                .when(active, |s| s.bg(rgb(c.badge)))
                .hover(move |s| s.bg(rgb(c.hover)))
                .child(icon(
                    if active { "circle-check" } else { "circle" },
                    15.,
                    if active { c.good } else { c.muted },
                ))
                .child(div().text_size(px(13.5)).flex_1().child(option.clone())),
            )
        }
        let skip = key.clone();
        let send = key.clone();
        let advance = !selected.is_empty() && self.unanswered(&key).is_some();
        let batch = chat.reply_batch();
        let can = advance || !batch.is_empty() && !chat.queue.dispatching && chat.sending.is_none();
        let label = if advance {
            "Next".to_owned()
        } else if batch.len() > 1 {
            format!("{} {}", tr("Send"), batch.len())
        } else if chat.answer_of(&prompt.id).is_some() {
            "Send update".into()
        } else {
            "Send".into()
        };
        let help = if advance || key.turn.is_some() {
            "Ctrl+Enter"
        } else {
            "Starts a new turn"
        };
        Some(
            col()
                .w(px(width))
                .flex_shrink_0()
                .mb(px(8.))
                .p(px(11.))
                .gap(px(7.))
                .rounded(px(19.))
                .bg(rgb(c.pop))
                .border_1()
                .border_color(rgb(c.badge))
                .child(title.px(px(5.)))
                .child(body)
                .child(
                    div()
                        .w_full()
                        .bg(rgb(c.bg))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(10.))
                        .child(
                            Textarea::new(&self.response.input)
                                .xsmall()
                                .appearance(false)
                                .bordered(false)
                                .aria_label(tr("Answer question"))
                                .text_size(px(13.7)),
                        ),
                )
                .child(
                    row()
                        .w_full()
                        .gap(px(7.))
                        .pl(px(5.))
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(11.5))
                                .text_color(rgb(c.muted))
                                .child(help),
                        )
                        .child(pill(
                            "skip-question",
                            "Skip",
                            false,
                            c,
                            cx,
                            move |t, w, cx| t.skip_reply(&skip, w, cx),
                        ))
                        .child(
                            pill("reply-send", &label, true, c, cx, move |t, w, cx| {
                                if can {
                                    t.reply_next(&send, w, cx)
                                }
                            })
                            .opacity(if can { 1. } else { 0.45 }),
                        ),
                ),
        )
    }
    pub(super) fn question_message(
        &self,
        m: &Message,
        index: usize,
        width: f32,
        cx: &mut Cx,
    ) -> Div {
        let c = self.colors();
        let mut out = col()
            .w(px(width))
            .gap(px(8.))
            .mb(px(16.))
            .flex_shrink_0()
            .text_size(px(14.1 * self.prefs().zoom))
            .line_height(px(22. * self.prefs().zoom))
            .font_family(self.prefs().fonts.body());
        if !m.replies.is_empty() {
            let mut group = col()
                .gap(px(10.))
                .rounded(px(20.))
                .max_w(px(width * 0.83))
                .px(px(16.))
                .py(px(10.))
                .bg(rgb(self.prefs().accent));
            for (i, reply) in m.replies.iter().enumerate() {
                let tag = SharedString::from(format!("answer-{index}-{i}"));
                let _ = tag;
                group = group.child(
                    col()
                        .gap(px(4.))
                        .text_color(rgb(0xf5faf6))
                        .child(div().opacity(0.73).child(reply.question.clone()))
                        .child(typography::inline_hex_text(
                            "answer-text",
                            index.wrapping_mul(17).wrapping_add(i),
                            reply.answer.as_ref(),
                            Vec::new(),
                            self.prefs().zoom,
                            self.prefs().light,
                            0xf5faf6,
                            self.prefs().fonts.mono(),
                        )),
                )
            }
            let text = m
                .replies
                .iter()
                .map(|item| item.answer.as_str())
                .collect::<Vec<_>>()
                .join("\n\n");
            let hover = SharedString::from(format!("reply-{index}"));
            return out.items_end().group(hover.clone()).child(group).child(
                tile(("copy-answer", index), cx, move |_, _, cx| {
                    clipboard(text.clone(), cx)
                })
                .size(px(23.))
                .justify_center()
                .rounded_md()
                .opacity(0.)
                .group_hover(hover, |s| s.opacity(1.))
                .hover(move |s| s.bg(rgb(c.raised)))
                .child(icon("copy", 13., c.muted))
                .tooltip_show_delay(std::time::Duration::from_millis(200))
                .tooltip(move |w, cx| fast_tooltip(tr("Copy response"), None, c, c.bg == 0xffffff, w, cx)),
            );
        }
        if !m.text.is_empty() && !m.questions.iter().any(|q| q.title == m.text) {
            out = out.child(gpui_base::SelectableText::new(
                ("question-intro", index),
                m.text.clone(),
            ))
        }
        let chat = self.chat();
        let latest = chat.prompts();
        for (i, prompt) in m.questions.iter().enumerate() {
            let slot = chat.draft_id.clone();
            let target = prompt.clone();
            let can = latest.contains(&prompt)
                && !chat.info.archived
                && chat.requests.is_empty()
                && !chat.review_turn
                && chat.answers.sending.is_empty()
                && self.session.client.writable(&self.session.active);
            let done = chat.answer_of(&prompt.id).is_some();
            let icon_name = if done {
                "circle-check"
            } else {
                "circle-question-mark"
            };
            let active = self.reply_key().is_some_and(|k| &k.prompt == prompt);
            let caption = if done {
                "Update response"
            } else {
                "Answer question"
            };
            let tag = SharedString::from(format!("reply-to-{index}-{i}"));
            out = out.child(
                col()
                    .w_full()
                    .gap(px(4.))
                    .child(
                        row()
                            .gap(px(7.))
                            .text_size(px(12.5))
                            .text_color(rgb(c.muted))
                            .child(icon(icon_name, 14., if done { c.good } else { c.muted }))
                            .child(if done { "Answered" } else { "Question" })
                            .child(space())
                            .when(can && !active, |s| {
                                s.child(
                                    tile(tag, cx, move |t, w, cx| {
                                        t.show_question(&slot, &target, w, cx)
                                    })
                                    .px(px(7.))
                                    .rounded_md()
                                    .text_color(rgb(c.subtle))
                                    .hover(move |s| s.bg(rgb(c.raised)))
                                    .child(caption),
                                )
                            }),
                    )
                    .child(div().w_full().child(prompt.title.clone())),
            )
        }
        out
    }
    #[cfg(debug_assertions)]
    pub(super) fn use_first_suggestion(&mut self, w: &mut Win, cx: &mut Cx) {
        let key = self.reply_key().unwrap();
        self.reply_fill(&key, &key.prompt.options[0], w, cx)
    }
    #[cfg(debug_assertions)]
    pub(super) fn skip_suggestion(&mut self, w: &mut Win, cx: &mut Cx) {
        if let Some(key) = self.reply_key() {
            self.skip_reply(&key, w, cx)
        }
    }
    #[cfg(debug_assertions)]
    pub(super) fn example_questions(&mut self, w: &mut Win, cx: &mut Cx) {
        let id = self.session.active.clone();
        let turn = self.chat().turn.as_deref().unwrap_or("example-turn");
        self.session.event(serde_json::json!({"method":"item/completed","params":{"threadId":id,"turnId":turn,
            "item":{"type":"agentMessage","id":"q1","delivery":"async","text":"","questions":[
                {"title":"Which view should open by default?","options":["Chat and browser side by side","Chat only","Restore my last layout"]},
                {"title":"What should the project be called?"}]}}}));
        self.update_reply(w, cx)
    }
}
