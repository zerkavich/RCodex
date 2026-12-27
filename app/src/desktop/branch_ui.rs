//! Local checkout picker. Reads are tagged by window, account, directory and
//! draft. Confirmation is independent from committing or starting an agent.
use super::*;
use crate::workspace::git::checkout::{self, Choice, Inventory};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Picker {
    pub listing: bool,
    pub view: Option<Arc<Inventory>>,
    pub picked: Option<Choice>,
    pub problem: Option<String>,
    label_key: (String, String),
    label: Option<String>,
    slot: String,
    generation: u64,
}

impl Desktop {
    pub(super) fn track_checkout(&mut self, cx: &mut Cx) {
        let chat = self.chat();
        if !self.session.is_new() || chat.info.cwd.is_empty() || chat.temporary.is_some() {
            self.branches.label_key = Default::default();
            self.branches.label = None;
            return;
        }
        let key = (chat.info.cwd.clone(), chat.draft_id.clone());
        if key == self.branches.label_key {
            return;
        }
        self.branches.label_key = key.clone();
        self.branches.label = None;
        let dir = key.0.clone();
        let read = cx
            .background_executor()
            .spawn(async move { checkout::current(&dir) });
        cx.spawn(async move |weak, cx| {
            let name = read.await;
            let _ = weak.update(cx, |t, cx| {
                if t.branches.label_key == key {
                    t.branches.label = name;
                    cx.notify()
                }
            });
        })
        .detach()
    }
    pub(super) fn branch_button(&self, width: f32, c: Colors, cx: &mut Cx) -> Option<Tile> {
        let name = self.branches.label.as_ref()?;
        if self.branches.label_key.0 != self.chat().info.cwd {
            return None;
        }
        let small = width < 416.;
        Some(
            tile("project-branch", cx, Self::branch_picker)
                .h(px(28.))
                .gap(px(6.))
                .max_w(px(if small { 30. } else { width * 0.27 }))
                .rounded_md()
                .px(px(6.))
                .hover(move |s| s.bg(rgb(c.hover)))
                .child(icon("git-branch", 14., c.muted))
                .when(!small, |s| {
                    s.child(
                        label(name.clone())
                            .text_size(px(13. * self.prefs().zoom))
                            .text_color(rgb(c.muted)),
                    )
                    .child(icon("chevron-down", 12., c.muted))
                })
                .tooltip({
                    let name = name.clone();
                    move |w, cx| fast_tooltip(format!("{} · {name}", tr("Switch branch")), Some(340.), c, c.bg == 0xffffff, w, cx)
                }),
        )
    }
    pub(super) fn branch_picker(&mut self, w: &mut Win, cx: &mut Cx) {
        self.load_branches(false, w, cx)
    }
    pub(super) fn branch_create(&mut self, w: &mut Win, cx: &mut Cx) {
        self.load_branches(true, w, cx)
    }
    fn load_branches(&mut self, create: bool, w: &mut Win, cx: &mut Cx) {
        if self.git.busy {
            return;
        }
        self.branches.generation = self.branches.generation.wrapping_add(1);
        self.branches.slot = self.chat().draft_id.clone();
        self.branches.view = None;
        self.branches.picked = None;
        self.branches.problem = None;
        self.branches.listing = false;
        let modal = if create {
            Modal::CreateBranch
        } else {
            Modal::LocalBranches
        };
        self.show_modal(modal, w, cx);
        let dir = self.chat().info.cwd.clone();
        if dir.is_empty() {
            self.branches.problem = Some("Choose a Git project first.".into());
            return;
        }
        self.branches.listing = true;
        let generation = self.branches.generation;
        let epoch = self.session.account_epoch;
        let read = cx
            .background_executor()
            .spawn(async move { checkout::list(&dir) });
        cx.spawn_in(w, async move |weak, ctx| {
            let result = read.await;
            let _ = weak.update(ctx, |t, cx| {
                if epoch != t.session.account_epoch || t.branches.generation != generation {
                    return;
                }
                t.branches.listing = false;
                if t.modal != Some(modal) {
                    return;
                }
                match result {
                    Ok(view)
                        if t.chat().info.cwd == view.cwd
                            && t.chat().draft_id == t.branches.slot =>
                    {
                        t.branches.label = Some(view.branch.clone());
                        t.branches.view = Some(Arc::new(view))
                    }
                    Ok(_) => {
                        t.branches.problem =
                            Some("The active project changed. Reopen the branch list.".into())
                    }
                    Err(e) => t.branches.problem = Some(e.to_string()),
                }
                cx.notify()
            });
        })
        .detach()
    }
    pub(super) fn branch_rows(&self, query: &str) -> Vec<(String, String, &'static str, String)> {
        let mut out = vec![];
        let Some(view) = &self.branches.view else {
            return out;
        };
        for e in view
            .entries
            .iter()
            .filter(|b| b.name != view.branch && b.name.to_lowercase().contains(query))
            .take(300)
        {
            let note = if e.occupied {
                "Open in another worktree".into()
            } else {
                format!("Local · {}", &e.oid[..8])
            };
            out.push((e.name.clone(), note, "git-branch", e.name.clone()))
        }
        let hint = if view.files > 0 {
            "Commit changes before creating a branch"
        } else {
            "Start from the current commit"
        };
        out.push((
            "Create and checkout new branch…".into(),
            hint.into(),
            "plus",
            String::new(),
        ));
        out
    }
    pub(super) fn pick_branch(&mut self, value: &str, w: &mut Win, cx: &mut Cx) {
        if self.git.busy {
            return;
        }
        let Some(view) = &self.branches.view else {
            return;
        };
        if self.chat().draft_id != self.branches.slot || self.chat().info.cwd != view.cwd {
            return;
        }
        if value.is_empty() {
            let seed = self.query.read(cx).value().trim().to_string();
            let seed = (!seed.is_empty() && view.create_error(&seed).is_none()).then_some(seed);
            self.show_modal(Modal::CreateBranch, w, cx);
            if let Some(text) = seed {
                self.query.update(cx, |input, c| {
                    let end = text.len();
                    input.set_value(text, w, c);
                    input.set_selected_range(end..end, c)
                })
            }
        } else if let Some(e) = view.entries.iter().find(|v| v.name == value) {
            self.branches.picked = Some(Choice::Existing(e.clone()));
            self.show_modal(Modal::SwitchBranch, w, cx)
        }
    }
    fn selected_branch(&self, cx: &App) -> Option<Choice> {
        match self.modal? {
            Modal::SwitchBranch => self.branches.picked.clone(),
            Modal::CreateBranch => Some(Choice::Create(
                self.query.read(cx).value().trim().to_string(),
            )),
            _ => None,
        }
    }
    fn branch_issue(&self, view: &Inventory, target: &Choice) -> Option<String> {
        if self.branches.slot != self.chat().draft_id || view.cwd != self.chat().info.cwd {
            return Some("Reopen the branch list for this project.".into());
        }
        if self.files.dirty() || self.files.saving() {
            return Some("Save or discard open file edits before switching.".into());
        }
        if self.session.chats.values().any(|c| {
            let root = Path::new(&view.root);
            (Path::new(&c.info.cwd).starts_with(root) || c.info.cwd == view.cwd)
                && (c.busy() || self.session.client.running(&c.info.id).is_some())
        }) {
            return Some("Wait for running work in this project to finish.".into());
        }
        view.validate(target).err().map(|e| e.to_string())
    }
    pub(super) fn branch_summary(&self, c: Colors, cx: &mut Cx) -> Div {
        if let Some(error) = &self.branches.problem {
            return row()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .text_color(rgb(c.bad))
                        .text_size(px(13.))
                        .child(error.clone()),
                )
                .child(pill(
                    "refresh-branches",
                    tr("Refresh"),
                    false,
                    c,
                    cx,
                    Self::branch_picker,
                ));
        }
        let Some(view) = &self.branches.view else {
            return div()
                .text_size(px(13.))
                .text_color(rgb(c.muted))
                .child(tr("Loading branches…"));
        };
        let mut row = row()
            .gap(px(7.))
            .text_size(px(13.))
            .text_color(rgb(c.muted))
            .child(icon("git-branch", 15., c.muted))
            .child(label(view.branch.clone()).flex_1());
        if view.files > 0 {
            row = row.child(format!(
                "Uncommitted · {} {}",
                view.files,
                if view.files == 1 { "file" } else { "files" }
            ))
        }
        row.child(button(
            "refresh-branches",
            "refresh-cw",
            "Refresh branches",
            c,
            cx,
            Self::branch_picker,
        ))
    }
    pub(super) fn checkout_dialog(&self, c: Colors, cx: &mut Cx) -> Div {
        let mut body = col().w_full().gap(px(14.)).text_size(px(13.));
        let create = self.modal == Some(Modal::CreateBranch);
        let Some(view) = &self.branches.view else {
            return body.child(self.branch_summary(c, cx));
        };
        let Some(target) = self.selected_branch(cx) else {
            return body;
        };
        let problem = self.branch_issue(view, &target);
        let fine = problem.is_none() && !self.git.busy && self.branches.problem.is_none();
        let destination = if target.name().is_empty() {
            "new-branch"
        } else {
            target.name()
        };
        body=body.child(div().text_color(rgb(c.muted)).child(view.root.clone()))
            .child(row().gap(px(7.)).child(icon("git-branch",15.,c.muted)).child(label(view.branch.clone()).max_w(px(156.)))
                .child(icon("arrow-right",14.,c.muted)).child(label(destination.to_owned()).flex_1()))
            .child(div().text_color(rgb(c.muted)).child(tr("Updates the local checkout. Other windows using this project will see the same files.")));
        if let Some(msg) = self
            .branches
            .problem
            .clone()
            .or(problem)
            .filter(|_| !target.name().is_empty() || view.files != 0 || view.head.is_none())
        {
            body = body.child(div().text_color(rgb(c.bad)).child(msg))
        }
        let primary = if self.git.busy {
            "Switching…"
        } else if create {
            "Create and checkout"
        } else {
            tr("Switch branch")
        };
        body.child(
            row()
                .justify_end()
                .gap(px(8.))
                .child(pill("cancel-switch", tr("Cancel"), false, c, cx, |t, w, cx| {
                    t.dismiss(w, cx)
                }))
                .when(view.files > 0 || view.head.is_none(), |s| {
                    s.child(pill(
                        "commit-first",
                        "Commit changes…",
                        true,
                        c,
                        cx,
                        Self::git_dialog,
                    ))
                })
                .when(view.files == 0 && view.head.is_some(), |s| {
                    s.child(
                        pill("apply-switch", primary, true, c, cx, move |t, w, cx| {
                            if fine {
                                t.apply_checkout(w, cx)
                            }
                        })
                        .opacity(if fine { 1. } else { 0.45 }),
                    )
                }),
        )
    }
    pub(super) fn apply_checkout(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.git.busy || self.branches.problem.is_some() {
            return;
        }
        let (Some(view), Some(choice)) = (self.branches.view.clone(), self.selected_branch(cx))
        else {
            return;
        };
        if self.branch_issue(&view, &choice).is_some() {
            return;
        }
        self.git.busy = true;
        let account = self.session.account_epoch;
        let generation = self.branches.generation;
        let root = view.root.clone();
        let dir = view.cwd.clone();
        let job = cx
            .background_executor()
            .spawn(async move { checkout::apply(&view, &choice) });
        cx.spawn_in(w, async move |weak, ctx| {
            let result = job.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                t.git.busy = false;
                if account != t.session.account_epoch {
                    return;
                }
                let same = generation == t.branches.generation
                    && matches!(t.modal, Some(Modal::CreateBranch | Modal::SwitchBranch));
                let active = t.chat().info.cwd == dir;
                t.branches.label_key = Default::default();
                match result {
                    Ok(name) => {
                        if active {
                            t.session.chat_mut().info.branch = name.clone()
                        }
                        if same {
                            t.dismiss(w, cx)
                        }
                        t.notify_success(format!("{} {name}", tr("Switched to")), cx)
                    }
                    Err(e) if same => t.branches.problem = Some(e.to_string()),
                    Err(e) => t.session.banner = Some(e.to_string()),
                }
                t.files.checkout_changed(Path::new(&root));
                if active && t.panel == Some(Panel::Files) {
                    t.show_files(w, cx)
                }
                if active && t.panel == Some(Panel::Review) {
                    t.refresh_review(w, cx)
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
}
