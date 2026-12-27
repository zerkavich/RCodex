//! Native review layer for a snapshot of the visible WebView2 page. Using a
//! frozen frame means the rendered area always matches the one in the draft.
use super::*;
use crate::browser::{
    Intent, Pending,
    markup::{self, MAX_MARKS, Note, Region},
};
use std::sync::Arc;
type UnitPoint = (f32, f32);
const PIN: u32 = 0x2469e9;
pub(super) struct Overlay {
    source: Pending,
    frame: Arc<gpui::Image>,
    size: (u32, u32),
    pub(super) notes: Vec<Note>,
    pub(super) edit: Option<(Option<usize>, Region)>,
    drag: Option<(UnitPoint, UnitPoint)>,
    pub(super) paused: bool,
    confirm: bool,
    rendering: bool,
    error: Option<String>,
}
#[derive(Clone, Copy)]
struct Surface {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
impl Surface {
    fn fit(dim: (u32, u32), viewport: (f32, f32), width: f32, top: f32) -> Self {
        let (w, h) = ((width - 1.).max(1.), (viewport.1 - top).max(1.));
        let k = (w / dim.0 as f32).min(h / dim.1 as f32);
        let (a, b) = (dim.0 as f32 * k, dim.1 as f32 * k);
        Self {
            x: viewport.0 - w + (w - a) / 2.,
            y: top + (h - b) / 2.,
            w: a,
            h: b,
        }
    }
    fn point(self, p: Point<Pixels>) -> UnitPoint {
        (
            ((f32::from(p.x) - self.x) / self.w).clamp(0., 1.),
            ((f32::from(p.y) - self.y) / self.h).clamp(0., 1.),
        )
    }
    fn at(self, r: Region) -> UnitPoint {
        (self.w * r.x, self.h * r.y)
    }
    fn drag(self, (start, end): (UnitPoint, UnitPoint)) -> Region {
        Region::between(start, end, (self.w, self.h))
    }
}
impl Desktop {
    pub(super) fn current_annotation(&self) -> bool {
        self.annotation.as_ref().is_some_and(|o| {
            o.source.thread == self.session.active
                && self.panel == Some(Panel::Browser)
                && self
                    .browser
                    .current()
                    .is_some_and(|tab| tab.id == o.source.id)
        })
    }
    pub(super) fn sync_annotation(&mut self) {
        if let Some(o) = &self.annotation {
            if o.source.thread != self.session.active
                || !self.browser.tabs.iter().any(|t| t.id == o.source.id)
            {
                self.annotation = None
            } else if !self.current_annotation()
                && let Some(state) = self.annotation.as_mut()
            {
                state.drag = None;
                state.paused = false
            }
        }
    }
    pub(super) fn toggle_annotation(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.current_annotation() {
            if self.annotation.as_ref().is_some_and(|a| a.paused) {
                self.resume_annotation(w, cx)
            } else {
                self.exit_annotation(false, w, cx)
            }
        } else if let Some(o) = &self.annotation
            && (!o.notes.is_empty() || o.edit.is_some())
        {
            if let Some(i) = self.browser.tabs.iter().position(|t| t.id == o.source.id) {
                self.browser.select(i);
                self.reveal_tab(w, cx);
                w.focus(&self.focus, cx);
                self.sync_url(w, cx)
            }
        } else {
            self.annotation = None;
            self.begin_web_tool(Intent::Annotate, w, cx)
        }
    }
    pub(super) fn start_annotation(
        &mut self,
        source: Pending,
        data: Vec<u8>,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        let Some(size) = markup::dimensions(&data) else {
            self.session.banner = Some("This page snapshot is too large to annotate.".into());
            return;
        };
        if let Some(page) = self.browser.view() {
            page.focus_parent()
        }
        self.annotation = Some(Overlay {
            source,
            frame: Arc::new(gpui::Image::from_bytes(ImageFormat::Png, data)),
            size,
            notes: vec![],
            edit: None,
            drag: None,
            paused: false,
            confirm: false,
            rendering: false,
            error: None,
        });
        self.browser.hide();
        self.complete.close();
        self.motion.drawer_open = false;
        w.focus(&self.focus, cx);
        cx.notify()
    }
    pub(super) fn resume_annotation(&mut self, w: &mut Win, cx: &mut Cx) {
        if !self.current_annotation() {
            return;
        }
        let Some(o) = &mut self.annotation else {
            return;
        };
        if !o.paused {
            return;
        }
        o.paused = false;
        if let Some(page) = self.browser.view() {
            page.focus_parent()
        }
        if o.notes.is_empty()
            && self
                .browser
                .current()
                .is_some_and(|t| t.url == o.source.url && !t.loading)
        {
            // After scrolling with Space, acquire the new viewport only when
            // doing so cannot move a previously saved comment.
            self.annotation = None;
            self.begin_web_tool(Intent::Annotate, w, cx)
        } else {
            w.focus(&self.focus, cx);
            cx.notify()
        }
    }
    pub(super) fn exit_annotation(&mut self, force: bool, w: &mut Win, cx: &mut Cx) {
        let Some(o) = self.annotation.as_mut() else {
            return;
        };
        if !force
            && (!o.notes.is_empty()
                || o.edit.is_some() && !self.comment.read(cx).value().trim().is_empty())
        {
            o.confirm = true;
            o.paused = false;
            o.drag = None;
            w.focus(&self.focus, cx);
            cx.notify();
            return;
        }
        self.annotation = None;
        self.comment.update(cx, |s, c| s.set_value("", w, c));
        w.focus(&self.focus, cx);
        cx.notify()
    }
    pub(super) fn annotation_key(&mut self, k: &Keystroke, w: &mut Win, cx: &mut Cx) -> bool {
        if !self.current_annotation() || self.modal.is_some() || self.menu.is_some() {
            return false;
        }
        let Some(o) = self.annotation.as_mut() else {
            return false;
        };
        let key = k.key.as_str();
        let ctrl = k.modifiers.control;
        if key == "escape" {
            if o.confirm {
                o.confirm = false
            } else if o.edit.is_some() || o.drag.is_some() {
                o.edit = None;
                o.drag = None;
                w.focus(&self.focus, cx)
            } else {
                self.exit_annotation(false, w, cx)
            }
            return true;
        }
        if self.comment.focus_handle(cx).is_focused(w) && o.edit.is_some() && !o.confirm {
            if key == "enter" && !k.modifiers.shift && !self.comment.read(cx).is_composing() {
                self.save_comment(w, cx);
                return true;
            }
            return false;
        }
        if !self.focus.is_focused(w) || o.confirm || o.rendering {
            return false;
        }
        if key == "space" && !ctrl && !k.modifiers.alt && o.drag.is_none() && o.edit.is_none() {
            o.paused = true;
            return true;
        }
        if ctrl && key == "z" && o.edit.is_none() {
            o.notes.pop();
            return true;
        }
        if ctrl && key == "enter" && o.edit.is_none() {
            self.add_annotations(w, cx);
            return true;
        }
        false
    }
    pub(super) fn edit_comment(
        &mut self,
        idx: Option<usize>,
        rect: Region,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        let Some(o) = &mut self.annotation else {
            return;
        };
        if o.rendering || o.confirm || o.paused {
            return;
        }
        if idx.is_none() && o.notes.len() >= MAX_MARKS {
            o.error = Some("Add these comments to chat before marking more.".into());
            cx.notify();
            return;
        }
        o.edit = Some((idx, rect));
        o.drag = None;
        o.error = None;
        let text = idx
            .and_then(|i| o.notes.get(i))
            .map(|n| n.text.clone())
            .unwrap_or_default();
        self.comment.update(cx, |s, c| {
            let n = text.len();
            s.set_value(text, w, c);
            s.set_selected_range(n..n, c);
            s.focus(w, c)
        });
        cx.notify()
    }
    fn finish_annotation_drag(
        &mut self,
        pos: Point<Pixels>,
        bounds: Surface,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        let Some((a, _)) = self.annotation.as_mut().and_then(|o| o.drag.take()) else {
            return;
        };
        self.edit_comment(None, bounds.drag((a, bounds.point(pos))), w, cx)
    }
    pub(super) fn save_comment(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some(o) = self.annotation.as_mut() else {
            return;
        };
        let Some((idx, area)) = o.edit else { return };
        let text = self.comment.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        if text.chars().count() > 4000 {
            o.error = Some("Keep this comment under 4,000 characters.".to_owned());
            cx.notify();
            return;
        }
        let note = Note { area, text };
        if let Some(i) = idx {
            if let Some(n) = o.notes.get_mut(i) {
                *n = note
            }
        } else {
            o.notes.push(note)
        }
        o.edit = None;
        o.error = None;
        w.focus(&self.focus, cx);
        cx.notify()
    }
    fn cancel_comment(&mut self, w: &mut Win, cx: &mut Cx) {
        if let Some(o) = &mut self.annotation {
            o.edit = None;
            o.error = None
        }
        w.focus(&self.focus, cx);
        cx.notify()
    }
    fn delete_comment(&mut self, w: &mut Win, cx: &mut Cx) {
        if let Some(o) = &mut self.annotation
            && let Some((Some(i), _)) = o.edit
            && i < o.notes.len()
        {
            o.notes.remove(i);
        }
        self.cancel_comment(w, cx)
    }
    pub(super) fn add_annotations(&mut self, w: &mut Win, cx: &mut Cx) {
        if !self.current_annotation() {
            return;
        }
        let Some(o) = &mut self.annotation else {
            return;
        };
        if o.rendering || o.edit.is_some() || o.confirm || o.paused {
            return;
        }
        let Some(text) = markup::describe(&o.source.url, o.size, &o.notes) else {
            return;
        };
        let token = o.source.token.clone();
        let notes = o.notes.clone();
        let frame = o.frame.clone();
        o.rendering = true;
        o.error = None;
        cx.notify();
        cx.spawn_in(w, async move |weak, ctx| {
            let data = ctx
                .background_executor()
                .spawn(async move { markup::draw(&frame.bytes, &notes) })
                .await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                let valid = t.current_annotation();
                let Some(o) = t.annotation.as_mut().filter(|o| o.source.token == token) else {
                    return;
                };
                o.rendering = false;
                cx.notify();
                if !valid || t.modal.is_some() || t.menu.is_some() || o.confirm {
                    return;
                }
                let result = data.and_then(|d| {
                    media::clipboard_file(&gpui::Image::from_bytes(ImageFormat::Png, d))
                        .map_err(|e| e.to_string())
                });
                match result {
                    Ok(path) => {
                        t.attach(&[path]);
                        let chat = t.session.chat_mut();
                        if !chat.draft.text.is_empty() {
                            chat.draft.text.push_str("\n\n")
                        }
                        chat.draft.text.push_str(&text);
                        chat.draft.text.push('\n');
                        chat.draft_version += 1;
                        t.exit_annotation(true, w, cx);
                        t.sync_editor(w, cx);
                        t.return_from_web(w, cx)
                    }
                    Err(msg) => o.error = Some(msg),
                }
            });
        })
        .detach()
    }
}

