//! Minimalist taskbar overlay badges (`ITaskbarList3`), native Windows WinRT
//! Toast notifications (`ToastNotificationManager`), and custom dark rounded
//! system tray popup menu (`Shell_NotifyIconW` + borderless Win32 card).
//! Direct Win32 / WinRT COM / USER32 / GDI32 / DWMAPI / SHELL32 FFI, zero extra crates.

pub(super) const OVERLAY_SIZE: usize = 32;
const WORKING_FRAMES: usize = 108;
const OVERLAY_FADE_STEPS: usize = 9;
const OVERLAY_FADE_DURATION: std::time::Duration = std::time::Duration::from_millis(160);

fn normalize_overlay_state(state: TaskbarState) -> TaskbarState {
    match state {
        TaskbarState::Unread(n) => TaskbarState::Unread(n.clamp(1, 10)),
        other => other,
    }
}

fn overlay_fade_alpha(step: usize) -> f32 {
    if OVERLAY_FADE_STEPS <= 1 {
        return 1.0;
    }
    (step as f32 + 1.0) / OVERLAY_FADE_STEPS as f32
}

fn alpha_to_fade_step(alpha: f32) -> Option<usize> {
    let a = clamp01(alpha);
    if a <= 0.02 {
        None
    } else {
        let idx = ((a * OVERLAY_FADE_STEPS as f32).ceil() as usize)
            .saturating_sub(1)
            .min(OVERLAY_FADE_STEPS - 1);
        Some(idx)
    }
}

pub(super) fn scale_overlay_alpha(rgba: &[u8], alpha: f32) -> Vec<u8> {
    let a = clamp01(alpha);
    let mut out = rgba.to_vec();
    for px in out.as_chunks_mut::<4>().0 {
        px[3] = (px[3] as f32 * a).round() as u8;
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FadePhase {
    Steady,
    FadingIn,
    FadingOut,
}

#[derive(Clone, Copy, Debug)]
struct OverlayTransition {
    shown: TaskbarState,
    target: TaskbarState,
    phase: FadePhase,
    started: std::time::Instant,
    from_alpha: f32,
}

impl OverlayTransition {
    fn new(now: std::time::Instant) -> Self {
        Self {
            shown: TaskbarState::Idle,
            target: TaskbarState::Idle,
            phase: FadePhase::Steady,
            started: now,
            from_alpha: 0.0,
        }
    }

    fn current_alpha(&self, now: std::time::Instant) -> f32 {
        let t = clamp01(
            now.saturating_duration_since(self.started).as_secs_f32()
                / OVERLAY_FADE_DURATION.as_secs_f32(),
        );
        match self.phase {
            FadePhase::Steady => {
                if self.shown == TaskbarState::Idle {
                    0.0
                } else {
                    1.0
                }
            }
            FadePhase::FadingIn => {
                let eased = 1.0 - (1.0 - t).powi(3);
                self.from_alpha + (1.0 - self.from_alpha) * eased
            }
            FadePhase::FadingOut => {
                let eased = t * t;
                self.from_alpha * (1.0 - eased)
            }
        }
    }

    fn set_target(&mut self, state: TaskbarState, now: std::time::Instant) {
        let next = normalize_overlay_state(state);
        if next == self.target {
            return;
        }
        let cur = self.current_alpha(now);
        self.target = next;
        if self.shown == TaskbarState::Idle && next != TaskbarState::Idle {
            self.shown = next;
            self.from_alpha = 0.0;
            self.phase = FadePhase::FadingIn;
            self.started = now;
        } else if next == self.shown && next != TaskbarState::Idle {
            self.from_alpha = cur;
            self.phase = FadePhase::FadingIn;
            self.started = now;
        } else if self.shown != TaskbarState::Idle {
            self.from_alpha = cur;
            self.phase = FadePhase::FadingOut;
            self.started = now;
        } else {
            self.phase = FadePhase::Steady;
            self.from_alpha = 0.0;
        }
    }

    fn step(&mut self, now: std::time::Instant) -> (TaskbarState, f32, bool) {
        let t = clamp01(
            now.saturating_duration_since(self.started).as_secs_f32()
                / OVERLAY_FADE_DURATION.as_secs_f32(),
        );
        match self.phase {
            FadePhase::Steady => (
                self.shown,
                if self.shown == TaskbarState::Idle { 0.0 } else { 1.0 },
                self.shown == TaskbarState::Working,
            ),
            FadePhase::FadingIn => {
                if t >= 1.0 {
                    self.phase = FadePhase::Steady;
                    self.from_alpha = 1.0;
                    (self.shown, 1.0, self.shown == TaskbarState::Working)
                } else {
                    (self.shown, self.current_alpha(now), true)
                }
            }
            FadePhase::FadingOut => {
                if t >= 1.0 {
                    if self.target == TaskbarState::Idle {
                        self.shown = TaskbarState::Idle;
                        self.phase = FadePhase::Steady;
                        self.from_alpha = 0.0;
                        (TaskbarState::Idle, 0.0, false)
                    } else {
                        self.shown = self.target;
                        self.from_alpha = 0.0;
                        self.phase = FadePhase::FadingIn;
                        self.started = now;
                        (self.shown, 0.0, true)
                    }
                } else {
                    (self.shown, self.current_alpha(now), true)
                }
            }
        }
    }
}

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
    /// Unread finished turn count (`1..=9`, or `>= 10` rendered as `"…"`).
    Unread(u8),
}

impl TaskbarState {
    pub(super) fn tooltip(self) -> &'static str {
        match self {
            Self::Idle => "RCodex",
            Self::Working => "RCodex — Выполнение…",
            Self::NeedsAttention => "RCodex — Требуется внимание",
            Self::Failed => "RCodex — Ошибка",
            Self::Completed => "RCodex — Готово",
            Self::Unread(_) => "RCodex — Непрочитанные чаты",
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
    Activate(Option<String>),
    ToggleHotkey,
    OpenChat(String),
    Reply(String, String),
    NewChat,
    Exit,
}

pub(super) const SINGLE_INSTANCE_MUTEX: &str = r"Local\RCodex.SingleInstance";
pub(super) const AUTOSTART_RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub(super) const AUTOSTART_VALUE_NAME: &str = "RCodex";
pub(super) const EXPLORER_DIR_KEY: &str = r"Software\Classes\Directory\shell\RCodex";
pub(super) const EXPLORER_BG_KEY: &str = r"Software\Classes\Directory\Background\shell\RCodex";
pub(super) const HOTKEY_PRESETS: &[&str] = &[
    "Alt+Shift+C",
    "Ctrl+Shift+Space",
    "Ctrl+Alt+C",
    "Alt+Space",
];

pub(super) fn autostart_command(exe_path: &str) -> String {
    format!("\"{exe_path}\" --minimized")
}

pub(super) fn explorer_menu_command(exe_path: &str) -> String {
    format!("\"{exe_path}\" \"%V\"")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GlobalHotkey {
    pub modifiers: u32,
    pub vk: u32,
}

pub(super) fn parse_global_hotkey(spec: &str) -> Option<GlobalHotkey> {
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_WIN: u32 = 0x0008;

    let mut modifiers = 0u32;
    let mut vk = None;
    for raw in spec.split('+') {
        let part = raw.trim();
        if part.is_empty() {
            return None;
        }
        let upper = part.to_ascii_uppercase();
        match upper.as_str() {
            "CTRL" | "CONTROL" => modifiers |= MOD_CONTROL,
            "ALT" => modifiers |= MOD_ALT,
            "SHIFT" => modifiers |= MOD_SHIFT,
            "WIN" | "META" | "SUPER" => modifiers |= MOD_WIN,
            "SPACE" => {
                if vk.replace(0x20).is_some() {
                    return None;
                }
            }
            s if s.len() == 1 => {
                let b = s.as_bytes()[0];
                if b.is_ascii_alphanumeric() {
                    if vk.replace(b as u32).is_some() {
                        return None;
                    }
                } else {
                    return None;
                }
            }
            s if s.starts_with('F') => {
                let n: u32 = s[1..].parse().ok()?;
                if !(1..=12).contains(&n) || vk.replace(0x6F + n).is_some() {
                    return None;
                }
            }
            _ => return None,
        }
    }
    let vk = vk?;
    if modifiers == 0 {
        return None;
    }
    Some(GlobalHotkey { modifiers, vk })
}

pub(super) fn next_hotkey_preset(current: &str) -> &'static str {
    let idx = HOTKEY_PRESETS
        .iter()
        .position(|p| p.eq_ignore_ascii_case(current.trim()));
    match idx {
        Some(i) => HOTKEY_PRESETS[(i + 1) % HOTKEY_PRESETS.len()],
        None => HOTKEY_PRESETS[0],
    }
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

fn reply_arguments(thread: &str) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .append_pair("action", "reply")
        .append_pair("thread", thread)
        .finish()
}

fn toast_command(thread: Option<&str>, arguments: &str, reply: &str) -> TrayCommand {
    let Some(thread) = thread else {
        return TrayCommand::Open;
    };
    let pairs: Vec<_> = url::form_urlencoded::parse(arguments.as_bytes()).collect();
    if pairs.len() == 2
        && pairs.iter().any(|(key, value)| key == "action" && value == "reply")
        && pairs.iter().any(|(key, value)| key == "thread" && value == thread)
        && !reply.trim().is_empty()
    {
        TrayCommand::Reply(thread.to_owned(), reply.trim().to_owned())
    } else {
        TrayCommand::OpenChat(thread.to_owned())
    }
}

fn toast_xml(title: &str, body: &str, thread: Option<&str>) -> String {
    let actions = thread
        .map(|thread| {
            format!(
                "<actions><input id=\"reply\" type=\"text\" placeHolderContent=\"Ответить...\"/><action content=\"Ответить\" arguments=\"{}\" activationType=\"foreground\" hint-inputId=\"reply\"/></actions>",
                xml_escape(&reply_arguments(thread))
            )
        })
        .unwrap_or_default();
    format!(
        "<toast activationType=\"foreground\" duration=\"short\" launch=\"{}\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual>{actions}<audio silent=\"true\"/></toast>",
        xml_escape(thread.unwrap_or("")),
        xml_escape(title),
        xml_escape(body)
    )
}

fn completion_toast_tag(thread: &str) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    thread.hash(&mut hash);
    format!("{:016x}", hash.finish())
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

fn circle_rgba(size: usize, color: [u8; 3]) -> Vec<u8> {
    let mut out = vec![0; size * size * 4];
    let radius = size as f32 / 2.0;
    for y in 0..size {
        for x in 0..size {
            let mut covered = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let dx = x as f32 + (sx as f32 + 0.5) / 4.0 - radius;
                    let dy = y as f32 + (sy as f32 + 0.5) / 4.0 - radius;
                    covered += i32::from(dx * dx + dy * dy <= radius * radius);
                }
            }
            let pixel = &mut out[(y * size + x) * 4..][..4];
            pixel[..3].copy_from_slice(&color);
            pixel[3] = ((covered * 255 + 8) / 16) as u8;
        }
    }
    out
}

