//! Edit a completed text prompt in place. Only the explicit Send action
//! requests a new branch. The active composer's text and files stay untouched.
use super::*;
#[cfg(debug_assertions)]
use crate::model::Role;
use gpui_component::Sizable;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, PartialEq)]
struct Target {
    slot: String,
    id: String,
    original: String,
}
pub(super) struct Revision {
    pub(super) input: Entity<TextareaState>,
    active: Option<Target>,
    sending: bool,
}
impl Revision {
    pub(super) fn new(w: &mut Win, cx: &mut Cx) -> Self {
        Self {
            input: cx.new(|cx| {
                TextareaState::new(w, cx)
                    .auto_grow(2, 9)
                    .placeholder(tr("Edit message"))
                    .submit_on_enter(false)
            }),
            active: None,
            sending: false,
        }
    }
    pub(super) fn visible(&self) -> bool {
        self.active.is_some()
    }
}
pub(super) const MAX_LINES: usize = 16;
const MAX_CHARS: usize = 1200;
/// Bound the text we shape for measuring a large paste. Never split a grapheme.
fn sample(source: &str) -> &str {
    let mut lines = 0;
    for (count, (pos, ch)) in source.grapheme_indices(true).enumerate() {
        if matches!(ch, "\n" | "\r\n") {
            lines += 1
        }
        if count >= MAX_CHARS || lines >= MAX_LINES {
            return &source[..pos];
        }
    }
    source
}
/// Count wrapped visual lines of `source` (capped for large pastes) using the window's cached text shaper.
pub(super) fn wrapped_line_count(
    source: &str,
    width: f32,
    size: f32,
    family: SharedString,
    w: &Win,
) -> usize {
    if source.is_empty() {
        return 0;
    }
    let mut end = source.len();
    if source.len() > 24_000 {
        end = 24_000;
        while end > 0 && !source.is_char_boundary(end) {
            end -= 1;
        }
    }
    let slice = &source[..end];
    let run = TextRun {
        len: slice.len(),
        font: font(family),
        color: rgb(0xffffff).into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let Ok(rows) = w.text_system().shape_text(
        slice.to_owned().into(),
        px(size),
        &[run],
        Some(px(width.max(30.))),
        Some(400),
    ) else {
        return MAX_LINES;
    };
    rows.iter()
        .map(|line| line.wrap_boundaries.len() + 1)
        .sum::<usize>()
        .max(1)
}

pub(super) fn excerpt<'a>(
    source: &'a str,
    width: f32,
    size: f32,
    family: SharedString,
    w: &Win,
) -> Option<&'a str> {
    if source.is_empty() {
        return None;
    }
    let preview = sample(source);
    let cacheable = source.len() <= 8192;
    let key = cacheable.then(|| {
        (
            width.max(30.).to_bits(),
            size.to_bits(),
            family.clone(),
            preview.to_owned(),
            source.len() > preview.len() && !source[preview.len()..].trim().is_empty(),
        )
    });
    thread_local! {
        static CACHE: std::cell::RefCell<
            std::collections::HashMap<(u32, u32, SharedString, String, bool), Option<usize>>,
        > = std::cell::RefCell::new(std::collections::HashMap::new());
    }
    if let Some(ref k) = key
        && let Some(cached) = CACHE.with(|c| c.borrow().get(k).copied())
    {
        return cached.and_then(|end| source.get(..end));
    }
    let result = compute_excerpt(source, preview, width, size, family, w);
    if let Some(k) = key {
        let len = result.map(|s| s.len());
        CACHE.with(|c| {
            let mut map = c.borrow_mut();
            if map.len() >= 192 {
                map.clear();
            }
            map.insert(k, len);
        });
    }
    result
}

