use super::*;
#[derive(Clone)]
struct Choice {
    title: String,
    description: String,
    icon: &'static str,
    value: String,
}
impl Desktop {
    pub(super) fn show_modal(&mut self, m: Modal, w: &mut Win, cx: &mut Cx) {
        if self.dictation.recording.is_some() {
            self.dictation.pause()
        }
        self.complete.close();
        if m == Modal::Settings {
            self.select_page(settings::Page::General, cx)
        }
        self.menu = None;
        self.modal = Some(m);
        self.selected_index = 0;
        self.results_scroll = ScrollHandle::new();
        self.browser.cancel();
        let mut initial = String::new();
        let hint = match m {
            Modal::ChangedFiles => tr("Filter files…"),
            Modal::BaseBranch | Modal::LocalBranches => tr("Search branches"),
            Modal::CreateBranch => "new-branch",
            Modal::NewFile => tr("File name"),
            Modal::NewFolder => tr("Folder name"),
            Modal::CopyFile => {
                initial = self.files.copy_name();
                tr("File name")
            }
            Modal::RenameTab => {
                if let Some(i) = self.tab_target() {
                    initial = self.browser.tabs[i].label()
                }
                tr("Tab name")
            }
            Modal::Rename => {
                if self.target == self.session.active {
                    initial = self.chat().info.title.clone()
                } else if let Some(item) = self.session.threads.iter().find(|i| i.id == self.target)
                {
                    initial = item.title.clone()
                }
                tr("Chat name")
            }
            Modal::Goal => {
                self.session.get_goal();
                ""
            }
            Modal::EditGoal => {
                initial = self
                    .chat()
                    .goal
                    .as_ref()
                    .map(|g| g.objective.clone())
                    .unwrap_or_default();
                tr("What should Codex accomplish?")
            }
            Modal::Profile => {
                initial = self.session.name();
                tr("Display name")
            }
            Modal::ProjectEditor => {
                initial = self.project_editor.initial_name();
                tr("Project name")
            }
            Modal::StartReview => self.review_kind.hint(),
            Modal::SectionNew => tr("Name your section"),
            Modal::SectionRename => {
                if let Some(s) = self
                    .session
                    .catalog
                    .sections
                    .iter()
                    .find(|s| s.id == self.target)
                {
                    initial = s.name.clone()
                }
                tr("Section name")
            }
            Modal::Archived => {
                self.session.index(true, false);
                tr("Filter archived chats")
            }
            Modal::Drafts => {
                self.checkpoint();
                tr("Search drafts")
            }
            Modal::Sources => tr("Search sources"),
            Modal::History => tr("Search history"),
            Modal::Bookmarks => tr("Search bookmarks"),
            Modal::Search => {
                self.scope = palette::Scope::All;
                self.session.search_for(String::new());
                tr("Search")
            }
            Modal::Skills => {
                self.session.skills();
                tr("Search skills")
            }
            Modal::Plugins => {
                self.session.plugins();
                tr("Search apps and plugins")
            }
            Modal::Project => tr("Search projects"),
            Modal::GoLine => tr("Line number or line:column"),
            _ => "",
        };
        if !hint.is_empty() {
            self.query.update(cx, |input, c| {
                input.set_placeholder(hint, w, c);
                input.set_value(initial, w, c);
                input.focus(w, c);
                input.select_all(w, c)
            })
        } else {
            w.focus(&self.focus, cx)
        }
        cx.notify()
    }
    pub(super) fn save_before_close(&mut self, w: &Win, cx: &App) {
        self.stop_owned_turns();
        self.remember_selection();
        self.session.prefs.placement = if self.prefs().remember_window {
            crate::placement::Placement::capture(w, cx)
        } else {
            None
        };
        self.session.save()
    }
    pub(super) fn request_close(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.git.busy {
            self.session.banner = Some(tr("Wait for Git to finish before closing.").into());
            return;
        }
        if self.files.saving() {
            self.session.banner = Some(tr("Wait for the file to finish saving.").into());
            return;
        }
        if self.needs_confirmation() {
            self.show_modal(Modal::Close, w, cx)
        } else {
            self.save_before_close(w, cx);
            w.remove_window()
        }
    }
    pub(super) fn dismiss(&mut self, w: &mut Win, cx: &mut Cx) {
        self.menu = None;
        self.clear_modal();
        self.login_waiting = false;
        self.focus_editor(w, cx);
        cx.notify()
    }
    #[cfg(debug_assertions)]
    pub(super) fn visible_links(&self, cx: &App) -> Vec<String> {
        self.choices(Modal::History, cx)
            .into_iter()
            .map(|option| option.value)
            .collect()
    }
    fn choices(&self, m: Modal, cx: &App) -> Vec<Choice> {
        let q = self.query.read(cx).value().trim().to_lowercase();
        let hit = |v: &str| q.is_empty() || v.to_lowercase().contains(&q);
        let mut rows = vec![];
        let mut ids = HashSet::new();
        match m {
            Modal::ChangedFiles => {
                for file in self
                    .review
                    .visible_files()
                    .iter()
                    .filter(|v| hit(&v.0))
                    .take(400)
                {
                    let (path, added, removed, viewed) = file;
                    rows.push(Choice {
                        title: path.clone(),
                        description: format!(
                            "+{added}   −{removed}{}",
                            if *viewed { "   ·   Viewed" } else { "" }
                        ),
                        value: path.clone(),
                        icon: if *viewed { "square-check" } else { "file" },
                    })
                }
            }
            Modal::LocalBranches => {
                for (title, description, icon, value) in self.branch_rows(&q) {
                    rows.push(Choice {
                        title,
                        description,
                        icon,
                        value,
                    })
                }
            }
            Modal::BaseBranch => {
                for branch in self
                    .review
                    .branches
                    .items
                    .iter()
                    .filter(|v| hit(&v.name))
                    .take(180)
                {
                    rows.push(Choice {
                        title: branch.name.clone(),
                        icon: "git-branch",
                        value: branch.full.clone(),
                        description: format!(
                            "{}  ·  {}",
                            if branch.remote {
                                tr("Remote tracking")
                            } else {
                                tr("Local")
                            },
                            &branch.object[..8]
                        ),
                    })
                }
            }
            Modal::Archived => {
                let mut add = |t: &Thread| {
                    if (hit(&t.title)
                        || hit(&t.cwd)
                        || (!t.snippet.is_empty() && self.session.term.trim().to_lowercase() == q))
                        && ids.insert(t.id.clone())
                    {
                        let description = if !t.snippet.is_empty() {
                            t.snippet.clone()
                        } else if projectless(&t.cwd) {
                            format!("{}  ·  {}", short_time(t.updated), tr("Local"))
                        } else {
                            format!("{}  ·  {}", short_time(t.updated), t.cwd)
                        };
                        rows.push(Choice {
                            title: t.title.clone(),
                            description,
                            icon: if t.archived {
                                "archive-restore"
                            } else {
                                "message-square"
                            },
                            value: t.id.clone(),
                        });
                    }
                };
                for thread in &self.session.archived {
                    add(thread)
                }
            }
            Modal::Sources => {
                for entry in self.chat().sources() {
                    if hit(&entry.title) || hit(&entry.note) || hit(entry.kind.label()) {
                        let value = entry.key();
                        let description = format!("{}  ·  {}", entry.kind.label(), entry.note);
                        rows.push(Choice {
                            title: entry.title,
                            description,
                            icon: entry.kind.icon(),
                            value,
                        })
                    }
                }
            }
            Modal::History => {
                for visit in &self.history.rows {
                    if hit(&visit.title) || hit(&visit.url) {
                        rows.push(Choice {
                            title: visit.title.clone(),
                            description: visit.url.clone(),
                            icon: "globe",
                            value: visit.url.clone(),
                        })
                    }
                }
            }
            Modal::Bookmarks => {
                for b in &self.saved.library.items {
                    if hit(&b.name) || hit(&b.url) || hit(&b.folder) {
                        let description = if b.folder.is_empty() {
                            b.url.clone()
                        } else {
                            format!("{}  ·  {}", b.folder, b.url)
                        };
                        rows.push(Choice {
                            title: b.name.clone(),
                            description,
                            icon: "bookmark",
                            value: b.id.clone(),
                        })
                    }
                }
            }
            Modal::Drafts => {
                for entry in self.local_drafts() {
                    if hit(&entry.draft.text) || hit(&entry.dir) || hit(&entry.title) {
                        let title = if entry.draft.text.trim().is_empty() {
                            format!(
                                "{} attachments",
                                entry.draft.files.len() + entry.draft.skills.len()
                            )
                        } else {
                            one_line(&entry.draft.text, 128)
                        };
                        let project = if entry.dir.is_empty() {
                            tr("No project").into()
                        } else {
                            self.session.projects.label(&entry.dir)
                        };
                        let description = format!(
                            "{}  ·  {}  ·  {}",
                            entry.title,
                            project,
                            short_time(entry.edited)
                        );
                        rows.push(Choice {
                            title,
                            description,
                            icon: "pencil",
                            value: entry.id,
                        })
                    }
                }
            }
            Modal::Skills => {
                for s in &self.session.skills {
                    if hit(&s.name) || hit(&s.description) {
                        rows.push(Choice {
                            title: s.name.clone(),
                            description: s.description.clone(),
                            icon: "blocks",
                            value: s.path.clone(),
                        })
                    }
                }
            }
            Modal::Plugins => {
                for plug in self
                    .session
                    .plugins
                    .iter()
                    .chain(&self.session.catalog.apps)
                {
                    if hit(&plug.name) || hit(&plug.description) {
                        rows.push(Choice {
                            title: plug.name.clone(),
                            description: plug.description.clone(),
                            icon: if plug.path.starts_with("app://") {
                                "blocks"
                            } else {
                                "puzzle"
                            },
                            value: plug.path.clone(),
                        })
                    }
                }
            }
            Modal::Project => {
                rows.push(Choice {
                    title: tr("Open a folder…").into(),
                    description: tr("Choose a local project").into(),
                    icon: "folder-open",
                    value: "+".into(),
                });
                if self.session.projects.available {
                    rows.push(Choice {
                        title: tr("Create project").into(),
                        description: tr("Add a local project to Codex").into(),
                        icon: "folder-plus",
                        value: "*".into(),
                    });
                }
                for path in self.project_paths() {
                    let name = self.session.projects.label(&path);
                    if hit(&path) || hit(&name) {
                        rows.push(Choice {
                            title: name,
                            description: path.clone(),
                            icon: "folder",
                            value: path,
                        })
                    }
                }
                rows.push(Choice {
                    title: tr("No project").into(),
                    description: self.prefs().chat_root().into(),
                    icon: "message-square",
                    value: String::new(),
                });
            }
            _ => {}
        }
        rows
    }
    fn select_result(&mut self, m: Modal, opt: Choice, w: &mut Win, cx: &mut Cx) {
        self.dismiss(w, cx);
        match m {
            Modal::ChangedFiles => self.review.jump(&opt.value),
            Modal::BaseBranch => self.select_base(opt.value, w, cx),
            Modal::LocalBranches => self.pick_branch(&opt.value, w, cx),
            Modal::Sources => self.open_source(&opt.value, w, cx),
            Modal::History => self.open_url(&opt.value, w, cx),
            Modal::Bookmarks => self.open_bookmark(&opt.value, w, cx),
            Modal::Drafts => self.restore_draft(&opt.value, w, cx),
            Modal::Archived => self.session.archive(opt.value, false),
            Modal::Skills | Modal::Plugins => self.mention(&opt.title, &opt.value, "", w, cx),

            Modal::Project => match opt.value.as_str() {
                "+" => self.picker(true, w, cx),
                "*" => self.create_project(w, cx),
                "" => {
                    if self.session.is_new() {
                        self.session.chat_mut().info.cwd.clear()
                    } else {
                        self.new_chat(String::new(), w, cx)
                    }
                }
                _ => self.choose_project(opt.value, w, cx),
            },
            _ => {}
        }
        cx.notify()
    }
    pub(super) fn commit_dialog(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some(m) = self.modal else { return };
        if matches!(m, Modal::SwitchBranch | Modal::CreateBranch) {
            self.apply_checkout(w, cx);
            return;
        }
        if m == Modal::DiffComment {
            self.add_review_note(w, cx);
            return;
        }
        if m == Modal::Search {
            self.commit_palette(w, cx);
            return;
        }
        let text = self.query.read(cx).value().trim().to_owned();
        match m {
            Modal::RenameTab => {
                if let Some(i) = self.tab_target() {
                    self.browser.tabs[i].alias = one_line(&text, 125)
                }
                self.dismiss(w, cx);
                return;
            }
            Modal::NewFile | Modal::NewFolder | Modal::CopyFile => {
                self.create_file(w, cx);
                return;
            }
            Modal::EditBookmark => {
                self.finish_bookmark(false, w, cx);
                return;
            }
            Modal::GoLine => {
                let Some(loc) = workspace::links::Location::parse(&text) else {
                    return;
                };
                self.dismiss(w, cx);
                self.jump_line(loc, w, cx);
                return;
            }
            Modal::StartReview => {
                let Some(params) = self.review_kind.params(&text) else {
                    return;
                };
                if self.chat().busy() || self.chat().queue.pending {
                    return;
                }
                let source = self.session.active.clone();
                self.prev_scroll();
                self.session.request_review(params);
                if source != self.session.active {
                    self.changed_thread(w, cx)
                }
                if self.last_bounds.0 < 700. {
                    self.close_panel(w, cx)
                }
            }
            Modal::BrowserExcerpt => {
                let text = std::mem::take(&mut self.excerpt);
                self.dismiss(w, cx);
                self.return_from_web(w, cx);
                self.insert_text(format!("{text}\n"), w, cx);
                return;
            }
            Modal::EditQueued => {
                let Some(old) = self.chat().queue.editing.clone() else {
                    return;
                };
                let value = self.queue_field.read(cx).value().to_string();
                if !old.editable()
                    || value.trim().is_empty()
                    || self.chat().queue.find(&old.id) != Some(&old)
                {
                    return;
                }
                self.session.edit_queued(&old, &value)
            }
            Modal::EditGoal => {
                if text.is_empty() {
                    return;
                }
                let paused = self
                    .chat()
                    .goal
                    .as_ref()
                    .is_some_and(|g| g.status != "active");
                self.session
                    .set_goal(Some(&text), if paused { "paused" } else { "active" })
            }
            Modal::ClearGoal => self.session.clear_goal(),
            Modal::Rename => {
                if text.is_empty() {
                    return;
                }
                self.session.rename(self.target.clone(), text)
            }
            Modal::Profile => {
                self.session.prefs.account_name = truncate(&text, 48);
                self.session.save()
            }
            Modal::ConfirmArchive => self.session.archive(self.target.clone(), true),
            Modal::SectionNew | Modal::SectionRename => {
                if text.is_empty() {
                    return;
                }
                let id = (m == Modal::SectionRename).then(|| self.target.clone());
                let thread = (m == Modal::SectionNew && !self.target.is_empty())
                    .then(|| self.target.clone());
                self.session.save_section(id, &text, thread)
            }
            Modal::ProjectEditor => {
                self.save_project_editor(false, cx);
                return;
            }
            Modal::SectionDelete => self.session.delete_section(self.target.clone()),
            Modal::DiscardFile => self.files.discard(),
            Modal::ClearHistory => self.history.rows.clear(),
            Modal::DeleteDraft => self.discard_draft(w, cx),
            Modal::CloseTemporary => {
                self.confirm_temp_close(w, cx);
                return;
            }
            Modal::Close => {
                if self.files.saving() {
                    return;
                }
                self.force_close = true;
                self.save_before_close(w, cx);
                w.remove_window();
                return;
            }
            _ => {
                let choices = self.choices(m, cx);
                if let Some(opt) = choices
                    .get(self.selected_index.min(choices.len().saturating_sub(1)))
                    .cloned()
                {
                    self.select_result(m, opt, w, cx)
                }
                return;
            }
        }
        self.dismiss(w, cx)
    }
    pub(super) fn dialog_view(&self, m: Modal, width: f32, height: f32, cx: &mut Cx) -> Tile {
        let c = self.colors();
        if m == Modal::Settings {
            return self.settings_dialog(width, height, cx);
        }
        if m == Modal::Search {
            return self.palette(width, height, cx);
        }
        let title = match m {
            Modal::Patch => {
                if self.changes.undo() {
                    tr("Undo changes?")
                } else {
                    tr("Reapply changes?")
                }
            }
            Modal::ChangedFiles => tr("Jump to file"),
            Modal::DiffComment => tr("Add a comment"),
            Modal::BaseBranch => tr("Compare with base branch"),
            Modal::LocalBranches => tr("Switch branch"),
            Modal::CreateBranch => tr("Create and checkout branch"),
            Modal::SwitchBranch => tr("Switch branch?"),
            Modal::NewFile => tr("New file"),
            Modal::NewFolder => tr("New folder"),
            Modal::CopyFile => tr("Save a copy"),
            Modal::RenameTab => tr("Rename tab"),
            Modal::Commit => {
                if self.git.plan.as_ref().is_some_and(|p| p.to.is_some()) {
                    tr("Commit or push")
                } else {
                    tr("Commit")
                }
            }
            Modal::Sources => tr("Sources"),
            Modal::History => tr("History"),
            Modal::ClearHistory => tr("Clear history?"),
            Modal::Bookmarks => tr("Bookmark manager"),
            Modal::EditBookmark => {
                if self.target.is_empty() {
                    tr("Bookmark this tab")
                } else {
                    tr("Edit bookmark")
                }
            }
            Modal::Drafts => tr("Drafts"),
            Modal::DeleteDraft => tr("Discard this draft?"),
            Modal::GoLine => tr("Go to line"),
            Modal::Implement => tr("Implement this plan?"),
            Modal::StartReview => tr("Request code review"),
            Modal::DiscardFile => tr("Discard unsaved changes?"),
            Modal::Goal => tr("Chat goal"),
            Modal::EditGoal => tr("Set a goal"),
            Modal::ClearGoal => tr("Remove this goal?"),
            Modal::Search => tr("Search chats"),
            Modal::Archived => tr("Archived chats"),
            Modal::Settings => tr("Settings"),
            Modal::Skills => tr("Skills"),
            Modal::Plugins => tr("Apps and plugins"),
            Modal::Rename => tr("Переименовать чат"),
            Modal::Profile => tr("Profile"),
            Modal::Downloads => tr("Downloads"),
            Modal::About => tr("About Codex Rust"),
            Modal::Project => tr("Выбрать проект"),
            Modal::ProjectEditor => self.project_editor.title(),
            Modal::SectionNew => tr("New section"),
            Modal::SectionRename => tr("Rename section"),
            Modal::SectionDelete => tr("Remove section?"),
            Modal::BrowserExcerpt => tr("Add selected element to chat?"),
            Modal::EditQueued => tr("Queued message"),
            Modal::Image => tr("Image preview"),
            Modal::CloseTemporary => {
                if self
                    .session
                    .temporary_slot(&self.target)
                    .is_some_and(|(_, c)| c.side_parent().is_some())
                {
                    tr("Close side chat?")
                } else {
                    tr("Close temporary chat?")
                }
            }
            Modal::Close => tr("Close Codex Rust?"),
            Modal::ConfirmArchive => tr("Archive chat?"),
        };
        let has_list = matches!(
            m,
            Modal::ChangedFiles
                | Modal::BaseBranch
                | Modal::LocalBranches
                | Modal::Sources
                | Modal::History
                | Modal::Bookmarks
                | Modal::Drafts
                | Modal::Archived
                | Modal::Skills
                | Modal::Plugins
                | Modal::Project
        );
        let wide = has_list
            || matches!(
                m,
                Modal::Downloads
                    | Modal::ProjectEditor
                    | Modal::Patch
                    | Modal::DiffComment
                    | Modal::Commit
                    | Modal::Implement
                    | Modal::Settings
            );
        let ww = (width - 32.).min(if m == Modal::Image {
            908.
        } else if wide {
            560.
        } else {
            420.
        });
        let mut card = col()
            .id("dialog-card")
            .relative()
            .top(px((1. - self.motion.dialog_opacity) * 12.))
            .occlude()
            .w(px(ww))
            .max_h(px(height - 60.))
            .p(px(17.))
            .gap(px(12.))
            .bg(rgb(c.pop))
            .rounded(px(18.))
            .border_1()
            .border_color(rgb(c.badge))
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                row()
                    .flex_shrink_0()
                    .w_full()
                    .h(px(29.))
                    .pl(px(4.))
                    .child(
                        label(title)
                            .text_size(px(17.))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(space())
                    .child(button(
                        "dialog-x",
                        "x",
                        tr("Close  Esc"),
                        c,
                        cx,
                        |t, w, cx| t.dismiss(w, cx),
                    )),
            );
        if has_list
            || (m == Modal::StartReview && self.review_kind != ReviewKind::Working)
            || matches!(
                m,
                Modal::NewFile
                    | Modal::CreateBranch
                    | Modal::NewFolder
                    | Modal::CopyFile
                    | Modal::RenameTab
                    | Modal::GoLine
                    | Modal::EditGoal
                    | Modal::Rename
                    | Modal::Profile
                    | Modal::SectionNew
                    | Modal::SectionRename
            )
            || (m == Modal::ProjectEditor && !self.project_editor.confirming)
        {
            card = card.child(
                row()
                    .w_full()
                    .flex_shrink_0()
                    .rounded(px(10.))
                    .px(px(10.))
                    .py(px(4.))
                    .gap(px(6.))
                    .bg(rgb(c.bg))
                    .border_1()
                    .border_color(rgb(c.border))
                    .when(has_list, |s| s.child(icon("search", 16., c.muted)))
                    .child(
                        div().min_w_0().flex_1().child(
                            Input::new(&self.query)
                                .appearance(false)
                                .bordered(false)
                                .aria_label(title),
                        ),
                    ),
            );
        }
        if has_list {
            let rows = self.choices(m, cx);
            if m == Modal::LocalBranches {
                card = card.child(self.branch_summary(c, cx))
            }
            if m == Modal::BaseBranch {
                card = card.child(div().text_size(px(13.)).text_color(rgb(c.muted)).child(tr(
                    "Compare committed changes since the branches split. Uses local Git history.",
                )));
                if let Some(message) = &self.review.branches.message {
                    card = card.child(
                        div()
                            .text_size(px(13.))
                            .text_color(rgb(c.bad))
                            .child(message.clone()),
                    )
                }
            }
            if m == Modal::Bookmarks
                && let Some(msg) = &self.saved.library.error
            {
                card = card.child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(c.bad))
                        .child(msg.clone()),
                )
            }
            if m == Modal::Sources {
                card=card.child(div().px(px(4.)).text_size(px(13.)).text_color(rgb(c.muted))
                    .child(tr("Pages, files and tools from the loaded messages. Load earlier messages to see more.")))
            }
            if m == Modal::History {
                card = card.child(
                    row()
                        .px(px(4.))
                        .w_full()
                        .gap(px(8.))
                        .flex_shrink_0()
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(13.))
                                .text_color(rgb(c.muted))
                                .child(tr(
                                    "Pages visited in this window. Temporary chats are excluded.",
                                )),
                        )
                        .when(!self.history.rows.is_empty(), |s| {
                            s.child(pill(
                                "clear-pages",
                                tr("Clear history"),
                                false,
                                c,
                                cx,
                                |t, w, cx| t.show_modal(Modal::ClearHistory, w, cx),
                            ))
                        }),
                )
            }
            let selected = self.selected_index.min(rows.len().saturating_sub(1));
            let mut list_height = (height - 225.).clamp(126., 408.);
            if m == Modal::LocalBranches {
                list_height = list_height.min(rows.len().max(1) as f32 * 56.)
            }
            let mut list = col()
                .id(("options", m as usize))
                .track_scroll(&self.results_scroll)
                .w_full()
                .h(px(list_height))
                .overflow_y_scroll()
                .gap(px(2.));
            if rows.is_empty() {
                let loading = match m {
                    Modal::Sources => self.chat().loading,
                    Modal::History => false,
                    Modal::BaseBranch => self.review.branches.listing,
                    Modal::LocalBranches => self.branches.listing,
                    Modal::Plugins => {
                        self.session.catalog.loading_plugins || self.session.catalog.loading_apps
                    }
                    Modal::Skills => self.session.catalog.loading_skills,
                    _ => self.session.searching || self.session.listing,
                };
                let msg = if m == Modal::History && self.history.rows.is_empty() {
                    tr("No pages yet")
                } else if m == Modal::ChangedFiles {
                    tr("No matching files")
                } else if loading {
                    tr("Loading…")
                } else if m == Modal::BaseBranch && self.review.branches.items.is_empty() {
                    tr("No other branches found")
                } else if m == Modal::Bookmarks && self.saved.library.items.is_empty() {
                    tr("No bookmarks")
                } else {
                    tr("No results")
                };
                list = list.child(label(msg).text_color(rgb(c.muted)).p(px(16.)))
            }
            for (i, r) in rows.into_iter().enumerate() {
                let choice = r.clone();
                let draft_id = choice.value.clone();
                let bookmark = choice.value.clone();
                let link = choice.value.clone();
                list = list.child(
                    tile(("result", i), cx, move |t, w, cx| {
                        t.select_result(m, choice.clone(), w, cx)
                    })
                    .w_full()
                    .h(px(54.))
                    .flex_shrink_0()
                    .rounded(px(10.))
                    .px(px(10.))
                    .gap(px(11.))
                    .when(i == selected, |s| s.bg(rgb(c.badge)))
                    .hover(move |s| s.bg(rgb(c.raised)))
                    .child(icon(r.icon, 16., c.muted))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(label(r.title).text_size(px(14.)))
                            .child(
                                label(r.description)
                                    .text_size(px(12.5))
                                    .text_color(rgb(c.muted)),
                            ),
                    )
                    .when(m == Modal::History, |s| {
                        s.child(
                            tile(("history-delete", i), cx, move |t, _, cx| {
                                t.history.remove(&link);
                                t.selected_index = t
                                    .selected_index
                                    .min(t.choices(Modal::History, cx).len().saturating_sub(1));
                                cx.notify()
                            })
                            .size(px(26.))
                            .flex_shrink_0()
                            .rounded_md()
                            .justify_center()
                            .hover(move |s| s.bg(rgb(c.hover)))
                            .child(icon("x", 14., c.muted))
                            .tooltip(|w, cx| Tooltip::new(tr("Remove from history")).build(w, cx)),
                        )
                    })
                    .when(m == Modal::Bookmarks, |s| {
                        s.child(
                            tile(("bookmark-edit", i), cx, move |t, w, cx| {
                                if let Some(b) = t.saved.library.get(&bookmark).cloned() {
                                    t.edit_bookmark(b, w, cx)
                                }
                            })
                            .size(px(26.))
                            .rounded_md()
                            .justify_center()
                            .hover(move |s| s.bg(rgb(c.hover)))
                            .child(icon("pencil", 14., c.muted))
                            .tooltip(|w, cx| Tooltip::new(tr("Edit bookmark")).build(w, cx)),
                        )
                    })
                    .when(m == Modal::Drafts, |s| {
                        s.child(
                            tile(("delete-draft", i), cx, move |t, w, cx| {
                                t.target = draft_id.clone();
                                t.show_modal(Modal::DeleteDraft, w, cx)
                            })
                            .size(px(26.))
                            .rounded_md()
                            .justify_center()
                            .hover(move |s| s.bg(rgb(c.hover)))
                            .child(icon("trash", 14., c.muted))
                            .tooltip(|w, cx| Tooltip::new(tr("Discard draft")).build(w, cx)),
                        )
                    })
                    .when(m == Modal::Archived, |s| {
                        s.child(
                            label(tr("Restore"))
                                .text_color(rgb(c.subtle))
                                .text_size(px(12.)),
                        )
                    }),
                )
            }
            if m == Modal::Archived && self.session.arch_more.is_some() {
                list = list.child(pill(
                    "arch-more",
                    tr("Load more"),
                    false,
                    c,
                    cx,
                    |t, _, _| t.session.index(true, true),
                ))
            }
            if m != Modal::LocalBranches || self.branches.view.is_some() {
                card = card.child(list)
            }
        } else {
            match m {
                Modal::Patch => card = card.child(self.patch_confirmation(height, c, cx)),
                Modal::DiffComment => card = card.child(self.comment_view(height, c, cx)),
                Modal::EditBookmark => card = card.child(self.bookmark_form(c, cx)),
                Modal::Implement => card = card.child(self.plan_view(c, cx)),
                Modal::Goal => card = card.child(self.goal_view(cx)),
                Modal::BrowserExcerpt => {
                    card = card
                        .child(
                            div()
                                .id("browser-excerpt")
                                .max_h(px((height - 235.).min(337.)))
                                .overflow_y_scroll()
                                .line_height(px(21.))
                                .text_size(px(14.))
                                .p(px(12.))
                                .bg(rgb(c.bg))
                                .rounded(px(12.))
                                .child(gpui_base::SelectableText::new(
                                    "browser-text",
                                    self.excerpt.clone(),
                                )),
                        )
                        .child(
                            row()
                                .justify_end()
                                .gap(px(8.))
                                .child(pill(
                                    "cancel-web",
                                    tr("Отмена"),
                                    false,
                                    c,
                                    cx,
                                    |t, w, cx| t.dismiss(w, cx),
                                ))
                                .child(pill(
                                    "attach-web",
                                    tr("Add to chat"),
                                    true,
                                    c,
                                    cx,
                                    |t, w, cx| t.commit_dialog(w, cx),
                                )),
                        )
                }
                Modal::StartReview => {
                    let valid = self
                        .review_kind
                        .params(self.query.read(cx).value().as_ref())
                        .is_some()
                        && !self.chat().busy()
                        && !self.chat().queue.pending;
                    card=card.child(label(self.review_kind.label()).font_weight(FontWeight::MEDIUM))
                        .child(div().text_size(px(13.)).text_color(rgb(c.muted)).child(self.cwd()))
                        .child(div().text_size(px(13.)).child(if self.prefs().detached_review{tr("This starts a Codex review in a new read-only chat and uses your account’s model allowance.")}else{tr("This starts a Codex review in this chat and uses your account’s model allowance.")}))
                        .child(row().justify_end().gap(px(8.)).child(pill("cancel-review",tr("Отмена"),false,c,cx,|t,w,cx|t.dismiss(w,cx)))
                            .child(pill("apply-review",tr("Start review"),true,c,cx,|t,w,cx|t.commit_dialog(w,cx)).opacity(if valid{1.}else{0.38})))
                }
                Modal::ProjectEditor => card = card.child(self.project_editor_view(height, c, cx)),
                Modal::Commit => card = card.child(self.commit_content(height, c, cx)),
                Modal::CreateBranch | Modal::SwitchBranch => {
                    card = card.child(self.checkout_dialog(c, cx))
                }
                Modal::EditQueued => card = card.child(self.queue_dialog(c, cx)),
                Modal::Downloads => card = card.child(self.download_view(ww, height, c, cx)),
                Modal::Image => card = card.child(self.gallery_view(ww, height, c, cx)),
                Modal::About => {
                    static LOGO: std::sync::OnceLock<std::sync::Arc<gpui::Image>> =
                        std::sync::OnceLock::new();
                    let logo = LOGO.get_or_init(|| {
                        std::sync::Arc::new(gpui::Image::from_bytes(
                            ImageFormat::Png,
                            include_bytes!(concat!(env!("OUT_DIR"), "/logo.png")).to_vec(),
                        ))
                    });
                    card=card.child(row().gap(px(14.)).child(img(logo.clone()).size(px(60.)).flex_shrink_0())
                        .child(div().child(concat!("Codex Rust  ·  ",env!("CARGO_PKG_VERSION"))).font_weight(FontWeight::MEDIUM)))
                        .child(div().text_color(rgb(c.subtle)).child(tr("An independent Windows client built with Rust and GPUI. Chat and tools run through the local Codex app server. WebView2 is used for browser tabs.")))
                        .child(label(if self.session.ready{tr("Connected to Codex")}else{tr("Disconnected")}).text_color(rgb(if self.session.ready{c.good}else{c.bad})))
                        .child(pill("open-data",tr("Open data folder"),false,c,cx,|_,_,cx|cx.open_with_system(Path::new(DATA))))
                }
                Modal::Settings => unreachable!(),
                _ => {
                    if m == Modal::EditGoal && self.chat().goal.is_none() {
                        card=card.child(div().text_color(rgb(c.muted)).child(tr("Starting a goal lets Codex continue working in this chat until it finishes or you pause it.")))
                    }
                    if m == Modal::ClearGoal {
                        card = card.child(div().child(tr(
                            "Remove the objective and its progress. This keeps your conversation.",
                        )))
                    }
                    if matches!(m, Modal::NewFile | Modal::NewFolder | Modal::CopyFile) {
                        card = card.child(self.files.operation_note(c))
                    }
                    if m == Modal::DiscardFile {
                        card = card.child(div().child(format!(
                            "Your changes to {} will be lost.",
                            self.files.discard_name()
                        )))
                    }
                    if m == Modal::ClearHistory {
                        card=card.child(div().child(tr("Remove the list of pages from this window. Open tabs, saved bookmarks and site data will stay in place.")))
                    }
                    if m == Modal::DeleteDraft {
                        card=card.child(div().child(tr("This removes the unsent message and its saved copy. Attached files stay on disk.")))
                    }
                    if m == Modal::CloseTemporary {
                        card=card.child(div().child(tr("This chat and its draft will be gone and can’t be recovered. Files you created will stay on disk.")))
                    }
                    if m == Modal::Close {
                        if self
                            .session
                            .chats
                            .values()
                            .any(|v| v.temporary.is_some() && !v.messages.is_empty())
                        {
                            card = card
                                .child(div().child(tr("Temporary and side chats will be lost.")))
                        }
                        if self.draft_at_risk() {
                            card=card.child(div().text_color(rgb(c.bad)).child(tr("One or more drafts could not be saved. Closing will discard the unsaved text.")))
                        }
                        if self.downloads.running() {
                            card = card.child(
                                div().child(tr("Closing now will cancel unfinished downloads.")),
                            )
                        }
                        if self.files.dirty() {
                            card = card.child(
                                div()
                                    .text_color(rgb(c.bad))
                                    .child(tr("Closing will discard your unsaved file edits.")),
                            )
                        }
                        if self.active_work() || self.dictation.active() || self.terminal.any_live()
                        {
                            card=card.child(div().child(tr("Closing stops turns started here, recordings, and local terminals.")))
                        }
                    }
                    if m == Modal::SectionDelete {
                        card=card.child(div().child(tr("This removes the section from Codex. Chats in it move out of the section.")))
                    }
                    if m == Modal::ConfirmArchive {
                        card=card.child(div().child(tr("This chat will move to Archived chats in Codex. You can restore it later.")))
                    }
                    card = card.child(
                        row()
                            .w_full()
                            .justify_end()
                            .gap(px(8.))
                            .mt(px(6.))
                            .child(pill(
                                "cancel",
                                tr("Отмена"),
                                false,
                                c,
                                cx,
                                |t, w, cx| t.dismiss(w, cx),
                            ))
                            .child(pill(
                                "apply",
                                match m {
                                    Modal::ClearHistory => tr("Clear history"),
                                    Modal::GoLine => tr("Go"),
                                    Modal::DiscardFile | Modal::DeleteDraft => tr("Discard"),
                                    Modal::ClearGoal => tr("Remove"),
                                    Modal::EditGoal if self.chat().goal.is_none() => {
                                        tr("Start goal")
                                    }
                                    Modal::Close | Modal::CloseTemporary => tr("Close"),
                                    Modal::ConfirmArchive => tr("Archive"),
                                    Modal::SectionDelete => tr("Remove section"),
                                    Modal::NewFile | Modal::NewFolder | Modal::SectionNew => {
                                        tr("Create")
                                    }
                                    _ => tr("Save"),
                                },
                                true,
                                c,
                                cx,
                                |t, w, cx| t.commit_dialog(w, cx),
                            )),
                    )
                }
            }
        }
        row()
            .id("modal-backdrop")
            .absolute()
            .inset_0()
            .size_full()
            .justify_center()
            .opacity(self.motion.dialog_opacity)
            .bg(rgba(0x00000077))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|t, _, w, cx| t.dismiss(w, cx)),
            )
            .child(card)
    }
}
