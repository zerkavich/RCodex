//! Active background window discovery and live appshot capture (`Attach <App>`),
//! matching official Codex Desktop's `+` menu appshot action.
use gpui::RenderImage;
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};

#[derive(Clone)]
pub(super) struct AppshotTarget {
    pub hwnd: isize,
    pub name: String,
    pub icon: Option<Arc<RenderImage>>,
    pub large_icon: Option<Arc<RenderImage>>,
}

/// Friendly app display name matching official Codex's `Attach {appName}` behavior:
/// Explorer folder windows keep their folder title (e.g. `Windows Software Development Kit`),
/// while apps use their clean brand/product name (e.g. `Antigravity`, `Visual Studio Code`).
pub(crate) fn friendly_app_name(exe_stem: &str, title: &str) -> String {
    let lower = exe_stem.to_ascii_lowercase();
    match lower.as_str() {
        "explorer" => {
            let trimmed = title.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
            "File Explorer".to_owned()
        }
        "antigravity" => "Antigravity".to_owned(),
        "code" => "Visual Studio Code".to_owned(),
        "code - insiders" => "VS Code Insiders".to_owned(),
        "chrome" => "Google Chrome".to_owned(),
        "msedge" => "Microsoft Edge".to_owned(),
        "firefox" => "Firefox".to_owned(),
        "brave" => "Brave".to_owned(),
        "discord" => "Discord".to_owned(),
        "telegram" => "Telegram".to_owned(),
        "windowsterminal" => "Terminal".to_owned(),
        "notepad" => "Notepad".to_owned(),
        "devenv" => "Visual Studio".to_owned(),
        "cursor" => "Cursor".to_owned(),
        "windsurf" => "Windsurf".to_owned(),
        "obsidian" => "Obsidian".to_owned(),
        "figma" => "Figma".to_owned(),
        "slack" => "Slack".to_owned(),
        _ => {
            if !exe_stem.is_empty() {
                let mut chars = exe_stem.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().to_string() + chars.as_str(),
                    None => title.trim().to_owned(),
                }
            } else {
                title.trim().to_owned()
            }
        }
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct BitmapInfo {
        bmi_header: BitmapInfoHeader,
        bmi_colors: [u32; 1],
    }

    #[repr(C)]
    struct ShFileInfoW {
        hicon: isize,
        i_icon: i32,
        dw_attributes: u32,
        sz_display_name: [u16; 260],
        sz_type_name: [u16; 80],
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(
            cb: unsafe extern "system" fn(isize, isize) -> i32,
            lparam: isize,
        ) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn GetWindow(hwnd: isize, cmd: u32) -> isize;
        fn GetWindowLongW(hwnd: isize, index: i32) -> i32;
        fn GetWindowTextLengthW(hwnd: isize) -> i32;
        fn GetWindowTextW(hwnd: isize, buf: *mut u16, max: i32) -> i32;
        fn GetClassNameW(hwnd: isize, buf: *mut u16, max: i32) -> i32;
        fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn SendMessageTimeoutW(
            hwnd: isize,
            msg: u32,
            wparam: usize,
            lparam: isize,
            flags: u32,
            timeout_ms: u32,
            result: *mut usize,
        ) -> isize;
        fn GetClassLongPtrW(hwnd: isize, index: i32) -> usize;
        fn DrawIconEx(
            hdc: isize,
            x: i32,
            y: i32,
            hicon: isize,
            cx: i32,
            cy: i32,
            step: u32,
            brush: isize,
            flags: u32,
        ) -> i32;
        fn DestroyIcon(hicon: isize) -> i32;
        fn PrivateExtractIconsW(
            file: *const u16,
            icon_index: i32,
            cx_icon: i32,
            cy_icon: i32,
            phicon: *mut isize,
            piconid: *mut u32,
            n_icons: u32,
            flags: u32,
        ) -> u32;
        fn PrintWindow(hwnd: isize, hdc: isize, flags: u32) -> i32;
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmGetWindowAttribute(hwnd: isize, attr: u32, pv: *mut c_void, cb: u32) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn QueryFullProcessImageNameW(
            proc: isize,
            flags: u32,
            buf: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetFileInfoW(
            path: *const u16,
            attr: u32,
            info: *mut ShFileInfoW,
            cb: u32,
            flags: u32,
        ) -> usize;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(hdc: isize) -> isize;
        fn DeleteDC(hdc: isize) -> i32;
        fn CreateDIBSection(
            hdc: isize,
            pbmi: *const BitmapInfo,
            usage: u32,
            bits: *mut *mut c_void,
            hsection: isize,
            offset: u32,
        ) -> isize;
        fn SelectObject(hdc: isize, obj: isize) -> isize;
        fn DeleteObject(obj: isize) -> i32;
        fn BitBlt(
            dst: isize,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            src: isize,
            sx: i32,
            sy: i32,
            rop: u32,
        ) -> i32;
    }

    struct SearchState {
        own_pid: u32,
        found: Option<(isize, String, String, String)>, // hwnd, title, exe_path, exe_stem
    }

    fn read_window_text(hwnd: isize) -> String {
        let len = unsafe { GetWindowTextLengthW(hwnd) };
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize).min(512) + 1];
        let copied = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if copied <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..copied as usize])
    }

    fn read_class_name(hwnd: isize) -> String {
        let mut buf = [0u16; 128];
        let copied = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if copied <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..copied as usize])
    }

    fn read_process_path(pid: u32) -> String {
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle == 0 {
            return String::new();
        }
        let mut buf = [0u16; 520];
        let mut size = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size) };
        unsafe {
            let _ = CloseHandle(handle);
        }
        if ok == 0 || size == 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..size as usize])
    }

    unsafe extern "system" fn enum_proc(hwnd: isize, lparam: isize) -> i32 {
        const GW_OWNER: u32 = 4;
        const GWL_EXSTYLE: i32 = -20;
        const WS_EX_TOOLWINDOW: i32 = 0x0000_0080;
        const WS_EX_NOACTIVATE: i32 = 0x0800_0000;
        const DWMWA_CLOAKED: u32 = 14;

        let state = unsafe { &mut *(lparam as *mut SearchState) };
        if unsafe { IsWindowVisible(hwnd) } == 0 || unsafe { IsIconic(hwnd) } != 0 {
            return 1;
        }
        if unsafe { GetWindow(hwnd, GW_OWNER) } != 0 {
            return 1;
        }
        let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) };
        if (ex_style & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE)) != 0 {
            return 1;
        }
        let mut cloaked: u32 = 0;
        let hr = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            )
        };
        if hr == 0 && cloaked != 0 {
            return 1;
        }
        let mut rect = Rect::default();
        if unsafe { GetWindowRect(hwnd, &raw mut rect) } == 0
            || (rect.right - rect.left) < 120
            || (rect.bottom - rect.top) < 80
        {
            return 1;
        }
        let mut pid: u32 = 0;
        unsafe {
            let _ = GetWindowThreadProcessId(hwnd, &raw mut pid);
        }
        if pid == 0 || pid == state.own_pid {
            return 1;
        }
        let class = read_class_name(hwnd);
        if matches!(
            class.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "ForegroundStaging"
                | "MultitaskingViewFrame"
                | "NarratorHelperWindow"
        ) {
            return 1;
        }
        let title = read_window_text(hwnd);
        if title.trim().is_empty() {
            return 1;
        }
        let exe_path = read_process_path(pid);
        let exe_stem = Path::new(&exe_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_owned();
        let lower_stem = exe_stem.to_ascii_lowercase();
        if matches!(
            lower_stem.as_str(),
            "codex" | "rcodex" | "codex-rust" | "codex rust" | "textinputhost" | "shellexperiencehost" | "searchhost"
        ) {
            return 1;
        }
        state.found = Some((hwnd, title, exe_path, exe_stem));
        0
    }

    /// Renders a Win32 HICON into straight RGBA (`[r, g, b, a]`) at `render_px` so it can be
    /// cleanly supersampled via `assets::downscale_premultiplied_bgra`.
    fn render_hicon_rgba(hicon: isize, size: u32) -> Option<image::RgbaImage> {
        let size = size.clamp(16, 128) as i32;
        let draw_on = |fill_byte: u8| -> Option<Vec<u8>> {
            let screen = unsafe { GetDC(0) };
            let dc = unsafe { CreateCompatibleDC(screen) };
            if screen != 0 {
                unsafe {
                    let _ = ReleaseDC(0, screen);
                }
            }
            if dc == 0 {
                return None;
            }
            let bmi = BitmapInfo {
                bmi_header: BitmapInfoHeader {
                    bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    bi_width: size,
                    bi_height: -size,
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: 0,
                    bi_size_image: 0,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                bmi_colors: [0],
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bmp = unsafe {
                CreateDIBSection(dc, &raw const bmi, 0, &raw mut bits, 0, 0)
            };
            if bmp == 0 || bits.is_null() {
                unsafe {
                    let _ = DeleteDC(dc);
                }
                return None;
            }
            let old = unsafe { SelectObject(dc, bmp) };
            let byte_len = (size * size * 4) as usize;
            unsafe {
                std::ptr::write_bytes(bits.cast::<u8>(), fill_byte, byte_len);
                let _ = DrawIconEx(dc, 0, 0, hicon, size, size, 0, 0, 3);
            }
            let out = unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), byte_len) }.to_vec();
            unsafe {
                let _ = SelectObject(dc, old);
                let _ = DeleteObject(bmp);
                let _ = DeleteDC(dc);
            }
            Some(out)
        };
        let black = draw_on(0)?;
        let (black_px, _) = black.as_chunks::<4>();
        let has_alpha = black_px.iter().any(|px| px[3] > 0);
        let mut rgba = image::RgbaImage::new(size as u32, size as u32);
        if has_alpha {
            // Convert premultiplied BGRA from GDI into straight RGBA.
            for (i, px) in black_px.iter().enumerate() {
                let x = (i as u32) % (size as u32);
                let y = (i as u32) / (size as u32);
                let a = px[3];
                let (r, g, b) = if a > 0 {
                    let af = a as f32 / 255.0;
                    (
                        ((px[2] as f32 / af).round().clamp(0.0, 255.0)) as u8,
                        ((px[1] as f32 / af).round().clamp(0.0, 255.0)) as u8,
                        ((px[0] as f32 / af).round().clamp(0.0, 255.0)) as u8,
                    )
                } else {
                    (0, 0, 0)
                };
                rgba.put_pixel(x, y, image::Rgba([r, g, b, a]));
            }
        } else {
            let white = draw_on(255)?;
            let (white_px, _) = white.as_chunks::<4>();
            let mut any_visible = false;
            for (i, (pb, pw)) in black_px.iter().zip(white_px.iter()).enumerate() {
                let x = (i as u32) % (size as u32);
                let y = (i as u32) / (size as u32);
                let a = 255u8.saturating_sub(pw[0].saturating_sub(pb[0]));
                if a > 0 {
                    any_visible = true;
                }
                rgba.put_pixel(x, y, image::Rgba([pb[2], pb[1], pb[0], a]));
            }
            if !any_visible {
                return None;
            }
        }
        Some(rgba)
    }

    fn extract_exe_hicon(exe_path: &str, size: i32) -> Option<isize> {
        if exe_path.is_empty() {
            return None;
        }
        let wide: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut hicon: isize = 0;
        let mut icon_id: u32 = 0;
        let n = unsafe {
            PrivateExtractIconsW(
                wide.as_ptr(),
                0,
                size,
                size,
                &raw mut hicon,
                &raw mut icon_id,
                1,
                0,
            )
        };
        if n > 0 && hicon != 0 {
            Some(hicon)
        } else {
            None
        }
    }

    fn extract_window_icon(
        hwnd: isize,
        exe_path: &str,
        exe_stem: &str,
        device_px: u32,
    ) -> Option<Arc<RenderImage>> {
        const WM_GETICON: u32 = 0x007F;
        const SMTO_ABORTIFHUNG: u32 = 2;
        const GCLP_HICON: i32 = -14;
        const GCLP_HICONSM: i32 = -34;
        const SHGFI_ICON: u32 = 0x0000_0100;
        const SHGFI_LARGEICON: u32 = 0x0000_0000;

        let is_explorer = exe_stem.eq_ignore_ascii_case("explorer");
        let mut hicon: isize = 0;
        let mut owned = false;
        let mut render_px: u32 = 64;

        // 1) For non-Explorer apps, pull the crisp 128x128 / 64x64 native PNG icon directly
        // from the executable resource so it is never upscaled from a 16x16 ICON_SMALL.
        if !is_explorer {
            for sz in [128i32, 64, 48] {
                if let Some(h) = extract_exe_hicon(exe_path, sz) {
                    hicon = h;
                    owned = true;
                    render_px = sz as u32;
                    break;
                }
            }
        }
        // 2) For Explorer (which uses per-folder window icons) or fallback: request ICON_BIG (1) FIRST!
        if hicon == 0 {
            for kind in [1usize, 2, 0] {
                let mut res: usize = 0;
                let ok = unsafe {
                    SendMessageTimeoutW(
                        hwnd,
                        WM_GETICON,
                        kind,
                        0,
                        SMTO_ABORTIFHUNG,
                        40,
                        &raw mut res,
                    )
                };
                if ok != 0 && res != 0 {
                    hicon = res as isize;
                    render_px = if kind == 1 { 64 } else { 32 };
                    break;
                }
            }
        }
        if hicon == 0 {
            let h = unsafe { GetClassLongPtrW(hwnd, GCLP_HICON) };
            if h != 0 {
                hicon = h as isize;
                render_px = 64;
            }
        }
        if hicon == 0 {
            let h = unsafe { GetClassLongPtrW(hwnd, GCLP_HICONSM) };
            if h != 0 {
                hicon = h as isize;
                render_px = 32;
            }
        }
        if hicon == 0 && !exe_path.is_empty() {
            let wide: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();
            let mut info = ShFileInfoW {
                hicon: 0,
                i_icon: 0,
                dw_attributes: 0,
                sz_display_name: [0; 260],
                sz_type_name: [0; 80],
            };
            let ok = unsafe {
                SHGetFileInfoW(
                    wide.as_ptr(),
                    0,
                    &raw mut info,
                    std::mem::size_of::<ShFileInfoW>() as u32,
                    SHGFI_ICON | SHGFI_LARGEICON,
                )
            };
            if ok != 0 && info.hicon != 0 {
                hicon = info.hicon;
                owned = true;
                render_px = 64;
            }
        }
        if hicon == 0 {
            return None;
        }
        let target_px = device_px.clamp(16, 96);
        let master_px = render_px.max(target_px).clamp(32, 128);
        let img = render_hicon_rgba(hicon, master_px)
            .map(|rgba| crate::assets::downscale_premultiplied_bgra(&rgba, target_px));
        if owned {
            unsafe {
                let _ = DestroyIcon(hicon);
            }
        }
        img.map(|frame| Arc::new(RenderImage::new(vec![image::Frame::new(frame)])))
    }

    pub(super) fn detect_target(device_px: u32) -> Option<AppshotTarget> {
        let mut state = SearchState {
            own_pid: std::process::id(),
            found: None,
        };
        unsafe {
            let _ = EnumWindows(enum_proc, (&raw mut state) as isize);
        }
        let (hwnd, title, exe_path, exe_stem) = state.found?;
        let name = friendly_app_name(&exe_stem, &title);
        let icon = extract_window_icon(hwnd, &exe_path, &exe_stem, device_px);
        let large_px = (device_px.saturating_mul(2)).clamp(56, 84);
        let large_icon =
            extract_window_icon(hwnd, &exe_path, &exe_stem, large_px).or_else(|| icon.clone());
        Some(AppshotTarget {
            hwnd,
            name,
            icon,
            large_icon,
        })
    }

    pub(super) fn shell_thumbnail(path: &str, max_px: u32) -> Option<Arc<RenderImage>> {
        use windows::Win32::{
            Foundation::SIZE,
            Graphics::Gdi::{
                BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, DeleteObject,
                GetDC, GetDIBits, GetObjectW, HGDIOBJ, ReleaseDC,
            },
            System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
            UI::Shell::{
                IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
                SIIGBF_THUMBNAILONLY,
            },
        };
        use windows::core::PCWSTR;

        let norm = super::normalize_win_path(path);
        let wide: Vec<u16> = norm.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let factory: IShellItemImageFactory =
            unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.ok()?;
        let sz = max_px.clamp(64, 320) as i32;
        let hbmp = unsafe {
            factory.GetImage(
                SIZE { cx: sz, cy: sz },
                SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK,
            )
        }
        .ok()?;
        let mut bm = BITMAP::default();
        let got = unsafe {
            GetObjectW(
                HGDIOBJ(hbmp.0),
                std::mem::size_of::<BITMAP>() as i32,
                Some((&raw mut bm).cast()),
            )
        };
        if got == 0 || bm.bmWidth < 48 || bm.bmHeight < 48 {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(hbmp.0));
            }
            return None;
        }
        let w = bm.bmWidth as u32;
        let h = bm.bmHeight as u32;
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: bm.bmWidth,
                biHeight: -bm.bmHeight,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            bmiColors: [Default::default()],
        };
        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        let hdc = unsafe { GetDC(None) };
        let lines = unsafe {
            GetDIBits(
                hdc,
                hbmp,
                0,
                h,
                Some(buf.as_mut_ptr().cast()),
                &raw mut bmi,
                DIB_RGB_COLORS,
            )
        };
        unsafe {
            let _ = ReleaseDC(None, hdc);
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
        }
        if lines == 0 {
            return None;
        }
        // GPUI RenderImage expects straight BGRA; force opaque if thumbnail alpha is all zero.
        let (pxs, _) = buf.as_chunks::<4>();
        let has_alpha = pxs.iter().any(|p| p[3] > 0);
        let mut frame = image::RgbaImage::new(w, h);
        for (i, p) in pxs.iter().enumerate() {
            let x = (i as u32) % w;
            let y = (i as u32) / w;
            let a = if has_alpha { p[3] } else { 255 };
            frame.put_pixel(x, y, image::Rgba([p[0], p[1], p[2], a]));
        }
        let blurred = super::progressive_blur_bgra(&frame);
        Some(Arc::new(RenderImage::new(vec![image::Frame::new(blurred)])))
    }

    pub(super) fn capture_window(hwnd: isize, name: &str) -> Option<PathBuf> {
        const PW_RENDERFULLCONTENT: u32 = 2;
        const SRCCOPY: u32 = 0x00CC_0020;

        let mut rect = Rect::default();
        if unsafe { GetWindowRect(hwnd, &raw mut rect) } == 0 {
            return None;
        }
        let w = (rect.right - rect.left).clamp(1, 7680);
        let h = (rect.bottom - rect.top).clamp(1, 4320);
        let screen = unsafe { GetDC(0) };
        let mem = unsafe { CreateCompatibleDC(screen) };
        if mem == 0 {
            if screen != 0 {
                unsafe {
                    let _ = ReleaseDC(0, screen);
                }
            }
            return None;
        }
        let bmi = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: w,
                bi_height: -h,
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: 0,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bmp = unsafe { CreateDIBSection(mem, &raw const bmi, 0, &raw mut bits, 0, 0) };
        if bmp == 0 || bits.is_null() {
            unsafe {
                let _ = DeleteDC(mem);
                if screen != 0 {
                    let _ = ReleaseDC(0, screen);
                }
            }
            return None;
        }
        let old = unsafe { SelectObject(mem, bmp) };
        let mut ok = unsafe { PrintWindow(hwnd, mem, PW_RENDERFULLCONTENT) } != 0;
        if !ok {
            ok = unsafe { PrintWindow(hwnd, mem, 0) } != 0;
        }
        if !ok && screen != 0 {
            ok = unsafe { BitBlt(mem, 0, 0, w, h, screen, rect.left, rect.top, SRCCOPY) } != 0;
        }
        let byte_len = (w as usize) * (h as usize) * 4;
        let raw = if ok {
            Some(unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), byte_len) }.to_vec())
        } else {
            None
        };
        unsafe {
            let _ = SelectObject(mem, old);
            let _ = DeleteObject(bmp);
            let _ = DeleteDC(mem);
            if screen != 0 {
                let _ = ReleaseDC(0, screen);
            }
        }
        let bgra = raw?;
        // Crop out Windows 11 invisible DWM resize/shadow border + 2px outer window chrome rim
        // so attached app screenshots never show a white/gray border frame.
        const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
        let mut ext = Rect::default();
        let has_ext = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut ext).cast::<c_void>(),
                std::mem::size_of::<Rect>() as u32,
            )
        } == 0;
        let (mut x0, mut y0, mut x1, mut y1) = if has_ext
            && ext.right > ext.left
            && ext.bottom > ext.top
        {
            (
                (ext.left - rect.left).clamp(0, w - 1),
                (ext.top - rect.top).clamp(0, h - 1),
                (ext.right - rect.left).clamp(1, w),
                (ext.bottom - rect.top).clamp(1, h),
            )
        } else {
            (0, 0, w, h)
        };
        // Trim 2px DWM accent border on all edges when the captured frame is large enough.
        if (x1 - x0) > 64 && (y1 - y0) > 48 {
            x0 = (x0 + 2).min(x1 - 1);
            y0 = (y0 + 2).min(y1 - 1);
            x1 = (x1 - 2).max(x0 + 1);
            y1 = (y1 - 2).max(y0 + 1);
        }
        let cw = (x1 - x0) as u32;
        let ch = (y1 - y0) as u32;
        let stride = w as usize;
        let (pxs, _) = bgra.as_chunks::<4>();
        let mut rgba = image::RgbaImage::new(cw, ch);
        for dy in 0..ch {
            let sy = (y0 as usize) + (dy as usize);
            let row_off = sy * stride;
            for dx in 0..cw {
                let sx = (x0 as usize) + (dx as usize);
                let px = pxs[row_off + sx];
                rgba.put_pixel(dx, dy, image::Rgba([px[2], px[1], px[0], 255]));
            }
        }
        let slug: String = name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
            .take(28)
            .collect();
        let slug = slug.trim_matches('-');
        let slug = if slug.is_empty() { "window" } else { slug };
        let ts = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let path = std::env::temp_dir().join(format!("codex-appshot-{slug}-{ts}.png"));
        rgba.save(&path).ok()?;
        Some(path)
    }
}

