use super::*;
use crate::{
    hud::{
        HudReader, IMAGE_MODEL_SLUG, ModelRates, PricingConfig, PricingMode, Totals, format_rate,
    },
    transport::{self, Profile},
};
use std::{cell::Cell, rc::Rc};

const HOME: &str = r"D:\.codex";

pub(super) struct Hud {
    pub(super) reader: HudReader,
    anchor: Rc<Cell<Option<Bounds<Pixels>>>>,
    card_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pinned: bool,
    pinned_pos: Option<(f32, f32)>,
    drag_grab: Option<(f32, f32)>,
    drag_size: Option<(f32, f32)>,
    drag_next_pos: Option<(f32, f32)>,
    drag_frame_pending: bool,
    hover: [bool; 2],
    close: Option<Task<()>>,
    model_hover: Option<String>,
    solver: Option<&'static str>,
    task: Entity<InputState>,
    verify: Entity<InputState>,
    pub(super) price_model: String,
    pub(super) price_in: Entity<InputState>,
    pub(super) price_out: Entity<InputState>,
    pub(super) price_cache_read: Entity<InputState>,
    pub(super) price_cache_write: Entity<InputState>,
    pub(super) price_image: Entity<InputState>,
    proxy_busy: bool,
}

fn clamp_hud_pos(x: f32, y: f32, vw: f32, vh: f32, card_w: f32, card_h: f32) -> (f32, f32) {
    let max_x = (vw - card_w - 8.).max(8.);
    let max_y = (vh - card_h - 8.).max(8.);
    (x.clamp(8., max_x).round(), y.clamp(8., max_y).round())
}

fn initial_pinned_pos(saved_pinned: bool, saved_pos: Option<(f32, f32)>) -> Option<(f32, f32)> {
    if saved_pinned {
        saved_pos.filter(|(x, y)| x.is_finite() && y.is_finite())
    } else {
        None
    }
}

impl Hud {
    pub(super) fn new(
        w: &mut Win,
        cx: &mut Cx,
        pricing: &PricingConfig,
        active_model: &str,
        saved_pinned: bool,
        saved_pos: Option<(f32, f32)>,
    ) -> Self {
        let initial_model = if !active_model.trim().is_empty() {
            active_model.trim().to_ascii_lowercase()
        } else {
            "gpt-6.2-sol".to_owned()
        };
        let r = pricing.rates_for(&initial_model).unwrap_or_default();
        let img_rate = pricing.effective_image_rate();
        // Keep saved coordinates unclamped until explicit drag/reset so
        // pre-maximize startup sizes never overwrite the user's saved position.
        let pinned_pos = initial_pinned_pos(saved_pinned, saved_pos);
        Self {
            reader: HudReader::spawn(transport::codex_home(), || {
                let proxy = transport::proxy_json("/stats", Duration::from_millis(200))
                    .ok()
                    .and_then(|value| serde_json::from_value(value).ok());
                (proxy, proxy_pid().is_file())
            }),
            anchor: Default::default(),
            card_bounds: Default::default(),
            pinned: saved_pinned,
            pinned_pos,
            drag_grab: None,
            drag_size: None,
            drag_next_pos: None,
            drag_frame_pending: false,
            hover: [false; 2],
            close: None,
            model_hover: None,
            solver: None,
            task: cx.new(|cx| InputState::new(w, cx).placeholder(tr("Задача"))),
            verify: cx.new(|cx| InputState::new(w, cx).placeholder(tr("Команда проверки"))),
            price_model: initial_model,
            price_in: cx.new(|cx| {
                let mut s = InputState::new(w, cx).placeholder("0.064");
                s.set_value(format_rate(r.input), w, cx);
                s
            }),
            price_out: cx.new(|cx| {
                let mut s = InputState::new(w, cx).placeholder("0.32");
                s.set_value(format_rate(r.output), w, cx);
                s
            }),
            price_cache_read: cx.new(|cx| {
                let mut s = InputState::new(w, cx).placeholder("0.0064");
                s.set_value(format_rate(r.cache_read), w, cx);
                s
            }),
            price_cache_write: cx.new(|cx| {
                let mut s = InputState::new(w, cx).placeholder("0.064");
                s.set_value(format_rate(r.cache_write), w, cx);
                s
            }),
            price_image: cx.new(|cx| {
                let mut s = InputState::new(w, cx).placeholder("0.0529");
                s.set_value(format_rate(img_rate), w, cx);
                s
            }),
            proxy_busy: false,
        }
    }
    pub(super) fn open(&self) -> bool {
        self.pinned || self.hover.iter().any(|v| *v) || self.close.is_some()
    }
    pub(super) fn is_dragging(&self) -> bool {
        self.drag_grab.is_some()
    }
    pub(super) fn modal_open(&self) -> bool {
        self.solver.is_some()
    }
    #[cfg(debug_assertions)]
    pub(super) fn test_state(&self) -> (Option<Bounds<Pixels>>, bool, bool) {
        (self.anchor.get(), self.open(), self.pinned)
    }
}

