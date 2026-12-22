//! Minimalist taskbar overlay badges (`ITaskbarList3`), native Windows WinRT
//! Toast notifications (`ToastNotificationManager`), and custom dark rounded
//! system tray popup menu (`Shell_NotifyIconW` + borderless Win32 card).
//! Direct Win32 / WinRT COM / USER32 / GDI32 / DWMAPI / SHELL32 FFI, zero extra crates.

pub(super) const OVERLAY_SIZE: usize = 16;

const OUTLINE_RGB: [u8; 3] = [0x14, 0x14, 0x16];
const WORKING_RGB: [u8; 3] = [0xD4, 0xD4, 0xD8];
const ATTENTION_RGB: [u8; 3] = [0x60, 0xA5, 0xFA];
const FAILED_RGB: [u8; 3] = [0xCF, 0x66, 0x79];
const COMPLETED_RGB: [u8; 3] = [0xE4, 0xE4, 0xE7];
const UNREAD_BG_RGB: [u8; 3] = [0x18, 0x18, 0x1B];
const UNREAD_BORDER_RGB: [u8; 3] = [0x52, 0x52, 0x5B];
const UNREAD_FG_RGB: [u8; 3] = [0xF4, 0xF4, 0xF5];

const BADGE_OUTER_R: f32 = 7.4;
const BADGE_INNER_R: f32 = 6.1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum TaskbarState {
    #[default]
    Idle,
    Working,
    NeedsAttention,
    Failed,
    Completed,
    /// Unread chat count (`1..=9`, or `>= 10` rendered as `"9+"`).
    Unread(u8),
}

impl TaskbarState {
    pub(super) fn tooltip(self) -> &'static str {
        match self {
            Self::Idle => "Codex Rust",
            Self::Working => "Codex Rust — Выполнение…",
            Self::NeedsAttention => "Codex Rust — Требуется внимание",
            Self::Failed => "Codex Rust — Ошибка",
            Self::Completed => "Codex Rust — Готово",
            Self::Unread(_) => "Codex Rust — Непрочитанные чаты",
        }
    }

    pub(super) fn description(self) -> &'static str {
        match self {
            Self::Idle => "",
            Self::Working => "Выполнение",
            Self::NeedsAttention => "Требуется внимание",
            Self::Failed => "Ошибка",
            Self::Completed => "Готово",
            Self::Unread(_) => "Непрочитанные чаты",
        }
    }
}

/// Only closing the window (`×`) hides to tray when `minimize_to_tray` is enabled.
pub(super) fn should_hide_to_tray_on_close(force_close: bool, minimize_to_tray: bool) -> bool {
    !force_close && minimize_to_tray
}

