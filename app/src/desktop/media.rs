use super::*;
use std::{fs, io::Write};

const MAX_CLIPBOARD_IMAGE_BYTES: usize = 32 * 1024 * 1024;
/// Only convert truly large pastes (>= 32,000 chars) into a file attachment;
/// ordinary 20-50+ line prompts stay inline in the composer.
pub(super) const PASTED_TEXT_MIN_CHARS: usize = 32_000;

pub(super) fn should_attach_pasted_text(text: &str) -> bool {
    if text.trim().is_empty() {
        return false;
    }
    text.chars().count() >= PASTED_TEXT_MIN_CHARS
}

pub(super) fn pasted_text_file(text: &str) -> anyhow::Result<PathBuf> {
    let folder = Path::new(DATA).join("attachments");
    save_pasted_text(&folder, text)
}

fn save_pasted_text(folder: &Path, text: &str) -> anyhow::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let path = folder.join(format!(
        "{}{}-{}.txt",
        crate::model::PASTED_TEXT_PREFIX,
        chrono::Local::now().format("%Y%m%d-%H%M%S-%6f"),
        uuid::Uuid::new_v4()
    ));
    let mut file = fs::File::create_new(&path)?;
    file.write_all(text.as_bytes())?;
    Ok(path)
}

pub(super) fn pasted_text_stats(path: &str) -> Option<(usize, u64)> {
    use std::{
        collections::HashMap,
        sync::{Mutex, OnceLock},
    };
    static CACHE: OnceLock<Mutex<HashMap<String, (usize, u64)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Ok(map) = cache.lock()
        && let Some(hit) = map.get(path)
    {
        return Some(*hit);
    }
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let bytes = meta.len();
    let lines = if bytes <= 4 * 1024 * 1024 {
        let data = fs::read(path).ok()?;
        let text = String::from_utf8_lossy(&data);
        text.lines().count().max(1)
    } else {
        0
    };
    let stats = (lines, bytes);
    if let Ok(mut map) = cache.lock() {
        if map.len() > 256 {
            map.clear();
        }
        map.insert(path.to_owned(), stats);
    }
    Some(stats)
}

pub(super) fn format_pasted_stats(lines: usize, bytes: u64) -> String {
    let size = if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    };
    if lines > 0 {
        format!("{lines} {} · {size}", tr("стр."))
    } else {
        size
    }
}

fn extract_pasted_text_target(item: Option<&ClipboardItem>) -> (Option<PathBuf>, Option<String>) {
    let Some(text) = item.and_then(|c| c.text()) else {
        return (None, None);
    };
    if !should_attach_pasted_text(&text) {
        return (None, None);
    }
    match pasted_text_file(&text) {
        Ok(p) => (Some(p), None),
        Err(e) => (None, Some(e.to_string())),
    }
}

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
        image.bytes.len() <= MAX_CLIPBOARD_IMAGE_BYTES,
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

/// Prepend a 14-byte `BITMAPFILEHEADER` to a Win32 DIB / DIBV5 payload.
fn dib_to_bmp(dib: &[u8]) -> Option<Vec<u8>> {
    if dib.len() < 40 || dib.len().saturating_add(14) > MAX_CLIPBOARD_IMAGE_BYTES {
        return None;
    }
    let header_size = u32::from_le_bytes(dib[0..4].try_into().ok()?);
    if (header_size as usize) < 40 || (header_size as usize) > dib.len() {
        return None;
    }
    let bit_count = u16::from_le_bytes(dib[14..16].try_into().ok()?);
    let compression = u32::from_le_bytes(dib[16..20].try_into().ok()?);
    let colors_used = u32::from_le_bytes(dib[32..36].try_into().ok()?);

    let extra_masks: u32 = if header_size == 40 && compression == 3 {
        // BI_BITFIELDS after a BITMAPINFOHEADER carries 3 DWORD masks.
        12
    } else if header_size == 40 && compression == 6 {
        // BI_ALPHABITFIELDS after a BITMAPINFOHEADER carries 4 DWORD masks.
        16
    } else {
        0
    };
    let palette_bytes: u32 = if bit_count <= 8 {
        let entries = if colors_used == 0 {
            1u32.checked_shl(u32::from(bit_count))?
        } else {
            colors_used
        };
        entries.checked_mul(4)?
    } else {
        0
    };
    let pixel_offset = 14u32
        .checked_add(header_size)?
        .checked_add(extra_masks)?
        .checked_add(palette_bytes)?;
    let file_size = 14u32.checked_add(u32::try_from(dib.len()).ok()?)?;
    if (pixel_offset as usize) > (file_size as usize) {
        return None;
    }

    let mut bmp = Vec::with_capacity(file_size as usize);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&file_size.to_le_bytes());
    bmp.extend_from_slice(&[0u8; 4]);
    bmp.extend_from_slice(&pixel_offset.to_le_bytes());
    bmp.extend_from_slice(dib);
    Some(bmp)
}