pub(super) fn detect_target(device_px: u32) -> Option<AppshotTarget> {
    #[cfg(windows)]
    {
        win::detect_target(device_px)
    }
    #[cfg(not(windows))]
    {
        let _ = device_px;
        None
    }
}

pub(super) fn capture_window(hwnd: isize, name: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        win::capture_window(hwnd, name)
    }
    #[cfg(not(windows))]
    {
        let _ = (hwnd, name);
        None
    }
}

#[derive(Clone)]
pub(super) enum FilePreview {
    Pending,
    Image(Arc<RenderImage>),
    Slide { title: String, lines: Vec<String> },
    Code(Vec<String>),
    Empty,
    None,
}

pub(super) enum PreviewLookup {
    Ready(FilePreview),
    NeedFetch,
}

static IS_DIR_CACHE: LazyLock<Mutex<HashMap<String, bool>>> = LazyLock::new(Default::default);

/// Cached `Path::is_dir()` lookup so `render()` never blocks on Windows filesystem syscalls.
pub(super) fn cached_is_dir(path: &str) -> bool {
    let key = normalize_win_path(path);
    let mut cache = IS_DIR_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&is_dir) = cache.get(&key) {
        return is_dir;
    }
    if cache.len() > 512 {
        cache.clear();
    }
    let is_dir = Path::new(&key).is_dir();
    cache.insert(key, is_dir);
    is_dir
}

