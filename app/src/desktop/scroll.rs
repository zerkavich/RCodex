//! Thin Windows-style tracks. The displayed track can be taller than the
//! text viewport when a composer is fixed at the bottom of a conversation.
use super::*;
use std::{cell::Cell, rc::Rc, time::Instant};

const GUTTER: f32 = 10.;
const THUMB: f32 = 5.6;
#[derive(Clone, Copy, Debug)]
struct Track {
    length: f32,
    button: f32,
    thumb: f32,
    travel: f32,
    maximum: f32,
    viewport: f32,
}
impl Track {
    fn new(length: f32, viewport: f32, maximum: f32) -> Option<Self> {
        if maximum <= 0.5 || viewport < 1. || length < 34. {
            return None;
        }
        let button = GUTTER + 1.;
        let rail = length - button * 2.;
        let thumb = (rail * viewport / (viewport + maximum))
            .max(21.)
            .min(rail * 0.86);
        Some(Self {
            length,
            button,
            thumb,
            travel: rail - thumb,
            maximum,
            viewport,
        })
    }
    fn start(self, offset: f32) -> f32 {
        self.button + self.travel * (offset / self.maximum).clamp(0., 1.)
    }
    fn offset(self, position: f32) -> f32 {
        ((position - self.button) / self.travel).clamp(0., 1.) * self.maximum
    }
    fn press(self, position: f32, offset: f32) -> Press {
        if position < self.button {
            return Press::Step(-32.);
        }
        if position > self.length - self.button {
            return Press::Step(32.);
        }
        let start = self.start(offset);
        if position < start {
            Press::Step(-self.viewport * 0.89)
        } else if position > start + self.thumb {
            Press::Step(self.viewport * 0.89)
        } else {
            Press::Thumb(position - start)
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Press {
    Thumb(f32),
    Step(f32),
}
#[derive(Default, Clone, Copy)]
struct State {
    pressed: Option<Press>,
    next: Option<Instant>,
    hover: bool,
    position: f32,
}
#[derive(Clone)]
struct Scroll {
    handle: ScrollHandle,
    vertical: bool,
    chat: Option<WeakEntity<Desktop>>,
    view: EntityId,
}
impl Scroll {
    fn read(&self) -> f32 {
        let p = self.handle.offset();
        -f32::from(if self.vertical { p.y } else { p.x })
    }
    fn set(&self, t: Track, offset: f32, cx: &mut App) {
        let current = self.read();
        let value = offset.clamp(0., t.maximum);
        if (value - current).abs() < 0.25 {
            return;
        }
        let mut p = self.handle.offset();
        if self.vertical {
            p.y = px(-value)
        } else {
            p.x = px(-value)
        }
        let upward = p.y > self.handle.offset().y;
        self.handle.set_offset(p);
        if let Some(weak) = &self.chat {
            let _ = weak.update(cx, |t0, cx| {
                t0.motion.chat_wheel.cancel();
                t0.width_anchor = None;
                t0.session.chat_mut().auto_scroll = !upward && value + 1. >= t.maximum;
                if upward {
                    t0.queue_earlier(cx);
                }
            });
        }
        cx.notify(self.view)
    }
}
fn triangle(w: &mut Win, center: Point<Pixels>, vertical: bool, high: bool, color: Rgba) {
    let sign = if high { 1. } else { -1. };
    let p = |a: f32, b: f32| {
        if vertical {
            center + point(px(a), px(sign * b))
        } else {
            center + point(px(sign * b), px(a))
        }
    };
    let mut path = gpui::PathBuilder::fill();
    path.move_to(p(-3.2, -1.45));
    for point in [
        p(-2.85, -2.05),
        p(2.85, -2.05),
        p(3.2, -1.45),
        p(3.05, -0.8),
        p(0.8, 1.98),
        p(0., 2.3),
        p(-0.8, 1.98),
        p(-3.05, -0.8),
    ] {
        path.line_to(point)
    }
    path.close();
    if let Ok(path) = path.build() {
        w.paint_path(path, color)
    }
}
pub(super) fn rail(
    id: impl Into<ElementId>,
    handle: &ScrollHandle,
    vertical: bool,
    light: bool,
    chat: Option<WeakEntity<Desktop>>,
) -> impl IntoElement {
    let id = id.into();
    let handle = handle.clone();
    canvas(
        move |bounds, w, cx| {
            let limit = handle.max_offset();
            let viewport = handle.bounds().size;
            let (length, view, maximum, cross) = if vertical {
                (bounds.size.height, viewport.height, limit.y, limit.x)
            } else {
                (bounds.size.width, viewport.width, limit.x, limit.y)
            };
            let length = f32::from(length) - if cross > px(0.5) { GUTTER } else { 0. };
            let track = Track::new(length, view.into(), maximum.into())?;
            let mut area = bounds;
            if vertical {
                area.size.height = px(length)
            } else {
                area.size.width = px(length)
            }
            let hit = w.insert_hitbox(area, HitboxBehavior::Normal);
            let state = w
                .use_keyed_state(id, cx, |_, _| Rc::new(Cell::new(State::default())))
                .read(cx)
                .clone();
            let scroll = Scroll {
                handle,
                vertical,
                chat,
                view: w.current_view(),
            };
            Some((hit, scroll, state, track))
        },
        move |bounds, setup, w, cx| {
            let Some((hit, scroll, cell, track)) = setup else {
                return;
            };
            let state = cell.get();
            let hover = hit.is_hovered(w);
            let coordinate = move |p: Point<Pixels>| {
                f32::from(if vertical {
                    p.y - bounds.origin.y
                } else {
                    p.x - bounds.origin.x
                })
            };
            let place = move |depth: f32, extent: f32| {
                let inset = (GUTTER - THUMB) * 0.5;
                if vertical {
                    Bounds::new(
                        bounds.origin + point(px(inset), px(depth)),
                        size(px(THUMB), px(extent)),
                    )
                } else {
                    Bounds::new(
                        bounds.origin + point(px(depth), px(inset)),
                        size(px(extent), px(THUMB)),
                    )
                }
            };
            let active = state.pressed.is_some();
            let color = rgba(if light {
                if active {
                    0x00000067
                } else if hover {
                    0x00000043
                } else {
                    0x00000023
                }
            } else if active {
                0xffffff6b
            } else if hover {
                0xffffff4d
            } else {
                0xffffff32
            });
            let start = track.start(scroll.read());
            w.paint_quad(fill(place(start, track.thumb), color).corner_radii(px(THUMB / 2.)));
            for high in [false, true] {
                let depth = if high { track.length - 5. } else { 5. };
                let color = if high && scroll.read() >= track.maximum - 0.5
                    || !high && scroll.read() <= 0.5
                {
                    rgba(if light { 0x00000009 } else { 0xffffff07 })
                } else {
                    color
                };
                triangle(w, place(depth, 0.).center(), vertical, high, color)
            }
            if let Some(Press::Step(delta)) = state.pressed
                && let Some(next) = state.next
            {
                w.request_animation_frame();
                let now = Instant::now();
                if now >= next {
                    cell.set(State {
                        next: Some(now + Duration::from_millis(62)),
                        ..state
                    });
                    if hover && track.press(state.position, scroll.read()) == Press::Step(delta) {
                        let move_scroll = scroll.clone();
                        w.on_next_frame(move |_, cx| {
                            move_scroll.set(track, move_scroll.read() + delta, cx)
                        });
                    }
                }
            }
            let press = cell.clone();
            let control = scroll.clone();
            let down = hit.clone();
            w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                if !phase.bubble() || e.button != MouseButton::Left || !down.is_hovered(w) {
                    return;
                }
                let position = coordinate(e.position);
                let offset = control.read();
                let pressed = track.press(position, offset);
                press.set(State {
                    pressed: Some(pressed),
                    next: Some(Instant::now() + Duration::from_millis(380)),
                    hover: true,
                    position,
                });
                if let Press::Step(delta) = pressed {
                    control.set(track, offset + delta, cx)
                } else {
                    cx.notify(control.view)
                }
                cx.stop_propagation();
                w.prevent_default()
            });
            let drag = cell.clone();
            let control = scroll.clone();
            w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                if !phase.capture() {
                    return;
                }
                let mut value = drag.get();
                let hover = hit.is_hovered(w);
                if value.hover != hover {
                    value.hover = hover;
                    cx.notify(control.view)
                }
                value.position = coordinate(e.position);
                if let Some(which) = value.pressed {
                    if e.pressed_button == Some(MouseButton::Left) {
                        if let Press::Thumb(grab) = which {
                            control.set(track, track.offset(value.position - grab), cx)
                        }
                        cx.stop_propagation()
                    } else {
                        value.pressed = None;
                        value.next = None;
                        cx.notify(control.view)
                    }
                }
                drag.set(value);
            });
            w.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                if !phase.capture() || e.button != MouseButton::Left {
                    return;
                }
                let state = cell.get();
                let Some(pressed) = state.pressed else { return };
                cell.set(State {
                    pressed: None,
                    next: None,
                    ..state
                });
                if let Press::Thumb(grab) = pressed {
                    scroll.set(track, track.offset(coordinate(e.position) - grab), cx)
                } else {
                    cx.notify(scroll.view)
                }
                cx.stop_propagation();
                w.prevent_default()
            });
            let _ = cx;
        },
    )
    .absolute()
    .when(vertical, |s| s.right_0().top_0().bottom_0().w(px(GUTTER)))
    .when(!vertical, |s| s.bottom_0().left_0().right_0().h(px(GUTTER)))
}

#[cfg(debug_assertions)]
pub(super) fn thumb_test(handle: &ScrollHandle, bottom: f32) -> f32 {
    let b = handle.bounds();
    let top = f32::from(b.top());
    let Some(track) = Track::new(
        bottom - top,
        b.size.height.into(),
        handle.max_offset().y.into(),
    ) else {
        return top;
    };
    top + track.start(-f32::from(handle.offset().y)) + track.thumb / 2.
}
#[cfg(test)]
mod tests {
    use super::{Press, Track};
    #[test]
    fn thumb_and_display_viewport_are_independent() {
        let t = Track::new(830., 460., 7129.).unwrap();
        for offset in [0., 81., 3700., 7129.] {
            let start = t.start(offset);
            assert!((t.offset(start) - offset).abs() < 0.002);
            assert_eq!(t.press(start + 2., offset), Press::Thumb(2.));
        }
        assert_eq!(t.press(2., 47.), Press::Step(-32.));
        assert_eq!(t.press(825., 47.), Press::Step(32.));
        assert!(t.offset(900.) == t.maximum && t.offset(-100.) == 0.);
        assert!(Track::new(100., 80., 0.).is_none() && Track::new(20., 20., 1.).is_none())
    }
}
