use super::*;
use workspace::review::{File, Kind, Patch, Scope};
mod branches;
mod comments;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use workspace::diff_layout::{self as layout, Cells, Layout, Mode, Piece};

struct Cache {
    patch: Arc<Patch>,
    options: layout::Settings,
    folded: HashSet<String>,
    plan: Arc<Layout>,
}
fn stamp(file: &File) -> u64 {
    let mut h = DefaultHasher::new();
    file.path.hash(&mut h);
    file.flag.hash(&mut h);
    for line in &file.lines {
        line.text.hash(&mut h)
    }
    h.finish()
}
impl ReviewPane {
    fn projection(&mut self, patch: Arc<Patch>, options: layout::Settings) -> Arc<Layout> {
        if let Some(cache) = &self.cache
            && Arc::ptr_eq(&cache.patch, &patch)
            && cache.folded == self.folded
            && cache.options == options
        {
            return cache.plan.clone();
        }
        if self
            .cache
            .as_ref()
            .is_none_or(|v| !Arc::ptr_eq(&v.patch, &patch))
        {
            let stamps = patch.files.iter().map(stamp).collect::<Vec<_>>();
            if !self.viewed.is_empty()
                && let Some(previous) = &self.cache
            {
                let present = stamps.iter().copied().collect::<HashSet<_>>();
                for (file, key) in previous.patch.files.iter().zip(&self.stamps) {
                    if self.viewed.contains(key) && !present.contains(key) {
                        self.folded.remove(&file.path);
                    }
                }
                self.viewed.retain(|key| present.contains(key))
            }
            self.stamps = stamps;
        }
        let plan = Arc::new(Layout::make(&patch, options, &self.folded));
        self.cache = Some(Cache {
            patch,
            options,
            folded: self.folded.clone(),
            plan: plan.clone(),
        });
        plan
    }
    pub(super) fn filter_generated(&mut self) {
        self.skip_generated = !self.skip_generated;
        self.find.source = None;
        self.ensure_search();
        self.scroll = UniformListScrollHandle::new();
    }
    fn mark_file(&mut self, index: usize, path: &str, key: u64) {
        if self.stamps.get(index).copied() != Some(key) {
            return;
        }
        if let Some(file) = self.patch().files.get(index)
            && file.path == path
            && stamp(file) == key
        {
            if self.viewed.remove(&key) {
                self.folded.remove(path);
            } else {
                self.viewed.insert(key);
                self.folded.insert(path.to_string());
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct PendingRevert {
    pub(super) dir: String,
    pub(super) path: String,
    pub(super) change: workspace::git::Change,
    pub(super) version: [u8; 32],
}

pub(super) fn group_chat_cards(
    files: &[File],
    skip_generated: bool,
) -> Vec<(usize, String, String)> {
    files
        .iter()
        .enumerate()
        .filter(|(_, f)| !skip_generated || !layout::generated(&f.path))
        .map(|(i, f)| {
            let norm = f.path.replace('\\', "/");
            let (dir, name) = norm
                .rsplit_once('/')
                .map(|(d, n)| (d.to_owned(), n.to_owned()))
                .unwrap_or_else(|| (String::new(), norm));
            (i, name, dir)
        })
        .collect()
}

pub(super) fn format_ask_diff_context(file: &File, scope_label: &str) -> (String, String) {
    let prompt = format!(
        "Разбери изменения в `{}` ({scope_label}, +{} / −{}). ",
        file.path, file.added, file.removed
    );
    let mut diff = format!("diff --git a/{} b/{}\n", file.path, file.path);
    for line in file.lines.iter().take(400) {
        diff.push_str(&line.text);
        diff.push('\n');
    }
    if file.lines.len() > 400 {
        diff.push_str("… (diff усечён до 400 строк)\n");
    }
    (prompt, diff)
}

#[derive(Default)]
pub(super) struct ReviewPane {
    find: DiffSearch,
    note: Option<comments::Note>,
    pub(super) pending_revert: Option<PendingRevert>,
    jump: Option<String>,
    pub(super) branches: branches::Branches,
    cache: Option<Cache>,
    stamps: Vec<u64>,
    viewed: HashSet<u64>,
    reveal: Option<(usize, usize, usize)>,
    pub(super) skip_generated: bool,
    dir: String,
    epoch: u64,
    pub(super) loading: bool,
    scope: Scope,
    pub(super) snapshot: Review,
    turn: Arc<Patch>,
    chat_patch: Arc<Patch>,
    chat_patch_key: (String, usize, u64),
    message: Arc<Patch>,
    message_id: String,
    message_slot: String,
    message_revision: u64,
    folded: HashSet<String>,
    scroll: UniformListScrollHandle,
    chat_cards_scroll: ScrollHandle,
}
impl ReviewPane {
    pub(super) fn visible_files(&self) -> Vec<(String, usize, usize, bool)> {
        self.patch()
            .files
            .iter()
            .enumerate()
            .filter(|(_, file)| !self.skip_generated || !layout::generated(&file.path))
            .map(|(i, file)| {
                (
                    file.path.clone(),
                    file.added,
                    file.removed,
                    self.stamps.get(i).is_some_and(|v| self.viewed.contains(v)),
                )
            })
            .collect()
    }
    pub(super) fn forget_edit(&mut self) {
        if self.scope == Scope::Message {
            self.select(Scope::All)
        }
        self.message_id.clear();
        self.message_slot.clear();
        self.message = Arc::default();
        self.turn = Arc::default();
    }
    pub(super) fn jump(&mut self, path: &str) {
        self.folded.remove(path);
        self.jump = Some(path.to_string())
    }
    pub(super) fn discard_note(&mut self) {
        self.note = None
    }
    pub(super) fn select(&mut self, scope: Scope) {
        self.jump = None;
        self.scope = scope;
        self.folded.clear();
        self.reveal = None;
        self.scroll = UniformListScrollHandle::new()
    }
    pub(super) fn has_chat_file(&self, rel: &str) -> bool {
        let norm = rel.replace('\\', "/");
        self.chat_patch
            .files
            .iter()
            .any(|f| f.path.replace('\\', "/") == norm)
    }
    fn patch(&self) -> Arc<Patch> {
        match self.scope {
            Scope::All => &self.snapshot.all,
            Scope::Turn => &self.turn,
            Scope::Chat => &self.chat_patch,
            Scope::Message => &self.message,
            Scope::Staged => &self.snapshot.staged,
            Scope::Unstaged => &self.snapshot.working,
            Scope::Branch => &self.branches.patch,
        }
        .clone()
    }
}

impl Desktop {
    pub(super) fn refresh_review(&mut self, w: &mut Win, cx: &mut Cx) {
        let dir = self.cwd();
        if self.review.dir != dir {
            let epoch = self.review.epoch;
            self.review = ReviewPane {
                dir: dir.clone(),
                epoch,
                ..Default::default()
            }
        }
        if self.review.scope == Scope::Branch && !self.review.branches.base.is_empty() {
            self.select_base(self.review.branches.base.clone(), w, cx)
        }
        self.review.loading = true;
        self.review.epoch += 1;
        let epoch = self.review.epoch;
        let identity = self.session.account_epoch;
        let path = dir.clone();
        let read = cx.background_executor().spawn(async move {
            workspace::review::snapshot(&dir).unwrap_or_else(|err| Review {
                error: Some(err.to_string()),
                ..Default::default()
            })
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let review = read.await;
            let _ = weak.update(ctx, |t, cx| {
                if t.session.account_epoch == identity
                    && t.review.epoch == epoch
                    && t.review.dir == path
                {
                    t.review.snapshot = review;
                    t.review.loading = false;
                    cx.notify()
                }
            });
        })
        .detach();
    }
    pub(super) fn update_stage(&mut self, name: &str, unstage: bool, w: &mut Win, cx: &mut Cx) {
        self.review.ensure_search();
        let state = &self.review;
        if self.git.busy
            || state.loading
            || state.dir != self.cwd()
            || matches!(state.scope, Scope::Turn | Scope::Message | Scope::Branch)
        {
            return;
        }
        let Some(change) = state.snapshot.actions.get(name).cloned() else {
            return;
        };
        let Some(index) = state.snapshot.version else {
            return;
        };
        let path = name.to_owned();
        let dir = self.cwd();
        let origin = dir.clone();
        let account = self.session.account_epoch;
        self.git.busy = true;
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            workspace::git::stage(&dir, &path, &change, &index, unstage).map(|()| {
                if unstage {
                    "File unstaged".to_string()
                } else {
                    "File staged".to_string()
                }
            })
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let result = task.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                t.git_finished(result, &origin, account, false, w, cx)
            });
        })
        .detach()
    }
    pub(super) fn request_revert_file(&mut self, name: &str, w: &mut Win, cx: &mut Cx) {
        let state = &self.review;
        if self.git.busy
            || state.loading
            || state.dir != self.cwd()
            || matches!(state.scope, Scope::Turn | Scope::Message | Scope::Branch)
        {
            return;
        }
        let Some(change) = state.snapshot.actions.get(name).cloned() else {
            return;
        };
        if let Err(err) = workspace::git::can_restore_tracked(name, &change) {
            self.session.banner = Some(err.to_string());
            cx.notify();
            return;
        }
        let Some(version) = state.snapshot.version else {
            return;
        };
        self.review.pending_revert = Some(PendingRevert {
            dir: self.cwd(),
            path: name.to_owned(),
            change,
            version,
        });
        self.show_modal(Modal::RevertFile, w, cx);
    }
    pub(super) fn confirm_revert_file(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some(req) = self.review.pending_revert.take() else {
            self.dismiss(w, cx);
            return;
        };
        self.dismiss(w, cx);
        if self.git.busy || req.dir != self.cwd() {
            return;
        }
        let origin = req.dir.clone();
        let account = self.session.account_epoch;
        self.git.busy = true;
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            workspace::git::restore_file(&req.dir, &req.path, &req.change, &req.version)
                .map(|()| format!("Откат выполнен: {}", req.path))
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let result = task.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                t.git_finished(result, &origin, account, false, w, cx)
            });
        })
        .detach();
    }
    pub(super) fn ask_about_diff(&mut self, path: &str, w: &mut Win, cx: &mut Cx) {
        let patch = self.review.patch();
        let Some(file) = patch.files.iter().find(|f| f.path == path) else {
            return;
        };
        let scope_label =
            if self.review.scope == Scope::Branch && !self.review.branches.label.is_empty() {
                self.review.branches.label.clone()
            } else {
                self.review.scope.label().to_owned()
            };
        let (prompt, diff_text) = format_ask_diff_context(file, &scope_label);
        let has_lines = !file.lines.is_empty();
        let rel_path = file.path.clone();
        if self.last_bounds.0 < 700. {
            self.close_panel(w, cx);
        } else {
            self.web_zoom = false;
        }
        let mut attached_path = None;
        if has_lines {
            match media::pasted_text_file(&diff_text) {
                Ok(p) => attached_path = Some(p.to_string_lossy().into_owned()),
                Err(_) => {
                    let abs = PathBuf::from(self.cwd()).join(&rel_path);
                    if abs.exists() {
                        attached_path = Some(abs.to_string_lossy().into_owned());
                    }
                }
            }
        } else {
            let abs = PathBuf::from(self.cwd()).join(&rel_path);
            if abs.exists() {
                attached_path = Some(abs.to_string_lossy().into_owned());
            }
        }
        let main = self.session.chat_mut();
        if let Some(p) = attached_path
            && !main.draft.files.contains(&p)
        {
            main.draft.files.push(p);
        }
        if !main.draft.text.is_empty() {
            main.draft.text.push_str("\n\n");
        }
        main.draft.text.push_str(&prompt);
        main.draft_version += 1;
        self.sync_editor(w, cx);
        self.focus_editor(w, cx);
        cx.notify();
    }
    pub(super) fn ask_about_edit(
        &mut self,
        msg_id: &str,
        file_idx: Option<usize>,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        let Some(msg) = self.chat().messages.iter().find(|m| m.id == msg_id) else {
            return;
        };
        let Some(set) = msg.edits.clone() else {
            return;
        };
        let patch = Patch::for_message(&self.cwd(), &set);
        let target_file = match file_idx {
            Some(i) => patch.files.get(i).or_else(|| patch.files.first()),
            None => patch.files.first(),
        };
        let Some(file) = target_file else {
            return;
        };
        let (prompt, diff_text) = format_ask_diff_context(file, "Изменения в чате");
        let has_lines = !file.lines.is_empty();
        let rel_path = file.path.clone();
        let mut attached_path = None;
        if has_lines {
            match media::pasted_text_file(&diff_text) {
                Ok(p) => attached_path = Some(p.to_string_lossy().into_owned()),
                Err(_) => {
                    let abs = PathBuf::from(self.cwd()).join(&rel_path);
                    if abs.exists() {
                        attached_path = Some(abs.to_string_lossy().into_owned());
                    }
                }
            }
        } else {
            let abs = PathBuf::from(self.cwd()).join(&rel_path);
            if abs.exists() {
                attached_path = Some(abs.to_string_lossy().into_owned());
            }
        }
        let main = self.session.chat_mut();
        if let Some(p) = attached_path
            && !main.draft.files.contains(&p)
        {
            main.draft.files.push(p);
        }
        if !main.draft.text.is_empty() {
            main.draft.text.push_str("\n\n");
        }
        main.draft.text.push_str(&prompt);
        main.draft_version += 1;
        self.sync_editor(w, cx);
        self.focus_editor(w, cx);
        cx.notify();
    }
    pub(super) fn inspect_edit(
        &mut self,
        id: &str,
        focus: Option<usize>,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        let Some(m) = self
            .chat()
            .messages
            .iter()
            .find(|m| m.id == id)
            .or_else(|| {
                self.session
                    .workers
                    .timeline
                    .messages
                    .iter()
                    .find(|m| m.id == id)
            })
        else {
            return;
        };
        let Some(set) = m.edits.clone() else { return };
        let revision = m.output_revision;
        self.open_panel(Panel::Review, w, cx);
        self.review.message_id = id.into();
        self.review.message_slot = self.chat().draft_id.clone();
        self.review.message_revision = revision;
        self.review.message = Arc::new(Patch::for_message(&self.cwd(), &set));
        self.review.select(Scope::Message);
        if let Some(file) = focus.and_then(|i| set.files.get(i)) {
            self.review.jump(&file.label(&self.cwd()))
        }
        cx.notify()
    }
    pub(super) fn review_view(&mut self, width: f32, cx: &mut Cx) -> Div {
        let c = self.colors();
        if !self.review.message_id.is_empty() {
            let current = self
                .chat()
                .messages
                .iter()
                .find(|m| m.id == self.review.message_id)
                .filter(|_| self.review.message_slot == self.chat().draft_id);
            if let Some((revision, set)) =
                current.and_then(|m| Some((m.output_revision, m.edits.clone()?)))
            {
                if revision != self.review.message_revision {
                    self.review.message_revision = revision;
                    self.review.message = Arc::new(Patch::for_message(&self.cwd(), &set));
                }
            } else {
                self.review.forget_edit()
            }
        }
        if self.review.turn.raw != self.chat().diff {
            let first = self.review.turn.raw.is_empty();
            self.review.turn = Arc::new(Patch::parse(self.chat().diff.clone()));
            if self.review.turn.raw.is_empty() {
                if self.review.scope == Scope::Turn {
                    self.review.select(Scope::All)
                }
            } else if first && self.review.scope != Scope::Message {
                self.review.select(Scope::Turn)
            }
        }
        // Build/refresh aggregated chat edits patch for non-Git repos & "Изменения в чате" tab.
        let edit_rev: u64 = self
            .chat()
            .messages
            .iter()
            .filter_map(|m| m.edits.as_ref().map(|e| m.output_revision.wrapping_add(e.files.len() as u64)))
            .fold(0u64, |acc, v| acc.wrapping_mul(31).wrapping_add(v));
        let chat_key = (
            self.chat().draft_id.clone(),
            self.chat().messages.len(),
            edit_rev,
        );
        if self.review.chat_patch_key != chat_key {
            self.review.chat_patch_key = chat_key;
            let built = Patch::for_chat(&self.cwd(), &self.chat().messages);
            self.review.chat_patch = Arc::new(built);
        }
        // If current folder is not a Git repository and the chat has edited files,
        // automatically switch to "Изменения в чате" instead of showing the Git error placeholder.
        if self.review.snapshot.error.is_some()
            && !self.review.chat_patch.files.is_empty()
            && matches!(self.review.scope, Scope::All | Scope::Staged | Scope::Unstaged)
        {
            self.review.select(Scope::Chat);
        }
        self.review.ensure_search();
        let patch = self.review.patch();
        let settings = layout::Settings {
            cell_width: (self.code_width(cx) * 100.).ceil() as usize,
            mode: self.prefs().diff_mode,
            width: width.max(1.) as usize,
            wrap: self.prefs().diff_wrap,
            symbols: self.prefs().diff_symbols,
            skip_generated: self.review.skip_generated,
        };
        let plan = self.review.projection(patch.clone(), settings);
        if let Some((file, line, byte)) = self.review.reveal.take()
            && let Some(index) = plan.rows.iter().position(|r| r.matches(file, line, byte))
        {
            self.review
                .scroll
                .scroll_to_item_strict(index, gpui::ScrollStrategy::Center)
        }
        if let Some(path) = self.review.jump.take()
            && let Some(index) = plan
                .rows
                .iter()
                .position(|r| matches!(r.cells, Cells::Header) && patch.files[r.file].path == path)
        {
            self.review
                .scroll
                .scroll_to_item_strict(index, gpui::ScrollStrategy::Top)
        }
        let state = &self.review;
        let mut tabs = row()
            .id("review-scopes")
            .w_full()
            .overflow_x_scroll()
            .px(px(9.))
            .h(px(39.))
            .flex_shrink_0()
            .gap(px(3.));
        let has_git_error = state.snapshot.error.is_some();
        for (i, scope) in Scope::ITEMS.into_iter().enumerate() {
            if scope == Scope::Message && state.message_id.is_empty() {
                continue;
            }
            if scope == Scope::Turn && state.turn.raw.is_empty() {
                continue;
            }
            if scope == Scope::Chat && state.chat_patch.files.is_empty() {
                continue;
            }
            if has_git_error
                && !state.chat_patch.files.is_empty()
                && matches!(scope, Scope::All | Scope::Staged | Scope::Unstaged | Scope::Branch)
            {
                continue;
            }
            let current = scope == state.scope;
            let title = if width < 410. {
                match scope {
                    Scope::All => "All",
                    Scope::Turn => "Turn",
                    Scope::Chat => "Чат",
                    _ => scope.label(),
                }
            } else {
                scope.label()
            };
            tabs = tabs.child(
                tile(("scope", i), cx, move |t, w, cx| {
                    if scope == Scope::Branch
                        && (t.review.branches.base.is_empty() || t.review.scope == Scope::Branch)
                    {
                        t.choose_base(w, cx)
                    } else if scope == Scope::Branch {
                        t.select_base(t.review.branches.base.clone(), w, cx)
                    } else {
                        t.review.select(scope)
                    }
                })
                .rounded(px(8.))
                .px(px(if width < 410. { 6. } else { 9. }))
                .h(px(26.))
                .flex_shrink_0()
                .when(current, |s| s.bg(rgb(c.raised)))
                .when(!current, |s| s.hover(move |s| s.bg(rgb(c.hover))))
                .text_size(px(12.7))
                .text_color(rgb(if current { c.fg } else { c.muted }))
                .child(tr(title)),
            )
        }
        let mut view = col().w_full().flex_1().child(tabs);
        if self.finder.place == Some(find_chat::Where::Diff) {
            view = view.child(self.finder_bar(width, c, cx))
        }
        if state.scope == Scope::Branch {
            if state.branches.busy {
                return view.child(
                    label(tr("Comparing commits…"))
                        .p(px(16.))
                        .text_color(rgb(c.muted)),
                );
            }
            if let Some(err) = &state.branches.error {
                return view.child(
                    col()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .p(px(18.))
                        .gap(px(10.))
                        .text_color(rgb(c.muted))
                        .child(div().child(tr(err).to_owned()).text_size(px(13.)))
                        .child(pill(
                            "diff-base",
                            "Choose branch",
                            false,
                            c,
                            cx,
                            Self::choose_base,
                        )),
                );
            }
        } else if !matches!(state.scope, Scope::Turn | Scope::Message | Scope::Chat) {
            if state.loading {
                return view.child(
                    label(tr("Checking changes…"))
                        .p(px(16.))
                        .text_color(rgb(c.muted)),
                );
            }
            if let Some(err) = &state.snapshot.error {
                return view.child(
                    col()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .p(px(18.))
                        .gap(px(10.))
                        .text_color(rgb(c.muted))
                        .child(icon("git-branch", 22., c.muted))
                        .child(div().child(tr(err).to_owned()).text_size(px(13.)))
                        .child(pill(
                            "diff-folder",
                            tr("Choose project"),
                            false,
                            c,
                            cx,
                            |t, w, cx| t.show_modal(Modal::Project, w, cx),
                        )),
                );
            }
        }
        let branch = match state.scope {
            Scope::Branch => state.branches.label.clone(),
            Scope::Message => tr("Chat message").to_owned(),
            Scope::Turn => "Latest turn".to_owned(),
            Scope::Chat => tr("Изменения в чате").to_owned(),
            _ => state.snapshot.branch.clone(),
        };
        let hint = if state.scope == Scope::Branch {
            state.branches.details.clone()
        } else {
            "Compare branches".to_owned()
        };
        let count = plan.files;
        let fold_all = patch.files.iter().any(|f| {
            !state.folded.contains(&f.path)
                && (!state.skip_generated || !layout::generated(&f.path))
        });
        view = view.child(
            row()
                .w_full()
                .px(px(13.))
                .gap(px(7.))
                .h(px(36.))
                .flex_shrink_0()
                .text_size(px(12.5))
                .text_color(rgb(c.subtle))
                .child(
                    tile("branch-selector", cx, Self::choose_base)
                        .h(px(27.))
                        .px(px(5.))
                        .rounded(px(7.))
                        .flex_1()
                        .min_w_0()
                        .gap(px(6.))
                        .hover(move |s| s.bg(rgb(c.hover)))
                        .child(icon("git-branch", 14., c.subtle))
                        .child(label(branch).flex_initial())
                        .child(icon("chevron-down", 12., c.muted))
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
                        .tooltip(move |w, cx| fast_tooltip(hint.clone(), Some(340.), c, c.bg == 0xffffff, w, cx)),
                )
                .when(count > 0, |s| {
                    s.child(
                        tile("jump-to-file", cx, |t, w, cx| {
                            t.show_modal(Modal::ChangedFiles, w, cx)
                        })
                        .h(px(25.))
                        .rounded(px(7.))
                        .px(px(4.))
                        .gap(px(5.))
                        .hover(move |e| e.bg(rgb(c.hover)))
                        .child(icon("files", 14., c.muted))
                        .when(width > 414., |r| {
                            r.child(label(crate::i18n::file_count(count)).text_color(rgb(c.muted)))
                        })
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
                        .tooltip(move |w, cx| fast_tooltip(tr("Jump to file"), None, c, c.bg == 0xffffff, w, cx)),
                    )
                })
                .child(label(format!("+{}", plan.added)).text_color(rgb(c.good)))
                .child(label(format!("−{}", plan.removed)).text_color(rgb(c.bad)))
                .child(button(
                    "fold-all",
                    if fold_all {
                        "chevrons-down-up"
                    } else {
                        "chevrons-up-down"
                    },
                    if fold_all {
                        "Collapse all"
                    } else {
                        "Expand all"
                    },
                    c,
                    cx,
                    move |t, _, _| {
                        t.review.folded = if fold_all {
                            t.review
                                .patch()
                                .files
                                .iter()
                                .map(|f| f.path.clone())
                                .collect()
                        } else {
                            HashSet::new()
                        }
                    },
                ))
                .child(button(
                    "diff-layout",
                    match self.prefs().diff_mode {
                        Mode::Auto => "settings-2",
                        Mode::Split => "columns-2",
                        Mode::Unified => "rows-2",
                    },
                    "Diff display",
                    c,
                    cx,
                    |t, _, _| t.popup(Menu::DiffDisplay),
                ))
                .when(self.linked_worktree_badge(&self.cwd()).is_some(), |r| {
                    let wt_merge_dir = self.cwd();
                    let wt_del_dir = self.cwd();
                    r.child(button(
                        "wt-merge",
                        "git-merge",
                        tr("Перенести изменения в базовую ветку"),
                        c,
                        cx,
                        move |t, w, cx| {
                            t.request_worktree_action(wt_merge_dir.clone(), false, w, cx)
                        },
                    ))
                    .child(button(
                        "wt-remove",
                        "trash",
                        tr("Удалить worktree"),
                        c,
                        cx,
                        move |t, w, cx| {
                            t.request_worktree_action(wt_del_dir.clone(), true, w, cx)
                        },
                    ))
                })
                .child(button(
                    "copy-patch",
                    "copy",
                    "Copy diff",
                    c,
                    cx,
                    |t, _, cx| {
                        let p = t.review.patch();
                        if !p.raw.is_empty() {
                            clipboard(p.raw.clone(), cx)
                        }
                    },
                )),
        );
        if count == 0 && !patch.files.is_empty() {
            return view.child(
                col()
                    .w_full()
                    .flex_1()
                    .justify_center()
                    .items_center()
                    .gap(px(9.))
                    .text_color(rgb(c.muted))
                    .child(label(tr("Generated files are hidden")))
                    .child(pill(
                        "show-generated",
                        "Show all files",
                        false,
                        c,
                        cx,
                        |t, _, _| t.review.filter_generated(),
                    )),
            );
        }
        if count == 0 {
            return view.child(
                col()
                    .w_full()
                    .flex_1()
                    .justify_center()
                    .items_center()
                    .gap(px(9.))
                    .text_color(rgb(c.muted))
                    .child(icon("check", 24., c.muted))
                    .child(tr("No changes")),
            );
        }
        if plan.partial {
            view = view.child(
                label(tr("Only part of this diff fits in the review."))
                    .px(px(12.))
                    .text_size(px(12.))
                    .text_color(rgb(c.muted)),
            )
        }
        if state.scope == Scope::Chat {
            let cards = group_chat_cards(&patch.files, state.skip_generated);
            let light = self.prefs().light;
            let mono = self.prefs().fonts.mono();
            let font_sz = 12.2 * self.prefs().fonts.scale();
            let mut list = col()
                .id("chat-changes-cards")
                .track_scroll(&state.chat_cards_scroll)
                .overflow_y_scroll()
                .flex_1()
                .w_full()
                .min_h_0()
                .p(px(12.))
                .gap(px(12.));
            for (file_idx, name, dir) in cards {
                let file = &patch.files[file_idx];
                let path = file.path.clone();
                let toggle_path = path.clone();
                let ask_path = path.clone();
                let open_path = path.clone();
                let folded = state.folded.contains(&path);
                let has_lines = !file.lines.is_empty();
                let (file_icon, file_tint) = match file.flag {
                    "Added" | "Untracked" => ("file-plus", c.good),
                    "Deleted" => ("file-minus", c.bad),
                    _ => ("file-code", c.muted),
                };
                let tip_path = path.clone();
                let header = row()
                    .w_full()
                    .h(px(36.))
                    .flex_shrink_0()
                    .px(px(10.))
                    .gap(px(6.))
                    .items_center()
                    .bg(rgb(c.raised))
                    .when(!folded && has_lines, |s| {
                        s.border_b_1().border_color(rgb(c.border))
                    })
                    .child(
                        tile(("chat-card-toggle", file_idx), cx, move |t, _, _| {
                            if !t.review.folded.remove(&toggle_path) {
                                t.review.folded.insert(toggle_path.clone());
                            }
                        })
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .gap(px(6.))
                        .items_center()
                        .child(icon(
                            if !has_lines {
                                "file"
                            } else if folded {
                                "chevron-right"
                            } else {
                                "chevron-down"
                            },
                            13.,
                            c.muted,
                        ))
                        .child(icon(file_icon, 13.5, file_tint))
                        .child(
                            label(name)
                                .flex_shrink_0()
                                .max_w(px((width * 0.45).max(120.)))
                                .text_size(px(12.7))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(c.fg)),
                        )
                        .when(!dir.is_empty(), |s| {
                            s.child(
                                label(dir)
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(11.5))
                                    .text_color(rgb(c.muted)),
                            )
                        })
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
                        .tooltip(move |w, cx| fast_tooltip(tip_path.clone(), Some(340.), c, c.bg == 0xffffff, w, cx)),
                    )
                    .when(file.added > 0, |s| {
                        s.child(
                            label(format!("+{}", file.added))
                                .flex_shrink_0()
                                .text_size(px(12.))
                                .text_color(rgb(c.good)),
                        )
                    })
                    .when(file.removed > 0, |s| {
                        s.child(
                            label(format!("−{}", file.removed))
                                .flex_shrink_0()
                                .text_size(px(12.))
                                .text_color(rgb(c.bad)),
                        )
                    })
                    .child(
                        tile(("chat-card-ask", file_idx), cx, move |t, w, cx| {
                            t.ask_about_diff(&ask_path, w, cx)
                        })
                        .size(px(23.))
                        .flex_shrink_0()
                        .rounded(px(5.))
                        .justify_center()
                        .items_center()
                        .hover(move |s| s.bg(rgb(c.badge)))
                        .child(icon("message-square", 13., c.muted))
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
                        .tooltip(move |w, cx| fast_tooltip(tr("Спросить про diff"), None, c, c.bg == 0xffffff, w, cx)),
                    )
                    .when(file.flag != "Deleted", |s| {
                        s.child(
                            tile(("chat-card-open", file_idx), cx, move |t, w, cx| {
                                t.open_change(&open_path, w, cx)
                            })
                            .size(px(23.))
                            .flex_shrink_0()
                            .rounded(px(5.))
                            .justify_center()
                            .items_center()
                            .hover(move |s| s.bg(rgb(c.badge)))
                            .child(icon("arrow-up-right", 13.5, c.muted))
                            .tooltip_show_delay(std::time::Duration::from_millis(200))
                            .tooltip(move |w, cx| fast_tooltip(tr("Открыть файл"), None, c, c.bg == 0xffffff, w, cx)),
                        )
                    });
                let mut card = col()
                    .w_full()
                    .flex_shrink_0()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(rgb(c.border))
                    .bg(rgb(c.bg))
                    .overflow_hidden()
                    .child(header);
                if !folded && has_lines {
                    const MAX_CARD_LINES: usize = 400;
                    let mut body = col()
                        .id(("chat-card-body", file_idx))
                        .w_full()
                        .overflow_x_scroll()
                        .font_family(mono.clone())
                        .text_size(px(font_sz))
                        .line_height(px(20.));
                    for dline in file.lines.iter().take(MAX_CARD_LINES) {
                        let (fg, bg) = match dline.kind {
                            Kind::Added => (
                                c.good,
                                if light { 0xe9faed } else { 0x1c3022 },
                            ),
                            Kind::Removed => (
                                c.bad,
                                if light { 0xffeded } else { 0x371f21 },
                            ),
                            Kind::Hunk => (
                                c.purple,
                                if light { 0xf4efff } else { 0x262331 },
                            ),
                            Kind::Notice => (c.muted, c.bg),
                            Kind::Context => (c.subtle, c.bg),
                        };
                        let ln = match dline.kind {
                            Kind::Added => dline.right.map(|v| v.to_string()).unwrap_or_default(),
                            Kind::Removed => dline.left.map(|v| v.to_string()).unwrap_or_default(),
                            Kind::Context => dline
                                .right
                                .or(dline.left)
                                .map(|v| v.to_string())
                                .unwrap_or_default(),
                            _ => String::new(),
                        };
                        body = body.child(
                            row()
                                .w_full()
                                .h(px(21.))
                                .px(px(8.))
                                .gap(px(8.))
                                .bg(rgb(bg))
                                .text_color(rgb(fg))
                                .when(!matches!(dline.kind, Kind::Hunk | Kind::Notice), |r| {
                                    r.child(
                                        label(ln)
                                            .w(px(34.))
                                            .flex_shrink_0()
                                            .text_right()
                                            .text_size(px(11.))
                                            .text_color(rgb(c.muted)),
                                    )
                                })
                                .child(
                                    label(dline.text.clone())
                                        .flex_shrink_0()
                                        .whitespace_nowrap(),
                                ),
                        );
                    }
                    if file.lines.len() > MAX_CARD_LINES {
                        let rest = file.lines.len() - MAX_CARD_LINES;
                        body = body.child(
                            row()
                                .w_full()
                                .px(px(10.))
                                .py(px(6.))
                                .bg(rgb(c.raised))
                                .text_size(px(11.5))
                                .text_color(rgb(c.muted))
                                .child(format!("… +{rest}")),
                        );
                    }
                    card = card.child(body);
                }
                list = list.child(card);
            }
            return view.child(
                col()
                    .relative()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .child(typography::scrollbar(&state.chat_cards_scroll, light)),
            );
        }
        let viewport = uniform_list(
            ("diff-lines", state.scope as usize),
            plan.rows.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|index| {
                        let entry = &plan.rows[index];
                        let file = &patch.files[entry.file];
                        let cell = |piece: &Piece, side: Option<bool>, cx: &mut Cx| {
                            this.diff_cell(
                                CellRequest {
                                    file,
                                    line: entry.file,
                                    piece,
                                    side,
                                    row: index,
                                    width,
                                },
                                cx,
                            )
                        };
                        match &entry.cells {
                            Cells::Header => this.change_header(file, entry.file, width, cx),
                            Cells::Single(part) => cell(part, None, cx),
                            Cells::Pair(before, after) => {
                                let half = |part: &Option<Piece>, right: bool, cx: &mut Cx| {
                                    let empty = if this.prefs().light {
                                        0xf6f6f7
                                    } else {
                                        0x1e1e20
                                    };
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .h_full()
                                        .bg(rgb(empty))
                                        .when_some(part.as_ref(), |d, p| {
                                            d.child(cell(p, Some(right), cx))
                                        })
                                };
                                row()
                                    .h(px(24.))
                                    .w_full()
                                    .child(half(before, false, cx))
                                    .child(
                                        div().w(px(1.)).flex_shrink_0().h_full().bg(rgb(c.border)),
                                    )
                                    .child(half(after, true, cx))
                            }
                        }
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&state.scroll)
        .w_full()
        .flex_1()
        .min_h_0();
        view.child(viewport)
    }
    fn change_header(&self, file: &File, n: usize, width: f32, cx: &mut Cx) -> Div {
        let c = self.colors();
        let path = file.path.clone();
        let folded = self.review.folded.contains(&path);
        let title = path.clone();
        let open_file = path.clone();
        let ask_path = path.clone();
        let summary = !file.lines.is_empty();
        let mut entry = tile(("change-header", n), cx, move |t, w, cx| {
            if summary {
                if !t.review.folded.remove(&path) {
                    t.review.folded.insert(path.clone());
                }
            } else {
                t.open_change(&path, w, cx)
            }
        })
        .h_full()
        .w_full()
        .px(px(9.))
        .bg(rgb(c.raised))
        .hover(move |s| s.bg(rgb(c.selected)))
        .gap(px(6.))
        .text_size(px(12.2))
        .child(icon(
            if !summary {
                "file"
            } else if folded {
                "chevron-right"
            } else {
                "chevron-down"
            },
            13.,
            c.muted,
        ))
        .child(
            label(file.path.clone())
                .flex_1()
                .font_weight(FontWeight::MEDIUM),
        )
        .tooltip_show_delay(std::time::Duration::from_millis(200))
        .tooltip(move |w, cx| fast_tooltip(title.clone(), Some(340.), c, c.bg == 0xffffff, w, cx));
        if !file.flag.is_empty() && (width > 400. || !summary) {
            entry = entry.child(
                label(tr(file.flag))
                    .text_color(rgb(c.muted))
                    .text_size(px(11.5)),
            )
        }
        if file.added > 0 {
            entry = entry.child(label(format!("+{}", file.added)).text_color(rgb(c.good)))
        }
        if file.removed > 0 {
            entry = entry.child(label(format!("−{}", file.removed)).text_color(rgb(c.bad)))
        }
        if let Some(&key) = self.review.stamps.get(n) {
            let viewed = self.review.viewed.contains(&key);
            let path = file.path.clone();
            entry = entry.child(
                tile(("viewed", n), cx, move |t, _, _| {
                    t.review.mark_file(n, &path, key)
                })
                .size(px(21.))
                .flex_shrink_0()
                .justify_center()
                .rounded(px(5.))
                .hover(move |s| s.bg(rgb(c.badge)))
                .child(icon(
                    if viewed { "square-check" } else { "square" },
                    14.,
                    if viewed { c.good } else { c.muted },
                ))
                .tooltip_show_delay(std::time::Duration::from_millis(200))
                .tooltip(move |w, cx| {
                    fast_tooltip(
                        if viewed {
                            tr("Mark unviewed")
                        } else {
                            tr("Mark viewed")
                        },
                        None,
                        c,
                        c.bg == 0xffffff,
                        w,
                        cx,
                    )
                }),
            )
        }
        if !matches!(
            self.review.scope,
            Scope::Turn | Scope::Message | Scope::Chat | Scope::Branch
        ) && let Some(change) = self.review.snapshot.actions.get(&file.path)
        {
            let control = |unstage: bool, cx: &mut Cx| {
                let name = file.path.clone();
                let (symbol, tip) = if unstage {
                    ("minus", "Unstage file")
                } else {
                    ("plus", "Stage file")
                };
                tile(
                    (if unstage { "unstage" } else { "stage" }, n),
                    cx,
                    move |t, w, cx| t.update_stage(&name, unstage, w, cx),
                )
                .size(px(21.))
                .justify_center()
                .rounded(px(5.))
                .flex_shrink_0()
                .hover(move |s| s.bg(rgb(c.badge)))
                .child(icon(symbol, 15., c.subtle))
                .tooltip_show_delay(std::time::Duration::from_millis(200))
                .tooltip(move |w, cx| fast_tooltip(tip, Some(340.), c, c.bg == 0xffffff, w, cx))
                .when(self.git.busy, |s| s.opacity(0.45).cursor_default())
            };
            if change.staged && self.review.scope != Scope::Unstaged {
                entry = entry.child(control(true, cx))
            }
            if change.working && self.review.scope != Scope::Staged {
                entry = entry.child(control(false, cx))
            }
            if workspace::git::can_restore_tracked(&file.path, change).is_ok() {
                let name = file.path.clone();
                entry = entry.child(
                    tile(("revert-file", n), cx, move |t, w, cx| {
                        t.request_revert_file(&name, w, cx)
                    })
                    .size(px(21.))
                    .justify_center()
                    .rounded(px(5.))
                    .flex_shrink_0()
                    .hover(move |s| s.bg(rgb(c.badge)))
                    .child(icon("undo-2", 13., c.muted))
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(tr("Откатить изменения файла"), None, c, c.bg == 0xffffff, w, cx))
                    .when(self.git.busy, |s| s.opacity(0.45).cursor_default()),
                );
            }
        }
        entry = entry.child(
            tile(("ask-diff", n), cx, move |t, w, cx| {
                t.ask_about_diff(&ask_path, w, cx)
            })
            .size(px(21.))
            .justify_center()
            .rounded(px(5.))
            .flex_shrink_0()
            .hover(move |s| s.bg(rgb(c.badge)))
            .child(icon("message-square", 13., c.muted))
            .tooltip_show_delay(std::time::Duration::from_millis(200))
            .tooltip(move |w, cx| fast_tooltip(tr("Спросить про diff"), None, c, c.bg == 0xffffff, w, cx)),
        );
        if file.flag != "Deleted" {
            entry = entry.child(
                tile(("open-change", n), cx, move |t, w, cx| {
                    t.open_change(&open_file, w, cx)
                })
                .size(px(21.))
                .justify_center()
                .rounded(px(5.))
                .hover(move |s| s.bg(rgb(c.badge)))
                .child(icon("arrow-up-right", 14., c.muted))
                .tooltip_show_delay(Duration::from_millis(200))
                .tooltip(move |w, cx| {
                    fast_tooltip(tr("Open file"), None, c, c.bg == 0xffffff, w, cx)
                }),
            )
        }
        div().h(px(24.)).w_full().child(entry)
    }
    fn open_change(&mut self, path: &str, w: &mut Win, cx: &mut Cx) {
        self.panel = Some(Panel::Files);
        self.open_files(Some(PathBuf::from(self.cwd()).join(path)), w, cx)
    }
    fn diff_cell(&self, request: CellRequest<'_>, cx: &mut Cx) -> Div {
        let CellRequest {
            file,
            line: file_index,
            piece,
            side,
            row: index,
            width,
        } = request;
        let line = &file.lines[piece.line];
        let c = self.colors();
        let (fg, bg) = match line.kind {
            Kind::Added => (
                c.good,
                if self.prefs().light {
                    0xe9faed
                } else {
                    0x1c3022
                },
            ),
            Kind::Removed => (
                c.bad,
                if self.prefs().light {
                    0xffeded
                } else {
                    0x371f21
                },
            ),
            Kind::Hunk => (
                c.purple,
                if self.prefs().light {
                    0xf4efff
                } else {
                    0x262331
                },
            ),
            Kind::Notice => (c.muted, c.bg),
            Kind::Context => (c.subtle, c.bg),
        };
        let rendered = self.review.highlighted(file_index, piece, &line.text);
        let mut cell = row()
            .w_full()
            .h(px(24.))
            .px(px(7.))
            .bg(rgb(bg))
            .text_color(rgb(fg))
            .font_family(self.prefs().fonts.mono())
            .text_size(px(12.5 * self.prefs().fonts.scale()))
            .line_height(px(20.));
        if !matches!(line.kind, Kind::Notice | Kind::Hunk) {
            let before = line.right.is_none() || side == Some(false);
            let source = piece.line;
            let key = index * 2 + usize::from(side == Some(true));
            let group = SharedString::from(format!("feedback-{key}"));
            cell = cell.relative().group(group.clone()).on_mouse_down(
                MouseButton::Right,
                cx.listener(move |t, _, w, cx| {
                    cx.stop_propagation();
                    t.start_comment(file_index, source, before, w, cx)
                }),
            );
            let mut first = true;
            for (right, value) in [(false, line.left), (true, line.right)] {
                if side.is_some_and(|side| side != right) {
                    continue;
                }
                let text = if piece.first {
                    value.map(|v| v.to_string()).unwrap_or_default()
                } else {
                    String::new()
                };
                let gutter = div()
                    .relative()
                    .w(px(if width < if side.is_some() { 860. } else { 430. } {
                        30.
                    } else {
                        41.
                    }))
                    .h_full()
                    .flex_shrink_0()
                    .child(
                        label(text)
                            .w_full()
                            .text_right()
                            .pr(px(7.))
                            .pt(px(2.))
                            .text_size(px(11.5))
                            .text_color(rgb(c.muted)),
                    )
                    .when(first, |d| {
                        d.child(
                            tile(("feedback", key), cx, move |t, w, cx| {
                                t.start_comment(file_index, source, before, w, cx)
                            })
                            .absolute()
                            .top(px(2.))
                            .right(px(5.))
                            .size(px(20.))
                            .rounded(px(5.))
                            .justify_center()
                            .bg(rgb(0x2975e5))
                            .opacity(0.)
                            .group_hover(group.clone(), |s| s.opacity(1.))
                            .child(icon("plus", 15., 0xffffff))
                            .tooltip_show_delay(std::time::Duration::from_millis(200))
                            .tooltip(move |w, cx| fast_tooltip(tr("Add a comment"), None, c, c.bg == 0xffffff, w, cx)),
                        )
                    });
                first = false;
                cell = cell.child(gutter)
            }
        }
        if let Some(target) = line.right
            && side != Some(false)
        {
            let path = file.path.clone();
            cell.child(
                tile(("source-line", index), cx, move |t, w, cx| {
                    t.panel = Some(Panel::Files);
                    let loc = workspace::links::Location {
                        line: target,
                        column: None,
                        end: None,
                    };
                    t.open_location(Some(PathBuf::from(t.cwd()).join(&path)), Some(loc), w, cx)
                })
                .flex_1()
                .min_w_0()
                .child(rendered)
                .hover(move |s| s.text_color(rgb(c.fg)))
                .tooltip_show_delay(std::time::Duration::from_millis(200))
                .tooltip(move |w, cx| fast_tooltip(format!("{} {target}", tr("Open line")), None, c, c.bg == 0xffffff, w, cx)),
            )
        } else {
            cell.child(rendered.flex_1())
        }
    }
}

