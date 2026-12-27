use super::*;
use ::image::{DynamicImage, ImageFormat, ImageReader, Limits, imageops::FilterType};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    fs,
    io::{self, BufReader, Cursor, Write},
    time::{SystemTime, UNIX_EPOCH},
};
use windows::{
    Win32::{
        Foundation::HWND,
        UI::Controls::Dialogs::{
            CommDlgExtendedError, GetOpenFileNameW, OFN_DONTADDTORECENT, OFN_EXPLORER,
            OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
        },
    },
    core::{PCWSTR, PWSTR},
};

const SIZE: u32 = 128;
const MAX_BYTES: u64 = 32 * 1024 * 1024;
const BLUE: u32 = 0x3b82f6;
const PRESETS: [(u32, &str); 6] = [
    (BLUE, "Blue"),
    (0x3c414c, "Graphite"),
    (0x684487, "Plum"),
    (0xa43e35, "Burgundy"),
    (0x246968, "Teal"),
    (0x84541d, "Ochre"),
];

fn initials_color(background: u32) -> u32 {
    if background == BLUE {
        0x0d1117
    } else {
        0xffffff
    }
}

fn avatar_path(id: u64) -> PathBuf {
    PathBuf::from(crate::transport::DATA).join(format!("avatar-{id}.png"))
}

fn pick_image(owner: isize) -> io::Result<Option<PathBuf>> {
    use std::os::windows::ffi::OsStringExt;

    let filter: Vec<u16> = "PNG, JPEG, WebP\0*.png;*.jpg;*.jpeg;*.webp\0\0"
        .encode_utf16()
        .collect();
    let mut path = vec![0u16; 32_768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: HWND(owner as *mut _),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(path.as_mut_ptr()),
        nMaxFile: path.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT,
        ..Default::default()
    };
    // The filter and writable path buffer live until the native dialog returns.
    if unsafe { GetOpenFileNameW(&mut dialog) }.as_bool() {
        let end = path.iter().position(|&ch| ch == 0).unwrap_or(path.len());
        Ok(Some(std::ffi::OsString::from_wide(&path[..end]).into()))
    } else if unsafe { CommDlgExtendedError() }.0 == 0 {
        Ok(None)
    } else {
        Err(io::Error::other("avatar file dialog failed"))
    }
}

fn encode_avatar(image: DynamicImage) -> io::Result<Vec<u8>> {
    let mut png = Cursor::new(Vec::new());
    image
        .resize_to_fill(SIZE, SIZE, FilterType::Triangle)
        .write_to(&mut png, ImageFormat::Png)
        .map_err(io::Error::other)?;
    Ok(png.into_inner())
}

fn read_avatar(path: &std::path::Path) -> io::Result<Vec<u8>> {
    let file = fs::File::open(path)?;
    if file.metadata()?.len() > MAX_BYTES {
        return Err(io::Error::other("avatar input exceeds size limit"));
    }
    let format = ImageFormat::from_path(path).map_err(io::Error::other)?;
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP
    ) {
        return Err(io::Error::other("unsupported avatar format"));
    }

    let mut reader = ImageReader::with_format(BufReader::new(file), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    encode_avatar(reader.decode().map_err(io::Error::other)?)
}

