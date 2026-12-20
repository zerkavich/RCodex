use super::*;
use crate::motion::{self, Track};
use std::{collections::HashMap, time::Instant};

#[derive(Default)]
pub(super) struct SmoothScroll {
    target_y: Option<f32>,
    last_step: Option<Instant>,
}

impl SmoothScroll {
    /// Convert GPUI's instant `ScrollDelta::Lines` jump into a smooth 60fps glide.
    /// Reverts the immediate `jumped_y` step applied by GPUI's bubble handler and eases
    /// smoothly toward the accumulated target offset.
    pub(super) fn absorb_wheel(
        &mut self,
        handle: &ScrollHandle,
        jumped_y: f32,
        target_delta_y: f32,
        reduced: bool,
    ) {
        let max_y = f32::from(handle.max_offset().y).max(0.);
        if reduced || max_y <= 0.5 {
            self.cancel();
            return;
        }
        let after_jump = f32::from(handle.offset().y);
        let before_jump = (after_jump - jumped_y).clamp(-max_y, 0.);
        let base = self.target_y.unwrap_or(before_jump);
        let next = (base + target_delta_y).clamp(-max_y, 0.);
        handle.set_offset(point(handle.offset().x, px(before_jump)));
        self.target_y = Some(next);
        self.last_step.get_or_insert_with(Instant::now);
    }

    pub(super) fn cancel(&mut self) {
        self.target_y = None;
        self.last_step = None;
    }

    pub(super) fn shift(&mut self, delta_y: f32) {
        if let Some(target) = &mut self.target_y {
            *target += delta_y;
        }
    }

    pub(super) fn target_y(&self) -> Option<f32> {
        self.target_y
    }

