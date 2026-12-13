//! Page-local annotations are held in memory until the user adds them to a draft.
//! Positions are normalized against the actual snapshot, independent of DPI,
//! letterboxing and subsequent pane resizing. No injected script is required.
use image::{
    ImageEncoder, ImageFormat, Rgba, RgbaImage,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};
use url::Url;
pub const MAX_MARKS: usize = 24;
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Region {
    pub x: f32,
    pub y: f32,
    pub right: f32,
    pub bottom: f32,
}
impl Region {
    pub fn between(a: (f32, f32), b: (f32, f32), size: (f32, f32)) -> Self {
        let (x, y) = (a.0.clamp(0., 1.), a.1.clamp(0., 1.));
        let (u, v) = (b.0.clamp(0., 1.), b.1.clamp(0., 1.));
        if (x - u).abs() * size.0 < 4. || (y - v).abs() * size.1 < 4. {
            Self {
                x,
                y,
                right: x,
                bottom: y,
            }
        } else {
            Self {
                x: x.min(u),
                y: y.min(v),
                right: x.max(u),
                bottom: y.max(v),
            }
        }
    }
    pub fn point(&self) -> bool {
        self.x == self.right && self.y == self.bottom
    }
    fn pixels(self, w: u32, h: u32) -> [u32; 4] {
        let scale = |v: f32, n: u32| ((v * n as f32).round() as u32).min(n.saturating_sub(1));
        [
            scale(self.x, w),
            scale(self.y, h),
            scale(self.right, w),
            scale(self.bottom, h),
        ]
    }
}
#[derive(Debug, Clone)]
pub struct Note {
    pub area: Region,
    pub text: String,
}
pub fn dimensions(data: &[u8]) -> Option<(u32, u32)> {
    if data.len() < 24 || !data.starts_with(b"\x89PNG\r\n\x1a\n") || &data[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(data[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(data[20..24].try_into().ok()?);
    ((1..=16384).contains(&w) && (1..=16384).contains(&h) && w * h <= 32_000_000).then_some((w, h))
}
pub fn describe(url: &str, size: (u32, u32), notes: &[Note]) -> Option<String> {
    use std::fmt::Write;
    if !super::allowed(url) || notes.is_empty() || notes.len() > MAX_MARKS {
        return None;
    }
    let mut url = Url::parse(url).ok()?;
    url.set_query(None);
    url.set_fragment(None);
    let (w, h) = size;
    let mut text = format!("Comments on {url} ({w} × {h} px, measured from the top left)");
    for (i, n) in notes.iter().enumerate() {
        let [x, y, r, b] = n.area.pixels(w, h);
        let location = if n.area.point() {
            format!("at ({x}, {y})")
        } else {
            format!("from ({x}, {y}) to ({r}, {b})")
        };
        let _ = write!(text, "\n{}. {}  {}", i + 1, location, n.text.trim());
    }
    Some(text)
}
// A small raster font keeps the pins legible on any background in the PNG
// given to the model, without relying on an installed Windows font.
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 1, 1, 1],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];
const BLUE: Rgba<u8> = Rgba([36, 105, 233, 255]);
const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
fn badge(img: &mut RgbaImage, x: i32, y: i32, n: usize, scale: i32) {
    let r = 6 * scale;
    let x = x.clamp(r, (img.width() as i32 - r - 1).max(r));
    let y = y.clamp(r, (img.height() as i32 - r - 1).max(r));
    for j in -r..=r {
        for i in -r..=r {
            let d = i * i + j * j;
            if d > r * r {
                continue;
            }
            if let Some(p) = img.get_pixel_mut_checked((x + i) as u32, (y + j) as u32) {
                *p = if d > (r - scale + 1).pow(2) {
                    WHITE
                } else {
                    BLUE
                };
            }
        }
    }
    let digits = n.to_string();
    let left = x - ((digits.len() as i32 * 4 - 1) * scale) / 2;
    for (idx, ch) in digits.bytes().enumerate() {
        for (j, bits) in DIGITS[(ch - b'0') as usize].iter().enumerate() {
            for i in 0..3 {
                if bits & (4 >> i) == 0 {
                    continue;
                }
                for a in 0..scale {
                    for b in 0..scale {
                        let px = left + (idx as i32 * 4 + i) * scale + a;
                        let py = y - (5 * scale) / 2 + j as i32 * scale + b;
                        if let Some(p) = img.get_pixel_mut_checked(px as u32, py as u32) {
                            *p = WHITE
                        }
                    }
                }
            }
        }
    }
}
pub fn draw(data: &[u8], notes: &[Note]) -> Result<Vec<u8>, String> {
    let Some((w, h)) = dimensions(data) else {
        return Err("Invalid page snapshot.".into());
    };
    if notes.is_empty() || notes.len() > MAX_MARKS {
        return Err("Choose an area to annotate.".into());
    }
    let mut img = image::load_from_memory_with_format(data, ImageFormat::Png)
        .map_err(|e| e.to_string())?
        .into_rgba8();
    if img.dimensions() != (w, h) {
        return Err("Snapshot dimensions changed.".into());
    }
    let scale = (w.min(h) / 530).clamp(2, 5);
    for n in notes {
        if n.area.point() {
            continue;
        }
        let [x, y, r, b] = n.area.pixels(w, h);
        for k in 0..=scale {
            let left = x.saturating_sub(k);
            let top = y.saturating_sub(k);
            let right = (r + k).min(w - 1);
            let bottom = (b + k).min(h - 1);
            let edge = if k == scale { WHITE } else { BLUE };
            for i in left..=right {
                img.put_pixel(i, top, edge);
                img.put_pixel(i, bottom, edge)
            }
            for j in top..=bottom {
                img.put_pixel(left, j, edge);
                img.put_pixel(right, j, edge)
            }
        }
    }
    for (i, n) in notes.iter().enumerate() {
        let [x, y, ..] = n.area.pixels(w, h);
        badge(&mut img, x as i32, y as i32, i + 1, scale as i32)
    }
    let mut out = vec![];
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub)
        .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_pixels_and_normalizes_drag_across_scales() {
        let r = Region::between((0.82, 0.75), (0.28, 0.25), (500., 400.));
        assert_eq!(r.pixels(1000, 800), [280, 200, 820, 600]);
        let p = Region::between((0.9, 0.9), (0.9001, 0.9001), (500., 400.));
        assert!(p.point());
        let notes = [
            Note {
                area: r,
                text: "Align the header".into(),
            },
            Note {
                area: p,
                text: "Move this".into(),
            },
        ];
        let desc = describe(
            "https://example.org/a?filter=private#item",
            (1000, 800),
            &notes,
        )
        .unwrap();
        assert!(
            desc.contains("1. from (280, 200) to (820, 600)")
                && desc.contains("2. at (900, 720)")
                && !desc.contains("private")
                && !desc.contains("#item")
        );
        let mut png = Vec::new();
        PngEncoder::new(&mut png)
            .write_image(
                &vec![0x66; 400 * 300 * 4],
                400,
                300,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        let marked = draw(&png, &notes).unwrap();
        let out = image::load_from_memory(&marked).unwrap().into_rgba8();
        assert_eq!(out.get_pixel(112, 100), &BLUE);
        assert_eq!(out.get_pixel(170, 150), &Rgba([0x66; 4]));
        assert_eq!(out.get_pixel(370, 270), &BLUE);
        assert!(draw(&[], &notes).is_err());
        assert!(describe("https://user@site.invalid/", (100, 100), &notes).is_none());
    }
    #[test]
    fn clipping_and_truncated_data_are_handled() {
        let r = Region::between((-1., 2.), (4., -2.), (500., 400.));
        assert_eq!(r.pixels(100, 50), [0, 0, 99, 49]);
        assert_eq!(dimensions(b"\x89PNG\r\n\x1a\n"), None);
        let n = Note {
            area: r,
            text: "Edge".into(),
        };
        for s in [1, 10, 24, 50] {
            let mut png = Vec::new();
            PngEncoder::new(&mut png)
                .write_image(
                    &vec![0xff; s * s * 4],
                    s as u32,
                    s as u32,
                    image::ExtendedColorType::Rgba8,
                )
                .unwrap();
            let out = draw(&png, std::slice::from_ref(&n)).unwrap();
            assert_eq!(dimensions(&out), Some((s as u32, s as u32)));
        }
    }
}