static FILE_PREVIEW_CACHE: LazyLock<Mutex<HashMap<String, FilePreview>>> =
    LazyLock::new(Default::default);

pub(super) fn lookup_file_preview(path: &str) -> PreviewLookup {
    let key = normalize_win_path(path);
    let mut cache = FILE_PREVIEW_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = cache.get(&key) {
        return PreviewLookup::Ready(existing.clone());
    }
    cache.insert(key, FilePreview::Pending);
    PreviewLookup::NeedFetch
}

pub(super) fn store_file_preview(path: &str, preview: FilePreview) {
    let key = normalize_win_path(path);
    let mut cache = FILE_PREVIEW_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.insert(key, preview);
}

/// Renders a BGRA `RenderImage` with subtle progressive soft blur (crisp top -> softly blurred bottom)
/// matching official Codex's dreamy blurred attachment card backdrop.
fn progressive_blur_bgra(bgra: &image::RgbaImage) -> image::RgbaImage {
    let (sw, sh) = bgra.dimensions();
    if sw == 0 || sh == 0 {
        return bgra.clone();
    }
    // Cap preview backdrop resolution to <= 384x220 so blur takes < 2ms on background threads.
    let (w, h, base) = if sw > 384 || sh > 220 {
        let scale = (384.0 / sw as f32).min(220.0 / sh as f32);
        let nw = ((sw as f32 * scale).round() as u32).max(16);
        let nh = ((sh as f32 * scale).round() as u32).max(16);
        let resized =
            image::imageops::resize(bgra, nw, nh, image::imageops::FilterType::Triangle);
        (nw, nh, resized)
    } else {
        (sw, sh, bgra.clone())
    };
    let box_blur = |src: &image::RgbaImage, radius: i32| -> image::RgbaImage {
        let mut tmp = image::RgbaImage::new(w, h);
        let iw = w as i32;
        let ih = h as i32;
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0u32; 4];
                let mut cnt = 0u32;
                let x0 = (x as i32 - radius).max(0);
                let x1 = (x as i32 + radius).min(iw - 1);
                for sx in x0..=x1 {
                    let p = src.get_pixel(sx as u32, y).0;
                    acc[0] += p[0] as u32;
                    acc[1] += p[1] as u32;
                    acc[2] += p[2] as u32;
                    acc[3] += p[3] as u32;
                    cnt += 1;
                }
                tmp.put_pixel(
                    x,
                    y,
                    image::Rgba([
                        (acc[0] / cnt) as u8,
                        (acc[1] / cnt) as u8,
                        (acc[2] / cnt) as u8,
                        (acc[3] / cnt) as u8,
                    ]),
                );
            }
        }
        let mut dst = image::RgbaImage::new(w, h);
        for y in 0..h {
            let y0 = (y as i32 - radius).max(0);
            let y1 = (y as i32 + radius).min(ih - 1);
            for x in 0..w {
                let mut acc = [0u32; 4];
                let mut cnt = 0u32;
                for sy in y0..=y1 {
                    let p = tmp.get_pixel(x, sy as u32).0;
                    acc[0] += p[0] as u32;
                    acc[1] += p[1] as u32;
                    acc[2] += p[2] as u32;
                    acc[3] += p[3] as u32;
                    cnt += 1;
                }
                dst.put_pixel(
                    x,
                    y,
                    image::Rgba([
                        (acc[0] / cnt) as u8,
                        (acc[1] / cnt) as u8,
                        (acc[2] / cnt) as u8,
                        (acc[3] / cnt) as u8,
                    ]),
                );
            }
        }
        dst
    };
    let soft = box_blur(&base, 1);
    let deep = box_blur(&box_blur(&soft, 2), 2);
    let mut out = image::RgbaImage::new(w, h);
    for y in 0..h {
        let frac = y as f32 / (h.saturating_sub(1).max(1)) as f32;
        // Subtle 35% soft blur near top, ramping smoothly into full dreamy blur across lower 65%.
        let t = ((frac - 0.12) / 0.68).clamp(0.0, 1.0);
        let t_smooth = t * t * (3.0 - 2.0 * t);
        for x in 0..w {
            let a = soft.get_pixel(x, y).0;
            let b = deep.get_pixel(x, y).0;
            let mix = |u: u8, v: u8| -> u8 {
                ((u as f32) * (1.0 - t_smooth) + (v as f32) * t_smooth)
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            out.put_pixel(
                x,
                y,
                image::Rgba([
                    mix(a[0], b[0]),
                    mix(a[1], b[1]),
                    mix(a[2], b[2]),
                    mix(a[3], b[3]),
                ]),
            );
        }
    }
    out
}

