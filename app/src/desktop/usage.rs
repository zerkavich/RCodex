//! The footer shows only reported plan windows. Usage details load when opened.
use super::*;
use crate::{
    motion::{self, Track},
    session::usage::{Activity, Usage, WindowLimit},
};
use std::{cell::Cell, rc::Rc, time::Instant};

#[derive(Default)]
pub(super) struct Meter {
    arcs: [Track; 2],
    levels: [f32; 2],
    peaks: [Option<u8>; 2],
    hovered: Option<usize>,
    center: Rc<Cell<(f32, f32)>>,
}
impl Meter {
    pub(super) fn moving(&self) -> bool {
        self.arcs.iter().any(Track::moving)
    }
    pub(super) fn update(&mut self, data: &Usage, reduce: bool) {
        let now = Instant::now();
        for i in 0..2 {
            let target = data.windows[i].as_ref().map(|x| x.left);
            let curve = if target.is_none() {
                motion::DRAIN
            } else {
                motion::METER
            };
            self.peaks[i] = target;
            self.levels[i] =
                self.arcs[i].set(now, target.unwrap_or(0) as f32 / 100., curve, reduce);
        }
    }
    fn hover(&mut self, p: Point<Pixels>) -> bool {
        let last = self.hovered;
        let (cx, cy) = self.center.get();
        let x = f32::from(p.x) - cx;
        let y = f32::from(p.y) - cy;
        let radius = x.hypot(y);
        if radius > 15. {
            self.hovered = None
        } else if self.peaks[1].is_none() {
            self.hovered = Some(0)
        } else if self.peaks[0].is_none() {
            self.hovered = Some(1)
        } else if radius > 6. {
            let angle = x.atan2(-y).to_degrees().abs();
            if angle < 50. {
                self.hovered = Some(0)
            } else if angle > 80. {
                self.hovered = Some(1)
            }
        }
        self.hovered != last
    }
}
// Angles are clockwise from twelve o'clock. The two rings have separate
// origins, opposite directions and rounded caps.
pub(super) fn arc(
    w: &mut Win,
    center: Point<Pixels>,
    (radius, width): (f32, f32),
    start: f32,
    sweep: f32,
    color: u32,
    alpha: u8,
) {
    if sweep.abs() < 0.01 {
        return;
    }
    let mut path =
        gpui::PathBuilder::stroke(px(width)).with_style(gpui::PathStyle::Stroke(StrokeOptions {
            line_width: width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        }));
    let steps = (sweep.abs() / 7.).ceil() as usize;
    let full_circle = sweep.abs() == 360.;
    for j in 0..=steps - usize::from(full_circle) {
        let (a, b) = (start + sweep * j as f32 / steps as f32)
            .to_radians()
            .sin_cos();
        let p = center + point(px(a * radius), px(-b * radius));
        if j == 0 {
            path.move_to(p)
        } else {
            path.line_to(p)
        }
    }
    if full_circle {
        path.close();
    }
    if let Ok(shape) = path.build() {
        w.paint_path(shape, rgba((color << 8) | u32::from(alpha)))
    }
}
impl Desktop {
    pub(super) fn usage_indicator(&self, c: Colors, cx: &mut Cx) -> Tile {
        let value = self.meter.levels;
        let levels = self.meter.peaks;
        let dual = levels.iter().all(Option::is_some);
        let highlight = self.meter.hovered;
        let reduced = self.motion.reduced;
        let center = self.meter.center.clone();
        let hint = highlight
            .and_then(|n| self.session.usage.windows[n].as_ref())
            .map(WindowLimit::summary)
            .unwrap_or_else(|| {
                if levels.iter().all(Option::is_none) {
                    tr("Usage").into()
                } else {
                    self.session.usage.summaries().join("   ")
                }
            });
        let track = if self.prefs().light {
            0xd7d9dc
        } else {
            0x40434a
        };
        tile("plan-usage", cx, |t, _, _| {
            t.session.limits();
            t.popup(Menu::Limits)
        })
        .size(px(28.))
        .rounded_full()
        .justify_center()
        .relative()
        .on_mouse_move(cx.listener(|t, e: &MouseMoveEvent, _, cx| {
            if t.meter.hover(e.position) {
                cx.notify()
            }
        }))
        .on_hover(cx.listener(|t, over: &bool, _, cx| {
            if !over && t.meter.hovered.take().is_some() {
                cx.notify()
            }
        }))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, win, _| {
                    let mid = bounds.center();
                    center.set((mid.x.into(), mid.y.into()));
                    for i in 0..2 {
                        if !dual && i == usize::from(levels[0].is_some() || levels[1].is_none()) {
                            continue;
                        }
                        let (from, length) = if !dual {
                            (0., 360.)
                        } else if i == 0 {
                            (-50., 100.)
                        } else {
                            (-80., -200.)
                        };
                        let radius = if !reduced && highlight == Some(i) {
                            12.
                        } else {
                            11.12
                        };
                        let alpha = if highlight.is_some_and(|h| h != i) {
                            90
                        } else {
                            235
                        };
                        arc(win, mid, (radius, 1.78), from, length, track, 255);
                        let fill = if levels[i].is_some_and(|n| n < 15) {
                            c.bad
                        } else {
                            c.subtle
                        };
                        arc(win, mid, (radius, 1.78), from, length * value[i], fill, alpha)
                    }
                    let mut gem = gpui::PathBuilder::fill();
                    gem.move_to(mid + point(px(0.), px(-5.)));
                    for (x, y) in [(4.6, 0.), (0., 5.), (-4.6, 0.)] {
                        gem.line_to(mid + point(px(x), px(y)))
                    }
                    gem.close();
                    if let Ok(shape) = gem.build() {
                        win.paint_path(shape, rgb(c.dim))
                    }
                },
            )
            .size_full(),
        )
        .tooltip_show_delay(std::time::Duration::from_millis(200))
        .tooltip(move |w, cx| fast_tooltip(hint.clone(), Some(340.), c, c.bg == 0xffffff, w, cx))
    }
}
pub(super) fn meter_row(limit: &WindowLimit, c: Colors, compact: bool) -> Div {
    let left = limit.left;
    let color = if left < 15 {
        c.bad
    } else if compact {
        c.subtle
    } else {
        c.good
    };
    let mut block = col()
        .flex_shrink_0()
        .h(px(if compact { 65. } else { 74. }))
        .justify_center()
        .gap(px(5.))
        .when(compact, |s| s.px(px(9.)))
        .child(
            row()
                .w_full()
                .text_size(px(13.5))
                .gap(px(9.))
                .child(label(limit.label()).flex_1())
                .child(label(format!("{left}% left")).text_color(rgb(if left < 15 {
                    c.bad
                } else {
                    c.fg
                }))),
        )
        .child(
            div()
                .rounded_full()
                .bg(rgb(c.badge))
                .h(px(if compact { 5. } else { 7. }))
                .w_full()
                .flex_shrink_0()
                .child(
                    div()
                        .rounded_full()
                        .bg(rgb(color))
                        .h_full()
                        .w(relative(left as f32 / 100.)),
                ),
        );
    if let Some(date) = limit.reset_label() {
        block = block.child(
            label(date)
                .line_height(px(16.))
                .text_size(px(12.))
                .text_color(rgb(c.muted)),
        )
    }
    block
}
pub(super) fn grouped(n: u64) -> String {
    let text = n.to_string();
    let mut out = String::new();
    for (i, ch) in text.chars().enumerate() {
        if i > 0 && (text.len() - i).is_multiple_of(3) {
            out.push(',')
        }
        out.push(ch)
    }
    out
}
fn compact_number(n: u64) -> String {
    for (m, suffix) in [(1_000_000_000, "B"), (1_000_000, "M"), (1_000, "K")] {
        if n >= m {
            return format!("{:.1}{suffix}", n as f64 / m as f64);
        }
    }
    n.to_string()
}
pub(super) fn chart(activity: &Activity, width: f32, c: Colors) -> Div {
    let mut view = col().w_full().flex_shrink_0().py(px(14.)).gap(px(16.));
    if let Some((last, _)) = activity.days.last() {
        let count = if width < 430. { 14 } else { 30 };
        let start = last
            .checked_sub_days(chrono::Days::new(count - 1))
            .unwrap_or(*last);
        let days = activity
            .days
            .iter()
            .filter(|(day, _)| day >= &start)
            .collect::<Vec<_>>();
        let high = days.iter().map(|x| x.1).max().unwrap_or(0).max(1);
        let mut columns = row()
            .w_full()
            .h(px(94.))
            .items_end()
            .gap(px(if width > 545. { 4. } else { 2. }));
        for i in 0..count {
            let Some(day) = start.checked_add_days(chrono::Days::new(i)) else {
                continue;
            };
            let value = days.iter().find(|(d, _)| d == &day).map(|v| v.1);
            let description = value
                .map(|n| format!("{} tokens", grouped(n)))
                .unwrap_or_else(|| "No data".to_owned());
            let hint = format!("{} · {description}", day.format("%b %-d"));
            let bar = div()
                .id(("usage-day", i))
                .flex_1()
                .h_full()
                .flex()
                .flex_col()
                .justify_end()
                .child(
                    div()
                        .w_full()
                        .rounded(px(3.))
                        .h(px((94. * value.unwrap_or(0) as f32 / high as f32).max(2.)))
                        .bg(rgb(if value.is_some_and(|v| v > 0) {
                            c.good
                        } else {
                            c.badge
                        })),
                )
                .hover(move |s| s.bg(rgb(c.raised)))
                .tooltip_show_delay(std::time::Duration::from_millis(200))
                .tooltip(move |w, cx| fast_tooltip(hint.clone(), Some(340.), c, c.bg == 0xffffff, w, cx));
            columns = columns.child(bar)
        }
        view = view.child(columns).child(
            row()
                .w_full()
                .text_size(px(12.))
                .text_color(rgb(c.muted))
                .child(label(start.format("%b %-d").to_string()))
                .child(space())
                .child(label(last.format("%b %-d").to_string())),
        )
    }
    let mut metrics = row().w_full().flex_wrap().gap(px(15.));
    for (title, amount) in [
        ("Lifetime tokens", activity.lifetime),
        ("Most in a day", activity.peak),
        ("Current streak", activity.current),
        ("Longest streak", activity.longest),
    ] {
        if let Some(n) = amount {
            let value = if title.ends_with("streak") {
                format!("{n} {}", if n == 1 { "day" } else { "days" })
            } else {
                compact_number(n)
            };
            let desc = grouped(n);
            metrics = metrics.child(
                col()
                    .id(SharedString::from(title))
                    .min_w(px(128.))
                    .flex_1()
                    .gap(px(4.))
                    .child(label(title).text_size(px(12.5)).text_color(rgb(c.muted)))
                    .child(
                        label(value)
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px(17.)),
                    )
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(desc.clone(), Some(340.), c, c.bg == 0xffffff, w, cx)),
            )
        }
    }
    if activity.days.is_empty()
        && activity.lifetime.is_none()
        && activity.peak.is_none()
        && activity.current.is_none()
        && activity.longest.is_none()
    {
        return view.child(
            label(tr("No activity reported"))
                .text_size(px(13.))
                .text_color(rgb(c.muted)),
        );
    }
    view.child(metrics)
}