impl Desktop {
    fn hud_hover(&mut self, source: usize, inside: bool, cx: &mut Cx) {
        if self.hud.is_dragging() {
            return;
        }
        if self.hud.hover[source] == inside && self.hud.close.is_none() {
            return;
        }
        self.hud.hover[source] = inside;
        if source == 1 && !inside {
            self.hud.model_hover = None;
        }
        self.hud.close = None;
        if !inside && !self.hud.open() {
            self.hud.close = Some(cx.spawn(async move |weak, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                let _ = weak.update(cx, |this, cx| {
                    this.hud.close = None;
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }
    fn save_hud_state(&mut self) {
        if self.session.prefs.hud_pinned != self.hud.pinned
            || self.session.prefs.hud_pos != self.hud.pinned_pos
        {
            self.session.prefs.hud_pinned = self.hud.pinned;
            self.session.prefs.hud_pos = self.hud.pinned_pos;
            self.session.save();
        }
    }
    pub(super) fn hud_pin(&mut self, cx: &mut Cx) {
        self.hud.close = None;
        self.hud.pinned = !self.hud.pinned;
        if !self.hud.pinned {
            self.hud.pinned_pos = None;
            self.hud.drag_grab = None;
            self.hud.drag_size = None;
            self.hud.drag_next_pos = None;
            self.hud.drag_frame_pending = false;
        }
        self.save_hud_state();
        cx.notify();
    }
    pub(super) fn hud_reset_pos(&mut self, cx: &mut Cx) {
        let had_pos = self.hud.pinned_pos.is_some();
        self.hud.pinned_pos = None;
        self.hud.drag_grab = None;
        self.hud.drag_size = None;
        self.hud.drag_next_pos = None;
        self.hud.drag_frame_pending = false;
        if had_pos || self.session.prefs.hud_pos.is_some() {
            self.save_hud_state();
        }
        cx.notify();
    }
    pub(super) fn hud_drag_move(&mut self, pos: Point<Pixels>, w: &mut Win, cx: &mut Cx) {
        let Some((gx, gy)) = self.hud.drag_grab else {
            return;
        };
        let vw = f32::from(w.viewport_size().width);
        let vh = f32::from(w.viewport_size().height);
        let width = (vw - 16.).clamp(236., 296.);
        let (cw, ch) = self
            .hud
            .drag_size
            .map(|(_, h)| (width, h))
            .or_else(|| {
                self.hud
                    .card_bounds
                    .get()
                    .map(|b| (width, f32::from(b.size.height)))
            })
            .unwrap_or((width, 180.));
        let (nx, ny) = clamp_hud_pos(f32::from(pos.x) - gx, f32::from(pos.y) - gy, vw, vh, cw, ch);
        if self.hud.pinned_pos == Some((nx, ny)) {
            return;
        }
        self.hud.pinned_pos = Some((nx, ny));
        self.hud.drag_next_pos = None;
        self.hud.drag_frame_pending = false;
        cx.notify();
    }
    pub(super) fn hud_drag_end(&mut self, cx: &mut Cx) {
        let mut changed = self.hud.drag_grab.take().is_some();
        self.hud.drag_size = None;
        self.hud.drag_frame_pending = false;
        if let Some(next) = self.hud.drag_next_pos.take()
            && self.hud.pinned_pos != Some(next)
        {
            self.hud.pinned_pos = Some(next);
            changed = true;
        }
        if changed {
            self.save_hud_state();
            cx.notify();
        }
    }
    pub(super) fn dismiss_hud_solver(&mut self, w: &mut Win, cx: &mut Cx) {
        self.hud.solver = None;
        self.focus_editor(w, cx);
        cx.notify();
    }
    pub(super) fn hud_context(&self) -> (u64, u64, u32) {
        let used = if self.chat().usage.1 == 0 {
            self.hud.reader.context_tokens()
        } else {
            self.chat().usage.0
        };
        let limit = if self.session.profile() == Profile::Broke {
            133_000
        } else {
            271_000
        };
        let color = if used >= 250_000 {
            0xef4444
        } else if used >= 180_000 {
            0xf59e0b
        } else {
            0xc4c4cc
        };
        (used, limit, color)
    }
    pub(super) fn hud_indicator(&self, cx: &mut Cx) -> Tile {
        self.hud.reader.set_thread(Some(&self.session.active));
        let (_, _, accent) = self.hud_context();
        let anchor = self.hud.anchor.clone();
        let animated = self.motion.context_percent;
        tile("megabuild-hud", cx, |t, _, cx| t.hud_pin(cx))
            .size(px(22.))
            .aria_label(tr("Контекст · Ctrl+I"))
            .aria_expanded(self.hud.open())
            .relative()
            .flex_shrink_0()
            .on_hover(cx.listener(|t, inside: &bool, _, cx| t.hud_hover(0, *inside, cx)))
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, w, _| {
                        anchor.set(Some(b));
                        let center = b.center();
                        let stroke = (4.95, 2.1);
                        super::usage::arc(w, center, stroke, 0., 360., 0x4a494a, 255);
                        super::usage::arc(w, center, stroke, 0., animated * 360., accent, 255);
                    },
                )
                .absolute()
                .size_full(),
            )
    }

    pub(super) fn render_hud(&self, w: &Win, cx: &mut Cx) -> Option<Deferred> {
        if !self.hud.open() || self.hud.modal_open() || self.menu.is_some() || self.modal.is_some()
        {
            return None;
        }
        let anchor = self.hud.anchor.get()?;
        let width = (f32::from(w.viewport_size().width) - 16.).clamp(236., 296.);
        let snap = self.hud.reader.snapshot();
        let (used, limit, color) = self.hud_context();
        let ticks = if self.session.profile() == Profile::Broke {
            [110. / 133., 1.]
        } else {
            [210. / 271., 247. / 271.]
        };
        let (day, session) = (&snap.today, &snap.session);
        let pricing = &self.prefs().hud_pricing;
        let (day_cost, day_unpriced) = day.effective_cost(pricing);
        let (session_cost, _) = session.effective_cost(pricing);
        let tariff_label = pricing
            .rates_for(&self.chat().info.model)
            .map(ModelRates::format_slash)
            .unwrap_or_else(|| "—".to_owned());
        let online = self.session.proxy_connected();
        let (proxy_online, can_toggle_proxy) = self.hud_proxy_state();
        let proxy_tip = if !can_toggle_proxy {
            if proxy_online {
                tr("Прокси v2.2 · Вкл")
            } else {
                tr("Прокси v2.2 · подключение…")
            }
        } else {
            tr("Переключить прокси")
        };
        let runway = if day_cost > 0. && day_unpriced == 0 {
            format!("{:.0} {}", 20. / day_cost, tr("дн. на $20"))
        } else {
            format!("— {}", tr("дн. на $20"))
        };
        let segments = model_segments(day, day_cost, pricing);
        let focused = segments
            .iter()
            .find(|segment| self.hud.model_hover.as_deref() == Some(segment.name));
        let c = Colors::new(false);
        let muted = rgb(c.muted);
        let meta = if day.images > 0 {
            format!(
                "{runway} · {} {} · >272K: {} · {} {}",
                day.requests,
                tr("запр."),
                day.long_hits,
                day.images,
                tr("изобр.")
            )
        } else {
            format!(
                "{runway} · {} {} · >272K: {}",
                day.requests,
                tr("запр."),
                day.long_hits
            )
        };
        let format_segment_summary = |segment: &ModelSegment<'_>| -> (String, Option<String>) {
            let head = if segment.images > 0 && segment.cache_write == 0 && segment.name == IMAGE_MODEL_SLUG {
                format!(
                    "{} · {} {} · ${:.4} ({:.0}%)",
                    segment.name,
                    segment.images,
                    tr("изобр."),
                    segment.cost,
                    segment.share * 100.
                )
            } else {
                format!(
                    "{} · {} {} · ${:.4} ({:.0}%)",
                    segment.name,
                    segment.requests,
                    tr("запр."),
                    segment.cost,
                    segment.share * 100.
                )
            };
            let mut extras = Vec::new();
            if segment.cache_write > 0 {
                extras.push(format!(
                    "{}: {}",
                    tr("Запись в кэш"),
                    crate::hud::format_tokens(segment.cache_write)
                ));
            }
            if segment.images > 0 && segment.name != IMAGE_MODEL_SLUG {
                extras.push(format!("{} {}", segment.images, tr("изобр.")));
            }
            let detail = (!extras.is_empty()).then(|| extras.join(" · "));
            (head, detail)
        };
        let (info, info_detail) = focused.map_or_else(
            || {
                let text = if segments.is_empty() {
                    tr("Сегодня запросов ещё нет").to_owned()
                } else {
                    format!(
                        "{} · {}",
                        tr("Наведите на сегмент"),
                        crate::i18n::model_count(segments.len())
                    )
                };
                (text, None)
            },
            format_segment_summary,
        );
        let chart = row()
            .w_full()
            .h(px(10.))
            .gap(px(1.))
            .flex_shrink_0()
            .when(segments.is_empty(), |s| s.rounded(px(4.)).bg(rgb(0x2c2b2c)))
            .children(segments.iter().map(|segment| {
                let name = segment.name.to_owned();
                let color = model_color(segment.name);
                let (seg_head, seg_detail) = format_segment_summary(segment);
                let mut tip = seg_head;
                if segment.images > 0 && segment.name == IMAGE_MODEL_SLUG {
                    // image count already in seg_head
                } else if let Some(d) = seg_detail {
                    tip = format!("{tip} · {d}");
                }
                div()
                    .id(SharedString::from(format!("hud-model/{name}")))
                    .h_full()
                    .min_w(px(3.))
                    .flex_basis(px(0.))
                    .flex_grow(segment.share as f32)
                    .rounded(px(4.))
                    .bg(rgb(color))
                    .when(!self.hud.is_dragging(), |s| {
                        s.hover(move |h| h.bg(rgb(color + 0x202020)))
                            .tooltip_show_delay(std::time::Duration::from_millis(200))
                            .tooltip(move |w, cx| fast_tooltip(tip.clone(), Some(340.), c, c.bg == 0xffffff, w, cx))
                    })
                    .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                        if t.hud.is_dragging() {
                            return;
                        }
                        if *inside {
                            t.hud.model_hover = Some(name.clone());
                        } else if t.hud.model_hover.as_deref() == Some(name.as_str()) {
                            t.hud.model_hover = None;
                        }
                        cx.notify();
                    }))
            }));
        let card_bounds = self.hud.card_bounds.clone();
        let pinned = self.hud.pinned;
        let dragging = self.hud.drag_grab.is_some();
        let panel = col()
            .id("megabuild-hud-card")
            .relative()
            .w(px(width))
            .occlude()
            .p(px(10.))
            .gap(px(6.))
            .rounded(px(12.))
            .border_1()
            .border_color(c.pop_border_rgba())
            .bg(c.pop_bg())
            .when(!dragging, |s| s.backdrop_blur(px(8.)))
            .text_color(rgb(c.fg))
            .text_size(px(11.5))
            .line_height(px(15.))
            .shadow_lg()
            .when(pinned, |s| {
                s.cursor(if dragging {
                    CursorStyle::ClosedHand
                } else {
                    CursorStyle::OpenHand
                })
                .on_mouse_move(cx.listener(|t, e: &MouseMoveEvent, w, cx| {
                    if t.hud.is_dragging() {
                        if e.pressed_button == Some(MouseButton::Left) {
                            t.hud_drag_move(e.position, w, cx);
                        } else {
                            t.hud_drag_end(cx);
                        }
                        cx.stop_propagation();
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|t, _, _, cx| {
                        if t.hud.is_dragging() {
                            t.hud_drag_end(cx);
                            cx.stop_propagation();
                        }
                    }),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|t, e: &MouseDownEvent, _, cx| {
                        if t.hud.pinned
                            && let Some(b) = t.hud.card_bounds.get()
                        {
                            let gx = f32::from(e.position.x - b.left());
                            let gy = f32::from(e.position.y - b.top());
                            t.hud.drag_grab = Some((gx, gy));
                            t.hud.drag_size = Some((f32::from(b.size.width), f32::from(b.size.height)));
                            t.hud.drag_next_pos = None;
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }),
                )
            })
            .child(
                canvas(|_, _, _| (), move |b, _, _, _| card_bounds.set(Some(b)))
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .on_hover(cx.listener(|t, inside: &bool, _, cx| t.hud_hover(1, *inside, cx)))
            .child(
                col()
                    .gap(px(4.))
                    .child(
                        row()
                            .w_full()
                            .min_h(px(22.))
                            .items_center()
                            .justify_between()
                            .gap(px(6.))
                            .when(pinned, |s| {
                                s.cursor(if dragging {
                                    CursorStyle::ClosedHand
                                } else {
                                    CursorStyle::OpenHand
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|t, e: &MouseDownEvent, _, cx| {
                                        if !t.hud.pinned {
                                            return;
                                        }
                                        if e.click_count >= 2 {
                                            cx.stop_propagation();
                                            t.hud_reset_pos(cx);
                                            return;
                                        }
                                        if let Some(b) = t.hud.card_bounds.get() {
                                            let gx = f32::from(e.position.x - b.left());
                                            let gy = f32::from(e.position.y - b.top());
                                            t.hud.drag_grab = Some((gx, gy));
                                            t.hud.drag_size = Some((f32::from(b.size.width), f32::from(b.size.height)));
                                            t.hud.drag_next_pos = None;
                                            cx.stop_propagation();
                                            cx.notify();
                                        }
                                    }),
                                )
                            })
                            .child(
                                row()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap(px(5.))
                                    .when(pinned, |s| s.child(icon("grip-vertical", 12., c.muted)))
                                    .child(format!(
                                        "{} {}K / {}K",
                                        tr("Контекст"),
                                        used / 1000,
                                        limit / 1000
                                    )),
                            )
                            .when(pinned, |s| {
                                s.child(
                                    tile("hud-unpin", cx, |t, _, cx| t.hud_pin(cx))
                                        .size(px(18.))
                                        .flex_shrink_0()
                                        .cursor_pointer()
                                        .justify_center()
                                        .rounded(px(4.))
                                        .hover(|h| h.bg(rgba(0xffffff1a)))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .child(icon("pin", 11., c.muted)),
                                )
                            }),
                    )
                    .child(bar(used as f64 / limit as f64, color, &ticks))
                    .child(
                        row()
                            .justify_between()
                            .gap(px(3.))
                            .text_size(px(10.))
                            .text_color(muted)
                            .child(format!(
                                "{}: {} {} · {} {}",
                                tr("Кэш"),
                                tr("сессия"),
                                cache(session),
                                tr("сегодня"),
                                cache(day)
                            ))
                            .child(
                                tile("hud-toggle-proxy", cx, move |t, w, cx| {
                                    if can_toggle_proxy {
                                        t.toggle_hud_proxy(proxy_online, w, cx);
                                    }
                                })
                                .px(px(4.))
                                .rounded(px(3.))
                                .bg(rgb(c.raised))
                                .text_color(if online { rgb(0x86cfa0) } else { muted })
                                .when(!can_toggle_proxy, |s| s.cursor_default().opacity(0.75))
                                .when(can_toggle_proxy, |s| {
                                    s.cursor_pointer().hover(|h| h.bg(rgba(0xffffff22)))
                                })
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .tooltip_show_delay(std::time::Duration::from_millis(200))
                                .tooltip(move |w, cx| fast_tooltip(proxy_tip, Some(340.), c, c.bg == 0xffffff, w, cx))
                                .child(if online {
                                    tr("Прокси ON")
                                } else {
                                    tr("Прокси OFF")
                                }),
                            ),
                    ),
            )
            .child(rule())
            .child(
                col()
                    .gap(px(3.))
                    .child(
                        row()
                            .justify_between()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{} ${:.4}", tr("Сегодня"), day_cost))
                            .child(format!("{} ${:.4}", tr("Сессия"), session_cost)),
                    )
                    .child(label(meta).text_color(muted).text_size(px(10.5)))
                    .child(
                        tile("hud-open-usage", cx, |t, w, cx| {
                            t.hud.hover = [false; 2];
                            t.hud.close = None;
                            t.show_modal(Modal::Settings, w, cx);
                            t.select_page(settings::Page::Usage, cx);
                        })
                        .self_start()
                        .max_w_full()
                        .px(px(3.))
                        .mx(px(-3.))
                        .rounded(px(3.))
                        .text_color(muted)
                        .text_size(px(10.))
                        .cursor_pointer()
                        .hover(move |s| s.bg(rgba(0xffffff14)).text_color(rgb(c.fg)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
.tooltip(move |w, cx| fast_tooltip(tr("Открыть настройки прайсинга"), None, c, c.bg == 0xffffff, w, cx))
                        .child(label(tariff_label)),
                    )
                    .when(day_unpriced > 0, |s| {
                        s.child(
                            label(format!("{} · {}", tr("Без тарифа"), day_unpriced))
                                .text_color(rgb(0xf59e0b)),
                        )
                    })
                    .when(!snap.warning.is_empty(), |s| {
                        s.child(
                            label(crate::i18n::current().diagnostic(&snap.warning))
                                .text_color(rgb(0xf59e0b)),
                        )
                    }),
            )
            .child(rule())
            .child(
                col()
                    .gap(px(4.))
                    .child(chart)
                    .child(label(info).text_size(px(10.5)).text_color(muted))
                    .when_some(info_detail, |s, detail| {
                        s.child(label(detail).text_size(px(10.)).text_color(muted))
                    }),
            );
        let panel = if self.motion.reduced || self.hud.pinned_pos.is_some() {
            panel.into_any_element()
        } else {
            panel
                .with_animation(
                    "megabuild-hud-enter",
                    Animation::new(Duration::from_millis(150))
                        .with_easing(crate::motion::bezier_enter),
                    |element, delta| element.relative().top(px(5. * (1. - delta))).opacity(delta),
                )
                .into_any_element()
        };
        if let Some((px_x, px_y)) = self.hud.pinned.then_some(self.hud.pinned_pos).flatten() {
            let vw = f32::from(w.viewport_size().width);
            let vh = f32::from(w.viewport_size().height);
            let (_, ch) = self
                .hud
                .drag_size
                .or_else(|| {
                    self.hud
                        .card_bounds
                        .get()
                        .map(|b| (f32::from(b.size.width), f32::from(b.size.height)))
                })
                .unwrap_or((width, 180.));
            let (x, y) = clamp_hud_pos(px_x, px_y, vw, vh, width, ch);
            return Some(deferred(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .position(point(px(x), px(y)))
                    .child(panel),
            ));
        }
        Some(deferred(
            anchored()
                .anchor(Anchor::BottomCenter)
                .position(point(anchor.center().x, anchor.top() - px(4.)))
                .snap_to_window_with_margin(px(8.))
                .child(panel),
        ))
    }

    pub(super) fn choose_megabuild_profile(&mut self, profile: Profile, w: &mut Win, cx: &mut Cx) {
        if self.session.chats.values().any(Chat::busy) {
            self.notify_success(tr("Дождитесь завершения активного запроса."), cx);
        } else if let Some(feed) = self.session.set_profile(profile) {
            self.alerts = Default::default();
            self.listen(feed, w, cx);
        }
    }

    pub(super) fn set_hud_pricing_mode(
        &mut self,
        mode: PricingMode,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        if self.session.prefs.hud_pricing.mode == mode {
            return;
        }
        self.session.prefs.hud_pricing.mode = mode;
        let model = self.hud.price_model.clone();
        self.select_hud_pricing_model(&model, w, cx);
        self.session.save();
    }
    pub(super) fn select_hud_pricing_model(&mut self, model: &str, w: &mut Win, cx: &mut Cx) {
        let slug = model.trim().to_ascii_lowercase();
        let r = self
            .session
            .prefs
            .hud_pricing
            .rates_for(&slug)
            .unwrap_or_default();
        let img_rate = self.session.prefs.hud_pricing.effective_image_rate();
        self.hud.price_model = slug;
        self.hud
            .price_in
            .update(cx, |s, c| s.set_value(format_rate(r.input), w, c));
        self.hud
            .price_out
            .update(cx, |s, c| s.set_value(format_rate(r.output), w, c));
        self.hud
            .price_cache_read
            .update(cx, |s, c| s.set_value(format_rate(r.cache_read), w, c));
        self.hud
            .price_cache_write
            .update(cx, |s, c| s.set_value(format_rate(r.cache_write), w, c));
        self.hud
            .price_image
            .update(cx, |s, c| s.set_value(format_rate(img_rate), w, c));
        cx.notify();
    }
    pub(super) fn apply_hud_pricing(&mut self, cx: &mut Cx) {
        let parse = |s: &str, fallback: f64| -> f64 {
            let norm = s.trim().replace(',', ".");
            norm.parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(fallback)
        };
        let model = self.hud.price_model.clone();
        let cur = self
            .session
            .prefs
            .hud_pricing
            .rates_for(&model)
            .unwrap_or_default();
        let next = ModelRates::new(
            parse(&self.hud.price_in.read(cx).value(), cur.input),
            parse(&self.hud.price_out.read(cx).value(), cur.output),
            parse(&self.hud.price_cache_read.read(cx).value(), cur.cache_read),
            parse(&self.hud.price_cache_write.read(cx).value(), cur.cache_write),
        );
        let cur_img = self.session.prefs.hud_pricing.effective_image_rate();
        let next_img = parse(&self.hud.price_image.read(cx).value(), cur_img);
        self.session.prefs.hud_pricing.set_override(&model, next);
        self.session.prefs.hud_pricing.set_image_rate(next_img);
        self.session.save();
        cx.notify();
    }
    pub(super) fn reset_hud_pricing_model(&mut self, w: &mut Win, cx: &mut Cx) {
        let model = self.hud.price_model.clone();
        self.session.prefs.hud_pricing.reset_model(&model);
        self.select_hud_pricing_model(&model, w, cx);
        self.session.save();
    }
    pub(super) fn reset_all_hud_pricing(&mut self, w: &mut Win, cx: &mut Cx) {
        let mode = self.session.prefs.hud_pricing.mode;
        self.session.prefs.hud_pricing = PricingConfig {
            mode,
            ..PricingConfig::default()
        };
        let model = self.hud.price_model.clone();
        self.select_hud_pricing_model(&model, w, cx);
        self.session.save();
    }
    pub(super) fn hud_proxy_state(&self) -> (bool, bool) {
        let snap = self.hud.reader.snapshot();
        let online = snap.proxy.is_some();
        (
            online,
            !self.hud.proxy_busy && (!online || snap.proxy_owned),
        )
    }

    pub(super) fn localize_solver(&mut self, w: &mut Win, cx: &mut Cx) {
        self.hud
            .task
            .update(cx, |input, cx| input.set_placeholder(tr("Задача"), w, cx));
        self.hud.verify.update(cx, |input, cx| {
            input.set_placeholder(tr("Команда проверки"), w, cx)
        });
    }

    pub(super) fn toggle_hud_proxy(&mut self, online: bool, w: &mut Win, cx: &mut Cx) {
        if self.hud.proxy_busy {
            return;
        }
        self.hud.proxy_busy = true;
        let work = cx.background_spawn(async move {
            change_proxy(online)?;
            let deadline = std::time::Instant::now() + Duration::from_secs(4);
            loop {
                if transport::proxy_json("/health", Duration::from_millis(180)).is_ok() != online {
                    return Ok(());
                }
                anyhow::ensure!(
                    std::time::Instant::now() < deadline,
                    tr("Прокси не сменил состояние")
                );
                std::thread::sleep(Duration::from_millis(140));
            }
        });
        cx.spawn_in(w, async move |weak, cx| {
            let result: anyhow::Result<()> = work.await;
            let _ = weak.update_in(cx, |t, w, cx| {
                t.hud.proxy_busy = false;
                if let Err(err) = result {
                    t.notify_success(format!("{} · {err}", tr("Прокси")), cx);
                } else if !t.chat().busy() {
                    t.reconnect(w, cx);
                } else {
                    t.notify_success(
                        tr("Прокси переключён. Переподключитесь после завершения запроса."),
                        cx,
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn open_hud_solver(&mut self, mode: &'static str, w: &mut Win, cx: &mut Cx) {
        self.hud.hover = [false; 2];
        self.hud.close = None;
        self.hud.solver = Some(mode);
        self.hud.task.update(cx, |i, cx| i.focus(w, cx));
        cx.notify();
    }
    pub(super) fn render_hud_solver(&self, cx: &mut Cx) -> Option<impl IntoElement> {
        let mode = self.hud.solver?;
        let c = self.colors();
        Some(
            row()
                .absolute()
                .inset_0()
                .justify_center()
                .occlude()
                .bg(rgba(0x00000088))
                .child(
                    col()
                        .w(px(392.))
                        .max_w_full()
                        .p(px(16.))
                        .gap(px(10.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(c.pop_border_rgba())
                        .bg(c.pop_bg())
                        .text_color(rgb(c.fg))
                        .child(
                            div()
                                .font_weight(FontWeight(650.))
                                .child(if mode == "cascade" {
                                    "Cascade"
                                } else {
                                    "Best-of-3"
                                }),
                        )
                        .child(label(tr("Задача")))
                        .child(Input::new(&self.hud.task))
                        .child(label(tr("Команда проверки")))
                        .child(Input::new(&self.hud.verify))
                        .child(
                            row()
                                .justify_end()
                                .gap(px(8.))
                                .child(hud_button(
                                    "solver-cancel",
                                    tr("Отмена"),
                                    false,
                                    cx,
                                    |t, w, cx| t.dismiss_hud_solver(w, cx),
                                ))
                                .child(hud_button(
                                    "solver-run",
                                    tr("Запустить"),
                                    true,
                                    cx,
                                    move |t, w, cx| {
                                        let task = t.hud.task.read(cx).value().to_string();
                                        let verify = t.hud.verify.read(cx).value().to_string();
                                        let cwd = t.chat().info.cwd.clone();
                                        let work = cx.background_spawn(async move {
                                            launch_solver(mode, &task, &verify, &cwd)
                                        });
                                        cx.spawn_in(w, async move |weak, cx| {
                                            let result = work.await;
                                            let _ = weak.update_in(cx, |t, w, cx| match result {
                                                Ok(()) => t.dismiss_hud_solver(w, cx),
                                                Err(e) => t.notify_success(e.to_string(), cx),
                                            });
                                        })
                                        .detach();
                                    },
                                )),
                        ),
                ),
        )
    }
}

struct ModelSegment<'a> {
    name: &'a str,
    requests: u64,
    cache_write: u64,
    images: u64,
    cost: f64,
    share: f64,
}

fn model_segments<'a>(
    day: &'a Totals,
    day_cost: f64,
    pricing: &PricingConfig,
) -> Vec<ModelSegment<'a>> {
    let mut segments: Vec<_> = day
        .models
        .iter()
        .filter(|(_, model)| model.requests > 0)
        .map(|(name, model)| {
            let cost = model.cost_with(name, pricing).unwrap_or(0.);
            ModelSegment {
                name,
                requests: model.requests,
                cache_write: model.cache_write_tokens(),
                images: 0,
                cost,
                share: if day_cost > 0. {
                    cost
                } else {
                    model.requests as f64
                },
            }
        })
        .collect();
    if day.images > 0 {
        let img_cost = day.images as f64 * pricing.effective_image_rate();
        segments.push(ModelSegment {
            name: IMAGE_MODEL_SLUG,
            requests: day.images,
            cache_write: 0,
            images: day.images,
            cost: img_cost,
            share: if day_cost > 0. {
                img_cost
            } else {
                day.images as f64
            },
        });
    }
    let total: f64 = segments.iter().map(|s| s.share).sum();
    if total > 0. {
        for segment in &mut segments {
            segment.share /= total;
        }
    }
    segments.sort_by(|a, b| b.share.total_cmp(&a.share).then_with(|| a.name.cmp(b.name)));
    segments
}

fn model_color(name: &str) -> u32 {
    match name {
        "gpt-6.2-sol" => 0x7766aa,
        "gpt-6.1-sol" => 0x9b78a5,
        "gpt-6-luna" => 0x4d9085,
        "gpt-6.1-terra" => 0x54789f,
        "gpt-6.3-astra" => 0xb18a54,
        "gpt-image-2" => 0xc084fc,
        "codex-auto-review" => 0x9b6566,
        _ => 0x71717d,
    }
}

fn cache(total: &Totals) -> String {
    if total.input == 0 {
        "—".into()
    } else {
        format!("{:.1}%", total.cache_rate() * 100.)
    }
}
fn rule() -> Div {
    div().h(px(1.)).w_full().flex_shrink_0().bg(rgb(0x3a393a))
}
fn bar(ratio: f64, color: u32, ticks: &[f64]) -> Div {
    div()
        .relative()
        .w_full()
        .h(px(6.))
        .flex_shrink_0()
        .rounded_full()
        .overflow_hidden()
        .bg(rgb(0x3a393a))
        .child(
            div()
                .h_full()
                .w(relative(ratio.clamp(0., 1.) as f32))
                .rounded_full()
                .bg(rgb(color)),
        )
        .children(ticks.iter().map(|p| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w(px(1.))
                .left(relative((*p as f32).min(0.996)))
                .bg(rgb(0x696869))
        }))
}
fn hud_button(
    id: impl Into<ElementId>,
    name: &'static str,
    selected: bool,
    cx: &mut Cx,
    click: impl Fn(&mut Desktop, &mut Win, &mut Cx) + 'static,
) -> Tile {
    tile(id, cx, click)
        .px(px(8.))
        .h(px(23.))
        .rounded(px(5.))
        .flex_shrink_0()
        .text_size(px(11.))
        .bg(rgb(if selected { 0x3e3d3e } else { 0x232223 }))
        .hover(|s| s.bg(rgb(0x474647)))
        .child(name)
}

fn proxy_pid() -> PathBuf {
    Path::new(transport::DATA).join("hud-relay.pid")
}

fn change_proxy(stop: bool) -> anyhow::Result<()> {
    use std::io::{Read as _, Write as _};
    use std::net::{SocketAddr, TcpStream};
    if stop {
        let record: Value = serde_json::from_slice(&std::fs::read(proxy_pid())?)?;
        let token = record["token"].as_str().filter(|t| {
            t.len() >= 32
                && t.bytes()
                    .all(|x| x.is_ascii_alphanumeric() || x == b'_' || x == b'-')
        });
        let Some(token) = token
            .filter(|_| record["port"].as_u64() == Some(8787) && record["pid"].as_u64().is_some())
        else {
            anyhow::bail!("Неверный PID-файл прокси");
        };
        let addr = SocketAddr::from(([127, 0, 0, 1], 8787));
        let timeout = Duration::from_millis(200);
        let mut socket = TcpStream::connect_timeout(&addr, timeout)?;
        socket.set_read_timeout(Some(timeout))?;
        socket.set_write_timeout(Some(timeout))?;
        write!(
            socket,
            "POST /_shutdown HTTP/1.1\r\nHost: 127.0.0.1:8787\r\nConnection: close\r\nX-Relay-Control: {token}\r\nContent-Length: 0\r\n\r\n"
        )?;
        let mut head = [0; 12];
        socket.read_exact(&mut head)?;
        anyhow::ensure!(&head[9..] == b"200", "Прокси отклонил остановку");
    } else if transport::proxy_json("/health", Duration::from_millis(180)).is_err() {
        let script = Path::new(HOME).join("tools/relay_proxy.py");
        anyhow::ensure!(script.is_file(), "Не найден relay_proxy.py");
        std::fs::create_dir_all(DATA)?;
        let mut child = transport::hidden("python.exe")
            .arg(script)
            .args(["--port", "8787", "--pid-file"])
            .arg(proxy_pid())
            .arg("--log")
            .arg(Path::new(DATA).join("hud-relay.log"))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    Ok(())
}

fn launch_solver(mode: &str, task: &str, verify: &str, cwd: &str) -> anyhow::Result<()> {
    use base64::Engine;
    use std::os::windows::process::CommandExt;
    anyhow::ensure!(
        !task.trim().is_empty() && !verify.trim().is_empty(),
        "Заполните задачу и команду проверки"
    );
    anyhow::ensure!(Path::new(cwd).is_dir(), "Выберите рабочую папку");
    let tool = Path::new(HOME).join("tools/codex-solver.py");
    anyhow::ensure!(tool.is_file(), "Не найден codex-solver.py");
    // Python receives its original argv from Rust. PowerShell displays the result in the same console.
    let code = "Write-Host ('Код завершения: ' + $env:CODEX_SOLVER_EXIT); Read-Host 'Нажмите Enter, чтобы закрыть окно'";
    let launcher = "import os, subprocess, sys\ncode = subprocess.call(sys.argv[1:-1])\nos.environ['CODEX_SOLVER_EXIT'] = str(code)\nsubprocess.call(['powershell.exe','-NoProfile','-EncodedCommand',sys.argv[-1]])";
    let encoded = base64::engine::general_purpose::STANDARD.encode(
        code.encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    std::process::Command::new("python.exe")
        .current_dir(cwd)
        .args(["-c", launcher, "python.exe"])
        .arg(tool)
        .arg(mode)
        .arg(format!("--repo={cwd}"))
        .arg(format!("--task={task}"))
        .arg(format!("--verify={verify}"))
        .arg(encoded)
        .creation_flags(0x0000_0010)
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Totals, model_segments};

    #[test]
    fn segment_weights_follow_cost_or_request_count() {
        use crate::hud::{ModelRates, ModelTotals, PricingConfig};
        let mut pricing = PricingConfig::default();
        pricing.set_override("paid", ModelRates::new(1.0, 0.0, 0.0, 0.0));
        pricing.set_override("free", ModelRates::new(0.0, 0.0, 0.0, 0.0));
        let mut totals = Totals {
            cost: 0.8,
            models: [
                (
                    "paid".into(),
                    ModelTotals {
                        requests: 1,
                        cost: 0.8,
                        normal_uncached: 800_000,
                        ..Default::default()
                    },
                ),
                (
                    "free".into(),
                    ModelTotals {
                        requests: 3,
                        cost: 0.,
                        ..Default::default()
                    },
                ),
                ("empty".into(), ModelTotals::default()),
            ]
            .into(),
            ..Default::default()
        };
        let (day_cost, _) = totals.effective_cost(&pricing);
        let segments = model_segments(&totals, day_cost, &pricing);
        assert_eq!(segments.len(), 2);
        assert_eq!((segments[0].name, segments[0].share), ("paid", 1.));
        assert_eq!(segments[1].share, 0.);
        totals.cost = 0.;
        let paid = totals.models.get_mut("paid").unwrap();
        paid.cost = 0.;
        paid.normal_uncached = 0;
        let segments = model_segments(&totals, 0., &pricing);
        assert_eq!((segments[0].name, segments[0].share), ("free", 0.75));
        assert_eq!(segments[1].share, 0.25);
        assert!(model_segments(&Totals::default(), 0., &pricing).is_empty());
    }

    #[test]
    fn hud_state_round_trips_and_clamps_to_viewport() {
        let old: crate::model::Settings = serde_json::from_str("{}").unwrap();
        assert!(!old.hud_pinned);
        assert_eq!(old.hud_pos, None);
        let saved: crate::model::Settings =
            serde_json::from_str(r#"{"hud_pinned":true,"hud_pos":[9999.4,-20.0]}"#).unwrap();
        assert!(saved.hud_pinned);
        assert_eq!(saved.hud_pos, Some((9999.4, -20.0)));
        assert_eq!(super::clamp_hud_pos(9999.4, -20.0, 1280., 720., 296., 180.), (976., 8.));
        assert_eq!(super::clamp_hud_pos(-50., 2000., 800., 600., 296., 180.), (8., 412.));
        assert_eq!(super::clamp_hud_pos(120., 240., 200., 120., 296., 180.), (8., 8.));
        // Restoring into a smaller initial viewport must preserve saved coords verbatim.
        assert_eq!(
            super::initial_pinned_pos(true, Some((1400., 800.))),
            Some((1400., 800.))
        );
        assert_eq!(
            super::initial_pinned_pos(true, Some((f32::NAN, 12.))),
            None
        );
        assert_eq!(super::initial_pinned_pos(false, Some((100., 200.))), None);
        assert_eq!(
            super::clamp_hud_pos(1400., 800., 900., 600., 296., 180.),
            (596., 412.)
        );
    }
}
