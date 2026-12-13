//! Constant-speed progress along a mirrored pair of lobes. The animated part
//! covers 22% of the actual path length, over a dim stationary outline.
use super::*;
use std::f32::consts::PI;
use std::sync::OnceLock;
type XY = (f32, f32);
#[derive(Default)]
struct Curve {
    path: Vec<(f32, XY)>,
    length: f32,
}
impl Curve {
    fn get() -> &'static Self {
        static TABLE: OnceLock<Curve> = OnceLock::new();
        TABLE.get_or_init(|| {
            let mut shape = Self::default();
            let cubic = |t: f32| {
                let u = 1. - t;
                (
                    -(4.5 * t * u * u + 7.35 * t * t * u + 4.4 * t * t * t),
                    -(4.95 * t * u * u + 8.55 * t * t * u + 2.85 * t * t * t),
                )
            };
            // Start in the middle of a 16×16 square. Reflect the first half
            // about the center to produce a continuous figure-eight.
            let mut half = Vec::with_capacity(65);
            for i in 0..=16 {
                half.push(cubic(i as f32 / 16.))
            }
            for j in 1..32 {
                let (a, b) = (PI * j as f32 / 32.).sin_cos();
                half.push((-4.4 - 2.85 * a, -2.85 * b))
            }
            for i in (0..=16).rev() {
                let (x, y) = cubic(i as f32 / 16.);
                half.push((x, -y))
            }
            for flip in [1., -1.] {
                for &(x, y) in &half {
                    let p = (x * flip, y * flip);
                    if let Some((_, prev)) = shape.path.last() {
                        let len = (prev.0 - p.0).hypot(prev.1 - p.1);
                        if len <= f32::EPSILON {
                            continue;
                        }
                        shape.length += len;
                    }
                    shape.path.push((shape.length, p))
                }
            }
            for (length, _) in &mut shape.path {
                *length /= shape.length
            }
            shape
        })
    }
    fn point(&self, t: f32) -> XY {
        let index = self
            .path
            .partition_point(|(s, _)| *s < t)
            .clamp(1, self.path.len() - 1);
        let (a, (x, y)) = self.path[index - 1];
        let (b, (u, v)) = self.path[index];
        let k = ((t - a) / (b - a)).clamp(0., 1.);
        (x + (u - x) * k, y + (v - y) * k)
    }
    fn paint(&self, rect: Bounds<Pixels>, begin: f32, end: f32, ink: u32, w: &mut Win) {
        if end <= begin {
            return;
        }
        let center = rect.center();
        let scale = f32::from(rect.size.width) / 16.;
        let pos = |(x, y): XY| center + point(px(scale * x), px(scale * y));
        let mut stroke =
            gpui::PathBuilder::stroke(px(1.4)).with_style(gpui::PathStyle::Stroke(StrokeOptions {
                line_width: scale * 1.4,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            }));
        stroke.move_to(pos(self.point(begin)));
        let low = self.path.partition_point(|(t, _)| *t <= begin);
        for (_, p) in self.path[low..].iter().take_while(|(t, _)| *t < end) {
            stroke.line_to(pos(*p))
        }
        stroke.line_to(pos(self.point(end)));
        if let Ok(path) = stroke.build() {
            w.paint_path(path, rgba(ink))
        }
    }
}
pub(super) fn symbol(color: u32, reduce: bool) -> AnyElement {
    let paint = move |phase: f32| {
        canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                let path = Curve::get();
                path.paint(
                    bounds,
                    0.,
                    1.,
                    (color << 8) | if reduce { 255 } else { 122 },
                    w,
                );
                if !reduce {
                    let end = phase + 0.22;
                    path.paint(bounds, phase, end.min(1.), (color << 8) | 255, w);
                    if end > 1. {
                        path.paint(bounds, 0., end - 1., (color << 8) | 255, w)
                    }
                }
            },
        )
        .size_full()
    };
    let box_view = div().size(px(16.)).flex_shrink_0();
    if reduce {
        return box_view.child(paint(0.)).into_any_element();
    }
    box_view
        .with_animation(
            "working-trace",
            Animation::new(Duration::from_secs(2))
                .repeat_synced()
                .with_max_fps(60.),
            move |v, t| v.child(paint(t)),
        )
        .into_any_element()
}
#[cfg(test)]
mod tests {
    use super::Curve;
    #[test]
    fn trace_is_continuous_symmetric_and_arc_length_sampled() {
        let p = Curve::get();
        assert!((p.point(0.).0 - p.point(1.).0).abs() < 0.00001);
        assert!((p.point(0.25).0 + 7.25).abs() < 0.003);
        assert!((p.point(0.75).0 - 7.25).abs() < 0.003);
        for j in 0..=64 {
            let a = j as f32 / 128.;
            let b = a + 0.5;
            let (x, y) = p.point(a);
            let (xx, yy) = p.point(b);
            assert!((x + xx).hypot(y + yy) < 0.002)
        }
        for i in 0..120 {
            let (x, y) = p.point(i as f32 / 120.);
            let (xx, yy) = p.point((i + 1) as f32 / 120.);
            assert!(((xx - x).hypot(yy - y) - p.length / 120.).abs() < 0.001)
        }
    }
}
