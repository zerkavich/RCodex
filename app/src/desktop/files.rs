//! Native project explorer and per-file editor state.
use super::*;
mod create;
mod preview;
use workspace::preview::Mode;
mod tree;
use gpui_component::input::{Editor, EditorState};
use workspace::document::{self, Document, Loaded};
use workspace::links::{self, Location};

struct Tab {
    path: PathBuf,
    root: PathBuf,
    mode: Mode,
    preview_scroll: ScrollHandle,
    doc: Option<Document>,
    state: Option<Entity<EditorState>>,
    dirty: bool,
    saving: bool,
    editing: bool,
    error: Option<String>,
}
#[derive(Default)]
pub(super) struct FilePane {
    pub dir: PathBuf,
    root: PathBuf,
    tree: tree::Tree,
    tab_scroll: ScrollHandle,
    items: Vec<Entry>,
    tabs: Vec<Tab>,
    selected: Option<PathBuf>,
    discard: Option<PathBuf>,
    request: u64,
    loading: bool,
    error: Option<String>,
    operation: Option<create::Pending>,
    writing: bool,
    edit_after_open: Option<PathBuf>,
}
impl FilePane {
    pub(super) fn checkout_changed(&mut self, root: &Path) {
        // Drop only clean buffers from the affected checkout. Outstanding
        // reads carry the old sequence number and cannot restore stale text.
        self.tabs
            .retain(|tab| tab.dirty || tab.saving || !tab.root.starts_with(root));
        if self.root.starts_with(root) {
            self.request = self.request.wrapping_add(1);
            self.loading = false;
            self.tree = Default::default();
            self.dir.clear();
            self.items.clear();
            self.selected = None;
            self.edit_after_open = None;
        }
    }
    #[cfg(debug_assertions)]
    pub fn ready_for_edit(&self) -> bool {
        self.current()
            .is_some_and(|v| v.doc.as_ref().is_some_and(|d| !d.read_only))
    }
    pub fn known_folder(&self, path: &Path) -> bool {
        self.tree.folder(path) || self.dir == path
    }
    pub fn dirty(&self) -> bool {
        self.tabs.iter().any(|t| t.dirty)
    }
    pub fn saving(&self) -> bool {
        self.writing || self.tabs.iter().any(|t| t.saving)
    }
    pub fn discard_name(&self) -> String {
        self.discard
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
    fn current(&self) -> Option<&Tab> {
        self.tabs
            .iter()
            .find(|t| Some(&t.path) == self.selected.as_ref() && self.root == t.root)
    }
    fn current_mut(&mut self) -> Option<&mut Tab> {
        self.tabs
            .iter_mut()
            .find(|t| Some(&t.path) == self.selected.as_ref() && self.root == t.root)
    }
    pub(super) fn has_text(&self) -> bool {
        self.current().is_some_and(|tab| tab.state.is_some())
    }
    #[cfg(debug_assertions)]
    pub(super) fn selected_text(&self, cx: &App) -> Option<String> {
        let editor = self.current()?.state.as_ref()?.read(cx);
        let range = editor.selected_range();
        Some(editor.value()[range].to_string())
    }
    pub fn searching(&self, cx: &App) -> bool {
        self.current()
            .filter(|tab| tab.mode != Mode::Preview)
            .and_then(|tab| tab.state.as_ref())
            .is_some_and(|s| s.read(cx).search_session().open)
    }
    pub fn focused(&self, w: &Win, cx: &App) -> bool {
        self.current()
            .and_then(|tab| tab.state.as_ref())
            .is_some_and(|state| state.focus_handle(cx).is_focused(w))
    }
    fn close(&mut self, path: &Path) {
        self.tabs
            .retain(|tab| tab.root != self.root || tab.path != path || tab.saving);
        if self.selected.as_deref() == Some(path) {
            self.selected = None
        }
        self.discard = None
    }
    pub fn discard(&mut self) {
        if let Some(path) = self.discard.take() {
            self.close(&path)
        }
    }
    fn affected(tab: &Tab, plan: &workspace::git::patch::Prepared) -> bool {
        use crate::session::windows_key;
        let key = windows_key(&tab.path.to_string_lossy());
        plan.files
            .iter()
            .any(|f| windows_key(&f.path.to_string_lossy()) == key)
    }
    pub fn overlap(&self, plan: &workspace::git::patch::Prepared) -> bool {
        self.writing
            || self
                .tabs
                .iter()
                .any(|t| (t.saving || t.dirty) && Self::affected(t, plan))
    }
    pub fn invalidate_patch(&mut self, plan: &workspace::git::patch::Prepared) {
        self.tabs
            .retain(|t| t.saving || t.dirty || !Self::affected(t, plan));
        if self.current().is_none() {
            self.selected = None
        }
    }
    pub fn reset_account(&mut self, cx: &App) -> Option<String> {
        let mut note = None;
        let recovery = Path::new(DATA).join("recovery").join(format!(
            "{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_micros()
        ));
        for (i, tab) in self.tabs.iter().enumerate().filter(|(_, t)| t.dirty) {
            if let Some(state) = &tab.state {
                let name = format!("{i}-{}", file_name(&tab.path.to_string_lossy()));
                let result = std::fs::create_dir_all(&recovery).and_then(|_| {
                    std::fs::write(recovery.join(name), state.read(cx).value().as_bytes())
                });
                note=Some(match result{
                    Ok(())=>"Account changed. Unsaved editor buffers were preserved in the local data folder under recovery.".to_string(),
                    Err(e)=>format!("Account changed. Failed to preserve unsaved editor changes. {e}")
                });
            }
        }
        self.selected = None;
        self.dir = Default::default();
        self.root = Default::default();
        self.items.clear();
        self.tree = Default::default();
        self.tabs.clear();
        self.request = self.request.wrapping_add(1);
        self.discard = None;
        self.error = None;
        self.loading = false;
        self.writing = false;
        self.operation = None;
        self.edit_after_open = None;
        note
    }
}

pub(super) fn resolve_project_file_path(
    cwd: &str,
    raw: &str,
    known_rel_paths: &[String],
) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((path, _)) = workspace::links::target(Path::new(cwd), trimmed)
        && path.exists()
    {
        return Some(path);
    }
    if !cwd.is_empty() {
        let root = Path::new(cwd);
        let needle = trimmed.replace('\\', "/");
        let needle_name = needle.rsplit('/').next().unwrap_or(&needle);
        for rel in known_rel_paths {
            let norm = rel.replace('\\', "/");
            if norm == needle
                || norm.ends_with(&format!("/{needle}"))
                || (norm.rsplit('/').next() == Some(needle_name) && !needle.contains('/'))
            {
                let candidate = root.join(rel);
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
        let direct = root.join(trimmed);
        if direct.exists() && direct.starts_with(root) {
            return Some(direct);
        }
    }
    workspace::links::target(Path::new(cwd), trimmed).map(|(p, _)| p)
}

fn open_external_referenced(root: &Path, path: &Path) -> anyhow::Result<Loaded> {
    document::open_referenced_text(root, path).map(Loaded::Text)
}

impl Desktop {
    pub(super) fn open_file_in_panel(&mut self, raw_path: &str, w: &mut Win, cx: &mut Cx) {
        let cwd = self.cwd();
        let known: Vec<String> = self
            .session
            .matches
            .files
            .iter()
            .map(|(rel, _)| rel.clone())
            .chain(self.review.visible_files().into_iter().map(|(p, _, _, _)| p))
            .collect();
        let project_path = resolve_project_file_path(&cwd, raw_path, &known);
        let reference = links::absolute_preview(raw_path);
        if let Some(path) = project_path {
            self.panel = Some(Panel::Files);
            self.open_location(Some(path), reference.and_then(|(_, loc)| loc), w, cx);
        } else if let Some((path, loc)) = reference {
            self.panel = Some(Panel::Files);
            self.open_file_location(Some(path), loc, true, w, cx);
        } else {
            self.session.banner = Some("The file is outside the current project.".into());
            cx.notify();
        }
    }
    pub(super) fn open_file_changes(&mut self, abs_path: &Path, w: &mut Win, cx: &mut Cx) {
        let root = PathBuf::from(self.cwd());
        let rel = abs_path
            .strip_prefix(&root)
            .ok()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|| abs_path.to_string_lossy().replace('\\', "/"));
        self.open_panel(Panel::Review, w, cx);
        if self.review.has_chat_file(&rel)
            && (!abs_path.starts_with(&root) || self.review.snapshot.error.is_some())
        {
            self.review.select(workspace::review::Scope::Chat);
        }
        self.review.jump(&rel);
        cx.notify();
    }
    pub(super) fn show_files(&mut self, w: &mut Win, cx: &mut Cx) {
        let root = PathBuf::from(self.cwd());
        if self.files.root != root || self.files.dir.as_os_str().is_empty() {
            self.open_files(None, w, cx)
        } else {
            self.files.error = None;
            if self.files.selected.is_none() {
                self.open_files(Some(self.files.dir.clone()), w, cx)
            }
        }
    }
    pub(super) fn refresh_files(&mut self, w: &mut Win, cx: &mut Cx) {
        let path = self
            .files
            .selected
            .clone()
            .unwrap_or_else(|| self.files.dir.clone());
        if let Some(tab) = self.files.current_mut() {
            if tab.saving || tab.dirty {
                tab.error = Some("Save or discard your edits before reloading.".into());
                return;
            }
            self.files.close(&path);
        }
        let external = path.is_absolute() && !path.starts_with(&self.files.root);
        self.open_file_location(Some(path), None, external, w, cx)
    }
    pub(super) fn open_files(&mut self, path: Option<PathBuf>, w: &mut Win, cx: &mut Cx) {
        self.open_location(path, None, w, cx)
    }
    pub(super) fn preview_attachment(&mut self, raw_path: &str, w: &mut Win, cx: &mut Cx) {
        let path = PathBuf::from(raw_path);
        if path.is_dir() {
            self.prefer_full_view(Panel::Files);
            self.panel = Some(Panel::Files);
            self.motion.drawer_open = false;
            self.open_location(Some(path), None, w, cx);
            return;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if ext == "pdf" {
            self.preview_local_file_in_browser(&path, w, cx);
            return;
        }
        if matches!(ext.as_str(), "docx" | "xlsx" | "pptx") {
            self.preview_office_file_in_browser(path, w, cx);
            return;
        }
        if matches!(ext.as_str(), "ppt" | "doc" | "xls" | "zip" | "7z" | "rar" | "tar" | "gz" | "exe" | "dll" | "mp4" | "mkv" | "mov" | "avi" | "webm" | "mp3" | "wav" | "ogg") {
            cx.reveal_path(&path);
            return;
        }
        self.prefer_full_view(Panel::Files);
        self.panel = Some(Panel::Files);
        self.motion.drawer_open = false;
        let root = PathBuf::from(self.cwd());
        if self.files.root != root {
            self.files.root = root.clone();
            self.files.dir = root.clone();
            self.files.items.clear();
            self.files.tree = Default::default();
        }
        if self.files.tabs.iter().any(|tab| tab.path == path) {
            self.files.selected = Some(path);
            self.reveal_file(w, cx);
            cx.notify();
            return;
        }
        self.files.error = None;
        self.files.loading = true;
        self.files.request = self.files.request.wrapping_add(1);
        let seq = self.files.request;
        let work = cx.background_executor().spawn(async move {
            let result = document::open(&root, &path)
                .map(|loaded| match loaded {
                    Loaded::Text(doc) => Some(doc),
                    _ => None,
                })
                .or_else(|_| document::open_attachment_text(&root, &path).map(Some));
            (root, path, result)
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let (root, path, result) = work.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                if t.files.request != seq {
                    return;
                }
                t.files.loading = false;
                match result {
                    Ok(Some(doc)) => t.add_document(root, path, Some(doc), w, cx),
                    Ok(None) => t.add_document(root, path, None, w, cx),
                    Err(e) => t.files.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn follow_chat_link(&mut self, href: &str, w: &mut Win, cx: &mut Cx) {
        if href.starts_with("codex://threads/") {
            self.follow_local(href, w, cx);
            return;
        }
        let root = PathBuf::from(self.cwd());
        let Some((path, loc)) =
            links::absolute_preview(href).or_else(|| links::relative_preview(&root, href))
        else {
            self.session.banner = Some("Could not open the local file for preview.".into());
            cx.notify();
            return;
        };
        self.files.request = self.files.request.wrapping_add(1);
        let request = self.files.request;
        let thread = self.session.active.clone();
        let work = cx.background_executor().spawn(async move {
            let result = (|| {
                if links::reveal_local_target(&path)? {
                    return Ok(None);
                }
                if picture::previewable(&path.to_string_lossy()) {
                    picture::Picture::read_local_preview(&path).map(|image| Some(Ok(image)))
                } else {
                    document::open_chat_text(&root, &path).map(|doc| Some(Err(doc)))
                }
            })();
            (root, path, result)
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let (root, path, result) = work.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                if t.session.active != thread || t.files.request != request || t.modal.is_some() {
                    return;
                }
                t.files.loading = false;
                match result {
                    Ok(None) => {}
                    Ok(Some(Ok(image))) => t.show_gallery(vec![image], 0, w, cx),
                    Ok(Some(Err(doc))) => {
                        t.prefer_full_view(Panel::Files);
                        t.panel = Some(Panel::Files);
                        t.motion.drawer_open = false;
                        if t.files.root != root {
                            t.files.root = root.clone();
                            t.files.dir = root.clone();
                            t.files.items.clear();
                            t.files.tree = Default::default();
                        }
                        if t.files
                            .tabs
                            .iter()
                            .any(|tab| tab.path == path && tab.root == root)
                        {
                            t.files.selected = Some(path);
                            t.reveal_file(w, cx);
                        } else {
                            t.add_document(root, path, Some(doc), w, cx);
                        }
                        if let Some(loc) = loc {
                            t.jump_line(loc, w, cx);
                        }
                    }
                    Err(_) => {
                        t.session.banner = Some("Could not open the local file for preview.".into())
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn follow_local(&mut self, href: &str, w: &mut Win, cx: &mut Cx) {
        if let Some(key) = href.strip_prefix("codex://threads/") {
            if self.session.threads.iter().any(|t| t.id == key)
                || self.session.chats.contains_key(key)
            {
                self.switch(key.into(), w, cx)
            } else {
                self.start.cancel();
                self.session.locate(key, false)
            }
        } else if let Some((path, loc)) = links::target(Path::new(&self.cwd()), href) {
            self.prefer_full_view(Panel::Files);
            self.panel = Some(Panel::Files);
            self.motion.drawer_open = false;
            self.open_location(Some(path), loc, w, cx)
        } else {
            self.session.banner =
                Some("This link does not point to a file in the current project.".into())
        }
        cx.notify()
    }
    pub(super) fn jump_line(&mut self, loc: Location, w: &mut Win, cx: &mut Cx) {
        if self.panel != Some(Panel::Files) || self.modal.is_some() {
            return;
        }
        if let Some(tab) = self.files.current_mut()
            && let Some(editor) = &tab.state
        {
            if tab.mode == Mode::Preview {
                tab.mode = Mode::Source
            }
            editor.update(cx, |e, c| {
                let range = loc.range(&e.value());
                e.set_selected_range(range, c);
                e.focus(w, c)
            });
            cx.notify()
        }
    }
    pub(super) fn open_location(
        &mut self,
        path: Option<PathBuf>,
        loc: Option<Location>,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        self.open_file_location(path, loc, false, w, cx)
    }
    fn open_file_location(
        &mut self,
        path: Option<PathBuf>,
        loc: Option<Location>,
        external: bool,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        let root = PathBuf::from(self.cwd());
        let path = path.unwrap_or_else(|| root.clone());
        let f = &mut self.files;
        if f.edit_after_open.as_ref() != Some(&path) {
            f.edit_after_open = None
        }
        f.error = None;
        f.request = f.request.wrapping_add(1);
        let seq = f.request;
        if f.root != root {
            f.root = root.clone();
            f.dir = root.clone();
            f.items.clear();
            f.tree = Default::default();
            f.tabs.retain(|t| t.saving || t.dirty || t.root == root)
        }
        if f.tabs.iter().any(|t| t.path == path && t.root == root) {
            f.selected = Some(path);
            f.loading = false;
            self.reveal_file(w, cx);
            if let Some(loc) = loc {
                self.jump_line(loc, w, cx)
            }
            cx.notify();
            return;
        }
        f.selected = None;
        f.loading = true;
        let work = cx.background_executor().spawn(async move {
            let result = if external {
                open_external_referenced(&root, &path)
            } else {
                document::open(&root, &path)
            };
            (root, path, result)
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let (root, path, result) = work.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                if t.files.request != seq || t.files.root != root || root != t.cwd() {
                    return;
                }
                t.files.loading = false;
                match result {
                    Ok(Loaded::Folder(items)) => {
                        t.files.set_directory(path, items);
                        t.file_filter.update(cx, |s, c| s.set_value("", w, c));
                        if t.panel == Some(Panel::Files) && t.modal.is_none() {
                            w.focus(&t.focus, cx)
                        }
                    }
                    Ok(Loaded::Text(doc)) => {
                        let edit = t.files.edit_after_open.take().as_ref() == Some(&path);
                        t.add_document(root, path, Some(doc), w, cx);
                        if let Some(loc) = loc {
                            t.jump_line(loc, w, cx)
                        }
                        if edit && t.panel == Some(Panel::Files) && t.modal.is_none() {
                            t.start_editing(w, cx)
                        }
                    }
                    Ok(Loaded::Image) => t.add_document(root, path, None, w, cx),
                    Err(e) => t.files.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify()
    }
    fn add_document(
        &mut self,
        root: PathBuf,
        path: PathBuf,
        doc: Option<Document>,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        let state = doc.as_ref().map(|doc| {
            let language = document::language(&path);
            let text = doc.text.to_string();
            let wrap = self.prefs().word_wrap;
            let editor = cx.new(|cx| {
                let mut editor = EditorState::new(w, cx)
                    .searchable(true)
                    .language(language)
                    .line_number(true)
                    .soft_wrap(wrap);
                editor.set_value(text, w, cx);
                editor
            });
            cx.subscribe(&editor, move |t, state, event: &InputEvent, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                if let Some(tab) = t
                    .files
                    .tabs
                    .iter_mut()
                    .find(|v| v.state.as_ref() == Some(&state))
                {
                    if let Some(doc) = &tab.doc {
                        tab.dirty = state.read(cx).value().as_str() != doc.text.as_ref();
                        if !tab.dirty {
                            tab.error = None
                        }
                    }
                    cx.notify()
                }
            })
            .detach();
            editor
        });
        let mode = if path.starts_with(&root) && workspace::preview::ready(&path) {
            self.prefs().markdown_view
        } else {
            Mode::Source
        };
        let f = &mut self.files;
        if f.tabs.len() >= 12
            && let Some(i) = f.tabs.iter().position(|t| !t.dirty && !t.saving)
        {
            f.tabs.remove(i);
        }
        f.selected = Some(path.clone());
        f.tabs.push(Tab {
            path,
            root,
            mode,
            preview_scroll: ScrollHandle::new(),
            doc,
            state,
            dirty: false,
            saving: false,
            editing: false,
            error: None,
        });
        self.reveal_file(w, cx)
    }
    fn reveal_file(&self, w: &mut Win, cx: &mut Cx) {
        let f = &self.files;
        if let Some(i) = f
            .tabs
            .iter()
            .filter(|t| t.root == f.root)
            .position(|t| Some(&t.path) == f.selected.as_ref())
        {
            let scroll = f.tab_scroll.clone();
            w.on_next_frame(move |w, _| {
                scroll.scroll_to_item(i);
                w.refresh()
            });
        }
        if self.panel == Some(Panel::Files) && self.modal.is_none() {
            if let Some(state) = f
                .current()
                .filter(|v| v.mode != Mode::Preview)
                .and_then(|v| v.state.as_ref())
            {
                state.update(cx, |s, c| s.focus(w, c))
            } else {
                w.focus(&self.focus, cx)
            }
        }
    }
    pub(super) fn cycle_file(&mut self, back: bool, w: &mut Win, cx: &mut Cx) {
        let f = &self.files;
        let tabs = f
            .tabs
            .iter()
            .filter(|t| t.root == f.root)
            .collect::<Vec<_>>();
        let n = tabs.len();
        if n == 0 {
            return;
        }
        let current = tabs
            .iter()
            .position(|t| Some(&t.path) == f.selected.as_ref());
        let index = current.map_or(if back { n - 1 } else { 0 }, |i| {
            (i + if back { n - 1 } else { 1 }) % n
        });
        self.open_files(Some(tabs[index].path.clone()), w, cx)
    }
    pub(super) fn save_source(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some(tab) = self.files.current_mut() else {
            return;
        };
        if !tab.dirty || tab.saving {
            return;
        }
        let (Some(state), Some(doc)) = (tab.state.clone(), tab.doc.clone()) else {
            return;
        };
        let text = state.read(cx).value().to_string();
        tab.saving = true;
        tab.error = None;
        let work = cx
            .background_executor()
            .spawn(async move { doc.save(&text) });
        cx.spawn_in(w, async move |weak, ctx| {
            let result = work.await;
            let _ = weak.update(ctx, |t, cx| {
                if let Some(tab) = t
                    .files
                    .tabs
                    .iter_mut()
                    .find(|v| v.state.as_ref() == Some(&state))
                {
                    tab.saving = false;
                    match result {
                        Ok(doc) => {
                            tab.dirty = state.read(cx).value().as_str() != doc.text.as_ref();
                            tab.doc = Some(doc);
                        }
                        Err(e) => tab.error = Some(format!("{} {e}", tr("Save failed."))),
                    }
                    cx.notify()
                }
            });
        })
        .detach();
        cx.notify()
    }
    pub(super) fn close_file(&mut self, path: Option<PathBuf>, w: &mut Win, cx: &mut Cx) {
        let Some(path) = path.or_else(|| self.files.selected.clone()) else {
            return;
        };
        if let Some(tab) = self
            .files
            .tabs
            .iter()
            .find(|tab| tab.path == path && tab.root == self.files.root)
        {
            if tab.saving {
                return;
            }
            if tab.dirty {
                self.files.discard = Some(path);
                self.show_modal(Modal::DiscardFile, w, cx);
                return;
            }
        }
        self.files.close(&path);
        if self.files.selected.is_none() && self.files.items.is_empty() {
            self.open_files(Some(self.files.dir.clone()), w, cx)
        }
        self.focus_editor(w, cx);
        cx.notify()
    }
    pub(super) fn set_wrap(&mut self, w: &mut Win, cx: &mut Cx) {
        let on = !self.prefs().word_wrap;
        self.session.prefs.word_wrap = on;
        self.session.save();
        for tab in &self.files.tabs {
            if let Some(state) = &tab.state {
                state.update(cx, |s, c| s.set_soft_wrap(on, w, c))
            }
        }
    }
    pub(super) fn start_editing(&mut self, w: &mut Win, cx: &mut Cx) {
        if let Some(tab) = self.files.current_mut()
            && let (Some(state), Some(doc)) = (&tab.state, &tab.doc)
        {
            if doc.read_only || tab.saving {
                return;
            }
            if tab.mode == Mode::Preview {
                tab.mode = Mode::Source
            }
            tab.editing = true;
            state.update(cx, |s, c| s.focus(w, c));
            cx.notify()
        }
    }
    pub(super) fn files_view(&self, width: f32, cx: &mut Cx) -> Div {
        let c = self.colors();
        let f = &self.files;
        let mut pane = col().flex_1().w_full();
        let root = &f.root;
        let mut tabs = row()
            .id("doc-tabs")
            .track_scroll(&f.tab_scroll)
            .on_scroll(cx.listener(|t, e: &ScrollEvent, _, cx| {
                let d = e.delta.pixel_delta(px(23.));
                let handle = &t.files.tab_scroll;
                if d.x == px(0.) && handle.max_offset().x > px(0.) {
                    handle.set_offset(point(
                        (handle.offset().x + d.y).clamp(-handle.max_offset().x, px(0.)),
                        px(0.),
                    ));
                    cx.stop_propagation();
                    cx.notify()
                }
            }))
            .w_full()
            .overflow_x_scroll()
            .gap(px(3.))
            .px(px(7.))
            .py(px(4.))
            .flex_shrink_0();
        let mut n = 0;
        for (i, tab) in f.tabs.iter().enumerate().filter(|(_, t)| &t.root == root) {
            let active = f.selected.as_ref() == Some(&tab.path);
            let path = tab.path.clone();
            let target = path.clone();
            let middle = path.clone();
            let detail = path.to_string_lossy().to_string();
            tabs = tabs.child(
                tile(("doc-tab", i), cx, move |t, w, cx| {
                    t.open_files(Some(path.clone()), w, cx)
                })
                .h(px(29.))
                .flex_shrink_0()
                .max_w(px(191.))
                .rounded(px(8.))
                .gap(px(6.))
                .pl(px(9.))
                .pr(px(4.))
                .when(active, |s| s.bg(rgb(c.raised)))
                .hover(move |s| s.bg(rgb(c.hover)))
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |t, _, w, cx| {
                        t.close_file(Some(middle.clone()), w, cx);
                        cx.stop_propagation()
                    }),
                )
                .tooltip_show_delay(std::time::Duration::from_millis(200))
                .tooltip(move |w, cx| fast_tooltip(detail.clone(), Some(340.), c, c.bg == 0xffffff, w, cx))
                .child(icon(
                    if tab.doc.is_some() {
                        "file-code"
                    } else {
                        "image"
                    },
                    13.,
                    c.muted,
                ))
                .child(label(file_name(&tab.path.to_string_lossy())).text_size(px(12.7)))
                .child(
                    tile(("file-close", i), cx, move |t, w, cx| {
                        t.close_file(Some(target.clone()), w, cx)
                    })
                    .size(px(19.))
                    .justify_center()
                    .rounded_md()
                    .hover(move |s| s.bg(rgb(c.badge)))
                    .child(icon(
                        if tab.dirty { "circle" } else { "x" },
                        if tab.dirty { 9. } else { 12. },
                        if tab.dirty { c.good } else { c.muted },
                    )),
                ),
            );
            n += 1;
        }
        if n > 0 {
            pane = pane.child(tabs).child(line(c))
        }
        let title = f.selected.as_deref().unwrap_or(&f.dir);
        let mut bar = row()
            .w_full()
            .h(px(40.))
            .flex_shrink_0()
            .px(px(9.))
            .gap(px(5.))
            .child(button(
                "file-up",
                "arrow-left",
                "Go up",
                c,
                cx,
                |t, w, cx| {
                    let next = if let Some(path) = &t.files.selected {
                        path.parent().filter(|p| p.starts_with(&t.files.root))
                    } else if t.files.dir != t.files.root {
                        t.files.dir.parent()
                    } else {
                        None
                    };
                    t.open_files(next.map(Path::to_path_buf), w, cx)
                },
            ))
            .child(
                label(
                    title
                        .strip_prefix(root)
                        .ok()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or(title)
                        .to_string_lossy()
                        .to_string(),
                )
                .flex_1()
                .text_size(px(13.))
                .text_color(rgb(c.subtle)),
            );
        if let Some(tab) = f.current() {
            let p = tab.path.clone();
            let p_changes = p.clone();
            let p_open = p.clone();
            bar = bar.when(p.starts_with(&f.root), |bar| {
                bar.child(button(
                    "file-attach",
                    "paperclip",
                    "Attach to chat",
                    c,
                    cx,
                    move |t, w, cx| {
                        t.attach(std::slice::from_ref(&p));
                        if t.last_bounds.0 < 700. {
                            t.close_panel(w, cx)
                        } else {
                            t.focus_editor(w, cx)
                        }
                    },
                ))
            });
            if let (Some(state), Some(doc)) = (&tab.state, &tab.doc) {
                let copy = state.clone();
                let markdown =
                    tab.path.starts_with(&f.root) && workspace::preview::ready(&tab.path);
                if markdown {
                    let mode = tab.mode;
                    bar = bar.child(
                        tile("choose-file-view", cx, |t, _, _| t.popup(Menu::FileMode))
                            .h(px(28.))
                            .flex_shrink_0()
                            .gap(px(5.))
                            .px(px(7.))
                            .rounded(px(7.))
                            .hover(move |s| s.bg(rgb(c.hover)))
                            .text_color(rgb(c.subtle))
                            .text_size(px(12.8))
                            .when(width > 420., |s| s.child(mode.label()))
                            .when(width <= 420., |s| {
                                s.child(icon(
                                    match mode {
                                        Mode::Preview => "eye",
                                        Mode::Source => "code",
                                        Mode::Split => "columns-2",
                                    },
                                    15.,
                                    c.subtle,
                                ))
                            })
                            .child(icon("chevron-down", 12., c.muted))
                            .tooltip_show_delay(Duration::from_millis(200))
                            .tooltip(move |w, cx| {
                                fast_tooltip(
                                    tr("Choose file view"),
                                    None,
                                    c,
                                    c.bg == 0xffffff,
                                    w,
                                    cx,
                                )
                            }),
                    )
                }
                let ext_lower = p_open
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if matches!(
                    ext_lower.as_str(),
                    "pdf" | "html" | "htm" | "svg" | "docx" | "xlsx" | "pptx"
                ) {
                    let preview_path = p_open.clone();
                    let is_office = matches!(ext_lower.as_str(), "docx" | "xlsx" | "pptx");
                    bar = bar.child(
                        tile("file-preview-web", cx, move |t, w, cx| {
                            if is_office {
                                t.preview_office_file_in_browser(preview_path.clone(), w, cx)
                            } else {
                                t.preview_local_file_in_browser(&preview_path, w, cx)
                            }
                        })
                        .h(px(27.))
                        .flex_shrink_0()
                        .rounded(px(7.))
                        .px(px(8.))
                        .gap(px(5.))
                        .hover(move |s| s.bg(rgb(c.hover)))
                        .text_size(px(12.2))
                        .text_color(rgb(c.subtle))
                        .child(icon("globe", 13.5, c.subtle))
                        .child(label(tr("Превью")))
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
                        .tooltip(move |w, cx| fast_tooltip(tr("Превью в WebView2"), None, c, c.bg == 0xffffff, w, cx)),
                    );
                } else if ext_lower == "tex" {
                    let tex_path = p_open.clone();
                    bar = bar.child(
                        tile("file-compile-latex", cx, move |t, w, cx| {
                            t.compile_latex_file(tex_path.clone(), w, cx)
                        })
                        .h(px(27.))
                        .flex_shrink_0()
                        .rounded(px(7.))
                        .px(px(8.))
                        .gap(px(5.))
                        .hover(move |s| s.bg(rgb(c.hover)))
                        .text_size(px(12.2))
                        .text_color(rgb(c.subtle))
                        .child(icon("play", 13.5, c.subtle))
                        .child(label("LaTeX → PDF"))
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
                        .tooltip(move |w, cx| fast_tooltip(tr("Собрать через tectonic / pdflatex"), None, c, c.bg == 0xffffff, w, cx)),
                    );
                }
                bar = bar
                    .child(
                        tile("file-show-changes", cx, {
                            let target = p_changes.clone();
                            move |t, w, cx| t.open_file_changes(&target, w, cx)
                        })
                        .h(px(27.))
                        .flex_shrink_0()
                        .rounded(px(7.))
                        .px(px(if width > 420. { 8. } else { 5. }))
                        .gap(px(5.))
                        .hover(move |s| s.bg(rgb(c.hover)))
                        .text_size(px(12.2))
                        .text_color(rgb(c.subtle))
                        .child(icon("git-branch", 13.5, c.subtle))
                        .when(width > 420., |s| s.child(label(tr("Показать изменения"))))
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
                        .tooltip(move |w, cx| fast_tooltip(tr("Показать изменения"), None, c, c.bg == 0xffffff, w, cx)),
                    )
                    .child(
                        tile("file-open-system", cx, {
                            let target = p_open.clone();
                            move |_, _, cx| cx.open_with_system(&target)
                        })
                        .h(px(27.))
                        .flex_shrink_0()
                        .rounded(px(7.))
                        .px(px(if width > 470. { 8. } else { 5. }))
                        .gap(px(5.))
                        .hover(move |s| s.bg(rgb(c.hover)))
                        .text_size(px(12.2))
                        .text_color(rgb(c.subtle))
                        .child(icon("arrow-up-right", 13.5, c.subtle))
                        .when(width > 470., |s| s.child(label(tr("Открыть"))))
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
                        .tooltip(move |w, cx| fast_tooltip(tr("Открыть"), None, c, c.bg == 0xffffff, w, cx)),
                    )
                    .child(button(
                        "file-copy",
                        "copy",
                        if markdown {
                            "Copy Markdown"
                        } else {
                            "Copy text"
                        },
                        c,
                        cx,
                        move |_, _, cx| clipboard(copy.read(cx).value().to_string(), cx),
                    ))
                    .when(tab.mode != Mode::Preview, |s| {
                        s.child(
                            button("word-wrap", "text-wrap", "Word wrap", c, cx, Self::set_wrap)
                                .when(self.prefs().word_wrap, |s| s.bg(rgb(c.raised))),
                        )
                    });
                if !doc.read_only {
                    bar = if tab.editing && (tab.mode != Mode::Preview || tab.dirty) {
                        bar.child(
                            button(
                                "file-save",
                                "save",
                                "Save file  Ctrl+S",
                                c,
                                cx,
                                Self::save_source,
                            )
                            .opacity(if tab.dirty { 1. } else { 0.45 }),
                        )
                    } else {
                        bar.child(button(
                            "file-edit",
                            "pencil",
                            "Edit file",
                            c,
                            cx,
                            Self::start_editing,
                        ))
                    };
                }
                pane = pane.child(bar).child(line(c));
                if let Some(message) = &tab.error {
                    pane = pane.child(
                        div()
                            .px(px(12.))
                            .py(px(8.))
                            .text_size(px(12.5))
                            .text_color(rgb(c.bad))
                            .child(tr(message).to_owned()),
                    )
                }
                let status = if tab.saving {
                    "Saving…"
                } else if tab.dirty {
                    "Unsaved changes"
                } else if doc.read_only {
                    "Read only"
                } else if tab.mode == Mode::Preview {
                    "Preview"
                } else if tab.editing {
                    "Saved"
                } else {
                    "Preview"
                };
                let editor = Editor::new(state)
                    .aria_label(tr("Project file"))
                    .appearance(false)
                    .bordered(false)
                    .readonly(!tab.editing || doc.read_only)
                    .h(relative(1.))
                    .font_family(self.prefs().fonts.mono())
                    .text_size(px(13.25 * self.prefs().zoom * self.prefs().fonts.scale()));
                let pos = state.read(cx).cursor_position();
                return pane
                    .child(self.file_body(tab, state, editor, c, cx))
                    .child(line(c))
                    .child(
                        row()
                            .flex_shrink_0()
                            .h(px(29.))
                            .px(px(12.))
                            .gap(px(12.))
                            .text_size(px(12.))
                            .text_color(rgb(c.muted))
                            .child(tr(status))
                            .child(space())
                            .child(
                                tile("line-number", cx, |t, w, cx| {
                                    t.show_modal(Modal::GoLine, w, cx)
                                })
                                .rounded_md()
                                .px(px(4.))
                                .hover(move |s| s.bg(rgb(c.raised)))
                                .child(format!("{} {}, {} {}", tr("Ln"), pos.line + 1, tr("Col"), pos.character + 1))
                                .tooltip_show_delay(std::time::Duration::from_millis(200))
                                .tooltip(move |w, cx| fast_tooltip(tr("Go to line  Ctrl+L"), None, c, c.bg == 0xffffff, w, cx)),
                            )
                            .child(if doc.crlf { "CRLF" } else { "LF" })
                            .child("UTF-8")
                            .child(document::language(&tab.path)),
                    );
            }
            let photo = picture::Picture::Local(tab.path.to_string_lossy().to_string());
            return pane.child(bar).child(line(c)).child(
                div()
                    .id("file-image")
                    .cursor_pointer()
                    .flex_1()
                    .min_h_0()
                    .p(px(18.))
                    .on_click(
                        cx.listener(move |t, _, w, cx| {
                            t.show_gallery(vec![photo.clone()], 0, w, cx)
                        }),
                    )
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(tr("View image"), None, c, c.bg == 0xffffff, w, cx))
                    .child(
                        img(tab.path.clone())
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    ),
            );
        }
        bar = bar
            .child(button(
                "new-file",
                "file-plus",
                "New file",
                c,
                cx,
                |t, w, cx| t.prepare_file(Modal::NewFile, None, w, cx),
            ))
            .child(button(
                "new-folder",
                "folder-plus",
                "New folder",
                c,
                cx,
                |t, w, cx| t.prepare_file(Modal::NewFolder, None, w, cx),
            ));
        pane = pane.child(bar).child(line(c));
        pane.child(self.file_tree(c, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::resolve_project_file_path;
    use std::{fs, path::Path};

    #[test]
    fn open_external_referenced() {
        let dir = std::env::temp_dir().join(format!("files-reference-{}", uuid::Uuid::new_v4()));
        let root = dir.join("chat-cwd");
        fs::create_dir_all(&root).unwrap();
        let target = dir.join("outside.rs");
        fs::write(&target, "fn outside() {}").unwrap();

        let super::Loaded::Text(doc) = super::open_external_referenced(&root, &target).unwrap()
        else {
            panic!("expected text preview");
        };
        assert_eq!(doc.text.as_ref(), "fn outside() {}");
        assert!(doc.read_only);
        assert!(super::open_external_referenced(&root, &dir.join("missing.rs")).is_err());
        assert!(super::open_external_referenced(&root, &dir).is_err());
        fs::write(&target, b"binary\0data").unwrap();
        assert!(super::open_external_referenced(&root, &target).is_err());
        fs::write(&target, vec![b'x'; 1_048_577]).unwrap();
        let super::Loaded::Text(doc) = super::open_external_referenced(&root, &target).unwrap()
        else {
            panic!("expected bounded text preview");
        };
        assert!(doc.text.ends_with("Preview limited to 1 MB"));

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn resolves_relative_and_bare_project_file_paths() {
        let dir = Path::new(r"D:\CodexRust\work")
            .join(format!("files-resolve-test-{}", uuid::Uuid::new_v4()));
        let nested = dir.join("app").join("src");
        fs::create_dir_all(&nested).unwrap();
        let target = nested.join("i18n.rs");
        fs::write(&target, "// test").unwrap();

        let cwd = dir.to_string_lossy().to_string();
        let known = vec!["app/src/i18n.rs".to_owned()];

        let by_rel = resolve_project_file_path(&cwd, "app/src/i18n.rs", &known);
        assert_eq!(by_rel.as_deref(), Some(target.as_path()));

        let by_bare = resolve_project_file_path(&cwd, "i18n.rs", &known);
        assert_eq!(by_bare.as_deref(), Some(target.as_path()));

        let outside = resolve_project_file_path(&cwd, r"C:\Windows\System32\cmd.exe", &known);
        assert!(outside.is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
