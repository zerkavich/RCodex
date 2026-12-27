use super::*;
use crate::model::{Role, TimelineRow};
use gpui_component::{
    Sizable,
    text::{
        InlineElement, InlineRenderContext, MarkdownNode, MarkdownParseContext, MarkdownPlugin,
        markdown_ast,
    },
};

fn format_tokens(tokens: u64) -> String {
    let unit = if crate::i18n::current() == crate::i18n::UiLanguage::Ru {
        "ток."
    } else {
        "tok"
    };
    if tokens >= 1_000_000 {
        format!("{:.2}M {unit}", tokens as f64 / 1_000_000.)
    } else if tokens >= 10_000 {
        format!("{:.1}K {unit}", tokens as f64 / 1_000.)
    } else if tokens >= 1_000 {
        format!("{:.2}K {unit}", tokens as f64 / 1_000.)
    } else {
        format!("{tokens} {unit}")
    }
}

fn format_message_meta(timestamp: Option<i64>, tokens: Option<u64>) -> String {
    let mut parts = Vec::with_capacity(2);
    if let Some(ms) = timestamp
        && let Some(dt) = chrono::DateTime::from_timestamp_millis(ms)
    {
        parts.push(dt.with_timezone(&chrono::Local).format("%H:%M").to_string());
    }
    if let Some(count) = tokens.filter(|n| *n > 0) {
        parts.push(format_tokens(count));
    }
    parts.join(" · ")
}

pub(super) struct HexColorSwatches {
    zoom: f32,
    light: bool,
    fg: u32,
    mono: SharedString,
}

impl HexColorSwatches {
    pub(super) fn new(c: Colors, zoom: f32, light: bool, mono: SharedString) -> Self {
        Self {
            zoom,
            light,
            fg: c.fg,
            mono,
        }
    }
}

struct HexColorSwatch {
    rgba: u32,
}

impl MarkdownPlugin for HexColorSwatches {
    fn name(&self) -> &str {
        "hex-color-swatch"
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        _: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::InlineCode(code) = node else {
            return None;
        };
        let rgba = typography::parse_hex_color(&code.value)?;
        Some(
            MarkdownNode::new(self.name().to_owned(), HexColorSwatch { rgba })
                .text(code.value.clone()),
        )
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        _: &InlineRenderContext,
        _: &mut Win,
        _: &mut App,
    ) -> Option<InlineElement> {
        let swatch = node.data::<HexColorSwatch>()?;
        let text = SharedString::from(node.as_text().to_owned());
        let id = SharedString::from(format!("md-hex-{}-{:08x}", text, swatch.rgba));
        Some(InlineElement::new(typography::hex_swatch_chip(
            id,
            text,
            swatch.rgba,
            self.zoom,
            self.light,
            self.fg,
            self.mono.clone(),
        )))
    }
}

struct LocalFileLinks<F> {
    open: F,
    max_width: f32,
}

struct LocalFileLink {
    href: String,
    glyph: &'static str,
}

impl<F: Fn(String) + Clone + Send + Sync + 'static> MarkdownPlugin for LocalFileLinks<F> {
    fn name(&self) -> &str {
        "local-file-link"
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        _: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::Link(link) = node else {
            return None;
        };
        let (path, _) = workspace::links::absolute_preview(&link.url)
            .or_else(|| workspace::links::target(Path::new(""), &link.url))?;
        let glyph = if picture::previewable(&path.to_string_lossy()) {
            "image"
        } else {
            match path
                .extension()
                .and_then(|ext| ext.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref()
            {
                Some("json" | "jsonl") => "braces",
                Some(
                    "rs" | "py" | "ps1" | "js" | "ts" | "c" | "h" | "cpp" | "hpp" | "toml" | "yaml"
                    | "yml",
                ) => "file-code",
                _ => "file-text",
            }
        };
        let title = node.to_string();
        if title.is_empty() {
            return None;
        }
        Some(
            MarkdownNode::new(
                self.name().to_owned(),
                LocalFileLink {
                    href: link.url.clone(),
                    glyph,
                },
            )
            .text(title),
        )
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        context: &InlineRenderContext,
        _: &mut Win,
        _: &mut App,
    ) -> Option<InlineElement> {
        let link = node.data::<LocalFileLink>()?;
        let open = self.open.clone();
        let href = link.href.clone();
        let title = SharedString::from(node.as_text().to_owned());
        let color = 0x60a5fa;
        Some(InlineElement::new(
            row()
                .id(("local-file-link", node.source_range()?.start))
                .cursor_pointer()
                .max_w(px(self.max_width))
                .gap(px(4.))
                .text_color(rgb(color))
                .text_size(context.font_size())
                .aria_label(title.clone())
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    open(href.clone());
                })
                .child(icon(link.glyph, 12., color))
                .child(label(title).id("label").min_w_0().hover(|s| s.underline())),
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChatSource {
    Main,
    Subagent,
}

impl ChatSource {
    pub(super) fn prefix(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Subagent => "sub",
        }
    }

    pub(super) fn disclosure_key(self, raw: &str) -> String {
        match self {
            Self::Main => raw.to_owned(),
            Self::Subagent => format!("sub/{raw}"),
        }
    }

    pub(super) fn id_offset(self) -> usize {
        match self {
            Self::Main => 0,
            Self::Subagent => 1_000_000,
        }
    }
}

fn syntax_line_color(line: &str, ext: &str, light: bool) -> (u32, FontWeight) {
    let trimmed = line.trim_start();
    if ext == "md" || ext == "markdown" {
        if trimmed.starts_with('#') {
            return (if light { 0x111113 } else { 0xf4f4f5 }, FontWeight::SEMIBOLD);
        }
        if trimmed.starts_with("```") || trimmed.starts_with('`') {
            return (if light { 0x059669 } else { 0x34d399 }, FontWeight::NORMAL);
        }
        if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
            return (if light { 0x2563eb } else { 0x93c5fd }, FontWeight::NORMAL);
        }
        return (if light { 0x3f3f46 } else { 0xb4b4b8 }, FontWeight::NORMAL);
    }
    if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') || (trimmed.starts_with('#') && matches!(ext, "py" | "sh" | "ps1" | "toml" | "yaml" | "yml")) {
        return (if light { 0x15803d } else { 0x6a9955 }, FontWeight::NORMAL);
    }
    if trimmed.starts_with("#include")
        || trimmed.starts_with("#define")
        || trimmed.starts_with("#pragma")
        || trimmed.starts_with("fn ")
        || trimmed.starts_with("pub ")
        || trimmed.starts_with("struct ")
        || trimmed.starts_with("enum ")
        || trimmed.starts_with("impl ")
        || trimmed.starts_with("use ")
        || trimmed.starts_with("def ")
        || trimmed.starts_with("class ")
        || trimmed.starts_with("import ")
        || trimmed.starts_with("export ")
        || trimmed.starts_with("const ")
        || trimmed.starts_with("int ")
        || trimmed.starts_with("void ")
        || trimmed.starts_with("template")
        || trimmed.starts_with("namespace ")
    {
        return (if light { 0x1d4ed8 } else { 0x7dcfff }, FontWeight::MEDIUM);
    }
    if matches!(ext, "json" | "toml" | "yaml" | "yml") && (trimmed.contains(':') || trimmed.contains('=')) {
        return (if light { 0xb45309 } else { 0xe5c07b }, FontWeight::NORMAL);
    }
    if trimmed.contains('"') || trimmed.contains('\'') {
        return (if light { 0x9a3412 } else { 0xce9178 }, FontWeight::NORMAL);
    }
    (if light { 0x27272a } else { 0xd4d4d8 }, FontWeight::NORMAL)
}

fn fade_backdrop_overlay(fade_bg: u32) -> Div {
    // Exact official Codex `maskImage` curve from `webview.asar`:
    // `linear-gradient(to bottom, rgba(0,0,0,1) 0%, rgba(0,0,0,0.21) 79%, rgba(0,0,0,0) 100%)`
    // -> smooth melt starting softly from the top, 79% blended at 79px, 100% solid `fade_bg` at bottom.
    div()
        .absolute()
        .inset_0()
        .rounded_t(px(8.))
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(79.))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(rgba((fade_bg << 8) | 0x0a), 0.),
                    linear_color_stop(rgba((fade_bg << 8) | 0xc9), 1.),
                )),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .h(px(22.))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(rgba((fade_bg << 8) | 0xc9), 0.),
                    linear_color_stop(rgba((fade_bg << 8) | 0xff), 1.),
                )),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .h(px(2.))
                .bg(rgb(fade_bg)),
        )
}

impl Desktop {
    pub(super) fn source_chat(&self, src: ChatSource) -> &Chat {
        match src {
            ChatSource::Main => self.chat(),
            ChatSource::Subagent => &self.session.workers.timeline,
        }
    }

    pub(super) fn source_chat_mut(&mut self, src: ChatSource) -> &mut Chat {
        match src {
            ChatSource::Main => self.session.chat_mut(),
            ChatSource::Subagent => &mut self.session.workers.timeline,
        }
    }

    pub(super) fn source_thread(&self, src: ChatSource) -> &str {
        match src {
            ChatSource::Main => &self.session.active,
            ChatSource::Subagent => &self.session.workers.selected,
        }
    }

