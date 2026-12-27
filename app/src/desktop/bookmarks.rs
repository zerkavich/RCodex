use super::*;
use browser::library::{Bookmark, Library};

pub(super) struct SavedPages {
    pub library: Library,
    pub url: Entity<InputState>,
    pub folder: Entity<InputState>,
    issue: Option<String>,
    return_to_manager: bool,
}
impl SavedPages {
    pub fn new(w: &mut Win, cx: &mut Cx) -> Self {
        Self {
            library: Library::open(),
            url: cx.new(|c| InputState::new(w, c).placeholder("https://")),
            folder: cx.new(|c| InputState::new(w, c).placeholder(tr("Bookmarks bar"))),
            issue: None,
            return_to_manager: false,
        }
    }
}
impl Desktop {
    pub(super) fn bookmark_current(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some(page) = self.browser.current().filter(|p| browser::allowed(&p.url)) else {
            return;
        };
        self.edit_bookmark(self.saved.library.entry(&page.label(), &page.url), w, cx)
    }
    pub(super) fn edit_bookmark(&mut self, page: Bookmark, w: &mut Win, cx: &mut Cx) {
        self.saved.return_to_manager = self.modal == Some(Modal::Bookmarks);
        self.saved.issue = None;
        self.show_modal(Modal::EditBookmark, w, cx);
        self.target = page.id;
        self.saved
            .url
            .update(cx, |s, c| s.set_value(page.url, w, c));
        self.saved
            .folder
            .update(cx, |s, c| s.set_value(page.folder, w, c));
        self.query.update(cx, |s, c| {
            s.set_placeholder(tr("Name"), w, c);
            s.set_value(page.name, w, c);
            s.focus(w, c);
            s.select_all(w, c)
        });
        cx.notify()
    }
    pub(super) fn finish_bookmark(&mut self, remove: bool, w: &mut Win, cx: &mut Cx) {
        if self.modal != Some(Modal::EditBookmark) {
            return;
        }
        let id = self.target.clone();
        let result = if remove {
            self.saved.library.remove(&id)
        } else {
            let entry = Bookmark {
                id,
                name: self.query.read(cx).value().to_string(),
                url: self.saved.url.read(cx).value().to_string(),
                folder: self.saved.folder.read(cx).value().to_string(),
            };
            self.saved.library.save(entry)
        };
        if let Err(e) = result {
            self.saved.issue = Some(e.to_string());
            cx.notify();
            return;
        }
        if self.saved.return_to_manager {
            self.show_modal(Modal::Bookmarks, w, cx)
        } else {
            self.dismiss(w, cx)
        }
    }
    pub(super) fn open_bookmark(&mut self, id: &str, w: &mut Win, cx: &mut Cx) {
        if let Some(b) = self.saved.library.get(id) {
            self.open_url(&b.url.clone(), w, cx)
        }
    }
    pub(super) fn bookmark_form(&self, c: Colors, cx: &mut Cx) -> Div {
        let field = |title: &'static str, state: &Entity<InputState>| {
            col()
                .gap(px(5.))
                .w_full()
                .child(label(tr(title)).text_size(px(12.5)).text_color(rgb(c.muted)))
                .child(
                    div()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(rgb(c.border))
                        .bg(rgb(c.bg))
                        .px(px(8.))
                        .py(px(3.))
                        .child(
                            Input::new(state)
                                .appearance(false)
                                .bordered(false)
                                .aria_label(tr(title)),
                        ),
                )
        };
        col()
            .gap(px(11.))
            .w_full()
            .child(field("Name", &self.query))
            .child(field("URL", &self.saved.url))
            .child(field("Folder", &self.saved.folder))
            .when_some(self.saved.issue.clone(), |v, msg| {
                v.child(div().text_size(px(12.5)).text_color(rgb(c.bad)).child(msg))
            })
            .child(
                row()
                    .w_full()
                    .gap(px(8.))
                    .when(!self.target.is_empty(), |v| {
                        v.child(
                            pill("remove-bookmark", tr("Remove"), false, c, cx, |t, w, cx| {
                                t.finish_bookmark(true, w, cx)
                            })
                            .text_color(rgb(c.bad)),
                        )
                    })
                    .child(space())
                    .child(pill(
                        "cancel-bookmark",
                        "Cancel",
                        false,
                        c,
                        cx,
                        |t, w, cx| t.dismiss(w, cx),
                    ))
                    .child(pill("save-bookmark", tr("Save"), true, c, cx, |t, w, cx| {
                        t.finish_bookmark(false, w, cx)
                    })),
            )
    }
    pub(super) fn bookmarks_shown(&self) -> bool {
        !self.saved.library.items.is_empty()
            && self
                .prefs()
                .bookmarks_bar
                .visible(self.browser.current().is_none_or(|t| t.url.is_empty()))
    }
    pub(super) fn bookmarks_strip(&self, c: Colors, cx: &mut Cx) -> Div {
        let mut strip = row()
            .id("bookmarks-bar")
            .gap(px(4.))
            .min_w_0()
            .flex_1()
            .overflow_x_scroll();
        let mut folders = HashSet::new();
        for (i, page) in self.saved.library.items.iter().enumerate() {
            if !page.folder.is_empty() && !folders.insert(page.folder.clone()) {
                continue;
            }
            let link = page.clone();
            let edit = page.clone();
            let folder = !page.folder.is_empty();
            let title = if folder {
                page.folder.clone()
            } else {
                page.name.clone()
            };
            let tip = if folder {
                page.folder.clone()
            } else {
                page.url.clone()
            };
            strip = strip.child(
                tile(("saved-site", i), cx, move |t, w, cx| {
                    if folder {
                        t.show_modal(Modal::Bookmarks, w, cx);
                        t.query
                            .update(cx, |s, c| s.set_value(link.folder.clone(), w, c))
                    } else {
                        t.open_bookmark(&link.id, w, cx)
                    }
                })
                .h(px(24.))
                .flex_shrink_0()
                .max_w(px(142.))
                .gap(px(5.))
                .px(px(7.))
                .rounded_md()
                .text_size(px(12.))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |t, _, w, cx| {
                        cx.stop_propagation();
                        t.edit_bookmark(edit.clone(), w, cx)
                    }),
                )
                .hover(move |s| s.bg(rgb(c.raised)))
                .child(icon(if folder { "folder" } else { "globe" }, 13., c.muted))
                .child(label(title))
                .tooltip_show_delay(std::time::Duration::from_millis(200))
                .tooltip(move |w, cx| fast_tooltip(tip.clone(), Some(340.), c, c.bg == 0xffffff, w, cx)),
            )
        }
        row()
            .w_full()
            .px(px(7.))
            .gap(px(4.))
            .h(px(29.))
            .flex_shrink_0()
            .child(strip)
            .child(
                button(
                    "all-bookmarks",
                    "book-marked",
                    "Bookmark manager",
                    c,
                    cx,
                    |t, w, cx| t.show_modal(Modal::Bookmarks, w, cx),
                )
                .size(px(24.)),
            )
    }
}
