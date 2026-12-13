//! Small, deterministic timing functions shared by the native layout and its replay tests.
//! All time parameters are elapsed wall time, independent of display refresh rate.
use std::time::Instant;

/// Sample the installed loading text style at a point within the word.
/// The gradient is half as wide as the text, so its -100% to 250% travel
/// spans -0.5 .. 1.25 in label coordinates. The 40%..60% region is solid.
pub fn shimmer(progress: f32, relative_x: f32) -> f32 {
    let stepped = (progress.clamp(0., 1.) * 48.).floor() / 48.;
    let local = relative_x * 2. + 1. - stepped * 3.5;
    (local.min(1. - local) / 0.4).clamp(0., 1.)
}

pub const SIDEBAR: Curve = Curve::Spring(300);
pub const PANEL: Curve = Curve::Spring(350);
pub const COMPOSER: Curve = Curve::Snappy(200);
pub const DIALOG: Curve = Curve::Enter(200);
pub const POPOVER: Curve = Curve::Enter(150);
pub const DISCLOSURE: Curve = Curve::Snappy(250);
pub const STREAM: Curve = Curve::Enter(700);
pub const CONTEXT: Curve = Curve::EaseOut(120);
pub const METER: Curve = Curve::Meter(400);
pub const DRAIN: Curve = Curve::Meter(280);

#[derive(Debug, Copy, Clone)]
pub enum Curve {
    Spring(u32),
    Snappy(u32),
    Enter(u32),
    Meter(u32),
    EaseOut(u32),
}

impl Curve {
    pub fn duration(self) -> f32 {
        match self {
            Self::Spring(ms)
            | Self::Snappy(ms)
            | Self::Enter(ms)
            | Self::Meter(ms)
            | Self::EaseOut(ms) => ms as f32,
        }
    }
    pub fn sample(self, elapsed_ms: f32) -> f32 {
        let t = (elapsed_ms / self.duration()).clamp(0., 1.);
        if t <= 0. || t >= 1. {
            return t;
        }
        match self {
            Self::Spring(_) => spring_01(t as f64) as f32,
            Self::Snappy(_) => snappy(t),
            Self::Enter(_) => bezier_enter(t),
            Self::Meter(ms) => meter(t, ms == 280),
            Self::EaseOut(_) => ease_out(t, 0., 0.58),
        }
    }
}

// Solve the underdamped unit step from rest at bounce 0.1. The duration is
// normalized to one. The envelope at the endpoint is 0.001. The width of a
// pane, unlike the raw oscillator, cannot overshoot either end of its track.
pub fn spring_01(t: f64) -> f64 {
    if t <= 0. {
        return 0.;
    }
    if t >= 1. {
        return 1.;
    }
    spring(t, 0.1).clamp(0., 1.)
}

// A repeated click can overshoot a rotation. Avoid clamping that response.
pub fn spring(t: f64, bounce: f64) -> f64 {
    if t <= 0. {
        return 0.;
    }
    if t >= 1. {
        return 1.;
    }
    let damping = 1. - bounce;
    let damped = (1. - damping * damping).sqrt();
    let ratio = damping / damped;
    let omega = (ratio / 0.001).ln() / damping;
    let theta = omega * damped * t;
    let envelope = (-omega * damping * t).exp();
    1. - envelope * (theta.cos() + ratio * theta.sin())
}

// Equal-spaced stops measured from the snappy CSS timing token.
pub fn snappy(t: f32) -> f32 {
    const Y: [f32; 20] = [
        0., 0.086, 0.2539, 0.428, 0.5786, 0.698, 0.7879, 0.8534, 0.8998, 0.9323, 0.9546, 0.9697,
        0.98, 0.9868, 0.9913, 0.9943, 0.9963, 0.9976, 0.9985, 1.,
    ];
    let pos = t.clamp(0., 1.) * 19.;
    let index = (pos as usize).min(18);
    Y[index] + (pos - index as f32) * (Y[index + 1] - Y[index])
}

// The x axis of a cubic Bezier is time. Invert it before evaluating the y axis.
pub fn bezier_enter(t: f32) -> f32 {
    if t <= 0. || t >= 1. {
        return t.clamp(0., 1.);
    }
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..18 {
        let u = (lo + hi) * 0.5;
        let x = u * (3. * (1. - u) * (0.19 * (1. - u) + 0.22 * u) + u * u);
        if x < t { lo = u } else { hi = u }
    }
    1. - (1. - (lo + hi) * 0.5).powi(3)
}

