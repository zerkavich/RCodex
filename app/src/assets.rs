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

/// Area-averaged premultiplied-alpha downscale from the 4x+ supersampled 96x96 master
/// to exact device pixels, outputting GPUI's straight BGRA pixel layout with zero edge halos.
fn downscale_premultiplied_bgra(src: &image::RgbaImage, dst_px: u32) -> image::RgbaImage {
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
        "pin-off" => {
            r#"<path d="M12 17v5M15 9.34V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H7.89M2 2l20 20M9 9v1.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h11" stroke-width="1.65"/>"#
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
        assert!(super::raster_icon_image("Z:/nonexistent/plugin_icon.png", 20).is_none());
    }
}
