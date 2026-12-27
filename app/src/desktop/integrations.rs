use super::*;
use crate::session::extensions::{Installed, Plugin, Server};
use settings::{Page, category, record};
use std::io::Read;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::desktop) enum Selection {
    Skill(String),
    Plugin(String),
    Server(String, String),
}
#[derive(Default)]
enum Pending {
    #[default]
    None,
    Skill(String, bool),
    Reload,
}
pub(super) struct Inspector {
    pub inputs: [Entity<InputState>; 4],
    pub selection: Option<Selection>,
    pending: Pending,
    preview: Option<String>,
    loading: bool,
    epoch: u64,
}
impl Inspector {
    pub(super) fn new(w: &mut Win, cx: &mut Cx) -> Self {
        Self {
            inputs: [
                "Search skills",
                "Search apps and plugins",
                "Search MCP servers",
                "Search tools",
            ]
            .map(|text| cx.new(|c| InputState::new(w, c).placeholder(tr(text)))),
            selection: None,
            pending: Pending::None,
            preview: None,
            loading: false,
            epoch: 0,
        }
    }
    pub(super) fn clear(&mut self) {
        self.selection = None;
        self.preview = None;
        self.loading = false;
        self.epoch += 1;
        self.pending = Pending::None
    }
    fn index(&self, page: Page) -> Option<usize> {
        match (page, &self.selection) {
            (Page::Skills, None) => Some(0),
            (Page::Plugins, None) => Some(1),
            (Page::Mcp, None) => Some(2),
            (Page::Mcp, Some(Selection::Server(..))) => Some(3),
            _ => None,
        }
    }
    pub(super) fn waiting(&self) -> bool {
        !matches!(self.pending, Pending::None)
    }
}
fn read_document(path: &str) -> Result<String, &'static str> {
    let p = Path::new(path);
    if !safe_skill_path(p) {
        return Err("The skill instructions aren’t a local Markdown file.");
    }
    let f = std::fs::File::open(p).map_err(|_| "Couldn’t open the skill instructions.")?;
    if !f.metadata().is_ok_and(|v| v.is_file()) {
        return Err("The selected path isn’t a file.");
    }
    let mut bytes = vec![];
    f.take(96 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Couldn’t read the instructions.")?;
    let limited = bytes.len() > 96 * 1024;
    let mut doc = String::from_utf8_lossy(&bytes).into_owned();
    if limited {
        doc.push_str("\n\nPreview limited to 96 KB.")
    }
    Ok(doc)
}
fn safe_skill_path(p: &Path) -> bool {
    use std::path::{Component, Prefix};
    matches!(p.components().next(),Some(Component::Prefix(prefix))if matches!(prefix.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)))
        && p.is_absolute()
        && p.file_name()
            .is_some_and(|x| x.eq_ignore_ascii_case("SKILL.md"))
}
fn note(value: impl Into<String>, c: Colors) -> Div {
    div()
        .w_full()
        .flex_shrink_0()
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(rgb(c.muted))
        .child(tr(&value.into()).to_owned())
}
fn colored_badge(
    symbol: &'static str,
    tint: Option<u32>,
    icon_name: Option<&str>,
    icon_path: Option<&str>,
    scale: f32,
    c: Colors,
) -> Div {
    let (bg, fg) = if let Some(color) = tint {
        (rgba((color << 8) | 0x24), color)
    } else {
        (rgb(c.raised), c.subtle)
    };
    let graphic = if let Some(name) = icon_name {
        plugin_icon_element(name, icon_path, tint, 20., scale, fg)
    } else {
        icon(symbol, 17., fg).into_any_element()
    };
    row()
        .justify_center()
        .bg(bg)
        .size(px(34.))
        .rounded(px(10.))
        .flex_shrink_0()
        .child(graphic)
}
fn badge(symbol: &'static str, c: Colors) -> Div {
    colored_badge(symbol, None, None, None, 1., c)
}
fn title(name: &str, summary: &str, symbol: &'static str, c: Colors) -> Div {
    colored_title(name, summary, symbol, None, None, None, 1., c)
}
#[allow(clippy::too_many_arguments)]
fn colored_title(
    name: &str,
    summary: &str,
    symbol: &'static str,
    tint: Option<u32>,
    icon_name: Option<&str>,
    icon_path: Option<&str>,
    scale: f32,
    c: Colors,
) -> Div {
    row()
        .w_full()
        .py(px(5.))
        .gap(px(11.))
        .flex_shrink_0()
        .child(colored_badge(symbol, tint, icon_name, icon_path, scale, c))
        .child(
            col()
                .flex_1()
                .gap(px(3.))
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.to_owned()),
                )
                .child(note(summary, c)),
        )
}
fn path_row(path: &str, c: Colors, cx: &mut Cx) -> Div {
    let copy = path.to_owned();
    let open = path.to_owned();
    row()
        .w_full()
        .gap(px(5.))
        .px(px(9.))
        .py(px(5.))
        .bg(rgb(c.bg))
        .rounded(px(10.))
        .flex_shrink_0()
        .child(
            label(path.to_owned())
                .text_size(px(12.5))
                .text_color(rgb(c.subtle))
                .flex_1(),
        )
        .child(button(
            "copy-skill-file",
            "copy",
            "Copy path",
            c,
            cx,
            move |_, _, cx| clipboard(copy.clone(), cx),
        ))
        .when(safe_skill_path(Path::new(path)), |s| {
            s.child(button(
                "show-skill-file",
                "folder-open",
                "Show in File Explorer",
                c,
                cx,
                move |_, _, cx| cx.reveal_path(Path::new(&open)),
            ))
        })
}
struct Item<'a> {
    symbol: &'static str,
    tint: Option<u32>,
    icon_name: Option<&'a str>,
    icon_path: Option<&'a str>,
    scale: f32,
    heading: &'a str,
    body: &'a str,
    path: &'a str,
    name: &'a str,
    enabled: bool,
    selection: Option<Selection>,
}
fn item(index: usize, entry: Item<'_>, c: Colors, cx: &mut Cx) -> Tile {
    let Item {
        symbol,
        tint,
        icon_name,
        icon_path,
        scale,
        heading,
        body,
        path,
        name,
        enabled,
        selection,
    } = entry;
    let about = selection.is_some();
    let path = path.to_owned();
    let label2 = name.to_owned();
    let value = path.clone();
    let other = name.to_owned();
    tile(("integration", index), cx, move |t, w, cx| {
        if let Some(what) = selection.clone() {
            t.inspect(what, w, cx)
        } else if enabled {
            t.mention(&label2, &path, "", w, cx)
        }
    })
    .w_full()
    .flex_shrink_0()
    .px(px(8.))
    .py(px(9.))
    .rounded(px(12.))
    .gap(px(12.))
    .hover(move |s| s.bg(rgb(c.hover)))
    .child(colored_badge(symbol, tint, icon_name, icon_path, scale, c))
    .child(
        col()
            .flex_1()
            .gap(px(2.))
            .child(
                label(heading.to_owned())
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM),
            )
            .child(
                label(body.to_owned())
                    .text_size(px(12.5))
                    .text_color(rgb(c.muted)),
            ),
    )
    .when(enabled, |s| {
        s.child(
            tile(("use-in-chat", index), cx, move |t, w, cx| {
                t.mention(&other, &value, "", w, cx)
            })
            .rounded_full()
            .bg(rgb(c.badge))
            .gap(px(5.))
            .px(px(10.))
            .h(px(27.))
            .text_size(px(12.5))
            .hover(move |v| v.text_color(rgb(c.fg)).opacity(0.82))
            .child(icon("plus", 13., c.subtle))
            .child(tr("Использовать")),
        )
    })
    .when(!enabled, |s| {
        s.child(
            label(tr("Отключён"))
                .text_size(px(12.))
                .text_color(rgb(c.muted)),
        )
    })
    .when(about, |s| s.child(icon("chevron-right", 14., c.muted)))
}
impl Desktop {
    pub(super) fn inspect(&mut self, what: Selection, w: &mut Win, cx: &mut Cx) {
        self.inspector.clear();
        match &what {
            Selection::Plugin(key) => self.session.inspect_plugin(key),
            Selection::Server(..) => {
                self.inspector.inputs[3].update(cx, |s, c| s.set_value("", w, c))
            }
            _ => {}
        }
        self.inspector.selection = Some(what);
        self.settings_scroll = ScrollHandle::new();
        w.focus(&self.focus, cx);
        cx.notify()
    }
    pub(super) fn inspector_back(&mut self, w: &mut Win, cx: &mut Cx) -> bool {
        if self.modal != Some(Modal::Settings)
            || !matches!(self.settings_page, Page::Plugins | Page::Skills | Page::Mcp)
        {
            return false;
        }
        if self.inspector.waiting() {
            self.inspector.pending = Pending::None
        } else if self.inspector.selection.is_some() {
            self.inspector.clear();
            self.settings_scroll = ScrollHandle::new()
        } else {
            return false;
        }
        w.focus(&self.focus, cx);
        cx.notify();
        true
    }
    pub(super) fn inspector_focus(&self, w: &mut Win, cx: &mut Cx) -> bool {
        let Some(index) = self.inspector.index(self.settings_page) else {
            return false;
        };
        self.inspector.inputs[index].update(cx, |s, c| {
            s.focus(w, c);
            s.select_all(w, c)
        });
        true
    }
    pub(super) fn open_integrations_page(&mut self, page: Page, w: &mut Win, cx: &mut Cx) {
        self.show_modal(Modal::Settings, w, cx);
        self.select_page(page, cx);
    }
    pub(super) fn insert_agent_mention(&mut self, agent_id: &str, w: &mut Win, cx: &mut Cx) {
        let path = format!("agent://{agent_id}");
        let chat = self.session.chat_mut();
        if !chat.draft.skills.iter().any(|v| v.1 == path) {
            chat.draft.skills.push((agent_id.to_owned(), path));
            chat.draft_version += 1;
        }
        if self.panel.is_some() && self.last_bounds.0 < 700. {
            self.close_panel(w, cx);
        }
        self.web_zoom = false;
        self.dismiss(w, cx);
        self.focus_editor(w, cx);
    }
    pub(super) fn insert_plugin_or_mcp(
        &mut self,
        name: &str,
        path: &str,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        let is_mcp = path.starts_with("mcp://");
        let valid = if is_mcp {
            self.session
                .extensions
                .servers
                .iter()
                .any(|s| s.name == name)
        } else {
            self.session
                .plugins
                .iter()
                .chain(&self.session.catalog.apps)
                .any(|m| m.name == name && m.path == path)
        };
        if !valid {
            return;
        }
        let chat = self.session.chat_mut();
        if !chat.draft.skills.iter().any(|v| v.1 == path) {
            chat.draft.skills.push((name.to_owned(), path.to_owned()));
            chat.draft_version += 1;
        }
        if self.panel.is_some() && self.last_bounds.0 < 700. {
            self.close_panel(w, cx);
        }
        self.web_zoom = false;
        self.dismiss(w, cx);
        self.focus_editor(w, cx);
    }
    pub(super) fn mention(
        &mut self,
        name: &str,
        path: &str,
        prompt: &str,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        let valid = if path.starts_with("plugin://") || path.starts_with("app://") {
            self.session
                .plugins
                .iter()
                .chain(&self.session.catalog.apps)
                .any(|m| m.name == name && m.path == path)
        } else {
            (self.session.extensions.cwd == self.cwd() || self.session.extensions.cwd.is_empty())
                && self
                    .session
                    .skills
                    .iter()
                    .any(|m| m.name == name && m.path == path)
        };
        if !valid {
            return;
        }
        let chat = self.session.chat_mut();
        if !chat.draft.skills.iter().any(|v| v.1 == path) {
            chat.draft.skills.push((name.to_owned(), path.to_owned()))
        }
        if !prompt.is_empty() {
            if !chat.draft.text.is_empty() {
                chat.draft.text.push_str("\n\n")
            }
            chat.draft.text.push_str(prompt);
            chat.draft_version += 1
        }
        if self.panel.is_some() && self.last_bounds.0 < 700. {
            self.close_panel(w, cx)
        }
        self.web_zoom = false;
        self.sync_editor(w, cx);
        self.dismiss(w, cx)
    }
    pub(super) fn integrations_bar(&self, c: Colors, cx: &mut Cx) -> Div {
        let page = self.settings_page;
        let index = self.inspector.index(page);
        let selected = self.inspector.selection.is_some();
        let mut bar = row().w_full().gap(px(9.)).py(px(9.)).flex_shrink_0();
        if selected {
            bar = bar.child(
                tile("inspector-back", cx, |t, w, cx| {
                    t.inspector.clear();
                    t.settings_scroll = ScrollHandle::new();
                    w.focus(&t.focus, cx)
                })
                .h(px(30.))
                .rounded(px(9.))
                .gap(px(5.))
                .px(px(6.))
                .text_size(px(13.))
                .text_color(rgb(c.subtle))
                .hover(move |s| s.bg(rgb(c.raised)))
                .child(icon("arrow-left", 14., c.subtle))
                .child(tr("Back")),
            )
        }
        if let Some(i) = index {
            let input = &self.inspector.inputs[i];
            bar = bar.child(
                row()
                    .flex_1()
                    .min_w_0()
                    .px(px(10.))
                    .h(px(35.))
                    .gap(px(7.))
                    .bg(rgb(c.raised))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(rgb(c.border))
                    .child(icon("search", 15., c.muted))
                    .child(
                        div().min_w_0().flex_1().child(
                            Input::new(input)
                                .bordered(false)
                                .appearance(false)
                                .aria_label(tr("Filter list"))
                                .text_size(px(13.5)),
                        ),
                    )
                    .when(!input.read(cx).value().is_empty(), |s| {
                        s.child(button(
                            "clear-filter",
                            "x",
                            "Clear search",
                            c,
                            cx,
                            move |t, w, cx| {
                                t.inspector.inputs[i].update(cx, |s, c| {
                                    s.set_value("", w, c);
                                    s.focus(w, c)
                                })
                            },
                        ))
                    }),
            )
        } else {
            bar = bar.child(space())
        }
        if !selected {
            bar = bar.child(button(
                "integration-refresh",
                "refresh-cw",
                "Refresh list",
                c,
                cx,
                move |t, _, cx| {
                    if t.session.ready {
                        match page {
                            Page::Skills => t.session.read_skills(true),
                            Page::Mcp => t.session.server_status(),
                            Page::Plugins => t.session.plugins(),
                            _ => {}
                        }
                    }
                    t.inspector.pending = Pending::None;
                    cx.notify()
                },
            ))
        }
        bar
    }
    fn preview_document(&mut self, path: &str, cx: &mut Cx) {
        if self.inspector.preview.take().is_some() {
            return;
        }
        if self.inspector.loading
            || !self
                .session
                .extensions
                .skills
                .iter()
                .any(|v| v.path == path)
        {
            return;
        }
        let path = path.to_owned();
        let epoch = self.inspector.epoch;
        self.inspector.loading = true;
        let work = cx
            .background_executor()
            .spawn(async move { read_document(&path).unwrap_or_else(str::to_owned) });
        cx.spawn(async move |weak, ctx| {
            let text = work.await;
            let _ = weak.update(ctx, |t, cx| {
                if t.inspector.epoch == epoch {
                    t.inspector.loading = false;
                    t.inspector.preview = Some(text);
                    cx.notify()
                }
            });
        })
        .detach()
    }