    pub(super) fn render_timeline_rows(
        &self,
        src: ChatSource,
        start: usize,
        reveal: Option<usize>,
        width: f32,
        w: &Win,
        cx: &mut Cx,
    ) -> Vec<Div> {
        let c = self.colors();
        let z = self.prefs().zoom;
        let chat = self.source_chat(src);
        let entries = chat.timeline_with_retaining(start, self.prefs().show_work, reveal, |turn| {
            self.motion
                .ui_disclosure_progress(&src.disclosure_key(&format!("turn-work/{turn}")), false)
                > 0.005
        });
        let mut out = Vec::new();
        let mut idx = 0;
        while idx < entries.len() {
            match &entries[idx] {
                TimelineRow::Message(range, final_answer) => {
                    out.push(self.timeline_message_in(
                        (src, *final_answer),
                        range.clone(),
                        reveal,
                        width,
                        w,
                        cx,
                    ));
                    idx += 1;
                }
                TimelineRow::Work {
                    turn,
                    expanded,
                    elapsed,
                } => {
                    let raw_key = format!("turn-work/{turn}");
                    let motion_key = src.disclosure_key(&raw_key);
                    let work_key = motion_key.clone();
                    let seconds = elapsed.unwrap_or_default().as_secs();
                    let title = if seconds >= 60 {
                        crate::i18n::message(
                            "Worked for {}",
                            crate::i18n::message("{}m", seconds / 60)
                                + " "
                                + &crate::i18n::message("{}s", seconds % 60),
                        )
                    } else if seconds != 0 {
                        crate::i18n::message("Worked for {}", crate::i18n::message("{}s", seconds))
                    } else {
                        tr("Work log").to_owned()
                    };
                    let work_hover = SharedString::from(format!("{}-work-row/{turn}", src.prefix()));
                    let work_hover_cb = work_hover.clone();
                    let work_h = self.motion.hover_progress(&work_hover);
                    let work_fg = animation::lerp_rgb(c.muted, c.strong(), work_h);
                    let tile_id = SharedString::from(motion_key.clone());
                    let raw_toggle = raw_key.clone();
                    let motion_toggle = motion_key.clone();
                    out.push(
                        col()
                            .w(px(width))
                            .max_w(px(width))
                            .mx_auto()
                            .flex_shrink_0()
                            .mb(px(8.))
                            .child(
                                tile(tile_id, cx, move |t, _, _| {
                                    let expanded = &mut t.source_chat_mut(src).expanded;
                                    let was_open = expanded.contains(&raw_toggle);
                                    if was_open {
                                        expanded.remove(&raw_toggle);
                                    } else {
                                        expanded.insert(raw_toggle.clone());
                                    }
                                    t.motion.toggle_ui_disclosure(&motion_toggle, was_open);
                                })
                                .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                                    t.motion.set_hover(work_hover_cb.clone(), *inside);
                                    cx.notify();
                                }))
                                .self_start()
                                .gap(px(5.))
                                .h(px(27.))
                                .text_size(px(14. * z))
                                .text_color(work_fg)
                                .child(title)
                                .child(
                                    svg()
                                        .path(format!(
                                            "icons/{}.svg",
                                            if *expanded {
                                                "chevron-down"
                                            } else {
                                                "chevron-right"
                                            }
                                        ))
                                        .size(px(13.))
                                        .flex_shrink_0()
                                        .text_color(work_fg),
                                ),
                            ),
                    );
                    let work_p = self.motion.ui_disclosure_progress(&work_key, *expanded);
                    idx += 1;
                    if *expanded || work_p > 0.005 {
                        let mut group_steps = col()
                            .w(px(width))
                            .max_w(px(width))
                            .mx_auto()
                            .flex_shrink_0();
                        while let Some(TimelineRow::Message(range, false)) = entries.get(idx) {
                            group_steps = group_steps.child(self.timeline_message_in(
                                (src, false),
                                range.clone(),
                                reveal,
                                width,
                                w,
                                cx,
                            ));
                            idx += 1;
                        }
                        out.push(self.disclose(group_steps, work_p));
                    } else {
                        while matches!(entries.get(idx), Some(TimelineRow::Message(_, false))) {
                            idx += 1;
                        }
                    }
                }
            }
        }
        out
    }

    pub(super) fn conversation(&self, width: f32, rounded: bool, w: &Win, cx: &mut Cx) -> Div {
        let c = self.colors();
        let z = self.prefs().zoom;
        let margin = if width < 460. { 16. } else { 20. };
        let body_w = (width - margin * 2.).clamp(160., 790.);
        let chat = self.chat();
        let new = self.session.is_new() && !chat.busy();
        let mut pane = col()
            .h_full()
            .w(px(width))
            .flex_shrink_0()
            .overflow_hidden()
            .bg(rgb(c.bg))
            .border_color(c.surface_border())
            .border_t_1()
            .border_l_1()
            .when(rounded, |s| s.rounded_tl(px(10.)));
        let title = if new && chat.temporary.is_none() {
            tr("Новый чат").to_owned()
        } else {
            crate::model::display_thread_title(&chat.info.title)
        };
        let mut top = row()
            .h(px(45.))
            .flex_shrink_0()
            .w_full()
            .pl(px(9.))
            .pr(px(10.))
            .gap(px(4.));
        if new && chat.temporary.is_none() {
            top = top.child(space()).when(self.panel.is_none(), |s| {
                s.child(self.right_panel_toggle("right-panel-toggle", c, cx))
            });
        } else {
            top = top
                .child(
                    tile("conversation-title", cx, |t, _, _| {
                        t.target = t.session.active.clone();
                        t.popup(Menu::Title)
                    })
                    .h(px(29.))
                    .min_w_0()
                    .flex_initial()
                    .rounded_md()
                    .px(px(8.))
                    .gap(px(8.))
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .child(
                        label(title.to_string())
                            .min_w_0()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(if self.prefs().light { c.fg } else { 0xecebec }))
                            .text_size(px(14. * z)),
                    )
                    .child(icon("chevron-down", 12., c.subtle).flex_shrink_0()),
                )
                .when_some(self.linked_worktree_badge(&chat.info.cwd), |r, branch| {
                    let short: String = branch.chars().take(24).collect();
                    let wt_path = chat.info.cwd.clone();
                    r.child(
                        tile("header-worktree-badge", cx, |t, w, cx| {
                            t.open_panel(Panel::Review, w, cx)
                        })
                        .h(px(22.))
                        .px(px(7.))
                        .gap(px(4.))
                        .flex_shrink_0()
                        .rounded(px(999.))
                        .bg(rgba(if self.prefs().light {
                            0x0000000a
                        } else {
                            0xffffff14
                        }))
                        .hover(move |s| s.bg(rgb(c.hover)))
                        .child(icon("git-fork", 12., self.prefs().accent))
                        .child(
                            label(short)
                                .text_size(px(11.5))
                                .text_color(rgb(c.subtle)),
                        )
                        .tooltip_show_delay(Duration::from_millis(200))
                        .tooltip(move |w, cx| {
                            fast_tooltip(
                                format!("Worktree · {branch}\n{wt_path}"),
                                Some(420.),
                                c,
                                c.bg == 0xffffff,
                                w,
                                cx,
                            )
                        }),
                    )
                })
                .child(space());
            if self.panel.is_none() {
                let pinned = &self.prefs().pinned_header_buttons;
                let cwd = self.cwd();
                let has_dir = !cwd.is_empty() && appshot::cached_is_dir(&cwd);
                if width > 560. {
                    if pinned.iter().any(|k| k == "vscode") && has_dir {
                        let code_dir = cwd.clone();
                        top = top.child(button(
                            "header-open-vscode",
                            "vscode",
                            tr("Открыть в VS Code"),
                            c,
                            cx,
                            move |t, _, cx| t.open_in_vscode(Path::new(&code_dir), cx),
                        ));
                    }
                    if pinned.iter().any(|k| k == "explorer") && has_dir {
                        let exp_dir = cwd.clone();
                        top = top.child(button(
                            "header-open-explorer",
                            "folder-open",
                            tr("Открыть в Проводнике"),
                            c,
                            cx,
                            move |t, _, cx| t.open_in_explorer(Path::new(&exp_dir), cx),
                        ));
                    }
                    if pinned.iter().any(|k| k == "review") {
                        top = top.child(button(
                            "git",
                            "git-branch",
                            self.hint(tr("Review changes  Ctrl+Shift+G")),
                            c,
                            cx,
                            |t, w, cx| t.open_panel(Panel::Review, w, cx),
                        ));
                    }
                    if pinned.iter().any(|k| k == "terminal") {
                        top = top.child(button(
                            "shell",
                            "square-terminal",
                            self.hint(tr("Terminal  Ctrl+J")),
                            c,
                            cx,
                            |t, w, cx| t.open_panel(Panel::Terminal, w, cx),
                        ));
                    }
                    if pinned.iter().any(|k| k == "browser") {
                        top = top.child(button(
                            "browse",
                            "globe",
                            self.hint(tr("Browser  Ctrl+Shift+B")),
                            c,
                            cx,
                            |t, w, cx| t.open_panel(Panel::Browser, w, cx),
                        ));
                    }
                    if pinned.iter().any(|k| k == "share") {
                        let bounds = std::rc::Rc::new(std::cell::Cell::new(None));
                        let anchor = bounds.clone();
                        top = top.child(
                            button("share", "upload", tr("Copy"), c, cx, move |t, _, _| {
                                t.share_menu_anchor = anchor.get().map(super::menus::ShareAnchor::Button);
                                t.popup(Menu::Share);
                            })
                            .relative()
                            .child(
                                canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| {})
                                    .absolute()
                                    .inset_0(),
                            ),
                        );
                    }
                }
            }
            top = top
                .child(button(
                    "header-more",
                    "ellipsis",
                    tr("Действия и панели"),
                    c,
                    cx,
                    |t, _, _| t.popup(Menu::HeaderActions),
                ))
                .when(self.panel.is_none(), |s| {
                    s.child(self.right_panel_toggle("right-panel-toggle", c, cx))
                });
        }
        pane = pane.child(top);
        let banner_alpha = self.motion.banner_alpha.clamp(0., 1.);
        if banner_alpha > 0.005
            && let Some(issue) = self.motion.banner_retained.as_deref()
        {
            let banner_row = row()
                .w_full()
                .py(px(9.))
                .px(px(14.))
                .bg(rgb(c.raised))
                .gap(px(8.))
                .flex_shrink_0()
                .opacity(banner_alpha)
                .relative()
                .top(px((banner_alpha - 1.) * 8.))
                .child(icon("circle-alert", 16., c.bad))
                .child(
                    div()
                        .id("notice")
                        .max_h(px(108.))
                        .overflow_y_scroll()
                        .flex_1()
                        .text_size(px(13. * z))
                        .child(tr(issue).to_owned()),
                )
                .when(self.motion.banner_retained_offline, |s| {
                    s.child(pill("reconnect", tr("Retry"), true, c, cx, |t, w, cx| {
                        t.reconnect(w, cx)
                    }))
                })
                .when(
                    !self.motion.banner_retained_offline
                        && (self.chat().last_failed_draft.is_some()
                            || self.chat().pending_retry.is_some()),
                    |s| {
                        s.child(pill(
                            "retry-turn",
                            tr("Повторить"),
                            true,
                            c,
                            cx,
                            |t, w, cx| {
                                let key = t.session.active.clone();
                                t.session.retry_last_turn(key);
                                t.sync_editor(w, cx);
                                cx.notify();
                            },
                        ))
                    },
                )
                .child(button(
                    "dismiss-error",
                    "x",
                    tr("Dismiss"),
                    c,
                    cx,
                    |t, _, _| {
                        let key = t.session.active.clone();
                        let _ = t.session.cancel_auto_retry(&key);
                        t.session.banner = None;
                        t.session.chat_mut().notice = None
                    },
                ));
            pane = pane.child(div().w_full().overflow_hidden().flex_shrink_0().child(banner_row));
        }
        if chat.temporary.is_some() {
            pane = pane.child(
                row()
                    .w_full()
                    .gap(px(8.))
                    .h(px(35.))
                    .flex_shrink_0()
                    .px(px(14.))
                    .text_color(rgb(c.muted))
                    .child(icon("message-circle-dashed", 15., c.muted))
                    .child(
                        label(tr("Temporary · Chat and draft won’t be saved to history."))
                            .flex_1()
                            .text_size(px(12.5)),
                    )
                    .child(button(
                        "close-temp",
                        "x",
                        tr("Close this chat"),
                        c,
                        cx,
                        |t, w, cx| t.request_temp_close(&t.chat().draft_id.clone(), w, cx),
                    )),
            );
        }
        if new {
            let project = &chat.info.cwd;
            let project_name = if project.is_empty() {
                tr("Выбрать проект").to_string()
            } else {
                self.session.projects.label(project)
            };
            let checkout = self.branch_button(body_w, c, cx);
            let project_max = if checkout.is_some() {
                body_w * 0.42
            } else {
                body_w * 0.58
            };
            let h = self.last_bounds.1;
            let occupied = chat.draft.text.lines().count() > 5
                || chat.draft.text.len() > 320
                || !chat.draft.files.is_empty();
            let strip_w = (body_w - 28.).max(180.);
            return pane
                .child(
                    col()
                        .flex_1()
                        .w_full()
                        .items_center()
                        .justify_center()
                        .overflow_hidden()
                        .when(h > 475. || !occupied, |v| {
                            v.child(self.welcome(
                                body_w,
                                (!project.is_empty()).then_some(project_name.clone()),
                                cx,
                            ))
                        }),
                )
                .child(
                    col()
                        .flex_shrink_0()
                        .w_full()
                        .items_center()
                        .pb(px(15.))
                        .child(
                            row()
                                .w(px(strip_w))
                                .h(px(36.))
                                .px(px(10.))
                                .gap(px(10.))
                                .bg(rgb(c.raised))
                                .border_t_1()
                                .border_l_1()
                                .border_r_1()
                                .border_color(rgb(c.border))
                                .rounded_t(px(14.))
                                .mb(px(-1.))
                                .child(
                                    tile("where", cx, |t, _, _| t.popup(Menu::Location))
                                        .tooltip_show_delay(Duration::from_millis(200))
                                        .tooltip(move |w, cx| {
                                            fast_tooltip(
                                                tr("Choose where to run this chat"),
                                                None,
                                                c,
                                                c.bg == 0xffffff,
                                                w,
                                                cx,
                                            )
                                        })
                                        .gap(px(6.))
                                        .h(px(26.))
                                        .rounded_md()
                                        .px(px(6.))
                                        .hover(move |s| s.bg(rgb(c.hover)))
                                        .child(icon("monitor", 14., c.fg))
                                        .child(
                                            label(tr("Этот компьютер"))
                                                .text_size(px(13. * z))
                                                .text_color(rgb(c.fg)),
                                        ),
                                )
                                .child(
                                    tile("project-picker", cx, |t, w, cx| {
                                        t.show_modal(Modal::Project, w, cx)
                                    })
                                    .h(px(26.))
                                    .max_w(px(project_max))
                                    .px(px(6.))
                                    .rounded_md()
                                    .gap(px(6.))
                                    .text_color(rgb(c.muted))
                                    .hover(move |s| s.bg(rgb(c.hover)))
                                    .child(icon("folder", 14., c.muted))
                                    .child(label(project_name).text_size(px(13. * z))),
                                )
                                .child(space())
                                .children(checkout),
                        )
                        .child(self.composer(body_w, w, cx)),
                );
        }
        let footer_h = self.composer_footer_height.get().clamp(96., 460.);
        let mut timeline = col()
            .id("timeline")
            .w_full()
            .flex_1()
            .items_center()
            .overflow_y_scroll()
            .track_scroll(&self.chat_scroll)
            .on_scroll(cx.listener(|t, e: &ScrollEvent, w, cx| {
                t.width_anchor = None;
                let line_h = px(21. * t.prefs().zoom);
                let delta_px = f32::from(e.delta.pixel_delta(line_h).y);
                let upward = delta_px > 0.;
                let was_auto = t.chat().auto_scroll;
                let mut should_notify = false;
                if let ScrollDelta::Lines(delta) = e.delta
                    && delta.y.abs() > 0.001
                {
                    let absorbed = t.chat_scroll.take_preserved_growth();
                    if absorbed > px(0.5) {
                        t.motion.chat_wheel.shift(
                            -f32::from(absorbed),
                            f32::from(t.chat_scroll.max_offset().y),
                        );
                    }
                    let reduced = t.motion.reduced;
                    let active = t.motion.chat_wheel.absorb_wheel(
                        &t.chat_scroll,
                        delta_px,
                        delta.y * 42.,
                        reduced,
                    );
                    if upward {
                        t.session.chat_mut().auto_scroll = false;
                        t.queue_earlier(cx);
                    } else if !active && t.at_end() {
                        t.session.chat_mut().auto_scroll = true;
                    } else if active {
                        t.session.chat_mut().auto_scroll = false;
                    }
                    should_notify = active || t.chat().auto_scroll != was_auto;
                } else {
                    t.motion.chat_wheel.cancel();
                    let max_y = f32::from(t.chat_scroll.max_offset().y).max(0.);
                    let cur_y = f32::from(t.chat_scroll.offset().y);
                    let clamped_y = cur_y.clamp(-max_y, 0.);
                    if (cur_y - clamped_y).abs() >= 0.25 {
                        t.chat_scroll.set_offset(point(t.chat_scroll.offset().x, px(clamped_y)));
                    }
                    if upward {
                        t.session.chat_mut().auto_scroll = false;
                    }
                    let weak = cx.weak_entity();
                    w.on_next_frame(move |_, cx| {
                        let _ = weak.update(cx, |t, cx| {
                            if !t.motion.chat_wheel.is_active() {
                                t.session.chat_mut().auto_scroll = !upward && t.at_end();
                            }
                            if upward {
                                t.queue_earlier(cx);
                            }
                            cx.notify()
                        });
                    });
                }
                if should_notify {
                    cx.notify();
                }
            }))
            .pt(px(14.))
            .pb(px(footer_h + 18.));
        let start = chat.messages.len().saturating_sub(self.visible_messages);
        if let Some(older) = chat.history_error {
            timeline = timeline.child(
                pill(
                    "retry-history",
                    tr("Reload history"),
                    false,
                    c,
                    cx,
                    move |t, _, _| {
                        if older {
                            t.load_earlier(0);
                        } else {
                            t.session.history(false);
                        }
                    },
                )
                .flex_shrink_0(),
            );
        }
        let reveal = self.timeline_search_hit();
        timeline = timeline.children(self.render_timeline_rows(
            ChatSource::Main,
            start,
            reveal,
            body_w - 22.,
            w,
            cx,
        ));
        if chat.turn.is_some()
            && chat.requests.is_empty()
            && chat.messages.last().is_none_or(|m| m.role == Role::User)
        {
            timeline = timeline.child(self.thinking(body_w - 22., w))
        }
        if let Some(draft) = &chat.sending
            && chat.answers.sending.is_empty()
        {
            let m = Message::new("sending", Role::User, &draft.text);
            timeline = timeline.child(self.message(&m, usize::MAX - 1, body_w - 22., w, cx))
        }
        let earlier = self.earlier_results(body_w - 22., c);
        let rail = earlier.is_none();
        let surface = col()
            .flex_1()
            .w_full()
            .relative()
            .overflow_hidden()
            .child(earlier.unwrap_or_else(|| {
                col()
                    .flex_1()
                    .relative()
                    .w_full()
                    .child(timeline)
                    .when(chat.loading, |s| {
                        s.child(
                            row()
                                .absolute()
                                .top(px(2.))
                                .left_0()
                                .right_0()
                                .justify_center()
                                .child(self.spinner(94000, c.muted)),
                        )
                    })
            }))
            .when(self.finder.place == Some(find_chat::Where::Chat), |s| {
                s.child(
                    div()
                        .absolute()
                        .top(px(10.))
                        .right(px(14.))
                        .child(self.finder_bar(width, c, cx)),
                )
            });
        let view = cx.weak_entity();
        let footer_cell = self.composer_footer_height.clone();
        let lift = self.motion.composer_offset * ((self.last_bounds.1 - 81.) * 0.5 - 55.).max(0.);
        let jump_button = (!chat.auto_scroll && chat.requests.is_empty()).then(|| {
            let jump = div().child(
                button(
                    "to-bottom",
                    "arrow-down",
                    tr("Jump to latest"),
                    c,
                    cx,
                    |t, _, _| {
                        t.motion.chat_wheel.cancel();
                        t.session.chat_mut().auto_scroll = true;
                        t.chat_scroll.scroll_to_bottom()
                    },
                )
                .bg(rgb(c.raised))
                .border_1()
                .border_color(c.surface_border())
                .rounded_full()
                .shadow_sm()
                .mb(px(8.)),
            );
            if self.motion.reduced {
                jump.into_any_element()
            } else {
                jump.with_animation(
                    "to-bottom-enter",
                    Animation::new(Duration::from_millis(180)).with_easing(crate::motion::snappy),
                    |node, t| node.relative().top(px((1. - t) * 6.)).opacity(t),
                )
                .into_any_element()
            }
        });
        let finish = move |footer_body: Div| {
            let measure_view = view.clone();
            let measure_cell = footer_cell.clone();
            let measured_body = col()
                .relative()
                .w_full()
                .items_center()
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(px(-(15. + lift)))
                        .h(px(62. + lift))
                        .bg(linear_gradient(
                            180.,
                            linear_color_stop(rgba(c.bg << 8), 0.),
                            linear_color_stop(rgb(c.bg), 0.72),
                        )),
                )
                .child(footer_body)
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, w, _| {
                            let next = (f32::from(bounds.size.height) + 15.).clamp(96., 460.);
                            let prev = measure_cell.get();
                            if (next - prev).abs() > 2. {
                                measure_cell.set(next);
                                let entity = measure_view.clone();
                                w.on_next_frame(move |_, cx| {
                                    let _ = entity.update(cx, |t, cx| {
                                        if t.chat().auto_scroll && !t.motion.chat_wheel.is_active() {
                                            t.chat_scroll.scroll_to_bottom();
                                        }
                                        cx.notify();
                                    });
                                });
                            }
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                );
            let bottom = col()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .w_full()
                .items_center()
                .pb(px(15. + lift))
                .children(jump_button)
                .child(measured_body);
            pane.child(surface.child(bottom).when(rail, |s| {
                s.child(scroll::rail(
                    "main-scrollbar",
                    &self.chat_scroll,
                    true,
                    self.prefs().light,
                    Some(view),
                ))
            }))
        };
        let mut bottom = col().relative().w_full().items_center();
        if chat.requests.is_empty()
            && let Some(status) = self.goal_indicator(body_w, cx)
        {
            bottom = bottom.child(status)
        }
        if let Some(q) = chat.requests.front() {
            bottom = bottom.child(self.approval(q, body_w, cx))
        } else if let Some(card) = self.reply_view(body_w, c, cx) {
            bottom = bottom.child(card)
        } else if self.motion.working_pill_alpha > 0.005 {
            let p = self.motion.working_pill_alpha.clamp(0., 1.);
            let lt = self.motion.working_pill_label_t.clamp(0., 1.);
            let curr_text = self.motion.working_pill_text.clone();
            let prev_text = self.motion.working_pill_prev_text.clone();
            let duration = self.motion.working_pill_duration.clone();
            let label_slot = if let Some(prev) = prev_text {
                div()
                    .relative()
                    .top(px(-0.55))
                    .text_size(px(13. * z))
                    .font_weight(FontWeight(450.))
                    .child(
                        div()
                            .opacity(1. - lt)
                            .relative()
                            .top(px(-lt * 3.))
                            .text_color(rgb(c.muted))
                            .child(prev),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px((1. - lt) * 3.))
                            .left_0()
                            .opacity(lt)
                            .child(self.shimmer_label(
                                "working-sheen",
                                curr_text.into(),
                                13. * z,
                                w,
                            )),
                    )
            } else {
                div()
                    .relative()
                    .top(px(-0.55))
                    .text_size(px(13. * z))
                    .font_weight(FontWeight(450.))
                    .child(self.shimmer_label(
                        "working-sheen",
                        curr_text.into(),
                        13. * z,
                        w,
                    ))
            };
            bottom = bottom.child(
                tile("working", cx, |t, _, _| t.popup(Menu::Working))
                    .px(px(11.))
                    .gap(px(8.))
                    .h(px(33.5))
                    .rounded_full()
                    .mb(px(8.))
                    .opacity(p)
                    .relative()
                    .top(px((1. - p) * 6.))
                    .bg(rgb(if self.prefs().light {
                        c.badge
                    } else {
                        c.compose
                    }))
                    .border_1()
                    .border_color(rgb(c.border))
                    .child(self.pulse(c.purple))
                    .child(label_slot)
                    .child(
                        label(duration)
                            .text_size(px(12.5 * z))
                            .text_color(rgb(c.subtle)),
                    ),
            )
        }
        if chat.requests.is_empty()
            && let Some(queue) = self.queued_messages(body_w, cx)
        {
            bottom = bottom.child(queue)
        }
        if (!chat.requests.is_empty() || self.reply_key().is_some())
            && (self.last_bounds.1 < 540.
                || chat.draft.text.len() > 140
                || chat.draft.text.lines().count() > 2
                || !chat.draft.files.is_empty())
        {
            return finish(
                bottom.child(
                    row()
                        .w(px(body_w))
                        .h(px(30.))
                        .gap(px(6.))
                        .child(
                            label(if chat.draft.empty() {
                                tr("Waiting for your response")
                            } else {
                                tr("Your draft is preserved")
                            })
                            .flex_1()
                            .text_size(px(12.5))
                            .text_color(rgb(c.muted)),
                        )
                        .child(button(
                            "prompt-stop",
                            "square",
                            tr("Stop turn"),
                            c,
                            cx,
                            |t, _, _| t.session.stop(t.session.active.clone()),
                        )),
                ),
            );
        }
        finish(bottom.child(self.composer(body_w, w, cx)))
    }
    fn timeline_search_hit(&self) -> Option<usize> {
        if self.finder.place != Some(find_chat::Where::Chat) {
            return None;
        }
        let hit = self.session.found.active()?;
        self.chat().messages.iter().position(|m| m.id == hit.id)
    }

    fn timeline_message_in(
        &self,
        (src, final_answer): (ChatSource, bool),
        range: std::ops::Range<usize>,
        reveal: Option<usize>,
        width: f32,
        w: &Win,
        cx: &mut Cx,
    ) -> Div {
        let message = &self.source_chat(src).messages[range.start];
        let ix = range.start;
        let found = reveal.is_some_and(|i| range.contains(&i));
        let row = if src == ChatSource::Main
            && (!message.questions.is_empty() || !message.replies.is_empty())
        {
            self.question_message(message, ix, width, cx)
        } else if src == ChatSource::Main && message.viewed_image {
            self.viewed_images(range, width, cx)
        } else if crate::model::is_work_step(message) {
            self.commands_in(src, range, width, w, cx)
        } else {
            self.message_with_footer_in((src, final_answer), message, ix, width, w, cx)
        };
        row.when(found, |s| {
            s.relative().child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(-10.))
                    .w(px(3.))
                    .bg(rgb(0xdd993b))
                    .rounded_full(),
            )
        })
    }

    pub(super) fn message(&self, m: &Message, i: usize, width: f32, w: &Win, cx: &mut Cx) -> Div {
        self.message_with_footer_in((ChatSource::Main, false), m, i, width, w, cx)
    }

    pub(super) fn message_in(
        &self,
        src: ChatSource,
        m: &Message,
        i: usize,
        width: f32,
        w: &Win,
        cx: &mut Cx,
    ) -> Div {
        self.message_with_footer_in((src, false), m, i, width, w, cx)
    }

    pub(super) fn message_with_footer_in(
        &self,
        (src, final_answer): (ChatSource, bool),
        m: &Message,
        i: usize,
        width: f32,
        w: &Win,
        cx: &mut Cx,
    ) -> Div {
        let c = self.colors();
        let z = self.prefs().zoom;
        let chat = self.source_chat(src);
        let id_ix = i + src.id_offset();
        if src == ChatSource::Main
            && let Some(view) = self.revision_view(m, width, cx)
        {
            return view;
        }
        let group = SharedString::from(format!("{}-bubble-{i}", src.prefix()));
        let inner = col()
            .w(px(width))
            .flex_shrink_0()
            .group(group.clone())
            .text_size(px(14. * z))
            .line_height(px(22.75 * z));
        let is_user = m.role == Role::User;
        let mut inner = inner.when(
            matches!(m.role, Role::User | Role::Plan | Role::Agent),
            |v| v.font_family(self.prefs().fonts.body()),
        );
        if !m.images.is_empty() {
            if is_user {
                inner = inner.items_end()
            }
            inner = inner.child(self.media_strip(
                &m.images,
                id_ix,
                if is_user { width * 0.7 } else { width },
                is_user,
                cx,
            ))
        }
        let txt = m.text.clone();
        let id = m.id.clone();
        let open = chat.expanded.contains(&id);
        match m.role {
            Role::User => {
                let (display_txt, pasted_blocks) = crate::model::parse_pasted_text_blocks(&txt);
                let (display_txt, ref_files) = crate::model::parse_referenced_files(&display_txt);
                let has_pasted = !pasted_blocks.is_empty();
                let has_refs = !ref_files.is_empty();
                let txt = display_txt;
                let key = format!("user-expanded/{id}");
                let motion_key = format!("{}-{key}", src.prefix());
                let excerpt = if txt.is_empty() {
                    None
                } else {
                    revise::excerpt(
                        &txt,
                        width * 0.70 - 32.,
                        14. * z,
                        self.prefs().fonts.body(),
                        w,
                    )
                };
                let expanded = chat.expanded.contains(&key)
                    || (src == ChatSource::Main
                        && self.finder.place == Some(find_chat::Where::Chat)
                        && self
                            .session
                            .found
                            .active()
                            .is_some_and(|hit| hit.id == m.id));
                let long = excerpt.is_some();
                let bubble_bg = c.raised;
                let bubble_anim = if long && !self.motion.reduced {
                    self.motion.user_bubble_anim(&motion_key)
                } else {
                    None
                };
                let user_fg = c.fg;
                let display = excerpt.filter(|_| !expanded && bubble_anim.is_none())
                    .map_or_else(|| txt.clone(), |part| format!("{part}…"));
                let text_el = typography::user_message_with_swatches(
                    id_ix,
                    &display,
                    z,
                    self.prefs().light,
                    user_fg,
                    self.prefs().fonts.mono(),
                    |text| self.chat_match_styles(src, &m.id, text),
                );
                let text_wrap = if long {
                    let top_mid = ((0.45) * 255.0_f32).round().clamp(0., 255.) as u32;
                    let fade_overlay = col()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(px(34.))
                        .child(
                            div().w_full().h(px(18.)).bg(linear_gradient(
                                180.,
                                linear_color_stop(rgba(bubble_bg << 8), 0.),
                                linear_color_stop(rgba((bubble_bg << 8) | top_mid), 1.),
                            )),
                        )
                        .child(
                            div().w_full().h(px(16.)).bg(linear_gradient(
                                180.,
                                linear_color_stop(rgba((bubble_bg << 8) | top_mid), 0.),
                                linear_color_stop(rgba((bubble_bg << 8) | 0xff), 1.),
                            )),
                        );
                    if let Some((seq, target_open)) = bubble_anim {
                        let line_h = 22.75 * z;
                        let wrap_w = width * 0.70 - 32.;
                        let font_family = self.prefs().fonts.body();
                        let collapsed_text = excerpt
                            .map(|p| typography::plain_display_text(&format!("{p}…")))
                            .unwrap_or_default();
                        let collapsed_lines = revise::wrapped_line_count(
                            &collapsed_text,
                            wrap_w,
                            14. * z,
                            font_family.clone(),
                            w,
                        );
                        let full_text = typography::plain_display_text(&txt);
                        let full_lines = revise::wrapped_line_count(
                            &full_text,
                            wrap_w,
                            14. * z,
                            font_family,
                            w,
                        );
                        let collapsed_h = collapsed_lines as f32 * line_h;
                        let full_h = (full_lines as f32 * line_h).max(collapsed_h);
                        let (from_h, to_h) = if target_open {
                            (collapsed_h, full_h)
                        } else {
                            (full_h, collapsed_h)
                        };
                        let fade_id =
                            SharedString::from(format!("user-fade/{motion_key}/{seq}"));
                        let box_id =
                            SharedString::from(format!("user-box/{motion_key}/{seq}"));
                        let anim_fade = fade_overlay
                            .with_animation(
                                fade_id,
                                Animation::new(Duration::from_millis(240))
                                    .with_easing(|t| 1. - (1. - t).powi(3)),
                                move |el, delta| {
                                    el.opacity(if target_open {
                                        (1. - delta).clamp(0., 1.)
                                    } else {
                                        delta.clamp(0., 1.)
                                    })
                                },
                            )
                            .into_any_element();
                        div()
                            .relative()
                            .flex_shrink_0()
                            .child(text_el)
                            .child(anim_fade)
                            .with_animation(
                                box_id,
                                Animation::new(Duration::from_millis(240))
                                    .with_easing(|t| 1. - (1. - t).powi(3)),
                                move |el, delta| {
                                    let h = from_h + (to_h - from_h) * delta;
                                    el.h(px(h)).overflow_hidden()
                                },
                            )
                            .into_any_element()
                    } else {
                        div()
                            .relative()
                            .child(text_el)
                            .when(!expanded, |s| s.child(fade_overlay))
                            .into_any_element()
                    }
                } else {
                    text_el.into_any_element()
                };
                let bubble_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>> =
                    std::rc::Rc::new(std::cell::Cell::new(None));
                let mut shown = col().gap(px(7.)).child(text_wrap);
                if excerpt.is_some() {
                    let click_bounds = bubble_bounds.clone();
                    let chevron = icon("chevron-down", 13., c.muted);
                    let chevron = if let Some((seq, target_open)) = bubble_anim {
                        let chev_id =
                            SharedString::from(format!("user-chev/{motion_key}/{seq}"));
                        chevron
                            .with_animation(
                                chev_id,
                                Animation::new(Duration::from_millis(240))
                                    .with_easing(|t| 1. - (1. - t).powi(3)),
                                move |el, delta| {
                                    let deg = if target_open {
                                        180. * delta
                                    } else {
                                        180. * (1. - delta)
                                    };
                                    el.with_transformation(Transformation::rotate(radians(
                                        deg.to_radians(),
                                    )))
                                },
                            )
                            .into_any_element()
                    } else if expanded {
                        chevron
                            .with_transformation(Transformation::rotate(radians(
                                std::f32::consts::PI,
                            )))
                            .into_any_element()
                    } else {
                        chevron.into_any_element()
                    };
                    shown = shown.child(
                        tile(("show-user", id_ix), cx, move |t, _, _| {
                            let was_open = t.source_chat_mut(src).expanded.contains(&key);
                            let expanded_set = &mut t.source_chat_mut(src).expanded;
                            if was_open {
                                expanded_set.remove(&key);
                            } else {
                                expanded_set.insert(key.clone());
                            }
                            t.motion.toggle_user_bubble(&motion_key, was_open);
                            if was_open
                                && let Some(bb) = click_bounds.get()
                            {
                                match src {
                                    ChatSource::Main => {
                                        let vb = t.chat_scroll.bounds();
                                        if bb.top() < vb.top() {
                                            let above = f32::from(vb.top() - bb.top());
                                            let cur_pos = -f32::from(t.chat_scroll.offset().y);
                                            let target_pos = (cur_pos - (above + 14.)).max(0.);
                                            t.session.chat_mut().auto_scroll = false;
                                            t.motion.chat_wheel.scroll_to_pos(
                                                &t.chat_scroll,
                                                target_pos,
                                                t.motion.reduced,
                                            );
                                        }
                                    }
                                    ChatSource::Subagent => {
                                        let vb = t.side.scroll.bounds();
                                        if bb.top() < vb.top() {
                                            let above = f32::from(vb.top() - bb.top());
                                            let max_y =
                                                f32::from(t.side.scroll.max_offset().y).max(0.);
                                            let cur_pos = -f32::from(t.side.scroll.offset().y);
                                            let target_pos =
                                                (cur_pos - (above + 14.)).clamp(0., max_y);
                                            t.side.scroll.set_offset(point(
                                                t.side.scroll.offset().x,
                                                px(-target_pos),
                                            ));
                                        }
                                    }
                                }
                            }
                        })
                        .self_start()
                        .text_size(px(13. * z))
                        .gap(px(4.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(c.muted))
                        .hover(move |s| s.text_color(rgb(c.fg)))
                        .child(if expanded {
                            tr("Collapse message")
                        } else {
                            tr("Show more")
                        })
                        .child(chevron),
                    )
                }
                if has_pasted {
                    let mut chips = col().gap(px(6.)).mb(px(if txt.is_empty() { 0. } else { 6. })).items_end();
                    let mut preceding_matches = self.session.found.pattern()
                        .map_or(0, |re| re.find_iter(&txt).count());
                    for (pi, blk) in pasted_blocks.iter().enumerate() {
                        let match_offset = preceding_matches;
                        preceding_matches += self.session.found.pattern()
                            .map_or(0, |re| re.find_iter(&blk.body).count());
                        let paste_key = format!("paste/{id}/{pi}");
                        let paste_open = chat.expanded.contains(&paste_key)
                            || (src == ChatSource::Main
                                && self.finder.place == Some(find_chat::Where::Chat)
                                && self.session.found.active().is_some_and(|hit| hit.id == m.id)
                                && self.session.found.pattern().is_some_and(|re| re.is_match(&blk.body)));
                        let lines = blk.body.lines().count().max(1);
                        let bytes = blk.body.len() as u64;
                        let meta = media::format_pasted_stats(lines, bytes);
                        let meta_label = if blk.truncated {
                            format!("{meta} · {}", tr("предпросмотр"))
                        } else {
                            meta
                        };
                        let preview_body = blk.body.clone();
                        let mut card = col()
                            .max_w(px(width * 0.70))
                            .rounded(px(12.))
                            .bg(rgb(c.raised))
                            .border_1()
                            .border_color(rgb(c.border))
                            .child(
                                tile(("pasted-chip", id_ix * 31 + pi), cx, move |t, _, _| {
                                    let set = &mut t.source_chat_mut(src).expanded;
                                    if !set.remove(&paste_key) {
                                        set.insert(paste_key.clone());
                                    }
                                })
                                .gap(px(8.))
                                .px(px(12.))
                                .py(px(8.))
                                .rounded(px(12.))
                                .hover(move |s| s.bg(rgb(c.hover)))
                                .child(icon("file-text", 14., c.subtle))
                                .child(
                                    col()
                                        .gap(px(1.))
                                        .child(
                                            label(tr("Вставленный текст"))
                                                .text_size(px(12.5 * z))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(c.fg)),
                                        )
                                        .child(
                                            label(format!("{} · {meta_label}", blk.name))
                                                .text_size(px(11.5 * z))
                                                .text_color(rgb(c.muted)),
                                        ),
                                )
                                .child(icon(
                                    if paste_open {
                                        "chevron-up"
                                    } else {
                                        "chevron-down"
                                    },
                                    13.,
                                    c.muted,
                                )),
                            );
                        if paste_open {
                            let copy_body = preview_body.clone();
                            card = card.child(
                                col()
                                    .w(px((width * 0.68).min(560.)))
                                    .border_t_1()
                                    .border_color(rgb(c.border))
                                    .child(
                                        row()
                                            .px(px(10.))
                                            .py(px(5.))
                                            .child(
                                                label(blk.name.clone())
                                                    .text_size(px(11.5 * z))
                                                    .text_color(rgb(c.muted)),
                                            )
                                            .child(space())
                                            .child(
                                                tile(
                                                    ("copy-paste", id_ix * 31 + pi),
                                                    cx,
                                                    move |_, _, cx| {
                                                        clipboard(copy_body.clone(), cx)
                                                    },
                                                )
                                                .child(icon("copy", 13., c.muted)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id(("paste-body", id_ix * 31 + pi))
                                            .max_h(px(260.))
                                            .overflow_y_scroll()
                                            .px(px(10.))
                                            .pb(px(8.))
                                            .font_family(self.prefs().fonts.mono())
                                            .text_size(px(12. * z * self.prefs().fonts.scale()))
                                            .line_height(px(17. * z * self.prefs().fonts.scale()))
                                            .text_color(rgb(c.fg))
                                            .child(gpui_base::SelectableText::new(
                                                ("paste-text", id_ix * 31 + pi),
                                                preview_body.clone(),
                                            ).highlights(self.fragment_match_styles(
                                                src, &m.id, &preview_body, match_offset,
                                            ))),
                                    ),
                            );
                        }
                        chips = chips.child(card);
                    }
                    inner = inner.items_end().child(chips);
                }
                if has_refs {
                    let scale = w.scale_factor();
                    let light = self.prefs().light;
                    let mut refs = col()
                        .gap(px(6.))
                        .mb(px(if txt.is_empty() { 0. } else { 6. }))
                        .items_end();
                    for (ri, raw_path) in ref_files.iter().enumerate() {
                        let name = file_name(raw_path);
                        let ext_label = Path::new(raw_path)
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.to_ascii_uppercase())
                            .filter(|e| !e.is_empty() && e.len() <= 8)
                            .unwrap_or_else(|| tr("Файл").to_owned());
                        let open_path = raw_path.clone();
                        let hint = resources::short_path(raw_path, 64);
                        let card = tile(("ref-file", id_ix * 31 + ri), cx, move |t, w, cx| {
                            t.preview_attachment(&open_path, w, cx)
                        })
                        .max_w(px(width * 0.70))
                        .gap(px(10.))
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(12.))
                        .bg(rgb(c.raised))
                        .border_1()
                        .border_color(rgb(c.border))
                        .hover(move |s| s.bg(rgb(c.hover)))
                        .child(
                            row()
                                .justify_center()
                                .size(px(30.))
                                .flex_shrink_0()
                                .child(file_card_icon(raw_path, light, scale)),
                        )
                        .child(
                            col()
                                .min_w_0()
                                .gap(px(1.))
                                .overflow_hidden()
                                .child(
                                    label(name)
                                        .text_size(px(13. * z))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(c.fg)),
                                )
                                .child(
                                    label(ext_label)
                                        .text_size(px(11.5 * z))
                                        .text_color(rgb(c.muted)),
                                ),
                        )
                        .tooltip_show_delay(Duration::from_millis(200))
                        .tooltip(move |w, cx| {
                            fast_tooltip(hint.clone(), Some(460.), c, light, w, cx)
                        });
                        refs = refs.child(card);
                    }
                    inner = inner.items_end().child(refs);
                }
                if !txt.is_empty() || (!has_pasted && !has_refs) {
                    inner = inner.items_end().child(
                        div()
                            .relative()
                            .bg(rgb(bubble_bg))
                            .border_1()
                            .border_color(rgb(c.border))
                            .text_color(rgb(user_fg))
                            .px(px(16.))
                            .pt(px(10.))
                            .pb(px(10.8))
                            .rounded(px(20.))
                            .max_w(px(width * 0.70))
                            .min_w(px(24.))
                            .when(long, |s| {
                                s.child(
                                    canvas(|_, _, _| (), move |b, _, _, _| bubble_bounds.set(Some(b)))
                                        .absolute()
                                        .top_0()
                                        .left_0()
                                        .size_full(),
                                )
                            })
                            .child(shown),
                    );
                }
            }
            Role::Agent | Role::Plan => {
                let tx = self.browser.events.clone();
                let source_key = self.session.active.clone();
                let thread_key = self.source_thread(src);
                let source = chat_markdown_style(
                    self.matching_markdown(src, &m.id, &txt, cx)
                        .unwrap_or_else(|| TextView::markdown(
                            SharedString::from(format!("answer-{}-{thread_key}-{i}", src.prefix())),
                            txt.clone(),
                        ))
                        .selectable(true)
                        .scrollable(false),
                    c,
                    z,
                    self.prefs().light,
                )
                .code_block_actions({
                    let tx_vis = tx.clone();
                    move |block, _, _| {
                        let text = block.code();
                        let lang = block
                            .lang()
                            .map(|l| l.trim().to_ascii_lowercase())
                            .unwrap_or_default();
                        let is_visual = matches!(lang.as_str(), "html" | "htm" | "svg")
                            || text.trim_start().starts_with("<svg");
                        let text_vis = text.clone();
                        let tx_btn = tx_vis.clone();
                        row()
                            .gap(px(2.))
                            .when(is_visual, |r| {
                                r.child(
                                    row()
                                        .id(("preview-code", id_ix))
                                        .cursor_pointer()
                                        .size(px(26.))
                                        .rounded_md()
                                        .justify_center()
                                        .hover(move |s| s.bg(rgb(c.badge)))
                                        .child(icon("eye", 14., c.subtle))
                                        .on_click(move |_, _, _| {
                                            if let Ok(url) = crate::workspace::artifact_preview::register_visual_snippet(&lang, &text_vis) {
                                                let _ = tx_btn.try_send(WebEvent::PreviewUrl(url));
                                            }
                                        })
                                        .tooltip_show_delay(Duration::from_millis(200))
                                        .tooltip(move |w, cx| {
                                            fast_tooltip(
                                                tr("Превью в WebView2"),
                                                None,
                                                c,
                                                c.bg == 0xffffff,
                                                w,
                                                cx,
                                            )
                                        }),
                                )
                            })
                            .child(
                                row()
                                    .id(("copy-code", id_ix))
                                    .cursor_pointer()
                                    .size(px(26.))
                                    .rounded_md()
                                    .justify_center()
                                    .hover(move |s| s.bg(rgb(c.badge)))
                                    .child(icon("copy", 14., c.subtle))
                                    .on_click(move |_, _, cx| {
                                        cx.stop_propagation();
                                        clipboard(text.to_string(), cx)
                                    })
                                    .tooltip_show_delay(Duration::from_millis(200))
                                    .tooltip(move |w, cx| {
                                        fast_tooltip(tr("Copy code"), None, c, c.bg == 0xffffff, w, cx)
                                    }),
                            )
                    }
                })
                .when(!self.motion.reduced, |v| {
                    v.motion(
                        gpui_component::text::TextViewMotion::default()
                            .with_stream_fade(Duration::from_millis(
                                crate::motion::STREAM.duration() as u64,
                            ))
                            .with_stream_fade_easing(gpui_base::Easing::EaseOut),
                    )
                })
                .plugin(HexColorSwatches::new(
                    c,
                    z,
                    self.prefs().light,
                    self.prefs().fonts.mono(),
                ))
                .plugin(LocalFileLinks {
                    max_width: width,
                    open: {
                        let tx = tx.clone();
                        let source_key = source_key.clone();
                        move |href| {
                            let _ = tx.try_send(WebEvent::LocalLink(source_key.clone(), href));
                        }
                    },
                })
                .on_link_click(move |href, _, _, _| {
                    if browser::allowed(href.as_ref()) {
                        let _ = tx.try_send(WebEvent::New(href.to_string()));
                    } else {
                        let _ =
                            tx.try_send(WebEvent::LocalLink(source_key.clone(), href.to_string()));
                    }
                });
                if m.role == Role::Plan {
                    let id = m.id.clone();
                    let can_apply = src == ChatSource::Main
                        && self.session.stored()
                        && !chat.busy()
                        && !chat.loading
                        && !chat.info.archived
                        && self.session.ready
                        && !m.running;
                    let mut card = col()
                        .w_full()
                        .gap(px(11.))
                        .px(px(15.))
                        .py(px(14.))
                        .rounded(px(15.))
                        .bg(rgb(c.raised))
                        .border_1()
                        .border_color(rgb(c.badge))
                        .child(
                            row()
                                .gap(px(8.))
                                .text_size(px(13.))
                                .text_color(rgb(c.muted))
                                .child(icon("list-checks", 15., c.muted))
                                .child(tr("Plan")),
                        )
                        .child(div().w_full().child(source));
                    if can_apply {
                        card = card.child(
                            row().justify_end().child(
                                tile(("approve-plan", id_ix), cx, move |t, w, cx| {
                                    t.show_plan(id.clone(), w, cx)
                                })
                                .rounded_full()
                                .px(px(14.))
                                .h(px(31.))
                                .text_size(px(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .bg(rgb(c.fg))
                                .text_color(rgb(c.bg))
                                .hover(|s| s.opacity(0.85))
                                .child(tr("Implement plan")),
                            ),
                        )
                    }
                    inner = inner.child(card)
                } else {
                    inner = inner.child(div().w_full().child(source));
                    if src == ChatSource::Main
                        && let Some(files) = self.outputs(m, i, width, cx)
                    {
                        inner = inner.child(files)
                    }
                }
            }
            Role::Info | Role::Error => {
                return inner.mb(px(15.)).child(
                    div()
                        .text_color(rgb(if m.role == Role::Error {
                            c.bad
                        } else {
                            c.muted
                        }))
                        .text_size(px(13. * z))
                        .child(tr(&txt).to_owned()),
                );
            }
            Role::Tool | Role::Reasoning => {
                if m.role == Role::Reasoning && m.text.trim().is_empty() {
                    return inner;
                }
                let is_mcp = m.sources.as_ref().is_some_and(|r| r.tool.is_some());
                let name = if m.role == Role::Reasoning {
                    "brain"
                } else if txt.starts_with("Edited") || txt.starts_with("Editing") {
                    "pencil"
                } else if txt.starts_with("Search") {
                    "search"
                } else if txt.starts_with("Open") {
                    "globe"
                } else if txt.starts_with("Wait") {
                    "clock"
                } else if txt.starts_with("Viewed") {
                    "image"
                } else if is_mcp {
                    "mcp-badge"
                } else if txt.starts_with("Used") {
                    "blocks"
                } else {
                    "square-terminal"
                };
                let detail = if m.role == Role::Reasoning {
                    m.text.clone()
                } else {
                    m.detail.clone()
                };
                let compact = self.prefs().compact_tools;
                let tint = if m.failed {
                    c.bad
                } else if m.running {
                    c.subtle
                } else {
                    c.muted
                };
                let icon_tint = tint;
                let hkey = SharedString::from(format!("{}-tool-row-{i}", src.prefix()));
                let hcb = hkey.clone();
                let h = self.motion.hover_progress(&hkey);
                let row_fg = animation::lerp_rgb(icon_tint, c.strong(), h);
                let chev_opacity = if open { 1. } else { h };
                let mut wrap = inner.px(px(1.)).mb(px(14. * z)).child(
                    tile(("tool", id_ix), cx, move |t, _, _| {
                        let set = &mut t.source_chat_mut(src).expanded;
                        if !set.remove(&id) {
                            set.insert(id.clone());
                        }
                    })
                    .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                        t.motion.set_hover(hcb.clone(), *inside);
                        cx.notify();
                    }))
                    .w_full()
                    .h(px(24. * z))
                    .gap(px(8.))
                    .text_color(row_fg)
                    .child(
                        svg()
                            .path(format!("icons/{name}.svg"))
                            .size(px(14.))
                            .flex_shrink_0()
                            .text_color(row_fg),
                    )
                    .child(
                        label(crate::i18n::activity_title(m))
                            .flex_1()
                            .text_size(px(14. * z)),
                    )
                    .child(
                        div()
                            .opacity(chev_opacity)
                            .child(
                                svg()
                                    .path(format!(
                                        "icons/{}.svg",
                                        if open { "chevron-down" } else { "chevron-right" }
                                    ))
                                    .size(px(12.))
                                    .flex_shrink_0()
                                    .text_color(row_fg),
                            ),
                    ),
                );
                if (open == compact) && !detail.is_empty() {
                    let copy = detail.clone();
                    wrap = wrap.child(
                        col()
                            .w_full()
                            .bg(rgb(c.raised))
                            .border_1()
                            .border_color(rgb(c.border))
                            .rounded(px(10.))
                            .mt(px(6.))
                            .py(px(6.))
                            .child(
                                row()
                                    .px(px(8.))
                                    .child(
                                        label(tr("Details"))
                                            .text_size(px(12.))
                                            .text_color(rgb(c.muted)),
                                    )
                                    .child(space())
                                    .child(
                                        tile(("copy-tool", id_ix), cx, move |_, _, cx| {
                                            clipboard(copy.clone(), cx)
                                        })
                                        .child(icon("copy", 13., c.muted)),
                                    ),
                            )
                            .child(
                                div()
                                    .id(("tool-body", id_ix))
                                    .max_h(px(295.))
                                    .overflow_y_scroll()
                                    .px(px(10.))
                                    .py(px(5.))
                                    .font_family(self.prefs().fonts.mono())
                                    .text_size(px(12.5 * z * self.prefs().fonts.scale()))
                                    .line_height(px(18. * z * self.prefs().fonts.scale()))
                                    .child(gpui_base::SelectableText::new(
                                        ("tool-detail", id_ix),
                                        detail.clone(),
                                    ).highlights(if m.role == Role::Reasoning {
                                        self.chat_match_styles(src, &m.id, &detail)
                                    } else {
                                        self.detail_match_styles(src, m, &detail)
                                    })),
                            ),
                    )
                }
                if open == compact
                    && let Some(links) = self.page_results(m, id_ix, c, cx)
                {
                    wrap = wrap.child(links)
                }
                return wrap;
            }
        }
        let meta_text = format_message_meta(m.timestamp, m.tokens);
        let details_id = id.clone();
        if !is_user && !final_answer {
            return inner
                .relative()
                .when(!meta_text.is_empty(), |s| {
                    let details_id = details_id.clone();
                    s.child(
                        tile(("msg-meta", id_ix), cx, move |t, w, cx| {
                            t.show_message_details(src, details_id.clone(), w, cx)
                        })
                        .absolute()
                        .right_0()
                        .bottom(px(-16.))
                        .px(px(5.))
                        .py(px(1.))
                        .rounded_md()
                        .text_size(px(12. * z))
                        .text_color(rgb(c.muted))
                        .hover(move |v| v.bg(rgb(c.raised)).text_color(rgb(c.fg)))
                        .opacity(0.)
                        .group_hover(group, |v| v.opacity(1.))
                        .tooltip_show_delay(Duration::from_millis(200))
                        .tooltip(move |w, cx| {
                            fast_tooltip(tr("Request details"), None, c, c.bg == 0xffffff, w, cx)
                        })
                        .child(meta_text),
                    )
                })
                .mb(px(14. * z));
        }
        let mut actions = row()
            .gap(px(2.))
            .h(px(25.))
            .mt(px(if is_user { 2.2 } else { 4. }))
            .when(!final_answer, |s| {
                s.opacity(0.).group_hover(group.clone(), |s| s.opacity(1.))
            });
        if is_user && !meta_text.is_empty() {
            let details_id = details_id.clone();
            actions = actions.child(
                tile(("msg-meta", id_ix), cx, move |t, w, cx| {
                    t.show_message_details(src, details_id.clone(), w, cx)
                })
                .h(px(22.))
                .px(px(5.))
                .mr(px(2.))
                .rounded_md()
                .text_size(px(12. * z))
                .text_color(rgb(c.muted))
                .hover(move |v| v.bg(rgb(c.raised)).text_color(rgb(c.fg)))
                .tooltip_show_delay(Duration::from_millis(200))
                .tooltip(move |w, cx| {
                    fast_tooltip(tr("Request details"), None, c, c.bg == 0xffffff, w, cx)
                })
                .child(meta_text.clone()),
            );
        }
        let copy = txt.clone();
        actions = actions.child(
            tile(("copy-msg", id_ix), cx, move |_, _, cx| {
                clipboard(copy.clone(), cx)
            })
            .size(px(24.))
            .justify_center()
            .rounded_md()
            .hover(move |s| s.bg(rgb(c.raised)))
            .child(icon("copy", 13., c.muted))
            .tooltip_show_delay(Duration::from_millis(200))
            .tooltip(move |w, cx| {
                fast_tooltip(tr("Copy"), None, c, c.bg == 0xffffff, w, cx)
            }),
        );
        if final_answer {
            if src == ChatSource::Main {
                actions = actions.child(
                    tile(("answer-menu", id_ix), cx, move |t, _, _| {
                        t.target = id.clone();
                        t.popup(Menu::Message);
                    })
                    .size(px(24.))
                    .justify_center()
                    .rounded_md()
                    .hover(move |s| s.bg(rgb(c.raised)))
                    .child(icon("ellipsis", 14., c.muted))
                    .tooltip_show_delay(Duration::from_millis(200))
                    .tooltip(move |w, cx| {
                        fast_tooltip(tr("More actions"), None, c, c.bg == 0xffffff, w, cx)
                    }),
                );
            } else {
                let target = self.session.workers.selected.clone();
                let item_id = (!id.starts_with("worker-result/")).then(|| id.clone());
                actions = actions.child(
                    tile(("worker-add", id_ix), cx, move |t, w, cx| {
                        t.add_worker_response(&target, item_id.as_deref(), w, cx)
                    })
                    .size(px(24.))
                    .justify_center()
                    .rounded_md()
                    .hover(move |s| s.bg(rgb(c.raised)))
                    .child(icon("corner-up-left", 13., c.muted))
                    .tooltip_show_delay(Duration::from_millis(200))
                    .tooltip(move |w, cx| {
                        fast_tooltip(tr("Add to chat"), None, c, c.bg == 0xffffff, w, cx)
                    }),
                );
            }
            actions = actions.when(!meta_text.is_empty(), |s| {
                let details_id = details_id.clone();
                s.child(
                    tile(("msg-meta", id_ix), cx, move |t, w, cx| {
                        t.show_message_details(src, details_id.clone(), w, cx)
                    })
                    .h(px(22.))
                    .ml(px(4.))
                    .px(px(5.))
                    .rounded_md()
                    .text_size(px(12. * z))
                    .text_color(rgb(c.muted))
                    .hover(move |v| v.bg(rgb(c.raised)).text_color(rgb(c.fg)))
                    .opacity(0.)
                    .group_hover(group, |v| v.opacity(1.))
                    .tooltip_show_delay(Duration::from_millis(200))
                    .tooltip(move |w, cx| {
                        fast_tooltip(tr("Request details"), None, c, c.bg == 0xffffff, w, cx)
                    })
                    .child(meta_text),
                )
            });
        } else if src == ChatSource::Main
            && !m.running
            && !chat.info.archived
            && self.session.stored()
            && m.id
                .split_once('/')
                .is_some_and(|(turn, _)| Some(turn) != chat.turn.as_deref())
        {
            let branch = m.id.clone();
            let tip = if is_user {
                tr("Edit in a new branch")
            } else {
                tr("Branch in new chat")
            };
            actions = actions.child(
                tile(("branch-msg", id_ix), cx, move |t, _, _| {
                    t.session.branch(Some(&branch))
                })
                .size(px(24.))
                .rounded_md()
                .justify_center()
                .hover(move |s| s.bg(rgb(c.raised)))
                .child(icon("git-fork", 13., c.muted))
                .tooltip_show_delay(Duration::from_millis(200))
                .tooltip(move |w, cx| {
                    fast_tooltip(tip, None, c, c.bg == 0xffffff, w, cx)
                }),
            )
        }
        if src == ChatSource::Main && is_user && self.session.editable_message(m) && !self.revision.visible() {
            let mid = m.id.clone();
            let rev_turn = m.turn_id().map(str::to_owned);
            actions = actions.child(
                tile(("revise-msg", id_ix), cx, move |t, w, cx| {
                    t.begin_revision(&mid, w, cx)
                })
                .size(px(24.))
                .rounded_md()
                .justify_center()
                .hover(move |s| s.bg(rgb(c.raised)))
                .child(icon("pencil", 13., c.muted))
                .tooltip_show_delay(Duration::from_millis(200))
                .tooltip(move |w, cx| {
                    fast_tooltip(tr("Edit message"), None, c, c.bg == 0xffffff, w, cx)
                }),
            );
            if let Some(turn_id) = rev_turn {
                actions = actions.child(
                    tile(("revert-msg", id_ix), cx, move |t, _, cx| {
                        let active = t.session.active.clone();
                        t.session.revert_turn(active, turn_id.clone());
                        cx.notify();
                    })
                    .size(px(24.))
                    .rounded_md()
                    .justify_center()
                    .hover(move |s| s.bg(rgb(c.raised)))
                    .child(icon("rotate-ccw", 13., c.muted))
                    .tooltip_show_delay(Duration::from_millis(200))
                    .tooltip(move |w, cx| {
                        fast_tooltip(
                            tr("Откатить до этого хода"),
                            None,
                            c,
                            c.bg == 0xffffff,
                            w,
                            cx,
                        )
                    }),
                );
            }
        } else if src == ChatSource::Main && is_user {
            actions = actions.child(
                tile(("reuse-msg", id_ix), cx, move |t, w, cx| {
                    t.insert_text(txt.clone(), w, cx)
                })
                .size(px(24.))
                .rounded_md()
                .justify_center()
                .hover(move |s| s.bg(rgb(c.raised)))
                .child(icon("pencil", 13., c.muted))
                .tooltip_show_delay(Duration::from_millis(200))
                .tooltip(move |w, cx| {
                    fast_tooltip(tr("Reuse in composer"), None, c, c.bg == 0xffffff, w, cx)
                }),
            )
        }
        inner
            .child(actions)
            .mb(px(if is_user { 17.29 } else { 6. }))
    }
}