/// Minimizing (`_`) or clicking the taskbar button must always minimize normally.
#[allow(dead_code)]
pub(super) fn should_hide_to_tray_on_minimize(_minimize_to_tray: bool) -> bool {
    false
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

#[cfg(test)]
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

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && c != '\n' && c != '\r' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn blend_over(dst: &mut [f32; 4], src_rgb: [u8; 3], src_a: f32) {
    let sa = clamp01(src_a);
    let da = dst[3];
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-5 {
        *dst = [0.0; 4];
        return;
    }
    for i in 0..3 {
        let s = src_rgb[i] as f32 / 255.0;
        dst[i] = (s * sa + dst[i] * da * (1.0 - sa)) / out_a;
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
    d
}

fn arc_distance(px: f32, py: f32, radius: f32, center_angle: f32, half_span: f32) -> f32 {
    let dx = px - 8.0;
    let dy = py - 8.0;
    let dist = (dx * dx + dy * dy).sqrt();
    let ang = dy.atan2(dx);
    let diff = angle_diff(ang, center_angle).abs();
    if diff <= half_span {
        (dist - radius).abs()
    } else {
        let a0 = center_angle - half_span;
        let a1 = center_angle + half_span;
        let d0 = ((px - (8.0 + radius * a0.cos())).powi(2)
            + (py - (8.0 + radius * a0.sin())).powi(2))
        .sqrt();
        let d1 = ((px - (8.0 + radius * a1.cos())).powi(2)
            + (py - (8.0 + radius * a1.sin())).powi(2))
        .sqrt();
        d0.min(d1)
    }
}

/// Crisp 5x7 bitmaps for digits `1..=9` centered inside the dark unread circle.
fn digit_5x7(d: u8) -> [u8; 7] {
    match d {
        1 => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        2 => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        3 => [0b01110, 0b10001, 0b00001, 0b00110, 0b00001, 0b10001, 0b01110],
        4 => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        5 => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        6 => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        7 => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        8 => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        _ => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
    }
}

fn unread_glyph_hit(count: u8, fx: f32, fy: f32) -> bool {
    if count >= 10 {
        // Compact integer-aligned "9+" glyph (left: 4x6 '9', right: 3x3 '+').
        const NINE: [u8; 6] = [0b0110, 0b1001, 0b0111, 0b0001, 0b0010, 0b0100];
        let lx = fx - 4.0;
        let ly = fy - 5.0;
        if lx >= 0.0 && lx < 4.0 && ly >= 0.0 && ly < 6.0 {
            let row = NINE[ly as usize];
            if (row & (1 << (3 - lx as usize))) != 0 {
                return true;
            }
        }
        let px = fx - 9.0;
        let py = fy - 6.0;
        if px >= 0.0 && px < 3.0 && py >= 0.0 && py < 3.0 {
            let ix = px as usize;
            let iy = py as usize;
            if ix == 1 || iy == 1 {
                return true;
            }
        }
        false
    } else {
        // Integer-aligned 5x7 digit bitmap for razor-sharp white strokes in 16x16.
        let rows = digit_5x7(count.clamp(1, 9));
        let gx = fx - 5.0;
        let gy = fy - 5.0;
        if gx >= 0.0 && gx < 5.0 && gy >= 0.0 && gy < 7.0 {
            let row = rows[gy as usize];
            (row & (1 << (4 - gx as usize))) != 0
        } else {
            false
        }
    }
}

/// Renders a crisp static 4x4 supersampled 16x16 RGBA overlay badge with uniform
/// outer radius (`BADGE_OUTER_R = 7.4`) across every state.
pub(super) fn render_overlay_rgba(
    state: TaskbarState,
    _frame: usize,
) -> [u8; OVERLAY_SIZE * OVERLAY_SIZE * 4] {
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
                            let d = arc_distance(
                                fx,
                                fy,
                                5.4,
                                -std::f32::consts::FRAC_PI_4,
                                half_span,
                            );
                            if d <= BADGE_OUTER_R - 5.4 {
                                blend_over(&mut p, OUTLINE_RGB, 0.92);
                            }
                            if d <= 1.15 {
                                blend_over(&mut p, WORKING_RGB, 1.0);
                            }
                        }
                        TaskbarState::NeedsAttention
                        | TaskbarState::Failed
                        | TaskbarState::Completed => {
                            let dist = ((fx - 8.0).powi(2) + (fy - 8.0).powi(2)).sqrt();
                            let color = match state {
                                TaskbarState::NeedsAttention => ATTENTION_RGB,
                                TaskbarState::Failed => FAILED_RGB,
                                _ => COMPLETED_RGB,
                            };
                            if dist <= BADGE_OUTER_R {
                                blend_over(&mut p, OUTLINE_RGB, 0.94);
                            }
                            if dist <= BADGE_INNER_R {
                                blend_over(&mut p, color, 1.0);
                            }
                        }
                        TaskbarState::Unread(count) => {
                            let dist = ((fx - 8.0).powi(2) + (fy - 8.0).powi(2)).sqrt();
                            if dist <= BADGE_OUTER_R {
                                blend_over(&mut p, UNREAD_BORDER_RGB, 0.95);
                            }
                            if dist <= BADGE_INNER_R + 0.55 {
                                blend_over(&mut p, UNREAD_BG_RGB, 1.0);
                            }
                            if unread_glyph_hit(count, fx, fy) {
                                blend_over(&mut p, UNREAD_FG_RGB, 1.0);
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
pub(super) fn rgba_to_bgra_topdown(
    rgba: &[u8; OVERLAY_SIZE * OVERLAY_SIZE * 4],
) -> [u8; OVERLAY_SIZE * OVERLAY_SIZE * 4] {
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
        mem::{size_of, zeroed},
        path::PathBuf,
        ptr::{null, null_mut},
        sync::{
            Mutex, OnceLock,
            atomic::{AtomicUsize, Ordering},
        },
    };

    const APP_USER_MODEL_ID: &str = "CodexRust.Desktop";

    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const RO_INIT_SINGLETHREADED: u32 = 0;
    const CLSCTX_INPROC_SERVER: u32 = 0x1;
    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;

    const WM_DESTROY: u32 = 0x0002;
    const WM_ACTIVATE: u32 = 0x0006;
    const WM_KILLFOCUS: u32 = 0x0008;
    const WM_PAINT: u32 = 0x000F;
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONUP: usize = 0x0202;
    const WM_LBUTTONUP_U32: u32 = 0x0202;
    const WM_LBUTTONDBLCLK: usize = 0x0203;
    const WM_RBUTTONUP: usize = 0x0205;
    const WM_CONTEXTMENU: usize = 0x007B;
    const WM_MOUSELEAVE: u32 = 0x02A3;
    const WM_APP: u32 = 0x8000;
    const WM_TRAY: u32 = WM_APP + 42;
    const NIN_BALLOONUSERCLICK: usize = 0x0405;

    const WA_INACTIVE: usize = 0;
    const VK_RETURN: usize = 0x0D;
    const VK_ESCAPE: usize = 0x1B;
    const VK_UP: usize = 0x26;
    const VK_DOWN: usize = 0x28;

    const WS_POPUP: u32 = 0x8000_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;

    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const MONITOR_DEFAULTTONEAREST: u32 = 2;

    const TME_LEAVE: u32 = 0x0000_0002;
    const TRANSPARENT: i32 = 1;
    const PS_SOLID: i32 = 0;
    const NULL_BRUSH: i32 = 5;
    const SRCCOPY: u32 = 0x00CC_0020;

    const DT_LEFT: u32 = 0x0000_0000;
    const DT_RIGHT: u32 = 0x0000_0002;
    const DT_VCENTER: u32 = 0x0000_0004;
    const DT_SINGLELINE: u32 = 0x0000_0020;
    const DT_NOPREFIX: u32 = 0x0000_0800;
    const DT_END_ELLIPSIS: u32 = 0x0000_8000;

    const CLEARTYPE_QUALITY: u32 = 5;
    const FW_NORMAL: i32 = 400;
    const FW_SEMIBOLD: i32 = 600;
    const DEFAULT_CHARSET: u32 = 1;
    const IDC_ARROW: usize = 32512;

    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWCP_ROUND: u32 = 2;

    const HKEY_CURRENT_USER: isize = -2147483647; // 0x80000001
    const KEY_WRITE: u32 = 0x20006;
    const REG_SZ: u32 = 1;
    const REG_DWORD: u32 = 4;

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

    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;

    const HWND_MESSAGE: isize = -3;
    const HWND_TOPMOST: isize = -1;
    const TRAY_ICON_ID: u32 = 1;

    const S_OK: i32 = 0;
    const E_NOINTERFACE: i32 = 0x8000_4002_u32 as i32;
    const RPC_E_CHANGED_MODE: i32 = 0x8001_0106_u32 as i32;
    const VT_LPWSTR: u16 = 31;

    #[repr(C)]
    #[derive(Clone, Copy, PartialEq, Eq)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    const IID_IUNKNOWN: Guid = Guid {
        data1: 0x0000_0000,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_IAGILE_OBJECT: Guid = Guid {
        data1: 0x94ea_2b94,
        data2: 0xe9cc,
        data3: 0x49e0,
        data4: [0xc0, 0xff, 0xee, 0x64, 0xca, 0x8f, 0x5b, 0x90],
    };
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
    const CLSID_SHELL_LINK: Guid = Guid {
        data1: 0x0002_1401,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_ISHELL_LINK_W: Guid = Guid {
        data1: 0x0002_14f9,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_IPERSIST_FILE: Guid = Guid {
        data1: 0x0000_010b,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_IPROPERTY_STORE: Guid = Guid {
        data1: 0x886d_8eeb,
        data2: 0x8cf2,
        data3: 0x4446,
        data4: [0x8d, 0x02, 0xcd, 0xba, 0x1d, 0xbd, 0xcf, 0x99],
    };
    const IID_IXML_DOCUMENT_IO: Guid = Guid {
        data1: 0x6cd0_e74e,
        data2: 0xee65,
        data3: 0x4489,
        data4: [0x9e, 0xbf, 0xca, 0x43, 0xe8, 0x7b, 0xa6, 0x37],
    };
    const IID_ITOAST_NOTIFICATION_MANAGER_STATICS: Guid = Guid {
        data1: 0x50ac_103f,
        data2: 0xd235,
        data3: 0x4598,
        data4: [0xbb, 0xef, 0x98, 0xfe, 0x4d, 0x1a, 0x3a, 0xd4],
    };
    const IID_ITOAST_NOTIFICATION_FACTORY: Guid = Guid {
        data1: 0x0412_4b20,
        data2: 0x82c6,
        data3: 0x4229,
        data4: [0xb1, 0x09, 0xfd, 0x9e, 0xd4, 0x66, 0x2b, 0x53],
    };
    const IID_ITOAST_NOTIFICATION: Guid = Guid {
        data1: 0x997e_2675,
        data2: 0x059e,
        data3: 0x4e60,
        data4: [0x8b, 0x06, 0x17, 0x60, 0x91, 0x7c, 0x8b, 0x80],
    };
    // TypedEventHandler<Windows.UI.Notifications.ToastNotification, IInspectable>
    const IID_TOAST_ACTIVATED_HANDLER: Guid = Guid {
        data1: 0xab54_de2d,
        data2: 0x97d9,
        data3: 0x5528,
        data4: [0xb6, 0xad, 0x10, 0x5a, 0xfe, 0x15, 0x65, 0x30],
    };

    #[repr(C)]
    struct PropertyKey {
        fmtid: Guid,
        pid: u32,
    }
    const PKEY_APP_USER_MODEL_ID: PropertyKey = PropertyKey {
        fmtid: Guid {
            data1: 0x9f4c_2855,
            data2: 0x9f79,
            data3: 0x4b39,
            data4: [0xa8, 0xd0, 0xe1, 0xd4, 0x2d, 0xe1, 0xd5, 0xf3],
        },
        pid: 5,
    };

    #[repr(C)]
    struct PropVariant {
        vt: u16,
        reserved1: u16,
        reserved2: u16,
        reserved3: u16,
        ptr: *const u16,
        pad: u64,
    }

    #[repr(C)]
    struct ComObject {
        vtbl: *const *const c_void,
    }

    type QueryInterfaceFn =
        unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32;
    type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
    type HrInitFn = unsafe extern "system" fn(*mut c_void) -> i32;
    type SetOverlayIconFn =
        unsafe extern "system" fn(*mut c_void, isize, isize, *const u16) -> i32;
    type SetWideStrFn = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
    type SetIconLocFn = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32;
    type SaveFileFn = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32;
    type SetPropFn =
        unsafe extern "system" fn(*mut c_void, *const PropertyKey, *const PropVariant) -> i32;
    type LoadXmlFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
    type CreateNotifierWithIdFn =
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> i32;
    type CreateToastFn =
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> i32;
    type AddActivatedFn =
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut i64) -> i32;
    type ShowToastFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;

    #[repr(C)]
    struct ToastActivatedHandlerVtbl {
        query_interface: unsafe extern "system" fn(
            *mut ToastActivatedHandler,
            *const Guid,
            *mut *mut c_void,
        ) -> i32,
        add_ref: unsafe extern "system" fn(*mut ToastActivatedHandler) -> u32,
        release: unsafe extern "system" fn(*mut ToastActivatedHandler) -> u32,
        invoke: unsafe extern "system" fn(
            *mut ToastActivatedHandler,
            *mut c_void,
            *mut c_void,
        ) -> i32,
    }

    #[repr(C)]
    struct ToastActivatedHandler {
        vtbl: *const ToastActivatedHandlerVtbl,
        refs: AtomicUsize,
        thread_key: Option<String>,
    }

    unsafe extern "system" fn handler_qi(
        this: *mut ToastActivatedHandler,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> i32 {
        if ppv.is_null() || riid.is_null() {
            return E_NOINTERFACE;
        }
        let iid = unsafe { *riid };
        if iid == IID_IUNKNOWN || iid == IID_IAGILE_OBJECT || iid == IID_TOAST_ACTIVATED_HANDLER {
            unsafe {
                handler_add_ref(this);
                *ppv = this.cast();
            }
            S_OK
        } else {
            unsafe { *ppv = null_mut() };
            E_NOINTERFACE
        }
    }

    unsafe extern "system" fn handler_add_ref(this: *mut ToastActivatedHandler) -> u32 {
        unsafe { (*this).refs.fetch_add(1, Ordering::Relaxed) as u32 + 1 }
    }

    unsafe extern "system" fn handler_release(this: *mut ToastActivatedHandler) -> u32 {
        let prev = unsafe { (*this).refs.fetch_sub(1, Ordering::AcqRel) };
        if prev == 1 {
            unsafe {
                drop(Box::from_raw(this));
            }
        }
        prev.saturating_sub(1) as u32
    }

    unsafe extern "system" fn handler_invoke(
        this: *mut ToastActivatedHandler,
        _sender: *mut c_void,
        _args: *mut c_void,
    ) -> i32 {
        let key = unsafe { (*this).thread_key.clone() };
        if let Some(k) = key {
            push_tray_cmd(TrayCommand::OpenChat(k));
        } else {
            push_tray_cmd(TrayCommand::Open);
        }
        S_OK
    }

    static HANDLER_VTBL: ToastActivatedHandlerVtbl = ToastActivatedHandlerVtbl {
        query_interface: handler_qi,
        add_ref: handler_add_ref,
        release: handler_release,
        invoke: handler_invoke,
    };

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
    #[derive(Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
    }

    #[repr(C)]
    struct PaintStruct {
        hdc: isize,
        f_erase: i32,
        rc_paint: Rect,
        f_restore: i32,
        f_inc_update: i32,
        rgb_reserved: [u8; 32],
    }

    #[repr(C)]
    struct TrackMouseEvent {
        cb_size: u32,
        dw_flags: u32,
        hwnd_track: isize,
        dw_hover_time: u32,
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

    type RoInitializeFn = unsafe extern "system" fn(u32) -> i32;
    type WindowsCreateStringFn =
        unsafe extern "system" fn(*const u16, u32, *mut *mut c_void) -> i32;
    type WindowsDeleteStringFn = unsafe extern "system" fn(*mut c_void) -> i32;
    type RoActivateInstanceFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
    type RoGetActivationFactoryFn =
        unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32;

    struct CombaseApi {
        ro_init: RoInitializeFn,
        create_str: WindowsCreateStringFn,
        delete_str: WindowsDeleteStringFn,
        activate: RoActivateInstanceFn,
        get_factory: RoGetActivationFactoryFn,
    }

    fn combase_api() -> Option<&'static CombaseApi> {
        static API: OnceLock<Option<CombaseApi>> = OnceLock::new();
        API.get_or_init(|| unsafe {
            let dll = wide_z("combase.dll");
            let hmod = LoadLibraryW(dll.as_ptr());
            if hmod == 0 {
                return None;
            }
            let p_init = GetProcAddress(hmod, c"RoInitialize".as_ptr().cast());
            let p_create = GetProcAddress(hmod, c"WindowsCreateString".as_ptr().cast());
            let p_delete = GetProcAddress(hmod, c"WindowsDeleteString".as_ptr().cast());
            let p_act = GetProcAddress(hmod, c"RoActivateInstance".as_ptr().cast());
            let p_fac = GetProcAddress(hmod, c"RoGetActivationFactory".as_ptr().cast());
            if p_init.is_null()
                || p_create.is_null()
                || p_delete.is_null()
                || p_act.is_null()
                || p_fac.is_null()
            {
                return None;
            }
            Some(CombaseApi {
                ro_init: std::mem::transmute::<*const c_void, RoInitializeFn>(p_init),
                create_str: std::mem::transmute::<*const c_void, WindowsCreateStringFn>(p_create),
                delete_str: std::mem::transmute::<*const c_void, WindowsDeleteStringFn>(p_delete),
                activate: std::mem::transmute::<*const c_void, RoActivateInstanceFn>(p_act),
                get_factory: std::mem::transmute::<*const c_void, RoGetActivationFactoryFn>(p_fac),
            })
        })
        .as_ref()
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegCreateKeyExW(
            h_key: isize,
            lp_sub_key: *const u16,
            reserved: u32,
            lp_class: *const u16,
            dw_options: u32,
            sam_desired: u32,
            lp_security_attributes: *const c_void,
            phk_result: *mut isize,
            lpdw_disposition: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            h_key: isize,
            lp_value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            lp_data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegCloseKey(h_key: isize) -> i32;
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(hdc: isize) -> isize;
        fn DeleteDC(hdc: isize) -> i32;
        fn CreateCompatibleBitmap(hdc: isize, cx: i32, cy: i32) -> isize;
        fn CreateDIBSection(
            hdc: isize,
            pbmi: *const BitmapInfo,
            usage: u32,
            ppv_bits: *mut *mut c_void,
            h_section: isize,
            offset: u32,
        ) -> isize;
        fn CreateBitmap(
            n_width: i32,
            n_height: i32,
            n_planes: u32,
            n_bit_count: u32,
            lp_bits: *const c_void,
        ) -> isize;
        fn CreateSolidBrush(color: u32) -> isize;
        fn CreatePen(i_style: i32, c_width: i32, color: u32) -> isize;
        fn CreateFontW(
            c_height: i32,
            c_width: i32,
            c_escapement: i32,
            c_orientation: i32,
            c_weight: i32,
            b_italic: u32,
            b_underline: u32,
            b_strike_out: u32,
            i_char_set: u32,
            i_out_precision: u32,
            i_clip_precision: u32,
            i_quality: u32,
            i_pitch_and_family: u32,
            psz_face_name: *const u16,
        ) -> isize;
        fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> isize;
        fn RoundRect(
            hdc: isize,
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
            width: i32,
            height: i32,
        ) -> i32;
        fn Ellipse(hdc: isize, left: i32, top: i32, right: i32, bottom: i32) -> i32;
        fn SelectObject(hdc: isize, h: isize) -> isize;
        fn DeleteObject(ho: isize) -> i32;
        fn GetStockObject(i: i32) -> isize;
        fn SetBkMode(hdc: isize, mode: i32) -> i32;
        fn SetTextColor(hdc: isize, color: u32) -> u32;
        fn BitBlt(
            hdc: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            hdc_src: isize,
            x1: i32,
            y1: i32,
            rop: u32,
        ) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
        fn BeginPaint(hwnd: isize, lp_paint: *mut PaintStruct) -> isize;
        fn EndPaint(hwnd: isize, lp_paint: *const PaintStruct) -> i32;
        fn FillRect(hdc: isize, lprc: *const Rect, hbr: isize) -> i32;
        fn DrawTextW(
            hdc: isize,
            lpch_text: *const u16,
            cch_text: i32,
            lprc: *mut Rect,
            format: u32,
        ) -> i32;
        fn InvalidateRect(hwnd: isize, lp_rect: *const Rect, b_erase: i32) -> i32;
        fn GetClientRect(hwnd: isize, lp_rect: *mut Rect) -> i32;
        fn SetWindowRgn(hwnd: isize, h_rgn: isize, b_redraw: i32) -> i32;
        fn SetWindowPos(
            hwnd: isize,
            h_wnd_insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
        fn MonitorFromPoint(pt: Point, dw_flags: u32) -> isize;
        fn GetMonitorInfoW(h_monitor: isize, lpmi: *mut MonitorInfo) -> i32;
        fn GetDpiForWindow(hwnd: isize) -> u32;
        fn LoadCursorW(h_instance: isize, lp_cursor_name: *const u16) -> isize;
        fn TrackMouseEvent(lp_event_track: *mut TrackMouseEvent) -> i32;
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
        fn GetCursorPos(lp_point: *mut Point) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn Shell_NotifyIconW(dw_message: u32, lp_data: *const NotifyIconDataW) -> i32;
        fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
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
        fn GetModuleFileNameW(h_module: isize, lp_filename: *mut u16, n_size: u32) -> u32;
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> isize;
        fn GetProcAddress(h_module: isize, lp_proc_name: *const u8) -> *const c_void;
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

    fn current_exe_path() -> Option<PathBuf> {
        let mut buf = vec![0u16; 1024];
        let len = unsafe { GetModuleFileNameW(0, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if len == 0 || len >= buf.len() {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    }

    unsafe fn com_release(ptr: *mut c_void) {
        if !ptr.is_null() {
            let obj = ptr.cast::<ComObject>();
            let release: ReleaseFn = unsafe { std::mem::transmute(*(*obj).vtbl.add(2)) };
            let _ = unsafe { release(ptr) };
        }
    }

    unsafe fn com_qi(ptr: *mut c_void, iid: &Guid) -> *mut c_void {
        if ptr.is_null() {
            return null_mut();
        }
        let obj = ptr.cast::<ComObject>();
        let qi: QueryInterfaceFn = unsafe { std::mem::transmute(*(*obj).vtbl.add(0)) };
        let mut out: *mut c_void = null_mut();
        if unsafe { qi(ptr, iid, &mut out) } == S_OK {
            out
        } else {
            null_mut()
        }
    }

    fn make_hstring(api: &CombaseApi, text: &str) -> *mut c_void {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let mut out: *mut c_void = null_mut();
        let hr = unsafe { (api.create_str)(utf16.as_ptr(), utf16.len() as u32, &mut out) };
        if hr == S_OK { out } else { null_mut() }
    }

    fn ensure_toast_registration() {
        static DONE: OnceLock<()> = OnceLock::new();
        DONE.get_or_init(|| {
            let aumid_w = wide_z(APP_USER_MODEL_ID);
            unsafe {
                let _ = SetCurrentProcessExplicitAppUserModelID(aumid_w.as_ptr());
            }
            let exe = current_exe_path();
            // 1. Register HKCU\Software\Classes\AppUserModelId\CodexRust.Desktop
            unsafe {
                let sub = wide_z(&format!(r"Software\Classes\AppUserModelId\{APP_USER_MODEL_ID}"));
                let mut hkey: isize = 0;
                if RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    sub.as_ptr(),
                    0,
                    null(),
                    0,
                    KEY_WRITE,
                    null(),
                    &mut hkey,
                    null_mut(),
                ) == 0
                    && hkey != 0
                {
                    let name_k = wide_z("DisplayName");
                    let name_v = wide_z("Codex Rust");
                    let _ = RegSetValueExW(
                        hkey,
                        name_k.as_ptr(),
                        0,
                        REG_SZ,
                        name_v.as_ptr().cast(),
                        (name_v.len() * 2) as u32,
                    );
                    if let Some(ref exe_path) = exe {
                        let icon_k = wide_z("IconUri");
                        let icon_v = wide_z(&exe_path.to_string_lossy());
                        let _ = RegSetValueExW(
                            hkey,
                            icon_k.as_ptr(),
                            0,
                            REG_SZ,
                            icon_v.as_ptr().cast(),
                            (icon_v.len() * 2) as u32,
                        );
                    }
                    let show_k = wide_z("ShowInSettings");
                    let show_v: u32 = 1;
                    let _ = RegSetValueExW(
                        hkey,
                        show_k.as_ptr(),
                        0,
                        REG_DWORD,
                        (&show_v as *const u32).cast(),
                        4,
                    );
                    let _ = RegCloseKey(hkey);
                }
            }
            // 2. Ensure Start Menu .lnk with PKEY_AppUserModel_ID (required for unpackaged WinRT toasts).
            if let (Some(exe_path), Some(appdata)) = (exe, std::env::var_os("APPDATA")) {
                let lnk_dir = PathBuf::from(appdata)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Start Menu")
                    .join("Programs");
                let _ = std::fs::create_dir_all(&lnk_dir);
                let lnk_path = lnk_dir.join("Codex Rust.lnk");
                unsafe {
                    let _ = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED);
                    let mut sl: *mut c_void = null_mut();
                    if CoCreateInstance(
                        &CLSID_SHELL_LINK,
                        null_mut(),
                        CLSCTX_INPROC_SERVER,
                        &IID_ISHELL_LINK_W,
                        &mut sl,
                    ) == S_OK
                        && !sl.is_null()
                    {
                        let obj = sl.cast::<ComObject>();
                        let exe_w = wide_z(&exe_path.to_string_lossy());
                        let dir_w = wide_z(
                            &exe_path
                                .parent()
                                .map(|p| p.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        );
                        let desc_w = wide_z("Codex Rust");
                        let set_desc: SetWideStrFn = std::mem::transmute(*(*obj).vtbl.add(7));
                        let set_wd: SetWideStrFn = std::mem::transmute(*(*obj).vtbl.add(9));
                        let set_icon: SetIconLocFn = std::mem::transmute(*(*obj).vtbl.add(17));
                        let set_path: SetWideStrFn = std::mem::transmute(*(*obj).vtbl.add(20));
                        let _ = set_path(sl, exe_w.as_ptr());
                        let _ = set_wd(sl, dir_w.as_ptr());
                        let _ = set_icon(sl, exe_w.as_ptr(), 0);
                        let _ = set_desc(sl, desc_w.as_ptr());

                        let ps = com_qi(sl, &IID_IPROPERTY_STORE);
                        if !ps.is_null() {
                            let pv = PropVariant {
                                vt: VT_LPWSTR,
                                reserved1: 0,
                                reserved2: 0,
                                reserved3: 0,
                                ptr: aumid_w.as_ptr(),
                                pad: 0,
                            };
                            let pso = ps.cast::<ComObject>();
                            let set_val: SetPropFn = std::mem::transmute(*(*pso).vtbl.add(6));
                            let commit: HrInitFn = std::mem::transmute(*(*pso).vtbl.add(7));
                            if set_val(ps, &PKEY_APP_USER_MODEL_ID, &pv) == S_OK {
                                let _ = commit(ps);
                            }
                            com_release(ps);
                        }

                        let pf = com_qi(sl, &IID_IPERSIST_FILE);
                        if !pf.is_null() {
                            let lnk_w = wide_z(&lnk_path.to_string_lossy());
                            let pfo = pf.cast::<ComObject>();
                            let save: SaveFileFn = std::mem::transmute(*(*pfo).vtbl.add(6));
                            let _ = save(pf, lnk_w.as_ptr(), 1);
                            com_release(pf);
                        }
                        com_release(sl);
                    }
                }
            }
        });
    }

    fn show_winrt_toast(title: &str, body: &str, thread_key: Option<String>) -> bool {
        let Some(api) = combase_api() else {
            return false;
        };
        ensure_toast_registration();
        unsafe {
            let hr_ro = (api.ro_init)(RO_INIT_SINGLETHREADED);
            if hr_ro < 0 && hr_ro != RPC_E_CHANGED_MODE {
                return false;
            }
            let xml_str = format!(
                "<toast activationType=\"foreground\" launch=\"{}\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
                xml_escape(thread_key.as_deref().unwrap_or("")),
                xml_escape(title),
                xml_escape(body),
            );
            let h_xml_class = make_hstring(api, "Windows.Data.Xml.Dom.XmlDocument");
            let h_mgr_class = make_hstring(api, "Windows.UI.Notifications.ToastNotificationManager");
            let h_toast_class = make_hstring(api, "Windows.UI.Notifications.ToastNotification");
            let h_xml = make_hstring(api, &xml_str);
            let h_aumid = make_hstring(api, APP_USER_MODEL_ID);
            if h_xml_class.is_null()
                || h_mgr_class.is_null()
                || h_toast_class.is_null()
                || h_xml.is_null()
                || h_aumid.is_null()
            {
                for h in [h_xml_class, h_mgr_class, h_toast_class, h_xml, h_aumid] {
                    if !h.is_null() {
                        let _ = (api.delete_str)(h);
                    }
                }
                return false;
            }

            let mut ok = false;
            let mut xml_doc: *mut c_void = null_mut();
            let mut xml_io: *mut c_void = null_mut();
            let mut mgr: *mut c_void = null_mut();
            let mut notifier: *mut c_void = null_mut();
            let mut factory: *mut c_void = null_mut();
            let mut toast: *mut c_void = null_mut();
            let mut toast_iface: *mut c_void = null_mut();

            if (api.activate)(h_xml_class, &mut xml_doc) == S_OK && !xml_doc.is_null() {
                xml_io = com_qi(xml_doc, &IID_IXML_DOCUMENT_IO);
                if !xml_io.is_null() {
                    let obj = xml_io.cast::<ComObject>();
                    let load_xml: LoadXmlFn = std::mem::transmute(*(*obj).vtbl.add(6));
                    if load_xml(xml_io, h_xml) == S_OK
                        && (api.get_factory)(
                            h_mgr_class,
                            &IID_ITOAST_NOTIFICATION_MANAGER_STATICS,
                            &mut mgr,
                        ) == S_OK
                        && !mgr.is_null()
                    {
                        let mo = mgr.cast::<ComObject>();
                        let create_notifier: CreateNotifierWithIdFn =
                            std::mem::transmute(*(*mo).vtbl.add(7));
                        if create_notifier(mgr, h_aumid, &mut notifier) == S_OK
                            && !notifier.is_null()
                            && (api.get_factory)(
                                h_toast_class,
                                &IID_ITOAST_NOTIFICATION_FACTORY,
                                &mut factory,
                            ) == S_OK
                            && !factory.is_null()
                        {
                            let fo = factory.cast::<ComObject>();
                            let create_toast: CreateToastFn =
                                std::mem::transmute(*(*fo).vtbl.add(6));
                            if create_toast(factory, xml_doc, &mut toast) == S_OK
                                && !toast.is_null()
                            {
                                toast_iface = com_qi(toast, &IID_ITOAST_NOTIFICATION);
                                if !toast_iface.is_null() {
                                    let handler = Box::into_raw(Box::new(ToastActivatedHandler {
                                        vtbl: &HANDLER_VTBL,
                                        refs: AtomicUsize::new(1),
                                        thread_key: thread_key.clone(),
                                    }));
                                    let mut token: i64 = 0;
                                    let to = toast_iface.cast::<ComObject>();
                                    let add_act: AddActivatedFn =
                                        std::mem::transmute(*(*to).vtbl.add(11));
                                    let _ = add_act(toast_iface, handler.cast(), &mut token);
                                    handler_release(handler);
                                }
                                let no = notifier.cast::<ComObject>();
                                let show: ShowToastFn = std::mem::transmute(*(*no).vtbl.add(6));
                                if show(notifier, toast) == S_OK {
                                    ok = true;
                                }
                            }
                        }
                    }
                }
            }

            com_release(toast_iface);
            com_release(toast);
            com_release(factory);
            com_release(notifier);
            com_release(mgr);
            com_release(xml_io);
            com_release(xml_doc);
            for h in [h_xml_class, h_mgr_class, h_toast_class, h_xml, h_aumid] {
                let _ = (api.delete_str)(h);
            }
            ok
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
            let color_bmp =
                CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, 0, 0);
            DeleteDC(mem_dc);
            if color_bmp == 0 || bits.is_null() {
                if color_bmp != 0 {
                    DeleteObject(color_bmp);
                }
                return None;
            }
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len());
            let mask_bytes = [0u8; (OVERLAY_SIZE * OVERLAY_SIZE) / 8];
            let mask_bmp = CreateBitmap(
                OVERLAY_SIZE as i32,
                OVERLAY_SIZE as i32,
                1,
                1,
                mask_bytes.as_ptr().cast(),
            );
            if mask_bmp == 0 {
                DeleteObject(color_bmp);
                return None;
            }
            let info = IconInfo {
                f_icon: 1,
                x_hotspot: 0,
                y_hotspot: 0,
                hbm_mask: mask_bmp,
                hbm_color: color_bmp,
            };
            let hicon = CreateIconIndirect(&info);
            DeleteObject(color_bmp);
            DeleteObject(mask_bmp);
            (hicon != 0).then_some(hicon)
        }
    }

    fn load_tray_app_icon() -> Option<isize> {
        let exe = current_exe_path()?;
        let wide = wide_z(&exe.to_string_lossy());
        let mut small: isize = 0;
        let count = unsafe { ExtractIconExW(wide.as_ptr(), 0, null_mut(), &mut small, 1) };
        (count > 0 && small != 0).then_some(small)
    }

    fn tray_queue() -> &'static Mutex<VecDeque<TrayCommand>> {
        static Q: OnceLock<Mutex<VecDeque<TrayCommand>>> = OnceLock::new();
        Q.get_or_init(|| Mutex::new(VecDeque::new()))
    }

    fn tray_sender() -> &'static Mutex<Option<async_channel::Sender<TrayCommand>>> {
        static TX: OnceLock<Mutex<Option<async_channel::Sender<TrayCommand>>>> = OnceLock::new();
        TX.get_or_init(|| Mutex::new(None))
    }

    fn tray_menu_state() -> &'static Mutex<TrayMenuState> {
        static M: OnceLock<Mutex<TrayMenuState>> = OnceLock::new();
        M.get_or_init(|| Mutex::new(TrayMenuState::default()))
    }

    fn tray_toast_key() -> &'static Mutex<Option<String>> {
        static K: OnceLock<Mutex<Option<String>>> = OnceLock::new();
        K.get_or_init(|| Mutex::new(None))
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

    // ---- Custom dark rounded borderless tray popup window (Codex official style) ----

    #[derive(Clone)]
    enum PopupRow {
        Header(String),
        Separator,
        Chat {
            key: String,
            title: String,
            project: String,
            unread: bool,
        },
        ShowMore {
            expanded: bool,
        },
        Action {
            label: String,
            cmd: TrayCommand,
        },
    }

    impl PopupRow {
        fn clickable(&self) -> bool {
            !matches!(self, Self::Header(_) | Self::Separator)
        }
    }

    struct TrayPopupData {
        hwnd: isize,
        anchor: Point,
        expanded: bool,
        resizing: bool,
        hover: Option<usize>,
        tracking_leave: bool,
        rows: Vec<PopupRow>,
        rects: Vec<Rect>,
        width: i32,
        height: i32,
        dpi_scale: f32,
    }

    impl Default for TrayPopupData {
        fn default() -> Self {
            Self {
                hwnd: 0,
                anchor: Point { x: 0, y: 0 },
                expanded: false,
                resizing: false,
                hover: None,
                tracking_leave: false,
                rows: Vec::new(),
                rects: Vec::new(),
                width: 340,
                height: 100,
                dpi_scale: 1.0,
            }
        }
    }

    fn popup_data() -> &'static Mutex<TrayPopupData> {
        static P: OnceLock<Mutex<TrayPopupData>> = OnceLock::new();
        P.get_or_init(|| Mutex::new(TrayPopupData::default()))
    }

    const fn colorref(r: u8, g: u8, b: u8) -> u32 {
        (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
    }

    fn rebuild_popup_layout(p: &mut TrayPopupData, snapshot: &TrayMenuState) {
        let s = p.dpi_scale;
        let px = |v: f32| (v * s).round() as i32;
        let pad = px(6.0);
        let width = px(340.0);
        let row_h = px(32.0);
        let hdr_h = px(24.0);
        let sep_h = px(9.0);
        let limit = if p.expanded { 15 } else { 5 };

        let mut rows = Vec::new();
        let has_more = snapshot.unread.len() > 5 || snapshot.recent.len() > 5;
        if !snapshot.unread.is_empty() {
            rows.push(PopupRow::Header("Непрочитанные".into()));
            for item in snapshot.unread.iter().take(limit) {
                let title = if item.title.trim().is_empty() {
                    "Чат".to_owned()
                } else {
                    item.title.trim().to_owned()
                };
                rows.push(PopupRow::Chat {
                    key: item.key.clone(),
                    title,
                    project: item.subtitle.trim().to_owned(),
                    unread: true,
                });
            }
        }
        if !snapshot.recent.is_empty() {
            if !snapshot.unread.is_empty() {
                rows.push(PopupRow::Separator);
            }
            rows.push(PopupRow::Header("Недавние".into()));
            for item in snapshot.recent.iter().take(limit) {
                let title = if item.title.trim().is_empty() {
                    "Чат".to_owned()
                } else {
                    item.title.trim().to_owned()
                };
                rows.push(PopupRow::Chat {
                    key: item.key.clone(),
                    title,
                    project: item.subtitle.trim().to_owned(),
                    unread: false,
                });
            }
        }
        if has_more {
            rows.push(PopupRow::ShowMore {
                expanded: p.expanded,
            });
        }
        if !rows.is_empty() {
            rows.push(PopupRow::Separator);
        }
        rows.push(PopupRow::Action {
            label: "Новый чат".into(),
            cmd: TrayCommand::NewChat,
        });
        rows.push(PopupRow::Action {
            label: "Выход".into(),
            cmd: TrayCommand::Exit,
        });

        let mut rects = Vec::with_capacity(rows.len());
        let mut y = pad;
        for row in &rows {
            let h = match row {
                PopupRow::Header(_) => hdr_h,
                PopupRow::Separator => sep_h,
                _ => row_h,
            };
            rects.push(Rect {
                left: pad,
                top: y,
                right: width - pad,
                bottom: y + h,
            });
            y += h;
        }
        p.rows = rows;
        p.rects = rects;
        p.width = width;
        p.height = y + pad;
    }

    unsafe fn place_popup(hwnd: isize, anchor: Point, w: i32, h: i32, scale: f32) {
        let margin = (8.0 * scale).round() as i32;
        let mon = unsafe { MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST) };
        let mut work = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        if mon != 0 {
            let mut mi = MonitorInfo {
                cb_size: size_of::<MonitorInfo>() as u32,
                rc_monitor: Rect::default(),
                rc_work: Rect::default(),
                dw_flags: 0,
            };
            if unsafe { GetMonitorInfoW(mon, &mut mi) } != 0 {
                work = mi.rc_work;
            }
        }
        let mut x = anchor.x - w / 2;
        let mut y = anchor.y - h - margin;
        if x + w > work.right - margin {
            x = work.right - w - margin;
        }
        if x < work.left + margin {
            x = work.left + margin;
        }
        if y < work.top + margin {
            y = anchor.y + margin;
        }
        if y + h > work.bottom - margin {
            y = (work.bottom - h - margin).max(work.top + margin);
        }
        let rad = (12.0 * scale).round() as i32;
        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_SHOWWINDOW | SWP_NOACTIVATE);
            let corner = DWMWCP_ROUND;
            let dwm_ok = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corner as *const u32).cast(),
                4,
            ) == S_OK;
            let border_col = colorref(0x36, 0x36, 0x3A);
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&border_col as *const u32).cast(),
                4,
            );
            if !dwm_ok {
                let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, rad, rad);
                if rgn != 0 {
                    let _ = SetWindowRgn(hwnd, rgn, 1);
                }
            }
        }
    }

    unsafe fn paint_popup(hwnd: isize) {
        let mut ps: PaintStruct = unsafe { zeroed() };
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        if hdc == 0 {
            return;
        }
        let mut cr = Rect::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut cr);
        }
        let cw = (cr.right - cr.left).max(1);
        let ch = (cr.bottom - cr.top).max(1);

        let (rows, rects, hover, scale) = popup_data()
            .lock()
            .map(|p| (p.rows.clone(), p.rects.clone(), p.hover, p.dpi_scale))
            .unwrap_or_default();

        unsafe {
            let mem_dc = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, cw, ch);
            let old_bmp = if mem_dc != 0 && bmp != 0 {
                SelectObject(mem_dc, bmp)
            } else {
                0
            };
            let dc = if mem_dc != 0 && bmp != 0 { mem_dc } else { hdc };

            let bg_brush = CreateSolidBrush(colorref(0x1C, 0x1C, 0x1E));
            let hover_brush = CreateSolidBrush(colorref(0x2C, 0x2C, 0x30));
            let sep_brush = CreateSolidBrush(colorref(0x2E, 0x2E, 0x32));
            let dot_brush = CreateSolidBrush(colorref(0x60, 0xA5, 0xFA));
            let border_pen = CreatePen(PS_SOLID, 1, colorref(0x36, 0x36, 0x3A));
            let null_pen = CreatePen(PS_SOLID, 0, colorref(0x2C, 0x2C, 0x30));

            let _ = FillRect(dc, &cr, bg_brush);
            let old_pen = SelectObject(dc, border_pen);
            let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
            let corner_px = (12.0 * scale).round() as i32;
            let _ = RoundRect(dc, 0, 0, cw, ch, corner_px, corner_px);
            let _ = SelectObject(dc, old_brush);
            let _ = SelectObject(dc, old_pen);

            let face = wide_z("Segoe UI");
            let font_item = CreateFontW(
                -(13.0 * scale).round() as i32,
                0,
                0,
                0,
                FW_NORMAL,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                0,
                face.as_ptr(),
            );
            let font_hdr = CreateFontW(
                -(11.5 * scale).round() as i32,
                0,
                0,
                0,
                FW_SEMIBOLD,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                0,
                face.as_ptr(),
            );
            let font_sub = CreateFontW(
                -(11.5 * scale).round() as i32,
                0,
                0,
                0,
                FW_NORMAL,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                0,
                face.as_ptr(),
            );
            let _ = SetBkMode(dc, TRANSPARENT);
            let old_font = SelectObject(dc, font_item);

            let pad_x = (10.0 * scale).round() as i32;
            let rr = (7.0 * scale).round() as i32;
            let dot_d = (6.0 * scale).round() as i32;

            for (i, (row, rect)) in rows.iter().zip(rects.iter()).enumerate() {
                if hover == Some(i) && row.clickable() {
                    let op = SelectObject(dc, null_pen);
                    let ob = SelectObject(dc, hover_brush);
                    let _ = RoundRect(dc, rect.left, rect.top, rect.right, rect.bottom, rr, rr);
                    let _ = SelectObject(dc, ob);
                    let _ = SelectObject(dc, op);
                }
                match row {
                    PopupRow::Header(text) => {
                        let _ = SelectObject(dc, font_hdr);
                        let _ = SetTextColor(dc, colorref(0x8E, 0x8E, 0x93));
                        let mut tr = Rect {
                            left: rect.left + pad_x,
                            top: rect.top + (2.0 * scale).round() as i32,
                            right: rect.right - pad_x,
                            bottom: rect.bottom,
                        };
                        let w = wide_z(text);
                        let _ = DrawTextW(
                            dc,
                            w.as_ptr(),
                            -1,
                            &mut tr,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        );
                    }
                    PopupRow::Separator => {
                        let sy = (rect.top + rect.bottom) / 2;
                        let sr = Rect {
                            left: rect.left + (6.0 * scale).round() as i32,
                            top: sy,
                            right: rect.right - (6.0 * scale).round() as i32,
                            bottom: sy + 1,
                        };
                        let _ = FillRect(dc, &sr, sep_brush);
                    }
                    PopupRow::Chat {
                        title,
                        project,
                        unread,
                        ..
                    } => {
                        let mut text_left = rect.left + pad_x;
                        if *unread {
                            let cy = (rect.top + rect.bottom) / 2;
                            let op = SelectObject(dc, null_pen);
                            let ob = SelectObject(dc, dot_brush);
                            let _ = Ellipse(
                                dc,
                                text_left,
                                cy - dot_d / 2,
                                text_left + dot_d,
                                cy + dot_d / 2,
                            );
                            let _ = SelectObject(dc, ob);
                            let _ = SelectObject(dc, op);
                            text_left += dot_d + (7.0 * scale).round() as i32;
                        }
                        let right_edge = rect.right - pad_x;
                        let sub_w = if project.is_empty() {
                            0
                        } else {
                            let _ = SelectObject(dc, font_sub);
                            let _ = SetTextColor(dc, colorref(0x71, 0x71, 0x7A));
                            let max_sub = ((rect.right - text_left) as f32 * 0.36).round() as i32;
                            let mut sr = Rect {
                                left: right_edge - max_sub,
                                top: rect.top,
                                right: right_edge,
                                bottom: rect.bottom,
                            };
                            let sw = wide_z(project);
                            let _ = DrawTextW(
                                dc,
                                sw.as_ptr(),
                                -1,
                                &mut sr,
                                DT_RIGHT
                                    | DT_VCENTER
                                    | DT_SINGLELINE
                                    | DT_NOPREFIX
                                    | DT_END_ELLIPSIS,
                            );
                            max_sub + (8.0 * scale).round() as i32
                        };
                        let _ = SelectObject(dc, font_item);
                        let _ = SetTextColor(
                            dc,
                            if *unread {
                                colorref(0xFF, 0xFF, 0xFF)
                            } else {
                                colorref(0xE4, 0xE4, 0xE7)
                            },
                        );
                        let mut tr = Rect {
                            left: text_left,
                            top: rect.top,
                            right: (right_edge - sub_w).max(text_left + 16),
                            bottom: rect.bottom,
                        };
                        let tw = wide_z(title);
                        let _ = DrawTextW(
                            dc,
                            tw.as_ptr(),
                            -1,
                            &mut tr,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                        );
                    }
                    PopupRow::ShowMore { expanded } => {
                        let _ = SelectObject(dc, font_item);
                        let _ = SetTextColor(dc, colorref(0xA1, 0xA1, 0xAA));
                        let label_txt = if *expanded {
                            "Свернуть"
                        } else {
                            "Показать ещё"
                        };
                        let arrow_txt = if *expanded { "⌃" } else { ">" };
                        let mut tr = Rect {
                            left: rect.left + pad_x,
                            top: rect.top,
                            right: rect.right - pad_x - (16.0 * scale).round() as i32,
                            bottom: rect.bottom,
                        };
                        let lw = wide_z(label_txt);
                        let _ = DrawTextW(
                            dc,
                            lw.as_ptr(),
                            -1,
                            &mut tr,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        );
                        let mut ar = Rect {
                            left: rect.right - pad_x - (16.0 * scale).round() as i32,
                            top: rect.top,
                            right: rect.right - pad_x,
                            bottom: rect.bottom,
                        };
                        let aw = wide_z(arrow_txt);
                        let _ = DrawTextW(
                            dc,
                            aw.as_ptr(),
                            -1,
                            &mut ar,
                            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        );
                    }
                    PopupRow::Action { label, .. } => {
                        let _ = SelectObject(dc, font_item);
                        let _ = SetTextColor(dc, colorref(0xF4, 0xF4, 0xF5));
                        let mut tr = Rect {
                            left: rect.left + pad_x,
                            top: rect.top,
                            right: rect.right - pad_x,
                            bottom: rect.bottom,
                        };
                        let lw = wide_z(label);
                        let _ = DrawTextW(
                            dc,
                            lw.as_ptr(),
                            -1,
                            &mut tr,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        );
                    }
                }
            }

            let _ = SelectObject(dc, old_font);
            if dc != hdc {
                let _ = BitBlt(hdc, 0, 0, cw, ch, dc, 0, 0, SRCCOPY);
                let _ = SelectObject(mem_dc, old_bmp);
                let _ = DeleteObject(bmp);
                let _ = DeleteDC(mem_dc);
            }
            for obj in [
                font_item,
                font_hdr,
                font_sub,
                bg_brush,
                hover_brush,
                sep_brush,
                dot_brush,
                border_pen,
                null_pen,
            ] {
                if obj != 0 {
                    let _ = DeleteObject(obj);
                }
            }
            let _ = EndPaint(hwnd, &ps);
        }
    }

    fn activate_popup_row(hwnd: isize, index: usize) {
        let row = popup_data()
            .lock()
            .ok()
            .and_then(|p| p.rows.get(index).cloned());
        let Some(row) = row else {
            return;
        };
        match row {
            PopupRow::Chat { key, .. } => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                push_tray_cmd(TrayCommand::OpenChat(key));
            }
            PopupRow::Action { cmd, .. } => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                push_tray_cmd(cmd);
            }
            PopupRow::ShowMore { .. } => {
                let snapshot = tray_menu_state()
                    .lock()
                    .map(|s| s.clone())
                    .unwrap_or_default();
                let layout = popup_data().lock().ok().map(|mut p| {
                    p.expanded = !p.expanded;
                    p.hover = None;
                    p.resizing = true;
                    rebuild_popup_layout(&mut p, &snapshot);
                    (p.anchor, p.width, p.height, p.dpi_scale)
                });
                if let Some((anchor, w, h, scale)) = layout {
                    unsafe {
                        place_popup(hwnd, anchor, w, h, scale);
                        let _ = InvalidateRect(hwnd, null(), 0);
                    }
                    if let Ok(mut p) = popup_data().lock() {
                        p.resizing = false;
                    }
                }
            }
            PopupRow::Header(_) | PopupRow::Separator => {}
        }
    }

    fn move_popup_selection(delta: i32) -> bool {
        let Ok(mut p) = popup_data().lock() else {
            return false;
        };
        let indices: Vec<usize> = p
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.clickable().then_some(i))
            .collect();
        if indices.is_empty() {
            return false;
        }
        let next = match p.hover.and_then(|cur| indices.iter().position(|&i| i == cur)) {
            Some(pos) => {
                let len = indices.len() as i32;
                let np = (pos as i32 + delta).rem_euclid(len) as usize;
                indices[np]
            }
            None => {
                if delta >= 0 {
                    indices[0]
                } else {
                    indices[indices.len() - 1]
                }
            }
        };
        if p.hover != Some(next) {
            p.hover = Some(next);
            true
        } else {
            false
        }
    }

    unsafe extern "system" fn popup_wnd_proc(
        hwnd: isize,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        match msg {
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                unsafe { paint_popup(hwnd) };
                0
            }
            WM_MOUSEMOVE => {
                let mx = (lparam & 0xffff) as i16 as i32;
                let my = ((lparam >> 16) & 0xffff) as i16 as i32;
                let mut need_paint = false;
                let mut need_track = false;
                if let Ok(mut p) = popup_data().lock() {
                    if !p.tracking_leave {
                        p.tracking_leave = true;
                        need_track = true;
                    }
                    let hit = p.rects.iter().enumerate().find_map(|(i, r)| {
                        (mx >= r.left
                            && mx < r.right
                            && my >= r.top
                            && my < r.bottom
                            && p.rows.get(i).is_some_and(PopupRow::clickable))
                        .then_some(i)
                    });
                    if hit != p.hover {
                        p.hover = hit;
                        need_paint = true;
                    }
                }
                if need_track {
                    let mut tme = TrackMouseEvent {
                        cb_size: size_of::<TrackMouseEvent>() as u32,
                        dw_flags: TME_LEAVE,
                        hwnd_track: hwnd,
                        dw_hover_time: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut tme);
                    }
                }
                if need_paint {
                    unsafe {
                        let _ = InvalidateRect(hwnd, null(), 0);
                    }
                }
                0
            }
            WM_MOUSELEAVE => {
                let mut changed = false;
                if let Ok(mut p) = popup_data().lock() {
                    p.tracking_leave = false;
                    if p.hover.take().is_some() {
                        changed = true;
                    }
                }
                if changed {
                    unsafe {
                        let _ = InvalidateRect(hwnd, null(), 0);
                    }
                }
                0
            }
            WM_LBUTTONUP_U32 => {
                let mx = (lparam & 0xffff) as i16 as i32;
                let my = ((lparam >> 16) & 0xffff) as i16 as i32;
                let hit = popup_data().lock().ok().and_then(|p| {
                    p.rects.iter().enumerate().find_map(|(i, r)| {
                        (mx >= r.left
                            && mx < r.right
                            && my >= r.top
                            && my < r.bottom
                            && p.rows.get(i).is_some_and(PopupRow::clickable))
                        .then_some(i)
                    })
                });
                if let Some(i) = hit {
                    activate_popup_row(hwnd, i);
                }
                0
            }
            WM_KEYDOWN => {
                match wparam {
                    VK_ESCAPE => unsafe {
                        let _ = DestroyWindow(hwnd);
                    },
                    VK_DOWN => {
                        if move_popup_selection(1) {
                            unsafe {
                                let _ = InvalidateRect(hwnd, null(), 0);
                            }
                        }
                    }
                    VK_UP => {
                        if move_popup_selection(-1) {
                            unsafe {
                                let _ = InvalidateRect(hwnd, null(), 0);
                            }
                        }
                    }
                    VK_RETURN => {
                        let active = popup_data().lock().ok().and_then(|p| p.hover);
                        if let Some(i) = active {
                            activate_popup_row(hwnd, i);
                        }
                    }
                    _ => {}
                }
                0
            }
            WM_ACTIVATE => {
                if (wparam & 0xffff) == WA_INACTIVE {
                    let resizing = popup_data().lock().is_ok_and(|p| p.resizing);
                    if !resizing {
                        unsafe {
                            let _ = DestroyWindow(hwnd);
                        }
                    }
                }
                0
            }
            WM_KILLFOCUS => {
                let resizing = popup_data().lock().is_ok_and(|p| p.resizing);
                if !resizing {
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                }
                0
            }
            WM_DESTROY => {
                if let Ok(mut p) = popup_data().lock()
                    && p.hwnd == hwnd
                {
                    p.hwnd = 0;
                    p.hover = None;
                    p.tracking_leave = false;
                }
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    unsafe fn show_tray_menu(owner_hwnd: isize) {
        static CLASS_REG: OnceLock<()> = OnceLock::new();
        let class_name = wide_z("CodexRustTrayMenu");
        CLASS_REG.get_or_init(|| unsafe {
            let hinst = GetModuleHandleW(null());
            let cursor = LoadCursorW(0, IDC_ARROW as *const u16);
            let wc = WndClassW {
                style: 0,
                lpfn_wnd_proc: Some(popup_wnd_proc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: 0,
                h_cursor: cursor,
                hbr_background: 0,
                lpsz_menu_name: null(),
                lpsz_class_name: class_name.as_ptr(),
            };
            let _ = RegisterClassW(&wc);
        });

        let prev = popup_data().lock().ok().map(|p| p.hwnd).unwrap_or(0);
        if prev != 0 {
            unsafe {
                let _ = DestroyWindow(prev);
            }
        }

        let mut pt = Point { x: 0, y: 0 };
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        let hinst = unsafe { GetModuleHandleW(null()) };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                class_name.as_ptr(),
                class_name.as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                owner_hwnd,
                0,
                hinst,
                null_mut(),
            )
        };
        if hwnd == 0 {
            return;
        }
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let scale = if dpi >= 72 { dpi as f32 / 96.0 } else { 1.0 };
        let snapshot = tray_menu_state()
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        let (w, h) = popup_data()
            .lock()
            .ok()
            .map(|mut p| {
                p.hwnd = hwnd;
                p.anchor = pt;
                p.expanded = false;
                p.resizing = true;
                p.hover = None;
                p.tracking_leave = false;
                p.dpi_scale = scale;
                rebuild_popup_layout(&mut p, &snapshot);
                (p.width, p.height)
            })
            .unwrap_or((340, 120));
        unsafe {
            place_popup(hwnd, pt, w, h, scale);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = InvalidateRect(hwnd, null(), 0);
        }
        if let Ok(mut p) = popup_data().lock() {
            p.resizing = false;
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
        icon_unread: [isize; 10],
        applied: Option<(isize, TaskbarState)>,
        tray_hwnd: isize,
        tray_icon: isize,
        tray_added: bool,
        tray_state: TaskbarState,
        hidden_to_tray: bool,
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
                icon_unread: [0; 10],
                applied: None,
                tray_hwnd: 0,
                tray_icon: 0,
                tray_added: false,
                tray_state: TaskbarState::Idle,
                hidden_to_tray: false,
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
                // ITaskbarList::HrInit is vtable slot 3.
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
                TaskbarState::Unread(n) => {
                    let idx = n.clamp(1, 10) as usize - 1;
                    if self.icon_unread[idx] == 0 {
                        let rgba = render_overlay_rgba(TaskbarState::Unread(idx as u8 + 1), 0);
                        self.icon_unread[idx] = create_hicon_from_rgba(&rgba).unwrap_or(0);
                    }
                    self.icon_unread[idx]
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
            // Note: do NOT auto-hide when IsIconic(main_hwnd). Only closing (`×`) hides to tray.
        }

        pub(super) fn hide_to_tray(&mut self, main_hwnd: isize) {
            if self.tray_added {
                unsafe {
                    let _ = ShowWindow(main_hwnd, SW_HIDE);
                }
                self.hidden_to_tray = true;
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
        }

        pub(super) fn show_toast(
            &mut self,
            title: &str,
            body: &str,
            thread_key: Option<String>,
            state: TaskbarState,
        ) {
            // Primary: native WinRT Toast notification (shows in Windows 10/11 Notification Center).
            if show_winrt_toast(title, body, thread_key.clone()) {
                return;
            }
            // Fallback: Shell_NotifyIconW balloon.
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
            let prev = popup_data().lock().ok().map(|p| p.hwnd).unwrap_or(0);
            if prev != 0 {
                unsafe {
                    let _ = DestroyWindow(prev);
                }
            }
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
                ]
                .into_iter()
                .chain(self.icon_unread.iter_mut())
                {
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
    pub(super) fn sync(&mut self, hwnd: isize, state: TaskbarState, tray_enabled: bool) {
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
    fn overlay_rgba_uniform_radius_and_unread_digits() {
        let idle = render_overlay_rgba(TaskbarState::Idle, 0);
        assert_eq!(count_opaque(&idle), 0);

        let working_0 = render_overlay_rgba(TaskbarState::Working, 0);
        let working_2 = render_overlay_rgba(TaskbarState::Working, 2);
        assert!(count_opaque(&working_0) > 20);
        assert_eq!(working_0, working_2, "working badge must be static");
        assert!(has_color_near(&working_0, WORKING_RGB, 24));
        assert!(has_color_near(&working_0, OUTLINE_RGB, 24));

        let attn = render_overlay_rgba(TaskbarState::NeedsAttention, 0);
        let failed = render_overlay_rgba(TaskbarState::Failed, 0);
        let done = render_overlay_rgba(TaskbarState::Completed, 0);
        assert!(has_color_near(&attn, ATTENTION_RGB, 16));
        assert!(has_color_near(&failed, FAILED_RGB, 16));
        assert!(has_color_near(&done, COMPLETED_RGB, 16));
        // Uniform outer badge size across attention, failed, and completed.
        assert_eq!(count_opaque(&attn), count_opaque(&failed));
        assert_eq!(count_opaque(&attn), count_opaque(&done));

        let u1 = render_overlay_rgba(TaskbarState::Unread(1), 0);
        let u9 = render_overlay_rgba(TaskbarState::Unread(9), 0);
        let u12 = render_overlay_rgba(TaskbarState::Unread(12), 0);
        assert_eq!(count_opaque(&u1), count_opaque(&attn));
        assert!(has_color_near(&u1, UNREAD_BG_RGB, 16));
        assert!(has_color_near(&u1, UNREAD_FG_RGB, 24));
        assert_ne!(u1, u9);
        assert_ne!(u9, u12);

        let bgra = rgba_to_bgra_topdown(&attn);
        assert_eq!(bgra[0], attn[2]);
        assert_eq!(bgra[2], attn[0]);
        assert_eq!(bgra[3], attn[3]);
    }

    #[test]
    fn minimize_does_not_hide_to_tray_only_close_does() {
        assert!(!should_hide_to_tray_on_minimize(true));
        assert!(!should_hide_to_tray_on_minimize(false));
        assert!(should_hide_to_tray_on_close(false, true));
        assert!(!should_hide_to_tray_on_close(true, true));
        assert!(!should_hide_to_tray_on_close(false, false));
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

    #[test]
    fn xml_escape_handles_special_chars() {
        assert_eq!(
            xml_escape("A & B <C> \"D\" 'E'"),
            "A &amp; B &lt;C&gt; &quot;D&quot; &apos;E&apos;"
        );
    }
}
