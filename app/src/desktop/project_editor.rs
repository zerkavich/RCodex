//! Local projects are saved by the same JSON-RPC service that lists them. The
//! first source is primary. Reordering sources never moves a directory on disk.
use super::*;
use crate::session::{ProjectEdit, ProjectResult, windows_key};

#[derive(Default)]
pub(super) struct Editor {
    pub draft: ProjectEdit,
    pub scratch: bool,
    pub confirming: bool,
    generation: u64,
    ticket: Option<u64>,
    issue: Option<String>,
    location: Option<String>,
    active: String,
}
impl Editor {
    pub fn title(&self) -> &'static str {
        if self.confirming {
            "Remove local project?"
        } else if self.draft.before.is_some() {
            "Edit project"
        } else {
            tr("Create project")
        }
    }
    pub fn initial_name(&self) -> String {
        self.draft
            .before
            .as_ref()
            .map(|p| p.name.clone())
            .or_else(|| self.draft.roots.first().map(|s| file_name(s)))
            .unwrap_or_default()
    }
    fn fail(&mut self, error: impl ToString) {
        self.issue = Some(error.to_string())
    }
}
impl Desktop {
    pub(super) fn create_project(&mut self, w: &mut Win, cx: &mut Cx) {
        self.project_dialog(None, w, cx)
    }
    pub(super) fn edit_project(&mut self, w: &mut Win, cx: &mut Cx) {
        self.project_dialog(Some(self.target.clone()), w, cx)
    }
    fn project_dialog(&mut self, path: Option<String>, w: &mut Win, cx: &mut Cx) {
        if self.session.projects.writing() {
            self.session.banner = Some("Wait for the current project to finish saving.".into());
            return;
        }
        let mut e = Editor {
            generation: self.project_editor.generation + 1,
            active: self.session.active.clone(),
            ..Default::default()
        };
        if let Some(path) = path {
            if let Some(p) = self.session.projects.by_path(&path) {
                e.draft = ProjectEdit::existing(p)
            } else if let Err(err) = e.draft.add(path) {
                e.fail(err)
            }
        }
        self.project_editor = e;
        self.show_modal(Modal::ProjectEditor, w, cx)
    }
    pub(super) fn add_sources(&mut self, paths: Vec<PathBuf>, w: &mut Win, cx: &mut Cx) {
        if self.modal != Some(Modal::ProjectEditor)
            || self.project_editor.confirming
            || self.session.projects.writing()
        {
            return;
        }
        let e = &mut self.project_editor;
        e.issue = None;
        for p in paths {
            let Some(path) = p.to_str() else {
                e.fail("Codex requires a Unicode path.");
                continue;
            };
            if let Some(other) = self.session.projects.by_path(path)
                && e.draft.before.as_ref().is_none_or(|p| p.id != other.id)
            {
                e.fail(format!(
                    "{} already belongs to {}.",
                    file_name(path),
                    other.name
                ));
                continue;
            }
            if let Err(msg) = e.draft.add(path.into()) {
                e.fail(msg);
                continue;
            }
            e.scratch = false
        }
        if self.query.read(cx).value().trim().is_empty()
            && let Some(path) = e.draft.roots.first()
        {
            self.query.update(cx, |s, c| {
                s.set_value(file_name(path), w, c);
                s.focus(w, c);
                s.select_all(w, c)
            })
        }
        cx.notify()
    }
    fn choose_sources(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.session.projects.writing() {
            return;
        }
        self.project_editor.generation += 1;
        let generation = self.project_editor.generation;
        let account = self.session.account_epoch;
        let pending = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Add folder".into()),
        });
        cx.spawn_in(w, async move |weak, cx| {
            let result = pending.await;
            let _ = weak.update_in(cx, |t, w, cx| {
                if t.modal != Some(Modal::ProjectEditor)
                    || account != t.session.account_epoch
                    || generation != t.project_editor.generation
                {
                    return;
                }
                match result {
                    Ok(Ok(Some(paths))) => t.add_sources(paths, w, cx),
                    Ok(Ok(None)) => {}
                    _ => {
                        t.project_editor.fail("Couldn’t open the folder picker.");
                        cx.notify()
                    }
                }
            });
        })
        .detach()
    }
    pub(super) fn save_project_editor(&mut self, delete: bool, cx: &mut Cx) {
        if self.modal != Some(Modal::ProjectEditor)
            || self.session.projects.writing()
            || self.project_editor.confirming != delete
        {
            return;
        }
        let name = self.query.read(cx).value().trim().to_string();
        let e = &mut self.project_editor;
        e.issue = None;
        cx.notify();
        if e.scratch && !delete {
            if !self.session.ready {
                e.fail("Reconnect to Codex before creating a folder.");
                return;
            }
            if let Err(err) = workspace::document::new_name(&name) {
                e.fail(err);
                return;
            }
            let parent = Path::new(DEFAULT_PROJECT);
            let mut draft = e.draft.clone();
            let path = parent.join(&name).to_string_lossy().into_owned();
            if let Err(err) = draft
                .add(path.clone())
                .and_then(|_| self.session.projects.validate(&draft, &name, false))
            {
                e.fail(err);
                return;
            }
            if let Err(err) = workspace::document::create(parent, parent, &name, None) {
                e.fail(err);
                return;
            }
            e.draft = draft;
            e.scratch = false;
            e.location = Some(path);
        }
        match self.session.edit_project(&e.draft, &name, delete) {
            Ok(id) => e.ticket = Some(id),
            Err(msg) => e.fail(msg),
        }
    }
    pub(super) fn project_events(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some((ticket, result)) = self.session.projects.take_result() else {
            return;
        };
        let here =
            self.modal == Some(Modal::ProjectEditor) && self.project_editor.ticket == Some(ticket);
        if self.project_editor.ticket == Some(ticket) {
            self.project_editor.ticket = None
        }
        let result = match result {
            Ok(v) => v,
            Err(msg) => {
                if here {
                    self.project_editor.fail(msg)
                } else {
                    self.session.banner = Some(msg)
                }
                return;
            }
        };
        if matches!(result, ProjectResult::Removed)
            && let Some(p) = &self.project_editor.draft.before
        {
            let matches_source =
                |path: &String| p.roots.iter().any(|r| windows_key(path) == windows_key(r));
            self.session
                .prefs
                .projects
                .retain(|path| !matches_source(path));
            for path in &p.roots {
                self.session.prefs.hidden.insert(path.clone());
            }
            self.session.save()
        }
        let select = here && self.project_editor.active == self.session.active;
        if here {
            self.dismiss(w, cx)
        }
        match result {
            ProjectResult::Created(path) => {
                if select {
                    self.choose_project(path, w, cx)
                }
                self.notify_success("Project created", cx)
            }
            ProjectResult::Updated => self.notify_success("Project saved", cx),
            ProjectResult::Removed => self.notify_success("Local project removed", cx),
        }
    }
    fn project_source(&self, index: usize, path: &str, busy: bool, c: Colors, cx: &mut Cx) -> Div {
        let name = file_name(path);
        let full = SharedString::from(path.to_owned());
        let mut r = row()
            .w_full()
            .px(px(11.))
            .h(px(59.))
            .flex_shrink_0()
            .gap(px(10.))
            .child(icon("folder", 17., c.subtle))
            .child(
                col()
                    .id(("source-name", index))
                    .flex_1()
                    .gap(px(2.))
                    .child(
                        label(if name.is_empty() {
                            path.to_owned()
                        } else {
                            name
                        })
                        .font_weight(FontWeight::MEDIUM),
                    )
                    .child(
                        label(path.to_owned())
                            .text_size(px(12.))
                            .text_color(rgb(c.muted)),
                    )
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(full.clone(), Some(340.), c, c.bg == 0xffffff, w, cx)),
            );
        if index == 0 {
            r=r.child(row().id("primary-source").h(px(23.)).rounded_full().bg(rgb(c.badge)).px(px(9.))
                .text_color(rgb(c.subtle)).text_size(px(12.)).child(tr("Primary"))
                .tooltip_show_delay(Duration::from_millis(200))
                .tooltip(move |w, cx| {
                    fast_tooltip(
                        tr("Codex looks in the primary folder for AGENTS.md, config.toml, and skill files"),
                        Some(340.),
                        c,
                        c.bg == 0xffffff,
                        w,
                        cx,
                    )
                }))
        } else if !busy {
            r = r.child(
                tile(("primary", index), cx, move |t, _, _| {
                    t.project_editor.draft.promote(index);
                    t.project_editor.issue = None
                })
                .px(px(7.))
                .h(px(25.))
                .rounded(px(6.))
                .text_size(px(12.))
                .text_color(rgb(c.muted))
                .hover(move |s| s.bg(rgb(c.hover)).text_color(rgb(c.fg)))
                .child(tr("Make primary")),
            )
        }
        if !busy {
            r = r.child(
                tile(("remove-source", index), cx, move |t, _, _| {
                    t.project_editor.draft.remove(index);
                    t.project_editor.issue = None
                })
                .justify_center()
                .rounded(px(6.))
                .size(px(24.))
                .flex_shrink_0()
                .hover(move |s| s.bg(rgb(c.hover)))
                .child(icon("x", 14., c.muted))
                .tooltip_show_delay(Duration::from_millis(200))
                .tooltip(move |w, cx| {
                    fast_tooltip(tr("Remove folder"), None, c, c.bg == 0xffffff, w, cx)
                }),
            )
        }
        r
    }

    pub(super) fn project_editor_view(&self, height: f32, c: Colors, cx: &mut Cx) -> Div {
        let editor = &self.project_editor;
        let draft = &editor.draft;
        let busy = self.session.projects.writing();
        let mut body = col().gap(px(12.)).w_full().text_size(px(13.5));
        let mut footer = row()
            .w_full()
            .gap(px(8.))
            .flex_shrink_0()
            .justify_end()
            .mt(px(3.));
        if editor.confirming {
            let name = draft
                .before
                .as_ref()
                .map(|p| p.name.clone())
                .unwrap_or_default();
            body=body.child(div().child(format!("Remove “{name}” from your local Codex project list? Your folders will stay on disk.")));
            if !busy {
                footer = footer
                    .child(pill("back-project", tr("Cancel"), false, c, cx, |t, w, cx| {
                        t.project_editor.confirming = false;
                        t.project_editor.issue = None;
                        t.query.update(cx, |q, c| q.focus(w, c))
                    }))
                    .child(
                        pill(
                            "remove-project",
                            "Remove project",
                            true,
                            c,
                            cx,
                            |t, _, cx| t.save_project_editor(true, cx),
                        )
                        .bg(rgb(c.bad))
                        .text_color(rgb(0xffffff)),
                    )
            }
        } else {
            let editing = draft.before.is_some();
            let mut list = col()
                .w_full()
                .rounded(px(12.))
                .border_1()
                .border_color(rgb(c.border))
                .overflow_hidden();
            if draft.roots.is_empty() {
                if !editing {
                    let mut modes = row().gap(px(5.)).w_full().flex_shrink_0();
                    for (i, (title, ic)) in [
                        ("Start from scratch", "folder-plus"),
                        ("Use an existing folder", "folder-open"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let selected = (i == 0) == editor.scratch;
                        modes = modes.child(
                            tile(("source-mode", i), cx, move |t, w, cx| {
                                if !t.session.projects.writing() {
                                    t.project_editor.scratch = i == 0;
                                    t.project_editor.issue = None;
                                    if i == 1 {
                                        t.choose_sources(w, cx)
                                    } else {
                                        t.query.update(cx, |s, c| s.focus(w, c))
                                    }
                                }
                            })
                            .flex_1()
                            .min_w_0()
                            .gap(px(7.))
                            .p(px(10.))
                            .rounded(px(10.))
                            .border_1()
                            .border_color(rgb(if selected { c.muted } else { c.border }))
                            .when(selected, |s| s.bg(rgb(c.raised)))
                            .hover(move |s| s.bg(rgb(c.hover)))
                            .child(icon(ic, 16., c.fg))
                            .child(label(title)),
                        )
                    }
                    body = body.child(modes)
                }
                if editor.scratch {
                    let name = self.query.read(cx).value().trim().to_owned();
                    let preview = if name.is_empty() {
                        tr("Project name")
                    } else {
                        &name
                    };
                    list = list.child(
                        row()
                            .p(px(13.))
                            .gap(px(10.))
                            .child(icon("folder", 17., c.muted))
                            .child(
                                label(format!(r"{DEFAULT_PROJECT}\{preview}"))
                                    .text_color(rgb(c.subtle)),
                            ),
                    )
                } else {
                    list = list.child(
                        row()
                            .w_full()
                            .justify_center()
                            .py(px(18.))
                            .text_color(rgb(c.muted))
                            .child(tr("Add folders Codex can read and edit")),
                    )
                }
            } else {
                let mut rows = col()
                    .id("project-sources")
                    .max_h(px((height - 396.).clamp(64., 250.)))
                    .overflow_y_scroll();
                for (index, path) in draft.roots.iter().enumerate() {
                    if index != 0 {
                        rows = rows.child(line(c))
                    }
                    rows = rows.child(self.project_source(index, path, busy, c, cx))
                }
                list = list.child(rows)
            }
            if !editor.scratch && !busy {
                list = list.child(line(c)).child(
                    tile("add-source", cx, Self::choose_sources)
                        .h(px(38.))
                        .w_full()
                        .flex_shrink_0()
                        .px(px(12.))
                        .gap(px(9.))
                        .hover(move |s| s.bg(rgb(c.hover)))
                        .child(icon("plus", 16., c.subtle))
                        .child(tr("Add folder")),
                )
            }
            body = body.child(
                col()
                    .gap(px(7.))
                    .child(label(tr("Source folders")).font_weight(FontWeight::MEDIUM))
                    .child(list),
            );
            if let Some(location) = &editor.location {
                body = body.child(
                    label(format!("{} {location}", tr("Folder created at")))
                        .text_size(px(12.))
                        .text_color(rgb(c.muted)),
                )
            }
            body = body.child(
                div()
                    .text_color(rgb(c.muted))
                    .text_size(px(12.5))
                    .child(tr("Changes sync with the project list in your local Codex app.")),
            );
            if !busy {
                if editing {
                    footer = footer
                        .child(
                            tile("confirm-remove-project", cx, |t, w, cx| {
                                t.project_editor.issue = None;
                                t.project_editor.confirming = true;
                                w.focus(&t.focus, cx)
                            })
                            .h(px(29.))
                            .min_w_0()
                            .px(px(5.))
                            .rounded(px(7.))
                            .text_color(rgb(c.bad))
                            .hover(move |s| s.bg(rgb(c.hover)))
                            .child(label(tr("Remove local project"))),
                        )
                        .child(space())
                }
                let enabled = !self.query.read(cx).value().trim().is_empty()
                    && (editor.scratch || !draft.roots.is_empty());
                footer = footer
                    .child(pill(
                        "project-cancel",
                        tr("Cancel"),
                        false,
                        c,
                        cx,
                        |t, w, cx| t.dismiss(w, cx),
                    ))
                    .child(
                        pill(
                            "project-save",
                            if editing { tr("Save") } else { tr("Create project") },
                            true,
                            c,
                            cx,
                            |t, _, cx| t.save_project_editor(false, cx),
                        )
                        .when(!enabled, |s| s.opacity(0.5)),
                    )
            }
        }
        if busy {
            footer = footer.child(
                label(if editor.confirming {
                    "Removing…"
                } else {
                    "Saving…"
                })
                .text_color(rgb(c.muted)),
            )
        }
        if let Some(msg) = &editor.issue {
            body = body.child(
                div()
                    .text_size(px(13.))
                    .text_color(rgb(c.bad))
                    .child(truncate(msg, 230)),
            )
        }
        body.child(footer)
    }
}
