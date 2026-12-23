//! Small 24-unit outline drawings used by the Windows frame.
//! Component-provided Lucide icons use the same stroke widths.
use gpui::{AssetSource, RenderImage, SharedString};
use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};

pub struct Icons;

include!("emblems.rs");
include!(concat!(env!("OUT_DIR"), "/emblems_data.rs"));

/// Area-averaged premultiplied-alpha downscale from a supersampled RGBA master
/// to exact device pixels, outputting GPUI's straight BGRA pixel layout with zero edge halos.
pub(crate) fn downscale_premultiplied_bgra(src: &image::RgbaImage, dst_px: u32) -> image::RgbaImage {
    let dst_px = dst_px.max(1);
    let (sw, sh) = src.dimensions();
    let mut out = image::RgbaImage::new(dst_px, dst_px);
    let scale_x = sw as f32 / dst_px as f32;
    let scale_y = sh as f32 / dst_px as f32;
    for dy in 0..dst_px {
        let sy0 = dy as f32 * scale_y;
        let sy1 = (dy + 1) as f32 * scale_y;
        let iy0 = (sy0.floor() as u32).min(sh.saturating_sub(1));
        let iy1 = (sy1.ceil() as u32).min(sh);
        for dx in 0..dst_px {
            let sx0 = dx as f32 * scale_x;
            let sx1 = (dx + 1) as f32 * scale_x;
            let ix0 = (sx0.floor() as u32).min(sw.saturating_sub(1));
            let ix1 = (sx1.ceil() as u32).min(sw);
            let mut r_sum = 0.0f32;
            let mut g_sum = 0.0f32;
            let mut b_sum = 0.0f32;
            let mut a_sum = 0.0f32;
            let mut w_sum = 0.0f32;
            for sy in iy0..iy1 {
                let wy = ((sy as f32 + 1.0).min(sy1) - (sy as f32).max(sy0)).max(0.0);
                if wy <= 0.0 {
                    continue;
                }
                for sx in ix0..ix1 {
                    let wx = ((sx as f32 + 1.0).min(sx1) - (sx as f32).max(sx0)).max(0.0);
                    let w = wx * wy;
                    if w <= 0.0 {
                        continue;
                    }
                    let [r, g, b, a] = src.get_pixel(sx, sy).0;
                    let af = a as f32 / 255.0;
                    r_sum += (r as f32 / 255.0) * af * w;
                    g_sum += (g as f32 / 255.0) * af * w;
                    b_sum += (b as f32 / 255.0) * af * w;
                    a_sum += af * w;
                    w_sum += w;
                }
            }
            if w_sum > 0.0 && a_sum > 1e-5 {
                let a = (a_sum / w_sum).clamp(0.0, 1.0);
                let r = (r_sum / a_sum).clamp(0.0, 1.0);
                let g = (g_sum / a_sum).clamp(0.0, 1.0);
                let b = (b_sum / a_sum).clamp(0.0, 1.0);
                // GPUI RenderImage expects straight BGRA byte order.
                out.put_pixel(
                    dx,
                    dy,
                    image::Rgba([
                        (b * 255.0).round() as u8,
                        (g * 255.0).round() as u8,
                        (r * 255.0).round() as u8,
                        (a * 255.0).round() as u8,
                    ]),
                );
            }
        }
    }
    out
}

type EmblemCache = Mutex<HashMap<(usize, bool, u32), Arc<RenderImage>>>;
type RasterIconCache = Mutex<HashMap<(String, u32), Option<Arc<RenderImage>>>>;

/// Returns a cached 4x+ supersampled `RenderImage` rasterized to exact device pixels
/// for crisp, alias-free 14-22 px subagent emblems across all DPI scales.
pub fn agent_emblem_image(variant: usize, light: bool, device_px: u32) -> Arc<RenderImage> {
    let idx = variant % AGENT_EMBLEM_COUNT;
    let px = device_px.clamp(12, 96);
    static CACHE: LazyLock<EmblemCache> = LazyLock::new(Default::default);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = cache.get(&(idx, light, px)) {
        return existing.clone();
    }
    let bytes = if light {
        EMBLEM_PNG_LIGHT[idx]
    } else {
        EMBLEM_PNG_DARK[idx]
    };
    let master = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .expect("embedded emblem png")
        .into_rgba8();
    let downscaled = downscale_premultiplied_bgra(&master, px);
    let rendered = Arc::new(RenderImage::new(vec![image::Frame::new(downscaled)]));
    cache.insert((idx, light, px), rendered.clone());
    rendered
}