fn preview_caption(path: &str) -> Option<String> {
    let stem = Path::new(path).file_stem()?.to_str()?;
    if let Some(rest) = stem.strip_prefix("codex-appshot-") {
        // Format: codex-appshot-<slug>-YYYYMMDD-HHMMSS
        let parts: Vec<&str> = rest.split('-').collect();
        let slug = if parts.len() >= 3 {
            parts[..parts.len() - 2].join(" ")
        } else {
            rest.to_owned()
        };
        let nice = crate::session::extensions::humanize_slug(&slug);
        if !nice.is_empty() {
            return Some(nice);
        }
    }
    if stem.starts_with("codex-sketch-") {
        return Some(tr("Рисовать").to_owned());
    }
    None
}

fn file_accent_color(path: &str, light: bool) -> u32 {
    if appshot::cached_is_dir(path) {
        return if light { 0xd97706 } else { 0xf59e0b };
    }
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => if light { 0xdc2626 } else { 0xff4343 },
        "pptx" | "ppt" => if light { 0xc43e1c } else { 0xfb6a22 },
        "html" | "htm" | "xml" | "svg" => if light { 0xea580c } else { 0xfb923c },
        "rs" | "ts" | "tsx" | "js" | "jsx" | "php" | "py" | "go" | "c" | "cpp" | "h" | "hpp"
        | "cs" | "java" | "kt" | "swift" | "css" | "scss" | "sh" | "ps1" => {
            if light { 0x0285ff } else { 0x38bdf8 }
        }
        "json" | "toml" | "yaml" | "yml" | "ini" | "env" => {
            if light { 0xd97706 } else { 0xfbbf24 }
        }
        "docx" | "doc" | "md" | "markdown" | "txt" | "rtf" | "odt" | "log" | "tex" => 0x0285ff,
        "csv" | "xls" | "xlsx" => if light { 0x059669 } else { 0x04b84c },
        "zip" | "7z" | "rar" | "tar" | "gz" => if light { 0xea580c } else { 0xfb923c },
        "mp4" | "mov" | "mkv" | "webm" | "avi" => if light { 0x7c3aed } else { 0xa855f7 },
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => if light { 0x9333ea } else { 0xc084fc },
        _ => if light { 0x52525b } else { 0xa1a1aa },
    }
}

