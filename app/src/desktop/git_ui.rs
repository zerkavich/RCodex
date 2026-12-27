//! Native Git commands have a separate lifetime from chat turns. Changing the
//! active project invalidates the dialog. A write in progress holds the close
//! guard until Git has handed ownership back to the user.
use super::*;
use crate::workspace::git::{self, Action, Options, Plan};
use std::sync::Arc;
pub(super) struct GitState {
    pub busy: bool,
    pub plan: Option<Arc<Plan>>,
    pub message: Entity<TextareaState>,
    pub branch: Entity<InputState>,
    pub include: bool,
    pub new_branch: bool,
    pub issue: Option<String>,
    pub confirming: Option<Action>,
    epoch: u64,
    dir: String,
}
impl GitState {
    pub fn new(w: &mut Win, cx: &mut Cx) -> Self {
        Self {
            busy: false,
            plan: None,
            include: false,
            new_branch: false,
            issue: None,
            confirming: None,
            epoch: 0,
            dir: String::new(),
            message: cx.new(|c| {
                TextareaState::new(w, c)
                    .placeholder(tr("Commit message (leave blank to generate)…"))
                    .auto_grow(3, 6)
                    .submit_on_enter(false)
            }),
            branch: cx.new(|c| InputState::new(w, c).placeholder(tr("New branch name"))),
        }
    }
    pub fn dir_reset(&mut self, w: &mut Win, cx: &mut Cx) {
        self.epoch += 1;
        self.plan = None;
        self.confirming = None;
        self.dir.clear();
        self.issue = None;
        self.message.update(cx, |s, c| s.set_value("", w, c));
        self.branch.update(cx, |s, c| s.set_value("", w, c))
    }
    fn can_commit(&self, action: Action, cx: &App) -> bool {
        let Some(plan) = &self.plan else { return false };
        if self.busy {
            return false;
        }
        if action == Action::Push {
            return plan.to.is_some() && plan.head.is_some() && !self.new_branch;
        }
        if action.pushing() && (self.new_branch || plan.to.is_none()) {
            return false;
        }
        if self.new_branch
            && (plan.head.is_none() || self.branch.read(cx).value().trim().is_empty())
        {
            return false;
        }
        plan.selected(self.include).next().is_some()
    }
}
impl Desktop {
    pub(super) fn git_dialog(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.git.busy {
            self.notify_success("Waiting for Git…", cx);
            return;
        }
        self.show_modal(Modal::Commit, w, cx);
        let dir = self.cwd();
        if self.git.dir != dir {
            self.git.message.update(cx, |s, c| s.set_value("", w, c));
            self.git.branch.update(cx, |s, c| s.set_value("", w, c));
        }
        self.git.dir = dir.clone();
        self.git.new_branch = false;
        self.git.include = false;
        self.git.issue = None;
        self.git.confirming = None;
        self.git.plan = None;
        self.git.epoch += 1;
        let epoch = self.git.epoch;
        let work = cx
            .background_executor()
            .spawn(async move { git::plan(&dir) });
        cx.spawn_in(w, async move |weak, ctx| {
            let result = work.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                if t.modal != Some(Modal::Commit) || t.git.epoch != epoch || t.git.dir != t.cwd() {
                    return;
                }
                match result {
                    Ok(plan) => {
                        t.git.plan = Some(plan);
                        t.git.message.update(cx, |s, c| s.focus(w, c))
                    }
                    Err(e) => t.git.issue = Some(e.to_string()),
                }
                cx.notify()
            });
        })
        .detach()
    }
    pub(super) fn git_finished(
        &mut self,
        result: anyhow::Result<String>,
        dir: &str,
        account: u64,
        dialog: bool,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        self.git.busy = false;
        if self.session.account_epoch != account {
            cx.notify();
            return;
        }
        let current = dialog && self.modal == Some(Modal::Commit) && self.git.dir == dir;
        match result {
            Ok(note) => {
                if dialog && self.git.dir == dir {
                    self.git.plan = None;
                    self.git.confirming = None;
                    self.git.message.update(cx, |s, c| s.set_value("", w, c));
                    self.git.branch.update(cx, |s, c| s.set_value("", w, c));
                }
                if current {
                    self.dismiss(w, cx)
                }
                self.notify_success(note, cx)
            }
            Err(e) if current => {
                self.git.issue = Some(e.to_string());
                self.git.plan = None;
                self.git.confirming = None;
            }
            Err(e) => self.session.banner = Some(e.to_string()),
        }
        if self.panel == Some(Panel::Review) && self.cwd() == dir {
            self.refresh_review(w, cx)
        }
        cx.notify()
    }
    pub(super) fn prepare_git(&mut self, action: Action, w: &mut Win, cx: &mut Cx) {
        if self.modal != Some(Modal::Commit)
            || !self.git.can_commit(action, cx)
            || self.cwd() != self.git.dir
        {
            return;
        }
        if action.committing() && self.git.message.read(cx).value().trim().is_empty() {
            let generated = self.git.plan.as_ref().unwrap().suggested(self.git.include);
            self.git
                .message
                .update(cx, |s, c| s.set_value(generated, w, c));
        }
        self.git.confirming = Some(action);
        w.focus(&self.focus, cx);
        cx.notify()
    }
    pub(super) fn submit_git(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some(action) = self.git.confirming else {
            return;
        };
        if self.modal != Some(Modal::Commit)
            || !self.git.can_commit(action, cx)
            || self.cwd() != self.git.dir
        {
            return;
        }
        let plan = self.git.plan.as_ref().unwrap().clone();
        let options = Options {
            action,
            include: self.git.include,
            message: self.git.message.read(cx).value().to_string(),
            new_branch: if self.git.new_branch {
                self.git.branch.read(cx).value().to_string()
            } else {
                String::new()
            },
        };
        let dir = self.git.dir.clone();
        let scope = self.session.account_epoch;
        self.git.busy = true;
        cx.notify();
        let write = cx
            .background_executor()
            .spawn(async move { git::apply(&plan, options) });
        cx.spawn_in(w, async move |weak, ctx| {
            let result = write.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                t.git_finished(result, &dir, scope, true, w, cx)
            });
        })
        .detach()
    }
    pub(super) fn commit_content(&self, height: f32, c: Colors, cx: &mut Cx) -> Tile {
        let git = &self.git;
        let mut body = col()
            .id("commit-form")
            .w_full()
            .max_h(px((height - 157.).max(185.)))
            .overflow_y_scroll()
            .gap(px(13.))
            .text_size(px(13.5))
            .line_height(px(20.));
        if let Some(message) = &git.issue {
            return body
                .child(div().text_color(rgb(c.bad)).child(message.clone()))
                .child(row().justify_end().child(pill(
                    "retry-git",
                    "Refresh",
                    false,
                    c,
                    cx,
                    Self::git_dialog,
                )));
        }
        let Some(plan) = &git.plan else {
            return body.child(
                row()
                    .gap(px(8.))
                    .py(px(12.))
                    .child(self.spinner(807, c.muted))
                    .child("Loading diff…"),
            );
        };
        let selected = plan.selected(git.include).count();
        let pending = plan.changes.len();
        let staged = plan.selected(false).count();
        let selected_files = |show: usize, cx: &mut Cx| {
            let listing = plan.clone();
            let all = git.include;
            uniform_list(
                ("git-files", usize::from(all)),
                selected,
                cx.processor(move |_, range: std::ops::Range<usize>, _, _| {
                    listing
                        .selected(all)
                        .skip(range.start)
                        .take(range.len())
                        .enumerate()
                        .map(|(idx, (name, change))| {
                            let title = name.clone();
                            row()
                                .id(("commit-path", range.start + idx))
                                .w_full()
                                .px(px(9.))
                                .h(px(24.))
                                .gap(px(7.))
                                .text_size(px(12.5))
                                .child(icon(
                                    if change.staged { "check" } else { "file" },
                                    13.,
                                    c.muted,
                                ))
                                .child(label(name.clone()).flex_1())
                                .child(label(change.kind).text_color(rgb(c.muted)))
                                .tooltip_show_delay(std::time::Duration::from_millis(200))
                                .tooltip(move |w, cx| fast_tooltip(title.clone(), Some(340.), c, c.bg == 0xffffff, w, cx))
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .w_full()
            .h(px(24. * (show.min(selected) as f32)))
            .flex_shrink_0()
        };
        let folder = plan.root.clone();
        if let Some(action) = git.confirming {
            let target = if git.new_branch {
                git.branch.read(cx).value().trim().to_owned()
            } else {
                plan.branch.clone()
            };
            body = body.child(label(folder).text_color(rgb(c.muted)));
            if action.committing() {
                let title = format!("{target} · {}", crate::i18n::file_count(selected));
                body = body
                    .child(
                        row()
                            .gap(px(6.))
                            .child(icon("git-branch", 15., c.muted))
                            .child(label(title).font_weight(FontWeight::SEMIBOLD)),
                    )
                    .child(
                        div()
                            .id("commit-preview")
                            .max_h(px(97.))
                            .overflow_y_scroll()
                            .rounded(px(10.))
                            .bg(rgb(c.bg))
                            .p(px(12.))
                            .child(git.message.read(cx).value().to_string()),
                    )
                    .child(selected_files(6, cx));
            }
            if action.pushing()
                && let Some(to) = &plan.to
            {
                body = body.child(
                    row()
                        .gap(px(7.))
                        .text_color(rgb(c.subtle))
                        .child(icon("arrow-up-from-line", 16., c.subtle))
                        .child(div().flex_1().child(format!(
                            "Push {} to {}/{} on {}.",
                            plan.branch, to.name, to.branch, to.host
                        ))),
                )
            }
            if git.busy {
                return body.child(
                    row()
                        .justify_end()
                        .gap(px(8.))
                        .child(self.spinner(109, c.muted))
                        .child("Waiting for Git…"),
                );
            }
            return body.child(
                row()
                    .w_full()
                    .justify_end()
                    .gap(px(8.))
                    .flex_shrink_0()
                    .child(pill("back-git", tr("Back"), false, c, cx, |t, w, cx| {
                        t.git.confirming = None;
                        t.git.message.update(cx, |s, c| s.focus(w, c))
                    }))
                    .child(pill(
                        "submit-git",
                        action.label(),
                        true,
                        c,
                        cx,
                        Self::submit_git,
                    )),
            );
        }
        let mut target = row()
            .w_full()
            .h(px(30.))
            .flex_shrink_0()
            .gap(px(7.))
            .child(label(tr("Commit to")).text_color(rgb(c.muted)))
            .child(space());
        for (i, name) in [plan.branch.clone(), "New branch".into()]
            .into_iter()
            .enumerate()
        {
            if i == 1 && plan.head.is_none() {
                break;
            }
            let current = git.new_branch == (i == 1);
            target = target.child(
                tile(("commit-target", i), cx, move |t, w, cx| {
                    t.git.new_branch = i == 1;
                    if t.git.new_branch {
                        t.git.branch.update(cx, |s, c| s.focus(w, c))
                    } else {
                        t.git.message.update(cx, |s, c| s.focus(w, c))
                    }
                })
                .max_w(px(174.))
                .gap(px(5.))
                .rounded(px(8.))
                .px(px(8.))
                .h(px(28.))
                .text_size(px(12.5))
                .when(current, |s| s.bg(rgb(c.badge)))
                .when(!current, |s| s.hover(move |s| s.bg(rgb(c.hover))))
                .child(icon(
                    if i == 0 {
                        "git-branch"
                    } else {
                        "git-branch-plus"
                    },
                    14.,
                    c.subtle,
                ))
                .child(label(name)),
            )
        }
        body = body.child(target);
        if git.new_branch {
            body = body.child(
                row()
                    .w_full()
                    .px(px(9.))
                    .h(px(34.))
                    .flex_shrink_0()
                    .bg(rgb(c.bg))
                    .rounded(px(10.))
                    .child(
                        Input::new(&git.branch)
                            .appearance(false)
                            .bordered(false)
                            .aria_label(tr("New branch name")),
                    ),
            )
        }
        let mut choose = tile("commit-include", cx, |t, _, _| {
            t.git.include = !t.git.include
        })
        .h(px(27.))
        .gap(px(8.))
        .text_size(px(13.));
        choose = choose
            .child(icon(
                if git.include {
                    "square-check"
                } else {
                    "square"
                },
                16.,
                if git.include { c.fg } else { c.muted },
            ))
            .child(tr("Include unstaged changes"));
        body = body.child(
            col()
                .w_full()
                .flex_shrink_0()
                .rounded(px(14.))
                .border_1()
                .border_color(rgb(c.badge))
                .bg(rgb(c.bg))
                .px(px(11.))
                .py(px(9.))
                .gap(px(6.))
                .child(
                    Textarea::new(&git.message)
                        .appearance(false)
                        .bordered(false)
                        .aria_label(tr("Commit message")),
                )
                .child(
                    row()
                        .w_full()
                        .gap(px(6.))
                        .child(choose)
                        .child(space())
                        .child(
                            label(format!("{selected} of {pending} files"))
                                .text_color(rgb(c.muted))
                                .text_size(px(12.5)),
                        ),
                ),
        );
        if selected > 0 {
            body = body.child(selected_files(4, cx));
        } else {
            body = body.child(div().text_color(rgb(c.muted)).text_size(px(12.5)).child(
                if pending == 0 {
                    "No changes to commit"
                } else if staged == 0 {
                    "Stage files in Review or include unstaged changes."
                } else {
                    "No files selected."
                },
            ))
        }
        let mut buttons = row().w_full().justify_end().gap(px(7.)).flex_shrink_0();
        for (id, action) in [
            ("push-only", Action::Push),
            ("commit-and-push", Action::CommitPush),
            ("commit-now", Action::Commit),
        ] {
            if action.pushing() && (plan.to.is_none() || git.new_branch) {
                continue;
            }
            let active = git.can_commit(action, cx);
            buttons = buttons.child(
                pill(
                    id,
                    action.label(),
                    action == Action::Commit,
                    c,
                    cx,
                    move |t, w, cx| t.prepare_git(action, w, cx),
                )
                .when(!active, |s| s.opacity(0.42).cursor_default()),
            )
        }
        body.child(buttons)
    }
    pub(super) fn run_git_utility(
        &mut self,
        op: &'static str,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        if self.git.busy {
            self.notify_success("Waiting for Git…", cx);
            return;
        }
        let dir = self.cwd();
        if dir.is_empty() {
            return;
        }
        self.git.busy = true;
        let account = self.session.account_epoch;
        let work = cx.background_executor().spawn(async move {
            match op {
                "fetch" => git::fetch_all(&dir),
                "pull" => git::pull_ff_only(&dir),
                "stash" => git::stash_save(&dir, ""),
                "stash_pop" => git::stash_pop(&dir),
                "pr" => match git::pr_status(&dir)? {
                    Some(pr) => Ok(format!("PR #{}: {} [{}]\n{}", pr.number, pr.title, pr.state, pr.url)),
                    None => Ok("Нет открытого PR для текущей ветки.".into()),
                },
                "pr_create" => {
                    let branch_name = crate::workspace::git::checkout::current(&dir)
                        .unwrap_or_else(|| "PR".into());
                    git::pr_create(&dir, &branch_name, "", true)
                }
                _ => anyhow::bail!("Unknown Git action"),
            }
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let result = work.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                if let Ok(ref msg) = result
                    && (op == "pr" || op == "pr_create")
                    && let Some(url) = msg.lines().find(|l| l.starts_with("https://"))
                {
                    t.open_url(url, w, cx);
                }
                t.git_finished(result, &t.cwd().clone(), account, false, w, cx);
            });
        })
        .detach();
    }
}
