use super::*;
use crate::motion::{self, Track};
use std::{collections::HashMap, time::Instant};

const SCROLL_EPS: f32 = 0.25;
pub(super) const RIGHT_COLLAPSE_FEEDBACK: f32 = 180.;
pub(super) const RIGHT_COLLAPSE_INSTANT: f32 = 120.;
pub(super) const RIGHT_REOPEN_THRESHOLD: f32 = 150.;
pub(super) const RIGHT_RESTORE_MIN: f32 = 320.;
pub(super) const RIGHT_MAX: f32 = 1400.;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct RightDrag {
    pub raw_width: f32,
    pub saved_width: f32,
    pub panel: Panel,
    pub collapsed: bool,
}

impl RightDrag {
    pub(super) fn update(&mut self, raw_width: f32) -> (bool, bool) {
        self.raw_width = raw_width.max(0.);
        if self.collapsed {
            if self.raw_width >= RIGHT_REOPEN_THRESHOLD {
                self.collapsed = false;
                if self.raw_width >= RIGHT_RESTORE_MIN {
                    self.saved_width = self.raw_width.clamp(RIGHT_RESTORE_MIN, RIGHT_MAX);
                }
                return (false, true);
            }
            return (false, false);
        }
        if self.raw_width <= RIGHT_COLLAPSE_INSTANT {
            self.collapsed = true;
            return (true, false);
        }
        if self.raw_width >= RIGHT_RESTORE_MIN {
            self.saved_width = self.raw_width.clamp(RIGHT_RESTORE_MIN, RIGHT_MAX);
        }
        (false, false)
    }

