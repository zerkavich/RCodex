use super::*;
#[derive(Debug, Clone, Copy)]
pub(super) struct Colors {
    pub bg: u32,
    pub shell: u32,
    pub shell_border: u32,
    pub top: u32,
    pub bottom: u32,
    pub fg: u32,
    pub subtle: u32,
    pub muted: u32,
    pub dim: u32,
    pub border: u32,
    pub hover: u32,
    pub selected: u32,
    pub raised: u32,
    pub compose: u32,
    pub pop: u32,
    pub pop_border: u32,
    pub pop_hover: u32,
    pub badge: u32,
    pub purple: u32,
    pub good: u32,
    pub bad: u32,
}
impl Colors {
    /// Brightest available ink on a dark surface, normal ink on light.
    pub fn strong(self) -> u32 {
        if self.bg == 0xffffff {
            self.fg
        } else {
            0xffffff
        }
    }
    /// Translucent hover pill over the Mica titlebar/sidebar shell (`--alpha-08`).
    pub fn chrome_hover(self) -> Rgba {
        rgba(if self.bg == 0xffffff {
            0x0d0d0d0d
        } else {
            0xffffff14
        })
    }
    /// Translucent active/selected pill over the Mica sidebar (`--alpha-12`).
    pub fn chrome_selected(self) -> Rgba {
        rgba(if self.bg == 0xffffff {
            0x0d0d0d17
        } else {
            0xffffff1f
        })
    }
    /// Hairline border around the rounded main chat surface and right panel
    /// (`[data-app-shell-surface-backing]:after` `--color-border`).
    pub(super) fn surface_border(self) -> Rgba {
        rgba(if self.bg == 0xffffff {
            0x0d0d0d1a
        } else {
            0xffffff1f
        })
    }
    /// Exact `webview.asar` translucent popover surface:
    /// `color-mix(in oklab, var(--color-surface-elevated-secondary) 90%, transparent)`
    /// paired with live `.backdrop_blur(px(8.))` (`--blur-sm`).
    pub(super) fn pop_bg(self) -> Rgba {
        rgba(if self.bg == 0xffffff {
            0xf9f9f9e6
        } else {
            0x2d2c2de6
        })
    }
    /// Exact `webview.asar` `+`/`@`/`$` menu surface paired with live `.backdrop_blur(px(8.))`.
    pub(super) fn pop_add_bg(self) -> Rgba {
        rgba(if self.bg == 0xffffff {
            0xf9f9f9e6
        } else {
            0x2e2d2ee6
        })
    }
    /// Hairline popover ring matching `webview.asar`
    /// (`--color-border-overlay` / `--color-border`: light `--alpha-10`, dark `--alpha-12`).
    pub(super) fn pop_border_rgba(self) -> Rgba {
        rgba(if self.bg == 0xffffff {
            0x0d0d0d1a
        } else {
            0xffffff1f
        })
    }
    pub fn new(light: bool) -> Self {
        if light {
            Self {
                bg: 0xffffff,
                shell: 0xf6f6f6,
                shell_border: 0xdedede,
                top: 0xf4f5f6,
                bottom: 0xf0f1f6,
                fg: 0x191919,
                subtle: 0x323538,
                muted: 0x6a6b72,
                dim: 0x999ba1,
                border: 0xe1e2e5,
                hover: 0xe9eaed,
                selected: 0xe0e2e7,
                raised: 0xf3f3f4,
                compose: 0xffffff,
                pop: 0xffffff,
                pop_border: 0xe5e5e5,
                pop_hover: 0xe5e5e5,
                badge: 0xe5e5e5,
                purple: 0x8c4dc5,
                good: 0x198145,
                bad: 0xbd3a35,
            }
        } else {
            Self {
                bg: 0x191819,
                shell: 0x222123,
                shell_border: 0x363538,
                top: 0x1d1c1d,
                bottom: 0x1d1c1d,
                fg: 0xd8d7d8,
                subtle: 0xa6a4a7,
                muted: 0x8e8c90,
                dim: 0x69686b,
                border: 0x2b2a2c,
                hover: 0x262528,
                selected: 0x2f2e32,
                raised: 0x232224,
                compose: 0x373637,
                pop: 0x2b2a2b,
                pop_border: 0x3f3e3f,
                pop_hover: 0x3e3d3e,
                badge: 0x302f31,
                purple: 0xc59bf3,
                good: 0x78cc91,
                bad: 0xff928c,
            }
        }
    }
}
pub(super) fn chat_markdown_style(view: TextView, c: Colors, z: f32, light: bool) -> TextView {
    let mut style = gpui_component::text::TextViewStyle {
        paragraph_gap: rems(0.65),
        heading_base_font_size: px(14. * z),
        is_dark: !light,
        ..Default::default()
    };
    if !light {
        style.code_block = StyleRefinement::default()
            .bg(rgb(0x212022))
            .border_1()
            .border_color(rgba(0xffffff14))
            .rounded(px(10.));
        style.highlight_theme = gpui_component::highlighter::HighlightTheme::default_dark();
    }
    view.style(style.heading_font_size(|level, base| match level {
        1 => base * 1.5,
        2 => base * 1.25,
        3 => base * 1.125,
        _ => base,
    }))
    .list_style(
        // Match Codex Desktop `.UnorderedList > .ListItem::marker` / `.OrderedList`:
        // `color: var(--text-primary); font-weight: var(--font-weight-semibold)` with
        // outside marker column aligned to `--markdown-line-height` (~22.75px).
        StyleRefinement::default()
            .text_color(rgb(c.fg))
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(15. * z))
            .min_w(px(22. * z))
            .pr(px(8. * z)),
    )
    .inline_code_style(
        // Match Codex Desktop `[data-markdown-copy=inline-code]`:
        // `border-radius: 6px; padding: 1px 6px; font-size: .92em`.
        StyleRefinement::default()
            .bg(rgba(if light { 0x0000000d } else { 0xffffff17 }))
            .rounded(px(6.))
            .px(px(6.))
            .py(px(1.))
            .text_size(px(12.9 * z)),
    )
}

