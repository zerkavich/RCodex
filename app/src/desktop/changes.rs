//! Conversation file changes keep their own immutable source, independent of
//! the working tree and the most recent turn.
use super::*;
use crate::model::edits::{Kind, Set};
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
        let mut rows = col().w_full().gap(px(8. * z));
        for (file_idx, edit) in edits.files.iter().enumerate() {
            let id = id.clone();
            let grp = SharedString::from(format!("edit-row-{index}-{file_idx}"));
            let action = tr(if message.running {
                "Editing"
            } else {
                edit.action()
            });
            let name = file_name(edit.file());
            rows = rows.child(
                tile(
                    ("message-edits", index * 512 + file_idx),
                    cx,
                    move |t, w, cx| t.inspect_edit(&id, Some(file_idx), w, cx),
                )
                .group(grp.clone())
                .w_full()
                .h(px(24. * z))
                .gap(px(7.))
                .text_color(rgb(c.muted))
                .hover(move |s| s.text_color(rgb(hover_fg)))
                .child(icon("pencil", 14., c.muted))
                .child(label(action).flex_shrink_0())
                .child(
                    dotted_name(name, c.dim)
                        .text_color(rgb(c.muted))
                        .group_hover(grp.clone(), move |s| s.text_color(rgb(hover_fg))),
                )
                .child(
                    row()
                        .flex_shrink_0()
                        .gap(px(4.))
                        .text_size(px(12.8 * z))
                        .child(
                            label(format!("+{}", edit.added))
                                .text_color(rgb(c.muted))
                                .group_hover(grp.clone(), move |s| s.text_color(rgb(c.good))),
                        )
                        .child(
                            label(format!("−{}", edit.removed))
                                .text_color(rgb(c.muted))
                                .group_hover(grp.clone(), move |s| s.text_color(rgb(c.bad))),
                        ),
                )
                .child(
                    div()
                        .opacity(0.)
                        .flex_shrink_0()
                        .group_hover(grp, |s| s.opacity(1.))
                        .child(icon("chevron-right", 12., hover_fg)),
                ),
            );
        }
        rows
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
        let mut header = row()
            .w_full()
            .h(px(32. * z))
            .gap(px(5.))
            .flex_shrink_0()
            .child(
                tile(("message-edits", index), cx, move |t, w, cx| {
                    t.inspect_edit(&id, None, w, cx)
                })
                .group(group.clone())
                .flex_1()
                .min_w_0()
                .h_full()
                .rounded(px(9.))
                .gap(px(8.))
                .px(px(2.))
                .hover(move |s| s.bg(rgb(c.hover)))
                .child(icon("pencil", 14., tint))
                .child(
                    label(title)
                        .flex_initial()
                        .text_color(rgb(tint))
                        .text_size(px(14. * z)),
                )
                .when(count != 0, |s| {
                    s.child(
                        row()
                            .flex_shrink_0()
                            .relative()
                            .min_w(px(if width > 364. { 109. } else { 0. }))
                            .child(
                                row()
                                    .flex_shrink_0()
                                    .gap(px(5.))
                                    .text_size(px(12.8))
                                    .child(label(format!("+{}", edits.added)).text_color(rgb(c.muted)))
                                    .child(label(format!("−{}", edits.removed)).text_color(rgb(c.muted)))
                                    .when(width > 364., |s| {
                                        s.group_hover(group.clone(), |v| v.opacity(0.))
                                    }),
                            )
                            .when(width > 364., |s| {
                                s.child(
                                    row()
                                        .gap(px(4.))
                                        .absolute()
                                        .left_0()
                                        .opacity(0.)
                                        .group_hover(group, |v| v.opacity(1.))
                                        .text_color(rgb(c.subtle))
                                        .text_size(px(12.8))
                                        .child(tr("View changes"))
                                        .child(icon("arrow-up-right", 12., c.subtle)),
                                )
                            }),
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
        header = header
            .child(arrow(
                index,
                1,
                tr("View changed files"),
                "panel-right-open",
                c,
                cx,
                move |t, w, cx| t.inspect_edit(&focus, None, w, cx),
            ))
            .child(arrow(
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
        let mut view = col()
            .w(px(width))
            .mb(px(11. * z))
            .flex_shrink_0()
            .child(header);
        if expanded {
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
            view = view.child(body)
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
