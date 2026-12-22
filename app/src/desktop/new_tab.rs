//! Native workspace start page. The address field is shared with a web tab.
//! File names are matched by the local app server, never a search suggestions API.
use super::*;
#[derive(Clone, Debug)]
enum Choice {
    Web(String),
    File(String),
    Switch(u64),
}
#[derive(Default)]
pub(super) struct Launcher {
    pub(super) index: Option<usize>,
    revision: u64,
    customizing: bool,
}
const TOOLS: &[(&str, &str, &str)] = &[
    ("subagents", "bot", "Subagents"),
    ("sources", "sources-link", "Sources"),
    ("summary", "list-tree", "Summary"),
    ("files", "folder", "Files"),
    ("terminal", "square-terminal", "Terminal"),
    ("review", "git-branch", "Изменения"),
    ("chat", "message-square", "Chat"),
    ("search", "search", "Search"),
    ("history", "history", "History"),
    ("bookmarks", "bookmark", "Bookmarks"),
    ("skills", "blocks", "Skills"),
    ("apps", "puzzle", "Plugins"),
];
const DEFAULTS: &[&str] = &["subagents", "sources", "files", "terminal", "review", "summary"];
impl Desktop {
    pub(super) fn blank_web(&self) -> bool {
        self.panel == Some(Panel::Browser)
            && self.browser.current().is_some_and(|p| p.url.is_empty())
    }
    pub(super) fn address_changed(&mut self, value: &str, w: &mut Win, cx: &mut Cx) {
        self.launcher.index = None;
        self.launcher.revision += 1;
        if self.blank_web() {
            cx.notify()
        }
        let revision = self.launcher.revision;
        let dir = self.chat().info.cwd.clone();
        let query = value.trim().to_owned();
        if !self.blank_web()
            || dir.is_empty()
            || query.is_empty()
            || query.contains("://")
            || query.len() > 255
        {
            return;
        }
        cx.spawn_in(w, async move |weak, ctx| {
            ctx.background_executor()
                .timer(Duration::from_millis(170))
                .await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                if t.launcher.revision == revision
                    && t.blank_web()
                    && t.modal.is_none()
                    && t.address.focus_handle(cx).is_focused(w)
                    && t.chat().info.cwd == dir
                {
                    t.session.match_files(&dir, &query);
                    cx.notify()
                }
            });
        })
        .detach();
    }
    fn choices_for_address(&self, text: &str) -> Vec<(String, String, &'static str, Choice)> {
        let mut rows = vec![];
        let term = text.to_lowercase();
        if !term.is_empty() {
            let source = &self.session.matches;
            if source.root == self.chat().info.cwd && source.query == text {
                for (rel, path) in source.files.iter().take(8) {
                    rows.push((
                        file_name(path),
                        rel.clone(),
                        "file-text",
                        Choice::File(path.clone()),
                    ))
                }
            }
            for b in self
                .saved
                .library
                .items
                .iter()
                .filter(|b| {
                    b.name.to_lowercase().contains(&term) || b.url.to_lowercase().contains(&term)
                })
                .take(4)
            {
                rows.push((
                    b.name.clone(),
                    browser::host(&b.url),
                    "bookmark",
                    Choice::Web(b.url.clone()),
                ))
            }
        }
        for tab in self
            .browser
            .tabs
            .iter()
            .filter(|t| {
                !t.url.is_empty()
                    && (term.is_empty()
                        || t.label().to_lowercase().contains(&term)
                        || t.url.to_lowercase().contains(&term))
            })
            .rev()
            .take(5)
        {
            rows.push((
                tab.label(),
                "Switch to tab".into(),
                "globe",
                Choice::Switch(tab.id),
            ))
        }
        if !term.is_empty() && self.chat().temporary.is_none() {
            let mut added = 0;
            for page in &self.history.rows {
                if (page.title.to_lowercase().contains(&term)
                    || page.url.to_lowercase().contains(&term))
                    && !self.browser.tabs.iter().any(|t| t.url == page.url)
                    && !rows
                        .iter()
                        .any(|(_, _, _, item)| matches!(item,Choice::Web(url) if url==&page.url))
                {
                    rows.push((
                        page.title.clone(),
                        browser::host(&page.url),
                        "history",
                        Choice::Web(page.url.clone()),
                    ));
                    added += 1;
                    if added == 3 {
                        break;
                    }
                }
            }
        }
        if !term.is_empty()
            && !local_path(text)
            && let Some(url) = browser::resolve(text)
        {
            let title = if url.starts_with("https://www.google.com/search?") {
                format!("Search the web for ‘{text}’")
            } else {
                url.clone()
            };
            rows.push((title, String::new(), "search", Choice::Web(url)))
        }
        rows
    }
    pub(super) fn address_key(&mut self, key: &str, w: &mut Win, cx: &mut Cx) -> bool {
        if self.modal.is_some()
            || self.menu.is_some()
            || !self.blank_web()
            || !self.address.focus_handle(cx).is_focused(w)
            || !matches!(key, "up" | "down" | "enter")
            || self.address.read(cx).is_composing()
        {
            return false;
        }
        let text = self.address.read(cx).value().trim().to_string();
        let choices = self.choices_for_address(&text);
        if key == "enter" {
            if let Some((_, _, _, action)) = self.launcher.index.and_then(|i| choices.get(i)) {
                self.choose_address(action, w, cx);
                return true;
            }
            if let Some((_, _, _, action)) = choices.iter().find(|(title, info, _, choice)| {
                matches!(choice, Choice::File(_))
                    && (info
                        .replace('\\', "/")
                        .eq_ignore_ascii_case(&text.replace('\\', "/"))
                        || title.eq_ignore_ascii_case(&text))
            }) {
                self.choose_address(action, w, cx);
                return true;
            }
            if local_path(&text) {
                self.follow_local(&text, w, cx);
                return true;
            }
            return false;
        }
        let len = choices.len();
        if len == 0 {
            return false;
        }
        let i = if key == "up" {
            (self.launcher.index.unwrap_or(0) + len - 1) % len
        } else {
            self.launcher.index.map_or(0, |i| (i + 1) % len)
        };
        self.launcher.index = Some(i);
        self.launch_scroll.scroll_to_item(i + 1);
        true
    }
    fn choose_address(&mut self, action: &Choice, w: &mut Win, cx: &mut Cx) {
        self.launcher.index = None;
        match action {
            Choice::Web(url) => self.open_url(url, w, cx),
            Choice::File(path) => self.follow_local(path, w, cx),
            Choice::Switch(id) => {
                if let Some(index) = self.browser.tabs.iter().position(|p| p.id == *id) {
                    self.browser.select(index);
                    self.reveal_tab(w, cx);
                    w.focus(&self.focus, cx);
                    self.sync_url(w, cx)
                }
            }
        }
        cx.notify()
    }
    fn shortcuts(&self) -> Vec<&'static str> {
        let prefs = &self.prefs().new_tab_tools;
        if prefs.is_empty() {
            return DEFAULTS.to_vec();
        }
        TOOLS
            .iter()
            .filter(|(k, _, _)| prefs.iter().any(|v| v == k))
            .map(|(k, _, _)| *k)
            .collect()
    }
    fn use_shortcut(&mut self, key: &str, w: &mut Win, cx: &mut Cx) {
        if self.launcher.customizing {
            let mut current = self
                .shortcuts()
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            if current.iter().any(|v| v == key) {
                if current.len() > 1 {
                    current.retain(|v| v != key)
                }
            } else {
                current.push(key.to_string())
            }
            self.session.prefs.new_tab_tools = current;
            self.session.save();
        } else {
            match key {
                "chat" => {
                    self.new_chat(String::new(), w, cx);
                    self.close_panel(w, cx)
                }
                "subagents" => self.replace_blank_tab_with_panel(Panel::Agents, w, cx),
                "sources" => self.replace_blank_tab_with_panel(Panel::Sources, w, cx),
                "summary" => self.replace_blank_tab_with_panel(Panel::Summary, w, cx),
                "files" => self.replace_blank_tab_with_panel(Panel::Files, w, cx),
                "review" => self.replace_blank_tab_with_panel(Panel::Review, w, cx),
                "terminal" => self.replace_blank_tab_with_panel(Panel::Terminal, w, cx),
                "apps" => self.show_modal(Modal::Plugins, w, cx),
                "skills" => self.show_modal(Modal::Skills, w, cx),
                "history" => self.show_modal(Modal::History, w, cx),
                "bookmarks" => self.show_modal(Modal::Bookmarks, w, cx),
                _ => self.show_modal(Modal::Search, w, cx),
            }
        }
        cx.notify()
    }
    pub(super) fn start_page(&self, width: f32, cx: &mut Cx) -> Div {
        let c = self.colors();
        let editor = self.address.read(cx).value();
        let text = editor.trim();
        let w = (width - 35.).clamp(172., 576.);
        let mut page = col()
            .id("page-tools")
            .flex_1()
            .w_full()
            .items_center()
            .overflow_y_scroll()
            .pt(px(if text.is_empty() { 30. } else { 7. }))
            .pb(px(16.));
        let mut content = col().w(px(w)).flex_shrink_0();
        if text.is_empty() {
            let custom = self.launcher.customizing;
            let mut title = row()
                .h(px(24.))
                .gap(px(10.))
                .text_size(px(13.))
                .text_color(rgb(c.muted))
                .child(label(tr("Open")).font_weight(FontWeight::MEDIUM))
                .child(space());
            if custom {
                title = title.child(
                    tile("reset-tools", cx, |t, _, _| {
                        t.session.prefs.new_tab_tools.clear();
                        t.session.save()
                    })
                    .child(tr("Reset to default"))
                    .text_size(px(12.))
                    .hover(move |s| s.text_color(rgb(c.fg))),
                )
            }
            title = title.child(
                tile("customize-tools", cx, |t, _, _| {
                    t.launcher.customizing = !t.launcher.customizing
                })
                .rounded_md()
                .px(px(7.))
                .h(px(22.))
                .hover(move |s| s.bg(rgb(c.raised)).text_color(rgb(c.fg)))
                .child(tr(if custom { "Done" } else { "Customize" })),
            );
            content = content.child(title);
            let active = self.shortcuts();
            let count = if width >= 466. { 4 } else { 2 };
            let tools = TOOLS
                .iter()
                .copied()
                .filter(|(id, _, _)| custom || active.contains(id))
                .collect::<Vec<_>>();
            let btn = (w - 8. * (count - 1) as f32) / count as f32;
            for chunk in tools.chunks(count) {
                let mut buttons = row().w_full().gap(px(8.)).mt(px(8.));
                for &(key, glyph, label_text) in chunk {
                    let selected = active.contains(&key);
                    buttons = buttons.child(
                        tile(
                            SharedString::from(format!("new-tab-tool-{key}")),
                            cx,
                            move |t, w, cx| t.use_shortcut(key, w, cx),
                        )
                        .w(px(btn))
                        .h(px(42.))
                        .rounded(px(10.))
                        .bg(rgb(c.raised))
                        .px(px(10.))
                        .gap(px(7.))
                        .text_size(px(13.))
                        .hover(move |s| s.bg(rgb(c.badge)))
                        .child(icon(glyph, 15., c.subtle))
                        .child(label(tr(label_text)).flex_1())
                        .when(custom, |v| {
                            v.child(icon(
                                if selected { "check" } else { "plus" },
                                13.,
                                if selected { c.good } else { c.muted },
                            ))
                        }),
                    )
                }
                content = content.child(buttons)
            }
        }
        let choices = self.choices_for_address(text);
        if !choices.is_empty() {
            let heading = tr(if text.is_empty() {
                "Suggested"
            } else {
                "Address suggestions"
            });
            let mut results = col()
                .id("address-matches")
                .track_scroll(&self.launch_scroll)
                .w_full()
                .max_h(px((self.last_bounds.1 - 205.).max(110.)))
                .overflow_y_scroll()
                .gap(px(2.));
            results = results.child(
                label(heading)
                    .text_size(px(13.))
                    .text_color(rgb(c.muted))
                    .font_weight(FontWeight::MEDIUM)
                    .mt(px(if text.is_empty() { 27. } else { 5. }))
                    .mb(px(7.))
                    .flex_shrink_0(),
            );
            for (i, (title, info, glyph, choice)) in choices.into_iter().enumerate() {
                results = results.child(
                    tile(("address-hit", i), cx, move |t, w, cx| {
                        t.choose_address(&choice, w, cx)
                    })
                    .w_full()
                    .flex_shrink_0()
                    .h(px(43.))
                    .rounded(px(9.))
                    .gap(px(9.))
                    .px(px(8.))
                    .when(self.launcher.index == Some(i), |v| v.bg(rgb(c.raised)))
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .child(icon(glyph, 16., c.muted))
                    .child(
                        col()
                            .flex_1()
                            .child(label(title).text_size(px(13.5)))
                            .when(!info.is_empty(), |v| {
                                v.child(label(info).text_color(rgb(c.muted)).text_size(px(12.)))
                            }),
                    ),
                )
            }
            content = content.child(results);
        }
        page = page.child(content);
        col().flex_1().w_full().child(page)
    }
}
fn local_path(s: &str) -> bool {
    s.starts_with("./")
        || s.starts_with("../")
        || s.starts_with('/')
        || s.contains('\\')
        || (s.as_bytes().get(1) == Some(&b':') && s.as_bytes().get(2) == Some(&b'/'))
}
