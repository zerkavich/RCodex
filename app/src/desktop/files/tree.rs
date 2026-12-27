use super::*;
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use workspace::tree::Matches;

#[derive(Clone)]
struct Row {
    entry: Entry,
    depth: usize,
}
#[derive(Default)]
pub(super) struct Tree {
    expanded: HashSet<PathBuf>,
    loaded: HashMap<PathBuf, Vec<Entry>>,
    opening: HashSet<PathBuf>,
    visible: Vec<Row>,
    matches: Matches,
    query: String,
    cursor: Option<usize>,
    searching: bool,
    canceled: Arc<AtomicBool>,
    scroll: UniformListScrollHandle,
}
impl Drop for Tree {
    fn drop(&mut self) {
        self.canceled.store(true, Ordering::Relaxed)
    }
}

impl Tree {
    fn flatten(&mut self, base: &[Entry]) {
        fn visit(
            out: &mut Vec<Row>,
            nodes: &[Entry],
            depth: usize,
            open: &HashSet<PathBuf>,
            cache: &HashMap<PathBuf, Vec<Entry>>,
        ) {
            for entry in nodes {
                if out.len() >= 20000 {
                    break;
                }
                out.push(Row {
                    entry: entry.clone(),
                    depth,
                });
                if depth < 32
                    && entry.dir
                    && open.contains(&entry.path)
                    && let Some(children) = cache.get(&entry.path)
                {
                    visit(out, children, depth + 1, open, cache)
                }
            }
        }
        self.visible.clear();
        visit(&mut self.visible, base, 0, &self.expanded, &self.loaded);
        if self.cursor.is_some_and(|i| i >= self.len()) {
            self.cursor = None
        }
    }
    fn len(&self) -> usize {
        if self.query.is_empty() {
            self.visible.len()
        } else {
            self.matches.entries.len()
        }
    }
    fn at(&self, i: usize) -> Option<(&Entry, usize)> {
        if self.query.is_empty() {
            self.visible.get(i).map(|v| (&v.entry, v.depth))
        } else {
            self.matches.entries.get(i).map(|v| (v, 0))
        }
    }
    pub(super) fn folder(&self, path: &Path) -> bool {
        self.visible
            .iter()
            .any(|r| r.entry.dir && r.entry.path == path)
            || self.matches.entries.iter().any(|e| e.dir && e.path == path)
    }
    fn select(&mut self, i: usize) {
        if i >= self.len() {
            return;
        }
        self.cursor = Some(i);
        self.scroll.scroll_to_item(i, gpui::ScrollStrategy::Top)
    }
}
impl FilePane {
    #[cfg(debug_assertions)]
    pub(in crate::desktop) fn row_names(&self) -> Vec<&str> {
        (0..self.tree.len())
            .filter_map(|i| self.tree.at(i).map(|(e, _)| e.name.as_str()))
            .collect()
    }
    pub(in crate::desktop) fn directory_visible(&self) -> bool {
        !self.loading && self.selected.is_none() && !self.dir.as_os_str().is_empty()
    }
    pub(super) fn set_directory(&mut self, path: PathBuf, items: Vec<Entry>) {
        self.dir = path;
        self.items = items;
        self.tree = Default::default();
        self.tree.flatten(&self.items)
    }
}
impl Desktop {
    pub(in crate::desktop) fn filter_files(&mut self, text: &str, w: &mut Win, cx: &mut Cx) {
        let files = &mut self.files;
        let tree = &mut files.tree;
        let query = text.trim().to_owned();
        if tree.query == query {
            return;
        }
        tree.canceled.store(true, Ordering::Relaxed);
        tree.canceled = Arc::new(AtomicBool::new(false));
        tree.matches = Default::default();
        tree.searching = !query.is_empty();
        tree.query = query.clone();
        tree.cursor = None;
        tree.scroll = UniformListScrollHandle::new();
        files.error = None;
        if query.is_empty() {
            cx.notify();
            return;
        }
        let cancel = tree.canceled.clone();
        let root = files.root.clone();
        let dir = files.dir.clone();
        let search = cx.background_executor().clone();
        let task = search.clone().spawn(async move {
            search.timer(Duration::from_millis(120)).await;
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let result = workspace::tree::search(&root, &dir, &query, &cancel);
            Some((cancel, result))
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let Some((flag, result)) = task.await else {
                return;
            };
            let _ = weak.update(ctx, |t, cx| {
                let tree = &mut t.files.tree;
                if !Arc::ptr_eq(&tree.canceled, &flag) || flag.load(Ordering::Relaxed) {
                    return;
                }
                tree.searching = false;
                match result {
                    Ok(found) => {
                        tree.matches = found;
                        tree.cursor = (!tree.matches.entries.is_empty()).then_some(0)
                    }
                    Err(e) => t.files.error = Some(e.to_string()),
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
    fn toggle_folder(&mut self, path: PathBuf, w: &mut Win, cx: &mut Cx) {
        let files = &mut self.files;
        if files.tree.expanded.remove(&path) {
            files.tree.flatten(&files.items);
            cx.notify();
            return;
        }
        files.tree.expanded.insert(path.clone());
        if files.tree.loaded.contains_key(&path) {
            files.tree.flatten(&files.items);
            cx.notify();
            return;
        }
        if !files.tree.opening.insert(path.clone()) {
            return;
        }
        let root = files.root.clone();
        let dir = files.dir.clone();
        let pending = files.tree.canceled.clone();
        let task = cx.background_executor().spawn(async move {
            let result = workspace::browse(&root, &path);
            (dir, path, result)
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let (dir, path, result) = task.await;
            let _ = weak.update(ctx, |t, cx| {
                let files = &mut t.files;
                if files.dir != dir || !files.tree.opening.remove(&path) {
                    return;
                }
                if !Arc::ptr_eq(&pending, &files.tree.canceled) && !files.tree.query.is_empty() {
                    files.tree.expanded.remove(&path);
                    return;
                }
                match result {
                    Ok(entries) => {
                        files.tree.loaded.insert(path, entries);
                        files.tree.flatten(&files.items)
                    }
                    Err(e) => {
                        files.tree.expanded.remove(&path);
                        files.error = Some(e.to_string())
                    }
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
    fn visit_entry(&mut self, index: usize, w: &mut Win, cx: &mut Cx) {
        let Some((entry, depth)) = self.files.tree.at(index) else {
            return;
        };
        let file = entry.path.clone();
        let inline = entry.dir && self.files.tree.query.is_empty() && depth < 32;
        self.files.tree.cursor = Some(index);
        w.focus(&self.focus, cx);
        if inline {
            self.toggle_folder(file, w, cx)
        } else {
            self.open_files(Some(file), w, cx)
        }
    }
    pub(in crate::desktop) fn tree_key(&mut self, k: &Keystroke, w: &mut Win, cx: &mut Cx) -> bool {
        if self.panel != Some(Panel::Files)
            || !self.files.directory_visible()
            || k.modifiers.alt
            || k.modifiers.shift
        {
            return false;
        }
        let in_filter = self.file_filter.focus_handle(cx).is_focused(w);
        if k.modifiers.control {
            if k.key != "f" || self.editor.focus_handle(cx).is_focused(w) {
                return false;
            }
            self.file_filter.update(cx, |s, c| {
                s.focus(w, c);
                s.select_all(w, c)
            });
            return true;
        }
        if !in_filter && !self.focus.is_focused(w) {
            return false;
        }
        let tree = &mut self.files.tree;
        let n = tree.len();
        let cursor = tree.cursor;
        match k.key.as_str() {
            "escape" if in_filter || !tree.query.is_empty() => {
                self.file_filter.update(cx, |s, c| s.set_value("", w, c));
                w.focus(&self.focus, cx);
            }
            "up" if n > 0 => tree.select(cursor.and_then(|i| i.checked_sub(1)).unwrap_or(n - 1)),
            "down" if n > 0 => tree.select(cursor.map_or(0, |i| (i + 1) % n)),
            "enter" if cursor.is_some() => self.visit_entry(cursor.unwrap(), w, cx),
            "left" | "right" if !in_filter && tree.query.is_empty() => {
                let Some(i) = cursor else { return false };
                let Some((entry, depth)) = tree.at(i) else {
                    return false;
                };
                let right = k.key == "right";
                let expanded = tree.expanded.contains(&entry.path);
                if entry.dir && right != expanded {
                    self.visit_entry(i, w, cx)
                } else if right && expanded && tree.at(i + 1).is_some_and(|(_, d)| d > depth) {
                    tree.select(i + 1)
                } else if !right
                    && let Some(parent) = (0..i)
                        .rev()
                        .find(|j| tree.at(*j).is_some_and(|(_, d)| d < depth))
                {
                    tree.select(parent)
                }
            }
            _ => return false,
        }
        true
    }

    fn tree_entry(&self, i: usize, c: Colors, cx: &mut Cx) -> Div {
        let tree = &self.files.tree;
        let Some((entry, depth)) = tree.at(i) else {
            return div().h(px(30.));
        };
        let path = entry.path.clone();
        let more = path.to_string_lossy().into_owned();
        let hovering = SharedString::from(format!("entry-{i}"));
        let inline = entry.dir && tree.query.is_empty();
        let open = tree.expanded.contains(&path);
        let loading = tree.opening.contains(&path);
        let color = if entry.dir { c.subtle } else { c.muted };
        let dirty = self
            .files
            .tabs
            .iter()
            .any(|tab| tab.path == path && tab.dirty);
        let title = entry.name.clone();
        let details = if !tree.query.is_empty() {
            entry
                .path
                .parent()
                .and_then(|p| p.strip_prefix(&self.files.dir).ok())
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            String::new()
        };
        let tip = more.clone();
        let view = tile(("entry", i), cx, move |t, w, cx| t.visit_entry(i, w, cx))
            .group(hovering.clone())
            .h(px(30.))
            .w_full()
            .rounded(px(8.))
            .pl(px(7. + (depth as f32 * 15.).min(138.)))
            .pr(px(6.))
            .gap(px(8.))
            .when(tree.cursor == Some(i), |s| s.bg(rgb(c.selected)))
            .when(tree.cursor != Some(i), |s| {
                s.hover(move |s| s.bg(rgb(c.raised)))
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |t, e: &MouseDownEvent, _, cx| {
                    t.click_xy = (e.position.x.into(), e.position.y.into());
                    t.target = more.clone();
                    t.popup(Menu::FileEntry);
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
            .child(
                row()
                    .w(px(11.))
                    .flex_shrink_0()
                    .justify_center()
                    .when(inline, |s| {
                        s.child(icon(
                            if open {
                                "chevron-down"
                            } else {
                                "chevron-right"
                            },
                            12.,
                            c.muted,
                        ))
                    }),
            )
            .child(icon(
                if entry.dir {
                    if open { "folder-open" } else { "folder" }
                } else {
                    match document::language(&path).as_str() {
                        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => "image",
                        "rust" | "typescript" | "javascript" | "html" | "css" | "python"
                        | "json" | "toml" => "file-code",
                        _ => "file-text",
                    }
                },
                15.,
                color,
            ))
            .child(
                label(title)
                    .text_size(px(13.5))
                    .text_color(rgb(c.subtle))
                    .flex_initial(),
            )
            .when(!details.is_empty(), |s| {
                s.child(
                    label(details)
                        .text_size(px(12.))
                        .text_color(rgb(c.dim))
                        .flex_1(),
                )
            })
            .when(loading, |s| s.child(self.spinner(230000 + i, c.muted)))
            .when(
                open && tree.loaded.get(&path).is_some_and(Vec::is_empty),
                |s| s.child(label(tr("Empty")).text_size(px(11.5)).text_color(rgb(c.dim))),
            )
            .when(dirty, |s| {
                s.child(div().rounded_full().size(px(6.)).bg(rgb(c.good)))
            })
            .child(space())
            .child(
                tile(("attach-file", i), cx, move |t, w, cx| {
                    t.attach(std::slice::from_ref(&path));
                    t.return_from_web(w, cx)
                })
                .size(px(23.))
                .justify_center()
                .rounded_md()
                .opacity(0.)
                .group_hover(hovering, |s| s.opacity(1.))
                .hover(move |s| s.bg(rgb(c.badge)))
                .child(icon("plus", 14., c.muted))
                .tooltip_show_delay(Duration::from_millis(200))
                .tooltip(move |w, cx| {
                    fast_tooltip(tr("Attach to chat"), None, c, c.bg == 0xffffff, w, cx)
                }),
            )
            .tooltip_show_delay(std::time::Duration::from_millis(200))
            .tooltip(move |w, cx| fast_tooltip(tip.clone(), Some(340.), c, c.bg == 0xffffff, w, cx));
        div().h(px(30.)).px(px(7.)).child(view)
    }
    pub(super) fn file_tree(&self, c: Colors, cx: &mut Cx) -> Div {
        let files = &self.files;
        let tree = &files.tree;
        let mut out = col().flex_1().min_h_0().w_full().pb(px(10.));
        if files.loading {
            return out.child(label(tr("Opening…")).m(px(16.)).text_color(rgb(c.muted)));
        }
        out = out.child(
            row()
                .mx(px(10.))
                .my(px(9.))
                .h(px(33.))
                .flex_shrink_0()
                .px(px(9.))
                .gap(px(7.))
                .rounded(px(9.))
                .bg(rgb(c.raised))
                .child(icon("search", 14., c.muted))
                .child(
                    div().min_w_0().flex_1().child(
                        Input::new(&self.file_filter)
                            .appearance(false)
                            .bordered(false)
                            .aria_label(tr("Filter files"))
                            .text_size(px(13.)),
                    ),
                )
                .when(!tree.query.is_empty(), |s| {
                    s.child(
                        button(
                            "clear-files",
                            "x",
                            "Clear file filter",
                            c,
                            cx,
                            |t, w, cx| {
                                t.file_filter.update(cx, |s, c| {
                                    s.set_value("", w, c);
                                    s.focus(w, c)
                                })
                            },
                        )
                        .size(px(21.)),
                    )
                }),
        );
        if let Some(err) = &files.error {
            out = out.child(
                div()
                    .px(px(16.))
                    .pb(px(10.))
                    .flex_shrink_0()
                    .text_size(px(13.))
                    .text_color(rgb(c.bad))
                    .child(err.clone()),
            )
        }
        if tree.len() == 0 && files.error.is_none() {
            return out.child(
                label(if tree.searching {
                    "Searching files…"
                } else if !tree.query.is_empty() {
                    "No matching files"
                } else {
                    "This folder is empty"
                })
                .m(px(16.))
                .text_size(px(13.))
                .text_color(rgb(c.muted)),
            );
        }
        if tree.matches.limited || tree.len() >= 20000 {
            out = out.child(
                label(tr("Showing a partial list. Narrow your search."))
                    .px(px(16.))
                    .py(px(5.))
                    .text_color(rgb(c.muted))
                    .text_size(px(12.)),
            )
        }
        let viewport = uniform_list(
            "file-browser",
            tree.len(),
            cx.processor(move |t, range: std::ops::Range<usize>, _, cx| {
                range.map(|i| t.tree_entry(i, c, cx)).collect::<Vec<_>>()
            }),
        )
        .track_scroll(&tree.scroll)
        .w_full()
        .flex_1()
        .min_h_0();
        out.child(viewport)
    }
}
