//! Native vector playback of the two welcome-icon motions if this machine has
//! the matching desktop resource. The two entries are read-only, bounded,
//! SHA-256 checked and parsed as data. No JavaScript is executed or bundled.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
    sync::OnceLock,
};

mod local;
pub(crate) use local::codex_resources;
const RECORDS: [(u64, usize, &str); 2] = [
    (
        99_356_687,
        52_842,
        "4fe066764f261f5d5d5787a6e3aceb223083668772c9b08852d9d756efef17f6",
    ),
    (
        120_893_836,
        6_824,
        "a5c8de8f620c4d9f1041454c5a1a5a1c7bbfc233bb9f8e799666bc4bda3340b9",
    ),
];
type Pt = [f32; 2];
pub struct Shape {
    pub opacity: f32,
    pub closed: bool,
    pub width: f32,
    pub origin: Pt,
    /// Cubic Bézier segments, two control points then the destination.
    pub segments: Vec<[Pt; 3]>,
}
#[derive(Clone, Copy)]
struct Matrix {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    x: f32,
    y: f32,
}
impl Matrix {
    const ID: Self = Self {
        a: 1.,
        b: 0.,
        c: 0.,
        d: 1.,
        x: 0.,
        y: 0.,
    };
    fn point(self, [x, y]: Pt) -> Pt {
        [
            self.a * x + self.c * y + self.x,
            self.b * x + self.d * y + self.y,
        ]
    }
    fn concat(self, m: Self) -> Self {
        let [x, y] = self.point([m.x, m.y]);
        Self {
            a: self.a * m.a + self.c * m.b,
            b: self.b * m.a + self.d * m.b,
            c: self.a * m.c + self.c * m.d,
            d: self.b * m.c + self.d * m.d,
            x,
            y,
        }
    }
    fn scale(self) -> f32 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }
    fn of(ks: &Value, frame: f32) -> Self {
        let pos = &ks["p"];
        let [x, y] = if pos["s"] == true {
            [
                track(&pos["x"], frame, 0, 0.),
                track(&pos["y"], frame, 0, 0.),
            ]
        } else {
            pair(pos, frame, 0.)
        };
        let [ax, ay] = pair(&ks["a"], frame, 0.);
        let [sx, sy] = pair(&ks["s"], frame, 100.);
        let (sin, cos) = track(&ks["r"], frame, 0, 0.).to_radians().sin_cos();
        let (a, b, c, d) = (
            cos * sx * 0.01,
            sin * sx * 0.01,
            -sin * sy * 0.01,
            cos * sy * 0.01,
        );
        Self {
            a,
            b,
            c,
            d,
            x: x - a * ax - c * ay,
            y: y - b * ax - d * ay,
        }
    }
}
fn scalar(v: &Value, i: usize, default: f32) -> f32 {
    v.as_f64()
        .or_else(|| v.get(i)?.as_f64())
        .or_else(|| v.get(0)?.as_f64())
        .map(|x| x as f32)
        .unwrap_or(default)
}
fn pair(v: &Value, t: f32, d: f32) -> Pt {
    [track(v, t, 0, d), track(v, t, 1, d)]
}
fn interpolate(x: f32, ox: f32, oy: f32, ix: f32, iy: f32) -> f32 {
    fn cubic(t: f32, a: f32, b: f32) -> f32 {
        let v = 1. - t;
        3. * v * v * t * a + 3. * v * t * t * b + t.powi(3)
    }
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..19 {
        let mid = (lo + hi) * 0.5;
        if cubic(mid, ox, ix) < x {
            lo = mid
        } else {
            hi = mid
        }
    }
    cubic((lo + hi) * 0.5, oy, iy)
}
fn track(attr: &Value, frame: f32, i: usize, default: f32) -> f32 {
    if attr["a"] != 1 {
        return scalar(&attr["k"], i, default);
    }
    let Some(keyframes) = attr["k"].as_array() else {
        return default;
    };
    let n = keyframes.partition_point(|k| scalar(&k["t"], 0, 0.) <= frame);
    let current = &keyframes[n.saturating_sub(1)];
    let start = scalar(&current["s"], i, default);
    if n == 0 || n == keyframes.len() || current["h"] == 1 {
        return start;
    }
    let next = &keyframes[n];
    let end = scalar(&next["s"], i, scalar(&current["e"], i, start));
    let from = scalar(&current["t"], 0, 0.);
    let until = scalar(&next["t"], 0, from);
    let elapsed = ((frame - from) / (until - from).max(1e-6)).clamp(0., 1.);
    let t = interpolate(
        elapsed,
        scalar(&current["o"]["x"], i, 0.),
        scalar(&current["o"]["y"], i, 0.),
        scalar(&current["i"]["x"], i, 1.),
        scalar(&current["i"]["y"], i, 1.),
    );
    start + (end - start) * t
}
fn point(p: &Value) -> Pt {
    [scalar(p, 0, 0.), scalar(p, 1, 0.)]
}
fn add(a: Pt, b: Pt) -> Pt {
    [a[0] + b[0], a[1] + b[1]]
}

