//! Conversation file changes keep their own immutable source, independent of
//! the working tree and the most recent turn.
use super::*;
use crate::model::edits::{Edit, Kind, Set};
use std::ops::Range;

fn diff_span(old: &str, new: &str) -> (Range<usize>, Range<usize>) {
    let prefix = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();
    let old_rem = &old[prefix..];
    let new_rem = &new[prefix..];
    let suffix = old_rem
        .chars()
        .rev()
        .zip(new_rem.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();
    let old_end = old.len().saturating_sub(suffix).max(prefix);
    let new_end = new.len().saturating_sub(suffix).max(prefix);
    (prefix..old_end, prefix..new_end)
}

fn single_edit_lines(dir: &str, edit: &Edit) -> Vec<workspace::review::Line> {
    let title = edit.label(dir).replace(['\n', '\r', '\t'], " ");
    let mut body = format!(
        "diff --git a/{title} b/{title}\n--- {}\n+++ {}\n",
        if edit.kind == Kind::Add {
            "/dev/null".into()
        } else {
            format!("a/{title}")
        },
        if edit.kind == Kind::Delete {
            "/dev/null".into()
        } else {
            format!("b/{title}")
        }
    );
    for row in edit.hunks().lines().take(600) {
        body.push_str(row);
        body.push('\n');
    }
    workspace::review::Patch::parse(body)
        .files
        .into_iter()
        .next()
        .map(|file| file.lines)
        .unwrap_or_default()
}

fn stats(add: usize, del: usize, c: Colors) -> Div {
    row()
        .flex_shrink_0()
        .gap(px(5.))
        .text_size(px(12.8))
        .child(label(format!("+{add}")).text_color(rgb(c.good)))
        .child(label(format!("−{del}")).text_color(rgb(c.bad)))
}
fn arrow(
    id: usize,
    index: usize,
    label: &'static str,
    name: &'static str,
    c: Colors,
    cx: &mut Cx,
    f: impl Fn(&mut Desktop, &mut Win, &mut Cx) + 'static,
) -> Tile {
    tile(("edit-action", id * 4 + index), cx, f)
        .size(px(26.))
        .justify_center()
        .rounded(px(7.))
        .flex_shrink_0()
        .hover(move |s| s.bg(rgb(c.badge)))
        .child(icon(name, 15., c.subtle))
        .tooltip(move |w, cx| Tooltip::new(label).build(w, cx))
}
impl Desktop {
    pub(super) fn compact_edit_message(
        &self,
        message: &Message,
        edits: &Set,
        index: usize,
        cx: &mut Cx,
    ) -> Div {
        let c = self.colors();
        let z = self.prefs().zoom;
        let id = message.id.clone();
        if edits.files.is_empty() {
            return row().w_full().child(
                tile(("message-edits", index), cx, move |t, w, cx| {
                    t.inspect_edit(&id, None, w, cx)
                })
                .w_full()
                .h(px(24. * z))
                .gap(px(8.))
                .text_color(rgb(c.muted))
                .hover(move |s| s.text_color(rgb(c.strong())))
                .child(icon("pencil", 14., c.muted))
                .child(label(crate::i18n::activity_title(message))),
            );
        }
        let hover_fg = c.strong();
        let mut rows = col().w_full().gap(px(6. * z));
        for (file_idx, edit) in edits.files.iter().enumerate() {
            let inline_key = format!("inline-edit/{id}/{file_idx}");
            let open = self.chat().expanded.contains(&inline_key);
            let toggle_key = inline_key.clone();
            let grp = SharedString::from(format!("edit-row-{index}-{file_idx}"));
            let action = tr(if message.running {
                "Editing"
            } else {
                edit.action()
            });
            let name = file_name(edit.file());
            let mut item = col().w_full().flex_shrink_0().child(
                tile(
                    ("message-edits", index * 512 + file_idx),
                    cx,
                    move |t, _, _| {
                        let set = &mut t.session.chat_mut().expanded;
                        if !set.remove(&toggle_key) {
                            set.insert(toggle_key.clone());
                        }
                    },
                )
                .group(grp.clone())
                .w_full()
                .h(px(24. * z))
                .gap(px(7.))
                .text_color(rgb(if open { hover_fg } else { c.muted }))
                .hover(move |s| s.text_color(rgb(hover_fg)))
                .child(icon("pencil", 14., if open { c.subtle } else { c.muted }))
                .child(label(action).flex_shrink_0())
                .child(
                    dotted_name(name, c.dim)
                        .text_color(rgb(if open { hover_fg } else { c.muted }))
                        .group_hover(grp.clone(), move |s| s.text_color(rgb(hover_fg))),
                )
                .child(
                    row()
                        .flex_shrink_0()
                        .gap(px(4.))
                        .text_size(px(12.8 * z))
                        .child(
                            label(format!("+{}", edit.added))
                                .text_color(rgb(if open { c.good } else { c.muted }))
                                .group_hover(grp.clone(), move |s| s.text_color(rgb(c.good))),
                        )
                        .child(
                            label(format!("−{}", edit.removed))
                                .text_color(rgb(if open { c.bad } else { c.muted }))
                                .group_hover(grp.clone(), move |s| s.text_color(rgb(c.bad))),
                        ),
                )
                .child(
                    div()
                        .opacity(if open { 1. } else { 0. })
                        .flex_shrink_0()
                        .group_hover(grp, |s| s.opacity(1.))
                        .child(icon(
                            if open { "chevron-down" } else { "chevron-right" },
                            12.,
                            if open { c.subtle } else { hover_fg },
                        )),
                ),
            );
            if open {
                item = item.child(self.reveal(
                    self.inline_diff_card(message, edit, file_idx, index, c, cx),
                    ("edit-diff-open", index * 512 + file_idx),
                ));
            }
            rows = rows.child(item);
        }
        rows
    }

    fn inline_diff_card(
        &self,
        message: &Message,
        edit: &Edit,
        file_idx: usize,
        index: usize,
        c: Colors,
        cx: &mut Cx,
    ) -> Div {
        use workspace::review::Kind as LineKind;
        let light = self.prefs().light;
        let z = self.prefs().zoom;
        let code = z * self.prefs().fonts.scale();
        let name = file_name(edit.file());
        let open_id = message.id.clone();
        let copy_hunk = edit.hunks();
        let lines = single_edit_lines(&self.cwd(), edit);

        // Precompute inline word/char highlight ranges for adjacent Removed/Added pairs.
        let mut spans: Vec<Option<Range<usize>>> = vec![None; lines.len()];
        let mut k = 0;
        while k < lines.len() {
            if lines[k].kind == LineKind::Removed {
                let rem_start = k;
                while k < lines.len() && lines[k].kind == LineKind::Removed {
                    k += 1;
                }
                let add_start = k;
                while k < lines.len() && lines[k].kind == LineKind::Added {
                    k += 1;
                }
                let pairs = (add_start - rem_start).min(k - add_start);
                for p in 0..pairs {
                    let old_t = &lines[rem_start + p].text;
                    let new_t = &lines[add_start + p].text;
                    let (r_span, a_span) = diff_span(old_t, new_t);
                    let full_old = r_span.start == 0 && r_span.end == old_t.len();
                    let full_new = a_span.start == 0 && a_span.end == new_t.len();
                    if !(full_old && full_new) {
                        if !r_span.is_empty() {
                            spans[rem_start + p] = Some(r_span);
                        }
                        if !a_span.is_empty() {
                            spans[add_start + p] = Some(a_span);
                        }
                    }
                }
            } else {
                k += 1;
            }
        }

        let card_bg = if light { 0xfafafa } else { 0x1d1c1e };
        let header_bg = if light { 0xf3f3f4 } else { 0x222123 };
        let rem_bg = rgba(if light { 0xd9383a16 } else { 0xe5484d22 });
        let add_bg = rgba(if light { 0x1a7f3714 } else { 0x22c55e1e });
        let rem_bar = rgb(if light { 0xd9383a } else { 0xe5484d });
        let add_bar = rgb(if light { 0x1a7f37 } else { 0x22c55e });
        let rem_hi = rgba(if light { 0xd9383a34 } else { 0xf8514954 });
        let add_hi = rgba(if light { 0x1a7f3730 } else { 0x3fb9504a });

        let mut body = col()
            .id(("inline-diff-body", index * 512 + file_idx))
            .w_full()
            .max_h(px(320.))
            .overflow_y_scroll()
            .py(px(4.))
            .font_family(self.prefs().fonts.mono())
            .text_size(px(12.5 * code))
            .line_height(px(20. * code));

        let mut shown_hunk = false;
        for (li, entry) in lines.iter().enumerate() {
            match entry.kind {
                LineKind::Hunk => {
                    if shown_hunk {
                        body = body.child(
                            div()
                                .w_full()
                                .h(px(1.))
                                .my(px(3.))
                                .bg(c.surface_border()),
                        );
                    }
                    shown_hunk = true;
                }
                LineKind::Notice => {
                    body = body.child(
                        row()
                            .w_full()
                            .px(px(12.))
                            .text_color(rgb(c.dim))
                            .child(entry.text.clone()),
                    );
                }
                LineKind::Context | LineKind::Added | LineKind::Removed => {
                    let is_rem = entry.kind == LineKind::Removed;
                    let is_add = entry.kind == LineKind::Added;
                    let num = if is_rem {
                        entry.left
                    } else {
                        entry.right.or(entry.left)
                    };
                    let num_text = num.map(|n| n.to_string()).unwrap_or_default();
                    let num_color = if is_rem {
                        c.bad
                    } else if is_add {
                        c.good
                    } else {
                        c.muted
                    };
                    let text_color = if is_rem {
                        if light { 0x991b1b } else { 0xf6b8b6 }
                    } else if is_add {
                        if light { 0x14532d } else { 0xc7f0d2 }
                    } else {
                        c.fg
                    };
                    let display = if entry.text.is_empty() {
                        " ".to_owned()
                    } else {
                        entry.text.clone()
                    };
                    let code_el = if let Some(span) = spans[li].clone() {
                        StyledText::new(display)
                            .with_highlights([(
                                span,
                                HighlightStyle {
                                    background_color: Some(
                                        if is_rem { rem_hi } else { add_hi }.into(),
                                    ),
                                    ..Default::default()
                                },
                            )])
                            .into_any_element()
                    } else {
                        div().child(display).into_any_element()
                    };
                    body = body.child(
                        row()
                            .w_full()
                            .min_h(px(20. * code))
                            .items_stretch()
                            .when(is_rem, |r| r.bg(rem_bg))
                            .when(is_add, |r| r.bg(add_bg))
                            .child(
                                div()
                                    .w(px(3.))
                                    .flex_shrink_0()
                                    .when(is_rem, |b| b.bg(rem_bar))
                                    .when(is_add, |b| b.bg(add_bar)),
                            )
                            .child(
                                row()
                                    .w(px(40.))
                                    .pr(px(10.))
                                    .flex_shrink_0()
                                    .justify_end()
                                    .text_color(rgb(num_color))
                                    .child(num_text),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .pr(px(12.))
                                    .text_color(rgb(text_color))
                                    .child(code_el),
                            ),
                    );
                }
            }
        }
        if lines.is_empty() {
            body = body.child(
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .text_color(rgb(c.muted))
                    .child(tr("No diff preview available")),
            );
        }

        col()
            .w_full()
            .mt(px(6.))
            .mb(px(4.))
            .rounded(px(10.))
            .overflow_hidden()
            .border_1()
            .border_color(c.surface_border())
            .bg(rgb(card_bg))
            .child(
                row()
                    .w_full()
                    .h(px(34.))
                    .px(px(12.))
                    .gap(px(8.))
                    .bg(rgb(header_bg))
                    .border_b_1()
                    .border_color(c.surface_border())
                    .child(
                        tile(
                            ("inline-diff-open-panel", index * 512 + file_idx),
                            cx,
                            move |t, w, cx| t.inspect_edit(&open_id, Some(file_idx), w, cx),
                        )
                        .gap(px(7.))
                        .text_size(px(12.5 * z))
                        .text_color(rgb(c.subtle))
                        .hover(move |s| s.text_color(rgb(c.fg)))
                        .child(label(name))
                        .child(stats(edit.added, edit.removed, c))
                        .tooltip(|w, cx| Tooltip::new(tr("View changes")).build(w, cx)),
                    )
                    .child(space())
                    .child(
                        tile(
                            ("inline-diff-copy", index * 512 + file_idx),
                            cx,
                            move |_, _, cx| clipboard(copy_hunk.clone(), cx),
                        )
                        .size(px(24.))
                        .rounded_md()
                        .justify_center()
                        .hover(move |s| s.bg(rgb(c.hover)))
                        .child(icon("copy", 13.5, c.muted))
                        .tooltip(|w, cx| Tooltip::new(tr("Copy diff")).build(w, cx)),
                    ),
            )
            .child(body)
    }

    pub(super) fn edit_message(
        &self,
        message: &Message,
        edits: &Set,
        index: usize,
        width: f32,
        cx: &mut Cx,
    ) -> Div {
        let c = self.colors();
        let z = self.prefs().zoom;
        let group = SharedString::from(format!("edits-{}", message.id));
        let key = format!("edit/{}", message.id);
        let expanded = self.chat().expanded.contains(&key) == self.prefs().compact_tools;
        let all_key = format!("all-edits/{}", message.id);
        let all = self.chat().expanded.contains(&all_key);
        let id = message.id.clone();
        let focus = id.clone();
        let title = crate::i18n::activity_title(message);
        let tint = if message.failed {
            c.bad
        } else if message.running {
            c.subtle
        } else {
            c.muted
        };
        let count = edits.files.len();
        let single_inline_key = (count == 1).then(|| format!("inline-edit/{}/0", message.id));
        let single_open = single_inline_key
            .as_ref()
            .is_some_and(|k| self.chat().expanded.contains(k));
        let header_click_key = single_inline_key.clone();
        let hover_fg = c.strong();
        let mut header = row()
            .w_full()
            .h(px(30. * z))
            .gap(px(5.))
            .flex_shrink_0()
            .child(
                tile(("message-edits", index), cx, move |t, w, cx| {
                    if let Some(k) = &header_click_key {
                        let set = &mut t.session.chat_mut().expanded;
                        if !set.remove(k) {
                            set.insert(k.clone());
                        }
                    } else {
                        t.inspect_edit(&id, None, w, cx)
                    }
                })
                .group(group.clone())
                .flex_1()
                .min_w_0()
                .h_full()
                .rounded(px(9.))
                .gap(px(7.))
                .px(px(2.))
                .hover(move |s| s.text_color(rgb(hover_fg)))
                .child(icon("pencil", 14., if single_open { c.subtle } else { tint }))
                .child(if count == 1 {
                    let edit = &edits.files[0];
                    let action = tr(if message.running {
                        "Editing"
                    } else {
                        edit.action()
                    });
                    row()
                        .gap(px(7.))
                        .min_w_0()
                        .text_size(px(14. * z))
                        .text_color(rgb(if single_open { hover_fg } else { tint }))
                        .child(label(action).flex_shrink_0())
                        .child(
                            dotted_name(file_name(edit.file()), c.dim)
                                .text_color(rgb(if single_open { hover_fg } else { tint }))
                                .group_hover(group.clone(), move |s| s.text_color(rgb(hover_fg))),
                        )
                        .into_any_element()
                } else {
                    label(title)
                        .flex_initial()
                        .text_color(rgb(tint))
                        .text_size(px(14. * z))
                        .into_any_element()
                })
                .when(count != 0, |s| {
                    s.child(
                        row()
                            .flex_shrink_0()
                            .gap(px(4.))
                            .text_size(px(12.8 * z))
                            .child(
                                label(format!("+{}", edits.added))
                                    .text_color(rgb(if single_open { c.good } else { c.muted }))
                                    .group_hover(group.clone(), move |s| s.text_color(rgb(c.good))),
                            )
                            .child(
                                label(format!("−{}", edits.removed))
                                    .text_color(rgb(if single_open { c.bad } else { c.muted }))
                                    .group_hover(group.clone(), move |s| s.text_color(rgb(c.bad))),
                            ),
                    )
                    .child(
                        div()
                            .opacity(if single_open { 1. } else { 0. })
                            .flex_shrink_0()
                            .group_hover(group, |s| s.opacity(1.))
                            .child(icon(
                                if single_open {
                                    "chevron-down"
                                } else {
                                    "chevron-right"
                                },
                                12.,
                                if single_open { c.subtle } else { hover_fg },
                            )),
                    )
                })
                .tooltip(|w, cx| Tooltip::new(tr("View changes")).build(w, cx)),
            );
        if count == 0 {
            return col().w(px(width)).mb(px(11.)).child(header);
        }
        if !message.running
            && !message.failed
            && !self.chat().busy()
            && !edits
                .files
                .iter()
                .any(|f| !f.complete || matches!(f.kind, Kind::Unknown | Kind::Move))
        {
            let slot = self.chat().draft_id.clone();
            let item = message.id.clone();
            let undo = !self.changes.reversed.contains(&(slot, item.clone()));
            header = header.child(arrow(
                index,
                0,
                tr(if undo { "Undo" } else { "Reapply" }),
                if undo { "undo-2" } else { "redo-2" },
                c,
                cx,
                move |t, w, cx| t.check_edit(&item, undo, w, cx),
            ))
        }
        header = header.child(arrow(
            index,
            1,
            tr("View changed files"),
            "panel-right-open",
            c,
            cx,
            move |t, w, cx| t.inspect_edit(&focus, None, w, cx),
        ));
        if count > 1 {
            header = header.child(arrow(
                index,
                2,
                tr(if expanded {
                    "Collapse files"
                } else {
                    "Expand files"
                }),
                if expanded {
                    "chevron-up"
                } else {
                    "chevron-down"
                },
                c,
                cx,
                move |t, _, _| {
                    let set = &mut t.session.chat_mut().expanded;
                    if !set.remove(&key) {
                        set.insert(key.clone());
                    }
                },
            ));
        }
        let mut view = col()
            .w(px(width))
            .mb(px(11. * z))
            .flex_shrink_0()
            .child(header);
        if single_open {
            view = view.child(self.reveal(
                self.inline_diff_card(message, &edits.files[0], 0, index, c, cx),
                ("edit-diff-open", index * 512),
            ));
        }
        if expanded && count > 1 {
            let folder = self.cwd();
            let mut body = col()
                .w_full()
                .flex_shrink_0()
                .mt(px(5.))
                .rounded(px(12.))
                .overflow_hidden()
                .border_1()
                .border_color(rgb(c.border))
                .bg(rgb(if self.prefs().light {
                    0xf9f9f9
                } else {
                    c.raised
                }));
            let limit = if all { count } else { count.min(5) };
            for (i, edit) in edits.files.iter().enumerate().take(limit) {
                let path = edit.label(&folder);
                let display = path
                    .rsplit_once('/')
                    .map(|(p, n)| (p.to_owned(), n.to_owned()))
                    .unwrap_or_else(|| (String::new(), path.clone()));
                let source = message.id.clone();
                let symbol = match edit.kind {
                    Kind::Add => "file-plus",
                    Kind::Delete => "file-minus",
                    Kind::Move => "file-symlink",
                    _ => "file-code",
                };
                let color = match edit.kind {
                    Kind::Add => c.good,
                    Kind::Delete => c.bad,
                    _ => c.muted,
                };
                if i > 0 {
                    body = body.child(line(c))
                }
                body = body.child(
                    tile(("edit-file", index * 512 + i), cx, move |t, w, cx| {
                        t.inspect_edit(&source, Some(i), w, cx)
                    })
                    .px(px(11.))
                    .gap(px(8.))
                    .w_full()
                    .h(px(36. * z))
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .child(icon(symbol, 14., color))
                    .child(
                        label(display.1)
                            .max_w(px(width * 0.5))
                            .text_size(px(13. * z))
                            .text_color(rgb(c.subtle)),
                    )
                    .child(
                        label(display.0)
                            .flex_1()
                            .text_size(px(12. * z))
                            .text_color(rgb(c.muted)),
                    )
                    .when(!edit.complete, |s| {
                        s.child(label(tr("Partial")).text_size(px(12.)).text_color(rgb(c.muted)))
                    })
                    .child(stats(edit.added, edit.removed, c))
                    .tooltip(move |w, cx| Tooltip::new(path.clone()).build(w, cx)),
                );
            }
            if count > 5 {
                body = body.child(line(c)).child(
                    tile(("more-edits", index), cx, move |t, _, _| {
                        let set = &mut t.session.chat_mut().expanded;
                        if !set.remove(&all_key) {
                            set.insert(all_key.clone());
                        }
                    })
                    .w_full()
                    .h(px(33.))
                    .justify_center()
                    .text_size(px(12.5))
                    .text_color(rgb(c.muted))
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .child(if all {
                        tr("Show fewer files").to_string()
                    } else {
                        crate::i18n::message("Show {} more files", count - 5)
                    }),
                );
            }
            if edits.omitted > 0 {
                body = body.child(
                    label(crate::i18n::message("{} files omitted", edits.omitted))
                        .text_size(px(12.))
                        .p(px(10.))
                        .text_color(rgb(c.muted)),
                )
            }
            view = view.child(self.reveal(body, ("edit-list-open", index)))
        }
        view
    }
}

use std::sync::Arc;
use workspace::git::patch::Prepared;
#[derive(Default)]
pub(super) struct Actions {
    generation: u64,
    pending: Option<Check>,
    reversed: HashSet<(String, String)>,
}
struct Check {
    slot: String,
    dir: String,
    id: String,
    set: Arc<Set>,
    undo: bool,
    state: Option<Result<Arc<Prepared>, String>>,
}
impl Actions {
    pub(super) fn dismiss(&mut self) {
        self.generation += 1;
        self.pending = None
    }
    pub(super) fn undo(&self) -> bool {
        self.pending.as_ref().is_none_or(|v| v.undo)
    }
    #[cfg(debug_assertions)]
    pub(super) fn ready(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|p| p.state.as_ref().is_some_and(|s| s.is_ok()))
    }
}
impl Desktop {
    pub(super) fn check_edit(&mut self, id: &str, undo: bool, w: &mut Win, cx: &mut Cx) {
        if self.git.busy || self.chat().busy() {
            self.notify_success("Wait for work to finish first.", cx);
            return;
        }
        let Some(set) = self
            .chat()
            .messages
            .iter()
            .find(|m| m.id == id && !m.failed && !m.running)
            .and_then(|m| m.edits.clone())
        else {
            return;
        };
        let dir = self.cwd();
        let slot = self.chat().draft_id.clone();
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--qa")
            && !Path::new(&dir).starts_with(r"D:\CodexRust\work")
        {
            self.notify_success("The preview uses example files.", cx);
            return;
        }
        self.changes.dismiss();
        let generation = self.changes.generation;
        self.changes.pending = Some(Check {
            slot,
            dir: dir.clone(),
            id: id.to_string(),
            set: set.clone(),
            undo,
            state: None,
        });
        self.show_modal(Modal::Patch, w, cx);
        let work = cx.background_executor().spawn(async move {
            Prepared::prepare(&dir, &set, undo)
                .map(Arc::new)
                .map_err(|err| err.to_string())
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let result = work.await;
            let _ = weak.update(ctx, |t, cx| {
                if t.modal == Some(Modal::Patch)
                    && t.changes.generation == generation
                    && let Some(p) = &mut t.changes.pending
                {
                    p.state = Some(result);
                    cx.notify()
                }
            });
        })
        .detach()
    }
    fn patch_error(&self, check: &Check, plan: &Prepared) -> Option<String> {
        if self.chat().draft_id != check.slot
            || self.cwd() != check.dir
            || self.chat().busy()
            || self.git.busy
            || !self.chat().messages.iter().any(|m| {
                m.id == check.id
                    && !m.running
                    && !m.failed
                    && m.edits.as_ref().is_some_and(|s| Arc::ptr_eq(s, &check.set))
            })
        {
            return Some("The conversation changed. Open the edit again.".into());
        }
        if self.files.overlap(plan) {
            return Some("Save or discard your edits to these files first.".into());
        }
        None
    }
    pub(super) fn apply_edit(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.modal != Some(Modal::Patch) {
            return;
        }
        let Some(check) = &self.changes.pending else {
            return;
        };
        let Some(Ok(plan)) = &check.state else { return };
        if self.patch_error(check, plan).is_some() {
            return;
        }
        let plan = plan.clone();
        let key = (check.slot.clone(), check.id.clone());
        let dir = check.dir.clone();
        let account = self.session.account_epoch;
        self.git.busy = true;
        self.dismiss(w, cx);
        let action = plan.clone();
        let work = cx
            .background_executor()
            .spawn(async move { action.execute() });
        cx.spawn_in(w, async move |weak, ctx| {
            let result = work.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                if result.is_ok() && t.session.account_epoch == account {
                    if plan.undo {
                        t.changes.reversed.insert(key);
                    } else {
                        t.changes.reversed.remove(&key);
                    }
                    t.files.invalidate_patch(&plan)
                }
                let reply = result.map(|_| {
                    if plan.undo {
                        "Changes reverted".into()
                    } else {
                        "Changes reapplied".into()
                    }
                });
                t.git_finished(reply, &dir, account, false, w, cx);
            });
        })
        .detach()
    }
    pub(super) fn patch_confirmation(&self, height: f32, c: Colors, cx: &mut Cx) -> Div {
        let Some(check) = &self.changes.pending else {
            return div();
        };
        let mut body = col().w_full().gap(px(10.));
        let Some(state) = &check.state else {
            return body.child(label("Checking the working tree…").text_color(rgb(c.muted)));
        };
        let id = check.id.clone();
        let undo = check.undo;
        let issue = match state {
            Err(err) => Some(err.clone()),
            Ok(plan) => {
                body=body.child(div().text_size(px(13.5)).line_height(px(20.)).child("Apply this message’s changes to the working tree. Staged changes stay in the index and the chat is preserved."))
                    .child(label(check.dir.clone()).text_size(px(12.5)).text_color(rgb(c.muted)));
                let mut rows = col()
                    .id("patch-files")
                    .max_h(px((height - 350.).clamp(84., 320.)))
                    .overflow_y_scroll()
                    .py(px(4.))
                    .bg(rgb(c.bg))
                    .rounded(px(11.));
                for (i, file) in plan.files.iter().enumerate() {
                    let tip = file.relative.clone();
                    let tint = match file.action {
                        "Remove" => c.bad,
                        "Create" => c.good,
                        _ => c.subtle,
                    };
                    rows = rows.child(
                        row()
                            .id(("patch-path", i))
                            .px(px(10.))
                            .gap(px(9.))
                            .w_full()
                            .h(px(32.))
                            .flex_shrink_0()
                            .child(
                                label(file.action)
                                    .w(px(60.))
                                    .text_color(rgb(tint))
                                    .text_size(px(12.5)),
                            )
                            .child(label(file.relative.clone()).flex_1().text_size(px(13.)))
                            .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)),
                    );
                }
                body = body.child(rows);
                self.patch_error(check, plan)
            }
        };
        if let Some(msg) = &issue {
            body = body.child(
                div()
                    .text_color(rgb(c.bad))
                    .line_height(px(20.))
                    .text_size(px(13.))
                    .child(msg.clone()),
            )
        }
        body.child(
            row()
                .w_full()
                .gap(px(9.))
                .mt(px(4.))
                .child(
                    tile("patch-switch", cx, move |t, w, cx| {
                        t.check_edit(&id, !undo, w, cx)
                    })
                    .text_size(px(12.5))
                    .text_color(rgb(c.muted))
                    .hover(move |s| s.text_color(rgb(c.fg)))
                    .child(if undo { "Check reapply" } else { "Check undo" }),
                )
                .child(space())
                .child(pill("patch-cancel", "Cancel", false, c, cx, |t, w, cx| {
                    t.dismiss(w, cx)
                }))
                .when(issue.is_none(), |s| {
                    s.child(pill(
                        "patch-confirm",
                        if undo { "Undo" } else { "Reapply" },
                        true,
                        c,
                        cx,
                        Self::apply_edit,
                    ))
                }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::diff_span;

    #[test]
    fn inline_diff_span_highlights_inner_change_safely() {
        let old = "    use super::*;";
        let new = "    use super::encode_avatar;";
        let (r, a) = diff_span(old, new);
        assert_eq!(&old[r], "*");
        assert_eq!(&new[a], "encode_avatar");

        let old_ru = "привет мир!";
        let new_ru = "привет код!";
        let (r2, a2) = diff_span(old_ru, new_ru);
        assert_eq!(&old_ru[r2], "мир");
        assert_eq!(&new_ru[a2], "код");
    }
}
