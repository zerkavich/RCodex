//! Standalone replay runner sharing the desktop's actual timing module.
#[allow(dead_code)]
#[path = "../../src/motion.rs"]
mod motion;
use motion::{COMPOSER, PANEL, SIDEBAR};
fn main() {
    let mut args = std::env::args().skip(1);
    let fps = args
        .next()
        .and_then(|x| x.parse::<u32>().ok())
        .unwrap_or_default();
    let scale = args
        .next()
        .and_then(|x| x.parse::<f32>().ok())
        .unwrap_or_default();
    if !(1..=1000).contains(&fps) || scale <= 0. {
        std::process::exit(2)
    }
    for frame in 0..=(fps * 11).div_ceil(10) {
        let t = (frame as f64 * 1000. / fps as f64) as f32;
        let pos = |extent: f32, p: f32| (extent * p * scale).round() as i32;
        let progress = motion::spring(t as f64 / 550., 0.15) as f32;
        let decay = motion::spring(t as f64 / 550. - 1., 0.15) as f32;
        let (sin, cos) = (-std::f32::consts::TAU * progress).sin_cos();
        let r = 28. * (1. + 0.18 * (progress - decay));
        println!(
            "{} {} {} {} {}",
            pos(405., SIDEBAR.sample(t)),
            pos(649., PANEL.sample(t)),
            pos(320., COMPOSER.sample(t)),
            pos(1., 40. + r * cos),
            pos(1., 40. + r * sin)
        );
    }
}
