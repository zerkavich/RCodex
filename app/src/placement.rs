//! Keep a normal (unmaximized) rectangle in display-relative logical pixels.
//! Win32 WINDOWPLACEMENT works in workspace coordinates, including when a
//! taskbar is on the left or top. Restore against the current work area size.
use gpui::{
    App, Bounds, DisplayId, Pixels, PlatformDisplay, Window, WindowBounds, point, px, size,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Placement {
    display: String,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    maximized: bool,
}

fn workspace(display: &dyn PlatformDisplay) -> Bounds<Pixels> {
    Bounds::new(display.bounds().origin, display.visible_bounds().size)
}
impl Placement {
    pub fn capture(window: &Window, cx: &App) -> Option<Self> {
        #[cfg(windows)]
        let win_maximized = {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            #[link(name = "user32")]
            unsafe extern "system" {
                fn IsZoomed(hwnd: isize) -> i32;
                fn IsWindowVisible(hwnd: isize) -> i32;
                fn IsIconic(hwnd: isize) -> i32;
            }
            if let Ok(handle) = HasWindowHandle::window_handle(window)
                && let RawWindowHandle::Win32(win32) = handle.as_raw()
            {
                let hwnd = win32.hwnd.get();
                // SAFETY: `hwnd` is a valid top-level HWND owned by `window`.
                unsafe {
                    if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                        return None;
                    }
                    Some(IsZoomed(hwnd) != 0)
                }
            } else {
                None
            }
        };
        #[cfg(not(windows))]
        let win_maximized: Option<bool> = None;
        let display = window.display(cx)?;
        let state = window.window_bounds();
        let rect = state.get_bounds();
        let area = workspace(&*display);
        let saved = Self {
            display: display.uuid().ok()?.to_string(),
            x: (rect.origin.x - area.origin.x).into(),
            y: (rect.origin.y - area.origin.y).into(),
            width: rect.size.width.into(),
            height: rect.size.height.into(),
            maximized: win_maximized.unwrap_or_else(|| matches!(state, WindowBounds::Maximized(_))),
        };
        saved.fit(area, true)?;
        Some(saved)
    }
    fn fit(&self, area: Bounds<Pixels>, same: bool) -> Option<WindowBounds> {
        let aw = f32::from(area.size.width);
        let ah = f32::from(area.size.height);
        if ![aw, ah, self.width, self.height, self.x, self.y]
            .iter()
            .all(|n| n.is_finite())
            || self.width < 1.
            || self.height < 1.
            || aw < 520.
            || ah < 420.
        {
            return None;
        }
        let width = self.width.clamp(520., aw);
        let height = self.height.clamp(420., ah);
        let rx = aw - width;
        let ry = ah - height;
        // A stale rectangle can refer to the right of every visible screen
        // even if the monitor UUID still matches. Center that one instead of
        // leaving it pinned to the far edge. Preserve ordinary snap layouts.
        let outside = self.x >= aw || self.y >= ah || self.x + width <= 0. || self.y + height <= 0.;
        let (x, y) = if same && !outside {
            (self.x.clamp(0., rx), self.y.clamp(0., ry))
        } else {
            (rx / 2., ry / 2.)
        };
        let rect = Bounds::new(
            area.origin + point(px(x), px(y)),
            size(px(width), px(height)),
        );
        Some(if self.maximized {
            WindowBounds::Maximized(rect)
        } else {
            WindowBounds::Windowed(rect)
        })
    }
    pub fn restore(&self, cx: &App) -> Option<(WindowBounds, Option<DisplayId>)> {
        let saved = cx
            .displays()
            .into_iter()
            .find(|d| d.uuid().is_ok_and(|u| u.to_string() == self.display));
        let same = saved.is_some();
        let display = saved.or_else(|| cx.primary_display())?;
        Some((self.fit(workspace(&*display), same)?, Some(display.id())))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Placement {
        Placement {
            display: String::new(),
            x: 90.,
            y: 45.,
            width: 1120.,
            height: 680.,
            maximized: false,
        }
    }
    fn area(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }
    #[test]
    fn stale_positions_recenter_on_the_same_display() {
        let work = area(0., 0., 1536., 824.);
        let mut v = sample();
        for (x, y) in [(1562., 0.), (-25600., -25600.), (-1120., 50.), (60., 824.)] {
            v.x = x;
            v.y = y;
            assert_eq!(
                v.fit(work, true),
                Some(WindowBounds::Windowed(area(208., 72., 1120., 680.)))
            );
        }
    }
    #[test]
    fn partially_visible_snap_stays_at_its_chosen_edge() {
        let work = area(-1536., 0., 1536., 824.);
        let mut v = sample();
        v.x = 440.;
        v.y = 120.;
        assert_eq!(
            v.fit(work, true),
            Some(WindowBounds::Windowed(area(-1120., 120., 1120., 680.)))
        );
    }
    #[test]
    fn negative_display_origins_restore_relative_to_the_monitor() {
        let value = sample();
        assert_eq!(
            value.fit(area(-1280., -720., 1280., 768.), true),
            Some(WindowBounds::Windowed(area(-1190., -675., 1120., 680.)))
        );
    }
    #[test]
    fn unplugged_monitor_recenters_within_work_area_and_preserves_restore_size() {
        let mut value = sample();
        value.maximized = true;
        assert_eq!(
            value.fit(area(0., 0., 1920., 1040.), false),
            Some(WindowBounds::Maximized(area(400., 180., 1120., 680.)))
        );
        assert_eq!(
            value.fit(area(0., 0., 920., 640.), false),
            Some(WindowBounds::Maximized(area(0., 0., 920., 640.)))
        );
    }
    #[test]
    fn scaled_or_malformed_placement_cannot_strand_the_title_bar() {
        let mut value = sample();
        value.x = 12345.;
        value.y = -100.;
        value.height = 1.;
        let work = area(0., 0., 1280., 720.);
        assert_eq!(
            value.fit(work, true),
            Some(WindowBounds::Windowed(area(80., 150., 1120., 420.)))
        );
        value.height = f32::NAN;
        assert_eq!(value.fit(work, true), None);
        assert_eq!(sample().fit(area(0., 0., 360., 220.), false), None);
    }
}