    pub(super) fn step(&mut self, now: Instant, handle: &ScrollHandle, reduced: bool) -> bool {
        let Some(raw_target) = self.target_y else {
            return false;
        };
        let max_y = f32::from(handle.max_offset().y).max(0.);
        let target = raw_target.clamp(-max_y, 0.);
        self.target_y = Some(target);
        let cur = f32::from(handle.offset().y);
        if reduced || (target - cur).abs() < 0.45 {
            handle.set_offset(point(handle.offset().x, px(target)));
            self.cancel();
            return false;
        }
        let dt = self
            .last_step
            .map_or(1. / 60., |prev| now.saturating_duration_since(prev).as_secs_f32())
            .clamp(1. / 240., 0.05);
        self.last_step = Some(now);
        let alpha = 1. - (-18. * dt).exp();
        let next = cur + (target - cur) * alpha;
        handle.set_offset(point(handle.offset().x, px(next)));
        true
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
    dialog: Track,
    composer: Track,
    context: Track,
    effort: Track,
    pub(super) context_percent: f32,
    pub(super) effort_ratio: f32,
    previous_menu: Option<Menu>,
    previous_dialog: Option<Modal>,
    pub(super) retained_panel: Option<Panel>,
    pub(super) menu_opacity: f32,
    pub(super) dialog_opacity: f32,
    pub(super) composer_offset: f32,
    pub(super) reduced: bool,
    pub(super) drawer_open: bool,
    pub(super) disclosures: HashMap<String, (Track, f32)>,
    pub(super) ui_disclosures: HashMap<String, (Track, f32, bool)>,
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
    ) {
        let same = self
            .nested_wheel
            .as_ref()
            .is_some_and(|(existing, _, _)| *existing == key);
        if !same {
            self.nested_wheel = Some((key, handle.clone(), SmoothScroll::default()));
        }
        if let Some((_, h, scroll)) = &mut self.nested_wheel {
            *h = handle.clone();
            scroll.absorb_wheel(handle, jumped_y, target_delta_y, reduced);
        }
    }
    pub(super) fn cancel_nested_wheel(&mut self) {
        self.nested_wheel = None;
    }
}
impl Desktop {
    /// Wrap an expandable block so both expanding (`0 -> 1`) and collapsing (`1 -> 0`)
    /// glide smoothly with opacity, subtle vertical shift, and clipped height.
    pub(super) fn disclose(&self, content: Div, progress: f32, max_h_hint: f32) -> Div {
        let p = progress.clamp(0., 1.);
        if self.motion.reduced || p >= 0.999 {
            return content;
        }
        div()
            .w_full()
            .flex_shrink_0()
            .overflow_hidden()
            .max_h(px((max_h_hint * p).max(0.)))
            .opacity(p)
            .child(content.relative().top(px((p - 1.) * 6.)))
    }
    pub(super) fn layout(&mut self, width: f32, w: &mut Win, cx: &mut Cx) -> Layout {
        let now = Instant::now();
        let reduced = cx.reduce_motion() || self.prefs().reduce_motion;
        let (used, limit, _) = self.hud_context();
        let (effort_target, effort_dragging) = self.current_effort_ratio();
        let fx = &mut self.motion;
        let prefs = &self.session.prefs;
        let is_panel = self.panel.is_some();
        let side_width = prefs.sidebar.clamp(240., 520.).min((width - 36.).max(0.));
        let narrow = drawer_mode(width, side_width, is_panel);
        let show_side = !prefs.sidebar_hidden && !narrow;
        let zoomed = is_panel && (self.web_zoom || width < 700.);
        let snap = reduced || self.drag.is_some();
        fx.reduced = reduced;
        if !narrow {
            fx.drawer_open = false
        }
        if let Some(panel) = self.panel {
            fx.retained_panel = Some(panel)
        }
        let side = fx
            .sidebar
            .set(now, show_side as u8 as f32, motion::SIDEBAR, snap);
        let panel = fx
            .panel
            .set(now, is_panel as u8 as f32, motion::PANEL, snap);
        let zoom = fx.zoom.set(now, zoomed as u8 as f32, motion::PANEL, snap);
        let drawer = fx
            .drawer
            .set(now, fx.drawer_open as u8 as f32, motion::SIDEBAR, snap);
        if !is_panel && panel == 0. && zoom == 0. {
            fx.retained_panel = None
        }
        let docked = docked_sidebar(width, side_width);
        let left = side * docked * (1. - zoom);
        let target = prefs.right.min((width - left - 355.).max(280.)).max(280.);
        let right = target * panel * (1. - zoom) + width * zoom;
        let panel_width = (target * (1. - zoom) + width * zoom).max(right);
        let middle = (width - left - right).max(0.);
        if fx.previous_menu != self.menu {
            fx.menu.snap(0.);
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
            *value = track.set(now, *target as u8 as f32, motion::Curve::Snappy(140), reduced);
            track.moving()
        });
        fx.hovers.retain(|_, (track, value, active)| {
            *value = track.set(now, *active as u8 as f32, motion::Curve::EaseOut(75), reduced);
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
        let wheel_moving = fx.chat_wheel.step(now, &self.chat_scroll, reduced)
            | fx.side_wheel.step(now, &self.side_scroll, reduced)
            | nested_moving;
        let hovers_moving = fx.hovers.values().any(|(track, _, _)| track.moving());
        let moving = [
            &fx.sidebar,
            &fx.panel,
            &fx.zoom,
            &fx.drawer,
            &fx.menu,
            &fx.dialog,
            &fx.composer,
            &fx.context,
            &fx.effort,
        ]
        .into_iter()
        .any(Track::moving)
            || !fx.disclosures.is_empty()
            || !fx.ui_disclosures.is_empty()
            || hovers_moving
            || wheel_moving
            || self.meter.moving()
            || (middle > 0. && self.session.chat().messages.is_empty() && self.home.moving(now));
        fx.schedule(moving, w, cx);
        if (fx.composer.moving() || fx.sidebar.moving() || fx.panel.moving() || fx.zoom.moving())
            && self.session.chat().auto_scroll
        {
            fx.chat_wheel.cancel();
            self.chat_scroll.scroll_to_bottom()
        }
        #[cfg(debug_assertions)]
        if let Some(log) = &mut fx.frames {
            log.sample(now, left, right, fx.menu_opacity, fx.composer_offset);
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
    pub(super) fn spinner(&self, _id: usize, color: u32) -> AnyElement {
        let glyph = icon("loader-circle", 13., color);
        if self.motion.reduced {
            return glyph.into_any_element();
        }
        glyph
            .with_timed_transformation(
                TimedTransformation::rotation(Duration::from_secs(1), Transformation::default())
                    .with_max_fps(60.),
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
    use super::{docked_sidebar, drawer_mode, fade_rgba, lerp_rgb};
    use gpui::rgba;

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