/// Borderless, background-free polychrome language/Office or official Codex vector file icon.
pub(super) fn file_card_icon(path: &str, light: bool, scale: f32) -> AnyElement {
    let dev_px = (26. * scale.max(1.)).round().clamp(26., 96.) as u32;
    let p = Path::new(path);
    if appshot::cached_is_dir(path) {
        return icon("codex-folder", 24., if light { 0xd97706 } else { 0xf59e0b })
            .into_any_element();
    }
    let name_low = p
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let polychrome = if matches!(
        name_low.as_str(),
        ".gitignore" | ".gitattributes" | ".gitmodules" | ".gitconfig"
    ) {
        Some(crate::assets::FileIconKind::Git)
    } else if name_low == ".env" || name_low.starts_with(".env.") {
        Some(crate::assets::FileIconKind::Config)
    } else {
        match ext.as_str() {
            "pdf" => Some(crate::assets::FileIconKind::Pdf),
            "pptx" | "ppt" => Some(crate::assets::FileIconKind::Pptx),
            "docx" | "doc" => Some(crate::assets::FileIconKind::Docx),
            "xlsx" | "xls" => Some(crate::assets::FileIconKind::Xlsx),
            "py" | "pyw" | "ipynb" => Some(crate::assets::FileIconKind::Python),
            "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => Some(crate::assets::FileIconKind::Cpp),
            "c" | "h" => Some(crate::assets::FileIconKind::C),
            "rs" => Some(crate::assets::FileIconKind::Rust),
            "js" | "mjs" | "cjs" => Some(crate::assets::FileIconKind::Js),
            "ts" | "mts" | "cts" => Some(crate::assets::FileIconKind::Ts),
            "jsx" | "tsx" => Some(crate::assets::FileIconKind::React),
            "html" | "htm" => Some(crate::assets::FileIconKind::Html),
            "css" | "scss" | "sass" | "less" => Some(crate::assets::FileIconKind::Css),
            "php" => Some(crate::assets::FileIconKind::Php),
            "json" | "jsonl" => Some(crate::assets::FileIconKind::Json),
            "md" | "markdown" | "mdx" => Some(crate::assets::FileIconKind::Markdown),
            "sh" | "bash" | "zsh" | "fish" => Some(crate::assets::FileIconKind::Shell),
            "ps1" | "psm1" | "psd1" | "bat" | "cmd" => Some(crate::assets::FileIconKind::PowerShell),
            "yaml" | "yml" => Some(crate::assets::FileIconKind::Yaml),
            "toml" | "ini" | "cfg" | "conf" | "env" => Some(crate::assets::FileIconKind::Config),
            "xml" | "plist" | "xaml" => Some(crate::assets::FileIconKind::Xml),
            "gitignore" | "gitattributes" | "gitmodules" => Some(crate::assets::FileIconKind::Git),
            "lock" => Some(crate::assets::FileIconKind::Lock),
            "go" => Some(crate::assets::FileIconKind::Go),
            "java" => Some(crate::assets::FileIconKind::Java),
            "kt" | "kts" => Some(crate::assets::FileIconKind::Kotlin),
            "cs" => Some(crate::assets::FileIconKind::CSharp),
            "rb" => Some(crate::assets::FileIconKind::Ruby),
            "swift" => Some(crate::assets::FileIconKind::Swift),
            "sql" | "sqlite" | "db" => Some(crate::assets::FileIconKind::Sql),
            "vue" => Some(crate::assets::FileIconKind::Vue),
            "svelte" => Some(crate::assets::FileIconKind::Svelte),
            "svg" => Some(crate::assets::FileIconKind::Svg),
            "csv" | "tsv" => Some(crate::assets::FileIconKind::Csv),
            "mp4" | "mkv" | "mov" | "webm" | "avi" => Some(crate::assets::FileIconKind::Video),
            "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "bz2" => {
                Some(crate::assets::FileIconKind::Archive)
            }
            "exe" | "dll" | "msi" | "sys" => Some(crate::assets::FileIconKind::Exe),
            "txt" | "log" | "rtf" | "odt" | "tex" => Some(crate::assets::FileIconKind::Text),
            _ => None,
        }
    };
    if let Some(kind) = polychrome {
        return gpui::img(crate::assets::file_icon_image(kind, dev_px))
            .size(px(26.))
            .object_fit(ObjectFit::Contain)
            .into_any_element();
    }
    let accent = file_accent_color(path, light);
    let sym = match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => "codex-file-image",
        "mp3" | "wav" | "ogg" | "flac" | "m4a" => "codex-file-audio",
        _ => "codex-file-generic",
    };
    icon(sym, 24., accent).into_any_element()
}