/// Official polychrome `Visualize` plugin icon rasterized at build time to 96x96 master.
pub fn visualize_icon_image(device_px: u32) -> Arc<RenderImage> {
    let px = device_px.clamp(12, 96);
    static CACHE: LazyLock<Mutex<HashMap<u32, Arc<RenderImage>>>> = LazyLock::new(Default::default);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = cache.get(&px) {
        return existing.clone();
    }
    let master = image::load_from_memory_with_format(VISUALIZE_ICON_PNG, image::ImageFormat::Png)
        .expect("embedded visualize png")
        .into_rgba8();
    let downscaled = downscale_premultiplied_bgra(&master, px);
    let rendered = Arc::new(RenderImage::new(vec![image::Frame::new(downscaled)]));
    cache.insert(px, rendered.clone());
    rendered
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum FileIconKind {
    Pdf,
    Pptx,
    Docx,
    Xlsx,
    Python,
    Cpp,
    C,
    Rust,
    Js,
    Ts,
    React,
    Html,
    Css,
    Php,
    Json,
    Markdown,
    Shell,
    PowerShell,
    Yaml,
    Config,
    Xml,
    Git,
    Lock,
    Go,
    Java,
    Kotlin,
    CSharp,
    Ruby,
    Swift,
    Sql,
    Vue,
    Svelte,
    Svg,
    Csv,
    Video,
    Archive,
    Exe,
    Text,
}

/// Polychrome file & language icons supersampled from 96x96 build-time masters.
pub fn file_icon_image(kind: FileIconKind, device_px: u32) -> Arc<RenderImage> {
    type FileIconCache = Mutex<HashMap<(FileIconKind, u32), Arc<RenderImage>>>;
    let px = device_px.clamp(16, 96);
    static CACHE: LazyLock<FileIconCache> = LazyLock::new(Default::default);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = cache.get(&(kind, px)) {
        return existing.clone();
    }
    let bytes = match kind {
        FileIconKind::Pdf => FILE_PDF_PNG,
        FileIconKind::Pptx => FILE_PPTX_PNG,
        FileIconKind::Docx => FILE_DOCX_PNG,
        FileIconKind::Xlsx => FILE_XLSX_PNG,
        FileIconKind::Python => FILE_PYTHON_PNG,
        FileIconKind::Cpp => FILE_CPP_PNG,
        FileIconKind::C => FILE_C_PNG,
        FileIconKind::Rust => FILE_RUST_PNG,
        FileIconKind::Js => FILE_JS_PNG,
        FileIconKind::Ts => FILE_TS_PNG,
        FileIconKind::React => FILE_REACT_PNG,
        FileIconKind::Html => FILE_HTML_PNG,
        FileIconKind::Css => FILE_CSS_PNG,
        FileIconKind::Php => FILE_PHP_PNG,
        FileIconKind::Json => FILE_JSON_PNG,
        FileIconKind::Markdown => FILE_MD_PNG,
        FileIconKind::Shell => FILE_SHELL_PNG,
        FileIconKind::PowerShell => FILE_POWERSHELL_PNG,
        FileIconKind::Yaml => FILE_YAML_PNG,
        FileIconKind::Config => FILE_CONFIG_PNG,
        FileIconKind::Xml => FILE_XML_PNG,
        FileIconKind::Git => FILE_GIT_PNG,
        FileIconKind::Lock => FILE_LOCK_PNG,
        FileIconKind::Go => FILE_GO_PNG,
        FileIconKind::Java => FILE_JAVA_PNG,
        FileIconKind::Kotlin => FILE_KOTLIN_PNG,
        FileIconKind::CSharp => FILE_CSHARP_PNG,
        FileIconKind::Ruby => FILE_RUBY_PNG,
        FileIconKind::Swift => FILE_SWIFT_PNG,
        FileIconKind::Sql => FILE_SQL_PNG,
        FileIconKind::Vue => FILE_VUE_PNG,
        FileIconKind::Svelte => FILE_SVELTE_PNG,
        FileIconKind::Svg => FILE_SVG_PNG,
        FileIconKind::Csv => FILE_CSV_PNG,
        FileIconKind::Video => FILE_VIDEO_PNG,
        FileIconKind::Archive => FILE_ARCHIVE_PNG,
        FileIconKind::Exe => FILE_EXE_PNG,
        FileIconKind::Text => FILE_TEXT_PNG,
    };
    let master = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .expect("embedded file icon png")
        .into_rgba8();
    let downscaled = downscale_premultiplied_bgra(&master, px);
    let rendered = Arc::new(RenderImage::new(vec![image::Frame::new(downscaled)]));
    cache.insert((kind, px), rendered.clone());
    rendered
}

fn pad_to_square(src: &image::RgbaImage) -> image::RgbaImage {
    let (w, h) = src.dimensions();
    if w == h {
        return src.clone();
    }
    let side = w.max(h).max(1);
    let mut out = image::RgbaImage::new(side, side);
    let ox = (side - w) / 2;
    let oy = (side - h) / 2;
    image::imageops::overlay(&mut out, src, i64::from(ox), i64::from(oy));
    out
}

/// Loads and caches a local plugin raster icon (PNG/WebP/JPEG) downscaled to exact device pixels.
pub fn raster_icon_image(path: &str, device_px: u32) -> Option<Arc<RenderImage>> {
    let px = device_px.clamp(12, 96);
    static CACHE: LazyLock<RasterIconCache> = LazyLock::new(Default::default);
    let key = (path.to_owned(), px);
    {
        let cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = cache.get(&key) {
            return existing.clone();
        }
    }
    let rendered = std::fs::metadata(path)
        .ok()
        .filter(|meta| meta.is_file() && meta.len() <= 4 * 1024 * 1024)
        .and_then(|_| std::fs::read(path).ok())
        .and_then(|bytes| image::load_from_memory(&bytes).ok())
        .map(|decoded| {
            let rgba = decoded.into_rgba8();
            let square = pad_to_square(&rgba);
            let downscaled = downscale_premultiplied_bgra(&square, px);
            Arc::new(RenderImage::new(vec![image::Frame::new(downscaled)]))
        });
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.insert(key, rendered.clone());
    rendered
}

// Outlined sidebar caption, in logical design units. Keep menu labels in
// selectable system type. The narrow title is drawn directly at any scale.
const CAPTION: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="70" height="18" viewBox="0 0 70 18">
<g fill="currentColor" fill-rule="evenodd">
<path d="M16.15 6.12h-3.4C12.22 4.01 10.8 2.9 8.48 2.9 5.17 2.9 3.3 5.28 3.3 8.72c0 3.5 1.97 5.82 5.18 5.82 2.29 0 3.75-1.11 4.36-3.28h3.42c-.69 4-3.53 6.15-7.84 6.15C3.32 17.41 0 13.95 0 8.72 0 3.56 3.36 0 8.48 0c4.22 0 7.12 2.32 7.67 6.12Z"/>
<path d="M23.68 4.74c3.77 0 6.29 2.54 6.29 6.34 0 3.78-2.52 6.33-6.29 6.33-3.71 0-6.26-2.55-6.26-6.33 0-3.8 2.55-6.34 6.26-6.34Zm0 2.59c-1.99 0-3.19 1.39-3.19 3.75s1.2 3.75 3.19 3.75c1.98 0 3.23-1.39 3.23-3.75s-1.25-3.75-3.23-3.75Z"/>
<path d="M40.95.26h3.04v16.87h-2.94V15.6c-.81 1.18-2.23 1.81-3.98 1.81-3.44 0-5.71-2.65-5.71-6.33 0-3.76 2.27-6.34 5.71-6.34 1.72 0 3.04.64 3.88 1.8ZM37.73 7.3c-2.03 0-3.29 1.49-3.29 3.78s1.26 3.77 3.29 3.77c2.06 0 3.33-1.48 3.33-3.77S39.79 7.3 37.73 7.3Z"/>
<path d="M57.93 11.92H48.9c.18 1.92 1.35 3.09 3.27 3.09 1.44 0 2.34-.52 2.75-1.59h2.94c-.67 2.5-2.64 3.99-5.77 3.99-3.85 0-6.3-2.54-6.3-6.32 0-3.7 2.5-6.35 6.2-6.35 3.62 0 5.98 2.52 5.98 6.27 0 .38-.02.66-.04.91Zm-9-2.15h6.01c-.22-1.63-1.31-2.67-2.99-2.67-1.62 0-2.74.91-3.02 2.67Z"/>
<path d="M58.59 5.02h3.46l2.27 3.64 2.34-3.64h3.32l-3.9 5.9L70 17.13h-3.4l-2.36-3.89-2.49 3.89h-3.37l4.1-6.19Z"/>
</g></svg>"#;
fn drawing(name: &str) -> Option<&'static str> {
    Some(match name {
        "history" => r#"<path d="M3.3 9.2A9.1 9.1 0 1 1 4.4 17M3 4v5.5h5.5M12 7.3v5l3.5 2.2"/>"#,
        "dot-link" => {
            r#"<path d="M6.7 4.1c2.5-3.2 7-3.4 9.4-.8 3.2-.3 5.6 2.7 5.1 5.4 2.2 2.6 1.3 6.4-1.2 7.9-.4 3.7-3.9 5.5-6.7 4.8-2.9 1.7-6.3.4-7.6-2.3-3.4-.7-4.6-4.1-3.3-6.9C.2 8.8 2.6 4.6 6.7 4.1Z"/><path d="M5.8 11.8h.45m3.5 0h.45m3.5 0h.45" stroke-width="2.25"/>"#
        }
        "folder" => {
            r#"<path d="M2.5 7V5.5a3 3 0 0 1 3-3h3.4c1.2 0 1.7.8 2.2 1.6l.5.75a2 2 0 0 0 1.75.9h5.15c1.75 0 3 1.3 3 3v9.5a3 3 0 0 1-3 3h-13a3 3 0 0 1-3-3V7Zm0 2.7h19" stroke-width="1.25"/>"#
        }
        "panel-left" => {
            r#"<rect x="3" y="4.5" width="18" height="15" rx="4" stroke-width="1.65"/><path d="M8.6 4.8v14.4" stroke-width="1.65"/>"#
        }
        "panel-right" => {
            r#"<rect x="2.5" y="4.75" width="19" height="14.5" rx="3.65"/><path d="M14.7 5.15v13.7"/>"#
        }
        "list-tree" => {
            r#"<circle cx="5.6" cy="6.5" r="3"/><circle cx="5.6" cy="17.5" r="3"/><path d="M13 6.5h8.5M13 17.5h8.5"/>"#
        }
        "list-filter" => r#"<path d="M2.5 6h19M6 12h12m-8.4 6h4.8"/>"#,
        "square-terminal" => {
            r#"<g stroke-width="1.35"><rect x="2.1" y="2.2" width="19.8" height="19.6" rx="4.7"/><path d="m7.6 9.2 2.75 2.8-2.75 2.8m5.6 0h3.4"/></g>"#
        }
        "square-pen" => {
            r#"<path d="M10.5 3.4H7.2a4 4 0 0 0-4 4V17a4 4 0 0 0 4 4h9.45a4 4 0 0 0 4-4v-3.2M9.1 14.8l.9-3.7 8.5-8.45a2.08 2.08 0 0 1 2.9 3L13 14l-3.9.8Z"/>"#
        }
        "restore-window" => r#"<path d="M7 7V4h13v13h-3M4 7h13v13H4z"/>"#,
        "minimize-2" => r#"<path d="M3 10h7V3m11 11h-7v7"/>"#,
        "maximize-2" => r#"<path d="M6.4 13.1v4.7h4.7m1.3-10.6h4.7v4.7"/>"#,
        "upload" => {
            r#"<path d="M12 14V3m-4.5 4.5L12 3l4.5 4.5M3.5 13v3.7a3.8 3.8 0 0 0 3.8 3.8h9.4a3.8 3.8 0 0 0 3.8-3.8V13"/>"#
        }
        "composer-add" => r#"<path d="M3.6 13.2h16.8M12 4.8v16.8" stroke-width="2.4"/>"#,
        "composer-mic" => {
            r#"<g stroke-width="1.78"><rect x="7.5" y="3.35" width="7.6" height="12.7" rx="3.8"/><path d="M4 14.5c1.3 6.2 13.4 6.2 14.6 0m-7.3 4.7v3.3"/></g>"#
        }
        "composer-shield" => {
            r#"<path d="M12 3.7c1.7 0 5.9 2 7.4 2.85.7.36 1 .97 1 1.78v4.3c0 4.9-3.7 8.3-7.25 9.45a3.55 3.55 0 0 1-2.3 0C7.3 20.93 3.6 17.53 3.6 12.63v-4.3c0-.81.3-1.42 1-1.78C6.1 5.7 10.3 3.7 12 3.7ZM12 9.4v4.9m0 3.25v.1" stroke-width="1.64"/>"#
        }
        "shield-alert" => {
            r#"<path d="m10.3 2.9-5 2.25c-1 .5-1.6 1-1.6 2.5v4.2c0 5.4 4.3 8.3 7.3 9.5a3.2 3.2 0 0 0 2 0c3-1.2 7.3-4.1 7.3-9.5v-4.2c0-1.5-.6-2-1.6-2.5l-5-2.25a4 4 0 0 0-3.4 0Z" fill="currentColor" fill-opacity=".12"/><path d="M12 8v5m0 2.6v.2"/>"#
        }
        "chevron-left" => r#"<path d="m14.5 6-6 6 6 6" stroke-width="1.65"/>"#,
        "chevron-right" => r#"<path d="m9.5 6 6 6-6 6" stroke-width="1.65"/>"#,
        "thread-pin" => {
            r#"<path d="m5.1 19 4.7-4.7m3.2 3.2-6.5-6.5 2-2 3 .2 4.4-4.4 3.3 3.3-4.4 4.4.2 3z" stroke-width="1.65"/>"#
        }
        "thread-pin-filled" => {
            r#"<path d="m5.1 19 4.7-4.7" stroke-width="1.65"/><path d="m13 17.5-6.5-6.5 2-2 3 .2 4.4-4.4 3.3 3.3-4.4 4.4.2 3z" fill="currentColor" stroke-width="1.65"/>"#
        }
        "pin-off" => {
            r#"<path d="M12 17v5M15 9.34V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H7.89M2 2l20 20M9 9v1.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h11" stroke-width="1.65"/>"#
        }
        "grip-vertical" => {
            r#"<circle cx="9" cy="6" r="1.2" fill="currentColor" stroke="none"/><circle cx="15" cy="6" r="1.2" fill="currentColor" stroke="none"/><circle cx="9" cy="12" r="1.2" fill="currentColor" stroke="none"/><circle cx="15" cy="12" r="1.2" fill="currentColor" stroke="none"/><circle cx="9" cy="18" r="1.2" fill="currentColor" stroke="none"/><circle cx="15" cy="18" r="1.2" fill="currentColor" stroke="none"/>"#
        }
        "bot" => {
            r#"<path d="M12 3v2.5M5.5 20.5c.8-3 3.2-4.5 6.5-4.5s5.7 1.5 6.5 4.5" stroke-width="1.65"/><rect x="6" y="5.5" width="12" height="8.5" rx="3" stroke-width="1.65"/><circle cx="9.8" cy="9.8" r="1.05" fill="currentColor" stroke="none"/><circle cx="14.2" cy="9.8" r="1.05" fill="currentColor" stroke="none"/>"#
        }
        "loader-circle" => {
            r#"<circle cx="12" cy="12" r="8.75" opacity=".26" stroke-width="2.6"/><path d="M12 3.25A8.75 8.75 0 0 1 20.75 12" stroke-width="2.6"/><path d="M20.75 12A8.75 8.75 0 0 1 12 20.75" stroke-width="2.6" opacity=".6"/>"#
        }
        "message-square" => {
            r#"<path d="M6 3.5h10A4 4 0 0 1 20 7.5v6a4 4 0 0 1-4 4h-1.5l-3.8 3.3a1.1 1.1 0 0 1-1.7-.9v-2.4H7a4 4 0 0 1-3.8-3M4 4l.8 2.2L7 7l-2.2.8L4 10l-.8-2.2L1 7l2.2-.8Z"/>"#
        }
        "mcp-badge" => {
            r#"<path fill="currentColor" stroke="none" fill-rule="evenodd" d="M6.8 2.2h10.4a2.9 2.9 0 0 1 2.9 2.9v16.1a.9.9 0 0 1-1.45.72L12 16.95l-6.65 4.97a.9.9 0 0 1-1.45-.72V5.1a2.9 2.9 0 0 1 2.9-2.9Zm5.2 4.1 1.32 2.68 2.96.43-2.14 2.08.5 2.94L12 13.04l-2.64 1.39.5-2.94-2.14-2.08 2.96-.43L12 6.3Z"/>"#
        }
        "sources-link" => {
            r#"<circle cx="7.5" cy="16.5" r="3.2"/><circle cx="16.5" cy="7.5" r="3.2"/><path d="m9.8 14.2 4.4-4.4"/>"#
        }
        "braces" => {
            r#"<path d="M8.5 4.5C6.8 4.5 6 5.4 6 7v3c0 1.1-.6 1.8-1.6 2 1 .2 1.6.9 1.6 2v3c0 1.6.8 2.5 2.5 2.5m7-15c1.7 0 2.5.9 2.5 2.5v3c0 1.1.6 1.8 1.6 2-1 .2-1.6.9-1.6 2v3c0 1.6-.8 2.5-2.5 2.5"/>"#
        }
        "plan-lightbulb" => {
            r#"<g transform="scale(1.5)" fill="currentColor" stroke="none"><path fill-rule="evenodd" clip-rule="evenodd" d="M8 3.80762C9.07134 3.80767 10.0951 4.15285 10.8574 4.83496C11.6273 5.52383 12.0976 6.52754 12.0977 7.76758C12.0977 9.01632 11.6209 9.87568 11.1914 10.5557C10.9702 10.9059 10.7891 11.169 10.6494 11.4443C10.5171 11.7054 10.4482 11.9312 10.4482 12.1641V12.7139C10.4482 13.4029 10.1861 13.9946 9.72559 14.4092C9.27069 14.8186 8.65733 15.0244 8 15.0244C7.34282 15.0244 6.73026 14.8184 6.27539 14.4092C5.81475 13.9946 5.55182 13.403 5.55176 12.7139V12.1641C5.55175 11.9312 5.48294 11.7054 5.35059 11.4443C5.21093 11.1689 5.02985 10.906 4.80859 10.5557C4.37912 9.87566 3.90332 9.01639 3.90332 7.76758C3.90335 6.52758 4.37279 5.52383 5.14258 4.83496C5.90494 4.15291 6.9287 3.80766 8 3.80762ZM6.60156 12.7139C6.60162 13.1236 6.75133 13.4253 6.97754 13.6289C7.2095 13.8375 7.55861 13.9746 8 13.9746C8.44132 13.9746 8.79051 13.8375 9.02246 13.6289C9.24859 13.4253 9.39838 13.1235 9.39844 12.7139V12.5527H6.60156V12.7139ZM8 4.8584C7.14816 4.85844 6.38548 5.13167 5.84277 5.61719C5.30758 6.09607 4.95315 6.80963 4.95312 7.76758C4.95312 8.71696 5.30144 9.36994 5.69629 9.99512C5.88705 10.2971 6.11776 10.6357 6.28711 10.9697C6.37163 11.1365 6.44704 11.3133 6.50293 11.502H9.49707C9.55297 11.3133 9.62839 11.1364 9.71289 10.9697C9.88222 10.6358 10.113 10.2971 10.3037 9.99512C10.6985 9.36997 11.0469 8.71691 11.0469 7.76758C11.0468 6.80969 10.6924 6.09607 10.1572 5.61719C9.61453 5.1317 8.8518 4.85845 8 4.8584Z"/><path d="M2 7.1416C2.28995 7.1416 2.52539 7.37704 2.52539 7.66699C2.52539 7.95694 2.28995 8.19238 2 8.19238H0.833008C0.543208 8.19221 0.308594 7.95683 0.308594 7.66699C0.308594 7.37715 0.543208 7.14178 0.833008 7.1416H2Z"/><path d="M15.167 7.1416C15.4568 7.14173 15.6924 7.37712 15.6924 7.66699C15.6924 7.95686 15.4568 8.19225 15.167 8.19238H14C13.7102 8.19221 13.4756 7.95683 13.4756 7.66699C13.4756 7.37715 13.7102 7.14178 14 7.1416H15.167Z"/><path d="M2.56348 2.22852C2.7685 2.0235 3.10161 2.02351 3.30664 2.22852L4.08203 3.00488C4.28706 3.20991 4.28706 3.54205 4.08203 3.74707C3.877 3.95208 3.54486 3.95209 3.33984 3.74707L2.56348 2.97168C2.35847 2.76666 2.35847 2.43354 2.56348 2.22852Z"/><path d="M12.6934 2.22852C12.8984 2.02351 13.2315 2.02354 13.4365 2.22852C13.6415 2.43354 13.6415 2.76665 13.4365 2.97168L12.6602 3.74805C12.4552 3.9525 12.1229 3.95249 11.918 3.74805C11.7129 3.54303 11.713 3.20991 11.918 3.00488L12.6934 2.22852Z"/><path d="M8 0.474609C8.28995 0.474609 8.52539 0.710051 8.52539 1V2.16699C8.52522 2.45679 8.28984 2.69141 8 2.69141C7.71016 2.69141 7.47479 2.45679 7.47461 2.16699V1C7.47461 0.710051 7.71005 0.474609 8 0.474609Z"/></g>"#
        }
        "goal-target" => {
            r#"<circle cx="12" cy="12" r="8.6" stroke-dasharray="3.2 2.4" stroke-width="1.55"/><circle cx="12" cy="12" r="4.6" stroke-width="1.55"/><circle cx="12" cy="12" r="1.4" fill="currentColor" stroke="none"/><path d="M16.2 7.8 19.6 4.4M16.8 4.4h2.8v2.8" stroke-width="1.5"/>"#
        }
        "sketch-squiggle" => {
            r#"<path d="M3.2 14.4c1.3-4.6 3.5-8.9 5.5-8.6 2 .3-.2 7.6 1.5 9.1 1.7 1.5 4.8-6.4 6.6-5.7 1.8.7-.6 6.8 1.4 7.3 1.2.3 2.1-1.3 2.8-2.8" stroke-width="2.05"/>"#
        }
        "circle-x-filled" => {
            r#"<path fill="currentColor" stroke="none" fill-rule="evenodd" d="M12 2.5a9.5 9.5 0 1 0 0 19 9.5 9.5 0 0 0 0-19Zm-3.1 6.4a.9.9 0 0 1 1.27 0L12 10.73l1.83-1.83a.9.9 0 1 1 1.27 1.27L13.27 12l1.83 1.83a.9.9 0 1 1-1.27 1.27L12 13.27l-1.83 1.83a.9.9 0 1 1-1.27-1.27L10.73 12 8.9 10.17a.9.9 0 0 1 0-1.27Z"/>"#
        }
        "skill-cube" => {
            r#"<path d="M12 2.8 4.2 7.3v9.4L12 21.2l7.8-4.5V7.3L12 2.8ZM4.2 7.3 12 11.8l7.8-4.5M12 11.8v9.4" stroke-width="1.55"/>"#
        }
        // Official Codex FileDocument (`F4O9`)
        "codex-file-document" => {
            r#"<path fill="currentColor" stroke="none" d="M3.5 15.7002V8.29981C3.5 7.47632 3.49898 6.79843 3.54395 6.24805C3.58988 5.686 3.68827 5.16891 3.93555 4.6836L4.08985 4.40821C4.47414 3.7817 5.02513 3.2711 5.6836 2.93555L5.86719 2.84962C6.29892 2.66443 6.7562 2.58414 7.24805 2.54395C7.79843 2.49898 8.47632 2.50001 9.29981 2.50001H13.5117C14.1979 2.50001 14.7043 2.49341 15.1914 2.61036L15.4941 2.6963C15.7926 2.79335 16.0794 2.92547 16.3477 3.08985L16.5049 3.19239C16.8652 3.44372 17.1889 3.7748 17.6133 4.19923L18.8008 5.38673L19.1426 5.7295C19.4613 6.05339 19.7139 6.3322 19.9102 6.65235L20.0645 6.92676C20.207 7.20655 20.3162 7.50257 20.3897 7.8086L20.4277 7.99317C20.5048 8.42563 20.5 8.88807 20.5 9.48829V15.7002C20.5 16.5237 20.501 17.2016 20.4561 17.752C20.4159 18.2438 20.3356 18.7011 20.1504 19.1328L20.0645 19.3164C19.7289 19.9749 19.2183 20.5259 18.5918 20.9102L18.3164 21.0645C17.8311 21.3117 17.314 21.4101 16.752 21.4561C16.2016 21.501 15.5237 21.5 14.7002 21.5H9.29981C8.47632 21.5 7.79843 21.501 7.24805 21.4561C6.7562 21.4159 6.29892 21.3356 5.86719 21.1504L5.6836 21.0645C5.02513 20.7289 4.47414 20.2183 4.08985 19.5918L3.93555 19.3164C3.68827 18.8311 3.58988 18.314 3.54395 17.752C3.49898 17.2016 3.5 16.5237 3.5 15.7002ZM13 13C13.5523 13 14 13.4477 14 14C14 14.5523 13.5523 15 13 15H9C8.44772 15 8 14.5523 8 14C8 13.4477 8.44772 13 9 13H13ZM15 9.00001C15.5523 9.00001 16 9.44772 16 10C16 10.5523 15.5523 11 15 11H9C8.44772 11 8 10.5523 8 10C8 9.44772 8.44772 9.00001 9 9.00001H15ZM5.5 15.7002C5.5 16.5566 5.50035 17.1388 5.53711 17.5889C5.57293 18.0273 5.63809 18.2518 5.71778 18.4082L5.79492 18.5459C5.98707 18.8592 6.26256 19.1145 6.5918 19.2822L6.72461 19.3389C6.87418 19.3924 7.08253 19.4361 7.41113 19.4629C7.86117 19.4997 8.44342 19.5 9.29981 19.5H14.7002C15.5566 19.5 16.1388 19.4997 16.5889 19.4629C17.0273 19.4271 17.2518 19.3619 17.4082 19.2822L17.5459 19.2051C17.8592 19.0129 18.1145 18.7374 18.2822 18.4082L18.3389 18.2754C18.3924 18.1258 18.436 17.9175 18.4629 17.5889C18.4997 17.1388 18.5 16.5566 18.5 15.7002V9.48829C18.5 8.9025 18.496 8.62789 18.4736 8.44141L18.4443 8.2754C18.4076 8.12258 18.3534 7.9747 18.2822 7.83497L18.2051 7.69727C18.1231 7.56363 18.0144 7.43719 17.7324 7.14942L17.3867 6.80079L16.1992 5.61329C15.7849 5.19901 15.5881 5.00666 15.4404 4.89063L15.3027 4.79493C15.1686 4.71275 15.0252 4.64619 14.876 4.59766L14.7246 4.55567C14.5212 4.50684 14.2931 4.50001 13.5117 4.50001H9.29981C8.44342 4.50001 7.86117 4.50036 7.41113 4.53712C7.08253 4.56396 6.87418 4.60763 6.72461 4.66114L6.5918 4.71778C6.26256 4.88555 5.98707 5.14086 5.79492 5.45411L5.71778 5.5918C5.63809 5.7482 5.57293 5.97272 5.53711 6.41114C5.50035 6.86118 5.5 7.44342 5.5 8.29981V15.7002Z"/>"#
        }
        // Official Codex FileCode (`wl2r`)
        "codex-file-code" => {
            r#"<path fill="currentColor" stroke="none" d="M14.4472 7.10558C14.9412 7.35257 15.1414 7.95324 14.8944 8.44722L10.8944 16.4472C10.6474 16.9412 10.0468 17.1414 9.55279 16.8944C9.05881 16.6474 8.85858 16.0468 9.10557 15.5528L13.1056 7.55279C13.3526 7.05881 13.9532 6.85859 14.4472 7.10558ZM6.6 7.20001C7.04183 7.53138 7.13137 8.15818 6.8 8.60001L4.25 12L6.8 15.4C7.13137 15.8418 7.04183 16.4686 6.6 16.8C6.15817 17.1314 5.53137 17.0418 5.2 16.6L2.2 12.6C1.93333 12.2444 1.93333 11.7556 2.2 11.4L5.2 7.40001C5.53137 6.95818 6.15817 6.86863 6.6 7.20001ZM17.4 7.20001C17.8418 6.86863 18.4686 6.95818 18.8 7.40001L21.8 11.4C22.0667 11.7556 22.0667 12.2444 21.8 12.6L18.8 16.6C18.4686 17.0418 17.8418 17.1314 17.4 16.8C16.9582 16.4686 16.8686 15.8418 17.2 15.4L19.75 12L17.2 8.60001C16.8686 8.15818 16.9582 7.53138 17.4 7.20001Z"/>"#
        }
        // Official Codex FileSpreadsheet (`FuGf`)
        "codex-file-spreadsheet" => {
            r#"<path fill="currentColor" stroke="none" fill-rule="evenodd" clip-rule="evenodd" d="M6 5C5.44772 5 5 5.44772 5 6V9H9V5H6ZM6 3C4.34315 3 3 4.34315 3 6V18C3 19.6569 4.34315 21 6 21H18C19.6569 21 21 19.6569 21 18V6C21 4.34315 19.6569 3 18 3H6ZM11 5V9H19V6C19 5.44771 18.5523 5 18 5H11ZM19 11H11V19H18C18.5523 19 19 18.5523 19 18V11ZM9 19V11H5V18C5.5 18.5523 5.44772 19 6 19H9Z"/>"#
        }
        // Official Codex FileImage (`jqma`)
        "codex-file-image" => {
            r#"<path fill="currentColor" stroke="none" d="M9.83357 5C9.0972 5 8.50024 5.59695 8.50024 6.33333C8.50024 7.06971 9.0972 7.66667 9.83357 7.66667C10.57 7.66667 11.1669 7.06971 11.1669 6.33333C11.1669 5.59695 10.57 5 9.83357 5ZM6.50024 6.33333C6.50024 4.49238 7.99263 3 9.83357 3C11.6745 3 13.1669 4.49238 13.1669 6.33333C13.1669 8.17428 11.6745 9.66667 9.83357 9.66667C7.99263 9.66667 6.50024 8.17428 6.50024 6.33333ZM13.3793 11.4215C14.3771 9.89157 16.6253 9.91327 17.5933 11.4622L20.6857 16.41C21.9346 18.4081 20.4981 21 18.1417 21H5.78797C3.24001 21 1.85205 18.0244 3.4894 16.0722L6.21761 12.8193C7.13833 11.7215 8.79145 11.6206 9.83889 12.5982L11.3452 14.0041C11.4587 14.11 11.6403 14.0879 11.7252 13.9579L13.3793 11.4215ZM15.8973 12.5222C15.7037 12.2124 15.2541 12.208 15.0545 12.514L13.4004 15.0504C12.6369 16.221 11.0022 16.4197 9.98054 15.4662L8.47425 14.0603C8.26476 13.8648 7.93414 13.885 7.75 14.1045L5.02178 17.3574C4.476 18.0081 4.93866 19 5.78797 19H18.1417C18.9272 19 19.406 18.136 18.9897 17.47L15.8973 12.5222Z"/>"#
        }
        // Official Codex FileZip (`dsEC`)
        "codex-file-zip" => {
            r#"<path fill="currentColor" stroke="none" d="M8.99991 3C8.99991 2.44772 9.44762 2 9.99991 2H13.9999C14.5522 2 14.9999 2.44772 14.9999 3C14.9999 3.55228 14.5522 4 13.9999 4H9.99991C9.44762 4 8.99991 3.55228 8.99991 3ZM8.99991 7C8.99991 6.44772 9.44762 6 9.99991 6H13.9999C14.5522 6 14.9999 6.44772 14.9999 7C14.9999 7.55228 14.5522 8 13.9999 8H9.99991C9.44762 8 8.99991 7.55228 8.99991 7ZM8.99991 11C8.99991 10.4477 9.44762 10 9.99991 10H13.9999C14.5522 10 14.9999 10.4477 14.9999 11C14.9999 11.5523 14.5522 12 13.9999 12H9.99991C9.44762 12 8.99991 11.5523 8.99991 11ZM9.05123 14.6838C9.18734 14.2754 9.56948 14 9.99991 14H13.9999C14.4303 14 14.8125 14.2754 14.9486 14.6838L16.0711 18.0513C16.7186 19.9939 15.2727 22 13.2251 22H10.7748C8.72709 22 7.28118 19.9939 7.92871 18.0513L9.05123 14.6838ZM10.7207 16L9.82608 18.6838C9.61023 19.3313 10.0922 20 10.7748 20H13.2251C13.9076 20 14.3896 19.3313 14.1737 18.6838L13.2791 16H10.7207Z"/>"#
        }
        // Official Codex Folder (`moRt`, 20x20 -> 24x24)
        "codex-folder" => {
            r#"<g transform="scale(1.2)" fill="currentColor" stroke="none"><path fill-rule="evenodd" clip-rule="evenodd" d="M1.66669 5C1.66669 3.61929 2.78598 2.5 4.16669 2.5H7.643C8.30604 2.5 8.94192 2.76339 9.41077 3.23223L10.1011 3.92259C10.2574 4.07887 10.4694 4.16667 10.6904 4.16667H15.8334C17.2141 4.16667 18.3334 5.28595 18.3334 6.66667V15C18.3334 16.3807 17.2141 17.5 15.8334 17.5H4.16669C2.78598 17.5 1.66669 16.3807 1.66669 15V5ZM4.16669 4.16667C3.70645 4.16667 3.33335 4.53976 3.33335 5V8.33333H16.6667V6.66667C16.6667 6.20643 16.2936 5.83333 15.8334 5.83333H10.6904C10.0273 5.83333 9.39145 5.56994 8.92261 5.1011L8.23225 4.41074C8.07597 4.25446 7.86401 4.16667 7.643 4.16667H4.16669ZM16.6667 10H3.33335V15C3.33335 15.4602 3.70645 15.8333 4.16669 15.8333H15.8334C16.2936 15.8333 16.6667 15.4602 16.6667 15V10Z"/></g>"#
        }
        // Official Codex FileAudio (`QmvB`)
        "codex-file-audio" => {
            r#"<path fill="currentColor" stroke="none" d="M8 5C8.55228 5 9 5.44772 9 6V18C9 18.5523 8.55228 19 8 19C7.44772 19 7 18.5523 7 18V6C7 5.44772 7.44772 5 8 5ZM16 7C16.5523 7 17 7.44772 17 8V16C17 16.5523 16.5523 17 16 17C15.4477 17 15 16.5523 15 16V8C15 7.44772 15.4477 7 16 7ZM12 8.5C12.5523 8.5 13 8.94772 13 9.5V14.5C13 15.0523 12.5523 15.5 12 15.5C11.4477 15.5 11 15.0523 11 14.5V9.5C11 8.94772 11.4477 8.5 12 8.5ZM4 9.5C4.55228 9.5 5 9.94772 5 10.5V13.5C5 14.0523 4.55228 14.5 4 14.5C3.44772 14.5 3 14.0523 3 13.5V10.5C3 9.94772 3.44772 9.5 4 9.5ZM20 9.5C20.5523 9.5 21 9.94772 21 10.5V13.5C21 14.0523 20.5523 14.5 20 14.5C19.4477 14.5 19 14.0523 19 13.5V10.5C19 9.94772 19.4477 9.5 20 9.5Z"/>"#
        }
        // Official VS Code ribbon icon (monochrome currentColor, 24x24)
        "vscode" => {
            r#"<path fill="currentColor" stroke="none" d="M23.15 2.587L18.21.21a1.494 1.494 0 0 0-1.705.29l-9.46 8.63-4.12-3.128a.999.999 0 0 0-1.276.057L.327 7.261A1 1 0 0 0 .326 8.74L3.899 12 .326 15.26a1 1 0 0 0 .001 1.479L1.65 17.94a.999.999 0 0 0 1.276.057l4.12-3.128 9.46 8.63a1.492 1.492 0 0 0 1.704.29l4.942-2.377A1.5 1.5 0 0 0 24 20.06V3.939a1.5 1.5 0 0 0-.85-1.352zm-5.146 14.861L10.826 12l7.178-5.448v10.896z"/>"#
        }
        // Official Codex File (`e7MQ`)
        "codex-file-generic" => {
            r#"<path fill="currentColor" stroke="none" fill-rule="evenodd" clip-rule="evenodd" d="M7 2a3 3 0 0 0-3 3v14a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3V8.828a3 3 0 0 0-.879-2.12l-3.828-3.83A3 3 0 0 0 13.172 2H7Zm5 2H7a1 1 0 0 0-1 1v14a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1v-9h-3a3 3 0 0 1-3-3V4Zm5.586 4H15a1 1 0 0 1-1-1V4.414L17.586 8Z"/>"#
        }
        _ => return None,
    })
}
impl AssetSource for Icons {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        if path == "codex-caption.svg" {
            return Ok(Some(Cow::Borrowed(CAPTION.as_bytes())));
        }
        if let Some(name) = path
            .strip_prefix("icons/")
            .and_then(|p| p.strip_suffix(".svg"))
        {
            if let Some(rest) = name.strip_prefix("agent-emblem-")
                && let Some((index, mode)) = rest.rsplit_once('-')
                && let Ok(index) = index.parse::<usize>()
                && matches!(mode, "dark" | "light")
                && let Some(markup) = agent_emblem(index, mode == "light")
            {
                return Ok(Some(Cow::Owned(markup.into_bytes())));
            }
            if let Some(body) = drawing(name) {
                let markup = format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
                );
                return Ok(Some(Cow::Owned(markup.into_bytes())));
            }
            if let Some(bytes) = gpui_kit_assets::AllAssets.load(path)? {
                if let Ok(source) = std::str::from_utf8(&bytes) {
                    let width = match name {
                        "x" | "square" | "minus" => "1.45",
                        "plus" | "mic" | "infinity" => "2.15",
                        "search" => "1.45",
                        _ => "1.65",
                    };
                    let source =
                        source.replace("stroke-width=\"2\"", &format!("stroke-width=\"{width}\""));
                    return Ok(Some(Cow::Owned(source.into_bytes())));
                }
                return Ok(Some(bytes));
            }
        }
        gpui_kit_assets::AllAssets.load(path)
    }
    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        let mut list = gpui_kit_assets::AllAssets.list(path)?;
        for name in ["icons/dot-link.svg", "icons/history.svg"] {
            if name.starts_with(path) {
                list.push(name.into())
            }
        }
        Ok(list)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AGENT_EMBLEM_COUNT, EMBLEM_PNG_DARK, Icons, agent_emblem_image,
        downscale_premultiplied_bgra,
    };
    use gpui::AssetSource;

    #[test]
    fn vscode_icon_loads_ribbon_vector() {
        let bytes = Icons
            .load("icons/vscode.svg")
            .expect("asset load succeeds")
            .expect("vscode icon exists");
        let svg = std::str::from_utf8(&bytes).expect("valid utf-8 svg");
        assert!(svg.contains("M23.15 2.587"));
        assert!(svg.contains("fill=\"currentColor\""));
    }

    #[test]
    fn loads_all_polychrome_agent_emblems() {
        for index in 0..AGENT_EMBLEM_COUNT {
            for mode in ["dark", "light"] {
                let path = format!("icons/agent-emblem-{index}-{mode}.svg");
                let bytes = Icons
                    .load(&path)
                    .expect("asset load succeeds")
                    .expect("emblem exists");
                let svg = std::str::from_utf8(&bytes).expect("valid utf-8 svg");
                assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"));
                assert!(svg.contains("<linearGradient"));
                assert!(svg.contains("width=\"48\""));
            }
        }
    }

    #[test]
    fn emblems_have_uniform_optical_diameter_and_smooth_supersampling() {
        let mut widths = Vec::with_capacity(AGENT_EMBLEM_COUNT);
        let mut heights = Vec::with_capacity(AGENT_EMBLEM_COUNT);
        for (index, bytes) in EMBLEM_PNG_DARK.iter().enumerate() {
            let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
                .expect("valid embedded png")
                .into_rgba8();
            assert_eq!(img.dimensions(), (96, 96));
            let (mut min_x, mut max_x, mut min_y, mut max_y) = (96u32, 0u32, 96u32, 0u32);
            for (x, y, px) in img.enumerate_pixels() {
                if px.0[3] >= 24 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
            let w = max_x + 1 - min_x;
            let h = max_y + 1 - min_y;
            assert!(
                (80..=92).contains(&w) && (78..=92).contains(&h),
                "emblem {index} optical box {w}x{h} out of uniform [80..92]x[78..92] range"
            );
            widths.push(w);
            heights.push(h);

            let down = downscale_premultiplied_bgra(&img, 15);
            assert_eq!(down.dimensions(), (15, 15));
            let aa_pixels = down
                .pixels()
                .filter(|p| p.0[3] > 0 && p.0[3] < 255)
                .count();
            assert!(
                aa_pixels >= 12,
                "emblem {index} at 15px lacks anti-aliased edge coverage ({aa_pixels})"
            );
            let rendered = agent_emblem_image(index, false, 22);
            assert_eq!(rendered.size(0), gpui::size(gpui::DevicePixels(22), gpui::DevicePixels(22)));
        }
        let max_w = *widths.iter().max().unwrap();
        let min_w = *widths.iter().min().unwrap();
        assert!(
            max_w - min_w <= 10,
            "emblem width spread too wide: min={min_w}, max={max_w}"
        );

        let viz = super::visualize_icon_image(20);
        assert_eq!(viz.size(0), gpui::size(gpui::DevicePixels(20), gpui::DevicePixels(20)));
        for kind in [
            super::FileIconKind::Pdf,
            super::FileIconKind::Pptx,
            super::FileIconKind::Docx,
            super::FileIconKind::Xlsx,
            super::FileIconKind::Python,
            super::FileIconKind::Cpp,
            super::FileIconKind::C,
            super::FileIconKind::Rust,
            super::FileIconKind::Js,
            super::FileIconKind::Ts,
            super::FileIconKind::Html,
            super::FileIconKind::Css,
            super::FileIconKind::Php,
            super::FileIconKind::Json,
            super::FileIconKind::Markdown,
        ] {
            let fi = super::file_icon_image(kind, 26);
            assert_eq!(fi.size(0), gpui::size(gpui::DevicePixels(26), gpui::DevicePixels(26)));
        }
        assert!(super::raster_icon_image("Z:/nonexistent/plugin_icon.png", 20).is_none());
    }
}
