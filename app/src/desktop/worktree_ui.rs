//! UI state and background actions for isolated Git worktrees.
use super::*;
use crate::workspace::git::worktree::{self, WorktreeInfo};
use std::{cell::RefCell, collections::HashMap};

pub(super) struct WorktreeState {
    pub pending: Option<WorktreeInfo>,
    pub delete_branch: bool,
    pub busy: bool,
    badges: RefCell<HashMap<String, Option<String>>>,
}

impl Default for WorktreeState {
    fn default() -> Self {
        Self {
            pending: None,
            delete_branch: true,
            busy: false,
            badges: RefCell::new(HashMap::new()),
        }
    }
}

impl WorktreeState {
    pub fn clear_cache(&self) {
        self.badges.borrow_mut().clear();
    }

    pub fn badge_for(&self, dir: &str) -> Option<String> {
        if dir.is_empty() {
            return None;
        }
        let mut cache = self.badges.borrow_mut();
        if let Some(cached) = cache.get(dir) {
            return cached.clone();
        }
        let val = worktree::linked_worktree_badge(dir);
        cache.insert(dir.to_owned(), val.clone());
        val
    }
}

fn short_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{:08x}", (nanos ^ (nanos >> 32)) as u32)
}

impl Desktop {
    pub(super) fn linked_worktree_badge(&self, dir: &str) -> Option<String> {
        self.worktree.badge_for(dir)
    }

    pub(super) fn open_prompts_folder(&mut self, project_cwd: &str, cx: &mut Cx) {
        let codex_home = crate::transport::codex_home();
        let data_dir = Path::new(DATA);
        let target = prompts::preferred_open_dir(project_cwd, &codex_home, data_dir);
        match prompts::ensure_dir(&target) {
            Ok(dir) => self.open_in_explorer(&dir, cx),
            Err(err) => {
                self.session.banner = Some(format!("Не удалось создать папку шаблонов: {err}"));
                cx.notify();
            }
        }
    }

    pub(super) fn open_global_prompts_folder(&mut self, cx: &mut Cx) {
        let codex_home = crate::transport::codex_home();
        let data_dir = Path::new(DATA);
        let target = prompts::preferred_global_dir(&codex_home, data_dir);
        match prompts::ensure_dir(&target) {
            Ok(dir) => self.open_in_explorer(&dir, cx),
            Err(err) => {
                self.session.banner = Some(format!("Не удалось создать папку шаблонов: {err}"));
                cx.notify();
            }
        }
    }