fn store_avatar(png: &[u8]) -> io::Result<u64> {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?;
    let id = u64::try_from(time.as_nanos()).map_err(io::Error::other)?;
    let path = avatar_path(id);
    fs::create_dir_all(crate::transport::DATA)?;
    let mut file = fs::File::create_new(&path)?;
    let result = file.write_all(png).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = result {
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(id)
}

impl Desktop {
    pub(super) fn user_avatar(&self, initials: String, size: f32) -> Div {
        let image = self.prefs().avatar_image;
        row()
            .size(px(size))
            .flex_shrink_0()
            .relative()
            .rounded_full()
            .overflow_hidden()
            .justify_center()
            .bg(rgb(self.prefs().avatar_color))
            .text_size(px(size * 0.42))
            .text_color(rgb(initials_color(self.prefs().avatar_color)))
            .when(image.is_none(), |circle| circle.child(initials))
            .when_some(image, |circle, id| {
                circle.child(
                    img(avatar_path(id))
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .rounded_full()
                        .object_fit(ObjectFit::Cover),
                )
            })
    }

    pub(super) fn avatar_settings(&self, cx: &mut Cx) -> Div {
        let c = self.colors();
        let initials = self
            .session
            .name()
            .chars()
            .take(2)
            .flat_map(char::to_uppercase)
            .collect();
        let image = self.prefs().avatar_image;
        let color = self.prefs().avatar_color;
        let choose = if self.avatar_loading {
            "Preparing avatar…"
        } else {
            "Choose image…"
        };
        col()
            .gap(px(8.))
            .child(label(tr("Avatar")).text_size(px(13.)).text_color(rgb(c.fg)))
            .child(
                row()
                    .gap(px(8.))
                    .child(self.user_avatar(initials, 32.))
                    .child(
                        tile("choose-avatar", cx, |t, w, cx| t.choose_avatar(w, cx))
                            .px(px(8.))
                            .h(px(27.))
                            .rounded(px(6.))
                            .bg(rgb(c.badge))
                            .hover(move |s| s.bg(rgb(c.hover)))
                            .child(label(tr(choose))),
                    )
                    .when(image.is_some() && !self.avatar_loading, |actions| {
                        actions.child(
                            tile("reset-avatar", cx, |t, _, cx| {
                                t.change_avatar(None, t.prefs().avatar_color);
                                cx.notify();
                            })
                            .h(px(27.))
                            .px(px(8.))
                            .rounded(px(6.))
                            .hover(move |s| s.bg(rgb(c.hover)))
                            .child(label(tr("Reset avatar")).text_color(rgb(c.muted))),
                        )
                    }),
            )
            .when(image.is_none(), |block| {
                block.child(
                    row()
                        .gap(px(6.))
                        .child(label(tr("Initials background")))
                        .children(PRESETS.into_iter().map(|(preset, name)| {
                            tile(("avatar-color", preset as usize), cx, move |t, _, cx| {
                                t.change_avatar(t.prefs().avatar_image, preset);
                                cx.notify();
                            })
                            .size(px(21.))
                            .justify_center()
                            .rounded_full()
                            .bg(rgb(preset))
                            .aria_label(tr(name))
                            .tooltip_show_delay(std::time::Duration::from_millis(200))
                            .tooltip(move |w, cx| fast_tooltip(tr(name), Some(340.), c, c.bg == 0xffffff, w, cx))
                            .when(preset == color, |s| {
                                s.child(icon("check", 12., initials_color(preset)))
                            })
                        })),
                )
            })
            .when_some(self.avatar_error, |block, error| {
                block.child(label(tr(error)).text_color(rgb(c.bad)))
            })
    }

    fn choose_avatar(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.avatar_loading {
            return;
        }
        let Some(owner) = w
            .window_handle()
            .ok()
            .and_then(|handle| match handle.as_raw() {
                RawWindowHandle::Win32(win) => Some(win.hwnd.get()),
                _ => None,
            })
        else {
            self.avatar_error =
                Some("Could not open the image. Choose a PNG, JPEG, or WebP file up to 32 MB.");
            cx.notify();
            return;
        };
        self.avatar_loading = true;
        self.avatar_error = None;
        cx.notify();
        let load = cx.background_spawn(async move {
            pick_image(owner).and_then(|path| path.as_deref().map(read_avatar).transpose())
        });
        cx.spawn(async move |weak, cx| {
            let result = load.await;
            let _ = weak.update(cx, |this, cx| {
                this.avatar_loading = false;
                match result {
                    Ok(Some(png)) => match store_avatar(&png) {
                        Ok(id) => {
                            if !this.change_avatar(Some(id), this.prefs().avatar_color) {
                                let _ = fs::remove_file(avatar_path(id));
                            }
                        }
                        Err(_) => this.avatar_error = Some("Could not save the avatar."),
                    },
                    Ok(None) => (),
                    Err(_) => {
                        this.avatar_error = Some("Could not open the image. Choose a PNG, JPEG, or WebP file up to 32 MB.");
                    }
                }
                cx.notify();
            });
        }).detach();
    }

    fn change_avatar(&mut self, image: Option<u64>, color: u32) -> bool {
        let prefs = &mut self.session.prefs;
        let previous = (prefs.avatar_image, prefs.avatar_color);
        (prefs.avatar_image, prefs.avatar_color) = (image, color);
        if !matches!(self.session.save_preferences(), Ok(true)) {
            let prefs = &mut self.session.prefs;
            (prefs.avatar_image, prefs.avatar_color) = previous;
            self.avatar_error = Some("Could not save the avatar.");
            return false;
        }
        if let Some(old) = previous.0.filter(|&id| Some(id) != image) {
            let _ = fs::remove_file(avatar_path(old));
        }
        self.avatar_error = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::encode_avatar;
    use ::image::ImageFormat;

    #[test]
    fn avatar_is_a_centered_square_png() {
        let input = ::image::RgbImage::from_fn(384, 128, |x, _| {
            if (128..256).contains(&x) {
                ::image::Rgb([30, 90, 170])
            } else {
                ::image::Rgb([255, 0, 0])
            }
        });
        let png = encode_avatar(input.into()).unwrap();
        let output = ::image::load_from_memory_with_format(&png, ImageFormat::Png)
            .unwrap()
            .to_rgb8();
        assert_eq!(output.dimensions(), (128, 128));
        assert!(output.pixels().all(|pixel| pixel.0 == [30, 90, 170]));
    }
}
