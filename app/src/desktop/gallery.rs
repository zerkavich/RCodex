use super::*;
use crate::model::picture::{Picture, extension, previewable};
use std::{
    fs,
    io::{self, Write},
    sync::Arc,
};

fn read_gallery_local(path: &Path) -> anyhow::Result<Arc<Image>> {
    use std::io::Read;
    let raw_s = path.to_string_lossy();
    let norm = raw_s
        .strip_prefix(r"\\?\UNC\")
        .map(|u| format!(r"\\{u}"))
        .or_else(|| raw_s.strip_prefix(r"\\?\").map(str::to_owned))
        .unwrap_or_else(|| raw_s.into_owned());
    let p = Path::new(&norm);
    anyhow::ensure!(p.is_file(), "Image file not found.");
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let fmt = match ext.as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "webp" => ImageFormat::Webp,
        "gif" => ImageFormat::Gif,
        "bmp" => ImageFormat::Bmp,
        _ => anyhow::bail!("Unsupported image format."),
    };
    let mut bytes = Vec::new();
    std::fs::File::open(p)?
        .take(32 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    anyhow::ensure!(bytes.len() <= 32 * 1024 * 1024, "Image too large.");
    Ok(Arc::new(Image::from_bytes(fmt, bytes)))
}

enum LocalPreview {}
impl Asset for LocalPreview {
    type Source = PathBuf;
    type Output = Result<Arc<RenderImage>, ImageCacheError>;
    fn load(path: PathBuf, cx: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        let renderer = cx.svg_renderer();
        async move {
            Picture::read_local_preview(&path)
                .and_then(|p| p.read())
                .or_else(|_| read_gallery_local(&path))?
                .to_image_data(renderer)
                .map_err(Into::into)
        }
    }
}

fn source(pic: &Picture) -> ImageSource {
    match pic {
        Picture::Local(p) => {
            let path = PathBuf::from(p);
            ImageSource::from(move |w: &mut Win, cx: &mut App| {
                w.use_asset::<LocalPreview>(&path, cx)
            })
        }
        Picture::Inline(image, ..) => image.clone().into(),
    }
}
fn save(mut path: PathBuf, image: &Image) -> io::Result<PathBuf> {
    let ext = extension(image.format);
    if !path.extension().is_some_and(|v| {
        v.eq_ignore_ascii_case(ext) || ext == "jpg" && v.eq_ignore_ascii_case("jpeg")
    }) {
        let mut name = path
            .file_name()
            .ok_or(io::ErrorKind::InvalidInput)?
            .to_owned();
        name.push(".");
        name.push(ext);
        path.set_file_name(name)
    }
    let mut tmp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    tmp.write_all(&image.bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(&path).map_err(|e| e.error)?;
    Ok(path)
}
#[derive(Default)]
pub(super) struct Gallery {
    images: Vec<Picture>,
    index: usize,
    pub zoom: usize,
    pub offset: ScrollHandle,
    status: Option<String>,
    loading: bool,
}
const LEVELS: &[usize] = &[100, 125, 150, 200, 300, 400];
impl Gallery {
    fn current(&self) -> Option<&Picture> {
        self.images.get(self.index)
    }
    pub(super) fn index(&self) -> usize {
        self.index
    }
    fn step(&mut self, back: bool) {
        let count = self.images.len();
        if count < 2 || self.loading {
            return;
        }
        self.index = if back {
            (self.index + count - 1) % count
        } else {
            (self.index + 1) % count
        };
        self.status = None;
        self.resize(0)
    }
    fn resize(&mut self, dir: i32) {
        self.zoom = if dir == 0 {
            0
        } else {
            (self.zoom as i32 + dir).clamp(0, LEVELS.len() as i32 - 1) as usize
        };
        self.offset = ScrollHandle::new()
    }
}
#[derive(Clone, Copy)]
enum Action {
    Save,
    Copy,
    Attach,
}
impl Desktop {
    pub(super) fn viewed_images(
        &self,
        range: std::ops::Range<usize>,
        width: f32,
        cx: &mut Cx,
    ) -> Div {
        let items = &self.chat().messages[range.clone()];
        let key = format!("images/{}", items[0].id);
        let open = self.open_activity(&key);
        let c = self.colors();
        let mut group = col()
            .w(px(width))
            .flex_shrink_0()
            .mb(px(7.))
            .gap(px(4.))
            .child(
                tile(("viewed-images", range.start), cx, move |t, _, _| {
                    t.toggle_activity(&key)
                })
                .w_full()
                .h(px(24.))
                .gap(px(8.))
                .text_color(rgb(c.muted))
                .hover(move |s| s.text_color(rgb(c.fg)))
                .child(icon("image", 14., c.muted))
                .child(crate::i18n::counted_action(
                    items.len(),
                    "Viewed {} image",
                    "Viewed {} images",
                    ["изображение", "изображения", "изображений"],
                ))
                .child(icon(
                    if open { "chevron-up" } else { "chevron-down" },
                    12.,
                    c.muted,
                )),
            );
        if open {
            let photos = Arc::new(
                items
                    .iter()
                    .flat_map(|m| m.images.iter().cloned())
                    .collect::<Vec<_>>(),
            );
            let mut strip = row().flex_wrap().gap(px(6.)).w(px(width.min(574.)));
            for (i, photo) in photos.iter().enumerate() {
                let images = photos.clone();
                strip = strip.child(
                    tile(
                        (SharedString::from(format!("viewed/{}", range.start)), i),
                        cx,
                        move |t, w, cx| t.show_gallery((*images).clone(), i, w, cx),
                    )
                    .w(px(width.min(110.)))
                    .h(px(68.))
                    .rounded(px(8.))
                    .overflow_hidden()
                    .bg(rgb(c.raised))
                    .child(
                        img(source(photo))
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .with_fallback(move || {
                                row()
                                    .size_full()
                                    .justify_center()
                                    .child(icon("image-off", 20., c.muted))
                                    .into_any_element()
                            }),
                    )
                    .tooltip(|w, cx| Tooltip::new(tr("Open image")).build(w, cx)),
                );
            }
            group = group.child(strip);
            for item in items.iter().filter(|m| m.images.is_empty()) {
                group =
                    group.child(label(crate::i18n::activity_title(item)).text_color(rgb(c.muted)));
            }
        }
        group
    }
    pub(super) fn show_gallery(
        &mut self,
        images: Vec<Picture>,
        index: usize,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        if images.is_empty() {
            return;
        }
        let index = index.min(images.len() - 1);
        self.gallery = Gallery {
            images,
            index,
            ..Default::default()
        };
        self.show_modal(Modal::Image, w, cx)
    }
    pub(super) fn gallery_key(&mut self, k: &Keystroke, w: &mut Win, cx: &mut Cx) -> bool {
        if self.modal != Some(Modal::Image) {
            return false;
        }
        match k.key.as_str() {
            "left" => self.gallery.step(true),
            "right" => self.gallery.step(false),
            "=" | "+" => self.gallery.resize(1),
            "-" => self.gallery.resize(-1),
            "0" => self.gallery.resize(0),
            "c" if k.modifiers.control => self.image_action(Action::Copy, w, cx),
            "s" if k.modifiers.control => self.image_action(Action::Save, w, cx),
            _ => return false,
        }
        cx.notify();
        true
    }
    pub(super) fn media_strip(
        &self,
        files: &[Picture],
        idx: usize,
        width: f32,
        user: bool,
        cx: &mut Cx,
    ) -> Div {
        let available = files
            .iter()
            .filter(|p| p.path().is_none_or(previewable))
            .take(12)
            .cloned()
            .collect::<Vec<_>>();
        let group = Arc::new(available);
        let mut strip = row()
            .flex_wrap()
            .w(px(width.min(540.)))
            .when(user, |s| s.justify_end())
            .gap(px(6.))
            .mb(px(6.));
        let c = self.colors();
        for (n, pic) in group.iter().enumerate() {
            let all = group.clone();
            let size = if group.len() == 1 {
                width.min(if user { 184. } else { 446. })
            } else {
                width.min(100.)
            };
            let image = img(source(pic))
                .size_full()
                .object_fit(ObjectFit::Contain)
                .with_fallback(move || {
                    row()
                        .justify_center()
                        .size_full()
                        .child(icon("image-off", 24., c.muted))
                        .into_any_element()
                });
            let ratio = match pic {
                Picture::Inline(_, w, h) => (*h as f32 / *w as f32).clamp(0.4, 1.08),
                _ => 0.78,
            };
            strip = strip.child(
                tile(
                    (SharedString::from(format!("image-{idx}")), n),
                    cx,
                    move |t, w, cx| t.show_gallery((*all).clone(), n, w, cx),
                )
                .w(px(size))
                .h(px(size * ratio))
                .rounded(px(13.))
                .bg(rgb(c.raised))
                .overflow_hidden()
                .child(image)
                .tooltip(|w, cx| Tooltip::new(tr("Open image")).build(w, cx)),
            )
        }
        strip
    }
    fn image_action(&mut self, action: Action, w: &mut Win, cx: &mut Cx) {
        if self.gallery.loading || self.modal != Some(Modal::Image) {
            return;
        }
        let Some(picture) = self.gallery.current().cloned() else {
            return;
        };
        if matches!(action, Action::Attach)
            && let Some(path) = picture.path()
        {
            if !Path::new(path).is_file() {
                self.gallery.status = Some("File not found".into());
                return;
            }
            self.attach(&[PathBuf::from(path)]);
            self.dismiss(w, cx);
            return;
        }
        let scope = (
            self.session.account_epoch,
            self.session.active.clone(),
            self.search_generation,
        );
        self.gallery.status = None;
        self.gallery.loading = true;
        cx.spawn_in(w, async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { picture.read() })
                .await;
            let _ = weak.update_in(cx, |t, w, cx| {
                if t.modal != Some(Modal::Image)
                    || t.session.account_epoch != scope.0
                    || t.session.active != scope.1
                    || t.search_generation != scope.2
                {
                    return;
                }
                t.gallery.loading = false;
                let image = match result {
                    Ok(image) => image,
                    Err(e) => {
                        t.gallery.status = Some(e.to_string());
                        cx.notify();
                        return;
                    }
                };
                match action {
                    Action::Copy => {
                        cx.write_to_clipboard(ClipboardItem::new_image(&image));
                        t.gallery.status = Some("Image copied".into())
                    }
                    Action::Save => t.save_image_as(image, w, cx),
                    Action::Attach => match media::clipboard_file(&image) {
                        Ok(path) => {
                            t.attach(&[path]);
                            t.dismiss(w, cx)
                        }
                        Err(e) => t.gallery.status = Some(e.to_string()),
                    },
                }
                cx.notify()
            });
        })
        .detach()
    }
    fn save_image_as(&mut self, image: Arc<Image>, w: &mut Win, cx: &mut Cx) {
        let root = Path::new(DATA).parent().unwrap().join("Exports");
        if let Err(e) = fs::create_dir_all(&root) {
            self.gallery.status = Some(e.to_string());
            return;
        }
        let name = format!(
            "Codex image {}.{}",
            chrono::Local::now().format("%Y-%m-%d %H%M%S"),
            extension(image.format)
        );
        let picker = cx.prompt_for_new_path(&root, Some(&name));
        let scope = (self.session.account_epoch, self.search_generation);
        self.gallery.loading = true;
        cx.spawn_in(w, async move |weak, cx| {
            let picked = picker.await;
            if !weak
                .update(cx, |t, _| {
                    t.modal == Some(Modal::Image)
                        && (t.session.account_epoch, t.search_generation) == scope
                })
                .unwrap_or(false)
            {
                return;
            }
            let text = match picked {
                Ok(Ok(Some(path))) => Some(
                    match cx
                        .background_executor()
                        .spawn(async move { save(path, &image) })
                        .await
                    {
                        Ok(path) => format!("Saved {}", file_name(&path.to_string_lossy())),
                        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                            "That name is taken. Choose another file.".into()
                        }
                        Err(e) => format!("Cannot save the image. {e}"),
                    },
                ),
                Ok(Err(e)) => Some(e.to_string()),
                _ => None,
            };
            let _ = weak.update(cx, |t, cx| {
                if t.modal == Some(Modal::Image)
                    && (t.session.account_epoch, t.search_generation) == scope
                {
                    t.gallery.status = text;
                    t.gallery.loading = false;
                    cx.notify()
                }
            });
        })
        .detach()
    }

    pub(super) fn gallery_view(&self, width: f32, height: f32, c: Colors, cx: &mut Cx) -> Div {
        let g = &self.gallery;
        let Some(pic) = g.current() else { return col() };
        let ww = (width - 38.).max(130.);
        let hh = (height - 212.).clamp(95., 810.);
        let scale = LEVELS[g.zoom] as f32 / 100.;
        let mut controls = row().w_full().flex_shrink_0().gap(px(5.));
        if g.images.len() > 1 {
            controls = controls
                .child(button(
                    "previous-image",
                    "chevron-left",
                    tr("Previous image"),
                    c,
                    cx,
                    |t, _, _| t.gallery.step(true),
                ))
                .child(label(format!("{}/{}", g.index() + 1, g.images.len())).text_size(px(12.)))
                .child(button(
                    "next-image",
                    "chevron-right",
                    tr("Next image"),
                    c,
                    cx,
                    |t, _, _| t.gallery.step(false),
                ))
        }
        let busy = g.loading;
        controls = controls
            .child(space())
            .child(button(
                "smaller-img",
                "minus",
                tr("Zoom out"),
                c,
                cx,
                |t, _, _| t.gallery.resize(-1),
            ))
            .child(
                tile("fit-image", cx, |t, _, _| t.gallery.resize(0))
                    .h(px(27.))
                    .rounded(px(7.))
                    .px(px(5.))
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .child(
                        label(if g.zoom == 0 {
                            tr("Fit").into()
                        } else {
                            format!("{}%", LEVELS[g.zoom])
                        })
                        .text_size(px(12.)),
                    ),
            )
            .child(button(
                "larger-img",
                "plus",
                tr("Zoom in"),
                c,
                cx,
                |t, _, _| t.gallery.resize(1),
            ))
            .child(space())
            .when(pic.path().is_some() && ww > 390., |s| {
                s.child(button(
                    "image-path",
                    "link",
                    tr("Copy path"),
                    c,
                    cx,
                    |t, _, cx| {
                        if let Some(p) = t.gallery.current().and_then(Picture::path) {
                            clipboard(p.to_string(), cx);
                            t.gallery.status = Some("Copied path".into())
                        }
                    },
                ))
            })
            .child(button(
                "copy-image",
                "copy",
                tr("Copy image  Ctrl+C"),
                c,
                cx,
                |t, w, cx| t.image_action(Action::Copy, w, cx),
            ))
            .child(button(
                "save-image",
                "download",
                tr("Save image as…  Ctrl+S"),
                c,
                cx,
                |t, w, cx| t.image_action(Action::Save, w, cx),
            ))
            .child(pill(
                "image-attach",
                tr("Прикрепить"),
                true,
                c,
                cx,
                |t, w, cx| t.image_action(Action::Attach, w, cx),
            ));
        let alt = if busy {
            tr("Working…").to_owned()
        } else {
            g.status
                .as_deref()
                .map(|s| tr(s).to_owned())
                .unwrap_or_else(|| pic.label())
        };
        let tooltip = SharedString::from(alt.clone());
        col()
            .w_full()
            .gap(px(8.))
            .child(
                col()
                    .relative()
                    .w(px(ww))
                    .h(px(hh))
                    .child(
                        col()
                            .id("image-scroller")
                            .size_full()
                            .overflow_x_scroll()
                            .overflow_y_scroll()
                            .track_scroll(&g.offset)
                            .child(
                                img(source(pic))
                                    .w(px(ww * scale))
                                    .h(px(hh * scale))
                                    .flex_shrink_0()
                                    .object_fit(ObjectFit::Contain)
                                    .with_fallback(move || {
                                        row()
                                            .size_full()
                                            .justify_center()
                                            .text_color(rgb(c.muted))
                                            .child(tr("Image unavailable"))
                                            .into_any_element()
                                    }),
                            ),
                    )
                    .when(g.zoom > 0, |s| {
                        s.child(scroll::rail(
                            "image-v",
                            &g.offset,
                            true,
                            self.prefs().light,
                            None,
                        ))
                        .child(scroll::rail(
                            "image-h",
                            &g.offset,
                            false,
                            self.prefs().light,
                            None,
                        ))
                    }),
            )
            .child(
                label(alt)
                    .id("image-name")
                    .text_center()
                    .text_color(rgb(c.muted))
                    .text_size(px(12.))
                    .tooltip(move |w, cx| Tooltip::new(tooltip.clone()).build(w, cx)),
            )
            .child(controls.when(busy, |s| s.opacity(0.52)))
    }
}
#[cfg(test)]
mod tests {
    use super::save;
    use crate::model::picture;
    use gpui::{Image, ImageFormat};
    use std::fs;
    #[test]
    fn picture_exports_original_bytes_and_never_overwrites() {
        let data = picture::tiny_png();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Picture");
        let image = Image::from_bytes(ImageFormat::Png, data.clone());
        let dest = save(path.clone(), &image).unwrap();
        assert_eq!(dest.extension().unwrap(), "png");
        assert!(save(path, &image).is_err());
        assert_eq!(fs::read(dest).unwrap(), data)
    }
}