pub struct Clip {
    layers: Vec<Value>,
    fps: f32,
    frames: f32,
}
impl Clip {
    fn parse(data: &str) -> Option<Self> {
        let mut obj: Value = serde_json::from_str(data).ok()?;
        if obj["w"] != 500 || obj["h"] != 500 || obj["fr"] != 60 {
            return None;
        }
        let fps = scalar(&obj["fr"], 0, 60.);
        let frames = scalar(&obj["op"], 0, 0.);
        let layers = std::mem::take(obj["layers"].as_array_mut()?);
        Some(Self {
            layers,
            fps,
            frames,
        })
    }
    pub fn seconds(&self) -> f32 {
        self.frames / self.fps
    }
    fn transform(&self, layer: &Value, frame: f32, depth: usize) -> Matrix {
        let own = Matrix::of(&layer["ks"], frame);
        if depth < 8
            && let Some(index) = layer["parent"].as_u64()
            && let Some(parent) = self.layers.iter().find(|v| v["ind"] == index)
        {
            return self.transform(parent, frame, depth + 1).concat(own);
        }
        Matrix::ID.concat(own)
    }
    pub fn shapes(&self, seconds: f32) -> Vec<Shape> {
        let frame = (seconds * self.fps).clamp(0., self.frames - 0.01);
        let mut out = Vec::with_capacity(4);
        for layer in self.layers.iter().rev() {
            if layer["ty"] != 4
                || frame < scalar(&layer["ip"], 0, 0.)
                || frame >= scalar(&layer["op"], 0, self.frames)
            {
                continue;
            }
            let matrix = self.transform(layer, frame, 0);
            let opacity = track(&layer["ks"]["o"], frame, 0, 100.) * 0.01;
            let Some(groups) = layer["shapes"].as_array() else {
                continue;
            };
            for group in groups {
                let Some(items) = group["it"].as_array() else {
                    continue;
                };
                let Some(stroke) = items.iter().find(|s| s["ty"] == "st") else {
                    continue;
                };
                let transform = if let Some(t) = items.iter().find(|s| s["ty"] == "tr") {
                    matrix.concat(Matrix::of(t, frame))
                } else {
                    matrix
                };
                let width = track(&stroke["w"], frame, 0, 1.) * transform.scale();
                let opacity = opacity * track(&stroke["o"], frame, 0, 100.) * 0.01;
                for path in items.iter().filter(|s| s["ty"] == "sh") {
                    let curve = &path["ks"]["k"];
                    let Some(vertices) = curve["v"].as_array() else {
                        continue;
                    };
                    let len = vertices.len();
                    if len < 2 {
                        continue;
                    }
                    let closed = curve["c"] == true;
                    let mut segments = Vec::with_capacity(len);
                    for from in 0..(len - 1 + usize::from(closed)) {
                        let to = (from + 1) % len;
                        let a = point(&vertices[from]);
                        let b = point(&vertices[to]);
                        let ca = add(a, point(&curve["o"][from]));
                        let cb = add(b, point(&curve["i"][to]));
                        segments.push([
                            transform.point(ca),
                            transform.point(cb),
                            transform.point(b),
                        ])
                    }
                    out.push(Shape {
                        origin: transform.point(point(&vertices[0])),
                        segments,
                        closed,
                        width,
                        opacity: opacity.clamp(0., 1.),
                    });
                }
            }
        }
        out
    }
}
pub fn get(variant: usize) -> Option<&'static Clip> {
    static CLIPS: OnceLock<[Option<Clip>; 2]> = OnceLock::new();
    CLIPS.get_or_init(local::load).get(variant)?.as_ref()
}

/// An independent outline when the optional local vector resources are absent.
pub fn fallback(seconds: f32) -> Vec<Shape> {
    let mut outer = Shape {
        origin: [0., 0.],
        segments: vec![],
        closed: true,
        width: 24.,
        opacity: 1.,
    };
    let sample = |i: usize| {
        let a = (i as f32 / 128. - seconds / 6.) * std::f32::consts::TAU;
        let r = 193. + 15. * (i as f32 * std::f32::consts::TAU / 16.).cos();
        [250. + a.cos() * r, 250. + a.sin() * r]
    };
    outer.origin = sample(0);
    for i in 0..128 {
        let b = sample(i + 1);
        outer.segments.push([sample(i), b, b])
    }
    let arrow = Shape {
        origin: [157., 194.],
        segments: vec![
            [[157., 194.], [196., 250.], [196., 250.]],
            [[196., 250.], [157., 306.], [157., 306.]],
        ],
        width: 28.,
        opacity: 1.,
        closed: false,
    };
    let line = Shape {
        origin: [265., 309.],
        segments: vec![[[265., 309.], [343., 309.], [343., 309.]]],
        width: 28.,
        opacity: if (seconds * 2.).fract() > 0.68 {
            0.1
        } else {
            1.
        },
        closed: false,
    };
    vec![outer, arrow, line]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn welcome_motion_geometry_is_finite() {
        let mut local = 0;
        for i in 0..2 {
            let Some(data) = get(i) else { continue };
            local += 1;
            assert_eq!(data.frames, if i == 0 { 373. } else { 721. });
            for f in 0..data.frames as usize {
                let shapes = data.shapes(f as f32 / 60.);
                assert!(shapes.len() >= 2, "{i} frame {f}");
                for shape in shapes {
                    assert!((0.0..=1.0).contains(&shape.opacity));
                    assert!((1.0..52.).contains(&shape.width));
                    assert!(
                        shape
                            .segments
                            .iter()
                            .flatten()
                            .flatten()
                            .all(|x| x.is_finite() && (-120.0..620.).contains(x))
                    )
                }
            }
        }
        println!("Loaded {local} optional local motions");
        assert_eq!(fallback(0.).len(), 3);
        if std::env::var_os("CHECK_LOCAL_MOTION").is_some() {
            assert_eq!(local, 2)
        }
    }
}
