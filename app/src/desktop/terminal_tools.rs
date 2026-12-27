use super::*;
use std::{cell::Cell, rc::Rc};
#[derive(Clone, Copy)]
pub(super) struct Metrics {
    pub cell: f32,
    pub line: f32,
}
impl Metrics {
    pub fn get(d: &Desktop, cx: &App) -> Self {
        let f = &d.prefs().fonts;
        let id = cx.text_system().resolve_font(&font(f.mono()));
        let cell = cx
            .text_system()
            .advance(id, px(f.size as f32), 'M')
            .map_or(7.23, |s| f32::from(s.width))
            .max(4.);
        Self {
            cell,
            line: (18. * f.scale()).round(),
        }
    }
}
type ViewRect = Rc<Cell<Option<(Point<Pixels>, Metrics)>>>;

pub(super) struct Tools {
    pub input: Entity<InputState>,
    pub owner: Option<u64>,
    pub case: bool,
    revision: u64,
    rect: ViewRect,
}
impl Tools {
    pub fn new(w: &mut Win, cx: &mut Cx) -> Self {
        Self {
            input: cx.new(|c| InputState::new(w, c).placeholder(tr("Find in terminal"))),
            owner: None,
            case: false,
            revision: 0,
            rect: Default::default(),
        }
    }
    #[cfg(debug_assertions)]
    pub fn position(&self, r: u16, col: u16) -> Option<(f32, f32)> {
        self.rect.get().map(|(o, m)| {
            (
                f32::from(o.x) + (col as f32 + 0.15) * m.cell,
                f32::from(o.y) + (r as f32 + 0.5) * m.line,
            )
        })
    }
}
impl Desktop {
    pub(super) fn terminal_searching(&self) -> bool {
        self.panel == Some(Panel::Terminal)
            && self.term_tools.owner.is_some()
            && self.term_tools.owner == self.terminal.id()
    }
    pub(super) fn open_terminal_search(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some(id) = self.terminal.id() else { return };
        let fresh = self.term_tools.owner != Some(id);
        self.term_tools.owner = Some(id);
        self.term_tools.input.update(cx, |q, c| {
            if fresh {
                q.set_value("", w, c)
            }
            q.focus(w, c);
            q.select_all(w, c)
        });
        self.search_terminal(cx);
        cx.notify()
    }
    pub(super) fn search_terminal(&mut self, cx: &mut Cx) {
        if !self.terminal_searching() {
            return;
        }
        let value = self.term_tools.input.read(cx).value().to_string();
        if let Some(term) = self.terminal.as_mut() {
            term.grid
                .search(term.parser.screen_mut(), &value, self.term_tools.case);
            cx.notify()
        }
    }
    pub(super) fn refresh_terminal_matches(&mut self, cx: &mut Cx) {
        if !self.terminal_searching() || self.term_tools.input.read(cx).value().is_empty() {
            return;
        }
        self.term_tools.revision += 1;
        let revision = self.term_tools.revision;
        cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(145))
                .await;
            let _ = weak.update(cx, |t, cx| {
                if t.term_tools.revision == revision {
                    t.search_terminal(cx)
                }
            });
        })
        .detach()
    }
    fn next_terminal_result(&mut self, up: bool, cx: &mut Cx) {
        if let Some(term) = self.terminal.as_mut() {
            term.grid.step(term.parser.screen_mut(), up);
            cx.notify()
        }
    }
    fn stop_terminal_search(&mut self, w: &mut Win, cx: &mut Cx) {
        self.term_tools.owner = None;
        self.term_tools
            .input
            .update(cx, |q, c| q.set_value("", w, c));
        w.focus(&self.term_focus, cx);
        cx.notify()
    }
    pub(super) fn copy_terminal(&mut self, _: &mut Win, cx: &mut Cx) {
        let Some(term) = self.terminal.as_mut() else {
            return;
        };
        let content = term
            .grid
            .selection(term.parser.screen_mut())
            .unwrap_or_else(|| term.parser.screen().contents());
        if !content.is_empty() {
            clipboard(content, cx);
            self.notify_success("Copied to clipboard", cx)
        }
    }
    pub(super) fn paste_terminal(&mut self, w: &mut Win, cx: &mut Cx) {
        if let Some(term) = self.terminal.as_mut()
            && let Some(text) = cx.read_from_clipboard().and_then(|c| c.text())
        {
            if text.len() <= 65536 {
                term.push(terminals::clean_paste(&text).as_bytes())
            } else {
                self.session.banner = Some("The terminal accepts up to 64 KB per paste.".into())
            }
        }
        w.focus(&self.term_focus, cx);
        cx.notify()
    }
    pub(super) fn terminal_key(&mut self, k: &Keystroke, w: &mut Win, cx: &mut Cx) -> bool {
        if self.panel != Some(Panel::Terminal) || self.menu.is_some() || self.modal.is_some() {
            return false;
        }
        let ctrl = k.modifiers.control;
        let shift = k.modifiers.shift;
        let key = k.key.as_str();
        let focused = self.term_focus.is_focused(w);
        if self.terminal_searching()
            && (self.term_tools.input.focus_handle(cx).is_focused(w) || focused)
        {
            match key {
                "escape" => self.stop_terminal_search(w, cx),
                "enter" if !focused => self.next_terminal_result(shift, cx),
                "f3" => self.next_terminal_result(shift, cx),
                "f" if ctrl && !shift => self.open_terminal_search(w, cx),
                _ => return self.term_shortcut(k, focused, w, cx),
            }
            return true;
        }
        self.term_shortcut(k, focused, w, cx)
    }
    fn term_shortcut(&mut self, k: &Keystroke, focused: bool, w: &mut Win, cx: &mut Cx) -> bool {
        if !focused {
            return false;
        }
        let ctrl = k.modifiers.control;
        let shift = k.modifiers.shift;
        let Some(term) = self.terminal.as_mut() else {
            return false;
        };
        match k.key.as_str() {
            "f" if ctrl && !shift => self.open_terminal_search(w, cx),
            "v" if ctrl => self.paste_terminal(w, cx),
            "c" if ctrl && (shift || term.grid.has_selection()) => self.copy_terminal(w, cx),
            "escape" if term.grid.has_selection() => {
                term.grid.clear_selection();
                cx.notify()
            }
            "pageup" | "pagedown" if shift && !ctrl => {
                let step = term.parser.screen().size().0.saturating_sub(1) as isize;
                term.scroll(if k.key == "pageup" { step } else { -step });
                cx.notify()
            }
            "home" | "end" if ctrl && shift => {
                term.parser.screen_mut().set_scrollback(if k.key == "home" {
                    usize::MAX
                } else {
                    0
                });
                cx.notify()
            }
            _ => return false,
        }
        true
    }
    pub(super) fn terminal_bar(&self, c: Colors, cx: &mut Cx) -> Div {
        let bar = row()
            .h(px(30.))
            .w_full()
            .flex_shrink_0()
            .text_size(px(11.5))
            .text_color(rgb(0xaaaaaf))
            .gap(px(5.));
        let Some(term) = self.terminal.as_ref() else {
            return bar;
        };
        if !self.terminal_searching() {
            return bar
                .child(icon("square-terminal", 13., 0x99999f))
                .child(label(format!("PowerShell · {}", term.cwd)).flex_1())
                .when(term.parser.screen().scrollback() > 0, |s| {
                    s.child(
                        tile("term-bottom", cx, |t, w, cx| {
                            if let Some(term) = t.terminal.as_mut() {
                                term.parser.screen_mut().set_scrollback(0)
                            }
                            w.focus(&t.term_focus, cx)
                        })
                        .gap(px(4.))
                        .px(px(6.))
                        .rounded(px(5.))
                        .bg(rgb(0x303031))
                        .child(icon("arrow-down", 13., 0xd5d5d8))
                        .child(tr("Latest")),
                    )
                });
        }
        let status = term.grid.status();
        let style = Colors {
            fg: 0xf3f3f4,
            subtle: 0xc2c2c7,
            muted: 0xaaaaaf,
            hover: 0x38383a,
            ..c
        };
        bar.child(
            row()
                .h(px(27.))
                .rounded(px(8.))
                .flex_1()
                .min_w_0()
                .gap(px(5.))
                .px(px(7.))
                .bg(rgb(c.raised))
                .text_color(rgb(c.fg))
                .child(
                    div().flex_1().min_w_0().child(
                        Input::new(&self.term_tools.input)
                            .appearance(false)
                            .bordered(false)
                            .aria_label(tr("Find in terminal")),
                    ),
                )
                .child(label(status).text_size(px(11.)).text_color(rgb(c.muted))),
        )
        .child(
            tile("term-case", cx, |t, _, cx| {
                t.term_tools.case = !t.term_tools.case;
                t.search_terminal(cx)
            })
            .size(px(24.))
            .justify_center()
            .rounded(px(5.))
            .text_color(rgb(0xe1e1e3))
            .text_size(px(12.))
            .child("Aa")
            .when(self.term_tools.case, |v| v.bg(rgb(0x414142)))
            .tooltip_show_delay(std::time::Duration::from_millis(200))
            .tooltip(move |w, cx| fast_tooltip(tr("Match case"), None, c, c.bg == 0xffffff, w, cx)),
        )
        .child(button(
            "term-prev",
            "chevron-up",
            "Previous  Shift+Enter",
            style,
            cx,
            |t, _, cx| t.next_terminal_result(true, cx),
        ))
        .child(button(
            "term-next",
            "chevron-down",
            "Next  Enter",
            style,
            cx,
            |t, _, cx| t.next_terminal_result(false, cx),
        ))
        .child(button(
            "term-find-close",
            "x",
            "Close  Esc",
            style,
            cx,
            Self::stop_terminal_search,
        ))
    }

    pub(super) fn terminal_selection(&self, metric: Metrics, cx: &mut Cx) -> AnyElement {
        let rect = self.term_tools.rect.clone();
        let weak = cx.weak_entity();
        let id = self.terminal.id();
        canvas(
            move |bounds, w, _| {
                rect.set(Some((bounds.origin, metric)));
                w.insert_hitbox(bounds, HitboxBehavior::Normal)
            },
            move |bounds, hit, w, _| {
                let locate = move |p: Point<Pixels>, nearest: bool| {
                    let row = f32::from(p.y - bounds.origin.y) / metric.line;
                    let col = f32::from(p.x - bounds.origin.x) / metric.cell;
                    (
                        row.floor() as u16,
                        if nearest { col.round() } else { col.floor() } as u16,
                    )
                };
                let down = weak.clone();
                w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                    if !phase.bubble()
                        || !hit.is_hovered(w)
                        || !matches!(e.button, MouseButton::Left | MouseButton::Right)
                    {
                        return;
                    }
                    let _ = down.update(cx, |t, cx| {
                        if t.panel != Some(Panel::Terminal)
                            || t.terminal.id() != id
                            || t.modal.is_some()
                        {
                            return;
                        }
                        w.focus(&t.term_focus, cx);
                        if e.button == MouseButton::Right {
                            t.click_xy = (e.position.x.into(), e.position.y.into());
                            t.popup(Menu::Terminal)
                        } else if let Some(term) = t.terminal.as_mut() {
                            let (r, c) = locate(e.position, e.click_count == 1);
                            term.grid.press(
                                term.parser.screen(),
                                r,
                                c,
                                e.click_count,
                                e.modifiers.shift,
                            )
                        }
                        cx.stop_propagation();
                        w.prevent_default();
                        cx.notify()
                    });
                });
                let drag = weak.clone();
                w.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if !phase.capture() || e.pressed_button != Some(MouseButton::Left) {
                        return;
                    }
                    let _ = drag.update(cx, |t, cx| {
                        if t.terminal.id() != id
                            || t.panel != Some(Panel::Terminal)
                            || t.modal.is_some()
                        {
                            return;
                        }
                        if let Some(term) = t.terminal.as_mut()
                            && term.grid.dragging()
                        {
                            let (r, c) = locate(e.position, true);
                            term.grid.drag(term.parser.screen(), r, c, false);
                            cx.stop_propagation();
                            cx.notify()
                        }
                    });
                });
                w.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if !phase.capture() || e.button != MouseButton::Left {
                        return;
                    }
                    let _ = weak.update(cx, |t, cx| {
                        if t.terminal.id() != id
                            || t.panel != Some(Panel::Terminal)
                            || t.modal.is_some()
                        {
                            return;
                        }
                        if let Some(term) = t.terminal.as_mut()
                            && term.grid.dragging()
                        {
                            let (r, c) = locate(e.position, true);
                            term.grid.drag(term.parser.screen(), r, c, true);
                            cx.stop_propagation();
                            cx.notify()
                        }
                    });
                });
            },
        )
        .absolute()
        .inset_0()
        .size_full()
        .into_any_element()
    }
    #[cfg(debug_assertions)]
    pub(super) fn demo_terminal(&mut self, w: &mut Win, cx: &mut Cx) {
        self.new_chat(r"D:\CodexRust\app".into(), w, cx);
        self.open_panel(Panel::Terminal, w, cx);
        if let Some(term) = self.terminal.as_mut() {
            term.push(b"Write-Output 'Codex Rust'; Write-Output (6 * 7)\r")
        }
        self.open_terminal_search(w, cx);
        self.term_tools
            .input
            .update(cx, |q, c| q.set_value("Rust", w, c));
        self.search_terminal(cx)
    }
}
