use super::*;
use std::{fs, io::Write};

pub(super) fn clipboard_file(image: &gpui::Image) -> anyhow::Result<PathBuf> {
    let extension = match image.format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Webp => "webp",
        ImageFormat::Gif => "gif",
        ImageFormat::Bmp => "bmp",
        _ => anyhow::bail!("Paste a PNG, JPEG, WebP, GIF, or BMP image."),
    };
    anyhow::ensure!(
        image.bytes.len() <= 32 * 1024 * 1024,
        "The pasted image exceeds 32 MB."
    );
    let folder = Path::new(DATA).join("attachments");
    save_image(&folder, image, extension)
}
fn save_image(folder: &Path, image: &gpui::Image, extension: &str) -> anyhow::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let path = folder.join(format!(
        "Pasted-{}-{}.{}",
        chrono::Local::now().format("%Y%m%d-%H%M%S-%6f"),
        image.id,
        extension
    ));
    let mut file = fs::File::create_new(&path)?;
    file.write_all(&image.bytes)?;
    Ok(path)
}

pub(super) fn can_preview(path: &str) -> bool {
    picture::previewable(path)
}

impl Desktop {
    pub(super) fn with_file_paste(&self, input: Textarea, cx: &mut Cx) -> Textarea {
        let weak = cx.weak_entity();
        let thread = self.session.active.clone();
        input.on_paste(move |item, _, cx| {
            let mut paths = vec![];
            for entry in item.entries() {
                if let ClipboardEntry::ExternalPaths(files) = entry {
                    paths.extend_from_slice(files.paths())
                }
            }
            let mut error = None;
            if paths.is_empty() {
                for entry in item.entries() {
                    if let ClipboardEntry::Image(image) = entry {
                        match clipboard_file(image) {
                            Ok(p) => paths.push(p),
                            Err(e) => error = Some(e.to_string()),
                        }
                    }
                }
            }
            if paths.is_empty() && error.is_none() {
                return false;
            }
            let weak = weak.clone();
            let thread = thread.clone();
            cx.defer(move |cx| {
                let _ = weak.update(cx, |t, cx| {
                    if t.session.active == thread {
                        t.attach(&paths);
                        if let Some(message) = error {
                            t.session.chat_mut().notice = Some(message)
                        }
                        cx.notify()
                    }
                });
            });
            true
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Draft, ImageFormat, Path, can_preview, fs, save_image};
    #[test]
    fn saves_pasted_image_without_overwriting_and_marks_as_local() {
        let dir =
            Path::new(r"D:\CodexRust\work").join(format!("paste-test-{}", std::process::id()));
        let image =
            gpui::Image::from_bytes(ImageFormat::Png, vec![137, 80, 78, 71, 13, 10, 26, 10]);
        let path = save_image(&dir, &image, "png").unwrap();
        assert_eq!(fs::read(&path).unwrap(), image.bytes);
        let path_text = path.to_string_lossy().to_string();
        assert!(can_preview(&path_text));
        assert!(!can_preview(r"\\remote\file.png"));
        assert!(!can_preview("https://example.org/demo.png"));
        let draft = Draft {
            files: vec![path_text],
            ..Draft::default()
        };
        assert_eq!(draft.input()[0]["type"], "localImage");
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
