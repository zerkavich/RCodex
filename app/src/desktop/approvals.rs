//! Approval cards are tied to a particular request, thread and question.
//! No key repeat or global Enter handler may authorize a command.
use super::*;
use crate::model::list;
#[derive(Default)]
pub(super) struct Prompt {
    session: bool,
    pub opened: Option<std::time::Instant>,
    pub option: Option<usize>,
    pub scroll: ScrollHandle,
}
impl Desktop {
    pub(super) fn approve_session(&mut self, key: &RequestKey, w: &mut Win, cx: &mut Cx) {
        if self.prompt.session && self.session.grant_session(key) {
            self.sync_editor(w, cx)
        }
        cx.notify()
    }
    pub(super) fn show_session_scope(&mut self, key: &RequestKey, enabled: bool) {
        if self.session.request_key().as_ref() == Some(key) {
            self.prompt.session = enabled
        }
    }
    pub(super) fn approval(&self, q: &Question, width: f32, cx: &mut Cx) -> Div {
        if q.method == "mcpServer/elicitation/request" {
            return self.tool_form(q, width, cx);
        }
        if q.method == "item/tool/requestUserInput" {
            return self.question_card(q, width, cx);
        }
        let key = (self.session.active.clone(), q.id.clone(), q.index);
        let c = self.colors();
        let info = q.approval(self.chat());
        let cua_haystack = format!(
            "{} {} {}",
            info.title,
            info.reason,
            info.code.as_deref().unwrap_or("")
        )
        .to_ascii_lowercase();
        let is_cua = cua_haystack.contains("cua_repl") || cua_haystack.contains("computer-use");
        let cua_match = is_cua
            .then(|| {
                self.session
                    .parity
                    .cua_allowed_apps
                    .iter()
                    .find(|app| cua_haystack.contains(&app.to_ascii_lowercase()))
                    .cloned()
            })
            .flatten();
        let confirming = self.prompt.session && q.session_scope().is_some();
        let limit = ((self.last_bounds.1 * 0.40).clamp(130., 435.)
            - if confirming { 64. } else { 0. })
        .max(88.);
        let count = self.chat().requests.len();
        let mut content = col()
            .id(SharedString::from(format!("approval-{}", q.id)))
            .w_full()
            .track_scroll(&self.prompt.scroll)
            .overflow_y_scroll()
            .max_h(px(limit))
            .pr(px(7.))
            .gap(px(9.))
            .child(
                row()
                    .w_full()
                    .gap(px(7.))
                    .flex_shrink_0()
                    .text_color(rgb(c.muted))
                    .text_size(px(12.5))
                    .child(icon(info.icon, 15., c.muted))
                    .child(label(info.kind))
                    .child(space())
                    .when(count > 1, |s| {
                        s.child(label(format!("1 {} {count}", tr("из"))))
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(14.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(info.title),
            );
        if !info.reason.is_empty() {
            content = content.child(
                div()
                    .text_size(px(13.5))
                    .text_color(rgb(c.subtle))
                    .flex_shrink_0()
                    .child(gpui_base::SelectableText::new("reason", info.reason)),
            )
        }
        if let Some(code) = info.code {
            let copy = key.clone();
            content = content.child(
                col()
                    .w_full()
                    .px(px(11.))
                    .py(px(9.))
                    .rounded(px(10.))
                    .flex_shrink_0()
                    .gap(px(5.))
                    .bg(rgb(c.raised))
                    .child(
                        div()
                            .w_full()
                            .font_family(self.prefs().fonts.mono())
                            .text_size(px(12.8))
                            .line_height(px(18.))
                            .child(gpui_base::SelectableText::new("request-command", code)),
                    )
                    .child(
                        row().justify_end().child(
                            button(
                                "copy-request",
                                "copy",
                                tr("Копировать детали"),
                                c,
                                cx,
                                move |t, _, cx| {
                                    if t.session.request_key().as_ref() == Some(&copy)
                                        && let Some(request) = t.chat().requests.front()
                                        && let Some(text) = request.approval(t.chat()).code
                                    {
                                        clipboard(text, cx)
                                    }
                                },
                            )
                            .size(px(22.)),
                        ),
                    ),
            )
        }
        for (i, (name, value)) in info.details.into_iter().enumerate() {
            content = content.child(
                col()
                    .gap(px(3.))
                    .flex_shrink_0()
                    .child(
                        div()
                            .text_color(rgb(c.muted))
                            .text_size(px(12.5))
                            .child(name.clone()),
                    )
                    .child(
                        div()
                            .when(name != tr("Область действия"), |v| {
                                v.font_family(self.prefs().fonts.mono())
                            })
                            .text_size(px(12.5))
                            .line_height(px(18.5))
                            .child(gpui_base::SelectableText::new(("approval-scope", i), value)),
                    ),
            )
        }
        if is_cua {
            let note = if let Some(app) = &cua_match {
                format!("{}: {app}", tr("В списке CUA"))
            } else {
                tr("Запрос Computer Use / cua_repl").to_owned()
            };
            content = content.child(
                row()
                    .flex_shrink_0()
                    .gap(px(8.))
                    .text_size(px(12.))
                    .text_color(rgb(if cua_match.is_some() { c.good } else { c.muted }))
                    .child(label(note)),
            );
        }
        let deny = key.clone();
        let ask = key.clone();
        let mut buttons = row().w_full().gap(px(7.)).flex_wrap().justify_end();
        let mut description = col().w_full().gap(px(8.)).flex_shrink_0();
        if self.prompt.session
            && let Some(scope) = q.session_scope()
        {
            description = description.child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .flex_shrink_0()
                    .p(px(9.))
                    .rounded(px(9.))
                    .bg(rgb(c.raised))
                    .child(scope),
            );
            buttons = buttons
                .child(pill(
                    "scope-back",
                    tr("Назад"),
                    false,
                    c,
                    cx,
                    move |t, _, _| t.show_session_scope(&deny, false),
                ))
                .child(pill(
                    "scope-confirm",
                    tr("Разрешить на сессию"),
                    true,
                    c,
                    cx,
                    move |t, w, cx| t.approve_session(&key, w, cx),
                ))
        } else {
            buttons = buttons.child(pill(
                "deny",
                q.negative_label(),
                false,
                c,
                cx,
                move |t, w, cx| t.respond(&deny, false, None, w, cx),
            ));
            if q.session_scope().is_some() {
                buttons = buttons.child(pill(
                    "scope",
                    if width < 430. {
                        tr("Сессия…")
                    } else {
                        tr("Разрешить на сессию…")
                    },
                    false,
                    c,
                    cx,
                    move |t, _, _| t.show_session_scope(&ask, true),
                ))
            }
            if q.can_accept() {
                buttons = buttons.child(pill(
                    "accept",
                    q.one_time_label(),
                    true,
                    c,
                    cx,
                    move |t, w, cx| t.respond(&key, true, None, w, cx),
                ))
            } else if q.session_scope().is_none() {
                content = content.child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(c.muted))
                        .flex_shrink_0()
                        .child(tr("Для этого запроса разовое разрешение недоступно.")),
                )
            }
        }
        col()
            .w(px(width))
            .flex_shrink_0()
            .rounded(px(18.))
            .border_1()
            .border_color(rgb(c.border))
            .bg(rgb(c.pop))
            .p(px(14.))
            .mb(px(8.))
            .gap(px(11.))
            .child(
                col()
                    .w_full()
                    .flex_shrink_0()
                    .relative()
                    .child(content)
                    .child(typography::scrollbar(
                        &self.prompt.scroll,
                        self.prefs().light,
                    )),
            )
            .child(description.child(buttons))
    }
    // Capture only the question card's own navigation. Approvals always require
    // an explicit button. A held Enter must not answer the following question.
    pub(super) fn question_key(&mut self, k: &Keystroke, w: &mut Win, cx: &mut Cx) -> bool {
        if k.modifiers.control || k.modifiers.alt || k.modifiers.shift || !self.focus.is_focused(w)
        {
            return false;
        }
        let Some(key) = self.session.request_key() else {
            return false;
        };
        if self.prompt.session && k.key == "escape" {
            self.show_session_scope(&key, false);
            return true;
        }
        let Some(q) = self.chat().requests.front() else {
            return false;
        };
        if q.method != "item/tool/requestUserInput" {
            return false;
        }
        let count = list(q.item(), "options").len();
        let selected = self.prompt.option;
        let i = match k.key.as_str() {
            "tab" => {
                self.answer.update(cx, |s, c| s.focus(w, c));
                return true;
            }
            "enter" => {
                if self
                    .prompt
                    .opened
                    .is_some_and(|t| t.elapsed().as_millis() >= 330)
                {
                    if selected.is_none() && self.answer.read(cx).value().trim().is_empty() {
                        self.answer.update(cx, |s, c| s.focus(w, c))
                    } else {
                        self.submit_question(&key, w, cx)
                    }
                }
                return true;
            }
            "up" if count > 0 => selected.and_then(|i| i.checked_sub(1)).unwrap_or(count - 1),
            "down" if count > 0 => selected.map_or(0, |i| (i + 1) % count),
            text => match text.parse::<usize>() {
                Ok(i) if i > 0 && i <= count => i - 1,
                _ => return false,
            },
        };
        self.choice(&key, i, w, cx);
        self.prompt.scroll.scroll_to_item(i + 2);
        true
    }
    pub(super) fn choice(&mut self, key: &RequestKey, i: usize, w: &mut Win, cx: &mut Cx) {
        if self.session.request_key().as_ref() != Some(key) {
            return;
        }
        if self
            .chat()
            .requests
            .front()
            .is_some_and(|q| i < list(q.item(), "options").len())
        {
            self.prompt.option = Some(i);
            self.answer.update(cx, |s, c| s.set_value("", w, c));
            w.focus(&self.focus, cx);
            cx.notify()
        }
    }
    pub(super) fn submit_question(&mut self, key: &RequestKey, w: &mut Win, cx: &mut Cx) {
        if self.session.request_key().as_ref() != Some(key) {
            return;
        }
        let typed = self.answer.read(cx).value().to_string();
        let value = if typed.trim().is_empty()
            && let Some(i) = self.prompt.option
        {
            self.chat()
                .requests
                .front()
                .and_then(|q| list(q.item(), "options").get(i))
                .map(|v| s(v, "label").to_owned())
                .unwrap_or_default()
        } else {
            typed
        };
        if !value.trim().is_empty() {
            self.respond(key, true, Some(value), w, cx)
        }
    }
    fn question_card(&self, q: &Question, width: f32, cx: &mut Cx) -> Div {
        let key = (self.session.active.clone(), q.id.clone(), q.index);
        let item = q.item();
        let options = list(item, "options");
        let c = self.colors();
        let header = s(item, "header");
        let count = list(&q.params, "questions").len();
        let mut content = col()
            .id(("question-content", q.index))
            .w_full()
            .track_scroll(&self.prompt.scroll)
            .pr(px(7.))
            .overflow_y_scroll()
            .max_h(px((self.last_bounds.1 * 0.38).clamp(122., 408.)))
            .gap(px(7.))
            .child(
                row()
                    .w_full()
                    .flex_shrink_0()
                    .gap(px(7.))
                    .text_size(px(12.5))
                    .text_color(rgb(c.muted))
                    .child(icon("message-circle-question-mark", 14., c.muted))
                    .child(
                        label(if header.is_empty() {
                            tr("Вопрос").to_owned()
                        } else {
                            header.to_owned()
                        })
                        .flex_1(),
                    )
                    .when(count > 1, |s| {
                        s.child(label(format!("{} of {count}", q.index + 1)))
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(14.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(gpui_base::SelectableText::new(
                        "question",
                        s(item, "question").to_owned(),
                    )),
            );
        let typed = !self.answer.read(cx).value().trim().is_empty();
        for (i, option) in options.iter().enumerate() {
            let choice = s(option, "label").to_owned();
            let expected = key.clone();
            let selected = !typed && self.prompt.option == Some(i);
            let details = s(option, "description");
            content = content.child(
                tile(("choice", i), cx, move |t, w, cx| {
                    t.choice(&expected, i, w, cx)
                })
                .flex_shrink_0()
                .w_full()
                .gap(px(9.))
                .p(px(9.))
                .rounded(px(10.))
                .bg(rgb(if selected { c.selected } else { c.raised }))
                .hover(move |s| s.bg(rgb(c.badge)))
                .child(icon(
                    if selected { "circle-check" } else { "circle" },
                    15.,
                    if selected { c.fg } else { c.muted },
                ))
                .child(
                    col()
                        .flex_1()
                        .gap(px(2.))
                        .child(div().font_weight(FontWeight::MEDIUM).child(choice))
                        .when(!details.is_empty(), |s| {
                            s.child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(rgb(c.muted))
                                    .child(details.to_owned()),
                            )
                        }),
                )
                .child(
                    label((i + 1).to_string())
                        .text_size(px(12.))
                        .text_color(rgb(c.muted)),
                ),
            )
        }
        let deny = key.clone();
        let back = key.clone();
        let more = q.index + 1 < count;
        let actions = row()
            .w_full()
            .gap(px(7.))
            .flex_wrap()
            .child(pill(
                "deny",
                tr("Пропустить"),
                false,
                c,
                cx,
                move |t, w, cx| t.respond(&deny, false, None, w, cx),
            ))
            .child(space())
            .when(q.index > 0, |s| {
                s.child(pill(
                    "choice-back",
                    tr("Назад"),
                    false,
                    c,
                    cx,
                    move |t, w, cx| {
                        t.session.previous_question(&back);
                        t.sync_editor(w, cx)
                    },
                ))
            })
            .child(
                pill(
                    "accept",
                    if more {
                        tr("Далее")
                    } else {
                        tr("Ответить")
                    },
                    true,
                    c,
                    cx,
                    move |t, w, cx| t.submit_question(&key, w, cx),
                )
                .opacity(if typed || self.prompt.option.is_some() {
                    1.
                } else {
                    0.42
                }),
            );
        col()
            .w(px(width))
            .flex_shrink_0()
            .rounded(px(18.))
            .border_1()
            .border_color(rgb(c.border))
            .bg(rgb(c.pop))
            .p(px(14.))
            .mb(px(8.))
            .gap(px(10.))
            .child(
                col()
                    .w_full()
                    .flex_shrink_0()
                    .relative()
                    .child(content)
                    .child(typography::scrollbar(
                        &self.prompt.scroll,
                        self.prefs().light,
                    )),
            )
            .child(
                Input::new(&self.answer).aria_label(if item["isSecret"] == true {
                    tr("Скрытый ответ")
                } else {
                    tr("Введите ответ")
                }),
            )
            .child(actions)
    }
}
