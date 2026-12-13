//! Windows browser features. The COM objects and all streams stay on the tab's STA.
use super::*;
use webview2_com::{
    CapturePreviewCompletedHandler, FaviconChangedEventHandler, GetFaviconCompletedHandler,
    Microsoft::Web::WebView2::Win32::*,
};
use windows::{
    Win32::{
        System::Com::{IStream, STREAM_SEEK_END, STREAM_SEEK_SET},
        UI::Shell::SHCreateMemStream,
    },
    core::Interface,
};
use wry::WebViewExtWindows as _;

fn read_png(stream: &IStream, max: usize) -> anyhow::Result<Vec<u8>> {
    let mut size = 0;
    // SAFETY: the stream is owned by this STA, and the destination is allocated
    // for exactly the number of bytes requested in each synchronous call.
    unsafe {
        stream.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
        anyhow::ensure!((24..=max as u64).contains(&size), "Invalid image size");
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut bytes = vec![0u8; size as usize];
        let mut pos = 0;
        while pos < bytes.len() {
            let mut count = 0;
            let remaining = &mut bytes[pos..];
            stream
                .Read(
                    remaining.as_mut_ptr().cast(),
                    remaining.len() as u32,
                    Some(&mut count),
                )
                .ok()?;
            anyhow::ensure!(
                count > 0 && count as usize <= remaining.len(),
                "Incomplete image"
            );
            pos += count as usize;
        }
        anyhow::ensure!(
            bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            "Browser returned an unsupported image"
        );
        Ok(bytes)
    }
}

pub(super) fn capture(
    web: &wry::WebView,
    id: u64,
    token: String,
    events: Sender<WebEvent>,
) -> anyhow::Result<()> {
    unsafe {
        let stream = SHCreateMemStream(None)
            .ok_or_else(|| anyhow::anyhow!("Unable to allocate image buffer"))?;
        let reader = stream.clone();
        let callback = CapturePreviewCompletedHandler::create(Box::new(move |result| {
            let bitmap = result
                .map_err(|e| e.to_string())
                .and_then(|()| read_png(&reader, 32 * 1024 * 1024).map_err(|e| e.to_string()));
            let _ = events.try_send(WebEvent::PageImage(id, token, bitmap));
            Ok(())
        }));
        web.webview().CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
            &stream,
            &callback,
        )?;
    }
    Ok(())
}
pub(super) fn listen_icon(web: &wry::WebView, id: u64, events: Sender<WebEvent>) -> Option<i64> {
    unsafe {
        let v15 = web.webview().cast::<ICoreWebView2_15>().ok()?;
        let callback = FaviconChangedEventHandler::create(Box::new(move |source, _| {
            if let Some(view) = source
                && let Ok(view) = view.cast::<ICoreWebView2_15>()
            {
                let mut ptr = windows::core::PWSTR::null();
                view.Source(&mut ptr)?;
                let url = webview2_com::take_pwstr(ptr);
                let tx = events.clone();
                let done = GetFaviconCompletedHandler::create(Box::new(move |result, stream| {
                    if result.is_ok()
                        && let Some(stream) = stream
                        && let Ok(bytes) = read_png(&stream, 384 * 1024)
                    {
                        let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
                        let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
                        if (1..=512).contains(&w) && (1..=512).contains(&h) {
                            let _ = tx.try_send(WebEvent::Favicon(id, url, bytes));
                        }
                    }
                    Ok(())
                }));
                let _ = view.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &done);
            }
            Ok(())
        }));
        let mut token = 0;
        v15.add_FaviconChanged(&callback, &mut token)
            .ok()
            .map(|_| token)
    }
}
pub(super) fn stop_icon(web: &wry::WebView, token: i64) {
    if let Ok(view) = web.webview().cast::<ICoreWebView2_15>() {
        unsafe {
            let _ = view.remove_FaviconChanged(token);
        }
    }
}
