use super::*;
use crate::{home_motion, motion::spring};
use std::time::Instant;

#[derive(Default, Clone, Copy)]
pub(super) struct Mark {
    hovered: bool,
    animation: Option<(Instant, usize)>,
    click: Option<Spin>,
}

#[derive(Clone, Copy)]
struct Spin {
    at: Instant,
    from: f32,
    to: f32,
    scale: f32,
}

impl Spin {
    fn at(self, now: Instant) -> (f32, f32, bool) {
        let elapsed = now.saturating_duration_since(self.at).as_secs_f64() / 0.55;
        if elapsed >= 2. {
            return (0., 1., false);
        }
        let step = spring(elapsed, 0.15) as f32;
        let turns = self.from + step * (self.to - self.from);
        let scale =
            self.scale + (1.18 - self.scale) * step - 0.18 * spring(elapsed - 1., 0.15) as f32;
        (turns, scale, true)
    }
}
impl Mark {
    fn elapsed(&self, now: Instant) -> Option<(usize, f32)> {
        let (at, variant) = self.animation?;
        let t = now.saturating_duration_since(at).as_secs_f32();
        let duration = home_motion::get(variant).map_or(6., |c| c.seconds());
        (t < duration).then_some((variant, t))
    }
    pub(super) fn moving(&self, now: Instant) -> bool {
        self.click.is_some_and(|s| s.at(now).2) || self.elapsed(now).is_some()
    }
    pub(super) fn hover(&mut self, enter: bool, reduced: bool) {
        self.hovered = enter;
        let now = Instant::now();
        if enter && !reduced && self.elapsed(now).is_none() {
            self.animation = Some((now, (uuid::Uuid::new_v4().as_u128() & 1) as usize))
        }
    }
    pub(super) fn spin(&mut self, reduced: bool) {
        if reduced {
            return;
        }
        let now = Instant::now();
        let (from, scale, running) = self.click.map(|s| s.at(now)).unwrap_or((0., 1., false));
        let to = if running {
            self.click.map_or(0., |s| s.to)
        } else {
            0.
        } - 1.;
        self.click = Some(Spin {
            at: now,
            from,
            to,
            scale,
        });
    }
    fn paint(&self, bounds: Bounds<Pixels>, color: u32, reduced: bool, w: &mut Window) {
        let now = Instant::now();
        let anim = if reduced { None } else { self.elapsed(now) };
        let (variant, t) = anim.unwrap_or((0, 0.));
        let (turns, pop, moving) = self
            .click
            .filter(|_| !reduced)
            .map(|s| s.at(now))
            .unwrap_or((0., 1., false));
        if moving || anim.is_some() {
            w.request_animation_frame()
        }
        let paths =
            home_motion::get(variant).map_or_else(|| home_motion::fallback(t), |c| c.shapes(t));
        let scale = f32::from(bounds.size.width) * pop / 500.;
        let (sin, cos) = (turns * std::f32::consts::TAU).sin_cos();
        let center = bounds.center();
        let pt = |[x, y]: [f32; 2]| {
            let x = x - 250.;
            let y = y - 250.;
            center
                + point(
                    px(scale * (cos * x - sin * y)),
                    px(scale * (sin * x + cos * y)),
                )
        };
        let alpha = if self.hovered { 0.4 } else { 0.3 };
        for shape in paths {
            if shape.opacity <= 0. || shape.width <= 0. {
                continue;
            }
            let width = shape.width * scale;
            let mut p = gpui::PathBuilder::stroke(px(width)).with_style(gpui::PathStyle::Stroke(
                StrokeOptions {
                    line_width: width,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Miter,
                    ..Default::default()
                },
            ));
            p.move_to(pt(shape.origin));
            for [a, b, to] in shape.segments {
                p.cubic_bezier_to(pt(to), pt(a), pt(b))
            }
            if shape.closed {
                p.close()
            }
            if let Ok(path) = p.build() {
                w.paint_path(
                    path,
                    rgba((color << 8) | ((255. * alpha * shape.opacity).round() as u32)),
                )
            }
        }
    }
}

impl Desktop {
    pub(super) fn welcome(&self, width: f32, project: Option<String>, cx: &mut Cx) -> Div {
        let c = self.colors();
        let z = self.prefs().zoom;
        let reduced = self.motion.reduced;
        let state = self.home;
        let size = (32. * z)
            .min(width / 11.65)
            .min(if self.last_bounds.1 < 520. { 24. } else { 48. })
            .max(16.);
        let short = self.last_bounds.1 < 490.
            || self.chat().draft.text.lines().count() > 5 && self.last_bounds.1 < 670.;
        let mut headline = col()
            .items_center()
            .w(px(width))
            .flex_shrink_0()
            .mb(px(if short { 12. } else { 24. }))
            .text_size(px(size))
            .line_height(px(size * 1.2))
            .font_weight(FontWeight::NORMAL)
            .text_color(rgb(c.fg));
        if !short {
            headline = headline.child(
                div()
                    .id("home-mark")
                    .mb(px(24.))
                    .size(px(56.))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .on_hover(cx.listener(|t, h: &bool, _, cx| {
                        t.home.hover(*h, t.motion.reduced);
                        cx.notify()
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|t, _, _, cx| {
                            t.home.spin(t.motion.reduced);
                            cx.notify()
                        }),
                    )
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, w, _| state.paint(bounds, c.fg, reduced, w),
                        )
                        .size_full(),
                    ),
            )
        }
        if self.chat().temporary.is_some() {
            return headline.child(label(self.chat().info.title.clone()));
        }
        if let Some(name) = project {
            let stacked = (13.05 + name.chars().count() as f32 * 0.58) * size > width;
            let available = if stacked {
                width
            } else {
                (width - size * 11.75).max(size)
            };
            let link = tile("hero-project", cx, |t, w, cx| {
                t.show_modal(Modal::Project, w, cx)
            })
            .relative()
            .max_w(px(available))
            .hover(move |s| s.text_color(rgb(c.subtle)))
            .child(label(format!("{name}?")))
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, w, _| {
                        let mut x = b.left();
                        while x < b.right() {
                            w.paint_quad(fill(
                                Bounds::new(
                                    point(x, b.bottom() - px(1.)),
                                    gpui::size(px(1.1), px(1.1)),
                                ),
                                rgb(c.dim),
                            ));
                            x += px(3.)
                        }
                    },
                )
                .absolute()
                .inset_0(),
            );
            headline.child(
                (if stacked {
                    col().items_center()
                } else {
                    row().gap(px(size * 0.26))
                })
                .max_w_full()
                .child(label("What should we build in"))
                .child(link),
            )
        } else {
            headline.child(label("What should we build?"))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::{Duration, Instant, Mark, Spin};
    #[test]
    fn click_can_reverse_to_rest_or_stack() {
        let now = Instant::now();
        let s = Spin {
            at: now,
            from: 0.,
            to: -1.,
            scale: 1.,
        };
        assert_eq!(s.at(now), (0., 1., true));
        assert_eq!(s.at(now + Duration::from_millis(550)), (-1., 1.18, true));
        assert_eq!(s.at(now + Duration::from_millis(1100)), (0., 1., false));
        let mut mark = Mark::default();
        mark.spin(true);
        assert!(mark.click.is_none());
        mark.spin(false);
        mark.spin(false);
        assert_eq!(mark.click.unwrap().to, -2.);
    }
}