    fn confirm_change(&self, message: &str, action: &str, c: Colors, cx: &mut Cx) -> Div {
        col()
            .gap(px(12.))
            .w_full()
            .p(px(14.))
            .bg(rgb(c.raised))
            .rounded(px(13.))
            .flex_shrink_0()
            .child(
                div()
                    .text_size(px(13.5))
                    .line_height(px(20.))
                    .child(message.to_owned()),
            )
            .child(
                row()
                    .gap(px(8.))
                    .justify_end()
                    .child(pill("integration-no", tr("Cancel"), false, c, cx, |t, _, _| {
                        t.inspector.pending = Pending::None
                    }))
                    .child(pill(
                        "integration-yes",
                        action,
                        true,
                        c,
                        cx,
                        Self::apply_change,
                    )),
            )
    }
    pub(super) fn apply_change(&mut self, _: &mut Win, _: &mut Cx) {
        if self.modal != Some(Modal::Settings) {
            return;
        }
        match std::mem::take(&mut self.inspector.pending) {
            Pending::Reload if self.settings_page == Page::Mcp => self.session.reload_servers(),
            Pending::Skill(path, on)
                if self.settings_page == Page::Skills
                    && matches!(&self.inspector.selection,Some(Selection::Skill(p))if p==&path) =>
            {
                self.session.change_skill(&path, on)
            }
            _ => {}
        }
    }
    pub(super) fn prepare_change(&mut self, path: &str, on: bool) {
        if self.session.extensions.changing.is_none() && !self.session.catalog.loading_skills {
            self.inspector.pending = Pending::Skill(path.to_owned(), on)
        }
    }
    fn skill_page(&self, skill: &Installed, c: Colors, cx: &mut Cx) -> Div {
        let inv = &self.session.extensions;
        let name = if skill.title.is_empty() {
            &skill.name
        } else {
            &skill.title
        };
        let path = skill.path.clone();
        let source = path.clone();
        let on = skill.enabled;
        let id = skill.name.clone();
        let mut body = col()
            .flex_shrink_0()
            .gap(px(12.))
            .w_full()
            .child(title(
                name,
                &format!("{}  ·  {}", skill.source, skill.name),
                "blocks",
                c,
            ))
            .child(
                div()
                    .text_size(px(14.))
                    .line_height(px(21.))
                    .child(skill.detail.clone()),
            )
            .child(path_row(&skill.path, c, cx))
            .when(!skill.plugin.is_empty(), |s| {
                s.child(note(format!("{} {}", tr("From"), skill.plugin), c))
            });
        if let Some(error) = &inv.skill_error {
            body = body.child(note(error, c).text_color(rgb(c.bad)))
        }
        if let Pending::Skill(p, enable) = &self.inspector.pending
            && p == &skill.path
        {
            let action = if *enable { "Enable" } else { "Disable" };
            body=body.child(self.confirm_change(&format!("{action} {}? This updates the skill setting shared with the Codex CLI and other Codex clients on this PC.",skill.name),action,c,cx))
        } else {
            let busy = inv.changing.is_some() || self.session.catalog.loading_skills;
            body = body.child(
                row()
                    .w_full()
                    .gap(px(9.))
                    .flex_shrink_0()
                    .child(
                        pill(
                            "toggle-skill",
                            if busy {
                                "Updating…"
                            } else if on {
                                "Disable"
                            } else {
                                "Enable"
                            },
                            false,
                            c,
                            cx,
                            move |t, _, _| t.prepare_change(&path, !on),
                        )
                        .opacity(if busy { 0.45 } else { 1. }),
                    )
                    .child(space())
                    .when(on, |s| {
                        s.child(pill(
                            "insert-skill",
                            "Use skill",
                            true,
                            c,
                            cx,
                            move |t, w, cx| t.mention(&id, &source, "", w, cx),
                        ))
                    }),
            )
        }
        if on && !skill.prompt.is_empty() {
            body = body
                .child(category(tr("Suggested prompt"), c))
                .child(self.starter(0, &skill.prompt, &skill.name, &skill.path, c, cx))
        }
        if safe_skill_path(Path::new(&skill.path)) {
            let file = skill.path.clone();
            body = body.child(line(c)).child(
                tile("read-skill", cx, move |t, _, cx| {
                    t.preview_document(&file, cx)
                })
                .w_full()
                .h(px(32.))
                .gap(px(7.))
                .text_size(px(13.5))
                .text_color(rgb(c.subtle))
                .child(icon(
                    if self.inspector.preview.is_some() {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    14.,
                    c.muted,
                ))
                .child(if self.inspector.loading {
                    "Loading instructions…"
                } else {
                    "Instructions"
                }),
            );
            if let Some(value) = &self.inspector.preview {
                body = body.child(
                    div()
                        .id("skill-document")
                        .w_full()
                        .max_h(px(350.))
                        .overflow_y_scroll()
                        .overflow_x_scroll()
                        .rounded(px(12.))
                        .bg(rgb(c.bg))
                        .p(px(13.))
                        .text_size(px(13.))
                        .font_family(self.prefs().fonts.mono())
                        .line_height(px(19.))
                        .child(gpui_base::SelectableText::new(
                            "skill-preview",
                            value.clone(),
                        )),
                )
            }
        }
        body
    }
    fn starter(
        &self,
        i: usize,
        text: &str,
        name: &str,
        path: &str,
        c: Colors,
        cx: &mut Cx,
    ) -> Tile {
        let key = path.to_owned();
        let label = name.to_owned();
        let copy = text.to_owned();
        tile(("starter", i), cx, move |t, w, cx| {
            t.mention(&label, &key, &copy, w, cx)
        })
        .w_full()
        .gap(px(10.))
        .px(px(13.))
        .py(px(11.))
        .rounded(px(12.))
        .border_1()
        .border_color(rgb(c.border))
        .hover(move |s| s.bg(rgb(c.raised)))
        .child(
            div()
                .min_w_0()
                .flex_1()
                .text_size(px(13.5))
                .line_height(px(20.))
                .child(text.to_owned()),
        )
        .child(icon("arrow-up-left", 15., c.muted))
        .tooltip_show_delay(std::time::Duration::from_millis(200))
        .tooltip(move |w, cx| fast_tooltip(tr("Add to draft"), None, c, c.bg == 0xffffff, w, cx))
    }
    fn plugin_page(&self, p: &Plugin, c: Colors, cx: &mut Cx) -> Div {
        let inv = &self.session.extensions;
        let Some(info) = self.session.plugins.iter().find(|m| m.path == p.key) else {
            return note("Plugin unavailable", c);
        };
        let name = info.name.clone();
        let path = info.path.clone();
        let subtitle = [
            p.publisher.as_str(),
            p.marketplace.as_str(),
            p.version.as_str(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("   ·   ");
        let mut body = col()
            .w_full()
            .gap(px(10.))
            .flex_shrink_0()
            .child(colored_title(
                &name,
                &subtitle,
                plugin_icon(&name),
                p.brand_color,
                Some(&name),
                p.icon_path.as_deref().or(info.icon_path.as_deref()),
                self.last_scale,
                c,
            ))
            .child(div().text_size(px(14.)).line_height(px(21.)).child(
                if p.description.is_empty() {
                    info.description.clone()
                } else {
                    p.description.clone()
                },
            ))
            .when(!p.capabilities.is_empty(), |s| {
                s.child(note(p.capabilities.join("   ·   "), c))
            })
            .child(row().child(pill(
                "plugin-mention",
                "Use plugin",
                true,
                c,
                cx,
                move |t, w, cx| t.mention(&name, &path, "", w, cx),
            )));
        if !p.starters.is_empty() {
            body = body.child(category(tr("Try it out"), c))
        }
        for (i, prompt) in p.starters.iter().enumerate() {
            body = body.child(self.starter(i, prompt, &info.name, &p.key, c, cx))
        }
        if inv.detail.as_deref() == Some(&p.key) {
            body = body.child(note("Loading plugin details…", c))
        } else if !p.loaded
            && let Some(error) = &inv.plugin_error
        {
            body = body.child(note(error, c))
        }
        for (group, keys) in [
            ("Skills", &p.skills),
            ("MCP servers", &p.servers),
            ("Apps", &p.apps),
        ] {
            if !keys.is_empty() {
                body = body
                    .child(category(group, c))
                    .child(note(keys.join("   ·   "), c).text_color(rgb(c.subtle)))
            }
        }
        body
    }
    fn server_page(&self, server: &Server, query: &str, c: Colors, cx: &mut Cx) -> Div {
        let subtitle = [
            server.runtime.as_str(),
            server.auth.as_str(),
            server.plugin.as_str(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("   ·   ");
        let mut body = col()
            .gap(px(5.))
            .flex_shrink_0()
            .w_full()
            .child(title(&server.name, &subtitle, "server", c))
            .child(note(
                format!(
                    "{} tools   ·   {} resources   ·   {} resource templates",
                    server.tools.len(),
                    server.resources,
                    server.templates
                ),
                c,
            ));
        if server.failed {
            body = body.child(note("Some tools couldn’t be loaded.", c).text_color(rgb(c.bad)))
        }
        let mut count = 0usize;
        for (name, desc) in &server.tools {
            if !query.is_empty()
                && !name.to_lowercase().contains(query)
                && !desc.to_lowercase().contains(query)
            {
                continue;
            }
            if count == 250 {
                body = body.child(note("Narrow your search to see the remaining tools.", c));
                break;
            }
            let copy = name.clone();
            body = body.child(
                record(name, desc, c).child(
                    tile(("copy-tool-name", count), cx, move |_, _, cx| {
                        clipboard(copy.clone(), cx)
                    })
                    .rounded(px(6.))
                    .size(px(25.))
                    .justify_center()
                    .hover(move |s| s.bg(rgb(c.raised)))
                    .child(icon("copy", 14., c.muted))
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(tr("Copy tool name"), None, c, c.bg == 0xffffff, w, cx)),
                ),
            );
            count += 1
        }
        if count == 0 {
            body = body.child(
                note(
                    if query.is_empty() {
                        "No tools available"
                    } else {
                        "No matching tools"
                    },
                    c,
                )
                .mt(px(22.)),
            )
        }
        body
    }

    pub(super) fn integrations_view(&self, c: Colors, cx: &mut Cx) -> Div {
        let page = self.settings_page;
        let index = self.inspector.index(page);
        let query = index
            .map(|i| {
                self.inspector.inputs[i]
                    .read(cx)
                    .value()
                    .trim()
                    .to_lowercase()
            })
            .unwrap_or_default();
        let hit = |field: &str| query.is_empty() || field.to_lowercase().contains(&query);
        let inv = &self.session.extensions;
        if let Some(pick) = &self.inspector.selection {
            let body = match pick {
                Selection::Skill(path) => inv
                    .skills
                    .iter()
                    .find(|s| s.path == *path)
                    .map(|s| self.skill_page(s, c, cx)),
                Selection::Plugin(key) => inv
                    .plugins
                    .iter()
                    .find(|s| s.key == *key)
                    .map(|s| self.plugin_page(s, c, cx)),
                Selection::Server(name, environment) => inv
                    .servers
                    .iter()
                    .find(|s| s.name == *name && s.environment == *environment)
                    .map(|s| self.server_page(s, &query, c, cx)),
            };
            return body.unwrap_or_else(|| {
                note(
                    "This item is no longer available. Return to the list to refresh.",
                    c,
                )
            });
        }
        let mut out = col().w_full().flex_shrink_0().gap(px(3.));
        let mut count = 0usize;
        let mut loading = false;
        match page {
            Page::Skills => {
                loading = self.session.catalog.loading_skills;
                if let Some(msg) = &inv.skill_error {
                    out = out.child(note(msg, c).text_color(rgb(c.bad)))
                }
                if inv.problems > 0 {
                    out = out.child(note(
                        format!(
                            "Codex reported {} issues while loading skills.",
                            inv.problems
                        ),
                        c,
                    ))
                }
                for scope in ["Project", "Personal", "Plugin", "System", "Managed"] {
                    let mut heading = true;
                    for skill in inv.skills.iter().filter(|v| v.source == scope) {
                        if !hit(&skill.name)
                            && !hit(&skill.title)
                            && !hit(&skill.plugin)
                            && !hit(&skill.detail)
                        {
                            continue;
                        }
                        if heading {
                            out = out.child(category(tr(scope), c));
                            heading = false
                        }
                        let caption = if skill.title.is_empty() {
                            &skill.name
                        } else {
                            &skill.title
                        };
                        out = out.child(item(
                            count,
                            Item {
                                symbol: "blocks",
                                tint: None,
                                icon_name: None,
                                icon_path: None,
                                scale: self.last_scale,
                                heading: caption,
                                body: &one_line(&skill.detail, 170),
                                path: &skill.path,
                                name: &skill.name,
                                enabled: skill.enabled,
                                selection: Some(Selection::Skill(skill.path.clone())),
                            },
                            c,
                            cx,
                        ));
                        count += 1
                    }
                }
            }
            Page::Plugins => {
                loading = self.session.catalog.loading_plugins || self.session.catalog.loading_apps;
                for (group, entries) in [
                    ("Installed plugins", &self.session.plugins),
                    ("Connected apps", &self.session.catalog.apps),
                ] {
                    let mut heading = true;
                    for m in entries {
                        if !hit(&m.name) && !hit(&m.description) && !hit(&m.path) {
                            continue;
                        }
                        if heading {
                            out = out.child(category(tr(group), c));
                            heading = false
                        }
                        let plugin = m.path.starts_with("plugin://");
                        out = out.child(item(
                            count,
                            Item {
                                symbol: if plugin {
                                    plugin_icon(&m.name)
                                } else {
                                    "layout-grid"
                                },
                                tint: m.brand_color,
                                icon_name: plugin.then_some(m.name.as_str()),
                                icon_path: m.icon_path.as_deref(),
                                scale: self.last_scale,
                                heading: &m.name,
                                body: &m.description,
                                path: &m.path,
                                name: &m.name,
                                enabled: true,
                                selection: plugin.then(|| Selection::Plugin(m.path.clone())),
                            },
                            c,
                            cx,
                        ));
                        count += 1
                    }
                }
            }
            Page::Mcp => {
                loading = inv.reading || inv.reloading;
                if let Some(msg) = &inv.server_error {
                    out = out.child(note(msg, c).text_color(rgb(c.bad)))
                }
                if self.inspector.waiting() {
                    out=out.child(self.confirm_change(tr("Reload MCP server configuration for this Codex session? This can reconnect configured tools."),tr("Reload"),c,cx))
                } else {
                    out = out.child(
                        row()
                            .gap(px(9.))
                            .child(note(tr("Servers configured in Codex"), c).flex_1())
                            .child(
                                pill(
                                    "mcp-reload",
                                    if inv.reloading {
                                        tr("Reloading…")
                                    } else {
                                        tr("Reload")
                                    },
                                    false,
                                    c,
                                    cx,
                                    |t, _, _| {
                                        if t.session.ready
                                            && !t.session.extensions.reading
                                            && !t.session.extensions.reloading
                                        {
                                            t.inspector.pending = Pending::Reload
                                        }
                                    },
                                )
                                .opacity(if loading {
                                    0.45
                                } else {
                                    1.
                                }),
                            ),
                    )
                }
                for from_plugin in [false, true] {
                    let mut heading = true;
                    for server in inv
                        .servers
                        .iter()
                        .filter(|s| s.plugin.is_empty() != from_plugin)
                    {
                        if !hit(&server.name)
                            && !hit(&server.plugin)
                            && !server.tools.iter().any(|(name, _)| hit(name))
                        {
                            continue;
                        }
                        if heading {
                            out = out.child(category(
                                tr(if from_plugin {
                                    "From plugins"
                                } else {
                                    "Servers"
                                }),
                                c,
                            ));
                            heading = false
                        }
                        let pick =
                            Selection::Server(server.name.clone(), server.environment.clone());
                        let n = server.tools.len();
                        let status = if server.runtime == "Connected" {
                            c.good
                        } else if server.failed || server.runtime == "Failed" {
                            c.bad
                        } else {
                            c.muted
                        };
                        out = out.child(
                            tile(("mcp-server", count), cx, move |t, w, cx| {
                                t.inspect(pick.clone(), w, cx)
                            })
                            .w_full()
                            .flex_shrink_0()
                            .gap(px(11.))
                            .p(px(9.))
                            .rounded(px(11.))
                            .hover(move |s| s.bg(rgb(c.hover)))
                            .child(badge("server", c))
                            .child(
                                col()
                                    .flex_1()
                                    .gap(px(1.))
                                    .child(
                                        label(server.name.clone())
                                            .text_size(px(14.))
                                            .font_weight(FontWeight::MEDIUM),
                                    )
                                    .child(
                                        row()
                                            .gap(px(5.))
                                            .child(
                                                div().size(px(6.)).rounded_full().bg(rgb(status)),
                                            )
                                            .child(
                                                label(format!(
                                                    "{}   ·   {n} tool{}",
                                                    server.runtime,
                                                    if n == 1 { "" } else { "s" }
                                                ))
                                                .text_size(px(12.5))
                                                .text_color(rgb(c.muted)),
                                            ),
                                    ),
                            )
                            .child(icon(
                                "chevron-right",
                                15.,
                                c.muted,
                            )),
                        );
                        count += 1
                    }
                }
            }
            _ => {}
        }
        if loading {
            out = out.child(note(tr("Loading…"), c).mt(px(14.)))
        } else if count == 0 {
            let message = if !query.is_empty() {
                tr("No results")
            } else if page == Page::Mcp {
                tr("No MCP servers connected")
            } else if page == Page::Plugins {
                tr("No apps or plugins enabled")
            } else {
                tr("No skills found")
            };
            out = out.child(note(message, c).mt(px(24.)))
        }
        out
    }
}

pub(super) fn plugin_mention_color(name: &str, brand_color: Option<u32>, light: bool) -> u32 {
    match name.to_ascii_lowercase().as_str() {
        "browser" | "браузер" => if light { 0x013b7b } else { 0x728caf },
        "computer use" | "computer-use" | "компьютер" => if light { 0x2563eb } else { 0x82a6ea },
        "context-mode" => if light { 0x0285ff } else { 0x339cff },
        "ponytail" => if light { 0x3f3f46 } else { 0x848386 },
        "visualize" => if light { 0x0169cc } else { 0x389eff },
        _ => {
            if let Some(col) = brand_color {
                if !light {
                    let r = ((col >> 16) & 0xff) as f32;
                    let g = ((col >> 8) & 0xff) as f32;
                    let b = (col & 0xff) as f32;
                    let lum = 0.299 * r + 0.587 * g + 0.114 * b;
                    if lum < 95. {
                        let boost =
                            |v: f32| (v + (185. - v) * 0.52).round().clamp(0., 255.) as u32;
                        return (boost(r) << 16) | (boost(g) << 8) | boost(b);
                    }
                }
                col
            } else if light {
                0x0285ff
            } else {
                0x339cff
            }
        }
    }
}

pub(super) fn localized_plugin_name(name: &str) -> String {
    match name.to_ascii_lowercase().as_str() {
        "browser" => tr("Браузер").to_owned(),
        "computer use" | "computer-use" => tr("Компьютер").to_owned(),
        _ => name.to_owned(),
    }
}

pub(super) fn plugin_icon(name: &str) -> &'static str {
    match name.to_ascii_lowercase().as_str() {
        "context-mode" => "mcp-badge",
        "browser" | "chrome" | "браузер" => "globe",
        "computer use" | "computer-use" | "компьютер" => "monitor",
        "visualize" => "sparkles",
        "plan" => "plan-lightbulb",
        "documents" | "pdf" | "latex" => "file-text",
        "spreadsheets" => "table",
        "presentations" => "layout-grid",
        "template creator" | "template-creator" => "blocks",
        "deep research" | "deep-research" => "search",
        _ => "puzzle",
    }
}

/// Renders the exact official plugin icon: real PNG asset or polychrome build-time
/// `Visualize` raster (`size-5 rounded-2xs`), amber `mcp-badge` for `context-mode`,
/// or tinted vector fallback when no raster asset is present.
pub(super) fn plugin_icon_element(
    name: &str,
    icon_path: Option<&str>,
    brand_color: Option<u32>,
    size_px: f32,
    scale: f32,
    fallback_color: u32,
) -> AnyElement {
    let device_px = (size_px * scale.max(1.)).round().clamp(16., 64.) as u32;
    if name.eq_ignore_ascii_case("visualize") {
        return gpui::img(crate::assets::visualize_icon_image(device_px))
            .size(px(size_px))
            .rounded(px(3.))
            .flex_shrink_0()
            .into_any_element();
    }
    if let Some(path) = icon_path
        && let Some(rendered) = crate::assets::raster_icon_image(path, device_px)
    {
        return gpui::img(rendered)
            .size(px(size_px))
            .rounded(px(3.))
            .flex_shrink_0()
            .into_any_element();
    }
    if name.eq_ignore_ascii_case("context-mode") {
        return row()
            .size(px(size_px))
            .justify_center()
            .flex_shrink_0()
            .child(icon("mcp-badge", (size_px - 1.).max(14.), 0xe08b26))
            .into_any_element();
    }
    let tint = brand_color.unwrap_or(fallback_color);
    row()
        .size(px(size_px))
        .justify_center()
        .flex_shrink_0()
        .child(icon(plugin_icon(name), (size_px - 2.).max(14.), tint))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{Path, read_document, safe_skill_path};
    #[test]
    fn preview_is_local_limited_and_passive() {
        assert!(!safe_skill_path(Path::new(r"\\host\shared\SKILL.md")));
        assert!(!safe_skill_path(Path::new("other.md")));
        let folder = tempfile::tempdir().unwrap();
        let p = folder.path().join("SKILL.md");
        std::fs::write(&p, "one\n".repeat(30000)).unwrap();
        let value = read_document(p.to_str().unwrap()).unwrap();
        assert!(value.ends_with("96 KB.") && value.len() < 100000);
    }
}
