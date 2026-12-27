use super::*;
use browser::Intent;
impl Desktop {
    fn save_visit(&self, id: u64) -> bool {
        self.chat().temporary.is_none() && self.browser.tabs.iter().any(|v| v.id == id)
    }
    pub(super) fn page_title(&mut self, id: u64, title: &str) {
        let keep = self.save_visit(id);
        if let Some(t) = self.browser.live_tab(id) {
            t.title = one_line(title, 140);
            if keep && !t.loading {
                self.history.title(&t.url, &t.title)
            }
        }
    }
    pub(super) fn page_location(&mut self, id: u64, url: String, loading: Option<bool>) {
        if !browser::allowed(&url) {
            return;
        }
        if self
            .browser
            .pending
            .as_ref()
            .is_some_and(|p| p.id == id && (p.url != url || loading == Some(true)))
        {
            self.browser.cancel()
        }
        let keep = loading == Some(false) && self.save_visit(id);
        if let Some(t) = self.browser.live_tab(id) {
            if browser::host(&t.url) != browser::host(&url) {
                t.favicon = None;
                t.title = browser::host(&url)
            }
            t.url = url;
            if let Some(loading) = loading {
                t.loading = loading
            }
            if keep {
                self.history.remember(&t.url, &t.title)
            }
        }
    }
    pub(super) fn reveal_tab(&self, w: &mut Win, cx: &mut Cx) {
        let scroll = self.web_tabs.clone();
        let i = self.active_workspace_tab;
        w.on_next_frame(move |_, _| scroll.scroll_to_item(i));
        cx.notify()
    }
    pub(super) fn reopen_tab(&mut self, w: &mut Win, cx: &mut Cx) {
        if let Some(url) = self.browser.closed.pop() {
            self.open_url(&url, w, cx)
        }
    }
    pub(super) fn tab_target(&self) -> Option<usize> {
        let id = self.target.parse::<u64>().ok()?;
        self.browser.tabs.iter().position(|v| v.id == id)
    }
    pub(super) fn begin_web_tool(&mut self, intent: Intent, w: &mut Win, cx: &mut Cx) {
        if self.browser.pending.is_some() {
            self.browser.cancel();
            cx.notify();
            return;
        }
        let Some(tab) = self.browser.current().filter(|v| !v.url.is_empty()) else {
            self.address.update(cx, |s, c| s.focus(w, c));
            return;
        };
        let id = tab.id;
        let url = tab.url.clone();
        let thread = self.session.active.clone();
        self.menu = None;
        cx.notify();
        cx.spawn_in(w, async move |weak, ctx| {
            // The WebView is temporarily hidden when a native menu overlaps it.
            ctx.background_executor()
                .timer(Duration::from_millis(120))
                .await;
            let token = weak
                .update(ctx, |t, cx| {
                    if t.panel != Some(Panel::Browser)
                        || t.session.active != thread
                        || t.modal.is_some()
                        || t.browser
                            .current()
                            .is_none_or(|v| v.id != id || v.url != url || !v.visible)
                    {
                        return None;
                    }
                    let token = t.browser.begin(thread, intent);
                    if token.is_none() {
                        t.session.banner = Some("Wait for the page to finish loading.".into())
                    }
                    cx.notify();
                    token
                })
                .ok()
                .flatten();
            let Some(token) = token else { return };
            if intent != Intent::Element {
                ctx.background_executor()
                    .timer(Duration::from_secs(10))
                    .await;
            } else {
                for _ in 0..960 {
                    ctx.background_executor()
                        .timer(Duration::from_millis(125))
                        .await;
                    if !weak
                        .update(ctx, |t, _| t.browser.poll_selection(&token))
                        .unwrap_or(false)
                    {
                        return;
                    }
                }
            }
            let _ = weak.update(ctx, |t, cx| {
                if t.browser.pending.as_ref().is_some_and(|p| p.token == token) {
                    t.browser.cancel();
                    if intent != Intent::Element {
                        t.session.banner = Some("The page image timed out.".into())
                    }
                    cx.notify()
                }
            });
        })
        .detach()
    }
    pub(super) fn accept_page_image(
        &mut self,
        id: u64,
        token: &str,
        result: Result<Vec<u8>, String>,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        if self.panel != Some(Panel::Browser) || self.modal.is_some() {
            return;
        }
        let Some(intent) = self
            .browser
            .pending
            .as_ref()
            .map(|p| p.intent)
            .filter(|i| *i != Intent::Element)
        else {
            return;
        };
        let Some(pending) = self.browser.accept(id, token, &self.session.active, intent) else {
            return;
        };
        let bytes = match result {
            Ok(data) => data,
            Err(e) => {
                self.session.banner = Some(e);
                return;
            }
        };
        if intent == Intent::Annotate {
            self.start_annotation(pending, bytes, w, cx);
            return;
        }
        match media::clipboard_file(&gpui::Image::from_bytes(ImageFormat::Png, bytes)) {
            Ok(path) => {
                self.attach(&[path]);
                self.return_from_web(w, cx)
            }
            Err(e) => {
                self.session.banner = Some(format!("{} {e}", tr("Could not attach the browser image.")))
            }
        }
    }
    pub(super) fn accept_web_element(
        &mut self,
        id: u64,
        token: &str,
        result: &str,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        if self.panel != Some(Panel::Browser) {
            return;
        }
        let Some(source) = self
            .browser
            .accept(id, token, &self.session.active, Intent::Element)
        else {
            return;
        };
        if let Some(preview) = browser::excerpt(result, &source.url) {
            if let Some(view) = self.browser.view() {
                view.focus_parent()
            }
            self.excerpt = preview;
            self.show_modal(Modal::BrowserExcerpt, w, cx)
        }
    }
    pub(super) fn return_from_web(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.last_bounds.0 < 700. {
            self.close_panel(w, cx)
        } else {
            self.web_zoom = false;
            self.focus_editor(w, cx)
        }
    }
}
