//! Composer completions. Results are bound to a byte range and a chat, so
//! keyboard and mouse acceptance cannot attach an old result to another draft.
use super::*;
use std::ops::Range;
#[derive(Clone, PartialEq, Eq, Debug)]
struct Trigger {
    channel: char,
    query: String,
    span: Range<usize>,
}
fn trigger(text: &str, caret: usize) -> Option<Trigger> {
    let before = text.get(..caret)?;
    if text
        .get(caret..)?
        .chars()
        .next()
        .is_some_and(|ch| !ch.is_whitespace())
    {
        return None;
    }
    let word = before.split_whitespace().next_back()?;
    if !before.ends_with(word) {
        return None;
    }
    let start = before.len() - word.len();
    let channel = word.chars().next()?;
    let query = word.get(1..)?;
    if !matches!(channel, '@' | '$' | '/') || query.len() > 128 {
        return None;
    }
    if channel == '/'
        && (!text[..start].trim().is_empty()
            || !text[caret..].trim().is_empty()
            || query.contains(['/', '\\']))
    {
        return None;
    }
    if channel == '$' && query.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(Trigger {
        channel,
        query: query.into(),
        span: start..caret,
    })
}
#[derive(Clone)]
enum Pick {
    Command(&'static str),
    File(String),
    Mention(String, String),
}
#[derive(Clone)]
struct Candidate {
    label: String,
    detail: String,
    icon: &'static str,
    pick: Pick,
}
#[derive(Default)]
pub(super) struct Completions {
    trigger: Option<Trigger>,
    selected: usize,
    serial: u64,
    scroll: ScrollHandle,
    project: String,
}
impl Completions {
    pub(super) fn close(&mut self) {
        self.trigger = None;
        self.serial = self.serial.wrapping_add(1);
        self.selected = 0
    }
}
const COMMANDS: &[(&str, &str, &str)] = &[
    ("/plan", "Toggle Plan mode", "list-checks"),
    ("/model", "Choose a model", "sparkles"),
    (
        "/permissions",
        "Change access for this chat",
        "shield-check",
    ),
    ("/goal", "Manage a chat goal", "target"),
    ("/skills", "Browse available skills", "blocks"),
    ("/plugins", "Choose an app or plugin", "puzzle"),
    ("/diff", "Review project changes", "git-branch"),
    ("/review", "Ask Codex to review code", "scan-search"),
    ("/files", "Open project files", "folder"),
    (
        "/agents",
        "View subagents in this conversation",
        "users-round",
    ),
    ("/mcp", "View MCP servers", "server"),
    ("/browser", "Open the browser", "globe"),
    ("/terminal", "Open the terminal", "square-terminal"),
    ("/status", "View context usage", "circle-dashed"),
    ("/compact", "Compact this conversation", "minimize-2"),
    ("/fork", "Fork this conversation", "git-fork"),
    ("/clear", "Start a chat in this folder", "square-pen"),
    ("/new", "Start a new chat", "square-plus"),
    ("/settings", "Open settings", "settings"),
    ("/help", "See keyboard shortcuts", "keyboard"),
];
impl Desktop {
    pub(super) fn run_command(&mut self, cmd: &str, w: &mut Win, cx: &mut Cx) -> bool {
        let (width, height) = self.last_bounds;
        self.click_xy = (
            width * 0.5,
            if self.session.is_new() {
                height * 0.5
            } else {
                height - 85.
            },
        );
        self.complete.close();
        match cmd {
            "/new" => self.new_chat(String::new(), w, cx),
            "/clear" => self.new_chat(self.chat().info.cwd.clone(), w, cx),
            "/compact" => self.session.compact(),
            "/fork" => self.session.fork(),
            "/skills" => self.show_modal(Modal::Skills, w, cx),
            "/plugins" | "/apps" => self.show_modal(Modal::Plugins, w, cx),
            "/plan" => self.toggle_planning(w, cx),
            "/goal" => self.show_modal(Modal::Goal, w, cx),
            "/model" => self.popup(Menu::Models),
            "/permissions" => self.popup(Menu::ComposerAccess),
            "/review" => self.popup(Menu::ReviewTarget),
            "/agents" => self.open_panel(Panel::Agents, w, cx),
            "/mcp" => {
                self.show_modal(Modal::Settings, w, cx);
                self.select_page(settings::Page::Mcp, cx)
            }
            "/diff" => self.open_panel(Panel::Review, w, cx),
            "/browser" => self.open_panel(Panel::Browser, w, cx),
            "/terminal" => self.open_panel(Panel::Terminal, w, cx),
            "/files" => self.open_panel(Panel::Files, w, cx),
            "/status" => self.popup(Menu::Usage),
            "/help" => self.open_keys(w, cx),
            "/settings" => self.show_modal(Modal::Settings, w, cx),
            _ => return false,
        }
        true
    }
    pub(super) fn update_completions(&mut self, w: &mut Win, cx: &mut Cx) {
        let field = self.editor.read(cx);
        let next = if field.is_composing() {
            None
        } else {
            trigger(self.chat().draft.text.as_str(), field.cursor())
        };
        if self.complete.trigger == next {
            return;
        }
        let prior = self.complete.trigger.as_ref().map(|t| t.channel);
        self.complete.close();
        let Some(input) = next else { return };
        let root = self.chat().info.cwd.clone();
        let query = input.query.clone();
        let serial = self.complete.serial;
        self.complete.scroll = ScrollHandle::new();
        let channel = input.channel;
        self.complete.trigger = Some(input);
        if channel == '/' || !self.session.ready {
            return;
        }
        if channel == '@'
            && prior != Some('@')
            && !self.session.catalog.loading_apps
            && !self.session.catalog.loading_plugins
            && self.session.plugins.is_empty()
            && self.session.catalog.apps.is_empty()
        {
            self.session.plugins()
        }
        if (prior != Some(channel) || self.complete.project != root)
            && (!self.session.catalog.loading_skills || self.complete.project != root)
        {
            self.complete.project = root.clone();
            self.session.skills();
        }
        if channel == '@' && !root.is_empty() && !query.is_empty() {
            let key = self.session.active.clone();
            cx.spawn_in(w, async move |weak, ctx| {
                ctx.background_executor()
                    .timer(Duration::from_millis(130))
                    .await;
                let _ = weak.update(ctx, |t, cx| {
                    if t.complete.serial == serial
                        && t.session.active == key
                        && t.chat().info.cwd == root
                    {
                        t.session.match_files(&root, &query);
                        cx.notify()
                    }
                });
            })
            .detach()
        }
    }
    fn candidates(&self) -> Vec<Candidate> {
        let Some(trigger) = &self.complete.trigger else {
            return vec![];
        };
        let q = trigger.query.to_lowercase();
        let mut items = Vec::new();
        let matches = |s: &str| q.is_empty() || s.to_lowercase().contains(&q);
        if trigger.channel == '/' {
            for &(command, detail, icon) in COMMANDS {
                if self.session.is_new() && matches!(command, "/fork" | "/compact" | "/goal") {
                    continue;
                }
                if matches(command) || matches(detail) {
                    items.push(Candidate {
                        label: command.into(),
                        detail: detail.into(),
                        icon,
                        pick: Pick::Command(command),
                    })
                }
            }
            items.sort_by_key(|c| !c.label[1..].starts_with(&q));
            return items;
        }
        if trigger.channel == '@' {
            let results = &self.session.matches;
            if !q.is_empty()
                && results.query == trigger.query
                && results.root == self.chat().info.cwd
            {
                for (rel, path) in results.files.iter().take(18) {
                    items.push(Candidate {
                        label: file_name(path),
                        detail: rel.clone(),
                        icon: "file",
                        pick: Pick::File(path.clone()),
                    })
                }
            }
            for x in self
                .session
                .plugins
                .iter()
                .chain(&self.session.catalog.apps)
                .filter(|v| matches(&v.name))
            {
                items.push(Candidate {
                    label: x.name.clone(),
                    detail: x.description.clone(),
                    icon: if x.path.starts_with("app://") {
                        "blocks"
                    } else {
                        "puzzle"
                    },
                    pick: Pick::Mention(x.name.clone(), x.path.clone()),
                })
            }
        }
        for skill in self.session.skills.iter().filter(|s| matches(&s.name)) {
            items.push(Candidate {
                label: format!("${}", skill.name),
                detail: skill.description.clone(),
                icon: "sparkles",
                pick: Pick::Mention(skill.name.clone(), skill.path.clone()),
            })
        }
        if !q.is_empty() {
            items.sort_by_key(|c| {
                let v = c.label.trim_start_matches('$').to_lowercase();
                (v != q, !v.starts_with(&q))
            })
        }
        items.truncate(60);
        items
    }
    fn accept_candidate(&mut self, serial: u64, pick: Pick, w: &mut Win, cx: &mut Cx) {
        if serial != self.complete.serial {
            return;
        }
        let Some(active) = self.complete.trigger.clone() else {
            return;
        };
        let input = self.editor.read(cx);
        if input.is_composing() || trigger(&input.value(), input.cursor()) != Some(active.clone()) {
            self.complete.close();
            return;
        }
        if let Pick::File(ref path) = pick {
            let root = PathBuf::from(self.cwd());
            let file = Path::new(path);
            if !file.is_file()
                || !root
                    .canonicalize()
                    .ok()
                    .zip(file.canonicalize().ok())
                    .is_some_and(|(r, p)| p.starts_with(r))
            {
                self.session.chat_mut().notice =
                    Some("This file is no longer in the project.".into());
                self.complete.close();
                return;
            }
        }
        self.complete.close();
        self.editor.update(cx, |s, c| {
            s.set_selected_range(active.span, c);
            s.replace("", w, c);
            s.focus(w, c)
        });
        self.session.chat_mut().draft.text = self.editor.read(cx).value().to_string();
        match pick {
            Pick::Command(cmd) => {
                self.run_command(cmd, w, cx);
            }
            Pick::Mention(name, path) => {
                let items = &mut self.session.chat_mut().draft.skills;
                if !items.iter().any(|x| x.1 == path) {
                    items.push((name, path))
                }
            }
            Pick::File(path) => self.attach(&[path.into()]),
        }
        cx.notify()
    }
    pub(super) fn completion_key(&mut self, k: &Keystroke, w: &mut Win, cx: &mut Cx) -> bool {
        if self.complete.trigger.is_none()
            || self.modal.is_some()
            || self.menu.is_some()
            || !self.editor.focus_handle(cx).is_focused(w)
            || self.editor.read(cx).is_composing()
        {
            return false;
        }
        let key = k.key.as_str();
        if key == "escape" {
            self.complete.close();
            return true;
        }
        if k.modifiers.control
            || k.modifiers.alt
            || k.modifiers.shift
            || !matches!(key, "up" | "down" | "tab" | "enter")
        {
            if matches!(key, "left" | "right" | "home" | "end") {
                self.complete.close()
            }
            return false;
        }
        let choices = self.candidates();
        let n = choices.len();
        if n == 0 {
            return false;
        }
        match key {
            "up" => self.complete.selected = (self.complete.selected + n - 1) % n,
            "down" => self.complete.selected = (self.complete.selected + 1) % n,
            _ => {
                self.accept_candidate(
                    self.complete.serial,
                    choices[self.complete.selected.min(n - 1)].pick.clone(),
                    w,
                    cx,
                );
                return true;
            }
        }
        self.complete.scroll.scroll_to_item(self.complete.selected);
        true
    }
    pub(super) fn suggestions(&self, width: f32, cx: &mut Cx) -> Option<Tile> {
        let token = self.complete.trigger.as_ref()?;
        if self.modal.is_some() || self.menu.is_some() {
            return None;
        }
        let c = self.colors();
        let matches = self.candidates();
        let new = self.session.is_new() && !self.chat().busy();
        let h = if new {
            (self.last_bounds.1 * 0.5 - 102.).clamp(76., 278.)
        } else {
            (self.last_bounds.1 - 276.).clamp(76., 315.)
        };
        let mut box_ = col()
            .id("typeahead")
            .absolute()
            .left_0()
            .bottom(relative(1.))
            .mb(px(7.))
            .w(px(width.min(490.)))
            .max_h(px(h))
            .occlude()
            .shadow_lg()
            .p(px(5.))
            .rounded(px(15.))
            .bg(rgb(c.pop))
            .border_1()
            .border_color(rgb(c.badge))
            .on_mouse_down(MouseButton::Left, |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation()
            })
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.complete.close();
                cx.notify()
            }));
        if matches.is_empty() {
            if token.channel == '/' {
                return None;
            }
            let waiting = self.session.catalog.loading_skills
                || token.channel == '@'
                    && (self.session.catalog.loading_apps
                        || self.session.catalog.loading_plugins
                        || self.session.matches.loading);
            box_ = box_.child(
                label(if waiting {
                    "Searching…"
                } else {
                    "No matches"
                })
                .p(px(10.))
                .text_color(rgb(c.muted)),
            );
        } else {
            let mut list = col()
                .id("suggestions")
                .max_h(px(h - 12.))
                .w_full()
                .overflow_y_scroll()
                .track_scroll(&self.complete.scroll);
            let selected = self.complete.selected.min(matches.len() - 1);
            let serial = self.complete.serial;
            for (i, item) in matches.into_iter().enumerate() {
                let pick = item.pick;
                list = list.child(
                    tile(("suggestion", i), cx, move |t, w, cx| {
                        t.accept_candidate(serial, pick.clone(), w, cx)
                    })
                    .w_full()
                    .flex_shrink_0()
                    .h(px(39.))
                    .rounded(px(9.))
                    .gap(px(9.))
                    .px(px(10.))
                    .when(i == selected, |s| s.bg(rgb(c.badge)))
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .child(icon(item.icon, 15., c.subtle))
                    .child(
                        label(item.label)
                            .max_w(px(width * 0.44))
                            .text_size(px(13.5))
                            .font_weight(FontWeight::MEDIUM),
                    )
                    .child(
                        label(item.detail)
                            .flex_1()
                            .text_size(px(12.5))
                            .text_color(rgb(c.muted)),
                    )
                    .when(i == selected, |s| {
                        s.child(icon("corner-down-left", 13., c.muted))
                    }),
                )
            }
            box_ = box_.child(list)
        }
        Some(box_)
    }
}

#[cfg(test)]
mod tests {
    use super::trigger;
    #[test]
    fn composer_tokens_are_scoped_to_words_and_utf8_boundaries() {
        assert_eq!(trigger("hello @mod", 10).unwrap().span, 6..10);
        assert_eq!(trigger("س @ت", "س @ت".len()).unwrap().query, "ت");
        assert_eq!(trigger("use $tool now", 9).unwrap().channel, '$');
        for value in [
            "user@example.com",
            "code /path",
            "/src/ui.rs",
            "hello @z ",
            "$44",
            "λ",
        ] {
            assert!(trigger(value, value.len()).is_none(), "{value}")
        }
        assert!(trigger("@á", 2).is_none());
        assert!(trigger("@file", 3).is_none());
        assert_eq!(trigger("/model", 6).unwrap().query, "model")
    }
}
