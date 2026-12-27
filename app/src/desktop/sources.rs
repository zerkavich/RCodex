//! Source links remain inert until the user selects them.
use super::*;
impl Desktop {
    pub(super) fn open_source(&mut self, key: &str, w: &mut Win, cx: &mut Cx) {
        let Some(entry) = self.chat().sources().into_iter().find(|s| s.key() == key) else {
            return;
        };
        if key.starts_with("web/") {
            self.open_url(&entry.target, w, cx)
        } else if key.starts_with("file/") {
            if picture::previewable(&entry.target)
                && self
                    .chat()
                    .messages
                    .iter()
                    .any(|m| m.images.iter().any(|i| i.path() == Some(&entry.target)))
            {
                self.show_gallery(vec![picture::Picture::Local(entry.target)], 0, w, cx)
            } else {
                self.follow_local(&entry.target, w, cx)
            }
        } else if let Some(index) = self
            .chat()
            .messages
            .iter()
            .position(|m| m.id == entry.target)
        {
            if !self.prefs().show_work {
                self.session.banner =
                    Some("Enable tool activity in Appearance to jump to a tool.".into());
                cx.notify();
                return;
            }
            if self.panel.is_some() && (self.web_zoom || self.last_bounds.0 < 700.) {
                self.close_panel(w, cx)
            }
            self.clear_finder();
            let compact = self.prefs().compact_tools;
            let flags = &mut self.session.chat_mut().expanded;
            if compact {
                flags.insert(entry.target);
            } else {
                flags.remove(&entry.target);
            }
            self.reveal_message(index);
            cx.notify()
        }
    }
    pub(super) fn page_results(
        &self,
        m: &Message,
        i: usize,
        c: Colors,
        cx: &mut Cx,
    ) -> Option<Div> {
        let resources = m.sources.as_ref()?;
        if resources.pages.is_empty() {
            return None;
        }
        let mut out = col().gap(px(3.)).w_full().mt(px(6.));
        for (j, entry) in resources.pages.iter().take(4).enumerate() {
            let to = entry.target.clone();
            let hint = to.clone();
            let site = browser::host(&to);
            let tag = SharedString::from(format!("page-hit-{i}-{j}"));
            out = out.child(
                tile(tag, cx, move |t, w, cx| t.open_url(&to, w, cx))
                    .w_full()
                    .px(px(10.))
                    .py(px(8.))
                    .gap(px(9.))
                    .rounded(px(10.))
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .bg(rgb(c.raised))
                    .child(icon("globe", 15., c.muted))
                    .child(
                        col()
                            .gap(px(1.))
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(
                                label(entry.title.clone())
                                    .text_size(px(13.5))
                                    .line_height(px(18.)),
                            )
                            .child(
                                label(site)
                                    .text_size(px(12.))
                                    .line_height(px(17.))
                                    .text_color(rgb(c.muted)),
                            ),
                    )
                    .child(icon("arrow-up-right", 13., c.muted))
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(hint.clone(), Some(340.), c, c.bg == 0xffffff, w, cx)),
            )
        }
        if resources.pages.len() > 4 {
            out = out.child(
                tile(("all-links", i), cx, |t, w, cx| {
                    t.show_modal(Modal::Sources, w, cx)
                })
                .p(px(6.))
                .text_color(rgb(c.subtle))
                .text_size(px(13.))
                .child(tr("View all sources")),
            )
        }
        Some(out)
    }
    #[cfg(debug_assertions)]
    pub(super) fn example_web(&mut self) {
        let examples = [
            serde_json::json!({"type":"webSearch","id":"search-test","query":"Rust on Windows","action":{"type":"search","queries":["Rust on Windows","GPUI"]},"results":[
                {"title":"The Rust Programming Language","url":"https://doc.rust-lang.org/book/"},
                {"title":"Rust by Example","url":"https://doc.rust-lang.org/rust-by-example/"}]}),
            serde_json::json!({"type":"webSearch","id":"open-test","query":"","action":{"type":"openPage","url":"https://github.com/openai/codex"}}),
            serde_json::json!({"type":"mcpToolCall","id":"tool-test","server":"workspace","tool":"list_files","status":"completed","arguments":{"path":"src"},"result":{"content":[{"type":"text","text":"main.rs"}]}}),
            serde_json::json!({"type":"commandExecution","id":"read-test","command":"Get-Content README.md","cwd":r"D:\CodexRust","status":"completed","commandActions":[{"type":"read","command":"Get-Content README.md","name":"README.md","path":"README.md"}]}),
        ];
        for item in examples {
            self.session.chat_mut().push(Message::parse(&item).unwrap())
        }
        self.session
            .chat_mut()
            .expanded
            .insert("search-test".into());
    }
}
