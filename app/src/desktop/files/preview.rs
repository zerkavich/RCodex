//! The preview always reads the open editor buffer. Switching views never
//! writes to disk or replaces either the editor or its undo history.
use super::*;
use std::sync::Arc;
use workspace::preview::{self as view, Mode};

#[derive(Clone)]
enum ProjectImage {}
impl gpui::Asset for ProjectImage {
    type Source = (PathBuf, PathBuf, u64);
    type Output = Result<Arc<RenderImage>, ImageCacheError>;
    fn load(
        (root, path, _): Self::Source,
        cx: &mut App,
    ) -> impl std::future::Future<Output = Self::Output> + Send + 'static {
        let renderer = cx.svg_renderer();
        async move {
            if !matches!(document::open(&root, &path)?, Loaded::Image) {
                return Err(ImageCacheError::Asset("This is not an image.".into()));
            }
            picture::Picture::Local(path.to_string_lossy().into_owned())
                .read()?
                .to_image_data(renderer)
                .map_err(Into::into)
        }
    }
}
fn embedded(root: &Path, file: &Path, href: &str, nonce: u64) -> ImageSource {
    // No image request leaves the machine. Display only local project files
    // that pass the same size, format and canonical path checks as open files.
    if let Some((path, _)) = view::from_file(root, file, href)
        && picture::previewable(&path.to_string_lossy())
    {
        let source = (root.to_owned(), path, nonce);
        return ImageSource::from(move |w: &mut Win, cx: &mut App| {
            w.use_asset::<ProjectImage>(&source, cx)
        });
    }
    ImageSource::from("icons/image-off.svg")
}
impl FilePane {
    pub(in crate::desktop) fn mode(&self) -> Option<Mode> {
        self.current()
            .filter(|tab| {
                tab.doc.is_some() && tab.path.starts_with(&tab.root) && view::ready(&tab.path)
            })
            .map(|tab| tab.mode)
    }
    pub(in crate::desktop) fn unsaved_preview(&self) -> bool {
        self.current()
            .is_some_and(|t| t.dirty && t.mode != Mode::Source)
    }
}
impl Desktop {
    pub(in crate::desktop) fn set_file_mode(&mut self, mode: Mode, w: &mut Win, cx: &mut Cx) {
        if self.files.mode().is_none() {
            return;
        }
        if let Some(tab) = self.files.current_mut() {
            tab.mode = mode;
            if mode == Mode::Preview {
                w.focus(&self.focus, cx)
            } else if let Some(state) = &tab.state {
                state.update(cx, |s, c| s.focus(w, c))
            }
        }
        self.session.prefs.markdown_view = mode;
        self.session.save();
        cx.notify()
    }
    pub(in crate::desktop) fn search_source(&mut self, w: &mut Win, cx: &mut Cx) {
        if let Some(tab) = self.files.current_mut()
            && let Some(state) = &tab.state
        {
            if tab.mode == Mode::Preview {
                tab.mode = Mode::Source
            }
            state.update(cx, |s, c| {
                s.focus(w, c);
                s.open_search(false, c)
            });
            cx.notify()
        }
    }
    pub(in crate::desktop) fn follow_document_link(
        &mut self,
        file: PathBuf,
        href: &str,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        if self.modal.is_some()
            || self.panel != Some(Panel::Files)
            || self.files.selected.as_ref() != Some(&file)
        {
            return;
        }
        let source = || {
            self.files
                .current()?
                .state
                .as_ref()
                .map(|s| s.read(cx).value())
        };
        let Some((path, loc)) = view::from_file(&self.files.root, &file, href)
            .or_else(|| view::heading(&source()?, href).map(|loc| (file, Some(loc))))
        else {
            self.session.banner =
                Some("This link doesn’t point to a file or heading in this project.".into());
            cx.notify();
            return;
        };
        self.open_location(Some(path), loc, w, cx)
    }
    fn markdown_preview(&self, tab: &Tab, state: &Entity<EditorState>, c: Colors, cx: &App) -> Div {
        let hrefs = self.browser.events.clone();
        let root = tab.root.clone();
        let file = tab.path.clone();
        let from = file.clone();
        let z = self.prefs().zoom;
        let nonce = state.entity_id().as_u64();
        let key = SharedString::from(format!("markdown-{nonce}"));
        let text = state.read(cx).value();
        let doc = TextView::markdown(key, text)
            .selectable(true)
            .scrollable(false)
            .code_block_actions(move |block, _, _| {
                let code = block.code();
                row()
                    .id("copy-example")
                    .cursor_pointer()
                    .size(px(26.))
                    .rounded_md()
                    .justify_center()
                    .hover(move |s| s.bg(rgb(c.badge)))
                    .child(icon("copy", 14., c.subtle))
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        clipboard(code.to_string(), cx)
                    })
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(tr("Copy code"), None, c, c.bg == 0xffffff, w, cx))
            })
            .image_source(move |url| embedded(&root, &file, url.as_ref(), nonce))
            .on_link_click(move |href, _, _, _| {
                let event = if browser::allowed(href.as_ref()) {
                    WebEvent::New(href.to_string())
                } else {
                    WebEvent::DocumentLink(from.clone(), href.to_string())
                };
                let _ = hrefs.try_send(event);
            });
        col()
            .flex_1()
            .h_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(
                div()
                    .id(("markdown-view", nonce as usize))
                    .track_scroll(&tab.preview_scroll)
                    .size_full()
                    .overflow_y_scroll()
                    .overflow_x_hidden()
                    .px(px(22.))
                    .py(px(19.))
                    .font_family(self.prefs().fonts.body())
                    .text_size(px(14.4 * z))
                    .line_height(px(23. * z))
                    .child(div().w_full().max_w(px(820.)).mx_auto().child(doc)),
            )
    }
    pub(super) fn file_body(
        &self,
        tab: &Tab,
        state: &Entity<EditorState>,
        editor: Editor,
        c: Colors,
        cx: &App,
    ) -> Div {
        let with_source = tab.mode != Mode::Preview;
        let with_preview = tab.mode != Mode::Source;
        row()
            .w_full()
            .flex_1()
            .min_h_0()
            .items_start()
            .overflow_hidden()
            .when(with_source, |r| {
                r.child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_hidden()
                        .child(editor),
                )
            })
            .when(with_source && with_preview, |r| {
                r.child(div().w(px(1.)).h_full().flex_shrink_0().bg(rgb(c.border)))
            })
            .when(with_preview, |r| {
                r.child(self.markdown_preview(tab, state, c, cx))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{ImageSource, Path, Resource, embedded};
    #[test]
    fn only_local_rasters_can_use_the_project_image_loader() {
        let project = Path::new(r"D:\example");
        let from = project.join("docs/manual.md");
        for link in [
            "https://example.com/remote.png",
            "file://remote/pic.jpg",
            "data:image/png;base64,hidden",
            "../../other.png",
            "icon.svg",
        ] {
            assert!(
                matches!(
                    embedded(project, &from, link, 1),
                    ImageSource::Resource(Resource::Embedded(_))
                ),
                "{link}"
            );
        }
        assert!(matches!(
            embedded(project, &from, "../assets/1.png", 1),
            ImageSource::Custom(_)
        ))
    }
}