pub(super) fn compute_file_preview_blocking(path: &str, max_px: u32) -> FilePreview {
    let norm = normalize_win_path(path);
    let ext = Path::new(&norm)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp") {
        if let Ok(bytes) = std::fs::read(&norm)
            && let Some(img) = decode_bgra_render_image_min(&bytes, 16, 16)
        {
            return FilePreview::Image(img);
        }
        return FilePreview::None;
    }
    if ext == "pdf" {
        #[cfg(windows)]
        if let Some(thumb) = win::shell_thumbnail(&norm, max_px) {
            return FilePreview::Image(thumb);
        }
        if let Some(thumb) = render_pdf_thumbnail_blocking(&norm, max_px) {
            return FilePreview::Image(thumb);
        }
        return FilePreview::None;
    }
    if matches!(ext.as_str(), "pptx" | "docx" | "xlsx") {
        #[cfg(windows)]
        if let Some(thumb) = win::shell_thumbnail(&norm, max_px) {
            return FilePreview::Image(thumb);
        }
        return load_office_preview(&norm);
    }
    match read_preview_lines(&norm) {
        TextPreview::Lines(lines) => return FilePreview::Code(lines),
        TextPreview::Empty => return FilePreview::Empty,
        TextPreview::Skip => {}
    }
    #[cfg(windows)]
    if let Some(thumb) = win::shell_thumbnail(&norm, max_px) {
        return FilePreview::Image(thumb);
    }
    #[cfg(not(windows))]
    let _ = max_px;
    FilePreview::None
}

