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
fn fit_in_viewport(nat_w: u32, nat_h: u32, max_w: f32, max_h: f32) -> (f32, f32) {
    let max_w = max_w.max(1.);
    let max_h = max_h.max(1.);
    if nat_w == 0 || nat_h == 0 {
        return (max_w, max_h);
    }
    let nw = nat_w as f32;
    let nh = nat_h as f32;
    let scale = (max_w / nw).min(max_h / nh).min(1.0).max(0.01);
    let mut w = nw * scale;
    let mut h = nh * scale;
    // Upscale tiny images cleanly while staying inside viewport bounds.
    if nw < max_w && nh < max_h {
        let up = (max_w / nw).min(max_h / nh).min(4.0);
        w = nw * up;
        h = nh * up;
    }
    (w.round().clamp(1., max_w), h.round().clamp(1., max_h))
}

fn picture_dimensions(pic: &Picture) -> Option<(u32, u32)> {
    match pic {
        Picture::Inline(_, w, h) if *w > 0 && *h > 0 => Some((*w, *h)),
        Picture::Local(path) => image::image_dimensions(path)
            .ok()
            .filter(|(w, h)| *w > 0 && *h > 0),
        _ => None,
    }
}

#[derive(Default)]
pub(super) struct Gallery {
    images: Vec<Picture>,
    index: usize,
    pub zoom: usize,
    pub offset: ScrollHandle,
    status: Option<String>,
    loading: bool,
    dims: Option<(u32, u32)>,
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
        self.dims = self.current().and_then(picture_dimensions);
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
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(tr("Open image"), None, c, c.bg == 0xffffff, w, cx)),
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
        let dims = images.get(index).and_then(picture_dimensions);
        self.gallery = Gallery {
            images,
            index,
            dims,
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
                .tooltip_show_delay(std::time::Duration::from_millis(200))
                .tooltip(move |w, cx| fast_tooltip(tr("Open image"), None, c, c.bg == 0xffffff, w, cx)),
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
                        Ok(path) => format!("{} {}", tr("Saved"), file_name(&path.to_string_lossy())),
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

    pub(super) fn lightbox_view(&self, width: f32, height: f32, cx: &mut Cx) -> Tile {
        let c = self.colors();
        let g = &self.gallery;
        let Some(pic) = g.current() else {
            return row()
                .id("modal-backdrop")
                .absolute()
                .inset_0()
                .size_full()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|t, _, w, cx| t.dismiss(w, cx)),
                );
        };
        let vw = (width - 112.).max(160.);
        let vh = (height - 132.).max(120.);
        let scale = LEVELS[g.zoom] as f32 / 100.;
        let (fit_w, fit_h) = match g.dims {
            Some((nw, nh)) => fit_in_viewport(nw, nh, vw, vh),
            None => (vw, vh),
        };
        let busy = g.loading;
        let alt = if busy {
            tr("Working…").to_owned()
        } else {
            g.status
                .as_deref()
                .map(|s| tr(s).to_owned())
                .unwrap_or_else(|| pic.label())
        };
        let tooltip = SharedString::from(alt.clone());
        let bar_bg = rgba(0x141416e8);
        let bar_border = rgba(0xffffff1c);
        let dark_c = Colors {
            fg: 0xf4f4f5,
            muted: 0xa1a1aa,
            hover: 0x2e2e33,
            badge: 0x3f3f46,
            pop: 0x18181b,
            border: 0x2e2e33,
            ..c
        };
        let open_path = pic.path().map(str::to_owned);
        let top_bar = row()
            .id("lightbox-topbar")
            .w_full()
            .h(px(52.))
            .flex_shrink_0()
            .px(px(18.))
            .gap(px(10.))
            .items_center()
            .bg(bar_bg)
            .border_b_1()
            .border_color(bar_border)
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                row()
                    .min_w_0()
                    .flex_1()
                    .gap(px(8.))
                    .items_center()
                    .child(icon("image", 15., dark_c.muted))
                    .child(
                        label(tr("Изображение"))
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(dark_c.fg)),
                    )
                    .when(g.images.len() > 1, |s| {
                        s.child(
                            label(format!("{} / {}", g.index() + 1, g.images.len()))
                                .text_size(px(12.))
                                .text_color(rgb(dark_c.muted)),
                        )
                    }),
            )
            .child(
                row()
                    .flex_shrink_0()
                    .gap(px(4.))
                    .items_center()
                    .child(button(
                        "smaller-img",
                        "minus",
                        tr("Zoom out"),
                        dark_c,
                        cx,
                        |t, _, _| t.gallery.resize(-1),
                    ))
                    .child(
                        tile("fit-image", cx, |t, _, _| t.gallery.resize(0))
                            .h(px(28.))
                            .rounded(px(7.))
                            .px(px(8.))
                            .hover(move |s| s.bg(rgb(dark_c.hover)))
                            .child(
                                label(if g.zoom == 0 {
                                    tr("По размеру окна").into()
                                } else {
                                    format!("{}%", LEVELS[g.zoom])
                                })
                                .text_size(px(12.))
                                .text_color(rgb(dark_c.fg)),
                            ),
                    )
                    .child(button(
                        "larger-img",
                        "plus",
                        tr("Zoom in"),
                        dark_c,
                        cx,
                        |t, _, _| t.gallery.resize(1),
                    )),
            )
            .child(
                row()
                    .flex_shrink_0()
                    .gap(px(6.))
                    .items_center()
                    .when_some(open_path, |s, p| {
                        s.child(
                            tile("open-image-external", cx, move |_, _, cx| {
                                cx.open_with_system(Path::new(&p))
                            })
                            .h(px(28.))
                            .px(px(10.))
                            .gap(px(5.))
                            .rounded(px(7.))
                            .border_1()
                            .border_color(bar_border)
                            .bg(rgba(0xffffff0f))
                            .hover(move |s| s.bg(rgb(dark_c.hover)))
                            .child(icon("external-link", 13., dark_c.fg))
                            .child(
                                label(tr("Открыть"))
                                    .text_size(px(12.))
                                    .text_color(rgb(dark_c.fg)),
                            ),
                        )
                    })
                    .child(button(
                        "copy-image",
                        "copy",
                        tr("Copy image  Ctrl+C"),
                        dark_c,
                        cx,
                        |t, w, cx| t.image_action(Action::Copy, w, cx),
                    ))
                    .child(button(
                        "save-image",
                        "download",
                        tr("Save image as…  Ctrl+S"),
                        dark_c,
                        cx,
                        |t, w, cx| t.image_action(Action::Save, w, cx),
                    ))
                    .child(pill(
                        "image-attach",
                        tr("Прикрепить"),
                        true,
                        dark_c,
                        cx,
                        |t, w, cx| t.image_action(Action::Attach, w, cx),
                    ))
                    .child(
                        tile("lightbox-close", cx, |t, w, cx| t.dismiss(w, cx))
                            .size(px(28.))
                            .ml(px(4.))
                            .justify_center()
                            .rounded(px(7.))
                            .hover(|s| s.bg(rgba(0xffffff1c)))
                            .child(icon("x", 16., 0xf4f4f5))
                            .tooltip_show_delay(std::time::Duration::from_millis(200))
                            .tooltip(move |w, cx| fast_tooltip(tr("Close (Esc)"), None, c, false, w, cx)),
                    ),
            )
            .when(busy, |s| s.opacity(0.55));

        let image_el = img(source(pic))
            .w(px(if g.zoom == 0 { fit_w } else { fit_w * scale }))
            .h(px(if g.zoom == 0 { fit_h } else { fit_h * scale }))
            .flex_shrink_0()
            .object_fit(ObjectFit::Contain)
            .rounded(px(10.))
            .with_fallback(move || {
                row()
                    .size_full()
                    .justify_center()
                    .text_color(rgb(dark_c.muted))
                    .child(tr("Image unavailable"))
                    .into_any_element()
            });

        let stage: AnyElement = if g.zoom == 0 {
            div()
                .id("lightbox-image-frame")
                .w(px(fit_w))
                .h(px(fit_h))
                .flex_shrink_0()
                .occlude()
                .bg(rgba(0x00000055))
                .border_1()
                .border_color(rgba(0xffffff1a))
                .shadow_lg()
                .rounded(px(10.))
                .overflow_hidden()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(image_el)
                .into_any_element()
        } else {
            col()
                .relative()
                .w(px(vw))
                .h(px(vh))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    col()
                        .id("image-scroller")
                        .size_full()
                        .overflow_x_scroll()
                        .overflow_y_scroll()
                        .track_scroll(&g.offset)
                        .child(image_el),
                )
                .child(scroll::rail("image-v", &g.offset, true, false, None))
                .child(scroll::rail("image-h", &g.offset, false, false, None))
                .into_any_element()
        };

        let mut body = row()
            .relative()
            .w_full()
            .flex_1()
            .items_center()
            .justify_center()
            .px(px(24.))
            .child(stage);
        if g.images.len() > 1 {
            let nav_btn = |id: &'static str, sym: &'static str, tip: &'static str, back: bool, cx: &mut Cx| {
                tile(id, cx, move |t, _, _| t.gallery.step(back))
                    .size(px(38.))
                    .justify_center()
                    .rounded_full()
                    .bg(rgba(0x18181bd8))
                    .border_1()
                    .border_color(rgba(0xffffff24))
                    .shadow_md()
                    .hover(|s| s.bg(rgba(0x2e2e33f0)))
                    .child(icon(sym, 18., 0xf4f4f5))
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(tr(tip), Some(340.), c, false, w, cx))
            };
            body = body
                .child(
                    div()
                        .absolute()
                        .left(px(18.))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(nav_btn("previous-image", "chevron-left", "Previous image", true, cx)),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(18.))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(nav_btn("next-image", "chevron-right", "Next image", false, cx)),
                );
        }

        col()
            .id("modal-backdrop")
            .absolute()
            .inset_0()
            .size_full()
            .justify_between()
            .items_center()
            .opacity(self.motion.dialog_opacity)
            .bg(rgba(0x09090be6))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|t, _, w, cx| t.dismiss(w, cx)),
            )
            .child(top_bar)
            .child(body)
            .child(
                row()
                    .w_full()
                    .h(px(38.))
                    .flex_shrink_0()
                    .justify_center()
                    .items_center()
                    .px(px(24.))
                    .child(
                        label(alt)
                            .id("image-name")
                            .max_w(px(vw))
                            .truncate()
                            .text_center()
                            .text_color(rgb(dark_c.muted))
                            .text_size(px(12.))
                            .tooltip_show_delay(std::time::Duration::from_millis(200))
                            .tooltip(move |w, cx| fast_tooltip(tooltip.clone(), Some(340.), c, c.bg == 0xffffff, w, cx)),
                    ),
            )
    }
}
#[cfg(test)]
mod tests {
    use super::{fit_in_viewport, save};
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

    #[test]
    fn lightbox_fits_image_preserving_aspect_ratio() {
        assert_eq!(fit_in_viewport(2000, 1000, 1000., 800.), (1000., 500.));
        assert_eq!(fit_in_viewport(1000, 2000, 1000., 800.), (400., 800.));
        assert_eq!(fit_in_viewport(100, 50, 1000., 800.), (400., 200.));
        assert_eq!(fit_in_viewport(0, 0, 640., 480.), (640., 480.));
    }
}