    pub(super) fn new_chat_in_worktree(
        &mut self,
        project_dir: String,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        if self.worktree.busy || project_dir.is_empty() {
            return;
        }
        let account = self.session.account_epoch;
        let id = short_id();
        self.worktree.busy = true;
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            worktree::create(&project_dir, Path::new(DATA), "chat", &id)
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let result = task.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                t.worktree.busy = false;
                if t.session.account_epoch != account {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(info) => {
                        t.worktree.clear_cache();
                        let branch = info.branch.clone();
                        t.new_chat(info.path, w, cx);
                        t.notify_success(format!("Создан worktree: {branch}"), cx);
                    }
                    Err(err) => {
                        t.session.banner = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn request_worktree_action(
        &mut self,
        dir: String,
        is_remove: bool,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        if self.worktree.busy || dir.is_empty() {
            return;
        }
        let account = self.session.account_epoch;
        self.worktree.busy = true;
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async move { worktree::inspect(&dir) });
        cx.spawn_in(w, async move |weak, ctx| {
            let result = task.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                t.worktree.busy = false;
                if t.session.account_epoch != account {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(info) if info.is_linked => {
                        t.worktree.pending = Some(info);
                        t.worktree.delete_branch = true;
                        let modal = if is_remove {
                            Modal::WorktreeRemove
                        } else {
                            Modal::WorktreeMerge
                        };
                        t.show_modal(modal, w, cx);
                    }
                    Ok(_) => {
                        t.session.banner =
                            Some("Эта папка не является изолированным worktree.".into());
                    }
                    Err(err) => {
                        t.session.banner = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn confirm_worktree_action(
        &mut self,
        is_remove: bool,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        let Some(info) = self.worktree.pending.clone() else {
            self.dismiss(w, cx);
            return;
        };
        if self.worktree.busy {
            return;
        }
        if is_remove && info.dirty_count > 0 {
            self.session.banner = Some(format!(
                "Нельзя удалить worktree: есть незакоммиченные изменения ({}).",
                info.dirty_count
            ));
            cx.notify();
            return;
        }
        if !is_remove && (info.dirty_count > 0 || info.main_dirty_count > 0 || info.base_branch.is_none())
        {
            return;
        }
        let delete_branch = self.worktree.delete_branch;
        let path = info.path.clone();
        let main_repo = info.main_repo.clone();
        let account = self.session.account_epoch;
        self.worktree.pending = None;
        self.dismiss(w, cx);
        self.worktree.busy = true;
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            if is_remove {
                worktree::remove(&path, delete_branch)
            } else {
                worktree::merge_into_base(&path)
            }
        });
        let removed_path = info.path;
        cx.spawn_in(w, async move |weak, ctx| {
            let result = task.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                t.worktree.busy = false;
                if t.session.account_epoch != account {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(msg) => {
                        t.worktree.clear_cache();
                        if is_remove && t.cwd().eq_ignore_ascii_case(&removed_path) {
                            t.new_chat(main_repo, w, cx);
                        } else if t.panel == Some(Panel::Review) {
                            t.refresh_review(w, cx);
                        }
                        t.notify_success(msg, cx);
                    }
                    Err(err) => {
                        t.session.banner = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn worktree_dialog_body(&self, m: Modal, c: Colors, cx: &mut Cx) -> Div {
        let Some(info) = self.worktree.pending.as_ref() else {
            return col().child(label("Нет данных о worktree.").text_color(rgb(c.muted)));
        };
        let mut body = col().w_full().gap(px(8.)).text_size(px(13.));
        let branch_label = if info.branch.is_empty() {
            "detached HEAD".to_owned()
        } else {
            info.branch.clone()
        };
        body = body
            .child(
                row()
                    .gap(px(6.))
                    .child(icon("git-fork", 14., c.subtle))
                    .child(
                        label(branch_label)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(c.fg)),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(c.muted))
                    .child(format!("Worktree: {}", info.path)),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(c.muted))
                    .child(format!("Базовое репо: {}", info.main_repo)),
            );

        if m == Modal::WorktreeMerge {
            let base = info.base_branch.as_deref().unwrap_or("detached HEAD");
            body = body.child(div().child(format!(
                "Выполнит безопасное слияние (git merge --no-ff) ветки в «{base}». При конфликте слияние автоматически отменяется."
            )));
            if info.dirty_count > 0 {
                body = body.child(
                    div()
                        .text_color(rgb(c.bad))
                        .child(format!(
                            "Заблокировано: в worktree есть незакоммиченные изменения ({}). Закоммитьте их перед переносом.",
                            info.dirty_count
                        )),
                );
            } else if info.base_branch.is_none() {
                body = body.child(
                    div()
                        .text_color(rgb(c.bad))
                        .child("Заблокировано: базовый репозиторий в detached HEAD."),
                );
            } else if info.main_dirty_count > 0 {
                body = body.child(
                    div()
                        .text_color(rgb(c.bad))
                        .child(format!(
                            "Заблокировано: в базовом репозитории есть незакоммиченные изменения ({}).",
                            info.main_dirty_count
                        )),
                );
            }
        } else if m == Modal::WorktreeRemove {
            if info.dirty_count > 0 {
                body = body.child(
                    div()
                        .text_color(rgb(c.bad))
                        .child(format!(
                            "Удаление заблокировано: в worktree есть незакоммиченные изменения ({}). Закоммитьте или откатите их вручную.",
                            info.dirty_count
                        )),
                );
            } else {
                let checked = self.worktree.delete_branch;
                body = body
                    .child(div().child(
                        "Директория worktree будет удалена через git worktree remove (без --force).",
                    ))
                    .child(
                        tile("wt-delete-branch", cx, |t, _, cx| {
                            t.worktree.delete_branch = !t.worktree.delete_branch;
                            cx.notify();
                        })
                        .w_full()
                        .h(px(30.))
                        .px(px(6.))
                        .gap(px(8.))
                        .rounded(px(7.))
                        .hover(move |s| s.bg(rgb(c.hover)))
                        .child(icon(
                            if checked { "check" } else { "square" },
                            14.,
                            if checked { c.good } else { c.muted },
                        ))
                        .child(
                            label("Также удалить ветку (git branch -d, если уже влита)")
                                .text_size(px(12.5))
                                .text_color(rgb(c.fg)),
                        ),
                    );
            }
        }
        body
    }
}