fn normalize_win_path(path: &str) -> String {
    let stripped = if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        path.to_owned()
    };
    #[cfg(windows)]
    {
        stripped.replace('/', "\\")
    }
    #[cfg(not(windows))]
    {
        stripped
    }
}

fn system_tar_exe() -> &'static str {
    #[cfg(windows)]
    {
        const SYS_TAR: &str = r"C:\Windows\System32\tar.exe";
        if Path::new(SYS_TAR).exists() {
            return SYS_TAR;
        }
    }
    "tar.exe"
}

fn decode_xml_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#160;", " ")
        .replace("&#10;", " ")
        .replace("&#13;", " ")
}

fn extract_xml_text_nodes(xml: &str, tag: &str) -> Vec<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(pos) = rest.find(&open) {
        let after_open = &rest[pos + open.len()..];
        let next_ch = after_open.as_bytes().first().copied();
        if !matches!(next_ch, Some(b'>' | b' ' | b'/' | b'\t' | b'\r' | b'\n')) {
            rest = after_open;
            continue;
        }
        let Some(gt) = after_open.find('>') else {
            break;
        };
        if after_open[..gt].ends_with('/') {
            rest = &after_open[gt + 1..];
            continue;
        }
        let body = &after_open[gt + 1..];
        let Some(end) = body.find(&close) else {
            break;
        };
        let decoded = decode_xml_entities(&body[..end]);
        let trimmed = decoded.trim();
        if !trimmed.is_empty() {
            out.push(trimmed.to_owned());
        }
        rest = &body[end + close.len()..];
    }
    out
}