struct CellRequest<'a> {
    file: &'a File,
    line: usize,
    piece: &'a Piece,
    side: Option<bool>,
    row: usize,
    width: f32,
}

#[derive(Default)]
struct DiffSearch {
    needle: String,
    re: Option<regex::Regex>,
    source: Option<Arc<Patch>>,
    matches: Vec<(usize, usize, usize)>,
    at: usize,
}
impl ReviewPane {
    pub(super) fn clear_search(&mut self) {
        self.find = DiffSearch::default()
    }
    pub(super) fn search_diff(&mut self, text: String) {
        let re = crate::session::occurrences::literal(&text, false);
        self.find = DiffSearch {
            needle: text,
            re,
            ..Default::default()
        };
        self.ensure_search()
    }
    fn ensure_search(&mut self) {
        let Some(re) = &self.find.re else { return };
        let current = self.patch();
        if self
            .find
            .source
            .as_ref()
            .is_some_and(|v| Arc::ptr_eq(v, &current))
        {
            return;
        }
        self.find.matches.clear();
        self.find.at = 0;
        'files: for (f, file) in current.files.iter().enumerate() {
            if self.skip_generated && layout::generated(&file.path) {
                continue;
            }
            for (l, line) in file.lines.iter().enumerate() {
                for m in re.find_iter(&line.text) {
                    self.find.matches.push((f, l, m.start()));
                    if self.find.matches.len() >= 5000 {
                        break 'files;
                    }
                }
            }
        }
        self.find.source = Some(current);
        self.focus_hit()
    }
    pub(super) fn search_progress(&self) -> String {
        let count = self.find.matches.len();
        if self.find.needle.is_empty() {
            String::new()
        } else if count == 0 {
            "0 results".into()
        } else {
            format!(
                "{} / {}{}",
                self.find.at + 1,
                count,
                if count == 5000 { "+" } else { "" }
            )
        }
    }
    pub(super) fn move_result(&mut self, previous: bool) {
        let n = self.find.matches.len();
        if n == 0 {
            return;
        }
        self.find.at = if previous {
            (self.find.at + n - 1) % n
        } else {
            (self.find.at + 1) % n
        };
        self.focus_hit()
    }
    fn focus_hit(&mut self) {
        let Some(&(file, line, byte)) = self.find.matches.get(self.find.at) else {
            return;
        };
        let patch = self.patch();
        if let Some(matched) = patch.files.get(file) {
            self.folded.remove(&matched.path);
            self.reveal = Some((file, line, byte));
        }
    }
    fn highlighted(&self, file: usize, piece: &Piece, source: &str) -> Div {
        let visible = &source[piece.range.clone()];
        let Some(re) = &self.find.re else {
            return label(visible.to_owned());
        };
        let active = self.find.matches.get(self.find.at).copied();
        let marked = re.find_iter(source).take(250).filter_map(|m| {
            let a = m.start().max(piece.range.start);
            let b = m.end().min(piece.range.end);
            if a >= b {
                return None;
            }
            let hit = active == Some((file, piece.line, m.start()));
            Some((
                a - piece.range.start..b - piece.range.start,
                find_chat::mark(hit),
            ))
        });
        div()
            .min_w_0()
            .truncate()
            .child(StyledText::new(visible.to_owned()).with_highlights(marked))
    }
}