// Solve the usage meter's two CSS timing curves with an x-domain search.
fn meter(t: f32, draining: bool) -> f32 {
    ease_out(t, if draining { 0.4 } else { 0.2 }, 0.2)
}
fn ease_out(t: f32, x1: f32, x2: f32) -> f32 {
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..20 {
        let u = (lo + hi) * 0.5;
        let x = u * (3. * (1. - u) * (x1 * (1. - u) + x2 * u) + u * u);
        if x < t { lo = u } else { hi = u }
    }
    let u = (lo + hi) * 0.5;
    u * u * (3. - 2. * u)
}

#[derive(Default, Clone)]
pub struct Track {
    from: f32,
    target: f32,
    began: Option<Instant>,
    initialized: bool,
}
impl Track {
    pub fn snap(&mut self, to: f32) {
        self.from = to;
        self.target = to;
        self.began = None;
        self.initialized = true
    }
    pub fn moving(&self) -> bool {
        self.began.is_some()
    }
    fn value(&self, now: Instant, curve: Curve) -> f32 {
        let Some(start) = self.began else {
            return self.target;
        };
        let elapsed = now.saturating_duration_since(start).as_secs_f32() * 1000.;
        self.from + (self.target - self.from) * curve.sample(elapsed)
    }
    pub fn set(&mut self, now: Instant, to: f32, curve: Curve, reduced: bool) -> f32 {
        if reduced || !self.initialized {
            self.snap(to)
        }
        if self.target != to {
            self.from = self.value(now, curve);
            self.target = to;
            self.began = Some(now);
        }
        if let Some(start) = self.began
            && now.saturating_duration_since(start).as_secs_f32() * 1000. >= curve.duration()
        {
            self.snap(self.target)
        }
        self.value(now, curve)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn shimmer_starts_offscreen_and_advances_in_48_steps() {
        for x in [0., 0.25, 0.5, 0.75, 1.] {
            assert_eq!(shimmer(0., x), 0.);
            assert_eq!(shimmer(1., x), 0.);
            for step in 0..48 {
                let t = step as f32;
                assert_eq!(shimmer((t + 0.1) / 48., x), shimmer((t + 0.9) / 48., x));
            }
        }
        assert_eq!(shimmer(0.5, 0.625), 1.);
        assert!((shimmer(0.5, 0.475) - 0.5).abs() < 1e-5);
        assert_eq!(shimmer(0.5, 0.12), 0.)
    }
    #[test]
    fn replay_timing_curves() {
        let mut count = 0;
        for line in include_str!("../tests/motion.jsonl").lines() {
            let v: serde_json::Value = serde_json::from_str(line).unwrap();
            let elapsed = v["args"][0].as_f64().unwrap() as f32;
            let expected = v["expected"].as_f64().unwrap();
            if v["fn"] == "spin" {
                let actual = spring(elapsed as f64 / 550., 0.15);
                assert!(
                    (actual - expected).abs() < 1e-5,
                    "{elapsed} ms: expected {expected}, got {actual}"
                );
                count += 1;
                continue;
            }
            let curve = match v["fn"].as_str().unwrap() {
                "sidebar" => SIDEBAR,
                "panel" => PANEL,
                "composer" => COMPOSER,
                "menu" => POPOVER,
                "meter" => METER,
                "drain" => DRAIN,
                "context" => CONTEXT,
                name => panic!("unknown curve {name}"),
            };
            let measured = curve.sample(elapsed) as f64;
            assert!(
                (expected - measured).abs() < 0.00001,
                "{} ms: expected {expected}, got {measured}",
                elapsed
            );
            count += 1
        }
        assert_eq!(count, 719);
    }
    #[test]
    fn reversal_restarts_at_current_position_and_motion_reduction_settles() {
        let now = Instant::now();
        let mut tr = Track::default();
        assert_eq!(tr.set(now, 1., SIDEBAR, false), 1.);
        assert_eq!(tr.set(now, 0., SIDEBAR, false), 1.);
        let at = now + Duration::from_millis(43);
        let former = tr.set(at, 0., SIDEBAR, false);
        assert!(former > 0. && former < 1.);
        assert_eq!(former, tr.set(at, 1., SIDEBAR, false));
        assert_eq!(tr.set(at, 1., SIDEBAR, true), 1.);
        assert!(!tr.moving());
        assert_eq!(tr.set(at, 0., SIDEBAR, true), 0.);
        assert!(!tr.moving());
    }
}
