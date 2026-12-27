use super::*;
impl Desktop {
    fn proposal_text(&self, cx: &App) -> Option<&str> {
        if self.dictation.active()
            || !self.editor.read(cx).value().is_empty()
            || self.editor.read(cx).is_composing()
        {
            return None;
        }
        self.session.suggestion()
    }
    fn accept_suggestion(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some(text) = self.proposal_text(cx).map(str::to_owned) else {
            return;
        };
        self.session.chat_mut().suggestion.dismiss();
        self.insert_text(text, w, cx)
    }
    pub(super) fn prediction_key(&mut self, key: &Keystroke, w: &mut Win, cx: &mut Cx) -> bool {
        if self.modal.is_some()
            || self.menu.is_some()
            || !self.editor.focus_handle(cx).is_focused(w)
            || self.proposal_text(cx).is_none()
        {
            return false;
        }
        if key.modifiers != Modifiers::default() {
            return false;
        }
        match key.key.as_str() {
            "tab" => self.accept_suggestion(w, cx),
            "escape" => {
                self.session.chat_mut().suggestion.dismiss();
                cx.notify()
            }
            _ => return false,
        }
        true
    }
    pub(super) fn prediction_view(&self, width: f32, c: Colors, cx: &mut Cx) -> Option<Tile> {
        let text = self.proposal_text(cx)?.to_owned();
        let pretty = one_line(&text, 340);
        let z = self.prefs().zoom;
        let compact = width < 450.;
        let tip = SharedString::from(text);
        Some(
            tile("next-message", cx, Self::accept_suggestion)
                .absolute()
                .left(px(4.))
                .right(px(4.))
                .top(px(1.))
                .h(px(27. * z))
                .px(px(1.))
                .gap(px(6.))
                .rounded(px(7.))
                .bg(rgb(c.compose))
                .text_color(rgb(c.muted))
                .child(
                    label(pretty)
                        .text_size(px(13.96 * z))
                        .line_height(px(22. * z))
                        .min_w_0(),
                )
                .child(
                    row()
                        .flex_shrink_0()
                        .gap(px(5.))
                        .text_color(rgb(c.muted))
                        .text_size(px(11.5))
                        .when(!compact, |s| s.child(tr("Press")))
                        .child(
                            label("Tab")
                                .border_1()
                                .border_color(rgb(c.dim))
                                .line_height(px(16.))
                                .rounded(px(5.))
                                .px(px(4.)),
                        )
                        .when(!compact, |s| s.child(tr("to accept"))),
                )
                .tooltip_show_delay(std::time::Duration::from_millis(200))
                .tooltip(move |w, cx| fast_tooltip(tip.clone(), Some(340.), c, c.bg == 0xffffff, w, cx)),
        )
    }
}