#[cfg(test)]
mod tests {
    use super::{Arc, Mode, Patch, ReviewPane, format_ask_diff_context, group_chat_cards, layout};
    #[test]
    fn chat_cards_group_files_and_split_dir_and_name() {
        let patch = Patch::parse(
            concat!(
                "diff --git a/app/src/i18n.rs b/app/src/i18n.rs\n",
                "@@ -1,1 +1,2 @@\n",
                " old\n+new\n",
                "diff --git a/app/src/avatar.rs b/app/src/avatar.rs\n",
                "@@ -0,0 +1,1 @@\n",
                "+fn hi() {}\n",
                "diff --git a/package-lock.json b/package-lock.json\n",
                "@@ -1,1 +1,1 @@\n",
                "-a\n+b\n",
            )
            .into(),
        );
        let all = group_chat_cards(&patch.files, false);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0], (0, "i18n.rs".into(), "app/src".into()));
        assert_eq!(all[1], (1, "avatar.rs".into(), "app/src".into()));
        assert_eq!(all[2], (2, "package-lock.json".into(), String::new()));
        let filtered = group_chat_cards(&patch.files, true);
        assert_eq!(filtered.len(), 2);
    }

    #[test]
    fn ask_diff_context_includes_file_stats_and_hunks() {
        let patch = Patch::parse(
            "diff --git a/src/app.rs b/src/app.rs\n@@ -1,2 +1,2 @@\n-old()\n+new()\n".into(),
        );
        let file = &patch.files[0];
        let (prompt, diff) = format_ask_diff_context(file, "Unstaged");
        assert!(prompt.contains("src/app.rs"));
        assert!(prompt.contains("Unstaged"));
        assert!(prompt.contains("+1 / −1"));
        assert!(diff.starts_with("diff --git a/src/app.rs b/src/app.rs\n"));
        assert!(diff.contains("-old()"));
        assert!(diff.contains("+new()"));
    }

    #[test]
    fn edits_after_viewing_restore_the_changed_file_and_refresh_the_layout() {
        let mut review = ReviewPane::default();
        let settings = layout::Settings {
            cell_width: 700,
            width: 800,
            mode: Mode::Auto,
            wrap: true,
            symbols: true,
            skip_generated: false,
        };
        let patch = |value| {
            Arc::new(Patch::parse(format!(
                "diff --git a/name b/name\n@@ -1,1 +1,1 @@\n-original\n+{value}\n"
            )))
        };
        review.snapshot.all = patch("first");
        let first = review.projection(review.patch(), settings);
        let old = review.stamps[0];
        review.mark_file(0, "name", old);
        assert_eq!(review.projection(review.patch(), settings).rows.len(), 1);
        review.snapshot.all = patch("second");
        let next = review.projection(review.patch(), settings);
        assert!(!Arc::ptr_eq(&next, &first));
        assert_eq!(next.rows.len(), 3);
        assert!(review.viewed.is_empty());
        review.mark_file(0, "name", old);
        assert!(review.folded.is_empty())
    }
}