pub(super) const MCP_ACCENT: u32 = 0xe08b26;

pub(super) fn composer_border(light: bool, focused: bool) -> u32 {
    match (light, focused) {
        (true, _) => 0xd8d8d8,
        (false, true) => 0x525152,
        (false, false) => 0x3e3d3e,
    }
}

pub(super) fn row() -> Div {
    div().flex().flex_row().items_center()
}
pub(super) fn col() -> Div {
    div().flex().flex_col().min_w_0().min_h_0()
}
pub(super) fn space() -> Div {
    div().flex_1().min_w_0().min_h_0()
}
pub(super) fn label(t: impl Into<SharedString>) -> Div {
    div().min_w_0().truncate().child(t.into())
}
pub(super) fn icon(name: &'static str, size: f32, color: u32) -> Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .flex_shrink_0()
        .text_color(rgb(color))
}
pub(super) fn line(c: Colors) -> Div {
    div().flex_shrink_0().w_full().h(px(1.)).bg(rgb(c.border))
}
pub(super) fn tile(
    id: impl Into<ElementId>,
    cx: &mut Cx,
    f: impl Fn(&mut Desktop, &mut Win, &mut Cx) + 'static,
) -> Tile {
    row()
        .id(id)
        .cursor_pointer()
        .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
            cx.stop_propagation();
            this.click_xy = (e.position().x.into(), e.position().y.into());
            this.menu = None;
            f(this, w, cx);
            cx.notify()
        }))
}
pub(super) fn button(
    id: &'static str,
    name: &'static str,
    tip: impl Into<SharedString>,
    c: Colors,
    cx: &mut Cx,
    f: impl Fn(&mut Desktop, &mut Win, &mut Cx) + 'static,
) -> Tile {
    let tip = tip.into();
    let size = match id {
        "panels" | "share" => 16.1,
        "add" | "dictate" | "close-panel" | "sidebar" => 16.,
        "add-tab" => 16.4,
        "web-back" | "web-fwd" => 14.,
        _ => 15.,
    };
    let color = match id {
        "add" | "dictate" | "close-panel" | "add-tab" => c.strong(),
        "sort" | "search" => c.muted,
        "sidebar" | "back" | "forward" => c.subtle,
        "panels" | "share" | "web-reload" | "web-attach" | "web-chat" | "web-more" => c.fg,
        _ => c.subtle,
    };
    tile(id, cx, f)
        .size(px(28.))
        .flex_shrink_0()
        .rounded(px(7.))
        .justify_center()
        .text_color(rgb(color))
        .hover(move |s| s.bg(rgb(c.hover)).text_color(rgb(c.fg)))
        .child(
            svg()
                .path(format!("icons/{name}.svg"))
                .size(px(size))
                .flex_shrink_0()
                .text_color(rgb(color)),
        )
        .tooltip_show_delay(Duration::from_millis(220))
        .tooltip(move |w, cx| fast_tooltip(tip.clone(), None, c, c.bg == 0xffffff, w, cx))
}

struct FastTooltip {
    text: SharedString,
    max_w: Option<f32>,
    bg: u32,
    fg: u32,
    border: u32,
}

impl Render for FastTooltip {
    fn render(&mut self, _: &mut Win, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(rgb(self.bg))
            .text_color(rgb(self.fg))
            .border_1()
            .border_color(rgb(self.border))
            .rounded(px(9.))
            .px(px(10.))
            .py(px(5.))
            .text_size(px(12.5))
            .line_height(px(17.))
            .when_some(self.max_w, |d, mw| d.max_w(px(mw)))
            .child(self.text.clone())
    }
}

/// Lightweight native tooltip matching Codex Desktop surface tokens without
/// `gpui-component`'s extra `.m_3()` margin, `shadow_md()` pass, or action lookup.
pub(super) fn fast_tooltip(
    text: impl Into<SharedString>,
    max_w: Option<f32>,
    c: Colors,
    light: bool,
    _: &mut Win,
    cx: &mut App,
) -> AnyView {
    let (bg, fg, border) = if light {
        (0x18181b, 0xfafafa, 0x27272a)
    } else {
        (0x26262a, 0xf4f4f5, c.badge)
    };
    cx.new(|_| FastTooltip {
        text: text.into(),
        max_w,
        bg,
        fg,
        border,
    })
    .into()
}
pub(super) fn pill(
    id: &'static str,
    t: &str,
    primary: bool,
    c: Colors,
    cx: &mut Cx,
    f: impl Fn(&mut Desktop, &mut Win, &mut Cx) + 'static,
) -> Tile {
    let (bg, fg) = if primary {
        (c.fg, c.bg)
    } else {
        (c.badge, c.fg)
    };
    tile(id, cx, f)
        .rounded_full()
        .justify_center()
        .px(px(14.))
        .h(px(32.))
        .flex_shrink_0()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .bg(rgb(bg))
        .text_color(rgb(fg))
        .hover(|s| s.opacity(0.85))
        .child(t.to_owned())
}
pub(super) fn short_time(time: i64) -> String {
    if time <= 0 {
        return String::new();
    }
    let secs = (chrono::Utc::now().timestamp() - time).max(0);
    crate::i18n::current().elapsed(secs)
}
pub(super) fn clipboard(text: impl Into<String>, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text.into()))
}

