use super::*;

#[derive(Clone)]
pub(crate) struct Pending {
    folder: PathBuf,
    root: PathBuf,
    source: Option<PathBuf>,
    mode: Modal,
    error: Option<String>,
}

impl FilePane {
    pub(in crate::desktop) fn operation_note(&self, c: Colors) -> Div {
        let mut body = col()
            .gap(px(6.))
            .text_size(px(13.))
            .text_color(rgb(c.muted));
        if let Some(plan) = &self.operation {
            body = body.child(div().child(plan.folder.to_string_lossy().into_owned()));
            if plan.mode == Modal::CopyFile {
                body=body.child(div().child(tr("Saves the current text in a new file. Edits in the original tab stay as they are.")))
            }
            if self.writing {
                body = body.child(label(tr("Saving…")))
            }
            if let Some(error) = plan.error.as_ref() {
                body = body.child(div().text_color(rgb(c.bad)).child(error.clone()))
            }
        }
        body
    }
    pub(in crate::desktop) fn allow_copy(&self) -> bool {
        self.current()
            .is_some_and(|t| !t.saving && t.doc.as_ref().is_some_and(Document::can_copy))
    }
    pub(in crate::desktop) fn copy_name(&self) -> String {
        let Some(p) = self.selected.as_ref() else {
            return String::new();
        };
        let name = p.file_stem().unwrap_or_default().to_string_lossy();
        let ext = p
            .extension()
            .map(|ext| format!(".{}", ext.to_string_lossy()))
            .unwrap_or_default();
        format!("{name} copy{ext}")
    }
    pub(in crate::desktop) fn active_dir(&self) -> PathBuf {
        self.selected
            .as_ref()
            .and_then(|t| t.parent())
            .map_or_else(|| self.dir.clone(), Path::to_path_buf)
    }
    pub(in crate::desktop) fn display_path(&self) -> PathBuf {
        self.selected.clone().unwrap_or_else(|| self.dir.clone())
    }
    pub(in crate::desktop) fn file_relative(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .to_string_lossy()
            .into_owned()
    }
}
impl Desktop {
    pub(in crate::desktop) fn prepare_file(
        &mut self,
        mode: Modal,
        folder: Option<PathBuf>,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        if self.files.writing || self.files.loading || self.files.root != Path::new(&self.cwd()) {
            return;
        }
        if mode == Modal::CopyFile && !self.files.allow_copy() {
            return;
        }
        self.files.operation = Some(Pending {
            root: self.files.root.clone(),
            folder: folder.unwrap_or_else(|| self.files.active_dir()),
            source: self.files.selected.clone(),
            mode,
            error: None,
        });
        self.show_modal(mode, w, cx)
    }
    pub(in crate::desktop) fn create_file(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some(plan) = self.files.operation.clone() else {
            return;
        };
        if self.files.writing
            || self.modal != Some(plan.mode)
            || self.files.root != plan.root
            || self.files.selected != plan.source
            || plan.root != Path::new(&self.cwd())
        {
            return;
        }
        let name = self.query.read(cx).value().to_string();
        if let Err(e) = document::new_name(&name) {
            if let Some(p) = self.files.operation.as_mut() {
                p.error = Some(e.to_string())
            }
            cx.notify();
            return;
        }
        let bytes = match plan.mode {
            Modal::NewFile => Some(vec![]),
            Modal::NewFolder => None,
            Modal::CopyFile => {
                let Some(tab) = self.files.current() else {
                    return;
                };
                let (Some(editor), Some(doc)) = (&tab.state, &tab.doc) else {
                    return;
                };
                match doc.copy_bytes(&editor.read(cx).value()) {
                    Ok(text) => Some(text),
                    Err(e) => {
                        if let Some(p) = self.files.operation.as_mut() {
                            p.error = Some(e.to_string())
                        }
                        cx.notify();
                        return;
                    }
                }
            }
            _ => return,
        };
        self.files.writing = true;
        if let Some(p) = self.files.operation.as_mut() {
            p.error = None
        }
        let epoch = self.session.account_epoch;
        let ticket = self.files.request;
        let work = cx.background_executor().spawn(async move {
            let result = document::create(&plan.root, &plan.folder, &name, bytes);
            (plan, result)
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let (plan, result) = work.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                if epoch != t.session.account_epoch {
                    return;
                }
                t.files.writing = false;
                let active = t.files.request == ticket
                    && t.modal == Some(plan.mode)
                    && t.files.root == plan.root
                    && t.panel == Some(Panel::Files);
                match result {
                    Ok(path) if active => {
                        t.dismiss(w, cx);
                        t.files.operation = None;
                        if plan.mode == Modal::NewFile {
                            t.files.edit_after_open = Some(path.clone())
                        }
                        t.open_files(Some(path), w, cx)
                    }
                    Ok(path) => t.session.banner = Some(format!("{} {}", tr("Created"), path.display())),
                    Err(e) if active => {
                        if let Some(op) = t.files.operation.as_mut() {
                            op.error = Some(e.to_string())
                        }
                    }
                    Err(e) => {
                        t.session.banner = Some(format!("{} {e}", tr("Could not create file or folder.")))
                    }
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
    pub(in crate::desktop) fn create_artifact_from_template(
        &mut self,
        kind: &'static str,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        let Some(plan) = self.files.operation.clone() else {
            return;
        };
        if self.files.writing || plan.mode != Modal::NewFile || plan.root != Path::new(&self.cwd()) {
            return;
        }
        let default_name = match kind {
            "docx" => "document.docx",
            "xlsx" => "spreadsheet.xlsx",
            _ => crate::workspace::artifact_preview::artifact_template(kind).0,
        };
        let typed = self.query.read(cx).value().trim().to_owned();
        let name = if typed.is_empty() {
            default_name.to_owned()
        } else if typed.contains('.') {
            typed
        } else {
            format!("{typed}.{kind}")
        };
        if let Err(e) = document::new_name(&name) {
            if let Some(p) = self.files.operation.as_mut() {
                p.error = Some(e.to_string())
            }
            cx.notify();
            return;
        }
        self.files.writing = true;
        let epoch = self.session.account_epoch;
        let ticket = self.files.request;
        let work = cx.background_executor().spawn(async move {
            let res = if matches!(kind, "docx" | "xlsx") {
                let target = plan.folder.join(&name);
                if target.exists() {
                    Err(anyhow::anyhow!("File already exists: {name}"))
                } else {
                    crate::workspace::artifact_preview::write_office_template(&target, kind)
                        .map(|()| target)
                }
            } else {
                let (_, body) = crate::workspace::artifact_preview::artifact_template(kind);
                document::create(&plan.root, &plan.folder, &name, Some(body.as_bytes().to_vec()))
            };
            (plan, res)
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let (plan, result) = work.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                if epoch != t.session.account_epoch {
                    return;
                }
                t.files.writing = false;
                let active = t.files.request == ticket
                    && t.modal == Some(Modal::NewFile)
                    && t.files.root == plan.root;
                match result {
                    Ok(path) if active => {
                        t.dismiss(w, cx);
                        t.files.operation = None;
                        if !matches!(kind, "docx" | "xlsx") {
                            t.files.edit_after_open = Some(path.clone());
                        }
                        t.open_files(Some(path), w, cx);
                    }
                    Ok(path) => t.session.banner = Some(format!("{} {}", tr("Created"), path.display())),
                    Err(e) if active => {
                        if let Some(op) = t.files.operation.as_mut() {
                            op.error = Some(e.to_string())
                        }
                    }
                    Err(e) => {
                        t.session.banner = Some(format!("{} {e}", tr("Could not create artifact.")))
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
