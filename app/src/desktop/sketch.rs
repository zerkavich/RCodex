//! Native freehand sketchpad (`Modal::Sketch`) triggered from `+` -> `Рисовать`.
//! Renders vector strokes on a GPUI canvas and exports a crisp 2x PNG attachment.
use super::*;
use std::{cell::Cell, rc::Rc};

const CANVAS_W: f32 = 540.;
const CANVAS_H: f32 = 340.;
const PEN_COLORS: [u32; 5] = [0xf5f5f5, 0x3b82f6, 0x10b981, 0xf59e0b, 0xef4444];
const PEN_COLORS_LIGHT: [u32; 5] = [0x171717, 0x2563eb, 0x059669, 0xd97706, 0xdc2626];

#[derive(Clone)]
struct Stroke {
    color: u32,
    width: f32,
    points: Vec<(f32, f32)>,
}

pub(super) struct SketchPad {
    strokes: Vec<Stroke>,
    drawing: bool,
    color_idx: usize,
    brush: f32,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Default for SketchPad {
    fn default() -> Self {
        Self {
            strokes: Vec::new(),
            drawing: false,
            color_idx: 0,
            brush: 3.0,
            bounds: Rc::new(Cell::new(None)),
        }
    }
}

impl SketchPad {
    pub(super) fn reset(&mut self) {
        self.strokes.clear();
        self.drawing = false;
    }

    fn palette(light: bool) -> &'static [u32; 5] {
        if light { &PEN_COLORS_LIGHT } else { &PEN_COLORS }
    }

    fn begin(&mut self, x: f32, y: f32, light: bool) {
        let color = Self::palette(light)[self.color_idx % 5];
        self.strokes.push(Stroke {
            color,
            width: self.brush,
            points: vec![(x.clamp(0., CANVAS_W), y.clamp(0., CANVAS_H))],
        });
        self.drawing = true;
    }

    fn extend(&mut self, x: f32, y: f32) {
        if !self.drawing {
            return;
        }
        let p = (x.clamp(0., CANVAS_W), y.clamp(0., CANVAS_H));
        if let Some(stroke) = self.strokes.last_mut() {
            let far = stroke.points.last().is_none_or(|&(lx, ly)| {
                let dx = p.0 - lx;
                let dy = p.1 - ly;
                dx * dx + dy * dy >= 2.25
            });
            if far {
                stroke.points.push(p);
            }
        }
    }

    fn finish(&mut self) {
        self.drawing = false;
    }

    fn export_png(&self, light: bool) -> Option<PathBuf> {
        if self.strokes.is_empty() {
            return None;
        }
        let scale = 2.0f32;
        let w = (CANVAS_W * scale) as u32;
        let h = (CANVAS_H * scale) as u32;
        let bg = if light {
            image::Rgba([255, 255, 255, 255])
        } else {
            image::Rgba([30, 30, 32, 255])
        };
        let mut img = image::RgbaImage::from_pixel(w, h, bg);
        let draw_disc = |img: &mut image::RgbaImage, cx: f32, cy: f32, r: f32, col: [u8; 3]| {
            let x0 = (cx - r - 1.).floor().max(0.) as u32;
            let x1 = (cx + r + 1.).ceil().min((w - 1) as f32) as u32;
            let y0 = (cy - r - 1.).floor().max(0.) as u32;
            let y1 = (cy + r + 1.).ceil().min((h - 1) as f32) as u32;
            for py in y0..=y1 {
                for px in x0..=x1 {
                    let dx = px as f32 + 0.5 - cx;
                    let dy = py as f32 + 0.5 - cy;
                    let dist = (dx * dx + dy * dy).sqrt();
                    let cov = (r + 0.65 - dist).clamp(0., 1.);
                    if cov <= 0. {
                        continue;
                    }
                    let dst = img.get_pixel_mut(px, py);
                    for ch in 0..3 {
                        dst.0[ch] = ((dst.0[ch] as f32) * (1. - cov) + (col[ch] as f32) * cov)
                            .round()
                            .clamp(0., 255.) as u8;
                    }
                }
            }
        };
        for stroke in &self.strokes {
            let col = [
                ((stroke.color >> 16) & 0xff) as u8,
                ((stroke.color >> 8) & 0xff) as u8,
                (stroke.color & 0xff) as u8,
            ];
            let r = (stroke.width * scale * 0.5).max(1.2);
            if stroke.points.len() == 1 {
                let (x, y) = stroke.points[0];
                draw_disc(&mut img, x * scale, y * scale, r, col);
                continue;
            }
            for seg in stroke.points.windows(2) {
                let (x0, y0) = (seg[0].0 * scale, seg[0].1 * scale);
                let (x1, y1) = (seg[1].0 * scale, seg[1].1 * scale);
                let dist = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
                let steps = (dist / 1.5).ceil().max(1.) as usize;
                for s in 0..=steps {
                    let t = s as f32 / steps as f32;
                    draw_disc(&mut img, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, r, col);
                }
            }
        }
        let ts = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let path = std::env::temp_dir().join(format!("codex-sketch-{ts}.png"));
        img.save(&path).ok()?;
        Some(path)
    }
}