impl Desktop {
    // GPUI forwards intercepted keys through the capture phase too.
    // Route each key exactly once.
    pub(super) fn early_key(key: &Keystroke) -> bool {
        matches!(key.key.as_str(), "up" | "down" | "enter" | "tab" | "escape")
    }
    pub(super) fn handle_key(&mut self, e: &KeyDownEvent, w: &mut Win, cx: &mut Cx) {
        if e.is_held
            && matches!(e.keystroke.key.as_str(), "enter" | "escape")
            && (self.menu.is_some()
                || self.modal.is_some()
                || !self.chat().requests.is_empty()
                || self.revision.input.focus_handle(cx).is_focused(w)
                || self.response.input.focus_handle(cx).is_focused(w)
                || self.editor.focus_handle(cx).is_focused(w)
                || self.side.input.focus_handle(cx).is_focused(w)
                || self.address.focus_handle(cx).is_focused(w)
                || self.dictation.recording.is_some())
        {
            // Key repeat must not accept another question, resend, or dismiss
            // a dialog and then interrupt the work underneath it.
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        if self.capture_binding(e, w, cx) {
            w.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let mapped;
        let k = if self.menu.is_none()
            && self.modal.is_none()
            && !(self.panel == Some(Panel::Terminal) && self.term_focus.is_focused(w))
        {
            match crate::keymap::route(&self.prefs().shortcuts, &e.keystroke) {
                crate::keymap::Route::Suppress => {
                    w.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                crate::keymap::Route::Remap(k) => {
                    mapped = k;
                    &mapped
                }
                crate::keymap::Route::Normal => &e.keystroke,
            }
        } else {
            &e.keystroke
        };
        let key = k.key.as_str();
        if self.profile_picker.editing() {
            if key == "escape" {
                self.dismiss_profile_form(w, cx);
                w.prevent_default();
                cx.stop_propagation();
            }
            return;
        }
        if key == "escape" && self.profile_picker.open() {
            self.profile_picker.close_menu();
            cx.notify();
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        if self.hud.modal_open() {
            if key == "escape" {
                self.dismiss_hud_solver(w, cx);
                w.prevent_default();
                cx.stop_propagation();
            }
            return;
        }
        let ctrl = k.modifiers.control;
        let shift = k.modifiers.shift;
        if e.is_held && ctrl && shift && key == "d" {
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        if self.modal.is_none()
            && self.menu.is_none()
            && self.panel == Some(Panel::Files)
            && self.files.searching(cx)
            && matches!(key, "escape" | "enter" | "tab")
        {
            return;
        }
        if self.modal.is_none() && self.menu.is_none() && self.revision_key(key, w, cx) {
            cx.stop_propagation();
            w.prevent_default();
            return;
        }
        if self.modal.is_none()
            && self.menu.is_none()
            && self.response.input.focus_handle(cx).is_focused(w)
            && key == "escape"
        {
            self.focus_editor(w, cx);
            cx.stop_propagation();
            w.prevent_default();
            return;
        }
        if self.gallery_key(k, w, cx)
            || self.font_key(key, w, cx)
            || self.voice_key(k, w, cx)
            || self.annotation_key(k, w, cx)
        {
            w.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.browser.selecting() && key == "escape" {
            self.browser.cancel();
            w.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.terminal_key(k, w, cx) || self.finder_key(k, w, cx) || self.find_page_key(k, w, cx)
        {
            cx.stop_propagation();
            w.prevent_default();
            cx.notify();
            return;
        }
        if self.address_key(key, w, cx) {
            cx.stop_propagation();
            w.prevent_default();
            cx.notify();
            return;
        }
        if self.completion_key(k, w, cx) || self.prediction_key(k, w, cx) {
            cx.stop_propagation();
            w.prevent_default();
            cx.notify();
            return;
        }
        if self.reasoning_key(k, cx) || self.menu.is_some() && self.menu_key(k, w, cx) {
            w.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.modal.is_none()
            && self.menu.is_none()
            && self.motion.drawer_open
            && key == "escape"
            && !shift
        {
            self.motion.drawer_open = false;
            cx.stop_propagation();
            w.prevent_default();
            cx.notify();
            return;
        }
        if self.modal == Some(Modal::Search) && self.palette_key(k, w, cx) {
            w.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.modal == Some(Modal::Settings)
            && ((key == "f" && ctrl && self.inspector_focus(w, cx))
                || (key == "escape" && self.inspector_back(w, cx)))
        {
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        if self.modal.is_some() || self.menu.is_some() {
            if key == "enter" && ctrl && self.modal == Some(Modal::DiffComment) {
                w.prevent_default();
                cx.stop_propagation();
                self.add_review_note(w, cx);
                return;
            }
            if key == "escape" {
                self.dismiss(w, cx);
                w.prevent_default();
                cx.stop_propagation();
                return;
            }
            if (key == "down" || key == "up")
                && matches!(
                    self.modal,
                    Some(
                        Modal::Search
                            | Modal::ChangedFiles
                            | Modal::LocalBranches
                            | Modal::BaseBranch
                            | Modal::Sources
                            | Modal::History
                            | Modal::Bookmarks
                            | Modal::Drafts
                            | Modal::Skills
                            | Modal::Plugins
                            | Modal::Archived
                            | Modal::Project
                            | Modal::GlobalSearch
                    )
                )
            {
                let last = self.results_scroll.children_count().saturating_sub(1);
                self.selected_index = if key == "down" {
                    (self.selected_index + 1).min(last)
                } else {
                    self.selected_index.saturating_sub(1)
                };
                self.results_scroll.scroll_to_item(self.selected_index);
                cx.notify();
                cx.stop_propagation();
                w.prevent_default();
                return;
            }
        }
        if self.modal.is_some() || self.menu.is_some() {
            return;
        }
        if self.tree_key(k, w, cx) {
            cx.stop_propagation();
            w.prevent_default();
            cx.notify();
            return;
        }
        if self.question_key(k, w, cx) {
            cx.stop_propagation();
            w.prevent_default();
            cx.notify();
            return;
        }
        if key == "escape"
            && self.panel == Some(Panel::Agents)
            && !self.session.workers.selected.is_empty()
        {
            self.workers_back(w, cx);
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        if key == "escape"
            && self.panel == Some(Panel::Side)
            && self.side.input.focus_handle(cx).is_focused(w)
        {
            self.side_escape(w, cx);
            w.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if ctrl
            && shift
            && matches!(key, "b" | "f")
            && self.panel == Some(Panel::Terminal)
            && self.term_focus.is_focused(w)
        {
            if key == "b" {
                self.step_layout(w, cx)
            } else {
                self.full_view(w, cx)
            }
            cx.stop_propagation();
            w.prevent_default();
            return;
        }
        if ctrl && shift && key == "\u{60}" {
            self.start_terminal(w, cx);
            cx.stop_propagation();
            w.prevent_default();
            cx.notify();
            return;
        }
        if self.panel == Some(Panel::Terminal)
            && self.term_focus.is_focused(w)
            && self.menu.is_none()
            && !(ctrl && matches!(key, "j" | "\u{60}" | "w"))
        {
            if ctrl && matches!(key, "pageup" | "pagedown") {
                self.cycle_terminal(key == "pageup", w, cx);
                cx.stop_propagation();
                w.prevent_default();
                return;
            }
            if let Some(term) = self.terminal.as_mut()
                && term.key(k)
            {
                cx.stop_propagation();
                w.prevent_default();
                cx.notify();
                return;
            }
        }
        if ctrl
            && key == "enter"
            && !k.modifiers.alt
            && self.editor.focus_handle(cx).is_focused(w)
            && self.chat().turn.is_some()
            && (shift != self.prefs().enter_submits(&self.chat().draft.text))
        {
            self.alternate_send(w, cx);
            cx.stop_propagation();
            w.prevent_default();
            cx.notify();
            return;
        }
        if !ctrl && shift && key == "tab" && self.editor.focus_handle(cx).is_focused(w) {
            self.toggle_planning(w, cx);
            cx.stop_propagation();
            w.prevent_default();
            return;
        }
        if !ctrl
            && !shift
            && !k.modifiers.alt
            && key == "backspace"
            && self.modal.is_none()
            && self.menu.is_none()
            && self.editor.focus_handle(cx).is_focused(w)
            && !self.chat().draft.skills.is_empty()
        {
            let ed = self.editor.read(cx);
            if !ed.is_composing() && ed.cursor() == 0 && ed.selected_range().is_empty() {
                self.session.chat_mut().draft.skills.pop();
                cx.stop_propagation();
                w.prevent_default();
                cx.notify();
                return;
            }
        }
        if ctrl && self.panel == Some(Panel::Files) && matches!(key, "tab" | "pageup" | "pagedown")
        {
            self.cycle_file(key == "pageup" || shift, w, cx);
            cx.stop_propagation();
            w.prevent_default();
            return;
        }
        if ctrl && self.panel == Some(Panel::Files) && self.files.unsaved_preview() && key == "s" {
            self.save_source(w, cx);
            cx.stop_propagation();
            w.prevent_default();
            cx.notify();
            return;
        }
        if ctrl && self.panel == Some(Panel::Files) && self.files.focused(w, cx) {
            match key {
                "s" => self.save_source(w, cx),
                "w" | "f4" => self.close_file(None, w, cx),
                "f" | "h" => return,
                _ => {}
            }
            if matches!(key, "s" | "w" | "f4") {
                cx.stop_propagation();
                w.prevent_default();
                cx.notify();
                return;
            }
        }
        if ctrl && k.modifiers.alt {
            let active = self.session.active.clone();
            match key {
                "u" => self.toggle_priority_view(),
                "s" => self.show_side_chat(false, w, cx),
                "r" if self.session.stored() => {
                    self.target = active;
                    self.show_modal(Modal::Rename, w, cx)
                }
                "p" => self.pin_active(),
                "w" if self.panel == Some(Panel::Browser) => {
                    self.browser_shortcut(browser::BrowserKey::CloseOthers, w, cx)
                }
                "o" if shift => self.show_modal(Modal::Project, w, cx),
                "o" => self.new_chat(String::new(), w, cx),
                "l" => self.copy_link(cx),
                "c" if shift => clipboard(self.cwd(), cx),
                "b" => self.toggle_workspace(w, cx),
                "a" => self.next_attention(w, cx),
                "[" | "left" => self.relative_chat(true, w, cx),
                "]" | "right" => self.relative_chat(false, w, cx),
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => {
                    self.numbered_chat(key, true, w, cx)
                }
                _ => return,
            }
            cx.stop_propagation();
            w.prevent_default();
            cx.notify();
            return;
        }
        if self.modal.is_none()
            && self.menu.is_none()
            && ctrl
            && !shift
            && !k.modifiers.alt
            && matches!(key, "v" | "м")
            && self.editor.focus_handle(cx).is_focused(w)
            && self.try_paste_attachment(cx)
        {
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        let mut used = true;
        if ctrl {
            match (key, shift) {
                ("h", false) if self.panel == Some(Panel::Browser) => {
                    self.browser_shortcut(browser::BrowserKey::History, w, cx)
                }
                ("o", true) if self.panel == Some(Panel::Browser) => {
                    self.browser_shortcut(browser::BrowserKey::Bookmarks, w, cx)
                }
                ("n", true) => self.temporary_chat(w, cx),
                ("n", false) | ("o", true) => self.new_chat(String::new(), w, cx),
                ("tab", _) if self.panel.is_some() => self.browser_shortcut(
                    if shift {
                        browser::BrowserKey::Previous
                    } else {
                        browser::BrowserKey::Next
                    },
                    w,
                    cx,
                ),
                ("t", true) => self.reopen_tab(w, cx),
                ("t", false) => self.add_tab(w, cx),
                ("d", false) if self.panel == Some(Panel::Browser) => self.bookmark_current(w, cx),
                ("l", false) if self.panel == Some(Panel::Files) && self.files.has_text() => {
                    self.show_modal(Modal::GoLine, w, cx)
                }
                ("l", _) if self.panel == Some(Panel::Browser) => {
                    self.address.update(cx, |s, c| {
                        s.focus(w, c);
                        s.select_all(w, c)
                    })
                }
                ("w" | "f4", _) if self.panel.is_some() => {
                    self.close_workspace_tab(self.active_workspace_tab, w, cx)
                }
                ("w", _) if self.chat().temporary.is_some() => {
                    self.request_temp_close(&self.chat().draft_id.clone(), w, cx)
                }
                ("w", _) => self.new_chat(String::new(), w, cx),
                ("k", false) => self.open_search(palette::Scope::All, w, cx),
                ("p", true) => self.open_search(palette::Scope::Actions, w, cx),
                ("p", false) => self.open_search(palette::Scope::Files, w, cx),
                ("a", true) if self.session.stored() => {
                    self.archive_thread(self.session.active.clone(), true, cx)
                }
                ("m", true) => self.model_menu(),
                ("u", false) => self.picker(false, w, cx),
                ("u", true) if !self.session.is_new() => {
                    let id = self.session.active.clone();
                    if let Some(state) = self.session.projects.receipts.get(&id) {
                        let rev = state.revision.clone();
                        self.session.mark_unread(&id, &rev, true)
                    }
                }
                ("c", true) => clipboard(self.cwd(), cx),
                (";" | ":", true) => self.copy_block(cx),
                ("[" | "]" | "pageup" | "pagedown", true) if self.panel.is_some() => {
                    self.browser_shortcut(
                        if key == "[" || key == "pageup" {
                            browser::BrowserKey::Previous
                        } else {
                            browser::BrowserKey::Next
                        },
                        w,
                        cx,
                    )
                }
                ("pageup" | "pagedown", false) if self.panel.is_some() => self
                    .browser_shortcut(
                        if key == "pageup" {
                            browser::BrowserKey::Previous
                        } else {
                            browser::BrowserKey::Next
                        },
                        w,
                        cx,
                    ),
                ("[" | "]", false) => self.navigate(key == "[", w, cx),
                ("." | ">", true) if self.panel == Some(Panel::Browser) => {
                    self.toggle_annotation(w, cx)
                }
                ("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9", false) => {
                    self.numbered_chat(key, false, w, cx)
                }
                ("f", false)
                    if self.panel == Some(Panel::Files)
                        && self.files.has_text()
                        && !self.editor.focus_handle(cx).is_focused(w) =>
                {
                    self.search_source(w, cx)
                }
                ("f", false)
                    if self.panel == Some(Panel::Browser)
                        && !self.editor.focus_handle(cx).is_focused(w) =>
                {
                    self.open_page_find(w, cx)
                }
                ("f", true)
                    if self.panel == Some(Panel::Browser)
                        || self.hidden_panel == Some(Panel::Browser) =>
                {
                    self.full_view(w, cx)
                }
                ("f", true) => self.open_search(palette::Scope::Text, w, cx),
                ("f", false) => self.open_finder(self.panel == Some(Panel::Review), w, cx),
                ("o", false) => self.picker(true, w, cx),
                ("b", false) | ("s", true) => self.toggle_sidebar(),
                ("b", true) => self.step_layout(w, cx),
                ("i", false) if !e.is_held => self.hud_pin(cx),
                ("i", false) => {}
                ("r", _) if self.panel == Some(Panel::Browser) => {
                    if let Some(page) = self.browser.view() {
                        page.reload()
                    }
                }
                ("r", true) => self.reconnect(w, cx),
                ("r", false) => self.session.refresh(true),
                ("j", _) | ("\u{60}", _) => {
                    if self.panel == Some(Panel::Terminal) {
                        self.close_panel(w, cx)
                    } else {
                        self.open_panel(Panel::Terminal, w, cx)
                    }
                }
                ("d", true) => {
                    if !e.is_held {
                        self.dictate(w, cx)
                    }
                }
                ("g", true) => self.open_panel(Panel::Review, w, cx),
                ("e", true) => self.toggle_panel(Panel::Files, w, cx),
                (",", _) => self.show_modal(Modal::Settings, w, cx),
                ("/", _) => self.open_keys(w, cx),
                ("-", _) => self.zoom(-0.05, w, cx),
                ("=" | "+", _) => self.zoom(0.05, w, cx),
                ("0", _) => self.zoom(0., w, cx),
                _ => used = false,
            }
        } else if k.modifiers.alt && key == "v" && self.modal.is_none() {
            self.click_xy = (166., 27.);
            self.popup(Menu::View);
        } else if k.modifiers.alt && key == "l" {
            self.return_from_web(w, cx)
        } else if k.modifiers.alt && matches!(key, "left" | "right") {
            self.navigate(key == "left", w, cx)
        } else if key == "escape" && shift && !k.modifiers.alt {
            self.request_clear_unreads()
        } else if key == "escape" {
            if self.web_zoom {
                self.web_zoom = false
            } else if self.address.focus_handle(cx).is_focused(w) {
                self.focus_editor(w, cx)
            } else if self.session.cancel_auto_retry(&self.session.active.clone()) {
                cx.notify();
            } else if self.chat().busy() {
                self.session.stop(self.session.active.clone())
            } else if self.panel.is_some() {
                self.close_panel(w, cx)
            } else {
                used = false
            }
        } else {
            used = false
        }
        if used {
            cx.stop_propagation();
            w.prevent_default();
            cx.notify()
        }
    }
    fn relative_chat(&mut self, back: bool, w: &mut Win, cx: &mut Cx) {
        let chats = &self.session.threads;
        if chats.is_empty() {
            return;
        }
        let selected = chats.iter().position(|t| t.id == self.session.active);
        let i = if back {
            selected
                .unwrap_or(0)
                .checked_sub(1)
                .unwrap_or(chats.len() - 1)
        } else {
            selected.map_or(0, |i| (i + 1) % chats.len())
        };
        self.switch(chats[i].id.clone(), w, cx)
    }
    fn numbered_chat(&mut self, key: &str, recents: bool, w: &mut Win, cx: &mut Cx) {
        let Some(i) = key.parse::<usize>().ok().and_then(|x| x.checked_sub(1)) else {
            return;
        };
        let id = if recents {
            self.session.threads.get(i).map(|t| t.id.clone())
        } else {
            let pins = &self.prefs().pinned;
            pins.iter()
                .filter(|id| self.session.threads.iter().any(|t| t.id == **id))
                .chain(
                    self.session
                        .threads
                        .iter()
                        .filter(|t| !pins.contains(&t.id))
                        .map(|t| &t.id),
                )
                .nth(i)
                .cloned()
        };
        if let Some(id) = id {
            self.switch(id, w, cx)
        }
    }
    fn next_attention(&mut self, w: &mut Win, cx: &mut Cx) {
        let items = &self.session.threads;
        if items.is_empty() {
            return;
        }
        let start = items
            .iter()
            .position(|t| t.id == self.session.active)
            .map_or(0, |i| i + 1);
        if let Some(t) = items
            .iter()
            .cycle()
            .skip(start)
            .take(items.len())
            .find(|t| {
                t.waiting
                    || self
                        .session
                        .chats
                        .get(&t.id)
                        .is_some_and(|c| !c.requests.is_empty())
                    || self.session.unread(&t.id)
            })
        {
            self.switch(t.id.clone(), w, cx)
        }
    }
    pub(super) fn zoom(&mut self, delta: f32, _: &mut Win, cx: &mut Cx) {
        let zoom = if delta == 0. {
            1.
        } else {
            (self.prefs().zoom + delta).clamp(0.75, 1.5)
        };
        self.session.prefs.zoom = zoom;
        self.session.save();
        cx.notify()
    }
    pub(super) fn toggle_sidebar(&mut self) {
        if self.web_zoom {
            self.web_zoom = false
        }
        if animation::drawer_mode(
            self.last_bounds.0,
            self.prefs().sidebar,
            self.panel.is_some(),
        ) {
            self.motion.drawer_open = !self.motion.drawer_open;
        } else {
            self.session.prefs.sidebar_hidden = !self.prefs().sidebar_hidden;
            self.session.save()
        }
    }
    fn divider(&self, which: Drag, x: f32, cx: &mut Cx) -> Tile {
        let id = if which == Drag::Sidebar {
            "resize-side"
        } else {
            "resize-panel"
        };
        let active = self.drag == Some(which);
        div()
            .id(id)
            .absolute()
            .top(px(36.))
            .bottom_0()
            .left(px(x - 3.))
            .w(px(6.))
            .cursor(CursorStyle::ResizeLeftRight)
            .when(active, |d| d.bg(rgba(0x93979c48)))
            .when(!active, |d| d.hover(|d| d.bg(rgba(0x93979c40))))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, w, cx| {
                    this.drag = Some(which);
                    if which == Drag::Right
                        && let Some(panel) = this.panel
                    {
                        let cur = this.motion.last_right.max(this.session.prefs.right);
                        this.right_drag = Some(animation::RightDrag {
                            raw_width: cur,
                            saved_width: this
                                .session
                                .prefs
                                .right
                                .clamp(animation::RIGHT_RESTORE_MIN, animation::RIGHT_MAX),
                            panel,
                            collapsed: false,
                        });
                    }
                    w.prevent_default();
                    cx.stop_propagation()
                }),
            )
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                if e.click_count() == 2 {
                    if which == Drag::Sidebar {
                        this.session.prefs.sidebar = 405.
                    } else {
                        this.session.prefs.right = 649.;
                        this.right_drag = None;
                    }
                    this.session.save();
                    cx.notify()
                }
            }))
    }
}
impl Render for Desktop {
    fn render(&mut self, w: &mut Win, cx: &mut Cx) -> impl IntoElement {
        crate::i18n::set(self.prefs().ui_language);
        self.sync_placeholder(w, cx);
        let c = self.colors();
        let width = f32::from(w.viewport_size().width);
        let height = f32::from(w.viewport_size().height);
        self.last_bounds = (width, height);
        self.last_scale = w.scale_factor();
        self.track_checkout(cx);
        let animation::Layout {
            left,
            middle,
            right,
            drawer,
            sidebar_width,
            panel_width,
            divider,
        } = self.layout(width, w, cx);
        self.maintain_position(middle, height, w, cx);
        self.reveal_result();
        let z = self.prefs().zoom;
        let menu_clear = self.menu.is_none_or(|m| {
            let wide = super::menus::menu_width(m);
            (self.menu_xy.0 - 12.).max(6.) + wide + 8. < width - right
        });
        self.sync_annotation();
        let frozen =
            self.current_annotation() && self.annotation.as_ref().is_some_and(|a| !a.paused);
        let page_visible = !frozen
            && (self.panel == Some(Panel::Browser) || self.browser.view().is_some())
            && self.motion.retained_panel == Some(Panel::Browser)
            && self.modal.is_none()
            && menu_clear
            && drawer < 0.001
            && right > 1.;
        self.check_find_target();
        let web_top = 131.
            + if self.bookmarks_shown() { 29. } else { 0. }
            + if self.find_page.tab.is_some() {
                39.
            } else {
                0.
            };
        let cover = !page_visible
            && !frozen
            && self.panel == Some(Panel::Browser)
            && right > 1.
            && (self.modal.is_some() || !menu_clear || drawer > 0.);
        self.browser.update_backdrop(cover);
        let bounds = page_visible.then_some([
            (width - right + 1.).round() as i32,
            web_top as i32,
            (if self.right_drag.is_some() || self.motion.panel_collapse_from.is_some() {
                right
            } else {
                panel_width
            } - 1.)
                .max(1.)
                .round() as i32,
            (height - web_top).round() as i32,
        ]);
        if cover && self.browser.compositing() {
            w.request_animation_frame()
        } else if self.browser.tabs.iter().any(|t| t.visible) || bounds.is_some() {
            self.browser.sync(bounds, w);
        }
        let mut body = row().w_full().flex_1().min_h_0().items_stretch();
        if left > 0.01 || drawer > 0.001 {
            self.refresh_sidebar_labels(cx);
        }
        if left > 0.01 {
            body = body.child(
                col()
                    .relative()
                    .w(px(left))
                    .h_full()
                    .flex_shrink_0()
                    .overflow_hidden()
                    .when(drawer <= 0.001, |s| {
                        s.child(self.sidebar(sidebar_width, cx).absolute().right_0().top_0())
                    }),
            )
        }
        if middle > 0.01 {
            body = body.child(
                col()
                    .w(px(middle))
                    .h_full()
                    .overflow_hidden()
                    .flex_shrink_0()
                    .child(self.conversation(middle.max(320.), left > 1., w, cx)),
            )
        }
        if right > 0.01 && self.motion.retained_panel.is_some() {
            let panel = self.render_panel(panel_width, height - 36., w, cx);
            let collapse_opacity = if let Some(rd) = self.right_drag
                && !rd.collapsed
                && rd.raw_width < animation::RIGHT_COLLAPSE_FEEDBACK
            {
                let span = animation::RIGHT_COLLAPSE_FEEDBACK - animation::RIGHT_COLLAPSE_INSTANT;
                let t = ((rd.raw_width - animation::RIGHT_COLLAPSE_INSTANT) / span).clamp(0., 1.);
                Some(0.48 + 0.52 * t)
            } else if self.panel.is_none() && self.motion.panel_collapse_from.is_some() {
                let from_w = self.motion.panel_collapse_from.unwrap_or(animation::RIGHT_COLLAPSE_INSTANT);
                let span = animation::RIGHT_COLLAPSE_FEEDBACK - animation::RIGHT_COLLAPSE_INSTANT;
                let start_alpha = 0.48 + 0.52 * ((from_w - animation::RIGHT_COLLAPSE_INSTANT) / span).clamp(0., 1.);
                Some((start_alpha * self.motion.panel_progress).clamp(0., 1.))
            } else {
                None
            };
            body = body.child(
                col()
                    .w(px(right))
                    .h_full()
                    .flex_shrink_0()
                    .overflow_hidden()
                    .when_some(collapse_opacity, |s, alpha| s.opacity(alpha))
                    .child(panel),
            )
        }
        let mica = super::mica_supported();
        let mut root = col()
            .id("main-window")
            .size_full()
            .relative()
            .overflow_hidden()
            .track_focus(&self.focus)
            .text_left()
            .font_family(self.prefs().fonts.ui())
            .font_weight(FontWeight::NORMAL)
            .text_size(px(14. * z))
            .line_height(px(21. * z))
            .text_color(rgb(c.fg))
            .when(mica, |s| {
                // Match Codex Desktop Electron `--app-shell-sidebar-docked-background`:
                // `color-mix(in oklab, var(--color-surface) 65%, transparent)` where
                // `--color-surface` is `--app-color-background-surface` (`#181818` dark,
                // `#ffffff` light) over real Windows 11 DWM Mica (`DWMSBT_MAINWINDOW = 2`).
                s.bg(rgba(if self.prefs().light {
                    0xffffffa6
                } else {
                    0x181818a6
                }))
            })
            .when(!mica && !self.prefs().light, |s| s.bg(rgb(c.top)))
            .when(!mica && self.prefs().light, |s| {
                s.bg(linear_gradient(
                    180.,
                    linear_color_stop(rgb(c.top), 0.06),
                    linear_color_stop(rgb(c.bottom), 0.72),
                ))
            })
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, w, cx| {
                if !Self::early_key(&event.keystroke) {
                    this.handle_key(event, w, cx)
                }
            }))
            .capture_key_up(cx.listener(|t, e: &KeyUpEvent, w, cx| {
                if e.keystroke.key == "space" {
                    t.resume_annotation(w, cx)
                }
            }))
            .on_drag_move::<ExternalPaths>(cx.listener(|this, _, _, cx| {
                this.file_drag_at = Some(std::time::Instant::now());
                cx.notify();
            }))
            .on_drop(cx.listener(|this, files: &ExternalPaths, w, cx| {
                this.handle_dropped_paths(files.paths(), w, cx);
            }))
            .when(self.drag.is_some(), |s| s.cursor(CursorStyle::ResizeLeftRight))
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, w, cx| {
                if this.hud.is_dragging() {
                    if e.pressed_button == Some(MouseButton::Left) {
                        this.hud_drag_move(e.position, w, cx);
                    } else {
                        this.hud_drag_end(cx);
                    }
                    return;
                }
                if this.reasoning_picker.is_dragging() {
                    if e.pressed_button == Some(MouseButton::Left) {
                        this.drag_effort(e.position.x, cx);
                    } else {
                        this.finish_effort_drag(e.position.x, cx);
                    }
                    return;
                }
                let Some(drag) = this.drag else { return };
                if e.pressed_button != Some(MouseButton::Left) {
                    this.drag = None;
                    if drag == Drag::Right
                        && let Some(rd) = this.right_drag.take()
                    {
                        match rd.finish() {
                            animation::RightDragAction::Collapse { saved_width } => {
                                this.session.prefs.right = saved_width;
                                if !rd.collapsed {
                                    this.motion.panel_collapse_from =
                                        Some(this.motion.last_right.max(1.));
                                    this.close_panel(w, cx);
                                } else {
                                    this.hidden_panel = Some(rd.panel);
                                    this.web_zoom = false;
                                    this.focus_editor(w, cx);
                                }
                            }
                            animation::RightDragAction::Resize { saved_width, .. } => {
                                this.panel = Some(rd.panel);
                                this.session.prefs.right = saved_width;
                            }
                        }
                    } else {
                        this.right_drag = None;
                    }
                    this.session.save();
                    cx.notify();
                    return;
                }
                let x: f32 = e.position.x.into();
                match drag {
                    Drag::Sidebar => this.session.prefs.sidebar = x.clamp(240., 520.),
                    Drag::Right => {
                        if let Some(rd) = &mut this.right_drag {
                            let (just_collapsed, just_reopened) = rd.update(width - x);
                            this.session.prefs.right = rd.saved_width;
                            if just_collapsed {
                                this.motion.panel_collapse_from =
                                    Some(this.motion.last_right.max(1.));
                                this.hidden_panel = Some(rd.panel);
                                this.panel = None;
                                this.web_zoom = false;
                            } else if just_reopened {
                                this.motion.panel_collapse_from = None;
                                this.panel = Some(rd.panel);
                            }
                        }
                    }
                }
                cx.notify()
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, e: &MouseUpEvent, w, cx| {
                    if this.hud.is_dragging() {
                        this.hud_drag_end(cx);
                        return;
                    }
                    if this.reasoning_picker.is_dragging() {
                        this.finish_effort_drag(e.position.x, cx);
                        return;
                    }
                    if let Some(drag) = this.drag.take() {
                        if drag == Drag::Right
                            && let Some(rd) = this.right_drag.take()
                        {
                            match rd.finish() {
                                animation::RightDragAction::Collapse { saved_width } => {
                                    this.session.prefs.right = saved_width;
                                    if !rd.collapsed {
                                        this.motion.panel_collapse_from =
                                            Some(this.motion.last_right.max(1.));
                                        this.close_panel(w, cx);
                                    } else {
                                        this.hidden_panel = Some(rd.panel);
                                        this.web_zoom = false;
                                        this.focus_editor(w, cx);
                                    }
                                }
                                animation::RightDragAction::Resize { saved_width, .. } => {
                                    this.panel = Some(rd.panel);
                                    this.session.prefs.right = saved_width;
                                }
                            }
                        } else {
                            this.right_drag = None;
                        }
                        this.session.save();
                        cx.notify()
                    }
                }),
            )
            .child(self.titlebar(w.is_maximized(), cx))
            .child(body);
        if cover && let Some(image) = self.browser.backdrop() {
            root = root.child(
                img(image)
                    .absolute()
                    .top(px(web_top))
                    .right_0()
                    .w(px((right - 1.).max(1.)))
                    .h(px((height - web_top).max(1.)))
                    .object_fit(ObjectFit::Fill),
            )
        }
        if frozen && let Some(overlay) = self.annotation_layer(right, web_top, cx) {
            root = root.child(overlay)
        }
        if left > 1. {
            root = root.child(self.divider(Drag::Sidebar, left, cx).opacity(divider))
        }
        if middle > 0. && right > 0. {
            root = root.child(self.divider(Drag::Right, width - right, cx))
        }
        if drawer > 0.001 {
            root = root
                .child(
                    div()
                        .id("drawer-scrim")
                        .absolute()
                        .top(px(36.))
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .occlude()
                        .bg(rgba((110. * drawer) as u32))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|t, _, _, cx| {
                                t.motion.drawer_open = false;
                                cx.stop_propagation();
                                cx.notify()
                            }),
                        ),
                )
                .child(
                    col()
                        .id("drawer")
                        .absolute()
                        .top(px(36.))
                        .bottom_0()
                        .left(px(-sidebar_width * (1. - drawer)))
                        .w(px(sidebar_width))
                        .bg(rgb(c.top))
                        .shadow_lg()
                        .occlude()
                        .child(self.sidebar(sidebar_width, cx)),
                )
        }
        if middle > 220.
            && self.modal.is_none()
            && self.menu.is_none()
            && drawer < 0.001
            && let Some(note) = self
                .alert_view(middle, cx)
                .or_else(|| self.toast_view(middle, cx))
        {
            root = root.child(note.left(px(left)))
        }
        let visible_menu = self.menu.or_else(|| {
            (self.motion.menu_opacity > 0.005)
                .then_some(self.motion.retained_menu)
                .flatten()
        });
        if let Some(m) = visible_menu {
            if matches!(m, Menu::Add | Menu::ComposerAccess | Menu::ConfirmFull) {
                root = root.children(self.anchored_composer_menu(m, width, height, cx));
            } else if matches!(m, Menu::Reasoning | Menu::ReasoningModels) {
                root = root.children(self.reasoning_view(m, w, cx));
            } else {
                root = root.child(self.menu_view(m, width, height, cx));
            }
        }
        if let Some(d) = self.modal {
            root = root.child(self.dialog_view(d, width, height, cx))
        }
        if let Some(hud) = self.render_hud(w, cx) {
            root = root.child(hud);
        }
        if let Some(profiles) = self.profile_menu(cx) {
            root = root.child(profiles);
        }
        if let Some(form) = self.profile_form(cx) {
            root = root.child(form);
        }
        if let Some(solver) = self.render_hud_solver(cx) {
            root = root.child(solver);
        }
        root
    }
}
