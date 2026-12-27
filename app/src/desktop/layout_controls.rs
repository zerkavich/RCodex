//! Full view, split view and hidden panels all retain the same underlying
//! documents, shells and web pages. Compact windows use full view for panels.
use super::*;
impl Desktop {
    fn restore_panel(&mut self, w: &mut Win, cx: &mut Cx) {
        let panel = match self.hidden_panel.take() {
            Some(Panel::Terminal) if self.terminal.is_some() => Panel::Terminal,
            Some(Panel::Side) if self.side_thread().is_some() => Panel::Side,
            Some(Panel::Terminal | Panel::Side) | None => Panel::Summary,
            Some(panel) => panel,
        };
        self.open_panel(panel, w, cx);
    }
    pub(super) fn toggle_workspace(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.panel.is_some() {
            self.close_panel(w, cx)
        } else {
            self.restore_panel(w, cx)
        }
    }
    pub(super) fn step_layout(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.panel.is_some() && self.web_zoom && self.last_bounds.0 >= 700. {
            self.web_zoom = false;
            self.focus_editor(w, cx)
        } else {
            self.toggle_workspace(w, cx)
        }
        cx.notify()
    }
    pub(super) fn full_view(&mut self, w: &mut Win, cx: &mut Cx) {
        let compact = self.last_bounds.0 < 700.;
        if self.panel.is_some() && (self.web_zoom || compact) {
            self.return_from_web(w, cx)
        } else {
            if self.panel.is_none() {
                self.restore_panel(w, cx)
            }
            self.web_zoom = !compact && self.panel.is_some();
            self.motion.drawer_open = false;
            if self.panel.is_some() && self.editor.focus_handle(cx).is_focused(w) {
                w.focus(&self.focus, cx)
            }
        }
        cx.notify()
    }
    pub(super) fn workspace_chat_tab(&self, c: Colors, cx: &mut Cx) -> Tile {
        let waiting = !self.chat().requests.is_empty();
        tile("focus-chat", cx, Self::return_from_web)
            .h(px(28.))
            .pl(px(8.))
            .pr(px(9.))
            .gap(px(6.))
            .rounded(px(8.))
            .flex_shrink_0()
            .text_size(px(12.75))
            .text_color(rgb(c.subtle))
            .hover(move |s| s.bg(rgb(c.hover)))
            .child(icon("message-square", 15., c.subtle))
            .child(tr("Chat"))
            .when(waiting, |s| s.child(icon("circle-alert", 13., 0xf0b063)))
            .when(!waiting && self.chat().busy(), |s| {
                s.child(self.spinner(120000, c.subtle))
            })
            .tooltip_show_delay(std::time::Duration::from_millis(200))
            .tooltip(move |w, cx| fast_tooltip(tr("Focus Chat  Alt+L"), None, c, c.bg == 0xffffff, w, cx))
    }
}
