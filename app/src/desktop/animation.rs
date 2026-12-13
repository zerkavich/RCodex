use super::*;
use crate::motion::{self, Track};
use std::{collections::HashMap, time::Instant};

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
    pub(super) context_percent: f32,
    previous_menu: Option<Menu>,
    previous_dialog: Option<Modal>,
    pub(super) retained_panel: Option<Panel>,
    pub(super) menu_opacity: f32,
    pub(super) dialog_opacity: f32,
    pub(super) composer_offset: f32,
    pub(super) reduced: bool,
    pub(super) drawer_open: bool,
    pub(super) disclosures: HashMap<String, (Track, f32)>,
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
}
impl Desktop {
    pub(super) fn layout(&mut self, width: f32, w: &mut Win, cx: &mut Cx) -> Layout {
        let now = Instant::now();
        let reduced = cx.reduce_motion() || self.prefs().reduce_motion;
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
        let (used, limit) = self.session.chat().usage;
        let percent = if limit == 0 {
            0.
        } else {
            (used as f64 / limit as f64).clamp(0., 1.) as f32
        };
        fx.context_percent = fx
            .context
            .set(now, percent, motion::CONTEXT, reduced || limit == 0);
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
        let moving = [
            &fx.sidebar,
            &fx.panel,
            &fx.zoom,
            &fx.drawer,
            &fx.menu,
            &fx.dialog,
            &fx.composer,
            &fx.context,
        ]
        .into_iter()
        .any(Track::moving)
            || !fx.disclosures.is_empty()
            || self.meter.moving()
            || (middle > 0. && self.session.chat().messages.is_empty() && self.home.moving(now));
        fx.schedule(moving, w, cx);
        if (fx.composer.moving() || fx.sidebar.moving() || fx.panel.moving() || fx.zoom.moving())
            && self.session.chat().auto_scroll
        {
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
                    .with_max_fps(30.),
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
    use super::{docked_sidebar, drawer_mode};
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