fn file_ext_pill(path: &str, hover_a: f32, light: bool, c: Colors) -> Option<Div> {
    if appshot::cached_is_dir(path) {
        return None;
    }
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty() && e.len() <= 6)?;
    let vis = (1. - hover_a).clamp(0., 1.);
    if vis <= 0.02 {
        return None;
    }
    Some(
        div()
            .absolute()
            .top(px(5.))
            .right(px(5.))
            .px(px(4.5))
            .py(px(1.))
            .rounded(px(4.))
            .opacity(vis)
            .bg(rgba(if light { 0xffffffa8 } else { 0x161618a8 }))
            .text_size(px(9.5))
            .line_height(px(12.))
            .font_weight(FontWeight::NORMAL)
            .text_color(rgb(c.subtle))
            .child(format!(".{}", ext.to_ascii_lowercase())),
    )
}

impl Desktop {
    fn composer(&self, width: f32, w: &Win, cx: &mut Cx) -> Div {
        let c = self.colors();
        let light = self.prefs().light;
        let z = self.prefs().zoom;
        let scale = self.last_scale;
        let chat = self.chat();
        let anchor = self.composer_bounds.clone();
        let file_drag_active = self
            .file_drag_at
            .is_some_and(|at| at.elapsed() < Duration::from_millis(450));
        let mut compose = col()
            .w(px(width))
            .flex_shrink_0()
            .min_h(px(98.))
            .bg(rgb(c.compose))
            .border_1()
            .border_color(rgb(composer_border(
                light,
                self.editor.focus_handle(cx).is_focused(w),
            )))
            .rounded(px(20.))
            .pt(px(11.))
            .pb(px(6.))
            .px(px(8.))
            .occlude()
            .on_drag_move::<ExternalPaths>(cx.listener(|this, _, _, cx| {
                this.file_drag_at = Some(std::time::Instant::now());
                cx.notify();
            }))
            .on_drop(cx.listener(|this, files: &ExternalPaths, w, cx| {
                cx.stop_propagation();
                this.file_drag_at = None;
                this.handle_dropped_paths(files.paths(), w, cx);
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .when(light, |s| s.shadow_sm());

        // 1:1 Official Codex fade-card attachment strip (Appshot, images, sketches, & universal file previews)
        if !chat.draft.files.is_empty() {
            let fade_bg = c.compose;
            let page_bg = if light { 0xffffff } else { 0x161618 };
            let mono_font = self.prefs().fonts.mono();
            let mut files = row()
                .id("draft-files")
                .w_full()
                .justify_start()
                .items_end()
                .gap(px(14.))
                .overflow_x_scroll()
                .track_scroll(&self.draft_files_scroll)
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .flex_shrink_0()
                .pl(px(10.))
                .pr(px(8.))
                .pt(px(6.))
                .pb(px(12.));
            for (i, raw_path) in chat.draft.files.iter().enumerate() {
                let path = raw_path.clone();
                let menu_path = raw_path.clone();
                let remove = raw_path.clone();
                let hkey = SharedString::from(format!("att-card-{i}"));
                let hcb = hkey.clone();
                let hover_a = self.motion.hover_progress(&hkey);
                let remove_btn = tile(("drop-attachment", i), cx, move |t, _, _| {
                    t.attached_appshots.remove(&remove);
                    t.session
                        .chat_mut()
                        .draft
                        .files
                        .retain(|item| item != &remove);
                })
                .absolute()
                .top(px(5.))
                .right(px(5.))
                .size(px(18.))
                .justify_center()
                .rounded_full()
                .opacity(hover_a)
                .bg(rgba(0x18181bd8))
                .border_1()
                .border_color(rgba(0xffffff28))
                .hover(|s| s.bg(rgba(0x000000f0)))
                .child(icon("x", 10.5, 0xffffff));

                if let Some((app_name, app_icon)) = self.attached_appshots.get(raw_path) {
                    // Official Codex Appshot card (`function w` in webview.asar):
                    // 192x100 progressively blurred screenshot fading softly to c.compose + 28px centered app icon
                    let blurred_app = match appshot::lookup_file_preview(raw_path) {
                        appshot::PreviewLookup::Ready(appshot::FilePreview::Image(img_data)) => {
                            Some(img_data)
                        }
                        appshot::PreviewLookup::NeedFetch => {
                            let p = raw_path.clone();
                            let weak = cx.weak_entity();
                            cx.spawn(async move |_, cx| {
                                let p_work = p.clone();
                                let computed = cx
                                    .background_executor()
                                    .spawn(async move {
                                        appshot::compute_file_preview_blocking(&p_work, 384)
                                    })
                                    .await;
                                appshot::store_file_preview(&p, computed);
                                let _ = weak.update(cx, |_, cx| cx.notify());
                            })
                            .detach();
                            None
                        }
                        _ => None,
                    };
                    let app_img: AnyElement = if let Some(b) = blurred_app {
                        img(b)
                            .size_full()
                            .rounded_t(px(8.))
                            .object_fit(ObjectFit::Cover)
                            .into_any_element()
                    } else {
                        img(PathBuf::from(raw_path))
                            .size_full()
                            .rounded_t(px(8.))
                            .object_fit(ObjectFit::Cover)
                            .into_any_element()
                    };
                    let floating_icon = if let Some(rendered) = app_icon.clone() {
                        gpui::img(rendered)
                            .size(px(28.))
                            .object_fit(ObjectFit::Contain)
                            .into_any_element()
                    } else {
                        row()
                            .size(px(26.))
                            .rounded(px(6.))
                            .bg(rgb(c.raised))
                            .justify_center()
                            .child(icon("monitor", 16., c.fg))
                            .into_any_element()
                    };
                    let card = tile(("attachment", i), cx, move |t, w, cx| {
                        t.show_gallery(vec![picture::Picture::Local(path.clone())], 0, w, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |t, e: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            t.click_xy = (e.position.x.into(), e.position.y.into());
                            t.target = menu_path.clone();
                            t.popup(Menu::Attachment);
                            cx.notify();
                        }),
                    )
                    .flex_col()
                    .items_center()
                    .flex_shrink_0()
                    .w(px(192.))
                    .relative()
                    .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                        t.motion.set_hover(hcb.clone(), *inside);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .relative()
                            .w(px(192.))
                            .h(px(110.))
                            .child(
                                div()
                                    .w(px(192.))
                                    .h(px(100.))
                                    .rounded_t(px(8.))
                                    .overflow_hidden()
                                    .bg(rgb(fade_bg))
                                    .child(app_img)
                                    .child(fade_backdrop_overlay(fade_bg)),
                            )
                            .child(
                                row()
                                    .absolute()
                                    .bottom_0()
                                    .left_0()
                                    .right_0()
                                    .justify_center()
                                    .child(floating_icon),
                            ),
                    )
                    .child(
                        label(app_name.clone())
                            .mt(px(5.))
                            .w_full()
                            .text_center()
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(c.fg)),
                    )
                    .child(remove_btn);
                    files = files.child(card);
                } else if media::can_preview(raw_path) {
                    let is_sketch = Path::new(raw_path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| s.starts_with("codex-sketch-"));
                    let caption = preview_caption(raw_path).unwrap_or_else(|| file_name(raw_path));
                    let blurred_img = match appshot::lookup_file_preview(raw_path) {
                        appshot::PreviewLookup::Ready(appshot::FilePreview::Image(img_data)) => {
                            Some(img_data)
                        }
                        appshot::PreviewLookup::NeedFetch => {
                            let p = raw_path.clone();
                            let weak = cx.weak_entity();
                            cx.spawn(async move |_, cx| {
                                let p_work = p.clone();
                                let computed = cx
                                    .background_executor()
                                    .spawn(async move {
                                        appshot::compute_file_preview_blocking(&p_work, 384)
                                    })
                                    .await;
                                appshot::store_file_preview(&p, computed);
                                let _ = weak.update(cx, |_, cx| cx.notify());
                            })
                            .detach();
                            None
                        }
                        _ => None,
                    };
                    let media_el: AnyElement = if let Some(b) = blurred_img {
                        img(b)
                            .size_full()
                            .rounded_t(px(8.))
                            .object_fit(ObjectFit::Cover)
                            .into_any_element()
                    } else {
                        img(PathBuf::from(raw_path))
                            .size_full()
                            .rounded_t(px(8.))
                            .object_fit(ObjectFit::Cover)
                            .into_any_element()
                    };
                    let badge_el: AnyElement = if is_sketch {
                        icon("sketch-squiggle", 24., 0x14b885).into_any_element()
                    } else {
                        icon("codex-file-image", 24., if light { 0xdb2777 } else { 0xf472b6 })
                            .into_any_element()
                    };
                    let ext_pill = (!is_sketch)
                        .then(|| file_ext_pill(raw_path, hover_a, light, c))
                        .flatten();
                    let card = tile(("attachment", i), cx, move |t, w, cx| {
                        t.show_gallery(vec![picture::Picture::Local(path.clone())], 0, w, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |t, e: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            t.click_xy = (e.position.x.into(), e.position.y.into());
                            t.target = menu_path.clone();
                            t.popup(Menu::Attachment);
                            cx.notify();
                        }),
                    )
                    .flex_col()
                    .items_center()
                    .flex_shrink_0()
                    .w(px(164.))
                    .relative()
                    .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                        t.motion.set_hover(hcb.clone(), *inside);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .relative()
                            .w(px(164.))
                            .h(px(110.))
                            .child(
                                div()
                                    .w(px(164.))
                                    .h(px(100.))
                                    .rounded_t(px(8.))
                                    .overflow_hidden()
                                    .bg(rgb(fade_bg))
                                    .child(media_el)
                                    .child(fade_backdrop_overlay(fade_bg)),
                            )
                            .child(
                                row()
                                    .absolute()
                                    .bottom_0()
                                    .left_0()
                                    .right_0()
                                    .justify_center()
                                    .child(badge_el),
                            ),
                    )
                    .child(
                        label(caption)
                            .mt(px(5.))
                            .w_full()
                            .text_center()
                            .text_size(px(12.5))
                            .line_height(px(17.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(c.fg)),
                    )
                    .children(ext_pill)
                    .child(remove_btn);
                    files = files.child(card);
                } else {
                    // Universal async file preview card (zero UI blocking):
                    // 1) Real PDF Page 1 render (WinRT PdfDocument) / Windows Shell thumbnail
                    // 2) Real OOXML cover thumbnail / Slide 1 photo / paragraph-grouped Slide 1 text (.pptx/.docx/.xlsx)
                    // 3) Real miniature syntax-tinted code/markdown page (.php/.cpp/.rs/.py/.md/.json/etc.)
                    // 4) Clean mini-document wireframe while loading or for opaque binaries
                    let fg_hex = file_accent_color(raw_path, light);
                    let ext_low = Path::new(raw_path)
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    let preview = match appshot::lookup_file_preview(raw_path) {
                        appshot::PreviewLookup::Ready(prev) => prev,
                        appshot::PreviewLookup::NeedFetch => {
                            let p = raw_path.clone();
                            let weak = cx.weak_entity();
                            cx.spawn(async move |_, cx| {
                                let p_work = p.clone();
                                let computed = cx
                                    .background_executor()
                                    .spawn(async move {
                                        appshot::compute_file_preview_blocking(&p_work, 320)
                                    })
                                    .await;
                                appshot::store_file_preview(&p, computed);
                                let _ = weak.update(cx, |_, cx| cx.notify());
                            })
                            .detach();
                            appshot::FilePreview::Pending
                        }
                    };
                    let preview_body: AnyElement = match preview {
                        appshot::FilePreview::Image(thumb) => img(thumb)
                            .size_full()
                            .rounded_t(px(8.))
                            .object_fit(ObjectFit::Cover)
                            .into_any_element(),
                        appshot::FilePreview::Slide { title, lines } => {
                            let mut slide = col()
                                .size_full()
                                .items_start()
                                .text_left()
                                .rounded_t(px(8.))
                                .px(px(10.))
                                .pt(px(10.))
                                .pb(px(6.))
                                .gap(px(3.5))
                                .overflow_hidden()
                                .bg(rgb(page_bg))
                                .child(
                                    div()
                                        .w(px(24.))
                                        .h(px(2.5))
                                        .rounded_full()
                                        .bg(rgb(fg_hex)),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_left()
                                        .text_size(px(8.5))
                                        .line_height(px(11.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(c.fg))
                                        .child(title),
                                );
                            for ln in lines.into_iter().take(6) {
                                slide = slide.child(
                                    div()
                                        .w_full()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_left()
                                        .text_size(px(7.))
                                        .line_height(px(9.2))
                                        .text_color(rgb(c.subtle))
                                        .child(ln),
                                );
                            }
                            slide.into_any_element()
                        }
                        appshot::FilePreview::Code(lines) => {
                            let mut page = col()
                                .size_full()
                                .items_start()
                                .text_left()
                                .rounded_t(px(8.))
                                .px(px(10.))
                                .pt(px(8.))
                                .pb(px(6.))
                                .gap(px(0.5))
                                .overflow_hidden()
                                .bg(rgb(page_bg));
                            for ln in lines {
                                let (col_hex, weight) = syntax_line_color(&ln, &ext_low, light);
                                page = page.child(
                                    div()
                                        .w_full()
                                        .whitespace_nowrap()
                                        .text_left()
                                        .font_family(mono_font.clone())
                                        .text_size(px(6.5))
                                        .line_height(px(9.2))
                                        .font_weight(weight)
                                        .text_color(rgb(col_hex))
                                        .child(ln),
                                );
                            }
                            page.into_any_element()
                        }
                        appshot::FilePreview::Pending => {
                            let line_col = rgba(if light { 0x00000014 } else { 0xffffff16 });
                            let accent_col = rgba((fg_hex << 8) | 0x55);
                            col()
                                .size_full()
                                .items_start()
                                .rounded_t(px(8.))
                                .p(px(10.))
                                .gap(px(5.))
                                .bg(rgb(page_bg))
                                .child(div().w(px(52.)).h(px(4.5)).rounded_full().bg(accent_col))
                                .child(div().w_full().h(px(3.5)).rounded_full().bg(line_col))
                                .child(div().w(px(114.)).h(px(3.5)).rounded_full().bg(line_col))
                                .child(div().w(px(90.)).h(px(3.5)).rounded_full().bg(line_col))
                                .child(div().w(px(120.)).h(px(3.5)).rounded_full().bg(line_col))
                                .into_any_element()
                        }
                        appshot::FilePreview::Empty | appshot::FilePreview::None => col()
                            .size_full()
                            .items_center()
                            .justify_center()
                            .rounded_t(px(8.))
                            .p(px(10.))
                            .bg(rgb(page_bg))
                            .child(
                                label(tr("Пустой файл"))
                                    .text_size(px(10.))
                                    .text_color(rgb(c.dim)),
                            )
                            .into_any_element(),
                    };
                    let floating_badge = file_card_icon(raw_path, light, scale);
                    let is_pasted_text = crate::model::is_pasted_text_path(raw_path);
                    let ext_pill = (!is_pasted_text)
                        .then(|| file_ext_pill(raw_path, hover_a, light, c))
                        .flatten();
                    let card_caption = if is_pasted_text {
                        tr("Вставленный текст").to_owned()
                    } else {
                        file_name(raw_path)
                    };
                    let pasted_meta = is_pasted_text
                        .then(|| {
                            media::pasted_text_stats(raw_path)
                                .map(|(lines, bytes)| media::format_pasted_stats(lines, bytes))
                        })
                        .flatten();
                    let card = tile(("attachment", i), cx, move |t, w, cx| {
                        t.preview_attachment(&path, w, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |t, e: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            t.click_xy = (e.position.x.into(), e.position.y.into());
                            t.target = menu_path.clone();
                            t.popup(Menu::Attachment);
                            cx.notify();
                        }),
                    )
                    .flex_col()
                    .items_center()
                    .flex_shrink_0()
                    .w(px(164.))
                    .relative()
                    .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                        t.motion.set_hover(hcb.clone(), *inside);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .relative()
                            .w(px(164.))
                            .h(px(110.))
                            .child(
                                div()
                                    .w(px(164.))
                                    .h(px(100.))
                                    .rounded_t(px(8.))
                                    .overflow_hidden()
                                    .bg(rgb(fade_bg))
                                    .child(preview_body)
                                    .child(fade_backdrop_overlay(fade_bg)),
                            )
                            .child(
                                row()
                                    .absolute()
                                    .bottom_0()
                                    .left_0()
                                    .right_0()
                                    .justify_center()
                                    .child(floating_badge),
                            ),
                    )
                    .child(
                        label(card_caption)
                            .mt(px(5.))
                            .w_full()
                            .text_center()
                            .text_size(px(12.5))
                            .line_height(px(17.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(c.fg)),
                    )
                    .when_some(pasted_meta, |s, meta| {
                        s.child(
                            label(meta)
                                .w_full()
                                .text_center()
                                .text_size(px(11.))
                                .line_height(px(14.))
                                .text_color(rgb(c.muted)),
                        )
                    })
                    .children(ext_pill)
                    .child(remove_btn);
                    files = files.child(card);
                }
            }
            compose = compose.child(files)
        }

        // Inline mention tokens integrated directly with the composer input line (top-aligned, 0px vertical shift)
        let textarea_slot = div()
            .relative()
            .flex_1()
            .min_w(px(140.))
            .child(
                self.with_file_paste(Textarea::new(&self.editor).xsmall(), cx)
                    .appearance(false)
                    .bordered(false)
                    .aria_label(tr(if self.session.is_new() && !chat.busy() {
                        "Поручите что угодно"
                    } else {
                        "Работайте с Codex"
                    }))
                    .text_size(px(14. * z))
                    .line_height(px(21.5 * z))
                    .pl(px(0.3))
                    .pr(px(1.7))
                    .pt(px(0.8))
                    .pb(px(3.2)),
            )
            .children(self.prediction_view(width, c, cx));

        if chat.draft.skills.is_empty() {
            compose = compose.child(
                div()
                    .relative()
                    .w_full()
                    .min_h(px(48.))
                    .flex_shrink_0()
                    .child(textarea_slot),
            );
        } else {
            let token_hover = rgba(if light { 0x0000000c } else { 0xffffff12 });
            let token_h = (22.5 * z).round();
            let mut input_line = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_start()
                .w_full()
                .min_h(px(48.))
                .gap_x(px(6.))
                .gap_y(px(2.))
                .px(px(4.))
                .flex_shrink_0();
            for (i, (name, path)) in chat.draft.skills.iter().enumerate() {
                let token_el = if path.starts_with("agent://") {
                    tile(("skill", i), cx, move |t, _, _| {
                        t.session.chat_mut().draft.skills.remove(i);
                    })
                    .flex_shrink_0()
                    .h(px(token_h))
                    .px(px(3.))
                    .rounded(px(6.))
                    .hover(move |s| s.bg(token_hover))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(14. * z))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(c.fg))
                            .child(format!("@{name}")),
                    )
                } else if path.starts_with("plugin://")
                    || path.starts_with("app://")
                    || path.starts_with("mcp://")
                {
                    let plug_meta = self
                        .session
                        .plugins
                        .iter()
                        .chain(&self.session.catalog.apps)
                        .find(|p| p.path == *path || p.name.eq_ignore_ascii_case(name));
                    let icon_path = plug_meta.and_then(|p| p.icon_path.as_deref());
                    let brand = plug_meta.and_then(|p| p.brand_color);
                    let display = integrations::localized_plugin_name(name);
                    let txt_color = integrations::plugin_mention_color(name, brand, light);
                    let leading = if path.starts_with("mcp://") {
                        row()
                            .size(px(17.))
                            .justify_center()
                            .flex_shrink_0()
                            .child(icon("mcp-badge", 16., 0xe08b26))
                            .into_any_element()
                    } else {
                        integrations::plugin_icon_element(
                            name, icon_path, brand, 17., scale, c.subtle,
                        )
                    };
                    tile(("skill", i), cx, move |t, _, _| {
                        t.session.chat_mut().draft.skills.remove(i);
                    })
                    .flex_shrink_0()
                    .h(px(token_h))
                    .px(px(3.))
                    .gap(px(5.))
                    .rounded(px(6.))
                    .hover(move |s| s.bg(token_hover))
                    .child(leading)
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(14. * z))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(txt_color))
                            .child(display),
                    )
                } else if path.starts_with("thread://") {
                    let thr_color = if light { 0x0285ff } else { 0x339cff };
                    tile(("skill", i), cx, move |t, _, _| {
                        t.session.chat_mut().draft.skills.remove(i);
                    })
                    .flex_shrink_0()
                    .h(px(token_h))
                    .max_w(px(260.))
                    .px(px(3.))
                    .gap(px(5.))
                    .rounded(px(6.))
                    .hover(move |s| s.bg(token_hover))
                    .child(icon("message-circle", 15., thr_color))
                    .child(
                        label(name.clone())
                            .text_size(px(14. * z))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(thr_color)),
                    )
                } else {
                    let skill_color = if light { 0x0285ff } else { 0x339cff };
                    let nice = self
                        .session
                        .extensions
                        .skills
                        .iter()
                        .find(|sk| sk.path == *path && !sk.title.is_empty())
                        .map(|sk| sk.title.clone())
                        .unwrap_or_else(|| crate::session::extensions::humanize_slug(name));
                    tile(("skill", i), cx, move |t, _, _| {
                        t.session.chat_mut().draft.skills.remove(i);
                    })
                    .flex_shrink_0()
                    .h(px(token_h))
                    .px(px(3.))
                    .gap(px(5.))
                    .rounded(px(6.))
                    .hover(move |s| s.bg(token_hover))
                    .child(icon("skill-cube", 15., skill_color))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(14. * z))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(skill_color))
                            .child(nice),
                    )
                };
                input_line = input_line.child(token_el);
            }
            input_line = input_line.child(textarea_slot);
            compose = compose.child(input_line);
        }
        if self.dictation.active() {
            return compose.child(self.voice_controls(width, cx));
        }
        let shield = super::menus::access_icon(&chat.access);
        let shield_color = match chat.access {
            Access::Full => {
                if self.prefs().light {
                    0xd65a07
                } else {
                    0xe45324
                }
            }
            _ => c.subtle,
        };
        let model = self
            .session
            .model()
            .filter(|m| m.id == chat.info.model)
            .map(|m| m.label.clone())
            .unwrap_or_else(|| display_model(&chat.info.model));
        let effort = effort_label(&chat.info.effort);
        let (model, effort) = self
            .session
            .profile()
            .locked_model()
            .map_or((model, effort), |(model, effort)| {
                (display_model(model), effort_label(effort))
            });
        let active = !chat.draft.empty();
        let stop = chat.busy() && (!active || chat.sending.is_some());
        let follow = chat.turn.is_some() && active && !stop;
        let queue = self.prefs().queue_default && chat.temporary.is_none();
        let add_fill = if self.prefs().light {
            c.hover
        } else {
            0x474647
        };
        let add_bounds = self.composer_add_bounds.clone();
        let access_bounds = self.composer_access_bounds.clone();
        let mut controls = row().w_full().h(px(28.)).flex_shrink_0().gap(px(2.));
        controls = controls
            .child(
                row()
                    .id("add")
                    .cursor_pointer()
                    .relative()
                    .on_click(cx.listener(|t, e: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        t.click_xy = (e.position().x.into(), e.position().y.into());
                        let opening = t.menu != Some(Menu::Add);
                        if opening && !t.session.client.is_fixture() {
                            let icon_px = (16. * t.last_scale.max(1.)).round().clamp(16., 48.) as u32;
                            t.appshot = appshot::detect_target(icon_px);
                        }
                        t.popup(Menu::Add);
                        if opening && !t.session.client.is_fixture() {
                            if t.session.plugins.is_empty()
                                || t.session.skills.is_empty()
                                || t.session.extensions.agents.is_empty()
                            {
                                t.session.merge_local_extensions();
                            }
                            if t.session.ready {
                                if t.session.extensions.skills.is_empty()
                                    && !t.session.catalog.loading_skills
                                {
                                    t.session.skills();
                                }
                                if t.session.plugins.is_empty()
                                    && !t.session.catalog.loading_plugins
                                {
                                    t.session.plugins();
                                }
                                if t.session.extensions.servers.is_empty()
                                    && !t.session.extensions.reading
                                {
                                    t.session.server_status();
                                }
                            }
                        }
                        cx.notify();
                    }))
                    .size(px(26.))
                    .flex_shrink_0()
                    .justify_center()
                    .rounded_full()
                    .aria_label(tr("Добавить файлы и инструменты"))
                    .aria_expanded(self.menu == Some(Menu::Add))
                    .when(self.menu == Some(Menu::Add), |s| s.bg(rgb(add_fill)))
                    .hover(move |s| s.bg(rgb(add_fill)))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, _, _| add_bounds.set(Some(bounds)),
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    )
                    .child(icon("composer-add", 16., c.fg))
                    .tooltip_show_delay(Duration::from_millis(200))
                    .tooltip(move |w, cx| {
                        fast_tooltip(
                            tr("Добавить файлы и инструменты"),
                            None,
                            c,
                            c.bg == 0xffffff,
                            w,
                            cx,
                        )
                    }),
            )
            .child(
                row()
                    .id("access")
                    .cursor_pointer()
                    .relative()
                    .on_click(cx.listener(|t, e: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        t.click_xy = (e.position().x.into(), e.position().y.into());
                        t.popup(Menu::ComposerAccess);
                        cx.notify();
                    }))
                    .rounded_full()
                    .px(px(7.2))
                    .h(px(28.))
                    .gap(px(6.))
                    .flex_shrink_0()
                    .aria_expanded(self.menu == Some(Menu::ComposerAccess))
                    .when(self.menu == Some(Menu::ComposerAccess), |s| {
                        s.bg(rgb(add_fill))
                    })
                    .hover(move |s| s.bg(rgb(add_fill)))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, _, _| access_bounds.set(Some(bounds)),
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    )
                    .child(icon(shield, 14.8, shield_color))
                    .when(width > 595., |s| {
                        s.child(
                            label(chat.access.title())
                                .text_size(px(13. * z))
                                .text_color(rgb(shield_color)),
                        )
                        .child(icon("chevron-down", 11., c.muted))
                    })
                    .tooltip_show_delay(Duration::from_millis(200))
                    .tooltip(move |w, cx| {
                        fast_tooltip(tr("Разрешения"), None, c, c.bg == 0xffffff, w, cx)
                    }),
            );
        let goal_active = chat.goal_mode || chat.goal.is_some();
        let plan_active = chat.planning == Some(true);
        if goal_active || plan_active {
            controls = controls.child(
                div()
                    .w(px(1.))
                    .h(px(14.))
                    .mx(px(4.))
                    .flex_shrink_0()
                    .bg(rgba(if light { 0x0000001a } else { 0xffffff1c })),
            );
        }
        let tip_bg = if light { 0xffffff } else { 0x1f1f21 };
        let tip_bd = rgba(if light { 0x00000018 } else { 0xffffff1c });
        if goal_active {
            let gkey = SharedString::from("composer-goal-pill");
            let gcb = gkey.clone();
            let g_hov = self.motion.hover_progress(&gkey);
            let g_bg = animation::fade_rgba(rgb(add_fill), g_hov);
            let g_bounds = self.composer_goal_bounds.clone();
            let g_tip = (g_hov > 0.08)
                .then(|| self.composer_goal_bounds.get())
                .flatten()
                .map(|b| {
                    deferred(
                        anchored()
                            .anchor(Anchor::BottomCenter)
                            .position(point(b.center().x, b.top() - px(6.)))
                            .snap_to_window_with_margin(px(8.))
                            .child(
                                div()
                                    .opacity(g_hov)
                                    .rounded_full()
                                    .bg(rgb(tip_bg))
                                    .border_1()
                                    .border_color(tip_bd)
                                    .px(px(10.))
                                    .py(px(4.))
                                    .shadow_md()
                                    .whitespace_nowrap()
                                    .text_size(px(12.))
                                    .text_color(rgb(c.fg))
                                    .child(tr("Четкая цель")),
                            ),
                    )
                });
            controls = controls.child(
                tile("exit-goal", cx, |t, w, cx| t.toggle_goal_mode(w, cx))
                    .relative()
                    .h(px(26.))
                    .px(px(8.))
                    .rounded_full()
                    .gap(px(5.))
                    .flex_shrink_0()
                    .bg(g_bg)
                    .text_color(rgb(c.muted))
                    .text_size(px(13. * z))
                    .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                        t.motion.set_hover(gcb.clone(), *inside);
                        cx.notify();
                    }))
                    .child(
                        canvas(|_, _, _| (), move |bounds, _, _, _| g_bounds.set(Some(bounds)))
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                    )
                    .child(icon(
                        if g_hov > 0.15 {
                            "circle-x-filled"
                        } else {
                            "goal-target"
                        },
                        15.,
                        if g_hov > 0.15 { c.subtle } else { c.muted },
                    ))
                    .child(tr("Цель"))
                    .children(g_tip),
            );
        }
        if plan_active {
            let pkey = SharedString::from("composer-plan-pill");
            let pcb = pkey.clone();
            let p_hov = self.motion.hover_progress(&pkey);
            let p_bg = animation::fade_rgba(rgb(add_fill), p_hov);
            let p_bounds = self.composer_plan_bounds.clone();
            let p_tip = (p_hov > 0.08)
                .then(|| self.composer_plan_bounds.get())
                .flatten()
                .map(|b| {
                    deferred(
                        anchored()
                            .anchor(Anchor::BottomCenter)
                            .position(point(b.center().x, b.top() - px(6.)))
                            .snap_to_window_with_margin(px(8.))
                            .child(
                                div()
                                    .opacity(p_hov)
                                    .rounded_full()
                                    .bg(rgb(tip_bg))
                                    .border_1()
                                    .border_color(tip_bd)
                                    .px(px(10.))
                                    .py(px(4.))
                                    .shadow_md()
                                    .whitespace_nowrap()
                                    .text_size(px(12.))
                                    .text_color(rgb(c.fg))
                                    .child(tr("Выключить режим «План»")),
                            ),
                    )
                });
            controls = controls.child(
                tile("exit-planning", cx, |t, w, cx| t.toggle_planning(w, cx))
                    .relative()
                    .h(px(26.))
                    .px(px(8.))
                    .rounded_full()
                    .gap(px(5.))
                    .flex_shrink_0()
                    .bg(p_bg)
                    .text_color(rgb(c.muted))
                    .text_size(px(13. * z))
                    .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                        t.motion.set_hover(pcb.clone(), *inside);
                        cx.notify();
                    }))
                    .child(
                        canvas(|_, _, _| (), move |bounds, _, _, _| p_bounds.set(Some(bounds)))
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                    )
                    .child(icon(
                        if p_hov > 0.15 {
                            "circle-x-filled"
                        } else {
                            "plan-lightbulb"
                        },
                        15.,
                        if p_hov > 0.15 { c.subtle } else { c.muted },
                    ))
                    .child(tr("План"))
                    .children(p_tip),
            );
        }
        controls = controls
            .child(self.profile_button(width, cx))
            .child(space());
        if self.session.tier().is_some_and(|tier| tier.id != "default") {
            let tip = format!("{} · {}", tr("Скорость"), self.session.speed_label());
            controls = controls.child(
                button("tier", "zap", tip, c, cx, |t, _, _| t.popup(Menu::Speed)).size(px(23.)),
            )
        }
        if self.prefs().show_context {
            controls = controls.child(self.hud_indicator(cx));
        }
        controls = controls
            .child(self.reasoning_button(&model, effort, z, w, cx))
            .when(!follow, |s| {
                s.child(
                    button(
                        "dictate",
                        "composer-mic",
                        self.hint(tr("Dictate  Ctrl+Shift+D")),
                        c,
                        cx,
                        Self::dictate,
                    )
                    .rounded_full()
                    .text_color(rgb(c.fg)),
                )
            })
            .when(follow && chat.temporary.is_none(), |s| {
                let help = if queue {
                    format!("{}  {}", tr("Steer now"), self.queue_shortcut())
                } else {
                    format!("{}  {}", tr("Queue follow-up"), self.queue_shortcut())
                };
                s.child(
                    tile("alternate-send", cx, |t, w, cx| t.alternate_send(w, cx))
                        .size(px(28.))
                        .justify_center()
                        .flex_shrink_0()
                        .rounded_full()
                        .hover(move |s| s.bg(rgb(c.selected)))
                        .child(icon(if queue { "arrow-up" } else { "clock" }, 15., c.fg))
                        .tooltip_show_delay(Duration::from_millis(200))
                        .tooltip(move |w, cx| {
                            fast_tooltip(help.clone(), None, c, c.bg == 0xffffff, w, cx)
                        }),
                )
            })
            .child(
                tile("submit", cx, move |t, w, cx| {
                    if stop {
                        t.session.stop(t.session.active.clone())
                    } else {
                        t.send(w, cx)
                    }
                })
                .size(px(28.))
                .ml(px(4.))
                .rounded_full()
                .flex_shrink_0()
                .justify_center()
                .bg(rgb(if self.prefs().light {
                    if active || stop { c.strong() } else { c.subtle }
                } else if active || stop {
                    c.fg
                } else {
                    0x8a8a8a
                }))
                .hover(|s| s.opacity(0.85))
                .when(stop, |s| {
                    s.child(div().size(px(9.)).rounded(px(1.3)).bg(rgb(c.raised)))
                })
                .when(!stop, |s| {
                    s.child(icon(
                        if follow && queue { "clock" } else { "arrow-up" },
                        17.,
                        c.bg,
                    ))
                })
                .tooltip_show_delay(Duration::from_millis(200))
                .tooltip(move |w, cx| {
                    fast_tooltip(
                        if stop {
                            tr("Остановить · Esc")
                        } else if follow && queue {
                            tr("Добавить в очередь")
                        } else if follow {
                            tr("Отправить уточнение")
                        } else {
                            tr("Отправить")
                        },
                        None,
                        c,
                        c.bg == 0xffffff,
                        w,
                        cx,
                    )
                }),
            );
        let mut wrap = col().relative().w(px(width)).flex_shrink_0().child(
            col()
                .relative()
                .w_full()
                .flex_shrink_0()
                .child(compose.child(controls))
                .when(file_drag_active, |s| {
                    let overlay_bg = rgba(if light { 0xf5f8ffe8 } else { 0x141820e6 });
                    let overlay_bd = rgba(if light { 0x0285ff99 } else { 0x7ab8ff88 });
                    let overlay_fg = if light { 0x0f172a } else { 0xe5e7eb };
                    s.child(
                        row()
                            .id("composer-drop-overlay")
                            .absolute()
                            .inset_0()
                            .rounded(px(20.))
                            .bg(overlay_bg)
                            .border_2()
                            .border_dashed()
                            .border_color(overlay_bd)
                            .justify_center()
                            .items_center()
                            .gap(px(8.))
                            .on_drop(cx.listener(|this, files: &ExternalPaths, w, cx| {
                                cx.stop_propagation();
                                this.file_drag_at = None;
                                this.handle_dropped_paths(files.paths(), w, cx);
                            }))
                            .child(icon("upload", 17., if light { 0x0285ff } else { 0x7ab8ff }))
                            .child(
                                label(tr("Перетащите файлы или изображения"))
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(overlay_fg)),
                            ),
                    )
                })
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, _, _| anchor.set(Some(bounds)),
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                ),
        );
        if let Some(suggestions) = self.suggestions(width, cx) {
            wrap = wrap.child(suggestions)
        }
        wrap
    }
}