fn compute_excerpt<'a>(
    source: &'a str,
    preview: &'a str,
    width: f32,
    size: f32,
    family: SharedString,
    w: &Win,
) -> Option<&'a str> {
    // Measure wrapped rows, not newline count. This is cached by the same
    // window text system that lays out the selectable text below.
    let run = TextRun {
        len: preview.len(),
        font: font(family.clone()),
        color: rgb(0xffffff).into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let rows = w
        .text_system()
        .shape_text(
            preview.to_owned().into(),
            px(size),
            &[run],
            Some(px(width.max(30.))),
            Some(MAX_LINES + 2),
        )
        .ok()?;
    // Collect the starts of physical lines using actual glyph boundaries.
    // Cropping by height alone can leave a sliver of an extra row at 125% DPI.
    let mut shown = 0usize;
    let mut begin = 0usize;
    for line in &rows {
        let count = line.wrap_boundaries.len() + 1;
        if shown + count >= MAX_LINES {
            let stop = if let Some(edge) = line.wrap_boundaries.get(MAX_LINES - shown - 1) {
                let run = line.unwrapped_layout.runs.get(edge.run_ix)?;
                run.glyphs.get(edge.glyph_ix)?.index
            } else {
                line.len()
            };
            let end = begin + stop;
            if source.get(end..)?.trim().is_empty() {
                return None;
            }
            let visible = source.get(..end)?.trim_end_matches(|c: char| {
                c.is_whitespace() || matches!(c, '.' | '…' | ',' | ';' | ':' | '-')
            });
            let mut last = visible;
            let row_start = visible.rfind('\n').map_or(0, |i| i + 1).min(visible.len());
            // Keep the ellipsis beside the final word. Trim one grapheme at
            // a time only if it would move to an extra line.
            for _ in 0..5 {
                let trial = format!("{}…", &last[row_start.min(last.len())..]);
                let run = TextRun {
                    len: trial.len(),
                    font: font(family.clone()),
                    color: rgb(0xffffff).into(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let test = w
                    .text_system()
                    .shape_text(
                        trial.into(),
                        px(size),
                        &[run],
                        Some(px(width.max(30.))),
                        None,
                    )
                    .ok()?;
                if test.first()?.wrap_boundaries.len() < MAX_LINES.saturating_sub(shown) {
                    break;
                }
                let tail = last.grapheme_indices(true).next_back()?.0;
                last = last[..tail].trim_end();
            }
            return Some(last);
        }
        shown += count;
        begin += line.len() + 1
    }
    (!source[preview.len()..].trim().is_empty()).then(|| preview.trim_end())
}

impl Desktop {
    pub(super) fn bind_revision(&self, w: &mut Win, cx: &mut Cx) {
        cx.subscribe_in(
            &self.revision.input,
            w,
            |t, field, event: &InputEvent, w, cx| {
                if !t.revision.visible() {
                    return;
                }
                match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter {
                        secondary: true, ..
                    } if t.menu.is_none()
                        && t.modal.is_none()
                        && field.focus_handle(cx).is_focused(w) =>
                    {
                        if let Some(target) = t.revision.active.clone() {
                            t.send_revision(&target, cx)
                        }
                    }
                    _ => {}
                }
            },
        )
        .detach()
    }
    pub(super) fn begin_revision(&mut self, id: &str, w: &mut Win, cx: &mut Cx) {
        let Some(m) = self.chat().messages.iter().find(|m| m.id == id) else {
            return;
        };
        if !self.session.editable_message(m)
            || self.revision.visible()
            || self.session.pending_branch()
        {
            return;
        }
        let original = m.text.clone();
        self.revision.active = Some(Target {
            slot: self.chat().draft_id.clone(),
            id: id.to_string(),
            original: original.clone(),
        });
        self.revision.sending = false;
        self.revision.input.update(cx, |s, c| {
            let end = original.len();
            s.set_value(original, w, c);
            s.set_selected_range(end..end, c);
            s.focus(w, c)
        });
        cx.notify()
    }
    pub(super) fn update_revision(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some(target) = self.revision.active.as_ref() else {
            return;
        };
        if target.slot != self.chat().draft_id
            || !self.chat().messages.iter().any(|m| m.id == target.id)
        {
            self.clear_revision(w, cx);
            return;
        }
        if !self.session.pending_branch() {
            self.revision.sending = false
        }
    }
    pub(super) fn clear_revision(&mut self, w: &mut Win, cx: &mut Cx) {
        self.revision.active = None;
        self.revision.sending = false;
        let focus = self.revision.input.focus_handle(cx).is_focused(w);
        self.revision.input.update(cx, |s, c| s.set_value("", w, c));
        if focus {
            self.focus_editor(w, cx)
        }
        cx.notify()
    }
    pub(super) fn revision_key(&mut self, key: &str, w: &mut Win, cx: &mut Cx) -> bool {
        if key != "escape"
            || !self.revision.visible()
            || !self.revision.input.focus_handle(cx).is_focused(w)
        {
            return false;
        }
        if !self.revision.sending {
            self.clear_revision(w, cx)
        }
        true
    }
    fn send_revision(&mut self, target: &Target, cx: &mut Cx) {
        if self.revision.active.as_ref() != Some(target)
            || self.revision.sending
            || self.session.pending_branch()
        {
            return;
        }
        let value = self.revision.input.read(cx).value();
        if value.trim().is_empty() || value.trim() == target.original.trim() {
            return;
        }
        if self
            .session
            .send_edit(&target.slot, &target.id, &target.original, &value)
        {
            self.revision.sending = true
        } else {
            self.session.banner =
                Some("This chat changed or is unavailable. Copy the edited text to keep it.".into())
        }
        cx.notify()
    }
    pub(super) fn revision_view(&self, m: &Message, width: f32, cx: &mut Cx) -> Option<Div> {
        let target = self.revision.active.as_ref()?;
        if m.id != target.id || target.slot != self.chat().draft_id {
            return None;
        }
        let c = self.colors();
        let waiting = self.revision.sending;
        let value = self.revision.input.read(cx).value();
        let can = !waiting
            && !self.session.pending_branch()
            && self.session.editable_message(m)
            && m.text == target.original
            && !value.trim().is_empty()
            && value.trim() != target.original.trim();
        let copy = target.clone();
        let cancel = target.clone();
        let send = target.clone();
        let msg = if waiting {
            "Creating a new chat…"
        } else if self.chat().access == Access::ReadOnly || self.prefs().default_read_only {
            "Sends in a new, read-only chat."
        } else {
            "Sends in a new chat with default permissions."
        };
        let buttons = row()
            .gap(px(6.))
            .flex_shrink_0()
            .child(button(
                "copy-revision",
                "copy",
                "Copy edited text",
                c,
                cx,
                move |t, _, cx| {
                    if t.revision.active.as_ref() == Some(&copy) {
                        clipboard(t.revision.input.read(cx).value().to_string(), cx)
                    }
                },
            ))
            .child(
                pill(
                    "discard-revision",
                    "Cancel",
                    false,
                    c,
                    cx,
                    move |t, w, cx| {
                        if t.revision.active.as_ref() == Some(&cancel) && !t.revision.sending {
                            t.clear_revision(w, cx);
                            t.focus_editor(w, cx)
                        }
                    },
                )
                .h(px(29.))
                .opacity(if waiting { 0.45 } else { 1. }),
            )
            .child(
                pill("send-revision", tr("Send"), true, c, cx, move |t, _, cx| {
                    if can {
                        t.send_revision(&send, cx)
                    }
                })
                .h(px(29.))
                .tooltip_show_delay(std::time::Duration::from_millis(200))
                .tooltip(move |w, cx| fast_tooltip(tr("Send in new chat  Ctrl+Enter"), None, c, c.bg == 0xffffff, w, cx))
                .opacity(if can { 1. } else { 0.45 }),
            );
        let note = div()
            .text_size(px(11.5))
            .line_height(px(16.))
            .text_color(rgb(c.muted))
            .child(msg);
        let footer = if width < 475. {
            col()
                .w_full()
                .gap(px(7.))
                .child(note)
                .child(row().w_full().justify_end().child(buttons))
        } else {
            row()
                .w_full()
                .gap(px(8.))
                .child(note.flex_1())
                .child(buttons)
        };
        Some(
            col()
                .w(px(width))
                .flex_shrink_0()
                .mb(px(17.))
                .p(px(12.))
                .gap(px(11.))
                .rounded(px(19.))
                .bg(rgb(c.pop))
                .border_1()
                .border_color(rgb(c.badge))
                .child(
                    div()
                        .px(px(3.))
                        .font_family(self.prefs().fonts.body())
                        .child(
                            Textarea::new(&self.revision.input)
                                .xsmall()
                                .appearance(false)
                                .bordered(false)
                                .disabled(waiting)
                                .aria_label(tr("Edit message"))
                                .text_size(px(14.1 * self.prefs().zoom)),
                        ),
                )
                .child(footer),
        )
    }
    #[cfg(debug_assertions)]
    pub(super) fn example_revision(&mut self, long: bool, w: &mut Win, cx: &mut Cx) {
        let c = self.session.chat_mut();
        c.turn = None;
        c.started = None;
        c.access = Access::Workspace;
        let text = if long {
            (1..=17)
                .map(|i| format!("{}  •  Check the layout with a browser tab open.", i))
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            "Check the project in Rust and compare the two window layouts.".into()
        };
        let mut m = Message::new("test-revision/prompt", Role::User, text);
        m.plain_user = true;
        c.push(m);
        if !long {
            self.begin_revision("test-revision/prompt", w, cx)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::{MAX_CHARS, MAX_LINES, sample};
    #[test]
    fn preview_bounds_long_messages_and_preserves_graphemes() {
        assert_eq!(sample("short message"), "short message");
        let lines = "hello\n".repeat(42);
        assert_eq!(sample(&lines).lines().count(), MAX_LINES);
        let group = "👨‍👩‍👦";
        let value = group.repeat(MAX_CHARS + 10);
        assert_eq!(sample(&value), group.repeat(MAX_CHARS))
    }
}
