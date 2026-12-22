//! Minimalist taskbar overlay badges (`ITaskbarList3`), native Windows toast
//! notifications (`NIF_INFO`), and system tray (`Shell_NotifyIconW`).
//! Direct Win32 COM / USER32 / SHELL32 FFI with zero extra crates.

pub(super) const OVERLAY_SIZE: usize = 16;

const OUTLINE_RGB: [u8; 3] = [0x14, 0x14, 0x16];
const WORKING_RGB: [u8; 3] = [0xD4, 0xD4, 0xD8];
const ATTENTION_RGB: [u8; 3] = [0x60, 0xA5, 0xFA];
const FAILED_RGB: [u8; 3] = [0xCF, 0x66, 0x79];
const COMPLETED_RGB: [u8; 3] = [0xE4, 0xE4, 0xE7];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum TaskbarState {
    #[default]
    Idle,
    Working,
    NeedsAttention,
    Failed,
    Completed,
}

impl TaskbarState {
    pub(super) fn tooltip(self) -> &'static str {
        match self {
            Self::Idle => "Codex Rust",
            Self::Working => "Codex Rust — Выполнение…",
            Self::NeedsAttention => "Codex Rust — Требуется внимание",
            Self::Failed => "Codex Rust — Ошибка",
            Self::Completed => "Codex Rust — Готово",
        }
    }

    pub(super) fn description(self) -> &'static str {
        match self {
            Self::Idle => "",
            Self::Working => "Выполнение",
            Self::NeedsAttention => "Требуется внимание",
            Self::Failed => "Ошибка",
            Self::Completed => "Готово",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum TrayCommand {
    Open,
    OpenChat(String),
    NewChat,
    Exit,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TrayChatItem {
    pub key: String,
    pub title: String,
    pub subtitle: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TrayMenuState {
    pub unread: Vec<TrayChatItem>,
    pub recent: Vec<TrayChatItem>,
}

fn format_menu_label(item: &TrayChatItem) -> String {
    let title = item.title.trim();
    let title = if title.is_empty() { "Чат" } else { title };
    let title: String = title.chars().take(48).collect();
    let sub = item.subtitle.trim();
    if sub.is_empty() {
        title
    } else {
        let sub: String = sub.chars().take(28).collect();
        format!("{title} — {sub}")
    }
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn blend_over(dst: &mut [f32; 4], src_rgb: [u8; 3], src_a: f32) {
    let a = clamp01(src_a);
    if a <= 0.0 {
        return;
    }
    let out_a = a + dst[3] * (1.0 - a);
    if out_a <= 1e-6 {
        *dst = [0.0; 4];
        return;
    }
    for i in 0..3 {
        let s = src_rgb[i] as f32 / 255.0;
        dst[i] = (s * a + dst[i] * dst[3] * (1.0 - a)) / out_a;
    }
    dst[3] = out_a;
}

fn angle_diff(a: f32, b: f32) -> f32 {
    let mut d = (a - b) % std::f32::consts::TAU;
    if d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    if d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    d.abs()
}

fn arc_distance(px: f32, py: f32, radius: f32, center_angle: f32, half_span: f32) -> f32 {
    let dx = px - 8.0;
    let dy = py - 8.0;
    let r = (dx * dx + dy * dy).sqrt();
    let ang = dy.atan2(dx);
    if angle_diff(ang, center_angle) <= half_span {
        (r - radius).abs()
    } else {
        let a1 = center_angle - half_span;
        let a2 = center_angle + half_span;
        let d1 = ((dx - radius * a1.cos()).powi(2) + (dy - radius * a1.sin()).powi(2)).sqrt();
        let d2 = ((dx - radius * a2.cos()).powi(2) + (dy - radius * a2.sin()).powi(2)).sqrt();
        d1.min(d2)
    }
}

/// Renders a crisp static 4x4 supersampled 16x16 RGBA overlay badge with a subtle
/// `#141416` outline so it remains readable on both dark and light Windows taskbars
/// without spamming `SetOverlayIcon` on the main thread.
pub(super) fn render_overlay_rgba(state: TaskbarState, _frame: usize) -> [u8; OVERLAY_SIZE * OVERLAY_SIZE * 4] {
    let mut out = [0u8; OVERLAY_SIZE * OVERLAY_SIZE * 4];
    if state == TaskbarState::Idle {
        return out;
    }
    let samples = 4usize;
    let inv = 1.0 / (samples * samples) as f32;
    let half_span = 125.0_f32.to_radians();

    for y in 0..OVERLAY_SIZE {
        for x in 0..OVERLAY_SIZE {
            let mut acc = [0.0_f32; 4];
            for sy in 0..samples {
                for sx in 0..samples {
                    let fx = x as f32 + (sx as f32 + 0.5) / samples as f32;
                    let fy = y as f32 + (sy as f32 + 0.5) / samples as f32;
                    let mut p = [0.0_f32; 4];
                    match state {
                        TaskbarState::Idle => {}
                        TaskbarState::Working => {
                            let d = arc_distance(fx, fy, 5.2, -std::f32::consts::FRAC_PI_4, half_span);
                            if d <= 2.25 {
                                blend_over(&mut p, OUTLINE_RGB, 0.92);
                            }
                            if d <= 1.25 {
                                blend_over(&mut p, WORKING_RGB, 1.0);
                            }
                        }
                        TaskbarState::NeedsAttention | TaskbarState::Failed => {
                            let dist = ((fx - 8.0).powi(2) + (fy - 8.0).powi(2)).sqrt();
                            let color = if state == TaskbarState::NeedsAttention {
                                ATTENTION_RGB
                            } else {
                                FAILED_RGB
                            };
                            if dist <= 5.8 {
                                blend_over(&mut p, OUTLINE_RGB, 0.94);
                            }
                            if dist <= 4.3 {
                                blend_over(&mut p, color, 1.0);
                            }
                        }
                        TaskbarState::Completed => {
                            let dist = ((fx - 8.0).powi(2) + (fy - 8.0).powi(2)).sqrt();
                            if dist <= 5.3 {
                                blend_over(&mut p, OUTLINE_RGB, 0.92);
                            }
                            if dist <= 3.9 {
                                blend_over(&mut p, COMPLETED_RGB, 1.0);
                            }
                        }
                    }
                    acc[0] += p[0] * p[3];
                    acc[1] += p[1] * p[3];
                    acc[2] += p[2] * p[3];
                    acc[3] += p[3];
                }
            }
            let a = clamp01(acc[3] * inv);
            let idx = (y * OVERLAY_SIZE + x) * 4;
            if a > 1e-4 {
                let premul_inv = inv / a;
                out[idx] = (clamp01(acc[0] * premul_inv) * 255.0).round() as u8;
                out[idx + 1] = (clamp01(acc[1] * premul_inv) * 255.0).round() as u8;
                out[idx + 2] = (clamp01(acc[2] * premul_inv) * 255.0).round() as u8;
                out[idx + 3] = (a * 255.0).round() as u8;
            }
        }
    }
    out
}

#[cfg(any(windows, test))]
pub(super) fn rgba_to_bgra_topdown(rgba: &[u8; OVERLAY_SIZE * OVERLAY_SIZE * 4]) -> [u8; OVERLAY_SIZE * OVERLAY_SIZE * 4] {
    let mut bgra = [0u8; OVERLAY_SIZE * OVERLAY_SIZE * 4];
    for chunk in 0..(OVERLAY_SIZE * OVERLAY_SIZE) {
        let i = chunk * 4;
        bgra[i] = rgba[i + 2];
        bgra[i + 1] = rgba[i + 1];
        bgra[i + 2] = rgba[i];
        bgra[i + 3] = rgba[i + 3];
    }
    bgra
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{
        collections::VecDeque,
        ffi::c_void,
        mem::size_of,
        ptr::{null, null_mut},
        sync::{Mutex, OnceLock},
    };

    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const CLSCTX_INPROC_SERVER: u32 = 0x1;
    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;

    const WM_NULL: u32 = 0x0000;
    const WM_APP: u32 = 0x8000;
    const WM_TRAY: u32 = WM_APP + 42;
    const WM_LBUTTONUP: usize = 0x0202;
    const WM_LBUTTONDBLCLK: usize = 0x0203;
    const WM_RBUTTONUP: usize = 0x0205;
    const WM_CONTEXTMENU: usize = 0x007B;
    const NIN_BALLOONUSERCLICK: usize = 0x0405;

    const NIM_ADD: u32 = 0x0000_0000;
    const NIM_MODIFY: u32 = 0x0000_0001;
    const NIM_DELETE: u32 = 0x0000_0002;
    const NIF_MESSAGE: u32 = 0x0000_0001;
    const NIF_ICON: u32 = 0x0000_0002;
    const NIF_TIP: u32 = 0x0000_0004;
    const NIF_INFO: u32 = 0x0000_0010;
    const NIIF_INFO: u32 = 0x0000_0001;
    const NIIF_USER: u32 = 0x0000_0004;
    const NIIF_NOSOUND: u32 = 0x0000_0010;
    const NIIF_LARGE_ICON: u32 = 0x0000_0020;

    const MF_STRING: u32 = 0x0000_0000;
    const MF_GRAYED: u32 = 0x0000_0001;
    const MF_DISABLED: u32 = 0x0000_0002;
    const MF_SEPARATOR: u32 = 0x0000_0800;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const TPM_BOTTOMALIGN: u32 = 0x0020;
    const TPM_RETURNCMD: u32 = 0x0100;
    const TPM_NONOTIFY: u32 = 0x0080;

    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;

    const HWND_MESSAGE: isize = -3;
    const TRAY_ICON_ID: u32 = 1;
    const CMD_OPEN: usize = 1001;
    const CMD_NEW_CHAT: usize = 1002;
    const CMD_EXIT: usize = 1003;
    const CMD_CHAT_BASE: usize = 2000;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    const CLSID_TASKBAR_LIST: Guid = Guid {
        data1: 0x56fd_f344,
        data2: 0xfd6d,
        data3: 0x11d0,
        data4: [0x95, 0x8a, 0x00, 0x60, 0x97, 0xc9, 0xa0, 0x90],
    };

    const IID_ITASKBAR_LIST3: Guid = Guid {
        data1: 0xea1a_fb91,
        data2: 0x9e28,
        data3: 0x4b86,
        data4: [0x90, 0xe9, 0x9e, 0x9f, 0x8a, 0x5e, 0xef, 0xaf],
    };

    #[repr(C)]
    struct ComObject {
        vtbl: *const *const c_void,
    }

    type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
    type HrInitFn = unsafe extern "system" fn(*mut c_void) -> i32;
    type SetOverlayIconFn =
        unsafe extern "system" fn(*mut c_void, isize, isize, *const u16) -> i32;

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
        header: BitmapInfoHeader,
        colors: [u32; 1],
    }

    #[repr(C)]
    struct IconInfo {
        f_icon: i32,
        x_hotspot: u32,
        y_hotspot: u32,
        hbm_mask: isize,
        hbm_color: isize,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(isize, u32, usize, isize) -> isize>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: isize,
        h_icon: isize,
        h_cursor: isize,
        hbr_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    struct NotifyIconDataW {
        cb_size: u32,
        h_wnd: isize,
        u_id: u32,
        u_flags: u32,
        u_callback_message: u32,
        h_icon: isize,
        sz_tip: [u16; 128],
        dw_state: u32,
        dw_state_mask: u32,
        sz_info: [u16; 256],
        u_version: u32,
        sz_info_title: [u16; 64],
        dw_info_flags: u32,
        guid_item: Guid,
        h_balloon_icon: isize,
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoCreateInstance(
            rclsid: *const Guid,
            p_unk_outer: *mut c_void,
            dw_cls_context: u32,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(hdc: isize) -> isize;
        fn DeleteDC(hdc: isize) -> i32;
        fn CreateDIBSection(
            hdc: isize,
            pbmi: *const BitmapInfo,
            usage: u32,
            ppv_bits: *mut *mut c_void,
            h_section: isize,
            offset: u32,
        ) -> isize;
        fn CreateBitmap(n_width: i32, n_height: i32, n_planes: u32, n_bit_count: u32, lp_bits: *const c_void) -> isize;
        fn DeleteObject(ho: isize) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
        fn CreateIconIndirect(piconinfo: *const IconInfo) -> isize;
        fn DestroyIcon(hicon: isize) -> i32;
        fn RegisterClassW(lp_wnd_class: *const WndClassW) -> u16;
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            h_wnd_parent: isize,
            h_menu: isize,
            h_instance: isize,
            lp_param: *mut c_void,
        ) -> isize;
        fn DestroyWindow(hwnd: isize) -> i32;
        fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn CreatePopupMenu() -> isize;
        fn AppendMenuW(h_menu: isize, u_flags: u32, u_id_new_item: usize, lp_new_item: *const u16) -> i32;
        fn TrackPopupMenu(
            h_menu: isize,
            u_flags: u32,
            x: i32,
            y: i32,
            n_reserved: i32,
            hwnd: isize,
            prc_rect: *const c_void,
        ) -> i32;
        fn DestroyMenu(h_menu: isize) -> i32;
        fn GetCursorPos(lp_point: *mut Point) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn Shell_NotifyIconW(dw_message: u32, lp_data: *const NotifyIconDataW) -> i32;
        fn ExtractIconExW(
            lpsz_file: *const u16,
            n_icon_index: i32,
            phicon_large: *mut isize,
            phicon_small: *mut isize,
            n_icons: u32,
        ) -> u32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
    }

    fn wide_z(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn copy_tip(dst: &mut [u16; 128], text: &str) {
        dst.fill(0);
        for (i, ch) in text.encode_utf16().take(127).enumerate() {
            dst[i] = ch;
        }
    }

    fn copy_utf16_fixed<const N: usize>(dst: &mut [u16; N], text: &str) {
        dst.fill(0);
        for (i, ch) in text.encode_utf16().take(N.saturating_sub(1)).enumerate() {
            dst[i] = ch;
        }
    }

    fn create_hicon_from_rgba(rgba: &[u8; OVERLAY_SIZE * OVERLAY_SIZE * 4]) -> Option<isize> {
        let bgra = rgba_to_bgra_topdown(rgba);
        unsafe {
            let screen_dc = GetDC(0);
            let mem_dc = CreateCompatibleDC(screen_dc);
            if screen_dc != 0 {
                ReleaseDC(0, screen_dc);
            }
            if mem_dc == 0 {
                return None;
            }
            let bmi = BitmapInfo {
                header: BitmapInfoHeader {
                    bi_size: size_of::<BitmapInfoHeader>() as u32,
                    bi_width: OVERLAY_SIZE as i32,
                    bi_height: -(OVERLAY_SIZE as i32),
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: BI_RGB,
                    bi_size_image: 0,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                colors: [0],
            };
            let mut bits: *mut c_void = null_mut();
            let color_bmp = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, 0, 0);
            let mask_bytes = [0u8; OVERLAY_SIZE * 4];
            let mask_bmp = CreateBitmap(
                OVERLAY_SIZE as i32,
                OVERLAY_SIZE as i32,
                1,
                1,
                mask_bytes.as_ptr().cast(),
            );
            let mut hicon = 0;
            if color_bmp != 0 && !bits.is_null() && mask_bmp != 0 {
                std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len());
                let info = IconInfo {
                    f_icon: 1,
                    x_hotspot: 0,
                    y_hotspot: 0,
                    hbm_mask: mask_bmp,
                    hbm_color: color_bmp,
                };
                hicon = CreateIconIndirect(&info);
            }
            if mask_bmp != 0 {
                DeleteObject(mask_bmp);
            }
            if color_bmp != 0 {
                DeleteObject(color_bmp);
            }
            DeleteDC(mem_dc);
            (hicon != 0).then_some(hicon)
        }
    }

    fn load_tray_app_icon() -> Option<isize> {
        let exe = std::env::current_exe().ok()?;
        let wide = wide_z(&exe.to_string_lossy());
        let mut small: isize = 0;
        let count = unsafe { ExtractIconExW(wide.as_ptr(), 0, null_mut(), &mut small, 1) };
        if count > 0 && small != 0 {
            return Some(small);
        }
        let fallback = render_overlay_rgba(TaskbarState::Working, 0);
        create_hicon_from_rgba(&fallback)
    }

    fn tray_queue() -> &'static Mutex<VecDeque<TrayCommand>> {
        static Q: OnceLock<Mutex<VecDeque<TrayCommand>>> = OnceLock::new();
        Q.get_or_init(Default::default)
    }

    fn tray_sender() -> &'static Mutex<Option<async_channel::Sender<TrayCommand>>> {
        static TX: OnceLock<Mutex<Option<async_channel::Sender<TrayCommand>>>> = OnceLock::new();
        TX.get_or_init(Default::default)
    }

    fn tray_menu_state() -> &'static Mutex<TrayMenuState> {
        static M: OnceLock<Mutex<TrayMenuState>> = OnceLock::new();
        M.get_or_init(Default::default)
    }

    fn tray_toast_key() -> &'static Mutex<Option<String>> {
        static K: OnceLock<Mutex<Option<String>>> = OnceLock::new();
        K.get_or_init(Default::default)
    }

    pub(super) fn set_tray_sender(tx: async_channel::Sender<TrayCommand>) {
        if let Ok(mut slot) = tray_sender().lock() {
            *slot = Some(tx);
        }
    }

    pub(super) fn set_tray_menu_state(state: TrayMenuState) {
        if let Ok(mut slot) = tray_menu_state().lock() {
            *slot = state;
        }
    }

    fn push_tray_cmd(cmd: TrayCommand) {
        if let Ok(guard) = tray_sender().lock()
            && let Some(tx) = guard.as_ref()
            && tx.try_send(cmd.clone()).is_ok()
        {
            return;
        }
        if let Ok(mut q) = tray_queue().lock() {
            q.push_back(cmd);
        }
    }

    pub(super) fn drain_tray_cmds() -> Vec<TrayCommand> {
        let Ok(mut q) = tray_queue().lock() else {
            return Vec::new();
        };
        q.drain(..).collect()
    }

    unsafe fn show_tray_menu(hwnd: isize) {
        use std::sync::atomic::{AtomicBool, Ordering};
        static MENU_OPEN: AtomicBool = AtomicBool::new(false);
        if MENU_OPEN
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        struct ResetGuard(&'static AtomicBool);
        impl Drop for ResetGuard {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let _guard = ResetGuard(&MENU_OPEN);

        let menu = unsafe { CreatePopupMenu() };
        if menu == 0 {
            return;
        }
        let snapshot = tray_menu_state()
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        let mut chat_keys: Vec<String> = Vec::new();
        unsafe {
            let mut has_chats = false;
            if !snapshot.unread.is_empty() {
                has_chats = true;
                let hdr = wide_z("Непрочитанные");
                AppendMenuW(menu, MF_STRING | MF_GRAYED | MF_DISABLED, 0, hdr.as_ptr());
                for item in snapshot.unread.iter().take(6) {
                    let id = CMD_CHAT_BASE + chat_keys.len();
                    chat_keys.push(item.key.clone());
                    let text = wide_z(&format_menu_label(item));
                    AppendMenuW(menu, MF_STRING, id, text.as_ptr());
                }
            }
            if !snapshot.recent.is_empty() {
                if has_chats {
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                }
                has_chats = true;
                let hdr = wide_z("Недавние");
                AppendMenuW(menu, MF_STRING | MF_GRAYED | MF_DISABLED, 0, hdr.as_ptr());
                for item in snapshot.recent.iter().take(6) {
                    let id = CMD_CHAT_BASE + chat_keys.len();
                    chat_keys.push(item.key.clone());
                    let text = wide_z(&format_menu_label(item));
                    AppendMenuW(menu, MF_STRING, id, text.as_ptr());
                }
            }
            if has_chats {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
            let new_s = wide_z("Новый чат");
            let open_s = wide_z("Открыть");
            let exit_s = wide_z("Выход");
            AppendMenuW(menu, MF_STRING, CMD_NEW_CHAT, new_s.as_ptr());
            AppendMenuW(menu, MF_STRING, CMD_OPEN, open_s.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, CMD_EXIT, exit_s.as_ptr());
            let mut pt = Point { x: 0, y: 0 };
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_RETURNCMD | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                0,
                hwnd,
                null(),
            ) as usize;
            let _ = PostMessageW(hwnd, WM_NULL, 0, 0);
            let _ = DestroyMenu(menu);
            match cmd {
                CMD_OPEN => push_tray_cmd(TrayCommand::Open),
                CMD_NEW_CHAT => push_tray_cmd(TrayCommand::NewChat),
                CMD_EXIT => push_tray_cmd(TrayCommand::Exit),
                id if id >= CMD_CHAT_BASE && (id - CMD_CHAT_BASE) < chat_keys.len() => {
                    push_tray_cmd(TrayCommand::OpenChat(chat_keys[id - CMD_CHAT_BASE].clone()));
                }
                _ => {}
            }
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: isize,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        if msg == WM_TRAY {
            let event = (lparam & 0xffff) as usize;
            if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                push_tray_cmd(TrayCommand::Open);
                return 0;
            }
            if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                unsafe { show_tray_menu(hwnd) };
                return 0;
            }
            if event == NIN_BALLOONUSERCLICK {
                let target = tray_toast_key().lock().ok().and_then(|mut k| k.take());
                if let Some(key) = target {
                    push_tray_cmd(TrayCommand::OpenChat(key));
                } else {
                    push_tray_cmd(TrayCommand::Open);
                }
                return 0;
            }
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    pub(super) struct WinTaskbar {
        taskbar: *mut c_void,
        init_failed: bool,
        icon_working: isize,
        icon_attention: isize,
        icon_failed: isize,
        icon_completed: isize,
        applied: Option<(isize, TaskbarState)>,
        tray_hwnd: isize,
        tray_icon: isize,
        tray_added: bool,
        tray_state: TaskbarState,
        hidden_to_tray: bool,
        was_minimized: bool,
    }

    impl Default for WinTaskbar {
        fn default() -> Self {
            Self {
                taskbar: null_mut(),
                init_failed: false,
                icon_working: 0,
                icon_attention: 0,
                icon_failed: 0,
                icon_completed: 0,
                applied: None,
                tray_hwnd: 0,
                tray_icon: 0,
                tray_added: false,
                tray_state: TaskbarState::Idle,
                hidden_to_tray: false,
                was_minimized: false,
            }
        }
    }

    impl WinTaskbar {
        fn ensure_taskbar(&mut self) -> bool {
            if !self.taskbar.is_null() {
                return true;
            }
            if self.init_failed {
                return false;
            }
            unsafe {
                let _ = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED);
                let mut ptr: *mut c_void = null_mut();
                let hr = CoCreateInstance(
                    &CLSID_TASKBAR_LIST,
                    null_mut(),
                    CLSCTX_INPROC_SERVER,
                    &IID_ITASKBAR_LIST3,
                    &mut ptr,
                );
                if hr < 0 || ptr.is_null() {
                    self.init_failed = true;
                    return false;
                }
                let obj = ptr.cast::<ComObject>();
                let hr_init: HrInitFn = std::mem::transmute(*(*obj).vtbl.add(3));
                if hr_init(ptr) < 0 {
                    let release: ReleaseFn = std::mem::transmute(*(*obj).vtbl.add(2));
                    let _ = release(ptr);
                    self.init_failed = true;
                    return false;
                }
                self.taskbar = ptr;
                true
            }
        }

        fn icon_for(&mut self, state: TaskbarState) -> isize {
            match state {
                TaskbarState::Idle => 0,
                TaskbarState::Working => {
                    if self.icon_working == 0 {
                        let rgba = render_overlay_rgba(state, 0);
                        self.icon_working = create_hicon_from_rgba(&rgba).unwrap_or(0);
                    }
                    self.icon_working
                }
                TaskbarState::NeedsAttention => {
                    if self.icon_attention == 0 {
                        let rgba = render_overlay_rgba(state, 0);
                        self.icon_attention = create_hicon_from_rgba(&rgba).unwrap_or(0);
                    }
                    self.icon_attention
                }
                TaskbarState::Failed => {
                    if self.icon_failed == 0 {
                        let rgba = render_overlay_rgba(state, 0);
                        self.icon_failed = create_hicon_from_rgba(&rgba).unwrap_or(0);
                    }
                    self.icon_failed
                }
                TaskbarState::Completed => {
                    if self.icon_completed == 0 {
                        let rgba = render_overlay_rgba(state, 0);
                        self.icon_completed = create_hicon_from_rgba(&rgba).unwrap_or(0);
                    }
                    self.icon_completed
                }
            }
        }

        pub(super) fn set_overlay(&mut self, hwnd: isize, state: TaskbarState) {
            let key = (hwnd, state);
            if self.applied == Some(key) {
                return;
            }
            if !self.ensure_taskbar() {
                return;
            }
            let hicon = self.icon_for(state);
            let desc = wide_z(state.description());
            let desc_ptr = if state == TaskbarState::Idle {
                null()
            } else {
                desc.as_ptr()
            };
            unsafe {
                let obj = self.taskbar.cast::<ComObject>();
                // ITaskbarList3::SetOverlayIcon is vtable slot 18.
                let set_overlay: SetOverlayIconFn = std::mem::transmute(*(*obj).vtbl.add(18));
                let _ = set_overlay(self.taskbar, hwnd, hicon, desc_ptr);
            }
            self.applied = Some(key);
        }

        fn ensure_tray_window(&mut self) -> bool {
            if self.tray_hwnd != 0 {
                return true;
            }
            let class_name = wide_z("CodexRustTrayHost");
            unsafe {
                let hinst = GetModuleHandleW(null());
                let wc = WndClassW {
                    style: 0,
                    lpfn_wnd_proc: Some(tray_wnd_proc),
                    cb_cls_extra: 0,
                    cb_wnd_extra: 0,
                    h_instance: hinst,
                    h_icon: 0,
                    h_cursor: 0,
                    hbr_background: 0,
                    lpsz_menu_name: null(),
                    lpsz_class_name: class_name.as_ptr(),
                };
                let _ = RegisterClassW(&wc);
                let hwnd = CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    class_name.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    0,
                    hinst,
                    null_mut(),
                );
                if hwnd != 0 {
                    self.tray_hwnd = hwnd;
                    true
                } else {
                    false
                }
            }
        }

        fn notify_data(&self, flags: u32, state: TaskbarState) -> NotifyIconDataW {
            let mut data = NotifyIconDataW {
                cb_size: size_of::<NotifyIconDataW>() as u32,
                h_wnd: self.tray_hwnd,
                u_id: TRAY_ICON_ID,
                u_flags: flags,
                u_callback_message: WM_TRAY,
                h_icon: self.tray_icon,
                sz_tip: [0; 128],
                dw_state: 0,
                dw_state_mask: 0,
                sz_info: [0; 256],
                u_version: 0,
                sz_info_title: [0; 64],
                dw_info_flags: 0,
                guid_item: Guid {
                    data1: 0,
                    data2: 0,
                    data3: 0,
                    data4: [0; 8],
                },
                h_balloon_icon: 0,
            };
            copy_tip(&mut data.sz_tip, state.tooltip());
            data
        }

        pub(super) fn sync_tray(&mut self, main_hwnd: isize, enabled: bool, state: TaskbarState) {
            if !enabled {
                if self.hidden_to_tray {
                    self.restore_window(main_hwnd);
                }
                self.remove_tray();
                self.was_minimized = false;
                return;
            }
            if !self.ensure_tray_window() {
                return;
            }
            if self.tray_icon == 0 {
                self.tray_icon = load_tray_app_icon().unwrap_or(0);
            }
            if !self.tray_added {
                let data = self.notify_data(NIF_MESSAGE | NIF_ICON | NIF_TIP, state);
                if unsafe { Shell_NotifyIconW(NIM_ADD, &data) } != 0 {
                    self.tray_added = true;
                    self.tray_state = state;
                }
            } else if self.tray_state != state {
                let data = self.notify_data(NIF_TIP, state);
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
                }
                self.tray_state = state;
            }
            let minimized = unsafe { IsIconic(main_hwnd) != 0 };
            if minimized && !self.was_minimized && !self.hidden_to_tray && self.tray_added {
                self.hide_to_tray(main_hwnd);
            }
            self.was_minimized = minimized;
        }

        pub(super) fn hide_to_tray(&mut self, main_hwnd: isize) {
            if self.tray_added {
                unsafe {
                    let _ = ShowWindow(main_hwnd, SW_HIDE);
                }
                self.hidden_to_tray = true;
                self.was_minimized = false;
            }
        }

        pub(super) fn restore_window(&mut self, main_hwnd: isize) {
            unsafe {
                let _ = ShowWindow(main_hwnd, SW_SHOW);
                if IsIconic(main_hwnd) != 0 {
                    let _ = ShowWindow(main_hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(main_hwnd);
            }
            self.hidden_to_tray = false;
            self.was_minimized = false;
        }

        pub(super) fn show_toast(
            &mut self,
            title: &str,
            body: &str,
            thread_key: Option<String>,
            state: TaskbarState,
        ) {
            if !self.ensure_tray_window() {
                return;
            }
            if self.tray_icon == 0 {
                self.tray_icon = load_tray_app_icon().unwrap_or(0);
            }
            if !self.tray_added {
                let data = self.notify_data(NIF_MESSAGE | NIF_ICON | NIF_TIP, state);
                if unsafe { Shell_NotifyIconW(NIM_ADD, &data) } != 0 {
                    self.tray_added = true;
                    self.tray_state = state;
                }
            }
            if !self.tray_added {
                return;
            }
            if let Ok(mut slot) = tray_toast_key().lock() {
                *slot = thread_key;
            }
            let mut data = self.notify_data(NIF_INFO, state);
            copy_utf16_fixed(&mut data.sz_info_title, title);
            copy_utf16_fixed(&mut data.sz_info, body);
            if self.tray_icon != 0 {
                data.h_balloon_icon = self.tray_icon;
                data.dw_info_flags = NIIF_USER | NIIF_NOSOUND | NIIF_LARGE_ICON;
            } else {
                data.dw_info_flags = NIIF_INFO | NIIF_NOSOUND;
            }
            unsafe {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
            }
        }

        pub(super) fn remove_tray(&mut self) {
            if self.tray_added && self.tray_hwnd != 0 {
                let data = self.notify_data(0, self.tray_state);
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_DELETE, &data);
                }
                self.tray_added = false;
            }
        }
    }

    impl Drop for WinTaskbar {
        fn drop(&mut self) {
            self.remove_tray();
            unsafe {
                if self.tray_hwnd != 0 {
                    let _ = DestroyWindow(self.tray_hwnd);
                    self.tray_hwnd = 0;
                }
                if self.tray_icon != 0 {
                    let _ = DestroyIcon(self.tray_icon);
                    self.tray_icon = 0;
                }
                for icon in [
                    &mut self.icon_working,
                    &mut self.icon_attention,
                    &mut self.icon_failed,
                    &mut self.icon_completed,
                ] {
                    if *icon != 0 {
                        let _ = DestroyIcon(*icon);
                        *icon = 0;
                    }
                }
                if !self.taskbar.is_null() {
                    let obj = self.taskbar.cast::<ComObject>();
                    let release: ReleaseFn = std::mem::transmute(*(*obj).vtbl.add(2));
                    let _ = release(self.taskbar);
                    self.taskbar = null_mut();
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;
    #[derive(Default)]
    pub(super) struct WinTaskbar;
    impl WinTaskbar {
        pub(super) fn set_overlay(&mut self, _: isize, _: TaskbarState) {}
        pub(super) fn sync_tray(&mut self, _: isize, _: bool, _: TaskbarState) {}
        pub(super) fn hide_to_tray(&mut self, _: isize) {}
        pub(super) fn restore_window(&mut self, _: isize) {}
        pub(super) fn show_toast(&mut self, _: &str, _: &str, _: Option<String>, _: TaskbarState) {}
        pub(super) fn remove_tray(&mut self) {}
    }
    pub(super) fn set_tray_sender(_: async_channel::Sender<TrayCommand>) {}
    pub(super) fn set_tray_menu_state(_: TrayMenuState) {}
    pub(super) fn drain_tray_cmds() -> Vec<TrayCommand> {
        Vec::new()
    }
}

pub(super) fn set_tray_sender(tx: async_channel::Sender<TrayCommand>) {
    platform::set_tray_sender(tx);
}

#[derive(Default)]
pub(super) struct Controller {
    inner: platform::WinTaskbar,
    last_menu: Option<TrayMenuState>,
}

impl Controller {
    pub(super) fn sync(
        &mut self,
        hwnd: isize,
        state: TaskbarState,
        tray_enabled: bool,
    ) {
        self.inner.set_overlay(hwnd, state);
        self.inner.sync_tray(hwnd, tray_enabled, state);
    }

    pub(super) fn set_menu_state(&mut self, menu: TrayMenuState) {
        if self.last_menu.as_ref() != Some(&menu) {
            platform::set_tray_menu_state(menu.clone());
            self.last_menu = Some(menu);
        }
    }

    pub(super) fn show_toast(
        &mut self,
        title: &str,
        body: &str,
        thread_key: Option<String>,
        state: TaskbarState,
    ) {
        self.inner.show_toast(title, body, thread_key, state);
    }

    pub(super) fn hide_to_tray(&mut self, hwnd: isize) {
        self.inner.hide_to_tray(hwnd);
    }

    pub(super) fn restore_window(&mut self, hwnd: isize) {
        self.inner.restore_window(hwnd);
    }

    pub(super) fn remove_tray(&mut self) {
        self.inner.remove_tray();
    }

    pub(super) fn drain_commands(&self) -> Vec<TrayCommand> {
        platform::drain_tray_cmds()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count_opaque(rgba: &[u8; OVERLAY_SIZE * OVERLAY_SIZE * 4]) -> usize {
        rgba.chunks_exact(4).filter(|p| p[3] > 0).count()
    }

    fn has_color_near(
        rgba: &[u8; OVERLAY_SIZE * OVERLAY_SIZE * 4],
        target: [u8; 3],
        tol: i16,
    ) -> bool {
        rgba.chunks_exact(4).any(|p| {
            p[3] > 180
                && (p[0] as i16 - target[0] as i16).abs() <= tol
                && (p[1] as i16 - target[1] as i16).abs() <= tol
                && (p[2] as i16 - target[2] as i16).abs() <= tol
        })
    }

    #[test]
    fn overlay_rgba_masks_match_requested_states_and_palette() {
        let idle = render_overlay_rgba(TaskbarState::Idle, 0);
        assert_eq!(count_opaque(&idle), 0);

        let working_0 = render_overlay_rgba(TaskbarState::Working, 0);
        let working_2 = render_overlay_rgba(TaskbarState::Working, 2);
        assert!(count_opaque(&working_0) > 20);
        assert_eq!(working_0, working_2, "working badge must be static");
        assert!(has_color_near(&working_0, WORKING_RGB, 24));
        assert!(has_color_near(&working_0, OUTLINE_RGB, 24));

        let attn = render_overlay_rgba(TaskbarState::NeedsAttention, 0);
        assert!(has_color_near(&attn, ATTENTION_RGB, 16));
        assert!(has_color_near(&attn, OUTLINE_RGB, 24));

        let failed = render_overlay_rgba(TaskbarState::Failed, 0);
        assert!(has_color_near(&failed, FAILED_RGB, 16));
        assert!(has_color_near(&failed, OUTLINE_RGB, 24));

        let done = render_overlay_rgba(TaskbarState::Completed, 0);
        assert!(has_color_near(&done, COMPLETED_RGB, 16));
        assert!(has_color_near(&done, OUTLINE_RGB, 24));

        let bgra = rgba_to_bgra_topdown(&attn);
        assert_eq!(bgra[0], attn[2]);
        assert_eq!(bgra[2], attn[0]);
        assert_eq!(bgra[3], attn[3]);
    }

    #[test]
    fn tray_menu_label_formats_title_and_project_subtitle() {
        let with_sub = TrayChatItem {
            key: "t1".into(),
            title: "Полировка UI".into(),
            subtitle: "CodexRust".into(),
        };
        assert_eq!(format_menu_label(&with_sub), "Полировка UI — CodexRust");
        let empty = TrayChatItem::default();
        assert_eq!(format_menu_label(&empty), "Чат");
    }
}
