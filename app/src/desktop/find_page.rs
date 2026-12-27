use super::*;
pub(super) struct FindPage {
    pub(super) input: Entity<InputState>,
    pub(super) tab: Option<u64>,
    pub(super) matches: Option<Result<(usize, usize), ()>>,
    pub(super) query: u64,
    case: bool,
}
impl FindPage {
    pub fn new(w: &mut Win, cx: &mut Cx) -> Self {
        Self {
            input: cx.new(|c| InputState::new(w, c).placeholder(tr("Find in page…"))),
            tab: None,
            matches: None,
            query: 0,
            case: false,
        }
    }
    pub fn receive(&mut self, id: u64, query: u64, count: Result<(usize, usize), ()>) {
        if self.tab == Some(id) && query == self.query {
            self.matches = Some(count)
        }
    }
}
impl Desktop {
    pub(super) fn toggle_tab_mute(&self, id: u64) {
        if let Some(t) = self.browser.tabs.iter().find(|t| t.id == id)
            && let Some(web) = &t.view
        {
            web.mute(!t.muted)
        }
    }
    pub(super) fn tab_to_right(&mut self, duplicate: bool, w: &mut Win, cx: &mut Cx) {
        let Some(i) = self.tab_target() else { return };
        let url = self.browser.tabs[i].url.clone();
        let next = self.browser.tabs.get(i + 1).map(|v| v.id);
        self.add_tab(w, cx);
        if let Some(next) = next
            && let Some(tab) = self.browser.current()
        {
            self.browser.move_tab(tab.id, next);
        }
        if duplicate && browser::allowed(&url) {
            self.browser.navigate(&url);
            w.focus(&self.focus, cx);
            self.sync_url(w, cx)
        }
        self.reveal_tab(w, cx)
    }
    pub(super) fn stop_finding(&mut self) {
        if let Some(id) = self.find_page.tab.take()
            && let Some(tab) = self.browser.tabs.iter().find(|v| v.id == id)
            && let Some(page) = &tab.view
        {
            page.end_find()
        }
        self.find_page.matches = None;
        self.find_page.query += 1
    }
    pub(super) fn check_find_target(&mut self) {
        if let Some(id) = self.find_page.tab
            && (self.panel != Some(Panel::Browser)
                || self.current_annotation()
                || self
                    .browser
                    .current()
                    .is_none_or(|tab| tab.id != id || tab.error.is_some() || tab.loading))
        {
            self.stop_finding()
        }
    }
    pub(super) fn open_page_find(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.panel != Some(Panel::Browser) || self.current_annotation() {
            return;
        }
        let Some(tab) = self
            .browser
            .current()
            .filter(|t| t.view.is_some() && !t.loading)
        else {
            return;
        };
        let id = tab.id;
        self.clear_finder();
        if self.find_page.tab != Some(id) {
            self.stop_finding();
            self.find_page.tab = Some(id);
            self.find_page
                .input
                .update(cx, |s, c| s.set_value("", w, c))
        }
        self.find_page.input.update(cx, |s, c| {
            s.focus(w, c);
            s.select_all(w, c)
        });
        cx.notify();
    }
    pub(super) fn run_find(&mut self, term: String, w: &mut Win, cx: &mut Cx) {
        let Some(id) = self.find_page.tab else { return };
        self.find_page.matches = None;
        self.find_page.query += 1;
        let generation = self.find_page.query;
        if term.is_empty() {
            if let Some(page) = self.browser.view() {
                page.end_find()
            }
            cx.notify();
            return;
        }
        if term.len() > 16384 || term.contains('\0') {
            self.find_page.matches = Some(Err(()));
            cx.notify();
            return;
        }
        cx.spawn_in(w, async move |weak, ctx| {
            ctx.background_executor()
                .timer(Duration::from_millis(95))
                .await;
            let _ = weak.update(ctx, |t, _| {
                if t.find_page.tab == Some(id)
                    && t.find_page.query == generation
                    && t.browser.current().is_some_and(|v| v.id == id)
                    && let Some(page) = t.browser.view()
                {
                    page.begin_find(generation, term, t.find_page.case)
                }
            });
        })
        .detach();
        cx.notify()
    }
    pub(super) fn find_page_key(&mut self, key: &Keystroke, w: &mut Win, cx: &mut Cx) -> bool {
        if self.find_page.tab.is_none() || self.menu.is_some() || self.modal.is_some() {
            return false;
        }
        let focused = self.find_page.input.focus_handle(cx).is_focused(w);
        match key.key.as_str() {
            "escape" if focused || self.focus.is_focused(w) => {
                self.stop_finding();
                w.focus(&self.focus, cx)
            }
            "enter" if focused => self.find_move(key.modifiers.shift),
            "f3" => self.find_move(key.modifiers.shift),
            _ => return false,
        }
        true
    }
    pub(super) fn toggle_find_case(&mut self, w: &mut Win, cx: &mut Cx) {
        self.find_page.case = !self.find_page.case;
        self.run_find(self.find_page.input.read(cx).value().to_string(), w, cx)
    }
    fn find_move(&self, up: bool) {
        if let Some(p) = self.browser.view() {
            p.next_result(up)
        }
    }
    pub(super) fn page_find_bar(&self, width: f32, c: Colors, cx: &mut Cx) -> Div {
        let progress = match self.find_page.matches {
            Some(Ok((n, k))) => format!("{n}/{k}"),
            Some(Err(())) => "Unavailable".to_owned(),
            None => String::new(),
        };
        row()
            .w_full()
            .h(px(39.))
            .gap(px(4.))
            .px(px(9.))
            .pb(px(6.))
            .flex_shrink_0()
            .child(
                row()
                    .h(px(31.))
                    .rounded(px(11.))
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    .bg(rgb(c.raised))
                    .px(px(9.))
                    .when(width > 340., |s| s.child(icon("search", 14., c.muted)))
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.find_page.input)
                                .appearance(false)
                                .bordered(false)
                                .text_size(px(13.))
                                .aria_label(tr("Find in page")),
                        ),
                    )
                    .child(
                        label(progress)
                            .text_color(rgb(c.muted))
                            .text_size(px(12.))
                            .max_w(px(87.)),
                    ),
            )
            .child(
                button(
                    "find-case",
                    "case-sensitive",
                    "Match case",
                    c,
                    cx,
                    Self::toggle_find_case,
                )
                .when(self.find_page.case, |s| s.bg(rgb(c.selected))),
            )
            .child(button(
                "find-up",
                "chevron-up",
                "Previous match  Shift+Enter",
                c,
                cx,
                |t, _, _| t.find_move(true),
            ))
            .child(button(
                "find-down",
                "chevron-down",
                "Next match  Enter",
                c,
                cx,
                |t, _, _| t.find_move(false),
            ))
            .child(button(
                "end-browser-find",
                "x",
                "Close  Esc",
                c,
                cx,
                |t, w, cx| {
                    t.stop_finding();
                    w.focus(&t.focus, cx)
                },
            ))
    }
}