fn extract_xml_paragraphs(xml: &str, para_tag: &str, text_tag: &str) -> Vec<String> {
    let p_open = format!("<{para_tag}");
    let p_close = format!("</{para_tag}>");
    let t_open = format!("<{text_tag}");
    let t_close = format!("</{text_tag}>");
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(pos) = rest.find(&p_open) {
        let after_open = &rest[pos + p_open.len()..];
        let next_ch = after_open.as_bytes().first().copied();
        if !matches!(next_ch, Some(b'>' | b' ' | b'/' | b'\t' | b'\r' | b'\n')) {
            rest = after_open;
            continue;
        }
        let Some(gt) = after_open.find('>') else {
            break;
        };
        if after_open[..gt].ends_with('/') {
            rest = &after_open[gt + 1..];
            continue;
        }
        let body = &after_open[gt + 1..];
        let Some(end) = body.find(&p_close) else {
            break;
        };
        let para_xml = &body[..end];
        let mut buf = String::new();
        let mut inner = para_xml;
        while let Some(tp) = inner.find(&t_open) {
            let after_t = &inner[tp + t_open.len()..];
            let tn = after_t.as_bytes().first().copied();
            if !matches!(tn, Some(b'>' | b' ' | b'/' | b'\t' | b'\r' | b'\n')) {
                inner = after_t;
                continue;
            }
            let Some(tgt) = after_t.find('>') else {
                break;
            };
            if after_t[..tgt].ends_with('/') {
                inner = &after_t[tgt + 1..];
                continue;
            }
            let tbody = &after_t[tgt + 1..];
            let Some(tend) = tbody.find(&t_close) else {
                break;
            };
            buf.push_str(&decode_xml_entities(&tbody[..tend]));
            inner = &tbody[tend + t_close.len()..];
        }
        let clean = buf.split_whitespace().collect::<Vec<_>>().join(" ");
        if !clean.is_empty() {
            out.push(clean);
        }
        rest = &body[end + p_close.len()..];
    }
    if out.is_empty() {
        extract_xml_text_nodes(xml, text_tag)
    } else {
        out
    }
}

fn extract_rels_image_targets(xml: &str, base_dir: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(pos) = rest.find("Target=\"") {
        let after = &rest[pos + 8..];
        let Some(end) = after.find('"') else {
            break;
        };
        let raw = after[..end].replace('\\', "/");
        rest = &after[end + 1..];
        let resolved = if let Some(tail) = raw.strip_prefix("../") {
            let parent = base_dir.rsplit_once('/').map_or("", |(p, _)| p);
            if parent.is_empty() {
                tail.to_owned()
            } else {
                format!("{parent}/{tail}")
            }
        } else if let Some(abs) = raw.strip_prefix('/') {
            abs.to_owned()
        } else if base_dir.is_empty() {
            raw
        } else {
            format!("{base_dir}/{raw}")
        };
        let low = resolved.to_ascii_lowercase();
        if low.ends_with(".png")
            || low.ends_with(".jpg")
            || low.ends_with(".jpeg")
            || low.ends_with(".webp")
        {
            out.push(resolved);
        }
    }
    out
}

fn decode_bgra_render_image_min(
    bytes: &[u8],
    min_w: u32,
    min_h: u32,
) -> Option<Arc<RenderImage>> {
    let rgba = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (w, h) = rgba.dimensions();
    if w < min_w || h < min_h {
        return None;
    }
    let mut bgra = image::RgbaImage::new(w, h);
    for (x, y, px) in rgba.enumerate_pixels() {
        bgra.put_pixel(x, y, image::Rgba([px.0[2], px.0[1], px.0[0], px.0[3]]));
    }
    let blurred = progressive_blur_bgra(&bgra);
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(blurred)])))
}

fn run_tar_extract(archive: &str, args: &[&str]) -> Option<Vec<u8>> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = std::process::Command::new(system_tar_exe())
            .args(args)
            .arg(archive)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        out.status.success().then_some(out.stdout)
    }
    #[cfg(not(windows))]
    {
        let _ = (archive, args);
        None
    }
}

fn run_tar_extract_member(archive: &str, member: &str) -> Option<Vec<u8>> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = std::process::Command::new(system_tar_exe())
            .args(["-xOf", archive, member])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        (out.status.success() && !out.stdout.is_empty()).then_some(out.stdout)
    }
    #[cfg(not(windows))]
    {
        let _ = (archive, member);
        None
    }
}

fn render_pdf_thumbnail_blocking(path: &str, max_px: u32) -> Option<Arc<RenderImage>> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const PDF_PS_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Storage.StorageFile, Windows.Storage, ContentType=WindowsRuntime]
$null = [Windows.Data.Pdf.PdfDocument, Windows.Data.Pdf, ContentType=WindowsRuntime]
$null = [Windows.Data.Pdf.PdfPageRenderOptions, Windows.Data.Pdf, ContentType=WindowsRuntime]
$null = [Windows.Storage.Streams.InMemoryRandomAccessStream, Windows.Storage.Streams, ContentType=WindowsRuntime]
$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
$asTaskAction = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction' })[0]
function AwaitOp($op, $type) { $t = $asTaskGeneric.MakeGenericMethod($type).Invoke($null, @($op)); $t.GetAwaiter().GetResult() }
function AwaitAct($act) { $t = $asTaskAction.Invoke($null, @($act)); $t.GetAwaiter().GetResult() }
$file = AwaitOp ([Windows.Storage.StorageFile]::GetFileFromPathAsync($env:CODEX_PDF_SRC)) ([Windows.Storage.StorageFile])
$doc = AwaitOp ([Windows.Data.Pdf.PdfDocument]::LoadFromFileAsync($file)) ([Windows.Data.Pdf.PdfDocument])
if ($doc.PageCount -lt 1) { [Environment]::Exit(2) }
$page = $doc.GetPage(0)
$opts = New-Object Windows.Data.Pdf.PdfPageRenderOptions
$opts.DestinationWidth = [uint32]$env:CODEX_PDF_W
$stream = New-Object Windows.Storage.Streams.InMemoryRandomAccessStream
AwaitAct ($page.RenderToStreamAsync($stream, $opts))
$stream.Seek(0)
$net = [System.IO.WindowsRuntimeStreamExtensions]::AsStreamForRead($stream)
$fs = [System.IO.File]::Create($env:CODEX_PDF_OUT)
$net.CopyTo($fs)
$fs.Flush()
$fs.Dispose()
[Environment]::Exit(0)
"#;
        let out_path = std::env::temp_dir()
            .join(format!("codex-pdf-prev-{}.png", uuid::Uuid::new_v4().simple()));
        let _ = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-WindowStyle",
                "Hidden",
                "-Command",
                PDF_PS_SCRIPT,
            ])
            .env("CODEX_PDF_SRC", path)
            .env("CODEX_PDF_OUT", &out_path)
            .env("CODEX_PDF_W", max_px.clamp(160, 400).to_string())
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        let bytes = std::fs::read(&out_path).ok();
        let _ = std::fs::remove_file(&out_path);
        bytes.and_then(|b| decode_bgra_render_image_min(&b, 32, 32))
    }
    #[cfg(not(windows))]
    {
        let _ = (path, max_px);
        None
    }
}

