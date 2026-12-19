//! Generated output and inline chat images. Only self-contained raster data
//! is decoded. A string that names a URL or an attachment ID is never fetched.
use super::*;
use anyhow::{Context, Result, bail, ensure};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
};
use gpui::{Image, ImageFormat};
use std::{
    io::{Cursor, Read},
    sync::Arc,
};

const MAX_WIRE: usize = 16 * 1024 * 1024;
const MAX_RASTER: usize = 32 * 1024 * 1024;
const MAX_PIXELS: u64 = 24_000_000;
#[derive(Clone)]
pub enum Picture {
    Local(String),
    Inline(Arc<Image>, u32, u32),
}
impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Local(path) => f.debug_tuple("Path").field(path).finish(),
            Self::Inline(_, w, h) => f.debug_tuple("Image").field(w).field(h).finish(),
        }
    }
}
pub fn previewable(path: &str) -> bool {
    let p = Path::new(path);
    p.is_absolute()
        && !path.starts_with(['\\', '/'])
        && p.extension().and_then(|ext| ext.to_str()).is_some_and(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
            )
        })
}
pub fn extension(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Webp => "webp",
        ImageFormat::Gif => "gif",
        ImageFormat::Bmp => "bmp",
        _ => "png",
    }
}
fn raster(bytes: Vec<u8>, allow_animation: bool) -> Result<(Arc<Image>, u32, u32)> {
    ensure!(
        bytes.len() <= MAX_RASTER,
        "This image is larger than 32 MB."
    );
    let format = image::guess_format(&bytes).context("Unrecognized image type")?;
    let gp_format = match format {
        image::ImageFormat::Png => ImageFormat::Png,
        image::ImageFormat::Jpeg => ImageFormat::Jpeg,
        image::ImageFormat::WebP
            if allow_animation
                || bytes.get(12..16) != Some(b"VP8X")
                || bytes.get(20).is_some_and(|x| x & 2 == 0) =>
        {
            ImageFormat::Webp
        }
        image::ImageFormat::Gif if allow_animation => ImageFormat::Gif,
        image::ImageFormat::Bmp if allow_animation => ImageFormat::Bmp,
        _ => bail!("This image format is unavailable."),
    };
    let (width, height) =
        image::ImageReader::with_format(Cursor::new(&bytes), format).into_dimensions()?;
    ensure!(
        width > 0 && height > 0 && u64::from(width) * u64::from(height) <= MAX_PIXELS,
        "Image dimensions exceed the preview limit."
    );
    Ok((Arc::new(Image::from_bytes(gp_format, bytes)), width, height))
}
impl Picture {
    pub fn inline(source: &str, allow_raw: bool) -> Option<Self> {
        if source.len() > MAX_WIRE || source.len() < 24 {
            return None;
        }
        let data = if let Some(rest) = source.strip_prefix("data:image/") {
            let (fmt, data) = rest.split_once(";base64,")?;
            if !matches!(fmt, "png" | "jpeg" | "jpg" | "webp") {
                return None;
            }
            data
        } else if allow_raw {
            source
        } else {
            return None;
        };
        let bytes = STANDARD
            .decode(data)
            .or_else(|_| STANDARD_NO_PAD.decode(data))
            .ok()?;
        let (img, w, h) = raster(bytes, false).ok()?;
        Some(Self::Inline(img, w, h))
    }
    pub fn path(&self) -> Option<&str> {
        if let Self::Local(p) = self {
            Some(p)
        } else {
            None
        }
    }
    pub fn label(&self) -> String {
        match self {
            Self::Local(p) => file_name(p),
            Self::Inline(_, w, h) => format!("{w} × {h}"),
        }
    }
    pub fn read(&self) -> Result<Arc<Image>> {
        match self {
            Self::Inline(img, ..) => Ok(img.clone()),
            Self::Local(p) => {
                let (image, ..) = read_local(Path::new(p), true)?;
                Ok(image)
            }
        }
    }
    pub fn read_local_preview(path: &Path) -> Result<Self> {
        let (image, w, h) = read_local(path, true)?;
        Ok(Self::Inline(image, w, h))
    }
}
fn read_local(path: &Path, allow_animation: bool) -> Result<(Arc<Image>, u32, u32)> {
    ensure!(
        previewable(&path.to_string_lossy()),
        "Choose a local image."
    );
    let mut bytes = Vec::new();
    crate::workspace::links::open_local_preview(path)?
        .take(MAX_RASTER as u64 + 1)
        .read_to_end(&mut bytes)?;
    raster(bytes, allow_animation)
}
impl Message {
    pub(super) fn generated(&mut self, item: &Value) {
        if !item["failure"].is_null()
            || matches!(s(item, "status"), "failed" | "canceled" | "cancelled")
        {
            self.failed = true;
            self.running = false;
            self.text = "Image generation failed".into();
            self.detail = one_line(s(&item["failure"], "message"), 400);
            return;
        }
        if matches!(s(item, "status"), "in_progress" | "generating" | "queued") || self.running {
            self.running = true;
            self.text = "Generating image".into();
            return;
        }
        self.text = "Generated an image".into();
        let path = s(item, "savedPath");
        if previewable(path) {
            self.images.push(Picture::Local(path.into()));
            self.detail = path.into();
        } else if let Some(image) = Picture::inline(s(item, "result"), true) {
            self.images.push(image);
            self.detail = one_line(s(item, "revisedPrompt"), 1400)
        } else {
            self.detail = if item["fileId"].is_string() {
                "This image is stored by Codex. Its preview is unavailable here.".into()
            } else {
                "No supported image was returned.".into()
            }
        }
    }
}
#[cfg(any(test, debug_assertions))]
pub fn tiny_png() -> Vec<u8> {
    let mut out = Cursor::new(vec![]);
    image::RgbaImage::new(12, 6)
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn inline_images_do_not_resolve_links_or_write_to_disk() {
        let original = tiny_png();
        let encoded = STANDARD.encode(&original);
        let data = format!("data:image/png;base64,{encoded}");
        let user=Message::parse(&json!({"id":"1","type":"userMessage","content":[{"type":"image","url":data},{"type":"image","url":"https://remote.test/path.png"}]})).unwrap();
        assert_eq!(user.images.len(), 1);
        assert_eq!(user.images[0].label(), "12 × 6");
        assert_eq!(user.images[0].read().unwrap().bytes, original);
        for bad in [
            "file:///D:/secret.png",
            "https://example.org/a.png",
            "data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=",
            "data:image/png;base64,INVALIDINVALID",
        ] {
            assert!(Picture::inline(bad, false).is_none())
        }
        let image = Message::parse(
            &json!({"id":"2","type":"imageGeneration","status":"completed","result":encoded}),
        )
        .unwrap();
        assert_eq!(image.images.len(), 1);
        assert!(image.images[0].path().is_none());
        assert_eq!(timeline_runs(&[image], 0, false).len(), 1)
    }
    #[test]
    fn generation_states_and_unresolved_file_ids() {
        let gen_image = |state: &str| {
            Message::parse(
                &json!({"type":"imageGeneration","id":"q","status":state,"fileId":"file-example"}),
            )
            .unwrap()
        };
        assert!(gen_image("in_progress").running);
        assert!(gen_image("failed").failed);
        let stored = gen_image("completed");
        assert!(stored.detail.contains("unavailable"));
        assert!(stored.images.is_empty());
        assert!(!previewable(r"\\example\shared\example.png"))
    }
}