fn unread_label(count: u8) -> String {
    if count > 9 {
        "…".into()
    } else {
        count.max(1).to_string()
    }
}

/// Four samples per axis at the target DPI; glyphs use a high-resolution Segoe UI mask.
pub(super) fn render_overlay_rgba(state: TaskbarState, frame: usize, size: usize) -> Vec<u8> {
    let mut out = vec![0u8; size * size * 4];
    if state == TaskbarState::Idle {
        return out;
    }
    let samples = 4usize;
    let inv = 1.0 / (samples * samples) as f32;
    let half_span = 125.0_f32.to_radians();
    let angle = -std::f32::consts::FRAC_PI_4
        + frame as f32 * std::f32::consts::TAU / WORKING_FRAMES as f32;

    for y in 0..size {
        for x in 0..size {
            let mut acc = [0.0_f32; 4];
            for sy in 0..samples {
                for sx in 0..samples {
                    let fx = (x as f32 + (sx as f32 + 0.5) / samples as f32) * 16.0 / size as f32;
                    let fy = (y as f32 + (sy as f32 + 0.5) / samples as f32) * 16.0 / size as f32;
                    let mut p = [0.0_f32; 4];
                    match state {
                        TaskbarState::Idle => {}
                        TaskbarState::Working => {
                            let d =
                                arc_distance(fx, fy, 5.4, angle, half_span);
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
                        TaskbarState::Unread(_) => {
                            let dist = ((fx - 8.0).powi(2) + (fy - 8.0).powi(2)).sqrt();
                            if dist <= BADGE_OUTER_R {
                                blend_over(&mut p, UNREAD_BORDER_RGB, 0.95);
                            }
                            if dist <= BADGE_INNER_R + 0.55 {
                                blend_over(&mut p, UNREAD_BG_RGB, 1.0);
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
            let idx = (y * size + x) * 4;
            if a > 1e-4 {
                let premul_inv = inv / a;
                out[idx] = (clamp01(acc[0] * premul_inv) * 255.0).round() as u8;
                out[idx + 1] = (clamp01(acc[1] * premul_inv) * 255.0).round() as u8;
                out[idx + 2] = (clamp01(acc[2] * premul_inv) * 255.0).round() as u8;
                out[idx + 3] = (a * 255.0).round() as u8;
            }
        }
    }
    #[cfg(windows)]
    if let TaskbarState::Unread(count) = state {
        let mask = platform::unread_glyph_mask(&unread_label(count), size);
        for (pixel, coverage) in out.as_chunks_mut::<4>().0.iter_mut().zip(mask) {
            for i in 0..3 {
                pixel[i] = ((pixel[i] as u32 * (255 - coverage as u32)
                    + UNREAD_FG_RGB[i] as u32 * coverage as u32
                    + 127)
                    / 255) as u8;
            }
        }
    }
    out
}

#[cfg(any(windows, test))]
pub(super) fn rgba_to_bgra_topdown(rgba: &[u8]) -> Vec<u8> {
    let mut bgra = Vec::with_capacity(rgba.len());
    for p in rgba.as_chunks::<4>().0.iter() {
        let a = p[3] as u32;
        bgra.extend([
            (p[2] as u32 * a / 255) as u8,
            (p[1] as u32 * a / 255) as u8,
            (p[0] as u32 * a / 255) as u8,
            p[3],
        ]);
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
            Arc, Mutex, OnceLock,
            atomic::{AtomicUsize, Ordering},
        },
    };

    const APP_USER_MODEL_ID: &str = "RCodex.Desktop";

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
    const WM_MOUSEWHEEL: u32 = 0x020A;
    const WM_TIMER: u32 = 0x0113;
    const MORE_TIMER: usize = 1;
    const WM_LBUTTONUP: usize = 0x0202;
    const WM_LBUTTONUP_U32: u32 = 0x0202;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_LBUTTONDBLCLK: usize = 0x0203;
    const WM_RBUTTONUP: usize = 0x0205;
    const WM_CONTEXTMENU: usize = 0x007B;
    const WM_MOUSELEAVE: u32 = 0x02A3;
    const WM_APP: u32 = 0x8000;
    const WM_TRAY: u32 = WM_APP + 42;
    const WM_COPYDATA: u32 = 0x004A;
    const WM_HOTKEY: u32 = 0x0312;
    const COPYDATA_ACTIVATE: usize = 0x5243_4F44;
    const HOTKEY_ID: i32 = 1;
    const MOD_NOREPEAT: u32 = 0x4000;
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const KEY_READ: u32 = 0x20019;
    const NIN_BALLOONHIDE: usize = 0x0403;
    const NIN_BALLOONTIMEOUT: usize = 0x0404;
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
    const DT_CENTER: u32 = 0x0000_0001;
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
    // windows-0.62.2 Windows.UI.Notifications and Windows.Foundation bindings.
    const IID_ITOAST_ACTIVATED_EVENT_ARGS: Guid = Guid {
        data1: 0xe3bf_92f3, data2: 0xc197, data3: 0x436f,
        data4: [0x82, 0x65, 0x06, 0x25, 0x82, 0x4f, 0x8d, 0xac],
    };
    const IID_ITOAST_ACTIVATED_EVENT_ARGS2: Guid = Guid {
        data1: 0xab7d_a512, data2: 0xcc61, data3: 0x568e,
        data4: [0x81, 0xbe, 0x30, 0x4a, 0xc3, 0x10, 0x38, 0xfa],
    };
    const IID_IPROPERTY_VALUE: Guid = Guid {
        data1: 0x4bd6_82dd, data2: 0x7554, data3: 0x40e9,
        data4: [0x9a, 0x9b, 0x82, 0x65, 0x4e, 0xde, 0x7e, 0x62],
    };
    const IID_INPUT_MAP: Guid = {
        // windows-collections IMap<HSTRING, IInspectable> RuntimeType signature.
        let iid = windows::core::GUID::from_signature(windows::core::imp::ConstBuffer::from_slice(
            b"pinterface({3c2925fe-8519-45c1-aa79-197b6718c1c1};string;cinterface(IInspectable))",
        ));
        Guid { data1: iid.data1, data2: iid.data2, data3: iid.data3, data4: iid.data4 }
    };
    const IID_ITOAST_NOTIFICATION2: Guid = Guid {
        data1: 0x9dfb_9fd1,
        data2: 0x143a,
        data3: 0x490e,
        data4: [0x90, 0xbf, 0xb9, 0xfb, 0xa7, 0x13, 0x2d, 0xe7],
    };
    const IID_ITOAST_NOTIFICATION_MANAGER_STATICS2: Guid = Guid {
        data1: 0x7ab9_3c52,
        data2: 0x0e48,
        data3: 0x4750,
        data4: [0xba, 0x9d, 0x1a, 0x41, 0x13, 0x98, 0x18, 0x47],
    };
    const COMPLETION_TOAST_GROUP: &str = "complete";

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
    type SetOverlayIconFn = unsafe extern "system" fn(*mut c_void, isize, isize, *const u16) -> i32;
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
    type AddActivatedFn = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut i64) -> i32;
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
        invoke:
            unsafe extern "system" fn(*mut ToastActivatedHandler, *mut c_void, *mut c_void) -> i32,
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
        args: *mut c_void,
    ) -> i32 {
        let key = unsafe { (*this).thread_key.clone() };
        let (arguments, reply) = unsafe { activated_reply(args) }.unwrap_or_default();
        push_tray_cmd(toast_command(key.as_deref(), &arguments, &reply));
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
        fn CoUninitialize();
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
        ro_uninit: unsafe extern "system" fn(),
        create_str: WindowsCreateStringFn,
        delete_str: WindowsDeleteStringFn,
        raw_str: unsafe extern "system" fn(*mut c_void, *mut u32) -> *const u16,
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
            let p_uninit = GetProcAddress(hmod, c"RoUninitialize".as_ptr().cast());
            let p_create = GetProcAddress(hmod, c"WindowsCreateString".as_ptr().cast());
            let p_delete = GetProcAddress(hmod, c"WindowsDeleteString".as_ptr().cast());
            let p_raw = GetProcAddress(hmod, c"WindowsGetStringRawBuffer".as_ptr().cast());
            let p_act = GetProcAddress(hmod, c"RoActivateInstance".as_ptr().cast());
            let p_fac = GetProcAddress(hmod, c"RoGetActivationFactory".as_ptr().cast());
            if p_init.is_null()
                || p_uninit.is_null()
                || p_create.is_null()
                || p_delete.is_null()
                || p_raw.is_null()
                || p_act.is_null()
                || p_fac.is_null()
            {
                return None;
            }
            Some(CombaseApi {
                ro_init: std::mem::transmute::<*const c_void, RoInitializeFn>(p_init),
                ro_uninit: std::mem::transmute::<*const c_void, unsafe extern "system" fn()>(
                    p_uninit,
                ),
                create_str: std::mem::transmute::<*const c_void, WindowsCreateStringFn>(p_create),
                delete_str: std::mem::transmute::<*const c_void, WindowsDeleteStringFn>(p_delete),
                raw_str: std::mem::transmute::<*const c_void, unsafe extern "system" fn(*mut c_void, *mut u32) -> *const u16>(p_raw),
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
        fn RegOpenKeyExW(
            h_key: isize,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut isize,
        ) -> i32;
        fn RegQueryValueExW(
            h_key: isize,
            lp_value_name: *const u16,
            lp_reserved: *const u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegDeleteValueW(h_key: isize, lp_value_name: *const u16) -> i32;
        fn RegDeleteTreeW(h_key: isize, lp_sub_key: *const u16) -> i32;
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
        fn GdiFlush() -> i32;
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
        fn GetSystemMetrics(index: i32) -> i32;
        fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
        fn MsgWaitForMultipleObjectsEx(
            count: u32, handles: *const isize, timeout: u32, wake_mask: u32, flags: u32,
        ) -> u32;
        fn PeekMessageW(msg: *mut Msg, hwnd: isize, first: u32, last: u32, remove: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn SetTimer(hwnd: isize, id: usize, elapsed: u32, callback: *const c_void) -> usize;
        fn KillTimer(hwnd: isize, id: usize) -> i32;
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
        fn GetForegroundWindow() -> isize;
        fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
        fn FindWindowExW(
            hwnd_parent: isize,
            hwnd_child_after: isize,
            lpsz_class: *const u16,
            lpsz_window: *const u16,
        ) -> isize;
        fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, lpdw_process_id: *mut u32) -> u32;
        fn RegisterHotKey(hwnd: isize, id: i32, fs_modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: isize, id: i32) -> i32;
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
        fn CreateEventW(attrs: *const c_void, manual: i32, initial: i32, name: *const u16) -> isize;
        fn CreateMutexW(attrs: *const c_void, initial_owner: i32, name: *const u16) -> isize;
        fn GetLastError() -> u32;
        fn SetEvent(event: isize) -> i32;
        fn CloseHandle(handle: isize) -> i32;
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

    unsafe fn take_hstring(api: &CombaseApi, string: *mut c_void) -> String {
        if string.is_null() {
            return String::new();
        }
        let mut len = 0;
        let raw = unsafe { (api.raw_str)(string, &mut len) };
        let text = if raw.is_null() || len == 0 {
            String::new()
        } else {
            String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(raw, len as usize) })
        };
        unsafe { (api.delete_str)(string) };
        text
    }

    unsafe fn activated_reply(args: *mut c_void) -> Option<(String, String)> {
        type GetValueFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
        type LookupFn = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> i32;
        let api = combase_api()?;
        unsafe {
            let arguments = com_qi(args, &IID_ITOAST_ACTIVATED_EVENT_ARGS);
            if arguments.is_null() { return None; }
            // IInspectable has six slots; Arguments and UserInput are at slot 6.
            let get: GetValueFn = std::mem::transmute(*(*arguments.cast::<ComObject>()).vtbl.add(6));
            let mut raw = null_mut();
            let hr = get(arguments, &mut raw);
            com_release(arguments);
            if hr < 0 { return None; }
            let arguments = take_hstring(api, raw);
            let args2 = com_qi(args, &IID_ITOAST_ACTIVATED_EVENT_ARGS2);
            if args2.is_null() { return None; }
            let get: GetValueFn = std::mem::transmute(*(*args2.cast::<ComObject>()).vtbl.add(6));
            let mut input = null_mut();
            let hr = get(args2, &mut input);
            com_release(args2);
            if hr < 0 { return None; }
            // UserInput returns IPropertySet; query its IMap<HSTRING, IInspectable>.
            let map = com_qi(input, &IID_INPUT_MAP);
            com_release(input);
            if map.is_null() { return None; }
            let key = make_hstring(api, "reply");
            let lookup: LookupFn = std::mem::transmute(*(*map.cast::<ComObject>()).vtbl.add(6));
            let mut value = null_mut();
            let hr = lookup(map, key, &mut value);
            (api.delete_str)(key);
            com_release(map);
            if hr < 0 { return None; }
            let property = com_qi(value, &IID_IPROPERTY_VALUE);
            com_release(value);
            if property.is_null() { return None; }
            // IPropertyValue::GetString is slot 19 in the generated vtable.
            let get: GetValueFn = std::mem::transmute(*(*property.cast::<ComObject>()).vtbl.add(19));
            let mut raw = null_mut();
            let hr = get(property, &mut raw);
            com_release(property);
            if hr < 0 { return None; }
            Some((arguments, take_hstring(api, raw)))
        }
    }

    fn ensure_toast_registration() {
        static DONE: OnceLock<()> = OnceLock::new();
        DONE.get_or_init(|| {
            let aumid_w = wide_z(APP_USER_MODEL_ID);
            unsafe {
                let _ = SetCurrentProcessExplicitAppUserModelID(aumid_w.as_ptr());
            }
            let exe = current_exe_path();
            let logo = cache_toast_logo("logo-rcodex.png", include_bytes!(concat!(env!("OUT_DIR"), "/logo.png")));
            let shortcut_icon = cache_toast_logo("logo-rcodex.ico", include_bytes!(concat!(env!("OUT_DIR"), "/desktop.ico")));
            // 1. Register HKCU\Software\Classes\AppUserModelId\RCodex.Desktop
            unsafe {
                let sub = wide_z(&format!(
                    r"Software\Classes\AppUserModelId\{APP_USER_MODEL_ID}"
                ));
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
                    let name_v = wide_z("RCodex");
                    let _ = RegSetValueExW(
                        hkey,
                        name_k.as_ptr(),
                        0,
                        REG_SZ,
                        name_v.as_ptr().cast(),
                        (name_v.len() * 2) as u32,
                    );
                    if let Some(ref logo_path) = logo {
                        let icon_k = wide_z("IconUri");
                        let icon_v = wide_z(&logo_path.to_string_lossy());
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
                let old_lnk = lnk_dir.join("Codex Rust.lnk");
                if old_lnk.exists() {
                    let _ = std::fs::remove_file(&old_lnk);
                }
                let lnk_path = lnk_dir.join("RCodex.lnk");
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
                        let desc_w = wide_z("RCodex");
                        let set_desc: SetWideStrFn = std::mem::transmute(*(*obj).vtbl.add(7));
                        let set_wd: SetWideStrFn = std::mem::transmute(*(*obj).vtbl.add(9));
                        let set_icon: SetIconLocFn = std::mem::transmute(*(*obj).vtbl.add(17));
                        let set_path: SetWideStrFn = std::mem::transmute(*(*obj).vtbl.add(20));
                        let _ = set_path(sl, exe_w.as_ptr());
                        let _ = set_wd(sl, dir_w.as_ptr());
                        let icon_w = wide_z(&shortcut_icon.as_deref().unwrap_or(&exe_path).to_string_lossy());
                        let _ = set_icon(sl, icon_w.as_ptr(), 0);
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

    fn cache_toast_logo(name: &str, bytes: &[u8]) -> Option<PathBuf> {
        let path = PathBuf::from(crate::transport::DATA)
            .join("notifications")
            .join(name);
        std::fs::create_dir_all(path.parent()?).ok()?;
        if std::fs::read(&path).ok().as_deref() != Some(bytes) {
            std::fs::write(&path, bytes).ok()?;
        }
        Some(path)
    }

    fn tag_completion_toast(api: &CombaseApi, toast: *mut c_void, key: &str) -> bool {
        type SetString = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
        unsafe {
            let tagged = com_qi(toast, &IID_ITOAST_NOTIFICATION2);
            if tagged.is_null() {
                return false;
            }
            let tag = make_hstring(api, &completion_toast_tag(key));
            let group = make_hstring(api, COMPLETION_TOAST_GROUP);
            let vtbl = (*tagged.cast::<ComObject>()).vtbl;
            // IToastNotification2::SetTag and SetGroup.
            let set_tag: SetString = std::mem::transmute(*vtbl.add(6));
            let set_group: SetString = std::mem::transmute(*vtbl.add(8));
            let ok = !tag.is_null() && !group.is_null()
                && set_tag(tagged, tag) >= 0 && set_group(tagged, group) >= 0;
            let _ = (api.delete_str)(tag);
            let _ = (api.delete_str)(group);
            com_release(tagged);
            ok
        }
    }

    fn dismiss_winrt_completion(key: &str) {
        type History = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
        type Remove = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) -> i32;
        let Some(api) = combase_api() else {
            return;
        };
        unsafe {
            let hr = (api.ro_init)(RO_INIT_SINGLETHREADED);
            if hr < 0 && hr != RPC_E_CHANGED_MODE {
                return;
            }
            let class = make_hstring(api, "Windows.UI.Notifications.ToastNotificationManager");
            let mut manager = null_mut();
            let mut history = null_mut();
            if !class.is_null()
                && (api.get_factory)(class, &IID_ITOAST_NOTIFICATION_MANAGER_STATICS2, &mut manager) >= 0
                && !manager.is_null()
            {
                // IToastNotificationManagerStatics2::History.
                let get_history: History = std::mem::transmute(*(*manager.cast::<ComObject>()).vtbl.add(6));
                if get_history(manager, &mut history) >= 0 && !history.is_null() {
                    let tag = make_hstring(api, &completion_toast_tag(key));
                    let group = make_hstring(api, COMPLETION_TOAST_GROUP);
                    let app = make_hstring(api, APP_USER_MODEL_ID);
                    if !tag.is_null() && !group.is_null() && !app.is_null() {
                        // IToastNotificationHistory::RemoveGroupedTagWithId.
                        let remove: Remove = std::mem::transmute(*(*history.cast::<ComObject>()).vtbl.add(8));
                        let _ = remove(history, tag, group, app);
                    }
                    for value in [tag, group, app] {
                        let _ = (api.delete_str)(value);
                    }
                }
            }
            com_release(history);
            com_release(manager);
            let _ = (api.delete_str)(class);
            if hr >= 0 {
                (api.ro_uninit)();
            }
        }
    }

    fn show_winrt_toast(title: &str, body: &str, thread_key: Option<String>, completion: bool) -> bool {
        let Some(api) = combase_api() else {
            return false;
        };
        ensure_toast_registration();
        unsafe {
            let hr_ro = (api.ro_init)(RO_INIT_SINGLETHREADED);
            if hr_ro < 0 && hr_ro != RPC_E_CHANGED_MODE {
                return false;
            }
            let ok = (|| {
                let xml_str = toast_xml(title, body, thread_key.as_deref());
                let h_xml_class = make_hstring(api, "Windows.Data.Xml.Dom.XmlDocument");
                let h_mgr_class =
                    make_hstring(api, "Windows.UI.Notifications.ToastNotificationManager");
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
                let mut document: *mut c_void = null_mut();
                let mut mgr: *mut c_void = null_mut();
                let mut notifier: *mut c_void = null_mut();
                let mut factory: *mut c_void = null_mut();
                let mut toast: *mut c_void = null_mut();
                let mut toast_iface: *mut c_void = null_mut();

                if (api.activate)(h_xml_class, &mut xml_doc) == S_OK && !xml_doc.is_null() {
                    let iid_document = Guid {
                        data1: 0xf7f3a506,
                        data2: 0x1e87,
                        data3: 0x42d6,
                        data4: [0xbc, 0xfb, 0xb8, 0xc8, 0x09, 0xfa, 0x54, 0x94],
                    };
                    document = com_qi(xml_doc, &iid_document);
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
                                if !document.is_null()
                                    && create_toast(factory, document, &mut toast) == S_OK
                                    && !toast.is_null()
                                {
                                    toast_iface = com_qi(toast, &IID_ITOAST_NOTIFICATION);
                                    if !toast_iface.is_null() {
                                        let handler =
                                            Box::into_raw(Box::new(ToastActivatedHandler {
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
                                    let tagged = !completion || thread_key.as_deref()
                                        .is_none_or(|key| tag_completion_toast(api, toast, key));
                                    if tagged && show(notifier, toast) == S_OK {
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
                com_release(document);
                com_release(xml_doc);
                for h in [h_xml_class, h_mgr_class, h_toast_class, h_xml, h_aumid] {
                    let _ = (api.delete_str)(h);
                }
                ok
            })();
            if hr_ro >= 0 {
                (api.ro_uninit)();
            }
            ok
        }
    }

    fn dib_info(size: usize) -> BitmapInfo {
        BitmapInfo {
            header: BitmapInfoHeader {
                bi_size: size_of::<BitmapInfoHeader>() as u32,
                bi_width: size as i32,
                bi_height: -(size as i32),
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
        }
    }

    pub(super) fn unread_glyph_mask(text: &str, size: usize) -> Vec<u8> {
        let high = size * 4;
        let mut mask = vec![0; size * size];
        unsafe {
            let dc = CreateCompatibleDC(0);
            if dc == 0 {
                return mask;
            }
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &dib_info(high), DIB_RGB_COLORS, &mut bits, 0, 0);
            if bmp == 0 || bits.is_null() {
                if bmp != 0 {
                    DeleteObject(bmp);
                }
                DeleteDC(dc);
                return mask;
            }
            let old_bmp = SelectObject(dc, bmp);
            std::ptr::write_bytes(bits.cast::<u8>(), 0, high * high * 4);
            let face = wide_z("Segoe UI");
            let font = CreateFontW(
                -(high as i32 * 3 / 4),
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
                4,
                0,
                face.as_ptr(),
            );
            if font != 0 {
                let old_font = SelectObject(dc, font);
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, colorref(255, 255, 255));
                let mut rect = Rect {
                    left: 0,
                    top: 0,
                    right: high as i32,
                    bottom: high as i32,
                };
                let text = wide_z(text);
                DrawTextW(
                    dc,
                    text.as_ptr(),
                    -1,
                    &mut rect,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                GdiFlush();
                let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), high * high * 4);
                for y in 0..size {
                    for x in 0..size {
                        let mut total = 0u32;
                        for sy in 0..4 {
                            for sx in 0..4 {
                                total += pixels[((y * 4 + sy) * high + x * 4 + sx) * 4] as u32;
                            }
                        }
                        mask[y * size + x] = ((total + 8) / 16) as u8;
                    }
                }
                SelectObject(dc, old_font);
                DeleteObject(font);
            }
            SelectObject(dc, old_bmp);
            DeleteObject(bmp);
            DeleteDC(dc);
        }
        mask
    }

    fn create_hicon_from_rgba(rgba: &[u8], size: usize) -> Option<isize> {
        let bgra = rgba_to_bgra_topdown(rgba);
        unsafe {
            let mut bits = null_mut();
            let color_bmp = CreateDIBSection(0, &dib_info(size), DIB_RGB_COLORS, &mut bits, 0, 0);
            if color_bmp == 0 || bits.is_null() {
                if color_bmp != 0 {
                    DeleteObject(color_bmp);
                }
                return None;
            }
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len());
            let mask = vec![0u8; size.div_ceil(16) * 2 * size];
            let mask_bmp = CreateBitmap(size as i32, size as i32, 1, 1, mask.as_ptr().cast());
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

    #[link(name = "msimg32")]
    unsafe extern "system" {
        fn AlphaBlend(
            dst: isize,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            src: isize,
            sx: i32,
            sy: i32,
            sw: i32,
            sh: i32,
            blend: u32,
        ) -> i32;
    }

    unsafe fn paint_circle(dc: isize, x: i32, y: i32, diameter: i32) {
        let size = diameter.max(1) as usize;
        let rgba = circle_rgba(size, ATTENTION_RGB);
        let bgra = rgba_to_bgra_topdown(&rgba);
        unsafe {
            let mem = CreateCompatibleDC(dc);
            if mem == 0 {
                return;
            }
            let mut bits = null_mut();
            let bmp = CreateDIBSection(mem, &dib_info(size), DIB_RGB_COLORS, &mut bits, 0, 0);
            if bmp != 0 && !bits.is_null() {
                std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len());
                let old = SelectObject(mem, bmp);
                // BLENDFUNCTION: AC_SRC_OVER, flags=0, opacity=255, AC_SRC_ALPHA.
                AlphaBlend(
                    dc, x, y, diameter, diameter, mem, 0, 0, diameter, diameter, 0x01FF0000,
                );
                SelectObject(mem, old);
            }
            if bmp != 0 {
                DeleteObject(bmp);
            }
            DeleteDC(mem);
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

    fn tray_toast_key() -> &'static Mutex<Option<(String, bool)>> {
        static K: OnceLock<Mutex<Option<(String, bool)>>> = OnceLock::new();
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
        pressed: Option<usize>,
        tracking_leave: bool,
        rows: Vec<PopupRow>,
        rects: Vec<Rect>,
        width: i32,
        height: i32,
        content_height: i32,
        scroll: i32,
        wheel_delta: i32,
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
                pressed: None,
                tracking_leave: false,
                rows: Vec::new(),
                rects: Vec::new(),
                width: 340,
                height: 100,
                content_height: 100,
                scroll: 0,
                wheel_delta: 0,
                dpi_scale: 1.0,
            }
        }
    }

    impl TrayPopupData {
        fn hover_more(&self) -> Option<usize> {
            self.hover.filter(|&i| {
                self.pressed.is_none()
                    && matches!(self.rows.get(i), Some(PopupRow::ShowMore { .. }))
            })
        }
        fn hit(&self, x: i32, y: i32, allow_more: bool) -> Option<usize> {
            if y < 0 || y >= self.height {
                return None;
            }
            let y = y + self.scroll;
            self.rects.iter().enumerate().find_map(|(i, r)| {
                (x >= r.left
                    && x < r.right
                    && y >= r.top
                    && y < r.bottom
                    && self.rows.get(i).is_some_and(|row| {
                        row.clickable() && (allow_more || !matches!(row, PopupRow::ShowMore { .. }))
                    }))
                .then_some(i)
            })
        }
        fn wheel(&mut self, delta: i32) {
            self.wheel_delta += delta;
            let steps = self.wheel_delta / 120;
            self.wheel_delta %= 120;
            let step = (32.0 * self.dpi_scale).round() as i32 * 3;
            self.scroll =
                (self.scroll - steps * step).clamp(0, (self.content_height - self.height).max(0));
            self.hover = None;
        }
        fn reveal(&mut self, index: usize) {
            let rect = self.rects[index];
            if rect.top < self.scroll {
                self.scroll = rect.top;
            }
            if rect.bottom > self.scroll + self.height {
                self.scroll = rect.bottom - self.height;
            }
            self.scroll = self
                .scroll
                .clamp(0, (self.content_height - self.height).max(0));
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
        let limit = if p.expanded { usize::MAX } else { 5 };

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
        if has_more && !p.expanded {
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
        p.content_height = y + pad;
        let work = popup_work_area(p.anchor);
        p.height = p
            .content_height
            .min((work.bottom - work.top - px(16.0)).max(1));
        p.scroll = p.scroll.clamp(0, (p.content_height - p.height).max(0));
    }

    fn popup_work_area(anchor: Point) -> Rect {
        let mon = unsafe { MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST) };
        let mut mi = MonitorInfo {
            cb_size: size_of::<MonitorInfo>() as u32,
            rc_monitor: Rect::default(),
            rc_work: Rect::default(),
            dw_flags: 0,
        };
        if mon != 0 && unsafe { GetMonitorInfoW(mon, &mut mi) } != 0 {
            mi.rc_work
        } else {
            Rect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        }
    }

    unsafe fn place_popup(hwnd: isize, anchor: Point, w: i32, h: i32, scale: f32) {
        let margin = (8.0 * scale).round() as i32;
        let work = popup_work_area(anchor);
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
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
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

        let (rows, rects, hover, scale, scroll) = popup_data()
            .lock()
            .map(|p| {
                (
                    p.rows.clone(),
                    p.rects.clone(),
                    p.hover,
                    p.dpi_scale,
                    p.scroll,
                )
            })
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
                let rect = Rect {
                    top: rect.top - scroll,
                    bottom: rect.bottom - scroll,
                    ..*rect
                };
                if rect.bottom <= 0 || rect.top >= ch {
                    continue;
                }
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
                            paint_circle(dc, text_left, cy - dot_d / 2, dot_d);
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
        let next = match p
            .hover
            .and_then(|cur| indices.iter().position(|&i| i == cur))
        {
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
            p.reveal(next);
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
                    if wparam & 1 == 0 {
                        p.pressed = None;
                    }
                    if !p.tracking_leave {
                        p.tracking_leave = true;
                        need_track = true;
                    }
                    let hit = p.hit(mx, my, true);
                    if hit != p.hover {
                        p.hover = hit;
                        need_paint = true;
                        unsafe {
                            KillTimer(hwnd, MORE_TIMER);
                        }
                        if wparam & 1 == 0
                            && hit.is_some_and(|i| {
                                matches!(p.rows.get(i), Some(PopupRow::ShowMore { .. }))
                            })
                        {
                            unsafe {
                                SetTimer(hwnd, MORE_TIMER, 220, null());
                            }
                        }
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
            WM_TIMER if wparam == MORE_TIMER => {
                unsafe {
                    KillTimer(hwnd, MORE_TIMER);
                }
                let hit = popup_data().lock().ok().and_then(|p| p.hover_more());
                if let Some(i) = hit {
                    activate_popup_row(hwnd, i);
                }
                0
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam >> 16) & 0xffff) as i16 as i32;
                if let Ok(mut p) = popup_data().lock() {
                    p.wheel(delta);
                }
                unsafe {
                    KillTimer(hwnd, MORE_TIMER);
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_MOUSELEAVE => {
                unsafe {
                    KillTimer(hwnd, MORE_TIMER);
                }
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
            WM_LBUTTONDOWN => {
                unsafe {
                    KillTimer(hwnd, MORE_TIMER);
                }
                let x = (lparam & 0xffff) as i16 as i32;
                let y = ((lparam >> 16) & 0xffff) as i16 as i32;
                if let Ok(mut p) = popup_data().lock() {
                    p.pressed = p.hit(x, y, true);
                }
                0
            }
            WM_LBUTTONUP_U32 => {
                let mx = (lparam & 0xffff) as i16 as i32;
                let my = ((lparam >> 16) & 0xffff) as i16 as i32;
                let hit = popup_data().lock().ok().and_then(|mut p| {
                    let hit = p.hit(mx, my, false);
                    p.pressed.take().filter(|pressed| Some(*pressed) == hit)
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
                unsafe {
                    KillTimer(hwnd, MORE_TIMER);
                }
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
        let class_name = wide_z("RCodexTrayMenu");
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
                p.pressed = None;
                p.scroll = 0;
                p.wheel_delta = 0;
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

    #[repr(C)]
    struct CopyDataStruct {
        dw_data: usize,
        cb_data: u32,
        lp_data: *const c_void,
    }

    pub(crate) struct SingleInstanceGuard(isize);

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            if self.0 != 0 {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
                self.0 = 0;
            }
        }
    }

    pub(crate) fn acquire_single_instance(folder: Option<&str>) -> Option<SingleInstanceGuard> {
        let name = wide_z(SINGLE_INSTANCE_MUTEX);
        let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        if handle == 0 {
            return Some(SingleInstanceGuard(0));
        }
        let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if !already {
            return Some(SingleInstanceGuard(handle));
        }
        unsafe {
            let class_name = wide_z("RCodexTrayHost");
            let hwnd = FindWindowExW(HWND_MESSAGE, 0, class_name.as_ptr(), null());
            if hwnd != 0 {
                let mut pid = 0u32;
                let _ = GetWindowThreadProcessId(hwnd, &mut pid);
                if pid != 0 {
                    let _ = AllowSetForegroundWindow(pid);
                }
                let payload: Vec<u16> = folder
                    .map(|f| f.encode_utf16().collect())
                    .unwrap_or_default();
                let cds = CopyDataStruct {
                    dw_data: COPYDATA_ACTIVATE,
                    cb_data: (payload.len() * size_of::<u16>()) as u32,
                    lp_data: if payload.is_empty() {
                        null()
                    } else {
                        payload.as_ptr() as *const c_void
                    },
                };
                let _ = SendMessageW(
                    hwnd,
                    WM_COPYDATA,
                    0,
                    &cds as *const CopyDataStruct as isize,
                );
            }
            let _ = CloseHandle(handle);
        }
        None
    }

    fn reg_set_sz(subkey: &str, name: Option<&str>, value: &str) -> Result<(), String> {
        let subkey_w = wide_z(subkey);
        let name_w = name.map(wide_z);
        let val_w = wide_z(value);
        let mut hkey = 0isize;
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey_w.as_ptr(),
                0,
                null(),
                0,
                KEY_WRITE,
                null(),
                &mut hkey,
                null_mut(),
            )
        };
        if status != 0 {
            return Err(format!("RegCreateKeyExW failed ({status})"));
        }
        let res = unsafe {
            RegSetValueExW(
                hkey,
                name_w.as_ref().map_or(null(), |v| v.as_ptr()),
                0,
                REG_SZ,
                val_w.as_ptr() as *const u8,
                (val_w.len() * size_of::<u16>()) as u32,
            )
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if res != 0 {
            Err(format!("RegSetValueExW failed ({res})"))
        } else {
            Ok(())
        }
    }

    fn reg_value_exists(subkey: &str, name: Option<&str>) -> bool {
        let subkey_w = wide_z(subkey);
        let name_w = name.map(wide_z);
        let mut hkey = 0isize;
        let status = unsafe {
            RegOpenKeyExW(HKEY_CURRENT_USER, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey)
        };
        if status != 0 {
            return false;
        }
        let mut size = 0u32;
        let mut ty = 0u32;
        let res = unsafe {
            RegQueryValueExW(
                hkey,
                name_w.as_ref().map_or(null(), |v| v.as_ptr()),
                null(),
                &mut ty,
                null_mut(),
                &mut size,
            )
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        res == 0 && ty == REG_SZ && size > 0
    }

    pub(crate) fn is_autostart_enabled() -> bool {
        reg_value_exists(AUTOSTART_RUN_KEY, Some(AUTOSTART_VALUE_NAME))
    }

    pub(crate) fn set_autostart_enabled(enabled: bool) -> Result<(), String> {
        if enabled {
            let exe = current_exe_path()
                .ok_or_else(|| "Не удалось определить путь к RCodex.exe".to_owned())?
                .to_string_lossy()
                .into_owned();
            reg_set_sz(AUTOSTART_RUN_KEY, Some(AUTOSTART_VALUE_NAME), &autostart_command(&exe))
        } else {
            let subkey_w = wide_z(AUTOSTART_RUN_KEY);
            let name_w = wide_z(AUTOSTART_VALUE_NAME);
            let mut hkey = 0isize;
            let status = unsafe {
                RegOpenKeyExW(HKEY_CURRENT_USER, subkey_w.as_ptr(), 0, KEY_WRITE, &mut hkey)
            };
            if status != 0 {
                return Ok(());
            }
            let _ = unsafe { RegDeleteValueW(hkey, name_w.as_ptr()) };
            unsafe {
                let _ = RegCloseKey(hkey);
            }
            Ok(())
        }
    }

    pub(crate) fn is_explorer_menu_enabled() -> bool {
        reg_value_exists(EXPLORER_DIR_KEY, None)
    }

    pub(crate) fn set_explorer_menu_enabled(enabled: bool) -> Result<(), String> {
        if enabled {
            let exe = current_exe_path()
                .ok_or_else(|| "Не удалось определить путь к RCodex.exe".to_owned())?
                .to_string_lossy()
                .into_owned();
            let cmd = explorer_menu_command(&exe);
            for base in [EXPLORER_DIR_KEY, EXPLORER_BG_KEY] {
                reg_set_sz(base, None, "Открыть в RCodex")?;
                reg_set_sz(base, Some("Icon"), &exe)?;
                reg_set_sz(&format!(r"{base}\command"), None, &cmd)?;
            }
            Ok(())
        } else {
            for base in [EXPLORER_DIR_KEY, EXPLORER_BG_KEY] {
                let subkey_w = wide_z(base);
                let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, subkey_w.as_ptr()) };
            }
            Ok(())
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: isize,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        if msg == WM_COPYDATA && lparam != 0 {
            let cds = unsafe { &*(lparam as *const CopyDataStruct) };
            if cds.dw_data == COPYDATA_ACTIVATE {
                let folder = if !cds.lp_data.is_null() && cds.cb_data >= 2 {
                    let count = (cds.cb_data as usize) / size_of::<u16>();
                    let slice = unsafe {
                        std::slice::from_raw_parts(cds.lp_data as *const u16, count)
                    };
                    let decoded = String::from_utf16_lossy(slice)
                        .trim_end_matches('\0')
                        .trim()
                        .to_owned();
                    (!decoded.is_empty()).then_some(decoded)
                } else {
                    None
                };
                push_tray_cmd(TrayCommand::Activate(folder));
                return 1;
            }
        }
        if msg == WM_HOTKEY && wparam == HOTKEY_ID as usize {
            push_tray_cmd(TrayCommand::ToggleHotkey);
            return 0;
        }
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
            if matches!(event, NIN_BALLOONHIDE | NIN_BALLOONTIMEOUT) {
                if let Ok(mut slot) = tray_toast_key().lock() {
                    *slot = None;
                }
                return 0;
            }
            if event == NIN_BALLOONUSERCLICK {
                let target = tray_toast_key().lock().ok().and_then(|mut k| k.take().map(|(key, _)| key));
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

    #[repr(C)]
    struct Msg {
        hwnd: isize,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        point: Point,
        private: u32,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    struct OverlayState {
        hwnd: isize,
        state: TaskbarState,
        size: usize,
    }

    struct OverlaySignal {
        event: isize,
        state: Mutex<Option<OverlayState>>,
    }

    impl OverlaySignal {
        fn publish(&self, state: Option<OverlayState>) {
            *self.state.lock().unwrap() = state;
            unsafe { SetEvent(self.event); }
        }
    }

    impl Drop for OverlaySignal {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.event); }
        }
    }

    const BADGE_STATES: [TaskbarState; 14] = [
        TaskbarState::Idle, TaskbarState::NeedsAttention, TaskbarState::Failed,
        TaskbarState::Completed, TaskbarState::Unread(1), TaskbarState::Unread(2),
        TaskbarState::Unread(3), TaskbarState::Unread(4), TaskbarState::Unread(5),
        TaskbarState::Unread(6), TaskbarState::Unread(7), TaskbarState::Unread(8),
        TaskbarState::Unread(9), TaskbarState::Unread(10),
    ];

    struct OverlayIcons {
        working: [isize; WORKING_FRAMES],
        working_fade: [isize; OVERLAY_FADE_STEPS],
        badges: [[isize; OVERLAY_FADE_STEPS]; BADGE_STATES.len()],
    }

    impl OverlayIcons {
        fn new(size: usize) -> Self {
            let create = |rgba: &[u8]| create_hicon_from_rgba(rgba, size).unwrap_or(0);
            let working_base = render_overlay_rgba(TaskbarState::Working, 0, size);
            let working_fade = std::array::from_fn(|step| {
                if step + 1 == OVERLAY_FADE_STEPS {
                    create(&working_base)
                } else {
                    let scaled = scale_overlay_alpha(&working_base, overlay_fade_alpha(step));
                    create(&scaled)
                }
            });
            let badges = BADGE_STATES.map(|state| {
                if state == TaskbarState::Idle {
                    [0; OVERLAY_FADE_STEPS]
                } else {
                    let base = render_overlay_rgba(state, 0, size);
                    std::array::from_fn(|step| {
                        if step + 1 == OVERLAY_FADE_STEPS {
                            create(&base)
                        } else {
                            let scaled = scale_overlay_alpha(&base, overlay_fade_alpha(step));
                            create(&scaled)
                        }
                    })
                }
            });
            Self {
                working: std::array::from_fn(|i| {
                    create(&render_overlay_rgba(TaskbarState::Working, i, size))
                }),
                working_fade,
                badges,
            }
        }
    }

    impl Drop for OverlayIcons {
        fn drop(&mut self) {
            for icon in self
                .working
                .into_iter()
                .chain(self.working_fade)
                .chain(self.badges.into_iter().flatten())
            {
                if icon != 0 {
                    unsafe { DestroyIcon(icon); }
                }
            }
        }
    }

    fn overlay_worker(signal: Arc<OverlaySignal>) {
        unsafe {
            if CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED) < 0 {
                std::thread::sleep(std::time::Duration::from_secs(1));
                return;
            }
            // Release the shell object and its icons before leaving the apartment.
            (|| {
                let mut ptr: *mut c_void = null_mut();
                let hr = CoCreateInstance(
                    &CLSID_TASKBAR_LIST,
                    null_mut(),
                    CLSCTX_INPROC_SERVER,
                    &IID_ITASKBAR_LIST3,
                    &mut ptr,
                );
                if hr < 0 || ptr.is_null() {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    return;
                }
                let obj = ptr.cast::<ComObject>();
                // ITaskbarList::HrInit is vtable slot 3.
                let hr_init: HrInitFn = std::mem::transmute(*(*obj).vtbl.add(3));
                if hr_init(ptr) < 0 {
                    let release: ReleaseFn = std::mem::transmute(*(*obj).vtbl.add(2));
                    let _ = release(ptr);
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    return;
                }
                run_overlay(ptr, &signal);
                let release: ReleaseFn = std::mem::transmute(*(*obj).vtbl.add(2));
                let _ = release(ptr);
            })();
            CoUninitialize();
        }
    }

    fn run_overlay(taskbar: *mut c_void, signal: &OverlaySignal) {
        use std::time::{Duration, Instant};

        const FRAME_INTERVAL: Duration = Duration::from_nanos(16_666_667);
        let set_overlay: SetOverlayIconFn =
            unsafe { std::mem::transmute(*(*taskbar.cast::<ComObject>()).vtbl.add(18)) };
        let descriptions = BADGE_STATES.map(|state| wide_z(state.description()));
        let working_description = wide_z(TaskbarState::Working.description());
        let mut icons = None;
        let mut cached_size = 0;
        let mut current: Option<OverlayState> = None;
        let mut last_applied: Option<(isize, isize)> = None;
        let mut next_frame = Instant::now();
        let mut started = next_frame;
        let mut transition = OverlayTransition::new(next_frame);
        let mut retry = false;
        loop {
            let Some(state) = *signal.state.lock().unwrap() else { break };
            if cached_size != state.size {
                icons = Some(OverlayIcons::new(state.size));
                cached_size = state.size;
                last_applied = None;
                // A state change may have arrived during start-up or a DPI change.
                if *signal.state.lock().unwrap() != Some(state) {
                    continue;
                }
            }
            let cache = icons.as_ref().unwrap();
            let now = Instant::now();
            let changed = current != Some(state);
            if changed {
                if let Some(old) = current.filter(|old| old.hwnd != state.hwnd) {
                    unsafe { set_overlay(taskbar, old.hwnd, 0, null()); }
                    transition = OverlayTransition::new(now);
                    last_applied = None;
                }
                if state.state == TaskbarState::Working
                    && transition.shown != TaskbarState::Working
                {
                    started = now;
                }
                transition.set_target(state.state, now);
                next_frame = now;
                current = Some(state);
            }
            let (shown_state, alpha, animating) = transition.step(now);
            if changed || ((animating || retry) && now >= next_frame) {
                let (icon, description) = match shown_state {
                    TaskbarState::Idle => (0, null()),
                    TaskbarState::Working => match alpha_to_fade_step(alpha) {
                        None => (0, null()),
                        Some(step) if step + 1 == OVERLAY_FADE_STEPS => {
                            let frame = (now.duration_since(started).as_nanos()
                                / FRAME_INTERVAL.as_nanos())
                                as usize
                                % WORKING_FRAMES;
                            (cache.working[frame], working_description.as_ptr())
                        }
                        Some(step) => (cache.working_fade[step], working_description.as_ptr()),
                    },
                    other => match alpha_to_fade_step(alpha) {
                        None => (0, null()),
                        Some(step) => {
                            let badge = normalize_overlay_state(other);
                            let i = BADGE_STATES.iter().position(|&item| item == badge).unwrap();
                            (cache.badges[i][step], descriptions[i].as_ptr())
                        }
                    },
                };
                if last_applied != Some((state.hwnd, icon)) || retry {
                    let result = unsafe { set_overlay(taskbar, state.hwnd, icon, description) };
                    // Drop missed frames when Explorer is slow instead of sending a burst.
                    retry = result < 0;
                    if !retry {
                        last_applied = Some((state.hwnd, icon));
                    }
                }
                next_frame = now + if retry { Duration::from_millis(500) } else { FRAME_INTERVAL };
            }
            let timeout = if animating || retry {
                next_frame.saturating_duration_since(Instant::now()).as_micros().div_ceil(1_000) as u32
            } else {
                u32::MAX
            };
            match unsafe { MsgWaitForMultipleObjectsEx(1, &signal.event, timeout, 0x04ff, 4) } {
                1 => unsafe {
                    let mut msg: Msg = zeroed();
                    while PeekMessageW(&mut msg, 0, 0, 0, 1) != 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                },
                u32::MAX => break,
                _ => {}
            }
        }
        if let Some(state) = current {
            unsafe { set_overlay(taskbar, state.hwnd, 0, null()); }
        }
    }

    pub(super) struct WinTaskbar {
        overlay: Option<(Arc<OverlaySignal>, std::thread::JoinHandle<()>)>,
        applied: Option<OverlayState>,
        tray_hwnd: isize,
        tray_icon: isize,
        tray_added: bool,
        tray_state: TaskbarState,
        hidden_to_tray: bool,
        registered_hotkey: Option<String>,
    }

    impl Default for WinTaskbar {
        fn default() -> Self {
            Self {
                overlay: None,
                applied: None,
                tray_hwnd: 0,
                tray_icon: 0,
                tray_added: false,
                tray_state: TaskbarState::Idle,
                hidden_to_tray: false,
                registered_hotkey: None,
            }
        }
    }

    impl WinTaskbar {
        pub(super) fn set_overlay(&mut self, hwnd: isize, state: TaskbarState) {
            let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
            let size = unsafe { GetSystemMetricsForDpi(49, dpi).max(GetSystemMetrics(49)) }
                .max(OVERLAY_SIZE as i32) as usize;
            let state = OverlayState { hwnd, state, size };
            if self.overlay.as_ref().is_some_and(|(_, worker)| worker.is_finished()) {
                if let Some((_, worker)) = self.overlay.take() {
                    let _ = worker.join();
                }
                self.applied = None;
            }
            if self.applied == Some(state) {
                return;
            }
            if let Some((overlay, _)) = &self.overlay {
                overlay.publish(Some(state));
            } else {
                ensure_toast_registration();
                let event = unsafe { CreateEventW(null(), 0, 0, null()) };
                if event == 0 {
                    return;
                }
                let signal = Arc::new(OverlaySignal { event, state: Mutex::new(Some(state)) });
                let worker = signal.clone();
                let Ok(worker) = std::thread::Builder::new()
                    .name("taskbar-overlay".into())
                    .spawn(move || overlay_worker(worker))
                else {
                    return;
                };
                self.overlay = Some((signal, worker));
            }
            self.applied = Some(state);
        }

        fn ensure_tray_window(&mut self) -> bool {
            if self.tray_hwnd != 0 {
                return true;
            }
            let class_name = wide_z("RCodexTrayHost");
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
            let _ = self.ensure_tray_window();
            if !enabled {
                if self.hidden_to_tray {
                    self.restore_window(main_hwnd);
                }
                // Removing a temporary tray icon also cancels its pending balloon.
                if !tray_toast_key().lock().is_ok_and(|slot| slot.is_some()) {
                    self.remove_tray();
                }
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

        pub(super) fn is_window_focused(&self, main_hwnd: isize) -> bool {
            !self.hidden_to_tray
                && unsafe { IsIconic(main_hwnd) == 0 && GetForegroundWindow() == main_hwnd }
        }

        pub(super) fn unregister_hotkey(&mut self) {
            if self.registered_hotkey.take().is_some() && self.tray_hwnd != 0 {
                unsafe {
                    let _ = UnregisterHotKey(self.tray_hwnd, HOTKEY_ID);
                }
            }
        }

        pub(super) fn sync_hotkey(&mut self, enabled: bool, spec: &str) {
            if !enabled {
                self.unregister_hotkey();
                return;
            }
            let normalized = spec.trim();
            if self.registered_hotkey.as_deref() == Some(normalized) {
                return;
            }
            self.unregister_hotkey();
            let Some(hk) = parse_global_hotkey(normalized) else {
                return;
            };
            if !self.ensure_tray_window() {
                return;
            }
            let ok = unsafe {
                RegisterHotKey(self.tray_hwnd, HOTKEY_ID, hk.modifiers | MOD_NOREPEAT, hk.vk) != 0
            };
            if ok {
                self.registered_hotkey = Some(normalized.to_owned());
            }
        }

        pub(super) fn dismiss_completion(&mut self, key: &str) {
            dismiss_winrt_completion(key);
            if let Ok(mut slot) = tray_toast_key().lock()
                && slot.as_ref().is_some_and(|(chat, completion)| *completion && chat == key)
            {
                *slot = None;
                if self.tray_added {
                    let data = self.notify_data(NIF_INFO, TaskbarState::Completed);
                    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
                }
            }
        }

        pub(super) fn show_toast(
            &mut self,
            title: &str,
            body: &str,
            thread_key: Option<String>,
            state: TaskbarState,
        ) {
            // Primary: native WinRT Toast notification (shows in Windows 10/11 Notification Center).
            let completion = state == TaskbarState::Completed;
            if show_winrt_toast(title, body, thread_key.clone(), completion) {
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
                *slot = thread_key.map(|key| (key, completion));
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
            if unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) } == 0
                && let Ok(mut slot) = tray_toast_key().lock()
            {
                *slot = None;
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
            if let Some((overlay, worker)) = self.overlay.take() {
                overlay.publish(None);
                // The worker releases the cached HICONs before exiting.
                let _ = worker.join();
            }
            self.unregister_hotkey();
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
            }
        }
    }
    #[cfg(test)]
    mod popup_tests {
        use super::*;

        #[test]
        fn taskbar_more_hover_and_scrolling_reach_every_chat_and_action() {
            let snapshot = TrayMenuState {
                unread: Vec::new(),
                recent: (0..40)
                    .map(|i| TrayChatItem {
                        key: i.to_string(),
                        title: i.to_string(),
                        subtitle: String::new(),
                    })
                    .collect(),
            };
            let mut p = TrayPopupData::default();
            rebuild_popup_layout(&mut p, &snapshot);
            let more = p
                .rows
                .iter()
                .position(|r| matches!(r, PopupRow::ShowMore { .. }))
                .unwrap();
            p.height = p.content_height;
            let r = p.rects[more];
            assert_eq!(p.hit(r.left + 1, r.top + 1, true), Some(more));
            assert_eq!(p.hit(r.left + 1, r.top + 1, false), None);
            p.hover = Some(more);
            assert_eq!(p.hover_more(), Some(more));
            p.pressed = p.hit(r.left + 1, r.top + 1, true);
            assert_eq!(
                p.hover_more(),
                None,
                "a queued hover timer must not expand during a held click"
            );
            p.pressed = None;
            assert_eq!(p.hover_more(), Some(more));
            p.expanded = true;
            rebuild_popup_layout(&mut p, &snapshot);
            assert_eq!(
                p.rows
                    .iter()
                    .filter(|r| matches!(r, PopupRow::Chat { .. }))
                    .count(),
                40
            );
            p.height = 180;
            p.wheel(-60);
            assert_eq!(p.scroll, 0);
            p.wheel(-60);
            assert_eq!(p.scroll, 96);
            p.wheel(-32760);
            assert_eq!(p.scroll, p.content_height - p.height);
            let last = p.rows.len() - 1;
            p.reveal(last);
            let r = p.rects[last];
            assert_eq!(p.hit(r.left + 1, r.top - p.scroll + 1, true), Some(last));
            p.reveal(0);
            assert_eq!(p.scroll, p.rects[0].top);
            p.wheel(32760);
            assert_eq!(p.scroll, 0);
            assert_eq!(p.hit(10, -1, true), None);
            assert_eq!(p.hit(10, p.height, true), None);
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
        pub(super) fn is_window_focused(&self, _: isize) -> bool { false }
        pub(super) fn sync_hotkey(&mut self, _: bool, _: &str) {}
        pub(super) fn show_toast(&mut self, _: &str, _: &str, _: Option<String>, _: TaskbarState) {}
        pub(super) fn dismiss_completion(&mut self, _: &str) {}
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

    pub(super) fn dismiss_completion(&mut self, key: &str) {
        self.inner.dismiss_completion(key);
    }

    pub(super) fn hide_to_tray(&mut self, hwnd: isize) {
        self.inner.hide_to_tray(hwnd);
    }

    pub(super) fn restore_window(&mut self, hwnd: isize) {
        self.inner.restore_window(hwnd);
    }

    pub(super) fn is_window_focused(&self, hwnd: isize) -> bool {
        self.inner.is_window_focused(hwnd)
    }

    pub(super) fn sync_hotkey(&mut self, enabled: bool, spec: &str) {
        self.inner.sync_hotkey(enabled, spec);
    }

    pub(super) fn remove_tray(&mut self) {
        self.inner.remove_tray();
    }

    pub(super) fn drain_commands(&self) -> Vec<TrayCommand> {
        platform::drain_tray_cmds()
    }
}

#[cfg(windows)]
pub(crate) use platform::{
    acquire_single_instance, is_autostart_enabled, is_explorer_menu_enabled,
    set_autostart_enabled, set_explorer_menu_enabled,
};

#[cfg(not(windows))]
pub(crate) struct SingleInstanceGuard;
#[cfg(not(windows))]
pub(crate) fn acquire_single_instance(_: Option<&str>) -> Option<SingleInstanceGuard> {
    Some(SingleInstanceGuard)
}
#[cfg(not(windows))]
pub(super) fn is_autostart_enabled() -> bool { false }
#[cfg(not(windows))]
pub(super) fn set_autostart_enabled(_: bool) -> Result<(), String> { Ok(()) }
#[cfg(not(windows))]
pub(super) fn is_explorer_menu_enabled() -> bool { false }
#[cfg(not(windows))]
pub(super) fn set_explorer_menu_enabled(_: bool) -> Result<(), String> { Ok(()) }

fn launch_options_slot() -> &'static std::sync::Mutex<Option<(bool, Option<String>)>> {
    static SLOT: std::sync::OnceLock<std::sync::Mutex<Option<(bool, Option<String>)>>> =
        std::sync::OnceLock::new();
    SLOT.get_or_init(|| std::sync::Mutex::new(None))
}

pub(crate) fn set_launch_options(minimized: bool, folder: Option<String>) {
    if let Ok(mut slot) = launch_options_slot().lock() {
        *slot = Some((minimized, folder));
    }
}

pub(super) fn take_launch_options() -> Option<(bool, Option<String>)> {
    launch_options_slot().lock().ok().and_then(|mut s| s.take())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count_opaque(rgba: &[u8]) -> usize {
        rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count()
    }

    fn has_color_near(rgba: &[u8], target: [u8; 3], tol: i16) -> bool {
        rgba.as_chunks::<4>().0.iter().any(|p| {
            p[3] > 180
                && (p[0] as i16 - target[0] as i16).abs() <= tol
                && (p[1] as i16 - target[1] as i16).abs() <= tol
                && (p[2] as i16 - target[2] as i16).abs() <= tol
        })
    }

    #[test]
    fn overlay_rgba_uniform_radius_and_unread_digits() {
        let idle = render_overlay_rgba(TaskbarState::Idle, 0, OVERLAY_SIZE);
        assert_eq!(count_opaque(&idle), 0);

        let working_0 = render_overlay_rgba(TaskbarState::Working, 0, OVERLAY_SIZE);
        let working_2 = render_overlay_rgba(TaskbarState::Working, 2, OVERLAY_SIZE);
        assert!(count_opaque(&working_0) > 20);
        assert_ne!(working_0, working_2, "working badge must advance");
        assert!(has_color_near(&working_0, WORKING_RGB, 24));
        assert!(has_color_near(&working_0, OUTLINE_RGB, 24));

        let attn = render_overlay_rgba(TaskbarState::NeedsAttention, 0, OVERLAY_SIZE);
        let failed = render_overlay_rgba(TaskbarState::Failed, 0, OVERLAY_SIZE);
        let done = render_overlay_rgba(TaskbarState::Completed, 0, OVERLAY_SIZE);
        assert!(has_color_near(&attn, ATTENTION_RGB, 16));
        assert!(has_color_near(&failed, FAILED_RGB, 16));
        assert!(has_color_near(&done, COMPLETED_RGB, 16));
        // Uniform outer badge size across attention, failed, and completed.
        assert_eq!(count_opaque(&attn), count_opaque(&failed));
        assert_eq!(count_opaque(&attn), count_opaque(&done));

        let u1 = render_overlay_rgba(TaskbarState::Unread(1), 0, OVERLAY_SIZE);
        let u9 = render_overlay_rgba(TaskbarState::Unread(9), 0, OVERLAY_SIZE);
        let u12 = render_overlay_rgba(TaskbarState::Unread(12), 0, OVERLAY_SIZE);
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
    fn taskbar_dpi_badges_and_tray_circles_have_antialiased_edges() {
        for size in [16, 20, 32, 48, 64] {
            let badge = render_overlay_rgba(TaskbarState::Unread(10), 0, size);
            assert_eq!(badge.len(), size * size * 4);
            assert!(
                badge
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[3] > 0 && p[3] < 255)
            );
            let circle = circle_rgba(size, ATTENTION_RGB);
            assert_eq!(circle[(size / 2 * size + size / 2) * 4 + 3], 255);
            assert!(
                circle
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[3] > 0 && p[3] < 255)
            );
        }
        assert_eq!(unread_label(9), "9");
        assert_eq!(unread_label(10), "…");
        assert_eq!(unread_label(255), "…");
        assert_eq!(
            rgba_to_bgra_topdown(&[200, 100, 50, 128]),
            [25, 50, 100, 128]
        );
    }

    #[test]
    fn overlay_transition_fades_all_states_and_handles_switches() {
        use std::time::{Duration, Instant};

        let t0 = Instant::now();
        let mut tr = OverlayTransition::new(t0);
        let (st, a, anim) = tr.step(t0);
        assert_eq!(st, TaskbarState::Idle);
        assert_eq!(a, 0.0);
        assert!(!anim);

        // Idle -> NeedsAttention fades in over OVERLAY_FADE_DURATION.
        tr.set_target(TaskbarState::NeedsAttention, t0);
        let (st, a_mid, anim_mid) = tr.step(t0 + Duration::from_millis(80));
        assert_eq!(st, TaskbarState::NeedsAttention);
        assert!(a_mid > 0.0 && a_mid < 1.0);
        assert!(anim_mid);
        let (st, a_end, anim_end) = tr.step(t0 + OVERLAY_FADE_DURATION);
        assert_eq!(st, TaskbarState::NeedsAttention);
        assert_eq!(a_end, 1.0);
        assert!(!anim_end);

        // NeedsAttention -> Completed fades out first, then fades in Completed.
        let t1 = t0 + OVERLAY_FADE_DURATION;
        tr.set_target(TaskbarState::Completed, t1);
        let (st, a_out, anim_out) = tr.step(t1 + Duration::from_millis(80));
        assert_eq!(st, TaskbarState::NeedsAttention);
        assert!(a_out > 0.0 && a_out < 1.0);
        assert!(anim_out);
        let t2 = t1 + OVERLAY_FADE_DURATION;
        let (st, a_flip, anim_flip) = tr.step(t2);
        assert_eq!(st, TaskbarState::Completed);
        assert_eq!(a_flip, 0.0);
        assert!(anim_flip);
        let (st, a_in, anim_in) = tr.step(t2 + OVERLAY_FADE_DURATION);
        assert_eq!(st, TaskbarState::Completed);
        assert_eq!(a_in, 1.0);
        assert!(!anim_in);

        // Completed -> Idle fades out and parks.
        let t3 = t2 + OVERLAY_FADE_DURATION;
        tr.set_target(TaskbarState::Idle, t3);
        let (st, _, anim_last) = tr.step(t3 + OVERLAY_FADE_DURATION);
        assert_eq!(st, TaskbarState::Idle);
        assert!(!anim_last);

        // Working stays animating after fade-in completes.
        let t4 = t3 + OVERLAY_FADE_DURATION;
        tr.set_target(TaskbarState::Working, t4);
        let (st, a_work, anim_work) = tr.step(t4 + OVERLAY_FADE_DURATION);
        assert_eq!(st, TaskbarState::Working);
        assert_eq!(a_work, 1.0);
        assert!(anim_work);

        // Alpha scaling leaves RGB untouched and halves alpha.
        let scaled = scale_overlay_alpha(&[200, 100, 50, 200], 0.5);
        assert_eq!(scaled, [200, 100, 50, 100]);
    }

    #[test]
    fn completion_toasts_use_short_duration_and_distinct_history_keys() {
        let xml = toast_xml("Chat", "Done", Some("chat-a"));
        assert!(xml.contains("duration=\"short\""));
        assert!(!xml.contains("scenario="));
        assert_ne!(completion_toast_tag("chat-a"), completion_toast_tag("chat-b"));
        assert_eq!(completion_toast_tag("chat-a").len(), 16);
    }

    #[test]
    fn taskbar_toast_has_reply_and_uses_only_app_sound() {
        let xml = toast_xml("A&B", "<done>", Some("thread\"&"));
        assert!(!xml.contains("appLogoOverride"));
        assert!(xml.contains("<input id=\"reply\" type=\"text\""));
        assert!(xml.contains("arguments=\"action=reply&amp;thread=thread%22%26\""));
        assert!(xml.contains("hint-inputId=\"reply\""));
        assert!(
            xml.contains("A&amp;B") && xml.contains("&lt;done&gt;") && xml.contains("thread&quot;")
        );
        assert!(xml.contains("<audio silent=\"true\"/>"));
        assert!(!toast_xml("Title", "Body", None).contains("<actions>"));
    }

    #[test]
    fn taskbar_toast_reply_arguments_route_only_to_the_originating_thread() {
        let thread = "thread& /ё";
        let args = reply_arguments(thread);
        assert_eq!(toast_command(Some(thread), &args, " Привет "),
            TrayCommand::Reply(thread.into(), "Привет".into()));
        for (args, text) in [(&args[..], " \n"), ("action=reply&thread=wrong", "Hi"), (thread, "Hi")] {
            assert_eq!(toast_command(Some(thread), args, text), TrayCommand::OpenChat(thread.into()));
        }
        assert_eq!(toast_command(None, &args, "Hi"), TrayCommand::Open);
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

    #[test]
    fn registry_commands_and_hotkey_parsing() {
        assert_eq!(
            autostart_command(r"D:\CodexRust\RCodex.exe"),
            "\"D:\\CodexRust\\RCodex.exe\" --minimized"
        );
        assert_eq!(
            explorer_menu_command(r"D:\CodexRust\RCodex.exe"),
            "\"D:\\CodexRust\\RCodex.exe\" \"%V\""
        );
        assert_eq!(
            parse_global_hotkey("Alt+Shift+C"),
            Some(GlobalHotkey {
                modifiers: 0x0001 | 0x0004,
                vk: b'C' as u32,
            })
        );
        assert_eq!(
            parse_global_hotkey("Ctrl+Shift+Space"),
            Some(GlobalHotkey {
                modifiers: 0x0002 | 0x0004,
                vk: 0x20,
            })
        );
        assert_eq!(
            parse_global_hotkey("Ctrl+F12"),
            Some(GlobalHotkey {
                modifiers: 0x0002,
                vk: 0x7B,
            })
        );
        assert!(parse_global_hotkey("C").is_none());
        assert!(parse_global_hotkey("Alt+").is_none());
        assert!(parse_global_hotkey("Ctrl+Shift+F13").is_none());
        assert_eq!(next_hotkey_preset("Alt+Shift+C"), "Ctrl+Shift+Space");
    }
}