fn find_first_slide_member(entries: &[String]) -> Option<&String> {
    if let Some(exact) = entries
        .iter()
        .find(|e| e.eq_ignore_ascii_case("ppt/slides/slide1.xml"))
    {
        return Some(exact);
    }
    entries
        .iter()
        .filter_map(|e| {
            let low = e.to_ascii_lowercase();
            let rest = low.strip_prefix("ppt/slides/slide")?.strip_suffix(".xml")?;
            let n = rest.parse::<u32>().ok()?;
            Some((n, e))
        })
        .min_by_key(|(n, _)| *n)
        .map(|(_, e)| e)
}

fn load_office_preview(path: &str) -> FilePreview {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "pptx" | "docx" | "xlsx") {
        return FilePreview::None;
    }
    let Some(list_bytes) = run_tar_extract(path, &["-tf"]) else {
        return FilePreview::None;
    };
    let entries: Vec<String> = String::from_utf8_lossy(&list_bytes)
        .lines()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    // 1) Embedded Office title/cover thumbnail (`docProps/thumbnail.jpeg` or `.png`)
    if let Some(member) = entries.iter().find(|e| {
        let low = e.to_ascii_lowercase();
        low.starts_with("docprops/thumbnail.")
            && (low.ends_with(".jpeg") || low.ends_with(".jpg") || low.ends_with(".png"))
    }) && let Some(bytes) = run_tar_extract_member(path, member)
        && let Some(img) = decode_bgra_render_image_min(&bytes, 32, 32)
    {
        return FilePreview::Image(img);
    }
    // 2) For `.pptx`, prefer raster images explicitly linked from Slide 1 (`slide1.xml.rels`)
    if ext == "pptx"
        && let Some(rels_member) = entries
            .iter()
            .find(|e| e.eq_ignore_ascii_case("ppt/slides/_rels/slide1.xml.rels"))
        && let Some(rels_bytes) = run_tar_extract_member(path, rels_member)
    {
        let rels_xml = String::from_utf8_lossy(&rels_bytes);
        for target in extract_rels_image_targets(&rels_xml, "ppt/slides") {
            if let Some(member) = entries.iter().find(|e| e.eq_ignore_ascii_case(&target))
                && let Some(bytes) = run_tar_extract_member(path, member)
                && let Some(img) = decode_bgra_render_image_min(&bytes, 64, 48)
            {
                return FilePreview::Image(img);
            }
        }
    }
    // 3) Embedded slide/document cover image (`ppt/media/image*` or `word/media/image*`), skipping tiny icons
    let media_candidates: Vec<&String> = entries
        .iter()
        .filter(|e| {
            let low = e.to_ascii_lowercase();
            (low.starts_with("ppt/media/") || low.starts_with("word/media/"))
                && (low.ends_with(".png")
                    || low.ends_with(".jpg")
                    || low.ends_with(".jpeg")
                    || low.ends_with(".webp"))
        })
        .take(8)
        .collect();
    let mut small_fallback: Option<Arc<RenderImage>> = None;
    for member in media_candidates {
        if let Some(bytes) = run_tar_extract_member(path, member) {
            if let Some(img) = decode_bgra_render_image_min(&bytes, 96, 64) {
                return FilePreview::Image(img);
            }
            if small_fallback.is_none() {
                small_fallback = decode_bgra_render_image_min(&bytes, 24, 24);
            }
        }
    }
    if let Some(img) = small_fallback {
        return FilePreview::Image(img);
    }
    // 4) Real paragraph-grouped Slide 1 / Document Page 1 text from OOXML XML
    let xml_member = if ext == "pptx" {
        find_first_slide_member(&entries)
    } else if ext == "docx" {
        entries
            .iter()
            .find(|e| e.eq_ignore_ascii_case("word/document.xml"))
    } else {
        entries
            .iter()
            .find(|e| e.eq_ignore_ascii_case("xl/sharedStrings.xml"))
    };
    if let Some(member) = xml_member
        && let Some(bytes) = run_tar_extract_member(path, member)
    {
        let xml = String::from_utf8_lossy(&bytes);
        let chunks = if ext == "pptx" {
            extract_xml_paragraphs(&xml, "a:p", "a:t")
        } else if ext == "docx" {
            extract_xml_paragraphs(&xml, "w:p", "w:t")
        } else {
            extract_xml_text_nodes(&xml, "t")
        };
        if !chunks.is_empty() {
            let title = chunks[0].chars().take(48).collect();
            let lines = chunks
                .into_iter()
                .skip(1)
                .take(7)
                .map(|s| s.chars().take(44).collect())
                .collect();
            return FilePreview::Slide { title, lines };
        }
    }
    FilePreview::None
}

fn dedent_preview_lines(raw_lines: &[String]) -> Vec<String> {
    let min_indent = raw_lines
        .iter()
        .map(|l| l.bytes().take_while(|&b| b == b' ').count())
        .min()
        .unwrap_or(0);
    raw_lines
        .iter()
        .map(|l| {
            let trimmed = l.get(min_indent..).unwrap_or(l);
            let mut s: String = trimmed.chars().take(54).collect();
            if trimmed.chars().count() > 54 {
                s.push('…');
            }
            s
        })
        .collect()
}