    pub(super) fn finish(self) -> RightDragAction {
        let restored = self.saved_width.clamp(RIGHT_RESTORE_MIN, RIGHT_MAX);
        if self.collapsed || self.raw_width < RIGHT_COLLAPSE_FEEDBACK {
            RightDragAction::Collapse {
                saved_width: restored,
            }
        } else {
            let final_width = self.raw_width.clamp(RIGHT_RESTORE_MIN, RIGHT_MAX);
            RightDragAction::Resize {
                live_width: final_width,
                saved_width: final_width,
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum RightDragAction {
    Resize {
        live_width: f32,
        saved_width: f32,
    },
    Collapse {
        saved_width: f32,
    },
}

#[derive(Default)]
pub(super) struct SmoothScroll {
    /// Target scroll position in positive `[0.0, max_offset]` coordinates (`0.0` = top).
    target_pos: Option<f32>,
    last_step: Option<Instant>,
}

impl SmoothScroll {
    /// Convert GPUI's instant `ScrollDelta::Lines` jump into a smooth 60fps glide.
    /// Strictly clamps `current` and `target` into `[0.0, max_offset]`, cancels immediately
    /// when pushing past either boundary, and skips sub-`0.25px` offset writes.
    pub(super) fn absorb_wheel(
        &mut self,
        handle: &ScrollHandle,
        jumped_y: f32,
        target_delta_y: f32,
        reduced: bool,
    ) -> bool {
        let max_y = f32::from(handle.max_offset().y).max(0.);
        let raw_after_y = f32::from(handle.offset().y);
        if reduced || max_y <= 0.5 {
            let clamped_y = raw_after_y.clamp(-max_y, 0.);
            if (raw_after_y - clamped_y).abs() >= SCROLL_EPS {
                handle.set_offset(point(handle.offset().x, px(clamped_y)));
            }
            self.cancel();
            return false;
        }
        let current = (-(raw_after_y - jumped_y)).clamp(0., max_y);
        let at_top = current <= SCROLL_EPS && target_delta_y > 0.;
        let at_bottom = current >= max_y - SCROLL_EPS && target_delta_y < 0.;
        if at_top || at_bottom {
            let clamped_y = if at_top { 0. } else { -max_y };
            if (raw_after_y - clamped_y).abs() >= SCROLL_EPS {
                handle.set_offset(point(handle.offset().x, px(clamped_y)));
            }
            self.cancel();
            return false;
        }
        let base = self.target_pos.map_or(current, |t| t.clamp(0., max_y));
        let next_target = (base - target_delta_y).clamp(0., max_y);
        if (next_target - current).abs() < SCROLL_EPS {
            let clamped_y = -next_target;
            if (raw_after_y - clamped_y).abs() >= SCROLL_EPS {
                handle.set_offset(point(handle.offset().x, px(clamped_y)));
            }
            self.cancel();
            return false;
        }
        let revert_y = -current;
        if (raw_after_y - revert_y).abs() >= SCROLL_EPS {
            handle.set_offset(point(handle.offset().x, px(revert_y)));
        }
        self.target_pos = Some(next_target);
        self.last_step.get_or_insert_with(Instant::now);
        true
    }

    pub(super) fn cancel(&mut self) {
        self.target_pos = None;
        self.last_step = None;
    }

    pub(super) fn is_active(&self) -> bool {
        self.target_pos.is_some()
    }

    pub(super) fn shift(&mut self, delta_y: f32, max_y: f32) {
        let max_y = max_y.max(0.);
        if let Some(target) = &mut self.target_pos {
            *target = (*target - delta_y).clamp(0., max_y);
        }
    }

    pub(super) fn target_y(&self) -> Option<f32> {
        self.target_pos.map(|pos| -pos)
    }

    pub(super) fn scroll_to_pos(&mut self, handle: &ScrollHandle, target_pos: f32, reduced: bool) {
        let max_y = f32::from(handle.max_offset().y).max(0.);
        let target = target_pos.clamp(0., max_y);
        if reduced || max_y <= 0.5 {
            let clamped_y = -target;
            if (f32::from(handle.offset().y) - clamped_y).abs() >= SCROLL_EPS {
                handle.set_offset(point(handle.offset().x, px(clamped_y)));
            }
            self.cancel();
            return;
        }
        let cur = (-f32::from(handle.offset().y)).clamp(0., max_y);
        if (target - cur).abs() < SCROLL_EPS {
            self.cancel();
            return;
        }
        self.target_pos = Some(target);
        self.last_step = Some(Instant::now());
    }

    fn advance_pos(current: f32, target: f32, max_y: f32, dt: f32, reduced: bool) -> (f32, bool) {
        let max_y = max_y.max(0.);
        let cur = current.clamp(0., max_y);
        let tgt = target.clamp(0., max_y);
        let remaining = tgt - cur;
        if max_y <= 0.5 || reduced || remaining.abs() < SCROLL_EPS {
            return (tgt, false);
        }
        let alpha = 1. - (-18. * dt.clamp(1. / 240., 0.05)).exp();
        let next = (cur + remaining * alpha).clamp(0., max_y);
        if (next - cur).abs() < SCROLL_EPS {
            return (tgt, false);
        }
        let active = (tgt - next).abs() >= SCROLL_EPS;
        (next, active)
    }

    pub(super) fn step(&mut self, now: Instant, handle: &ScrollHandle, reduced: bool) -> bool {
        let Some(raw_target) = self.target_pos else {
            return false;
        };
        let max_y = f32::from(handle.max_offset().y).max(0.);
        if max_y <= 0.5 {
            self.cancel();
            return false;
        }
        let target = raw_target.clamp(0., max_y);
        self.target_pos = Some(target);
        let raw_cur_y = f32::from(handle.offset().y);
        let cur = (-raw_cur_y).clamp(0., max_y);
        let dt = self
            .last_step
            .map_or(1. / 60., |prev| now.saturating_duration_since(prev).as_secs_f32())
            .clamp(1. / 240., 0.05);
        self.last_step = Some(now);
        let (next_pos, active) = Self::advance_pos(cur, target, max_y, dt, reduced);
        let next_y = -next_pos;
        if (next_y - raw_cur_y).abs() >= SCROLL_EPS {
            handle.set_offset(point(handle.offset().x, px(next_y)));
        }
        if !active {
            self.cancel();
        }
        active
    }
}

#[derive(Default)]
pub(super) struct ToastMotion {
    pub(super) shown: Option<Instant>,
    closing: Option<(Instant, f32)>,
}

impl ToastMotion {
    pub(super) const DURATION: Duration = Duration::from_millis(200);
    const CURVE: motion::Curve = motion::Curve::EaseOut(200);

    pub(super) fn close(&mut self, now: Instant, reduced: bool) {
        if self.closing.is_none() {
            self.closing = Some((now, self.progress(now, reduced)));
        }
    }

    pub(super) fn closing(&self) -> bool {
        self.closing.is_some()
    }

    pub(super) fn progress(&self, now: Instant, reduced: bool) -> f32 {
        let sample = |start| Self::CURVE.sample(now.saturating_duration_since(start).as_secs_f32() * 1000.);
        if let Some((start, from)) = self.closing {
            if reduced { 0. } else { from * (1. - sample(start)) }
        } else if reduced {
            1.
        } else {
            self.shown.map_or(1., sample)
        }
    }

    pub(super) fn moving(&self, now: Instant) -> bool {
        self.closing.map(|(start, _)| start).or(self.shown)
            .is_some_and(|start| now.saturating_duration_since(start) < Self::DURATION)
    }
}

pub(super) fn lerp_rgb(a: u32, b: u32, t: f32) -> Rgba {
    let t = t.clamp(0., 1.);
    let ch = |shift: u32| {
        let from = ((a >> shift) & 0xff) as f32;
        let to = ((b >> shift) & 0xff) as f32;
        (from + (to - from) * t).round().clamp(0., 255.) as u32
    };
    rgb((ch(16) << 16) | (ch(8) << 8) | ch(0))
}

pub(super) fn fade_rgba(mut color: Rgba, scale: f32) -> Rgba {
    color.a *= scale.clamp(0., 1.);
    color
}

#[derive(Default)]
pub(super) struct Motion {
    wakeup: Option<Task<()>>,
    #[cfg(debug_assertions)]
    pub(super) frames: Option<super::tour::FrameLog>,
    sidebar: Track,
    panel: Track,
    zoom: Track,
    drawer: Track,
    menu: Track,
    profile_menu: Track,
    dialog: Track,
    composer: Track,
    context: Track,
    effort: Track,
    thumb_scale: Track,
    ultra_tint: Track,
    persistent_track: Track,
    ultra_note_track: Track,
    effort_label_track: Track,
    reasoning_list: Track,
    working_pill_track: Track,
    working_pill_label_track: Track,
    banner_track: Track,
    pub(super) working_pill_alpha: f32,
    working_pill_was_visible: bool,
    pub(super) working_pill_label_t: f32,
    pub(super) working_pill_text: String,
    pub(super) working_pill_prev_text: Option<String>,
    pub(super) working_pill_duration: String,
    pub(super) banner_alpha: f32,
    pub(super) banner_retained: Option<String>,
    pub(super) banner_retained_offline: bool,
    pub(super) context_percent: f32,
    pub(super) effort_ratio: f32,
    pub(super) effort_thumb_scale: f32,
    pub(super) effort_ultra_blend: f32,
    pub(super) effort_persistent_blend: f32,
    pub(super) effort_note_t: f32,
    pub(super) effort_anim_phase: f32,
    pub(super) effort_label_t: f32,
    pub(super) effort_label_curr: String,
    pub(super) effort_label_prev: Option<String>,
    pub(super) effort_label_curr_ultra: bool,
    pub(super) effort_label_prev_ultra: bool,
    pub(super) reasoning_list_t: f32,
    effort_anim_origin: Option<Instant>,
    previous_menu: Option<Menu>,
    pub(super) retained_menu: Option<Menu>,
    previous_dialog: Option<Modal>,
    pub(super) retained_panel: Option<Panel>,
    pub(super) panel_collapse_from: Option<f32>,
    pub(super) last_right: f32,
    pub(super) panel_progress: f32,
    pub(super) menu_opacity: f32,
    pub(super) profile_menu_opacity: f32,
    pub(super) dialog_opacity: f32,
    pub(super) composer_offset: f32,
    pub(super) reduced: bool,
    pub(super) drawer_open: bool,
    pub(super) disclosures: HashMap<String, (Track, f32)>,
    pub(super) ui_disclosures: HashMap<String, (Track, f32, bool)>,
    pub(super) user_bubbles: HashMap<String, (u64, Instant, bool)>,
    pub(super) hovers: HashMap<SharedString, (Track, f32, bool)>,
    pub(super) chat_wheel: SmoothScroll,
    pub(super) side_wheel: SmoothScroll,
    pub(super) nested_wheel: Option<(SharedString, ScrollHandle, SmoothScroll)>,
}
#[derive(Debug, Copy, Clone)]
pub(super) struct Layout {
    pub left: f32,
    pub middle: f32,
    pub right: f32,
    pub drawer: f32,
    pub sidebar_width: f32,
    pub panel_width: f32,
    pub divider: f32,
}
pub(super) fn drawer_mode(width: f32, sidebar: f32, panel: bool) -> bool {
    width < 730. || (panel && width < sidebar + 650.)
}
// At widths just above the overlay breakpoint the conversation keeps
// 355 logical pixels. Lay out the sidebar at the remaining width as well.
fn docked_sidebar(width: f32, preferred: f32) -> f32 {
    preferred.min((width - 355.).max(0.))
}
fn invalidate(window: &Win) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::{Foundation::HWND, Graphics::Gdi::InvalidateRect};
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::Win32(win) = handle.as_raw()
    {
        // SAFETY: this is our own live GPUI window, borrowed on the UI
        // thread. Mark it dirty for its usual WM_PAINT handler.
        unsafe {
            let _ = InvalidateRect(Some(HWND(win.hwnd.get() as *mut _)), None, false);
        }
    }
}
impl Motion {
    // GPUI's normal frame request wins on time. On some Windows desktops the
    // compositor tick can stall for several refresh periods. Keep a single
    // cancellable wakeup for a short transition in the focused window only.
    // No idle timer, no synchronous painting and no global timer change.
    fn schedule(&mut self, moving: bool, w: &mut Win, cx: &mut Cx) {
        self.wakeup = None;
        if !moving || self.reduced {
            return;
        }
        w.request_animation_frame();
        if !self.foreground(w) {
            return;
        }
        let timeout = cx.background_executor().timer(Duration::from_millis(15));
        self.wakeup = Some(cx.spawn_in(w, async move |weak, ctx| {
            timeout.await;
            let _ = weak.update_in(ctx, |view, w, _| {
                if view.motion.foreground(w) && !view.motion.reduced {
                    invalidate(w);
                }
            });
        }));
    }
    fn foreground(&self, w: &Win) -> bool {
        let active = w.is_window_active();
        #[cfg(debug_assertions)]
        let active = active || self.frames.is_some();
        active && w.is_visible()
    }

    pub(super) fn on_first_send(&mut self) {
        self.composer.snap(1.)
    }
    pub(super) fn disclosure(&mut self, path: &str, was_open: bool) {
        let state = self.disclosures.entry(path.to_owned()).or_default();
        if !state.0.moving() {
            state.0.snap(if was_open { 1. } else { 0. })
        }
    }
    pub(super) fn progress(&self, key: &str, open: bool) -> f32 {
        self.disclosures
            .get(key)
            .map(|item| item.1)
            .unwrap_or(if open { 1. } else { 0. })
    }
    pub(super) fn toggle_ui_disclosure(&mut self, key: &str, was_open: bool) {
        let entry = self
            .ui_disclosures
            .entry(key.to_owned())
            .or_insert_with(|| {
                let mut track = Track::default();
                let start = if was_open { 1. } else { 0. };
                track.snap(start);
                (track, start, was_open)
            });
        entry.2 = !was_open;
    }
    pub(super) fn ui_disclosure_progress(&self, key: &str, open: bool) -> f32 {
        self.ui_disclosures
            .get(key)
            .map(|item| item.1)
            .unwrap_or(if open { 1. } else { 0. })
    }
    pub(super) fn force_ui_disclosure_open(&mut self, key: &str) {
        let entry = self
            .ui_disclosures
            .entry(key.to_owned())
            .or_insert_with(|| {
                let mut track = Track::default();
                track.snap(1.);
                (track, 1., true)
            });
        entry.0.snap(1.);
        entry.1 = 1.;
        entry.2 = true;
    }
    pub(super) fn toggle_user_bubble(&mut self, key: &str, was_open: bool) {
        let next_gen = self
            .user_bubbles
            .get(key)
            .map_or(1, |(g, _, _)| g.saturating_add(1));
        self.user_bubbles
            .insert(key.to_owned(), (next_gen, Instant::now(), !was_open));
    }
    pub(super) fn user_bubble_anim(&self, key: &str) -> Option<(u64, bool)> {
        let &(seq, started, target_open) = self.user_bubbles.get(key)?;
        (started.elapsed() < Duration::from_millis(260)).then_some((seq, target_open))
    }
    pub(super) fn set_hover(&mut self, key: SharedString, inside: bool) {
        if inside {
            let entry = self.hovers.entry(key).or_insert_with(|| {
                let mut track = Track::default();
                track.snap(0.);
                (track, 0., false)
            });
            entry.2 = true;
        } else if let Some(entry) = self.hovers.get_mut(&key) {
            entry.2 = false;
        }
    }
    pub(super) fn hover_progress(&self, key: &str) -> f32 {
        self.hovers.get(key).map_or(0., |item| item.1)
    }

    pub(super) fn absorb_nested_wheel(
        &mut self,
        key: SharedString,
        handle: &ScrollHandle,
        jumped_y: f32,
        target_delta_y: f32,
        reduced: bool,
    ) -> bool {
        let same = self
            .nested_wheel
            .as_ref()
            .is_some_and(|(existing, _, _)| *existing == key);
        if !same {
            self.nested_wheel = Some((key, handle.clone(), SmoothScroll::default()));
        }
        if let Some((_, h, scroll)) = &mut self.nested_wheel {
            *h = handle.clone();
            let active = scroll.absorb_wheel(handle, jumped_y, target_delta_y, reduced);
            if !active {
                self.nested_wheel = None;
            }
            active
        } else {
            false
        }
    }
    pub(super) fn cancel_nested_wheel(&mut self) {
        self.nested_wheel = None;
    }
}
impl Desktop {
    /// Apply a clean opacity + subtle vertical glide directly to an expandable block
    /// without wrapping in a full-width container or clipping with a guessed height,
    /// preserving the child's exact width, centering, and natural layout height.
    pub(super) fn disclose(&self, content: Div, progress: f32) -> Div {
        let p = progress.clamp(0., 1.);
        if self.motion.reduced || p >= 0.999 {
            return content;
        }
        content.opacity(p).relative().top(px((p - 1.) * 4.))
    }
    pub(super) fn layout(&mut self, width: f32, w: &mut Win, cx: &mut Cx) -> Layout {
        let now = Instant::now();
        let reduced = self.prefs().reduce_motion;
        let (used, limit, _) = self.hud_context();
        let (effort_target, effort_dragging) = self.current_effort_ratio();
        let (live_effort_key, live_effort_ultra) = self.live_reasoning_effort();
        let live_effort_text = crate::model::effort_label(&live_effort_key);
        let (working_now, working_text, working_duration) = {
            let chat = self.session.chat();
            let active =
                chat.requests.is_empty() && self.reply_key().is_none() && chat.busy();
            if active {
                let seconds = chat.started.map(|x| x.elapsed().as_secs()).unwrap_or(0);
                let dur = if seconds >= 60 {
                    format!("{}{} {}{}", seconds / 60, tr("m"), seconds % 60, tr("с"))
                } else {
                    format!("{seconds}{}", tr("с"))
                };
                let label_text = if !self.session.client.writable(&self.session.active) {
                    tr("Working in another window")
                } else if chat.cancel_requested {
                    tr("Stopping")
                } else if chat.turn.is_none() {
                    tr("Starting")
                } else {
                    tr("Working on task")
                };
                (true, label_text.to_owned(), dur)
            } else {
                (false, String::new(), String::new())
            }
        };
        let live_banner = self
            .session
            .banner
            .as_deref()
            .or(self.session.chat().notice.as_deref())
            .map(str::to_owned);
        let live_offline = self.session.offline;
        let thumb_target = if self.reasoning_picker.thumb_expanded() {
            32. / 28.
        } else {
            1.
        };
        let profile_open = self.profile_picker.open()
            && self.modal.is_none()
            && !self.profile_picker.editing()
            && !self.hud.modal_open();
        self.finish_desktop_toast(now, cx);
        let toast_moving = self.toast_motion.moving(now) || self.notice_moving(now);
        let fx = &mut self.motion;
        let prefs = &self.session.prefs;
        let is_panel = self.panel.is_some();
        let side_width = prefs.sidebar.clamp(240., 520.).min((width - 36.).max(0.));
        let narrow = drawer_mode(width, side_width, is_panel);
        let show_side = !prefs.sidebar_hidden && !narrow;
        let zoomed = is_panel && (self.web_zoom || width < 700.);
        let snap = reduced || self.drag == Some(Drag::Sidebar);
        let panel_curve = if fx.panel_collapse_from.is_some() || self.right_drag.is_some() {
            motion::Curve::Snappy(180)
        } else {
            motion::PANEL
        };
        fx.reduced = reduced;
        if !narrow {
            fx.drawer_open = false
        }
        if let Some(panel) = self.panel {
            fx.retained_panel = Some(panel);
            fx.panel_collapse_from = None;
        }
        let side = fx
            .sidebar
            .set(now, show_side as u8 as f32, motion::SIDEBAR, snap);
        let panel = fx
            .panel
            .set(now, is_panel as u8 as f32, panel_curve, snap);
        fx.panel_progress = panel;
        let zoom = fx.zoom.set(now, zoomed as u8 as f32, motion::PANEL, snap);
        let drawer = fx
            .drawer
            .set(now, fx.drawer_open as u8 as f32, motion::SIDEBAR, snap);
        if !is_panel && panel == 0. && zoom == 0. {
            fx.retained_panel = None;
            fx.panel_collapse_from = None;
        }
        let docked = docked_sidebar(width, side_width);
        let left = side * docked * (1. - zoom);
        let max_right = (width - left - 355.).max(280.);
        let base_target = prefs.right.min(max_right).max(280.);
        let (right_target, panel_inner) = if let Some(rd) = self.right_drag
            && !rd.collapsed
        {
            let live = rd.raw_width.clamp(RIGHT_COLLAPSE_INSTANT, max_right);
            (live, live.max(280.))
        } else if let Some(from_w) = fx.panel_collapse_from
            && !is_panel
        {
            let clamped = from_w.clamp(1., max_right);
            (clamped, clamped.max(280.))
        } else {
            (base_target, base_target)
        };
        let right = right_target * panel * (1. - zoom) + width * zoom;
        fx.last_right = right;
        let panel_width = (panel_inner * (1. - zoom) + width * zoom).max(right);
        let middle = (width - left - right).max(0.);
        if fx.previous_menu != self.menu {
            let same_reasoning = matches!(
                (fx.previous_menu, self.menu),
                (Some(Menu::Reasoning), Some(Menu::ReasoningModels))
                    | (Some(Menu::ReasoningModels), Some(Menu::Reasoning))
            );
            if let Some(next) = self.menu {
                if !same_reasoning && fx.retained_menu != Some(next) {
                    fx.menu.snap(0.);
                    fx.reasoning_list
                        .snap((next == Menu::ReasoningModels) as u8 as f32);
                }
                fx.retained_menu = Some(next);
            }
            fx.previous_menu = self.menu
        }
        if fx.previous_dialog != self.modal {
            fx.dialog.snap(0.);
            fx.previous_dialog = self.modal
        }
        fx.menu_opacity = fx.menu.set(
            now,
            self.menu.is_some() as u8 as f32,
            motion::POPOVER,
            reduced,
        );
        if self.menu.is_none() && fx.menu_opacity <= 0.005 {
            fx.retained_menu = None;
        }
        fx.profile_menu_opacity = fx.profile_menu.set(
            now,
            profile_open as u8 as f32,
            motion::POPOVER,
            reduced,
        );
        fx.dialog_opacity = fx.dialog.set(
            now,
            self.modal.is_some() as u8 as f32,
            motion::DIALOG,
            reduced,
        );
        fx.composer_offset = fx.composer.set(now, 0., motion::COMPOSER, reduced);
        let percent = (used as f64 / limit as f64).clamp(0., 1.) as f32;
        fx.context_percent = fx
            .context
            .set(now, percent, motion::CONTEXT, reduced || used == 0);
        fx.effort_ratio = fx.effort.set(
            now,
            effort_target,
            motion::Curve::Snappy(180),
            reduced || effort_dragging,
        );
        if fx.effort_thumb_scale == 0. {
            fx.thumb_scale.snap(1.);
        }
        fx.effort_thumb_scale = fx
            .thumb_scale
            .set(now, thumb_target, motion::POPOVER, reduced);
        fx.effort_ultra_blend = fx.ultra_tint.set(
            now,
            live_effort_ultra as u8 as f32,
            motion::POPOVER,
            reduced,
        );
        if fx.effort_label_curr.is_empty() {
            fx.effort_label_curr = live_effort_text;
            fx.effort_label_curr_ultra = live_effort_ultra;
            fx.effort_label_track.snap(1.);
            fx.effort_label_t = 1.;
        } else if fx.effort_label_curr != live_effort_text {
            fx.effort_label_prev = Some(std::mem::replace(
                &mut fx.effort_label_curr,
                live_effort_text,
            ));
            fx.effort_label_prev_ultra = fx.effort_label_curr_ultra;
            fx.effort_label_curr_ultra = live_effort_ultra;
            fx.effort_label_track.snap(0.);
            fx.effort_label_t = 0.;
        }
        let list_target = matches!(
            self.menu.or(fx.retained_menu),
            Some(Menu::ReasoningModels)
        ) as u8 as f32;
        fx.reasoning_list_t = fx.reasoning_list.set(
            now,
            list_target,
            motion::Curve::Snappy(280),
            reduced,
        );
        fx.effort_label_t = fx
            .effort_label_track
            .set(now, 1., motion::Curve::Snappy(300), reduced);
        if fx.effort_label_t >= 0.999 {
            fx.effort_label_prev = None;
        }
        if working_now {
            if !fx.working_pill_was_visible {
                fx.working_pill_track.snap(0.);
                fx.working_pill_text = working_text;
                fx.working_pill_prev_text = None;
                fx.working_pill_label_track.snap(1.);
                fx.working_pill_label_t = 1.;
            } else if fx.working_pill_text != working_text {
                fx.working_pill_prev_text = Some(std::mem::replace(
                    &mut fx.working_pill_text,
                    working_text,
                ));
                fx.working_pill_label_track.snap(0.);
                fx.working_pill_label_t = 0.;
            }
            fx.working_pill_duration = working_duration;
        }
        fx.working_pill_was_visible = working_now;
        fx.working_pill_alpha = fx.working_pill_track.set(
            now,
            working_now as u8 as f32,
            if working_now {
                motion::Curve::EaseOut(170)
            } else {
                motion::Curve::EaseOut(150)
            },
            reduced,
        );
        fx.working_pill_label_t = fx.working_pill_label_track.set(
            now,
            1.,
            motion::Curve::EaseOut(160),
            reduced,
        );
        if fx.working_pill_label_t >= 0.999 {
            fx.working_pill_prev_text = None;
        }
        let banner_visible = live_banner.is_some();
        if let Some(issue) = live_banner {
            if fx.banner_retained.is_none() {
                fx.banner_track.snap(0.);
            }
            fx.banner_retained = Some(issue);
            fx.banner_retained_offline = live_offline;
        }
        fx.banner_alpha = fx.banner_track.set(
            now,
            banner_visible as u8 as f32,
            if banner_visible {
                motion::Curve::EaseOut(170)
            } else {
                motion::Curve::EaseOut(140)
            },
            reduced,
        );
        if !banner_visible && fx.banner_alpha <= 0.005 {
            fx.banner_retained = None;
        }
        let file_drag_active = if let Some(at) = self.file_drag_at {
            if at.elapsed() >= Duration::from_millis(450) {
                self.file_drag_at = None;
                false
            } else {
                true
            }
        } else {
            false
        };
        let hold_animating = self.reasoning_picker.tick_hold(now, reduced);
        let live_persistent = crate::desktop::reasoning_picker::is_persistent_effort(&live_effort_key);
        let persistent_target = if self.reasoning_picker.is_holding() {
            let p = self.reasoning_picker.hold_progress();
            fx.persistent_track.snap(p);
            p
        } else {
            fx.persistent_track.set(
                now,
                live_persistent as u8 as f32,
                motion::Curve::Snappy(280),
                reduced,
            )
        };
        fx.effort_persistent_blend = persistent_target.clamp(0., 1.);
        let note_visible = crate::desktop::reasoning_picker::is_ultra_effort(&live_effort_key)
            || (self.reasoning_picker.is_holding() && !self.reasoning_picker.hold_ready());
        fx.effort_note_t = fx
            .ultra_note_track
            .set(
                now,
                note_visible as u8 as f32,
                motion::Curve::Snappy(240),
                reduced,
            )
            .clamp(0., 1.);
        let ultra_sparkles_active = self.menu == Some(Menu::Reasoning)
            && (fx.effort_ultra_blend > 0.01
                || fx.effort_persistent_blend > 0.01
                || self.reasoning_picker.is_holding())
            && !reduced;
        if ultra_sparkles_active {
            let origin = *fx.effort_anim_origin.get_or_insert(now);
            fx.effort_anim_phase = now.saturating_duration_since(origin).as_secs_f32();
        } else {
            fx.effort_anim_origin = None;
        }
        self.meter.update(&self.session.usage, reduced);
        fx.disclosures.retain(|key, (track, value)| {
            *value = track.set(
                now,
                (!prefs.collapsed.contains(key)) as u8 as f32,
                motion::DISCLOSURE,
                reduced,
            );
            track.moving()
        });
        fx.ui_disclosures.retain(|_, (track, value, target)| {
            *value = track.set(now, *target as u8 as f32, motion::Curve::Snappy(150), reduced);
            track.moving()
        });
        fx.user_bubbles
            .retain(|_, (_, started, _)| !reduced && now.saturating_duration_since(*started) < Duration::from_millis(280));
        fx.hovers.retain(|_, (track, value, active)| {
            *value = track.set(now, *active as u8 as f32, motion::Curve::EaseOut(90), reduced);
            track.moving() || *active
        });
        let nested_moving = if let Some((_, handle, scroll)) = &mut fx.nested_wheel {
            let active = scroll.step(now, handle, reduced);
            if !active {
                fx.nested_wheel = None;
            }
            active
        } else {
            false
        };
        let absorbed = self.chat_scroll.take_preserved_growth();
        if absorbed > px(0.5) {
            fx.chat_wheel.shift(
                -f32::from(absorbed),
                f32::from(self.chat_scroll.max_offset().y),
            );
        }
        let chat_was_active = fx.chat_wheel.is_active();
        let chat_moving = fx.chat_wheel.step(now, &self.chat_scroll, reduced);
        let chat_finished = chat_was_active && !chat_moving;
        let wheel_moving = chat_moving
            | fx.side_wheel.step(now, &self.side_scroll, reduced)
            | nested_moving;
        let hovers_moving = fx.hovers.values().any(|(track, _, _)| track.moving());
        let moving = [
            &fx.sidebar,
            &fx.panel,
            &fx.zoom,
            &fx.drawer,
            &fx.menu,
            &fx.profile_menu,
            &fx.dialog,
            &fx.composer,
            &fx.context,
            &fx.effort,
            &fx.thumb_scale,
            &fx.ultra_tint,
            &fx.persistent_track,
            &fx.ultra_note_track,
            &fx.effort_label_track,
            &fx.reasoning_list,
            &fx.working_pill_track,
            &fx.working_pill_label_track,
            &fx.banner_track,
        ]
        .into_iter()
        .any(Track::moving)
            || ultra_sparkles_active
            || hold_animating
            || file_drag_active
            || !fx.disclosures.is_empty()
            || !fx.ui_disclosures.is_empty()
            || !fx.user_bubbles.is_empty()
            || hovers_moving
            || toast_moving
            || wheel_moving
            || self.meter.moving()
            || (middle > 0. && self.session.chat().messages.is_empty() && self.home.moving(now));
        fx.schedule(moving, w, cx);
        let layout_anim = fx.composer.moving()
            || fx.sidebar.moving()
            || fx.panel.moving()
            || fx.zoom.moving();
        #[cfg(debug_assertions)]
        if let Some(log) = &mut fx.frames {
            log.sample(now, left, right, fx.menu_opacity, fx.composer_offset);
        }
        if chat_finished {
            if self.at_end() {
                self.session.chat_mut().auto_scroll = true;
            } else if self.chat_scroll.offset().y >= px(-320.) {
                self.queue_earlier(cx);
            }
        }
        if layout_anim && self.session.chat().auto_scroll && !self.motion.chat_wheel.is_active() {
            let max_y = f32::from(self.chat_scroll.max_offset().y).max(0.);
            let cur_y = f32::from(self.chat_scroll.offset().y);
            if (cur_y + max_y).abs() >= SCROLL_EPS {
                self.chat_scroll.scroll_to_bottom();
            }
        }
        Layout {
            left,
            middle,
            right,
            sidebar_width: if narrow { side_width } else { docked },
            drawer,
            panel_width,
            divider: ((side * (1. - zoom) - 0.05) / 0.15).clamp(0., 1.),
        }
    }
    pub(super) fn shimmer_label(
        &self, id: &'static str, text: SharedString, size: f32, w: &Win,
    ) -> AnyElement {
        let c = self.colors();
        if self.motion.reduced {
            return div().text_color(rgb(c.muted)).child(text).into_any_element();
        }
        // Keep the entire word in a single shaping run so glyphs remain kerned
        // while the highlight moves across the label.
        let run = TextRun {
            len: text.len(),
            font: w.text_style().font(),
            color: rgb(c.muted).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let layout = w
            .text_system()
            .shape_line(text.clone(), px(size), &[run], None);
        let width = f32::from(layout.width).max(1.);
        let samples = text
            .char_indices()
            .map(|(start, ch)| {
                let end = start + ch.len_utf8();
                let center = (f32::from(layout.x_for_index(start))
                    + f32::from(layout.x_for_index(end)))
                    / (width * 2.);
                (start..end, center)
            })
            .collect::<Vec<_>>();
        div().with_animation(
            id,
            Animation::new(Duration::from_secs(2)).repeat_synced().with_max_fps(60.),
            move |node, t| {
                let highlights = samples.iter().map(|(range, center)| {
                    let strength = motion::shimmer(t, *center);
                    (
                        range.clone(),
                        HighlightStyle {
                            color: Some(lerp_rgb(c.muted, c.fg, strength).into()),
                            ..Default::default()
                        },
                    )
                });
                node.child(StyledText::new(text.clone()).with_highlights(highlights))
            },
        )
        .into_any_element()
    }

    pub(super) fn spinner(&self, id: usize, color: u32) -> AnyElement {
        let size = 14.;
        let paint = move |phase: f32| {
            canvas(
                |_, _, _| (),
                move |bounds, _, w, _| {
                    let center = bounds.center();
                    let s = f32::from(bounds.size.width).min(f32::from(bounds.size.height));
                    if s <= 0. {
                        return;
                    }
                    let radius = s * 0.36;
                    let line_width = (s * 0.115).max(1.25);
                    let opts = StrokeOptions {
                        line_width,
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        ..Default::default()
                    };
                    let pt = |angle: f32| {
                        center + point(px(angle.cos() * radius), px(angle.sin() * radius))
                    };
                    // Full faint track ring (48 segments for smooth anti-aliased circle).
                    let mut track = gpui::PathBuilder::stroke(px(line_width))
                        .with_style(gpui::PathStyle::Stroke(opts));
                    const RING_SEGS: usize = 48;
                    track.move_to(pt(0.));
                    for i in 1..=RING_SEGS {
                        let a = i as f32 * std::f32::consts::TAU / RING_SEGS as f32;
                        track.line_to(pt(a));
                    }
                    if let Ok(path) = track.build() {
                        w.paint_path(path, rgba((color << 8) | 0x42));
                    }
                    // Smooth bright vector arc rotated in screen space (no bitmap rotation aliasing).
                    let start = phase * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                    let span = std::f32::consts::TAU * 0.30;
                    const ARC_SEGS: usize = 24;
                    let mut arc = gpui::PathBuilder::stroke(px(line_width))
                        .with_style(gpui::PathStyle::Stroke(opts));
                    arc.move_to(pt(start));
                    for i in 1..=ARC_SEGS {
                        let a = start + span * (i as f32 / ARC_SEGS as f32);
                        arc.line_to(pt(a));
                    }
                    if let Ok(path) = arc.build() {
                        w.paint_path(path, rgba((color << 8) | 0xff));
                    }
                },
            )
            .size_full()
        };
        let box_view = div().size(px(size)).flex_shrink_0();
        if self.motion.reduced {
            return box_view.child(paint(0.)).into_any_element();
        }
        box_view
            .with_animation(
                ("vec-spinner", id),
                Animation::new(Duration::from_secs(1))
                    .repeat_synced()
                    .with_max_fps(60.),
                move |v, t| v.child(paint(t)),
            )
            .into_any_element()
    }
    pub(super) fn pulse(&self, color: u32) -> AnyElement {
        if self.chat().info.effort == "persistent" {
            working::symbol(color, self.motion.reduced)
        } else {
            self.spinner(99000, self.colors().subtle)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        RIGHT_COLLAPSE_FEEDBACK, RIGHT_COLLAPSE_INSTANT, RIGHT_REOPEN_THRESHOLD, RIGHT_RESTORE_MIN,
        RightDrag, RightDragAction, SCROLL_EPS, SmoothScroll, docked_sidebar, drawer_mode,
        fade_rgba, lerp_rgb,
    };
    use crate::desktop::Panel;
    use gpui::rgba;

    #[test]
    fn right_panel_drag_collapses_reopens_without_release_and_preserves_width() {
        let mut rd = RightDrag {
            raw_width: 649.,
            saved_width: 649.,
            panel: Panel::Summary,
            collapsed: false,
        };
        // Normal resize updates saved width
        assert_eq!(rd.update(480.), (false, false));
        assert_eq!(rd.saved_width, 480.);
        // Dragging below 180px keeps saved width intact
        assert_eq!(rd.update(RIGHT_COLLAPSE_FEEDBACK - 20.), (false, false));
        assert_eq!(rd.saved_width, 480.);
        assert!(!rd.collapsed);
        // Dragging to <= 120px collapses mid-drag without dropping saved width
        assert_eq!(rd.update(RIGHT_COLLAPSE_INSTANT), (true, false));
        assert!(rd.collapsed);
        assert_eq!(rd.saved_width, 480.);
        // Slight jitter below reopen threshold keeps it collapsed (hysteresis)
        assert_eq!(rd.update(RIGHT_REOPEN_THRESHOLD - 10.), (false, false));
        assert!(rd.collapsed);
        // Dragging back left past reopen threshold without releasing reopens cleanly
        assert_eq!(rd.update(RIGHT_REOPEN_THRESHOLD + 20.), (false, true));
        assert!(!rd.collapsed);
        // Releasing below 180px collapses and restores last normal width >= 320px
        assert_eq!(rd.finish(), RightDragAction::Collapse { saved_width: 480. });
        // Releasing between 180px and 320px keeps panel open at >= 320px
        let mut rd2 = RightDrag {
            raw_width: 240.,
            saved_width: 280.,
            panel: Panel::Summary,
            collapsed: false,
        };
        assert_eq!(rd2.update(240.), (false, false));
        assert_eq!(
            rd2.finish(),
            RightDragAction::Resize {
                live_width: RIGHT_RESTORE_MIN,
                saved_width: RIGHT_RESTORE_MIN,
            }
        );
    }

    #[test]
    fn smooth_scroll_clamps_and_respects_threshold() {
        // Out-of-bounds current/target clamp strictly into [0.0, max_y]
        let (next, active) = SmoothScroll::advance_pos(-40., -10., 500., 1. / 60., false);
        assert_eq!(next, 0.);
        assert!(!active);
        let (next, active) = SmoothScroll::advance_pos(540., 600., 500., 1. / 60., false);
        assert_eq!(next, 500.);
        assert!(!active);
        // Sub-0.25px remaining stops cleanly without animating
        let (next, active) = SmoothScroll::advance_pos(100., 100.2, 500., 1. / 60., false);
        assert!((next - 100.2).abs() < 1e-4);
        assert!(!active);
        // Mid-range glide advances >= 0.25px and stays active
        let (next, active) = SmoothScroll::advance_pos(100., 220., 500., 1. / 60., false);
        assert!(next - 100. >= SCROLL_EPS && next < 220.);
        assert!(active);
        // Shift clamps target strictly inside [0.0, max_y]
        let mut s = SmoothScroll {
            target_pos: Some(120.),
            last_step: None,
        };
        s.shift(500., 300.);
        assert_eq!(s.target_y(), Some(0.));
        s.shift(-900., 300.);
        assert_eq!(s.target_y(), Some(-300.));
    }

    #[test]
    fn toast_transition_reverses_without_jumping_and_finishes() {
        use super::ToastMotion;
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let mut toast = ToastMotion { shown: Some(now), ..Default::default() };
        assert_eq!(toast.progress(now, false), 0.);
        let mid = now + Duration::from_millis(100);
        let before = toast.progress(mid, false);
        assert!(before > 0. && before < 1.);
        toast.close(mid, false);
        assert_eq!(toast.progress(mid, false), before);
        assert!(toast.moving(mid));
        assert_eq!(toast.progress(mid + ToastMotion::DURATION, false), 0.);
        assert!(!toast.moving(mid + ToastMotion::DURATION));
        assert_eq!(toast.progress(mid, true), 0.);
    }

    #[test]
    fn color_blend_and_alpha_scale_match_endpoints() {
        let mid = lerp_rgb(0x000000, 0xffffff, 0.5);
        assert!((mid.r - 0.5).abs() < 0.01);
        assert!((mid.g - 0.5).abs() < 0.01);
        assert!((mid.b - 0.5).abs() < 0.01);
        let faded = fade_rgba(rgba(0xbf333cff), 0.25);
        assert!((faded.a - 0.25).abs() < 0.01);
    }

    #[test]
    fn docked_sidebar_never_pushes_icons_past_left_edge() {
        for width in 520..1536 {
            let w = width as f32;
            for chosen in [240., 405., 520.] {
                let span = docked_sidebar(w, chosen);
                if drawer_mode(w, chosen, false) {
                    continue;
                }
                assert!(span >= 240. && span <= chosen && w - span >= 355.);
                if !drawer_mode(w, chosen, true) {
                    assert!(w - span >= 650.)
                }
            }
        }
        assert_eq!(docked_sidebar(744., 405.), 389.);
        assert_eq!(docked_sidebar(1424., 405.), 405.)
    }
}