impl Desktop {
    pub(super) fn sketch_view(&self, c: Colors, cx: &mut Cx) -> Div {
        let light = self.prefs().light;
        let palette = SketchPad::palette(light);
        let strokes = self.sketch.strokes.clone();
        let bounds_cell = self.sketch.bounds.clone();
        let canvas_bg = if light { 0xffffff } else { 0x1e1e20 };

        let mut swatch_row = row().gap(px(6.)).items_center();
        for (idx, &hex) in palette.iter().enumerate() {
            let active = self.sketch.color_idx == idx;
            swatch_row = swatch_row.child(
                tile(("sketch-color", idx), cx, move |t, _, cx| {
                    t.sketch.color_idx = idx;
                    cx.notify();
                })
                .size(px(22.))
                .rounded_full()
                .justify_center()
                .border_2()
                .border_color(if active { rgb(0x0285ff) } else { rgba(0x00000000) })
                .child(div().size(px(14.)).rounded_full().bg(rgb(hex))),
            );
        }

        let mut toolbar = row()
            .w_full()
            .justify_between()
            .items_center()
            .child(swatch_row)
            .child(
                row()
                    .gap(px(6.))
                    .child(pill(
                        "sketch-undo",
                        tr("Отменить"),
                        false,
                        c,
                        cx,
                        |t, _, cx| {
                            t.sketch.strokes.pop();
                            cx.notify();
                        },
                    ))
                    .child(pill(
                        "sketch-clear",
                        tr("Очистить"),
                        false,
                        c,
                        cx,
                        |t, _, cx| {
                            t.sketch.reset();
                            cx.notify();
                        },
                    )),
            );
        let _ = &mut toolbar;

        let pad = div()
            .id("sketch-canvas")
            .w(px(CANVAS_W))
            .h(px(CANVAS_H))
            .rounded(px(12.))
            .bg(rgb(canvas_bg))
            .border_1()
            .border_color(rgb(c.border))
            .cursor_crosshair()
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|t, e: &MouseDownEvent, _, cx| {
                    if let Some(b) = t.sketch.bounds.get() {
                        let x = f32::from(e.position.x - b.left());
                        let y = f32::from(e.position.y - b.top());
                        let light = t.prefs().light;
                        t.sketch.begin(x, y, light);
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|t, e: &MouseMoveEvent, _, cx| {
                if t.sketch.drawing
                    && let Some(b) = t.sketch.bounds.get()
                {
                    if e.pressed_button == Some(MouseButton::Left) {
                        let x = f32::from(e.position.x - b.left());
                        let y = f32::from(e.position.y - b.top());
                        t.sketch.extend(x, y);
                    } else {
                        t.sketch.finish();
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|t, _, _, cx| {
                    t.sketch.finish();
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|t, _, _, cx| {
                    t.sketch.finish();
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, w, _| {
                        bounds_cell.set(Some(bounds));
                        for stroke in &strokes {
                            if stroke.points.is_empty() {
                                continue;
                            }
                            if stroke.points.len() == 1 {
                                let (px_x, px_y) = stroke.points[0];
                                let r = stroke.width * 0.5;
                                w.paint_quad(
                                    gpui::fill(
                                        Bounds::new(
                                            point(
                                                bounds.left() + px(px_x - r),
                                                bounds.top() + px(px_y - r),
                                            ),
                                            size(px(stroke.width), px(stroke.width)),
                                        ),
                                        rgb(stroke.color),
                                    )
                                    .corner_radii(px(r)),
                                );
                                continue;
                            }
                            let mut builder = PathBuilder::stroke(px(stroke.width));
                            let (sx, sy) = stroke.points[0];
                            builder.move_to(point(bounds.left() + px(sx), bounds.top() + px(sy)));
                            for &(x, y) in &stroke.points[1..] {
                                builder.line_to(point(bounds.left() + px(x), bounds.top() + px(y)));
                            }
                            if let Ok(path) = builder.build() {
                                w.paint_path(path, rgb(stroke.color));
                            }
                        }
                    },
                )
                .size_full(),
            );

        let has_strokes = !self.sketch.strokes.is_empty();
        col()
            .w_full()
            .gap(px(10.))
            .child(toolbar)
            .child(pad)
            .child(
                row()
                    .w_full()
                    .justify_end()
                    .gap(px(8.))
                    .child(pill(
                        "sketch-cancel",
                        tr("Отмена"),
                        false,
                        c,
                        cx,
                        |t, w, cx| t.dismiss(w, cx),
                    ))
                    .child(
                        pill(
                            "sketch-attach",
                            tr("Прикрепить эскиз"),
                            true,
                            c,
                            cx,
                            |t, w, cx| {
                                let light = t.prefs().light;
                                if let Some(path) = t.sketch.export_png(light) {
                                    t.attach(&[path]);
                                    t.sketch.reset();
                                    t.dismiss(w, cx);
                                }
                            },
                        )
                        .opacity(if has_strokes { 1. } else { 0.45 }),
                    ),
            )
    }
}