#[cfg(windows)]
fn read_win32_clipboard_image() -> Option<gpui::Image> {
    use std::ffi::c_void;

    const CF_DIB: u32 = 8;
    const CF_DIBV5: u32 = 17;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(hwnd_new_owner: isize) -> i32;
        fn CloseClipboard() -> i32;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn GetClipboardData(format: u32) -> isize;
        fn RegisterClipboardFormatW(format: *const u16) -> u32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalLock(hmem: isize) -> *const c_void;
        fn GlobalUnlock(hmem: isize) -> i32;
        fn GlobalSize(hmem: isize) -> usize;
    }

    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    fn read_format_bytes(format: u32) -> Option<Vec<u8>> {
        if format == 0 || unsafe { IsClipboardFormatAvailable(format) } == 0 {
            return None;
        }
        let handle = unsafe { GetClipboardData(format) };
        if handle == 0 {
            return None;
        }
        let size = unsafe { GlobalSize(handle) };
        if size == 0 || size > MAX_CLIPBOARD_IMAGE_BYTES {
            return None;
        }
        let ptr = unsafe { GlobalLock(handle) };
        if ptr.is_null() {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), size) }.to_vec();
        unsafe {
            let _ = GlobalUnlock(handle);
        }
        Some(bytes)
    }

    fn reg_format(name: &str) -> u32 {
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        unsafe { RegisterClipboardFormatW(wide.as_ptr()) }
    }

    // OpenClipboard can transiently fail if another app holds the clipboard.
    let mut opened = false;
    for _ in 0..3 {
        if unsafe { OpenClipboard(0) } != 0 {
            opened = true;
            break;
        }
        std::thread::yield_now();
    }
    if !opened {
        return None;
    }
    let _guard = ClipboardGuard;

    let encoded_formats = [
        ("PNG", ImageFormat::Png),
        ("image/png", ImageFormat::Png),
        ("JFIF", ImageFormat::Jpeg),
        ("image/jpeg", ImageFormat::Jpeg),
        ("image/webp", ImageFormat::Webp),
        ("GIF", ImageFormat::Gif),
    ];
    for (name, fmt) in encoded_formats {
        let id = reg_format(name);
        if let Some(bytes) = read_format_bytes(id) {
            return Some(gpui::Image::from_bytes(fmt, bytes));
        }
    }
    for dib_fmt in [CF_DIBV5, CF_DIB] {
        if let Some(dib) = read_format_bytes(dib_fmt)
            && let Some(bmp) = dib_to_bmp(&dib)
        {
            return Some(gpui::Image::from_bytes(ImageFormat::Bmp, bmp));
        }
    }
    None
}

#[cfg(not(windows))]
fn read_win32_clipboard_image() -> Option<gpui::Image> {
    None
}

fn extract_paste_targets(item: Option<&ClipboardItem>) -> (Vec<PathBuf>, Option<String>) {
    let mut paths = vec![];
    let mut error = None;
    if let Some(item) = item {
        for entry in item.entries() {
            if let ClipboardEntry::ExternalPaths(files) = entry {
                paths.extend_from_slice(files.paths());
            }
        }
        if paths.is_empty() {
            for entry in item.entries() {
                if let ClipboardEntry::Image(image) = entry {
                    match clipboard_file(image) {
                        Ok(p) => paths.push(p),
                        Err(e) => error = Some(e.to_string()),
                    }
                    break;
                }
            }
        }
    }
    if paths.is_empty() && error.is_none()
        && let Some(image) = read_win32_clipboard_image()
    {
        match clipboard_file(&image) {
            Ok(p) => paths.push(p),
            Err(e) => error = Some(e.to_string()),
        }
    }
    (paths, error)
}

pub(super) fn can_preview(path: &str) -> bool {
    picture::previewable(path)
}

impl Desktop {
    pub(super) fn try_paste_attachment(&mut self, cx: &mut Cx) -> bool {
        let item = cx.read_from_clipboard();
        let (mut paths, mut error) = extract_paste_targets(item.as_ref());
        if paths.is_empty() && error.is_none() {
            let (text_path, text_error) = extract_pasted_text_target(item.as_ref());
            if let Some(p) = text_path {
                paths.push(p);
            }
            error = text_error;
        }
        if paths.is_empty() && error.is_none() {
            return false;
        }
        self.attach(&paths);
        if let Some(message) = error {
            self.session.chat_mut().notice = Some(message);
        }
        cx.notify();
        true
    }

