use super::*;

impl Desktop {
    pub(super) fn queue_shortcut(&self) -> &'static str {
        if self.prefs().enter_submits(&self.chat().draft.text) {
            "Ctrl+Enter"
        } else {
            "Ctrl+Shift+Enter"
        }
    }
    pub(super) fn alternate_send(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.chat().turn.is_none() || self.chat().sending.is_some() {
            return;
        }
        self.send_action(!self.prefs().queue_default, w, cx)
    }
    pub(super) fn queued_messages(&self, width: f32, cx: &mut Cx) -> Option<Div> {
        let chat = self.chat();
        let queue = &chat.queue;
        if queue.rows.is_empty() && queue.incoming.is_none() {
            return None;
        }
        let c = self.colors();
        let mut list = col()
            .id("queue-list")
            .w_full()
            .max_h(px(117.))
            .overflow_y_scroll();
        for (i, row_data) in queue.rows.iter().enumerate() {
            let name = row_data.preview();
            let key = row_data.id.clone();
            let menu_id = key.clone();
            let mut entry = row()
                .w_full()
                .h(px(35.))
                .gap(px(6.))
                .flex_shrink_0()
                .child(icon("clock", 14., c.muted))
                .child(
                    tile(("queue-edit", i), cx, move |t, w, cx| {
                        if let Some(message) = t.chat().queue.find(&key).cloned() {
                            t.edit_queued_dialog(message, w, cx)
                        }
                    })
                    .min_w_0()
                    .flex_1()
                    .h_full()
                    .child(
                        label(name)
                            .text_size(px(13.))
                            .text_color(rgb(c.subtle))
                            .flex_1(),
                    )
                    .tooltip_show_delay(Duration::from_millis(200))
                    .tooltip(move |w, cx| {
                        fast_tooltip(
                            tr("Preview queued message"),
                            None,
                            c,
                            c.bg == 0xffffff,
                            w,
                            cx,
                        )
                    }),
                );
            if !chat.busy() && !queue.pending {
                let msg = row_data.clone();
                entry = entry.child(
                    tile(("queue-run", i), cx, move |t, _, _| {
                        t.session.run_queued(&msg)
                    })
                    .h(px(25.))
                    .px(px(8.))
                    .rounded_full()
                    .text_size(px(12.))
                    .bg(rgb(c.badge))
                    .hover(move |s| s.bg(rgb(c.selected)))
                    .child(if queue.paused { "Resume" } else { "Send" }),
                );
            }
            list = list.child(
                entry.child(
                    tile(("queue-options", i), cx, move |t, _, _| {
                        t.target = menu_id.clone();
                        t.popup(Menu::Queued);
                    })
                    .rounded_full()
                    .justify_center()
                    .size(px(25.))
                    .flex_shrink_0()
                    .hover(move |s| s.bg(rgb(c.selected)))
                    .child(icon("ellipsis", 15., c.subtle))
                    .tooltip_show_delay(Duration::from_millis(200))
                    .tooltip(move |w, cx| {
                        fast_tooltip(
                            tr("Queued message actions"),
                            None,
                            c,
                            c.bg == 0xffffff,
                            w,
                            cx,
                        )
                    }),
                ),
            )
        }
        if queue.incoming.is_some() {
            list = list.child(
                row()
                    .h(px(32.))
                    .gap(px(6.))
                    .text_size(px(13.))
                    .text_color(rgb(c.muted))
                    .child(self.spinner(50001, c.muted))
                    .child("Adding to queue…"),
            )
        }
        Some(
            col()
                .w(px(width))
                .bg(rgb(c.raised))
                .px(px(11.))
                .py(px(2.))
                .mb(px(5.))
                .rounded(px(15.))
                .border_1()
                .border_color(rgb(c.border))
                .child(list),
        )
    }
    pub(super) fn edit_queued_dialog(&mut self, message: Queued, w: &mut Win, cx: &mut Cx) {
        let text = message.text();
        self.session.chat_mut().queue.editing = Some(message);
        self.show_modal(Modal::EditQueued, w, cx);
        self.queue_field.update(cx, |field, c| {
            let end = text.len();
            field.set_value(text, w, c);
            field.set_selected_range(end..end, c);
            field.focus(w, c)
        })
    }
    pub(super) fn queue_dialog(&self, c: Colors, cx: &mut Cx) -> Div {
        let mut content = col().w_full().gap(px(13.));
        let Some(old) = &self.chat().queue.editing else {
            return content.child(tr("This queued message is unavailable."));
        };
        let current = self.chat().queue.find(&old.id);
        if current != Some(old) {
            content=content.child(div().text_color(rgb(c.muted)).child(tr("The message changed or has already been sent. Your draft edit will not be applied.")))
        }
        if old.editable() {
            content = content.child(
                div().bg(rgb(c.bg)).rounded(px(13.)).p(px(8.)).child(
                    Textarea::new(&self.queue_field)
                        .appearance(false)
                        .bordered(false)
                        .aria_label(tr("Edit queued message"))
                        .text_size(px(14.))
                        .line_height(px(21.)),
                ),
            )
        } else {
            content = content.child(div().child(old.text()))
        }
        let others = old
            .input
            .as_array()
            .into_iter()
            .flatten()
            .filter(|v| s(v, "type") != "text")
            .count();
        if others != 0 {
            content = content.child(
                label(format!(
                    "{others} attached item{}",
                    if others == 1 { "" } else { "s" }
                ))
                .text_size(px(13.))
                .text_color(rgb(c.muted)),
            )
        }
        let actions = row()
            .justify_end()
            .gap(px(8.))
            .child(pill("cancel-queue", tr("Close"), false, c, cx, |t, w, cx| {
                t.dismiss(w, cx)
            }))
            .when(
                old.editable() && current == Some(old) && !self.chat().queue.pending,
                |s| {
                    s.child(pill("apply-queue", tr("Save"), true, c, cx, |t, w, cx| {
                        t.commit_dialog(w, cx)
                    }))
                },
            );
        content.child(actions)
    }
}