fn rectangle(rect: Region, area: Surface) -> Div {
    let (x, y) = area.at(rect);
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px((rect.right - rect.x) * area.w))
        .h(px((rect.bottom - rect.y) * area.h))
        .border_2()
        .border_color(rgb(PIN))
        .bg(rgba(0x2469e91a))
        .rounded(px(3.))
}
fn pin(number: usize) -> Div {
    row()
        .size(px(25.))
        .justify_center()
        .rounded_full()
        .border_2()
        .border_color(rgb(0xffffff))
        .bg(rgb(PIN))
        .text_color(rgb(0xffffff))
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(12.5))
        .shadow_sm()
        .child(number.to_string())
}
impl Desktop {
    pub(super) fn annotation_layer(&self, width: f32, top: f32, cx: &mut Cx) -> Option<Tile> {
        let o = self.annotation.as_ref()?;
        if !self.current_annotation() || o.paused || width < 160. {
            return None;
        }
        let bounds = Surface::fit(o.size, self.last_bounds, width, top);
        let c = self.colors();
        let n = o.notes.len();
        let mut layer = div()
            .id("annotation-sheet")
            .absolute()
            .left(px(bounds.x))
            .top(px(bounds.y))
            .w(px(bounds.w))
            .h(px(bounds.h))
            .overflow_hidden()
            .occlude()
            .bg(rgb(c.bg))
            .child(
                img(o.frame.clone())
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            )
            .child(
                div()
                    .id("annotation-drag")
                    .absolute()
                    .inset_0()
                    .cursor_crosshair()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |t, e: &MouseDownEvent, w, cx| {
                            let Some(state) = t.annotation.as_mut() else {
                                return;
                            };
                            cx.stop_propagation();
                            w.prevent_default();
                            if state.rendering || state.confirm {
                                return;
                            }
                            if state.edit.is_some() {
                                if t.comment.read(cx).value().trim().is_empty() {
                                    t.cancel_comment(w, cx)
                                } else {
                                    t.save_comment(w, cx)
                                }
                                return;
                            }
                            let p = bounds.point(e.position);
                            state.drag = Some((p, p));
                            state.error = None;
                            w.focus(&t.focus, cx);
                            cx.notify()
                        }),
                    )
                    .on_mouse_move(cx.listener(move |t, e: &MouseMoveEvent, _, cx| {
                        if let Some(s) = &mut t.annotation
                            && let Some((a, _)) = s.drag
                        {
                            s.drag = (e.pressed_button == Some(MouseButton::Left))
                                .then_some((a, bounds.point(e.position)));
                            cx.notify()
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |t, e: &MouseUpEvent, w, cx| {
                            t.finish_annotation_drag(e.position, bounds, w, cx)
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(move |t, e: &MouseUpEvent, w, cx| {
                            t.finish_annotation_drag(e.position, bounds, w, cx)
                        }),
                    ),
            );
        for (i, note) in o.notes.iter().enumerate() {
            if o.edit.is_some_and(|v| v.0 == Some(i)) {
                continue;
            }
            let r = note.area;
            let (x, y) = bounds.at(r);
            let message = one_line(&note.text, 130);
            if !r.point() {
                layer = layer.child(rectangle(r, bounds))
            }
            layer = layer.child(
                tile(("comment-pin", i), cx, move |t, w, cx| {
                    if t.annotation.as_ref().is_some_and(|v| v.edit.is_none()) {
                        t.edit_comment(Some(i), r, w, cx)
                    }
                })
                .absolute()
                .top(px((y - 12.).clamp(0., (bounds.h - 26.).max(0.))))
                .left(px((x - 12.).clamp(0., (bounds.w - 26.).max(0.))))
                .child(pin(i + 1))
                .tooltip_show_delay(std::time::Duration::from_millis(200))
                .tooltip(move |w, cx| fast_tooltip(message.clone(), Some(340.), c, c.bg == 0xffffff, w, cx)),
            )
        }
        if let Some(pair) = o.drag {
            let r = bounds.drag(pair);
            if !r.point() {
                layer = layer.child(rectangle(r, bounds))
            }
        }
        if let Some((idx, r)) = o.edit {
            let (x, y) = bounds.at(r);
            let comment_w = 310f32.min((bounds.w - 16.).max(144.));
            let left = (x - 20.).clamp(6., (bounds.w - comment_w - 6.).max(6.));
            let top = if y + 214. < bounds.h {
                y + 18.
            } else {
                (y - 183.).max(8.)
            };
            if !r.point() {
                layer = layer.child(rectangle(r, bounds))
            }
            layer = layer.child(
                pin(idx.unwrap_or(n) + 1)
                    .absolute()
                    .left(px((x - 12.).clamp(0., (bounds.w - 26.).max(0.))))
                    .top(px((y - 12.).clamp(0., (bounds.h - 26.).max(0.)))),
            );
            let empty = self.comment.read(cx).value().trim().is_empty();
            let editor = col()
                .id("browser-comment")
                .absolute()
                .occlude()
                .left(px(left))
                .top(px(top))
                .w(px(comment_w))
                .rounded(px(17.))
                .bg(rgb(c.pop))
                .border_1()
                .border_color(rgb(c.badge))
                .shadow_lg()
                .gap(px(9.))
                .p(px(10.))
                .child(
                    div().px(px(3.)).child(
                        Textarea::new(&self.comment)
                            .appearance(false)
                            .bordered(false)
                            .aria_label(tr("Add a comment"))
                            .text_size(px(14.))
                            .line_height(px(20.)),
                    ),
                )
                .child(
                    row()
                        .gap(px(6.))
                        .when(idx.is_some(), |s| {
                            s.child(button(
                                "comment-delete",
                                "trash",
                                "Delete",
                                c,
                                cx,
                                Self::delete_comment,
                            ))
                        })
                        .child(space())
                        .child(
                            tile("comment-back", cx, Self::cancel_comment)
                                .h(px(28.))
                                .rounded_full()
                                .px(px(10.))
                                .text_size(px(13.))
                                .text_color(rgb(c.subtle))
                                .hover(move |s| s.bg(rgb(c.raised)))
                                .child(tr("Cancel")),
                        )
                        .child(
                            pill(
                                "comment-save",
                                if idx.is_some() { "Save" } else { "Add" },
                                true,
                                c,
                                cx,
                                Self::save_comment,
                            )
                            .h(px(29.))
                            .opacity(if empty { 0.4 } else { 1. }),
                        ),
                );
            if !o.confirm {
                layer = layer.child(editor)
            }
        }
        if o.edit.is_none() && o.drag.is_none() && !o.confirm {
            let mut bar = row()
                .id("annotating")
                .gap(px(5.))
                .rounded_full()
                .p(px(5.))
                .bg(rgb(c.pop))
                .shadow_lg()
                .occlude()
                .border_1()
                .border_color(rgb(c.badge))
                .text_size(px(12.5))
                .child(div().size(px(7.)).ml(px(9.)).rounded_full().bg(rgb(PIN)))
                .child(
                    label(if n == 0 {
                        "Annotating".to_owned()
                    } else {
                        format!("Annotating · {n}")
                    })
                    .mr(px(4.)),
                );
            if n > 0 {
                bar = bar.child(
                    button(
                        "comment-undo",
                        "undo-2",
                        "Undo last comment  Ctrl+Z",
                        c,
                        cx,
                        |t, _, _| {
                            if let Some(s) = &mut t.annotation
                                && !s.rendering
                            {
                                s.notes.pop();
                            }
                        },
                    )
                    .rounded_full(),
                );
            }
            bar = bar.child(
                button(
                    "stop-comments",
                    "x",
                    "Exit annotation mode  Esc",
                    c,
                    cx,
                    |t, w, cx| t.exit_annotation(false, w, cx),
                )
                .rounded_full(),
            );
            if n > 0 {
                bar = bar.child(
                    pill(
                        "comments-to-chat",
                        if o.rendering {
                            "Adding…"
                        } else if bounds.w < 342. {
                            "Add"
                        } else {
                            "Add to chat"
                        },
                        true,
                        c,
                        cx,
                        Self::add_annotations,
                    )
                    .h(px(29.))
                    .px(px(11.)),
                )
            }
            let mut toolbar = col()
                .absolute()
                .bottom(px(17.))
                .left_0()
                .right_0()
                .items_center()
                .gap(px(5.));
            if n == 0 && bounds.h >= 180. {
                toolbar = toolbar.child(
                    label(if bounds.w > 460. {
                        "Click to comment or drag to select an area. Hold Space to browse."
                    } else {
                        "Click to comment or drag to select an area."
                    })
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .max_w(px(bounds.w - 14.))
                    .py(px(4.))
                    .px(px(10.))
                    .rounded_full()
                    .bg(rgb(c.pop))
                    .text_color(rgb(c.subtle))
                    .shadow_md(),
                )
            }
            layer = layer.child(toolbar.child(bar))
        }
        if o.confirm {
            layer = layer.child(
                row()
                    .id("confirm-discard")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .justify_center()
                    .bg(rgba(0x00000055))
                    .child(
                        col()
                            .p(px(15.))
                            .gap(px(14.))
                            .rounded(px(18.))
                            .bg(rgb(c.pop))
                            .shadow_lg()
                            .child(label(tr("Discard annotations?")).font_weight(FontWeight::MEDIUM))
                            .child(
                                row()
                                    .justify_end()
                                    .gap(px(8.))
                                    .child(pill(
                                        "back-to-annotation",
                                        "Cancel",
                                        false,
                                        c,
                                        cx,
                                        |t, w, cx| {
                                            if let Some(s) = &mut t.annotation {
                                                s.confirm = false;
                                                if s.edit.is_some() {
                                                    t.comment.update(cx, |f, c| f.focus(w, c))
                                                }
                                            }
                                        },
                                    ))
                                    .child(pill(
                                        "discard-annotations",
                                        "Discard",
                                        true,
                                        c,
                                        cx,
                                        |t, w, cx| t.exit_annotation(true, w, cx),
                                    )),
                            ),
                    ),
            )
        }
        if let Some(msg) = &o.error {
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(16.))
                    .top(px(14.))
                    .right(px(16.))
                    .p(px(10.))
                    .bg(rgb(c.pop))
                    .text_color(rgb(c.bad))
                    .rounded(px(11.))
                    .child(tr(msg).to_owned()),
            )
        }
        Some(layer)
    }
}
#[cfg(test)]
mod tests {
    use super::{Surface, point, px};
    #[test]
    fn resized_page_letterboxes_and_keeps_pin_locations() {
        let s = Surface::fit((1920, 1080), (1200., 900.), 640., 131.);
        assert!((s.x - 561.).abs() < 0.01);
        assert!(s.y > 131.);
        let (u, v) = s.point(point(px(s.x + s.w * 0.25), px(s.y + s.h * 0.75)));
        assert!((u - 0.25).abs() < 0.0001 && (v - 0.75).abs() < 0.0001);
        assert_eq!(s.point(point(px(100.), px(1200.))), (0., 1.));
    }
}