    pub(super) fn with_file_paste(&self, input: Textarea, cx: &mut Cx) -> Textarea {
        let weak = cx.weak_entity();
        let thread = self.session.active.clone();
        input.on_paste(move |item, _, cx| {
            let (mut paths, mut error) = extract_paste_targets(Some(item));
            if paths.is_empty() && error.is_none() {
                let (text_path, text_error) = extract_pasted_text_target(Some(item));
                if let Some(p) = text_path {
                    paths.push(p);
                }
                error = text_error;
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

    pub(super) fn handle_dropped_paths(
        &mut self,
        paths: &[PathBuf],
        w: &mut Win,
        cx: &mut Cx,
    ) {
        self.file_drag_at = None;
        let mut images = Vec::new();
        let mut others = Vec::new();
        for p in paths {
            if !p.exists() {
                continue;
            }
            let text = p.to_string_lossy();
            if can_preview(&text) {
                images.push(p.clone());
            } else {
                others.push(p.clone());
            }
        }
        if images.is_empty() && others.is_empty() {
            return;
        }
        // Images attach as localImage; other files go through the existing
        // attachment/reference pipeline (Referenced local file: <path>).
        if !images.is_empty() {
            self.attach(&images);
        }
        if !others.is_empty() {
            self.attach(&others);
        }
        self.focus_editor(w, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{Draft, ImageFormat, Path, can_preview, dib_to_bmp, fs, save_image};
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

    #[test]
    fn dib_to_bmp_prepends_header_for_v1_bitfields_and_v5() {
        assert!(dib_to_bmp(&[0u8; 10]).is_none());

        // 40-byte BITMAPINFOHEADER + 32-bit BI_BITFIELDS (12 mask bytes) + 4 pixel bytes
        let mut dib = vec![0u8; 40 + 12 + 4];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[14..16].copy_from_slice(&32u16.to_le_bytes());
        dib[16..20].copy_from_slice(&3u32.to_le_bytes());
        let bmp = dib_to_bmp(&dib).unwrap();
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(u32::from_le_bytes(bmp[2..6].try_into().unwrap()), 70);
        assert_eq!(u32::from_le_bytes(bmp[10..14].try_into().unwrap()), 66);

        // 124-byte BITMAPV5HEADER + 4 pixel bytes (masks are inside header_size)
        let mut dib_v5 = vec![0u8; 124 + 4];
        dib_v5[0..4].copy_from_slice(&124u32.to_le_bytes());
        dib_v5[14..16].copy_from_slice(&32u16.to_le_bytes());
        dib_v5[16..20].copy_from_slice(&3u32.to_le_bytes());
        let bmp_v5 = dib_to_bmp(&dib_v5).unwrap();
        assert_eq!(u32::from_le_bytes(bmp_v5[10..14].try_into().unwrap()), 138);
    }

    #[test]
    fn pasted_text_threshold_file_creation_and_input_expansion() {
        use super::{PASTED_TEXT_MIN_CHARS, save_pasted_text, should_attach_pasted_text};
        assert!(!should_attach_pasted_text(""));
        assert!(!should_attach_pasted_text("   \n\n  "));
        assert!(!should_attach_pasted_text("short single line"));
        assert!(!should_attach_pasted_text(&"line\n".repeat(20)));
        assert!(!should_attach_pasted_text(&"line\n".repeat(50)));
        assert!(!should_attach_pasted_text(&"line\n".repeat(200)));
        assert!(!should_attach_pasted_text(&"a".repeat(PASTED_TEXT_MIN_CHARS - 1)));
        assert!(should_attach_pasted_text(&"a".repeat(PASTED_TEXT_MIN_CHARS)));

        let dir = Path::new(r"D:\CodexRust\work")
            .join(format!("pasted-text-test-{}", uuid::Uuid::new_v4()));
        let body = (1..=25)
            .map(|i| format!("log line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let path = save_pasted_text(&dir, &body).unwrap();
        let path_text = path.to_string_lossy().to_string();
        assert!(crate::model::is_pasted_text_path(&path_text));
        assert!(!crate::model::is_pasted_text_path(r"D:\notes\readme.txt"));
        assert_eq!(fs::read_to_string(&path).unwrap(), body);
        let stats = super::pasted_text_stats(&path_text).unwrap();
        assert_eq!(stats.0, 25);
        assert!(stats.1 > 0);
        let draft = Draft {
            text: "Please inspect".into(),
            files: vec![path_text.clone()],
            ..Draft::default()
        };
        let input = draft.input();
        let text = input[0]["text"].as_str().unwrap();
        assert!(text.contains("Please inspect"));
        assert!(text.contains("log line 1"));
        assert!(text.contains("log line 25"));
        assert!(text.contains("Referenced local file:"));
        let (clean, blocks) = crate::model::parse_pasted_text_blocks(text);
        assert_eq!(clean, "Please inspect");
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].path, path_text);
        assert_eq!(blocks[0].body, body);
        assert!(!blocks[0].truncated);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
