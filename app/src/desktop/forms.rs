use super::*;
impl Desktop {
    pub(super) fn form_step(
        &mut self,
        key: &RequestKey,
        action: FormAction,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        self.session.form_step(key, action);
        self.sync_editor(w, cx);
        cx.notify()
    }
    pub(super) fn tool_form(&self, q: &Question, width: f32, cx: &mut Cx) -> Div {
        let key = (self.session.active.clone(), q.id.clone(), q.index);
        let c = self.colors();
        let (title, message) = q.describe();
        let mut content = col()
            .id(("tool-form", q.index))
            .w_full()
            .track_scroll(&self.prompt.scroll)
            .pr(px(7.))
            .overflow_y_scroll()
            .max_h(px((self.last_bounds.1 * 0.4).max(110.)))
            .gap(px(9.))
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(13.5))
                    .text_color(rgb(c.subtle))
                    .child(message),
            );
        let deny = key.clone();
        let mut buttons = row()
            .w_full()
            .gap(px(5.))
            .flex_wrap()
            .child(pill(
                "form-deny",
                "Decline",
                false,
                c,
                cx,
                move |t, w, cx| t.respond(&deny, false, None, w, cx),
            ))
            .child(space());
        if let Some(form) = &q.form {
            if q.index > 0 {
                let back = key.clone();
                buttons = buttons.child(pill("form-back", tr("Back"), false, c, cx, move |t, w, cx| {
                    t.form_step(&back, FormAction::Back, w, cx)
                }))
            }
            if let Some(field) = form.fields.get(q.index) {
                let count = form.fields.len();
                content = content.child(
                    row()
                        .flex_shrink_0()
                        .gap(px(8.))
                        .child(
                            label(field.title.clone())
                                .font_weight(FontWeight::MEDIUM)
                                .flex_1(),
                        )
                        .child(
                            label(format!("{} / {count}", q.index + 1))
                                .text_size(px(12.))
                                .text_color(rgb(c.muted)),
                        ),
                );
                if !field.description.is_empty() {
                    content = content.child(
                        div()
                            .text_size(px(13.))
                            .text_color(rgb(c.muted))
                            .child(field.description.clone()),
                    )
                }
                if field.options.is_empty() {
                    content =
                        content.child(Input::new(&self.answer).aria_label(field.title.clone()));
                } else {
                    for (i, (name, _)) in field.options.iter().enumerate() {
                        let selected = form.selected.contains(&i);
                        let expected = key.clone();
                        content = content.child(
                            tile(("form-option", i), cx, move |t, w, cx| {
                                t.form_step(&expected, FormAction::Toggle(i), w, cx)
                            })
                            .flex_shrink_0()
                            .w_full()
                            .gap(px(8.))
                            .p(px(8.))
                            .rounded(px(9.))
                            .bg(rgb(if selected { c.selected } else { c.raised }))
                            .hover(move |s| s.bg(rgb(c.badge)))
                            .child(icon(
                                if selected {
                                    "check"
                                } else if field.multiple {
                                    "square"
                                } else {
                                    "circle"
                                },
                                14.,
                                if selected { c.good } else { c.muted },
                            ))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .text_size(px(13.5))
                                    .child(name.clone()),
                            ),
                        )
                    }
                }
                if let Some(err) = &form.error {
                    content = content.child(
                        div()
                            .text_color(rgb(c.bad))
                            .text_size(px(13.))
                            .child(err.clone()),
                    )
                }
                if !field.required {
                    let skip = key.clone();
                    buttons =
                        buttons.child(pill("form-skip", tr("Skip"), false, c, cx, move |t, w, cx| {
                            t.form_step(&skip, FormAction::Skip, w, cx)
                        }))
                }
                buttons = buttons.child(pill(
                    "form-next",
                    if q.index + 1 == count {
                        tr("Review")
                    } else {
                        tr("Next")
                    },
                    true,
                    c,
                    cx,
                    move |t, w, cx| {
                        let text = t.answer.read(cx).value().to_string();
                        t.form_step(&key, FormAction::Next(text), w, cx)
                    },
                ))
            } else {
                if !form.fields.is_empty() {
                    content = content.child(
                        label(tr("Review your answers"))
                            .text_size(px(13.5))
                            .font_weight(FontWeight::MEDIUM),
                    );
                    for field in &form.fields {
                        if let Some(value) = form.values.get(&field.name) {
                            let text = value
                                .as_str()
                                .map(String::from)
                                .unwrap_or_else(|| value.to_string());
                            content = content.child(
                                col()
                                    .flex_shrink_0()
                                    .gap(px(3.))
                                    .child(
                                        label(field.title.clone())
                                            .text_size(px(12.))
                                            .text_color(rgb(c.muted)),
                                    )
                                    .child(div().text_size(px(13.5)).child(text)),
                            )
                        }
                    }
                }
                buttons = buttons.child(pill(
                    "form-send",
                    if form.fields.is_empty() {
                        "Allow once"
                    } else {
                        "Send answers"
                    },
                    true,
                    c,
                    cx,
                    move |t, w, cx| t.respond(&key, true, None, w, cx),
                ))
            }
        } else if let Some(url) = q.mcp_url() {
            let href = url.to_owned();
            let expected = key.clone();
            content = content.child(
                div()
                    .text_color(rgb(c.muted))
                    .text_size(px(13.))
                    .child(browser::host(url)),
            );
            buttons = buttons
                .child(pill(
                    "open-elicitation",
                    tr("Open in browser"),
                    false,
                    c,
                    cx,
                    move |t, _, cx| {
                        if t.session.request_key().as_ref() == Some(&expected) {
                            cx.open_url(&href)
                        }
                    },
                ))
                .child(pill(
                    "complete-url",
                    tr("Done"),
                    true,
                    c,
                    cx,
                    move |t, w, cx| t.respond(&key, true, None, w, cx),
                ))
        } else {
            let msg = if s(&q.params, "mode") == "openai/userVerification" {
                "This request needs device verification in the official app."
            } else {
                "This form’s controls aren’t supported by this client."
            };
            content = content.child(div().text_size(px(13.)).text_color(rgb(c.muted)).child(msg))
        }
        col()
            .w(px(width))
            .rounded(px(16.))
            .border_1()
            .border_color(rgb(c.border))
            .bg(rgb(c.pop))
            .p(px(13.))
            .mb(px(8.))
            .gap(px(12.))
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
            .child(buttons)
    }
}