fn decode_text_preview_bytes(buf: &[u8]) -> Option<String> {
    if buf.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = buf[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return Some(String::from_utf16_lossy(&units));
    }
    if buf.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = buf[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        return Some(String::from_utf16_lossy(&units));
    }
    if buf.contains(&0) {
        // Heuristic for BOM-less UTF-16LE/BE source files (e.g. Windows scripts/headers).
        if buf.len() >= 4 && buf.len().is_multiple_of(2) {
            let even_nuls = buf.iter().step_by(2).filter(|&&b| b == 0).count();
            let odd_nuls = buf.iter().skip(1).step_by(2).filter(|&&b| b == 0).count();
            let half = buf.len() / 2;
            if odd_nuls * 5 > half * 2 && even_nuls * 10 < half {
                let units: Vec<u16> = buf
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .collect();
                return Some(String::from_utf16_lossy(&units));
            }
            if even_nuls * 5 > half * 2 && odd_nuls * 10 < half {
                let units: Vec<u16> = buf
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_be_bytes(*c))
                    .collect();
                return Some(String::from_utf16_lossy(&units));
            }
        }
        return None;
    }
    if let Ok(utf8) = std::str::from_utf8(buf) {
        return Some(utf8.to_owned());
    }
    // Windows-1251 fallback for Cyrillic C++/Python/text source files.
    const CP1251_HIGH: [char; 128] = [
        '\u{0402}', '\u{0403}', '\u{201A}', '\u{0453}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{20AC}', '\u{2030}', '\u{0409}', '\u{2039}', '\u{040A}', '\u{040C}',
        '\u{040B}', '\u{040F}', '\u{0452}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', ' ', '\u{2122}', '\u{0459}', '\u{203A}', '\u{045A}',
        '\u{045C}', '\u{045B}', '\u{045F}', '\u{00A0}', '\u{040E}', '\u{045E}', '\u{0408}',
        '\u{00A4}', '\u{0490}', '\u{00A6}', '\u{00A7}', '\u{0401}', '\u{00A9}', '\u{0404}',
        '\u{00AB}', '\u{00AC}', '\u{00AD}', '\u{00AE}', '\u{0407}', '\u{00B0}', '\u{00B1}',
        '\u{0406}', '\u{0456}', '\u{0491}', '\u{00B5}', '\u{00B6}', '\u{00B7}', '\u{0451}',
        '\u{2116}', '\u{0454}', '\u{00BB}', '\u{0458}', '\u{0405}', '\u{0455}', '\u{0457}',
        'А', 'Б', 'В', 'Г', 'Д', 'Е', 'Ж', 'З', 'И', 'Й', 'К', 'Л', 'М', 'Н', 'О', 'П', 'Р', 'С',
        'Т', 'У', 'Ф', 'Х', 'Ц', 'Ч', 'Ш', 'Щ', 'Ъ', 'Ы', 'Ь', 'Э', 'Ю', 'Я', 'а', 'б', 'в', 'г',
        'д', 'е', 'ж', 'з', 'и', 'й', 'к', 'л', 'м', 'н', 'о', 'п', 'р', 'с', 'т', 'у', 'ф', 'х',
        'ц', 'ч', 'ш', 'щ', 'ъ', 'ы', 'ь', 'э', 'ю', 'я',
    ];
    let mut out = String::with_capacity(buf.len());
    for &b in buf {
        if b < 0x80 {
            out.push(b as char);
        } else {
            out.push(CP1251_HIGH[(b - 0x80) as usize]);
        }
    }
    Some(out)
}

enum TextPreview {
    Lines(Vec<String>),
    Empty,
    Skip,
}

fn read_preview_lines(path: &str) -> TextPreview {
    let Ok(meta) = std::fs::metadata(path) else {
        return TextPreview::Skip;
    };
    if !meta.is_file() || meta.len() > 8 * 1024 * 1024 {
        return TextPreview::Skip;
    }
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(
        ext.as_str(),
        "pdf" | "pptx" | "ppt" | "docx" | "doc" | "xlsx" | "xls" | "zip" | "7z" | "rar" | "gz"
            | "tar" | "exe" | "dll" | "bin" | "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
            | "mp3" | "mp4" | "mkv" | "mov" | "avi" | "webm" | "wav" | "ogg"
    ) {
        return TextPreview::Skip;
    }
    if meta.len() == 0 {
        return TextPreview::Empty;
    }
    let Ok(f) = std::fs::File::open(path) else {
        return TextPreview::Skip;
    };
    let mut buf = Vec::with_capacity(4096);
    if f.take(4096).read_to_end(&mut buf).is_err() {
        return TextPreview::Skip;
    }
    let Some(text) = decode_text_preview_bytes(&buf) else {
        return TextPreview::Skip;
    };
    let expanded: Vec<String> = text
        .trim_start_matches('\u{feff}')
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(11)
        .map(|l| l.replace('\t', "  "))
        .collect();
    if expanded.is_empty() {
        return TextPreview::Empty;
    }
    TextPreview::Lines(dedent_preview_lines(&expanded))
}

#[cfg(test)]
mod tests {
    use super::{
        dedent_preview_lines, extract_rels_image_targets, extract_xml_paragraphs,
        friendly_app_name, normalize_win_path,
    };

    #[test]
    fn maps_friendly_app_names_for_attach_menu() {
        assert_eq!(friendly_app_name("Antigravity", "Antigravity - CodexRust"), "Antigravity");
        assert_eq!(
            friendly_app_name("explorer", "Windows Software Development Kit"),
            "Windows Software Development Kit"
        );
        assert_eq!(friendly_app_name("Code", "menus.rs - Visual Studio Code"), "Visual Studio Code");
        assert_eq!(friendly_app_name("customapp", "Window"), "Customapp");
    }

    #[test]
    fn groups_ooxml_paragraphs_and_resolves_slide_rels() {
        let slide_xml = r#"<p:sld><a:p><a:r><a:t>§</a:t></a:r><a:r><a:t>4. </a:t></a:r><a:r><a:t>Числовая последовательность</a:t></a:r></a:p><a:p><a:r><a:t>Лекция 8 &amp; задачи</a:t></a:r></a:p></p:sld>"#;
        assert_eq!(
            extract_xml_paragraphs(slide_xml, "a:p", "a:t"),
            vec!["§4. Числовая последовательность", "Лекция 8 & задачи"]
        );
        let rels_xml = r#"<Relationships><Relationship Id="rId1" Target="../slideLayouts/slideLayout1.xml"/><Relationship Id="rId2" Target="../media/image3.png"/></Relationships>"#;
        assert_eq!(
            extract_rels_image_targets(rels_xml, "ppt/slides"),
            vec!["ppt/media/image3.png"]
        );
        assert_eq!(
            normalize_win_path(r"\\?\C:\Users\Test\a.pptx"),
            r"C:\Users\Test\a.pptx"
        );
        assert_eq!(
            dedent_preview_lines(&["    fn main() {".into(), "      run();".into()]),
            vec!["fn main() {", "  run();"]
        );
        // Windows-1251 Cyrillic fallback ("Привет") + UTF-16LE BOM ("Hi")
        let cp1251 = [0xCFu8, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2];
        assert_eq!(super::decode_text_preview_bytes(&cp1251).as_deref(), Some("Привет"));
        let utf16 = [0xFFu8, 0xFE, b'H', 0, b'i', 0];
        assert_eq!(super::decode_text_preview_bytes(&utf16).as_deref(), Some("Hi"));
    }
}
