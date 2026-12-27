use super::*;
use std::{cell::Cell, rc::Rc, time::Instant};

#[derive(Default)]
pub(super) struct Picker {
    pub(super) button: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(super) track: Rc<Cell<Option<Bounds<Pixels>>>>,
    opened_anchor: Option<Bounds<Pixels>>,
    models_scroll: ScrollHandle,
    pressed_at: Option<Pixels>,
    drag: Option<f32>,
    hold_started: Option<Instant>,
    hold_progress: f32,
    hold_ready: bool,
    hold_pull: f32,
    thumb_hovered: bool,
    selected: usize,
}

const PERSISTENT_HOLD_MS: f32 = 850.;
const PERSISTENT_PULL_START: f32 = 0.985;
const PERSISTENT_HOLD_ENGAGE: f32 = 0.15;
const PERSISTENT_HOLD_RETREAT: f32 = 0.05;

fn smoothstep01(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Picker {
    pub(super) fn is_dragging(&self) -> bool {
        self.pressed_at.is_some()
    }
    fn moved_enough_to_drag(&self, x: Pixels) -> bool {
        self.pressed_at.is_some_and(|start| {
            self.drag.is_some() || (x - start).abs() >= px(3.)
        })
    }
    pub(super) fn is_holding(&self) -> bool {
        self.hold_started.is_some()
    }
    pub(super) fn hold_ready(&self) -> bool {
        self.hold_ready
    }
    pub(super) fn hold_progress(&self) -> f32 {
        self.hold_progress
    }
    pub(super) fn thumb_expanded(&self) -> bool {
        self.drag.is_some() || self.thumb_hovered
    }
    pub(super) fn clear_hold(&mut self) {
        self.hold_started = None;
        self.hold_progress = 0.;
        self.hold_ready = false;
        self.hold_pull = 0.;
    }
    pub(super) fn tick_hold(&mut self, now: Instant, reduced: bool) -> bool {
        let Some(started) = self.hold_started else {
            return false;
        };
        if self.hold_ready {
            return false;
        }
        let elapsed_ms = now.saturating_duration_since(started).as_secs_f32() * 1000.;
        let next = if reduced {
            1.
        } else {
            smoothstep01(elapsed_ms / PERSISTENT_HOLD_MS)
        };
        self.hold_progress = next;
        if elapsed_ms >= PERSISTENT_HOLD_MS || next >= 1. {
            self.hold_progress = 1.;
            self.hold_ready = true;
            return false;
        }
        true
    }
}

fn name(model: &str) -> &str {
    model.strip_prefix("GPT-").unwrap_or(model)
}

pub(crate) fn is_ultra_effort(effort: &str) -> bool {
    effort == "ultra"
}

pub(crate) fn is_persistent_effort(effort: &str) -> bool {
    effort == "persistent"
}

fn is_purple_effort(effort: &str) -> bool {
    is_ultra_effort(effort) || is_persistent_effort(effort)
}

fn slider_efforts(model: &Model) -> Vec<&String> {
    let std: Vec<&String> = model
        .efforts
        .iter()
        .filter(|e| !is_persistent_effort(e))
        .collect();
    if std.is_empty() {
        model.efforts.iter().collect()
    } else {
        std
    }
}

pub(crate) fn should_show_reset(model: &Model, selected_effort: &str) -> bool {
    !model.default_effort.is_empty() && selected_effort != model.default_effort
}

// 1:1 specs from official Codex Desktop (DesktopReasoning-VE8IAr, Track-eoFI82, ThumbScale-Hvw8Fr, eN=32/28)
const CARD_WIDTH: f32 = 260.;
const SLIDER_HEIGHT: f32 = 32.;
const TRACK_HEIGHT: f32 = 24.;
const TRACK_RADIUS: f32 = TRACK_HEIGHT / 2.;
const THUMB_REST: f32 = 28.;
const THUMB_EXPANDED: f32 = 32.;
const THUMB_INSET: f32 = THUMB_REST / 2.;
const TRACK_PAD_X: f32 = (THUMB_EXPANDED - THUMB_REST) / 2.;
const BLUE_FILL: u32 = 0x0285ff;
const EFFORT_ACCENT_DARK: u32 = 0x99ceff;
const EFFORT_ACCENT_LIGHT: u32 = 0x004f99;
const PURPLE_ULTRA: u32 = 0x924ff7;

fn measure_effort_width(w: &Win, family: &str, text: &str, size_px: f32) -> f32 {
    if text.is_empty() {
        return 0.;
    }
    let run = TextRun {
        len: text.len(),
        font: font(family.to_owned()),
        color: rgb(0xffffff).into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = w.text_system().shape_line(
        SharedString::from(text.to_owned()),
        px(size_px),
        &[run],
        None,
    );
    f32::from(line.width).ceil()
}

/// Soft optical Gaussian blur-dissolve transition matching official
/// `ModelPickerTriggerEffortText-A0zjPh` (`opacity + filter: blur(var(--blur-xs))`, 4px),
/// with `whitespace_nowrap` (never ellipsizing) and zero halo at rest (`t >= 0.999`).
#[allow(clippy::too_many_arguments)]
fn blur_morph_label(
    curr: String,
    curr_color: Rgba,
    prev: Option<String>,
    prev_color: Rgba,
    t: f32,
    size_px: f32,
    line_h: Option<f32>,
    weight: FontWeight,
    centered_w: Option<f32>,
    clip: bool,
    progress_fill: Option<(f32, Rgba)>,
) -> AnyElement {
    let styled = |text: String, color: Rgba, fill: Option<(f32, Rgba)>| {
        let mut el = div()
            .whitespace_nowrap()
            .flex_shrink_0()
            .text_color(color)
            .text_size(px(size_px))
            .font_weight(weight)
            .relative()
            .child(text.clone())
            .when_some(fill, |el, (progress, fill_color)| {
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w(relative(progress.clamp(0., 1.)))
                        .overflow_hidden()
                        .child(
                            div()
                                .whitespace_nowrap()
                                .text_color(fill_color)
                                .child(text),
                        ),
                )
            });
        if let Some(lh) = line_h {
            el = el.line_height(px(lh));
        }
        el
    };
    let t = t.clamp(0., 1.);
    let place = |el: Div, dx: f32, dy: f32, opacity: f32| -> AnyElement {
        if centered_w.is_some() {
            div()
                .absolute()
                .top(px(dy))
                .left(px(dx))
                .right(px(-dx))
                .bottom(px(-dy))
                .flex()
                .items_center()
                .justify_center()
                .opacity(opacity)
                .child(el)
                .into_any_element()
        } else {
            el.absolute()
                .top(px(dy))
                .left(px(dx))
                .opacity(opacity)
                .into_any_element()
        }
    };
    let emit_blurred = |slot: &mut Vec<AnyElement>, text: &str, color: Rgba, vis: f32, blur: f32, fill| {
        if vis <= 0.008 {
            return;
        }
        // 2-ring 8-tap Gaussian blur matching CSS `filter: blur(4px)` (`--blur-xs`).
        // As `blur` rises, attenuate the crisp center copy and spread energy into soft rings.
        if blur > 0.03 {
            let rx_in = 1.55 * blur;
            let ry_in = 0.95 * blur;
            let rx_out = 3.65 * blur;
            let ry_out = 1.95 * blur;
            let in_a = (vis * blur * 0.24).clamp(0., 0.28);
            let out_a = (vis * blur * 0.14).clamp(0., 0.18);
            if in_a > 0.008 {
                for (dx, dy) in [
                    (-rx_in, -ry_in),
                    (rx_in, -ry_in),
                    (-rx_in, ry_in),
                    (rx_in, ry_in),
                ] {
                    slot.push(place(styled(text.to_owned(), color, fill), dx, dy, in_a));
                }
            }
            if out_a > 0.008 {
                for (dx, dy) in [(-rx_out, 0.), (rx_out, 0.), (0., -ry_out), (0., ry_out)] {
                    slot.push(place(styled(text.to_owned(), color, fill), dx, dy, out_a));
                }
            }
        }
        let core_a = (vis * (1. - 0.72 * blur)).clamp(0., 1.);
        if core_a > 0.008 {
            slot.push(place(styled(text.to_owned(), color, fill), 0., 0., core_a));
        }
    };

    let Some(prev_text) = prev.filter(|_| t < 0.999) else {
        if let Some(w) = centered_w {
            return div()
                .w(px(w))
                .h(px(line_h.unwrap_or(size_px * 1.4)))
                .flex()
                .items_center()
                .justify_center()
                .child(styled(curr, curr_color, progress_fill))
                .into_any_element();
        }
        return styled(curr, curr_color, progress_fill).into_any_element();
    };

    let in_vis = t.powf(0.82);
    let out_vis = (1. - t).powf(1.08);
    let in_blur = (1. - t).powf(1.15);
    let out_blur = t.powf(1.15);

    let mut layers = Vec::with_capacity(18);
    emit_blurred(&mut layers, &prev_text, prev_color, out_vis, out_blur, None);
    emit_blurred(&mut layers, &curr, curr_color, in_vis, in_blur, progress_fill);

    if let Some(w) = centered_w {
        div()
            .relative()
            .flex_shrink_0()
            .w(px(w))
            .h(px(line_h.unwrap_or(size_px * 1.4)))
            .when(clip, |s| s.overflow_hidden())
            .children(layers)
            .into_any_element()
    } else {
        div()
            .relative()
            .flex_shrink_0()
            .when(clip, |s| s.overflow_hidden())
            .child(styled(curr, curr_color, progress_fill).opacity(0.))
            .children(layers)
            .into_any_element()
    }
}

fn ratio_at(track: Bounds<Pixels>, x: Pixels) -> f32 {
    let inner_w = (f32::from(track.size.width) - TRACK_PAD_X * 2.).max(THUMB_REST);
    let travel = (inner_w - THUMB_REST).max(1.);
    ((f32::from(x - track.left()) - TRACK_PAD_X - THUMB_INSET) / travel).clamp(0., 1.)
}

fn step_for_ratio(ratio: f32, count: usize) -> usize {
    (ratio.clamp(0., 1.) * count.saturating_sub(1) as f32).round() as usize
}

fn step_at(track: Bounds<Pixels>, x: Pixels, count: usize) -> usize {
    step_for_ratio(ratio_at(track, x), count)
}

impl Desktop {
    pub(super) fn reasoning_button(
        &self,
        model: &str,
        effort: String,
        zoom: f32,
        w: &Win,
        cx: &mut Cx,
    ) -> Tile {
        let c = self.colors();
        let hover_bg = if self.prefs().light { c.hover } else { 0x474647 };
        let anchor = self.reasoning_picker.button.clone();
        let open = matches!(self.menu, Some(Menu::Reasoning | Menu::ReasoningModels));
        let hkey = SharedString::from("reasoning-picker-btn");
        let hcb = hkey.clone();
        let h = if open {
            1.
        } else {
            self.motion.hover_progress(&hkey)
        };
        let pill_bg = animation::fade_rgba(rgb(hover_bg), h);
        let curr_text = if self.motion.effort_label_curr.is_empty() {
            effort
        } else {
            self.motion.effort_label_curr.clone()
        };
        let curr_color = rgb(if self.motion.effort_label_curr_ultra {
            PURPLE_ULTRA
        } else {
            c.muted
        });
        let prev_color = rgb(if self.motion.effort_label_prev_ultra {
            PURPLE_ULTRA
        } else {
            c.muted
        });
        let t = self.motion.effort_label_t.clamp(0., 1.);
        let font_size = 13. * zoom;
        let line_h = (18. * zoom).ceil();
        let animated_w = self
            .motion
            .effort_label_prev
            .as_deref()
            .filter(|_| t < 0.999)
            .map(|prev| {
                let family = self.prefs().fonts.body();
                let prev_w = measure_effort_width(w, &family, prev, font_size);
                let curr_w = measure_effort_width(w, &family, &curr_text, font_size);
                (prev_w + (curr_w - prev_w) * t + 2.).ceil()
            });
        let effort_slot = blur_morph_label(
            curr_text,
            curr_color,
            self.motion.effort_label_prev.clone(),
            prev_color,
            t,
            font_size,
            Some(line_h),
            FontWeight::NORMAL,
            animated_w,
            true,
            None,
        );
        row()
            .id("reasoning-picker")
            .cursor_pointer()
            .overflow_hidden()
            .on_click(cx.listener(|this, e: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.click_xy = (e.position().x.into(), e.position().y.into());
                this.reasoning_picker.pressed_at = None;
                this.reasoning_picker.drag = None;
                this.reasoning_picker.thumb_hovered = false;
                if matches!(this.menu, Some(Menu::Reasoning | Menu::ReasoningModels)) {
                    this.reasoning_picker.opened_anchor = None;
                    this.menu = None;
                } else {
                    this.reasoning_picker.opened_anchor = this.reasoning_picker.button.get();
                    this.popup(Menu::Reasoning);
                }
                cx.notify();
            }))
            .relative()
            .min_w_0()
            .px(px(8.))
            .py(px(3.))
            .gap(px(5.))
            .rounded_full()
            .aria_label(tr("Reasoning effort"))
            .aria_expanded(open)
            .bg(pill_bg)
            .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                t.motion.set_hover(hcb.clone(), *inside);
                cx.notify();
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, _, _| anchor.set(Some(bounds)),
                )
                .absolute()
                .size_full(),
            )
            .child(
                label(tr(name(model)).to_owned())
                    .text_color(rgb(c.fg))
                    .text_size(px(13. * zoom)),
            )
            .child(effort_slot)
    }

    fn select_picker_model(&mut self, index: usize) {
        if let Some(model) = self.session.models.get(index) {
            self.session.choose_model(model.id.clone());
        }
        self.menu = Some(Menu::Reasoning);
    }

    pub(super) fn drag_effort(&mut self, x: Pixels, cx: &mut Cx) {
        if self.reasoning_picker.moved_enough_to_drag(x)
            && let Some(bounds) = self.reasoning_picker.track.get()
        {
            let ratio = ratio_at(bounds, x);
            self.reasoning_picker.drag = Some(ratio);
            let has_persistent = self
                .session
                .model()
                .is_some_and(|m| m.efforts.iter().any(|e| is_persistent_effort(e)));
            if has_persistent {
                let right_edge = f32::from(bounds.right()) - TRACK_PAD_X - THUMB_INSET;
                let pull_zone = (THUMB_REST + 6.).max(1.);
                let pull = ((f32::from(x) - right_edge) / pull_zone).clamp(0., 1.);
                let active_pull = if ratio >= PERSISTENT_PULL_START {
                    pull
                } else {
                    0.
                };
                self.reasoning_picker.hold_pull = active_pull;
                if active_pull >= PERSISTENT_HOLD_ENGAGE {
                    if self.reasoning_picker.hold_started.is_none() {
                        self.reasoning_picker.hold_started = Some(Instant::now());
                        self.reasoning_picker.hold_progress = 0.;
                        self.reasoning_picker.hold_ready = false;
                    }
                } else if active_pull <= PERSISTENT_HOLD_RETREAT {
                    self.reasoning_picker.clear_hold();
                }
            } else {
                self.reasoning_picker.clear_hold();
            }
            cx.notify();
        }
    }

    pub(super) fn finish_effort_drag(&mut self, x: Pixels, cx: &mut Cx) {
        let hold_ready = self.reasoning_picker.hold_ready;
        self.reasoning_picker.clear_hold();
        self.reasoning_picker.drag = None;
        if self.reasoning_picker.pressed_at.take().is_some()
            && let Some(bounds) = self.reasoning_picker.track.get()
            && let Some(model) = self.session.model()
        {
            if hold_ready && model.efforts.iter().any(|e| is_persistent_effort(e)) {
                if self.chat().info.effort != "persistent" {
                    self.session.choose_effort("persistent".to_owned());
                }
            } else {
                let efforts = slider_efforts(model);
                if let Some(effort) = efforts
                    .get(step_at(bounds, x, efforts.len()))
                    .map(|s| (*s).clone())
                    && self.chat().info.effort != effort
                {
                    self.session.choose_effort(effort);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn reasoning_key(&mut self, key: &Keystroke, cx: &mut Cx) -> bool {
        if key.modifiers.control || key.modifiers.alt || key.modifiers.platform {
            return false;
        }
        match (self.menu, key.key.as_str()) {
            (Some(Menu::ReasoningModels), "escape" | "left") => self.menu = Some(Menu::Reasoning),
            (Some(Menu::ReasoningModels), "up" | "down") => {
                let max = self.session.models.len().saturating_sub(1);
                let current = self.reasoning_picker.selected.min(max);
                self.reasoning_picker.selected = if key.key == "up" {
                    current.saturating_sub(1)
                } else {
                    (current + 1).min(max)
                };
                self.reasoning_picker
                    .models_scroll
                    .scroll_to_item(self.reasoning_picker.selected + 1);
            }
            (Some(Menu::ReasoningModels), "enter") => {
                self.select_picker_model(self.reasoning_picker.selected)
            }
            (Some(Menu::Reasoning), "enter" | "down") => self.open_model_choices(),
            (Some(Menu::Reasoning), "left" | "right" | "home" | "end") => {
                if let Some(model) = self.session.model() {
                    let index = self.effort_step(model);
                    let max = model.efforts.len().saturating_sub(1);
                    let next = match key.key.as_str() {
                        "left" => index.saturating_sub(1),
                        "right" => (index + 1).min(max),
                        "end" => max,
                        _ => 0,
                    };
                    if let Some(effort) = model.efforts.get(next).cloned()
                        && self.chat().info.effort != effort
                    {
                        self.session.choose_effort(effort);
                    }
                }
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    fn open_model_choices(&mut self) {
        if self.session.profile().locked_model().is_none() {
            self.reasoning_picker.selected = self
                .session
                .models
                .iter()
                .position(|model| model.id == self.chat().info.model)
                .unwrap_or(0);
            self.reasoning_picker
                .models_scroll
                .scroll_to_item(self.reasoning_picker.selected + 1);
            self.menu = Some(Menu::ReasoningModels);
        }
    }

    fn effort_step(&self, model: &Model) -> usize {
        model
            .efforts
            .iter()
            .position(|effort| *effort == self.chat().info.effort)
            .or_else(|| {
                model
                    .efforts
                    .iter()
                    .position(|effort| *effort == model.default_effort)
            })
            .unwrap_or(0)
    }

    pub(super) fn live_reasoning_effort(&self) -> (String, bool) {
        if let Some((_, effort)) = self.session.profile().locked_model() {
            return (effort.to_owned(), is_purple_effort(effort));
        }
        if self.reasoning_picker.is_holding() {
            return ("persistent".to_owned(), true);
        }
        if let Some(model) = self.session.model()
            && !model.efforts.is_empty()
        {
            let key = if let Some(r) = self.reasoning_picker.drag {
                let efforts = slider_efforts(model);
                efforts[step_for_ratio(r, efforts.len())].clone()
            } else {
                let step = self.effort_step(model).min(model.efforts.len() - 1);
                model.efforts[step].clone()
            };
            let purple = is_purple_effort(&key);
            return (key, purple);
        }
        let key = self.chat().info.effort.clone();
        let purple = is_purple_effort(&key);
        (key, purple)
    }

    pub(super) fn current_effort_ratio(&self) -> (f32, bool) {
        if let Some(drag_ratio) = self.reasoning_picker.drag {
            return (drag_ratio.clamp(0., 1.), true);
        }
        let ratio = self
            .session
            .model()
            .filter(|m| !m.efforts.is_empty())
            .map_or(0., |model| {
                let active = self.chat().info.effort.as_str();
                let standard_efforts: Vec<&String> = model
                    .efforts
                    .iter()
                    .filter(|e| !is_persistent_effort(e))
                    .collect();
                if standard_efforts.len() < model.efforts.len() {
                    if is_persistent_effort(active) {
                        return 1.0;
                    }
                    let count = standard_efforts.len().max(1);
                    let index = standard_efforts
                        .iter()
                        .position(|e| e.as_str() == active)
                        .unwrap_or(count - 1);
                    return index as f32 / count.saturating_sub(1).max(1) as f32;
                }
                let count = model.efforts.len();
                let index = self.effort_step(model).min(count - 1);
                index as f32 / count.saturating_sub(1).max(1) as f32
            });
        (ratio, false)
    }

    pub(super) fn reasoning_view(&self, _menu: Menu, w: &Win, cx: &mut Cx) -> Option<Deferred> {
        let live_anchor = self.reasoning_picker.button.get()?;
        let pos_anchor = self.reasoning_picker.opened_anchor.unwrap_or(live_anchor);
        let locked = self.session.profile().locked_model();
        let model = self.session.model();
        let enter = self.motion.menu_opacity;
        let list_t = self.motion.reasoning_list_t.clamp(0., 1.);
        let light = self.prefs().light;
        let c = self.colors();
        let card_border = c.pop_border_rgba();

        let effort = locked.map_or(self.chat().info.effort.as_str(), |(_, effort)| effort);
        let selected = model
            .and_then(|m| {
                self.reasoning_picker.drag.and_then(|r| {
                    let efforts = slider_efforts(m);
                    efforts.get(step_for_ratio(r, efforts.len())).copied()
                })
            })
            .map_or(effort, String::as_str);
        let persistent_selected = is_persistent_effort(selected);
        let hold_active = self.reasoning_picker.is_holding();
        let hold_progress = self.reasoning_picker.hold_progress;
        let hold_ready = self.reasoning_picker.hold_ready;
        let hold_pull = self.reasoning_picker.hold_pull;
        let show_hold_hint = hold_active && !hold_ready;
        let note_t = self.motion.effort_note_t.clamp(0., 1.);
        let has_slider = model.is_some_and(|m| locked.is_none() && !m.efforts.is_empty());

        let max_card_h = (f32::from(w.viewport_size().height) - 55.).clamp(140., 316.);
        let slider_h = 66. + if has_slider { 44. } else { 0. } + 24. * note_t;
        let has_default_row = self.session.models.iter().any(|m| m.is_default);
        let list_rows_h = (self.session.models.len() as f32 * 29.
            + if has_default_row { 52. } else { 0. })
        .min(276.);
        let list_h = (36. + list_rows_h).min(max_card_h);
        let card_h = slider_h + (list_h - slider_h) * list_t;

        // Build slider panel layer
        let slider_layer = if list_t < 0.995 {
            let model_name = model
                .filter(|m| m.id == self.chat().info.model)
                .map(|m| m.label.clone())
                .unwrap_or_else(|| {
                    display_model(locked.map_or(self.chat().info.model.as_str(), |(id, _)| id))
                });
            let can_choose = locked.is_none() && !self.session.models.is_empty();
            let ultra_blend = self.motion.effort_ultra_blend;
            let accent_blue = if light {
                EFFORT_ACCENT_LIGHT
            } else {
                EFFORT_ACCENT_DARK
            };
            let persistent_title = if light { 0x4b1dbc } else { 0xb28cff };
            let muted_hold = if light { 0x6b7280 } else { 0x9ca3af };
            let rgb_to_u32 = |r: gpui::Rgba| {
                (((r.r * 255.).round() as u32) << 16)
                    | (((r.g * 255.).round() as u32) << 8)
                    | ((r.b * 255.).round() as u32)
            };
            let base_header_color = animation::lerp_rgb(accent_blue, PURPLE_ULTRA, ultra_blend);
            let persist_blend = self.motion.effort_persistent_blend.clamp(0., 1.);
            let header_effort_color = if hold_active {
                let base_u32 = rgb_to_u32(base_header_color);
                if hold_progress < 0.25 {
                    animation::lerp_rgb(base_u32, muted_hold, smoothstep01(hold_progress / 0.25))
                } else {
                    animation::lerp_rgb(
                        muted_hold,
                        persistent_title,
                        smoothstep01((hold_progress - 0.25) / 0.75),
                    )
                }
            } else {
                let base_u32 = rgb_to_u32(base_header_color);
                animation::lerp_rgb(base_u32, persistent_title, persist_blend)
            };
            let prev_header_color = rgb(if self.motion.effort_label_prev_ultra {
                PURPLE_ULTRA
            } else {
                accent_blue
            });
            let display_effort = if self.motion.effort_label_curr.is_empty() {
                effort_label(selected)
            } else {
                self.motion.effort_label_curr.clone()
            };
            let family = self.prefs().fonts.body();
            let effort_slot_w = model
                .map(|m| {
                    m.efforts
                        .iter()
                        .map(|e| measure_effort_width(w, &family, &effort_label(e), 16.))
                        .fold(0.0_f32, f32::max)
                })
                .unwrap_or(0.)
                .max(measure_effort_width(w, &family, &display_effort, 16.))
                .clamp(96., 168.)
                + 8.;
            let effort_el = col().items_center().child(blur_morph_label(
                display_effort,
                header_effort_color,
                self.motion.effort_label_prev.clone(),
                prev_header_color,
                self.motion.effort_label_t,
                16.,
                Some(24.),
                FontWeight::SEMIBOLD,
                Some(effort_slot_w.ceil()),
                false,
                hold_active.then_some((hold_progress, rgb(persistent_title))),
            ));
            let model_label = row()
                .gap(px(3.))
                .items_center()
                .justify_center()
                .text_size(px(13.))
                .line_height(px(18.))
                .text_color(rgb(c.muted))
                .child(name(&model_name).to_owned())
                .when(can_choose, |row| {
                    row.child(icon("chevron-right", 12., c.muted))
                });
            let header_content = col()
                .items_center()
                .px(px(8.))
                .py(px(2.))
                .gap(px(1.))
                .rounded(px(8.))
                .child(effort_el)
                .child(model_label);
            let mut header = row().relative().justify_center().child(if can_choose {
                header_content
                    .id("reasoning-models")
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(c.pop_hover)))
                    .on_click(cx.listener(|t, _, _, cx| {
                        cx.stop_propagation();
                        t.open_model_choices();
                        cx.notify();
                    }))
                    .into_any_element()
            } else {
                header_content.into_any_element()
            });
            if let Some(model) =
                model.filter(|m| locked.is_none() && should_show_reset(m, selected))
            {
                let reset = model.default_effort.clone();
                header = header.child(
                    tile("reasoning-reset", cx, move |t, _, _| {
                        t.session.choose_effort(reset.clone());
                        t.menu = Some(Menu::Reasoning);
                    })
                    .absolute()
                    .right_0()
                    .top_0()
                    .size(px(26.))
                    .justify_center()
                    .rounded(px(7.))
                    .aria_label(tr("Сбросить настройки"))
                    .tooltip_show_delay(Duration::from_millis(200))
                    .tooltip(move |w, cx| {
                        fast_tooltip(tr("Сбросить настройки"), None, c, light, w, cx)
                    })
                    .hover(move |s| s.bg(rgb(c.pop_hover)))
                    .child(icon("rotate-ccw", 15., c.muted)),
                );
            }
            let mut pane = col()
                .absolute()
                .left_0()
                .right_0()
                .top(px(-10. * list_t))
                .opacity((1. - list_t * 1.4).clamp(0., 1.))
                .px(px(12.))
                .pt(px(10.))
                .pb(px(12.))
                .child(header);
            // Official `[data-side=top] .UsageReminder-sMu0IW { order: -9999 }` places
            // the Ultra usage reminder / keep-holding prompt directly ABOVE the slider.
            if note_t > 0.01 {
                let note_text = if show_hold_hint {
                    tr("Продолжайте удерживать ползунок…")
                } else {
                    tr("Быстрее расходует лимит")
                };
                pane = pane.child(
                    row()
                        .w_full()
                        .h(px(24. * note_t))
                        .overflow_hidden()
                        .opacity(note_t)
                        .justify_center()
                        .items_center()
                        .text_size(px(12.5))
                        .text_color(rgb(c.muted))
                        .child(note_text),
                );
            }
            if let Some(model) = model.filter(|m| locked.is_none() && !m.efforts.is_empty()) {
                let track = self.reasoning_picker.track.clone();
                let standard_efforts: Vec<&String> = model
                    .efforts
                    .iter()
                    .filter(|e| !is_persistent_effort(e))
                    .collect();
                let has_persistent = standard_efforts.len() < model.efforts.len();
                let count = if has_persistent {
                    standard_efforts.len().max(1)
                } else {
                    model.efforts.len()
                };
                let ratio = self.motion.effort_ratio;
                let fallback_effort = if !is_persistent_effort(&model.default_effort)
                    && !model.default_effort.is_empty()
                {
                    model.default_effort.clone()
                } else {
                    standard_efforts
                        .last()
                        .map(|s| (*s).clone())
                        .unwrap_or_else(|| "high".to_owned())
                };
                let thumb_scale = if self.motion.effort_thumb_scale > 0. {
                    self.motion.effort_thumb_scale
                } else {
                    1.
                };
                let anim_phase = self.motion.effort_anim_phase;
                let persist_t = if has_persistent {
                    if hold_ready {
                        self.motion.effort_persistent_blend.max(1.).clamp(0., 1.)
                    } else {
                        self.motion.effort_persistent_blend.clamp(0., 1.)
                    }
                } else {
                    0.
                };
                let join_t = if has_persistent && hold_active {
                    hold_pull.max(hold_progress).clamp(0., 1.)
                } else {
                    persist_t
                };
                let slider_el = div()
                    .id("reasoning-slider")
                    .relative()
                    .flex_1()
                    .h(px(SLIDER_HEIGHT))
                    .when(has_persistent, |s| {
                        s.mr(px((THUMB_REST + 6.) * (1. - persist_t)))
                    })
                    .cursor_pointer()
                    .aria_label(tr("Reasoning effort"))
                    .on_hover(cx.listener(|t, inside: &bool, _, cx| {
                        if t.reasoning_picker.thumb_hovered != *inside {
                            t.reasoning_picker.thumb_hovered = *inside;
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|t, e: &MouseDownEvent, _, cx| {
                            if t.reasoning_picker.track.get().is_some() {
                                t.reasoning_picker.pressed_at = Some(e.position.x);
                                cx.stop_propagation();
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(|t, e: &MouseMoveEvent, _, cx| {
                        if t.reasoning_picker.is_dragging() {
                            if e.pressed_button == Some(MouseButton::Left) {
                                t.drag_effort(e.position.x, cx);
                            } else {
                                t.finish_effort_drag(e.position.x, cx);
                            }
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|t, e: &MouseUpEvent, _, cx| {
                            t.finish_effort_drag(e.position.x, cx)
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|t, e: &MouseUpEvent, _, cx| {
                            t.finish_effort_drag(e.position.x, cx)
                        }),
                    )
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, w, _| {
                                track.set(Some(bounds));
                                let track_top =
                                    bounds.top() + px((SLIDER_HEIGHT - TRACK_HEIGHT) / 2.);
                                let track_left = bounds.left() + px(TRACK_PAD_X);
                                let track_w = (bounds.size.width - px(TRACK_PAD_X * 2.))
                                    .max(px(THUMB_REST));
                                let track_bounds = Bounds::new(
                                    point(track_left, track_top),
                                    size(track_w, px(TRACK_HEIGHT)),
                                );
                                let travel = (track_w - px(THUMB_REST)).max(px(1.));
                                let end = track_left + px(THUMB_INSET) + travel * ratio;
                                let fill_w = (end - track_left + px(TRACK_RADIUS))
                                    .clamp(px(TRACK_HEIGHT), track_w);

                                let track_bg = rgba(if light { 0x00000014 } else { 0xffffff1a });
                                let track_bd = rgba(if light { 0x0000001c } else { 0xffffff22 });
                                w.paint_quad(gpui::quad(
                                    track_bounds,
                                    px(TRACK_RADIUS),
                                    track_bg,
                                    px(0.5),
                                    track_bd,
                                    gpui::BorderStyle::Solid,
                                ));

                                let fill_w_px = if has_persistent {
                                    fill_w + (track_w - fill_w) * persist_t
                                } else {
                                    fill_w
                                };
                                let fill_bounds = Bounds::new(
                                    track_bounds.origin,
                                    size(fill_w_px, px(TRACK_HEIGHT)),
                                );
                                let fill_bg = if ultra_blend > 0.01 || persist_t > 0.01 {
                                    // Official Codex `.Gradient-XYvFYG`: seamless 3s reversing blue<->purple wave
                                    // with zero vertical seam, blending into deep-purple/persistent-solid on Persistent.
                                    let wave = (anim_phase * (std::f32::consts::TAU / 3.0)).sin() * 0.5 + 0.5;
                                    let ultra_strength = ultra_blend.max(persist_t);
                                    let rgb_u32 = |r: gpui::Rgba| {
                                        (((r.r * 255.).round() as u32) << 16)
                                            | (((r.g * 255.).round() as u32) << 8)
                                            | ((r.b * 255.).round() as u32)
                                    };
                                    let left_u = rgb_u32(animation::lerp_rgb(BLUE_FILL, PURPLE_ULTRA, wave * 0.55));
                                    let right_u = rgb_u32(animation::lerp_rgb(PURPLE_ULTRA, BLUE_FILL, wave * 0.55));
                                    let deep_purple = if light { 0x4b1dbc } else { 0x4525a0 };
                                    let persistent_solid = if light { 0x6d28d9 } else { 0x9b72ff };
                                    let left_base = rgb_u32(animation::lerp_rgb(BLUE_FILL, left_u, ultra_strength));
                                    let right_base = rgb_u32(animation::lerp_rgb(BLUE_FILL, right_u, ultra_strength));
                                    let left_col = if persist_t > 0.01 {
                                        animation::lerp_rgb(left_base, deep_purple, persist_t)
                                    } else {
                                        animation::lerp_rgb(BLUE_FILL, left_u, ultra_strength)
                                    };
                                    let right_col = if persist_t > 0.01 {
                                        animation::lerp_rgb(right_base, persistent_solid, persist_t)
                                    } else {
                                        animation::lerp_rgb(BLUE_FILL, right_u, ultra_strength)
                                    };
                                    linear_gradient(
                                        90.,
                                        linear_color_stop(left_col, 0.),
                                        linear_color_stop(right_col, 1.),
                                    )
                                } else {
                                    rgb(BLUE_FILL).into()
                                };
                                w.paint_quad(
                                    gpui::fill(fill_bounds, fill_bg)
                                        .corner_radii(px(TRACK_RADIUS)),
                                );

                                // Pure white metaball bridge (`Lenses-zy6Jjg` from official Codex 491653.e35740aad0.js)
                                // connecting the draggable thumb and the ∞ button cleanly during pull/hold.
                                let inf_center_x = f32::from(bounds.right())
                                    + (THUMB_REST + 6.) * (1. - persist_t)
                                    - TRACK_PAD_X * persist_t
                                    - THUMB_INSET;
                                let inf_center_y = f32::from(bounds.center().y);
                                let thumb_cx = f32::from(end);
                                let lens_gap = (inf_center_x - thumb_cx).max(0.);
                                let thumb_vis = if has_persistent {
                                    (1. - persist_t).clamp(0., 1.)
                                } else {
                                    1.
                                };
                                let metaball_active = has_persistent
                                    && persist_t < 0.99
                                    && thumb_vis > 0.02
                                    && (hold_active || join_t > 0.12)
                                    && lens_gap > 0.5
                                    && lens_gap < 48.;
                                if metaball_active {
                                    let thumb_r_now = THUMB_REST * thumb_scale * 0.5;
                                    let ramp = smoothstep01((join_t - 0.12) / 0.25);
                                    let pinch_t = (lens_gap / (32. - 12.56)).clamp(0., 1.)
                                        * ramp
                                        * (if persist_t > 0.01 { 1. - persist_t } else { 1. });
                                    let lift = smoothstep01(1. - hold_progress / 0.22);
                                    let r1 = thumb_r_now * (1. + 0.05 * pinch_t);
                                    let r2 = THUMB_INSET * (1. - 0.06 * lift * pinch_t + 0.08 * hold_progress);
                                    let bridge_l = 8.0_f32.min(lens_gap - (r1 - r2).abs());
                                    let sep = lens_gap - r1 - r2;
                                    if bridge_l > 0.0 && sep < bridge_l {
                                        let sample = |u: f32| -> (f32, f32) {
                                            let r = r1 + bridge_l * u * u;
                                            let rn = r2 + bridge_l * (1. - u) * (1. - u);
                                            let a = (lens_gap * lens_gap + r * r - rn * rn) / (2. * lens_gap);
                                            let x = inf_center_x + a - lens_gap;
                                            let y = (r * r - a * a).max(0.).sqrt();
                                            (x, y)
                                        };
                                        let split = ((sep / bridge_l - 0.5) / 2.).max(0.).sqrt();
                                        let mut pb = gpui::PathBuilder::fill();
                                        if split <= 0.0 {
                                            let (sx, sy) = sample(0.);
                                            pb.move_to(point(px(sx), px(inf_center_y - sy)));
                                            for k in 1..=16 {
                                                let (x, y) = sample(k as f32 / 16.);
                                                pb.line_to(point(px(x), px(inf_center_y - y)));
                                            }
                                            // Right cap arc around ∞ center
                                            let (dx, dy) = sample(1.);
                                            let a0 = (-dy).atan2(dx - inf_center_x);
                                            let a1 = dy.atan2(dx - inf_center_x);
                                            let mut sweep = a1 - a0;
                                            if sweep < 0. {
                                                sweep += std::f32::consts::TAU;
                                            }
                                            for k in 1..=14 {
                                                let ang = a0 + sweep * (k as f32 / 14.);
                                                pb.line_to(point(
                                                    px(inf_center_x + ang.cos() * r2),
                                                    px(inf_center_y + ang.sin() * r2),
                                                ));
                                            }
                                            for k in (0..=16).rev() {
                                                let (x, y) = sample(k as f32 / 16.);
                                                pb.line_to(point(px(x), px(inf_center_y + y)));
                                            }
                                            // Left cap arc around thumb center
                                            let bl0 = sy.atan2(sx - thumb_cx);
                                            let bl1 = (-sy).atan2(sx - thumb_cx);
                                            let mut lsweep = bl1 - bl0;
                                            if lsweep < 0. {
                                                lsweep += std::f32::consts::TAU;
                                            }
                                            for k in 1..=14 {
                                                let ang = bl0 + lsweep * (k as f32 / 14.);
                                                pb.line_to(point(
                                                    px(thumb_cx + ang.cos() * r1),
                                                    px(inf_center_y + ang.sin() * r1),
                                                ));
                                            }
                                        } else {
                                            // Just the smooth waist neck between circles
                                            let (lx, ly) = sample(0.);
                                            pb.move_to(point(px(lx), px(inf_center_y - ly)));
                                            for k in 1..=12 {
                                                let u = (0.5 - split) * (k as f32 / 12.);
                                                let (x, y) = sample(u);
                                                pb.line_to(point(px(x), px(inf_center_y - y)));
                                            }
                                            for k in (0..=12).rev() {
                                                let u = (0.5 - split) * (k as f32 / 12.);
                                                let (x, y) = sample(u);
                                                pb.line_to(point(px(x), px(inf_center_y + y)));
                                            }
                                        }
                                        if let Ok(path) = pb.build() {
                                            let bridge_a = ((thumb_vis * 255.) as u32) & 0xff;
                                            w.paint_path(path, rgba(0xffffff00 | bridge_a));
                                        }
                                    }
                                }

                                let star_strength = ultra_blend.max(persist_t);
                                if star_strength > 0.01 {
                                    let max_x = f32::from(fill_bounds.right()) - 5.;
                                    let left_x = f32::from(track_bounds.left()) + 5.;
                                    let span = (f32::from(track_bounds.size.width) - 10.).max(1.);

                                    // Layer 1: Official Codex Dots-qBmGDF (Far / Middle / Near floating dots)
                                    let dots_alpha = star_strength * (1. - persist_t * 0.85);
                                    if dots_alpha > 0.02 {
                                        // (x%, y%, radius_px, layer_opacity, float_duration_s, phase_s)
                                        const DOTS: [(f32, f32, f32, f32, f32, f32); 18] = [
                                            // Far
                                            (0.08, 0.55, 0.8, 0.60, 2.9, -0.7),
                                            (0.23, 0.65, 0.8, 0.60, 2.9, -0.7),
                                            (0.29, 0.45, 0.8, 0.60, 2.9, -0.7),
                                            (0.50, 0.37, 0.8, 0.60, 2.9, -0.7),
                                            (0.72, 0.75, 0.8, 0.60, 2.9, -0.7),
                                            (0.87, 0.69, 0.8, 0.60, 2.9, -0.7),
                                            // Middle
                                            (0.18, 0.25, 1.0, 0.80, 2.2, -3.2),
                                            (0.42, 0.63, 1.0, 0.80, 2.2, -3.2),
                                            (0.56, 0.68, 1.0, 0.80, 2.2, -3.2),
                                            (0.60, 0.32, 1.0, 0.80, 2.2, -3.2),
                                            (0.82, 0.28, 1.0, 0.80, 2.2, -3.2),
                                            (0.90, 0.76, 1.0, 0.80, 2.2, -3.2),
                                            // Near
                                            (0.04, 0.37, 1.25, 0.90, 1.7, -1.2),
                                            (0.13, 0.72, 1.25, 0.90, 1.7, -1.2),
                                            (0.36, 0.28, 1.25, 0.90, 1.7, -1.2),
                                            (0.48, 0.43, 1.25, 0.90, 1.7, -1.2),
                                            (0.66, 0.49, 1.25, 0.90, 1.7, -1.2),
                                            (0.78, 0.62, 1.25, 0.90, 1.7, -1.2),
                                        ];
                                        for (bx, by, rad, lop, dur, phase) in DOTS {
                                            let sx = left_x + bx * span;
                                            if sx > max_x {
                                                continue;
                                            }
                                            let t = (anim_phase + phase) / dur;
                                            let fy = (t * std::f32::consts::PI).sin() * 2.6;
                                            let sy = f32::from(track_top)
                                                + 2.5
                                                + by * (TRACK_HEIGHT - 5.)
                                                + fy;
                                            let twinkle = 0.65 + 0.35 * ((anim_phase * 1.9 + bx * 11.).sin());
                                            let a = (dots_alpha * lop * twinkle).clamp(0., 1.);
                                            let halo_a = ((a * 0.22 * 255.) as u32) & 0xff;
                                            let core_a = ((a * 0.78 * 255.) as u32) & 0xff;
                                            let hs = rad * 2. + 2.4;
                                            let cs = rad * 2.;
                                            w.paint_quad(
                                                gpui::fill(
                                                    Bounds::new(
                                                        point(px(sx - hs / 2.), px(sy - hs / 2.)),
                                                        size(px(hs), px(hs)),
                                                    ),
                                                    rgba(0xffffff00 | halo_a),
                                                )
                                                .corner_radii(px(hs / 2.)),
                                            );
                                            w.paint_quad(
                                                gpui::fill(
                                                    Bounds::new(
                                                        point(px(sx - cs / 2.), px(sy - cs / 2.)),
                                                        size(px(cs), px(cs)),
                                                    ),
                                                    rgba(0xffffff00 | core_a),
                                                )
                                                .corner_radii(px(cs / 2.)),
                                            );
                                        }
                                    }

                                    // Layer 2: Official Codex Orbit-SYetsL (42 orbiting perspective stars)
                                    let orbit_alpha = persist_t.clamp(0., 1.);
                                    if orbit_alpha > 0.02 {
                                        let cx_mid = (left_x + f32::from(fill_bounds.right()) - 28.) * 0.5;
                                        let half_span = ((f32::from(fill_bounds.size.width) - 32.) * 0.5).max(16.);
                                        let y_mid = f32::from(track_top) + TRACK_HEIGHT * 0.5;
                                        let hash = |n: u32, salt: u32| -> f32 {
                                            let mut v = n.wrapping_mul(374761393).wrapping_add(salt.wrapping_mul(668265263));
                                            v = (v ^ (v >> 13)).wrapping_mul(1274126177);
                                            ((v ^ (v >> 16)) as f32) / (u32::MAX as f32)
                                        };
                                        for i in 0u32..42 {
                                            let l = 5. + 4. * hash(i, 3);
                                            let delay = (i % 8) as f32 + hash(i, 14);
                                            let r_frac = 0.72 + 0.28 * hash(i, 12);
                                            let dot_r = 0.65 + 0.55 * hash(i, 4);
                                            let period = l * 1.8;
                                            let theta = ((anim_phase + delay) / period) * std::f32::consts::TAU;
                                            let sx = cx_mid + theta.sin() * half_span * r_frac;
                                            if sx < left_x || sx > max_x {
                                                continue;
                                            }
                                            let depth = theta.cos(); // -1 back .. +1 front
                                            let sy = y_mid + depth * (TRACK_HEIGHT * 0.28) * (0.5 + 0.5 * hash(i, 7));
                                            let depth_op = 0.45 + 0.55 * (depth * 0.5 + 0.5);
                                            let a = (orbit_alpha * depth_op).clamp(0., 1.);
                                            let halo_a = ((a * 0.20 * 255.) as u32) & 0xff;
                                            let core_a = ((a * 0.85 * 255.) as u32) & 0xff;
                                            let hs = dot_r * 2. + 2.2;
                                            let cs = dot_r * 2.;
                                            w.paint_quad(
                                                gpui::fill(
                                                    Bounds::new(
                                                        point(px(sx - hs / 2.), px(sy - hs / 2.)),
                                                        size(px(hs), px(hs)),
                                                    ),
                                                    rgba(0xffffff00 | halo_a),
                                                )
                                                .corner_radii(px(hs / 2.)),
                                            );
                                            w.paint_quad(
                                                gpui::fill(
                                                    Bounds::new(
                                                        point(px(sx - cs / 2.), px(sy - cs / 2.)),
                                                        size(px(cs), px(cs)),
                                                    ),
                                                    rgba(0xffffff00 | core_a),
                                                )
                                                .corner_radii(px(cs / 2.)),
                                            );
                                        }
                                    }
                                }

                                let tick_vis = (1. - ultra_blend).clamp(0., 1.);
                                if tick_vis > 0.02 {
                                    for i in 0..count {
                                        let dot_ratio =
                                            i as f32 / count.saturating_sub(1).max(1) as f32;
                                        let pos = track_left + px(THUMB_INSET) + travel * dot_ratio;
                                        if (f32::from(pos) - f32::from(end)).abs() < THUMB_INSET - 2.
                                        {
                                            continue;
                                        }
                                        let filled = dot_ratio <= ratio + 0.01;
                                        let base_rgb = if filled || !light {
                                            0xffffff00
                                        } else {
                                            0x00000000
                                        };
                                        let a = (((if filled { 0.48 } else { 0.32 })
                                            * tick_vis
                                            * 255.) as u32)
                                            & 0xff;
                                        w.paint_quad(
                                            gpui::fill(
                                                Bounds::new(
                                                    point(
                                                        pos - px(2.),
                                                        bounds.center().y - px(2.),
                                                    ),
                                                    size(px(4.), px(4.)),
                                                ),
                                                rgba(base_rgb | a),
                                            )
                                            .corner_radii(px(2.)),
                                        );
                                    }
                                }

                                // Always paint the draggable white thumb so it never vanishes
                                // during the split>0 metaball neck phase on hold/click start.
                                if thumb_vis > 0.02 {
                                    let thumb_d = THUMB_REST * thumb_scale;
                                    let thumb_r = thumb_d / 2.;
                                    let thumb_bounds = Bounds::new(
                                        point(end - px(thumb_r), bounds.center().y - px(thumb_r)),
                                        size(px(thumb_d), px(thumb_d)),
                                    );
                                    let fill_a = ((thumb_vis * 255.) as u32) & 0xff;
                                    w.paint_quad(
                                        gpui::fill(thumb_bounds, rgba(0xffffff00 | fill_a))
                                            .corner_radii(px(thumb_r)),
                                    );
                                }
                            },
                        )
                        .size_full(),
                    );
                if has_persistent {
                    let toggle_target = if persistent_selected {
                        fallback_effort
                    } else {
                        "persistent".to_owned()
                    };
                    let inf_c = animation::lerp_rgb(0x52525b, 0x6b21a8, persist_t.max(hold_progress));
                    let inf_color = (((inf_c.r * 255.).round() as u32) << 16)
                        | (((inf_c.g * 255.).round() as u32) << 8)
                        | ((inf_c.b * 255.).round() as u32);
                    let inf_d = THUMB_REST * (1. + 0.1 * hold_progress.clamp(0., 1.));
                    let inf_border_a =
                        (((if light { 0x26 } else { 0x18 }) as f32) * (1. - hold_progress.max(persist_t)).clamp(0., 1.))
                            .round() as u32;
                    let inf_btn = tile("reasoning-persistent-toggle", cx, move |t, _, _| {
                        t.reasoning_picker.clear_hold();
                        t.session.choose_effort(toggle_target.clone());
                        t.menu = Some(Menu::Reasoning);
                    })
                    .size(px(inf_d))
                    .flex_shrink_0()
                    .justify_center()
                    .rounded(px(inf_d / 2.))
                    .bg(rgb(0xffffff))
                    .border_1()
                    .border_color(rgba(inf_border_a))
                    .cursor_pointer()
                    .aria_label(tr("Persistent"))
                    .tooltip_show_delay(Duration::from_millis(200))
                    .tooltip(move |w, cx| {
                        fast_tooltip(tr("Persistent"), None, c, light, w, cx)
                    })
                    .child(icon("infinity", 15., inf_color));
                    let slider_row = div()
                        .relative()
                        .w_full()
                        .mt(px(10. - 4. * note_t))
                        .h(px(SLIDER_HEIGHT))
                        .flex()
                        .items_center()
                        .child(slider_el)
                        .child(
                            div()
                                .absolute()
                                .right(px(TRACK_PAD_X * persist_t - (inf_d - THUMB_REST) * 0.5))
                                .top(px((SLIDER_HEIGHT - inf_d) / 2.))
                                .child(inf_btn),
                        );
                    pane = pane.child(slider_row);
                } else {
                    pane = pane.child(
                        div()
                            .w_full()
                            .mt(px(10. - 4. * note_t))
                            .flex()
                            .items_center()
                            .child(slider_el),
                    );
                }
            }
            Some(pane.into_any_element())
        } else {
            None
        };

        // Build model list panel layer (1:1 with `webview.asar` `ModelList-I4a0SH` + `DefaultDescription-MgbNE2`)
        let list_layer = if list_t > 0.005 {
            let default_idx = self.session.models.iter().position(|m| m.is_default);
            let default_active = default_idx
                .is_some_and(|idx| self.session.models[idx].id == self.chat().info.model);
            let row_h = 28.;
            let extra_h = if default_idx.is_some() { 52. } else { 0. }; // two-line Default + 1px divider
            let total_list_h = self.session.models.len() as f32 * (row_h + 1.) + extra_h;
            let scroll_h = (list_h - 36.).max(80.);
            let models_scrollable = total_list_h > scroll_h;
            let mut list_scroll = col()
                .id("reasoning-models-scroll")
                .w_full()
                .when(models_scrollable, |s| s.h_full().pr(px(10.)))
                .when(!models_scrollable, |s| s.max_h(px(scroll_h)))
                .overflow_y_scroll()
                .track_scroll(&self.reasoning_picker.models_scroll)
                .gap(px(1.));
            if let Some(def_i) = default_idx {
                list_scroll = list_scroll
                    .child(
                        tile("reasoning-model-default", cx, move |t, _, _| {
                            t.select_picker_model(def_i)
                        })
                        .w_full()
                        .flex_shrink_0()
                        .px(px(8.))
                        .py(px(5.))
                        .gap(px(6.))
                        .rounded(px(12.))
                        .hover(move |s| s.bg(rgb(c.pop_hover)))
                        .child(
                            col()
                                .flex_1()
                                .gap(px(1.))
                                .child(
                                    label(tr("По умолчанию"))
                                        .text_size(px(13.5))
                                        .line_height(px(18.))
                                        .font_weight(FontWeight::NORMAL)
                                        .text_color(rgb(c.fg)),
                                )
                                .child(
                                    label(tr("Рекомендуемый набор моделей"))
                                        .text_size(px(12.))
                                        .line_height(px(16.))
                                        .font_weight(FontWeight::NORMAL)
                                        .text_color(rgb(c.muted)),
                                ),
                        )
                        .when(default_active, |s| s.child(icon("check", 14., c.subtle))),
                    )
                    .child(
                        div()
                            .h(px(1.))
                            .mx(px(8.))
                            .my(px(4.))
                            .flex_shrink_0()
                            .bg(rgba(if light { 0x0000000d } else { 0xffffff0d })),
                    );
            }
            for (index, model) in self.session.models.iter().enumerate() {
                let is_active = model.id == self.chat().info.model;
                list_scroll = list_scroll.child(
                    tile(("reasoning-model-choice", index), cx, move |t, _, _| {
                        t.select_picker_model(index)
                    })
                    .h(px(row_h))
                    .flex_shrink_0()
                    .px(px(8.))
                    .gap(px(6.))
                    .text_size(px(13.5))
                    .font_weight(FontWeight::NORMAL)
                    .rounded(px(12.))
                    .when(index == self.reasoning_picker.selected, |s| {
                        s.bg(rgb(c.pop_hover))
                    })
                    .hover(move |s| s.bg(rgb(c.pop_hover)))
                    .child(
                        label(name(&model.label).to_owned())
                            .flex_1()
                            .text_color(rgb(c.fg)),
                    )
                    .when(is_active, |s| s.child(icon("check", 14., c.subtle))),
                );
            }
            let show_fade = models_scrollable
                && (self.reasoning_picker.models_scroll.max_offset().y
                    + self.reasoning_picker.models_scroll.offset().y
                    > px(4.)
                    || self.reasoning_picker.models_scroll.max_offset().y <= px(0.5));
            let fade_rgb = if light { 0xf9f9f9 } else { 0x2d2c2d };
            Some(
                col()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(10. * (1. - list_t)))
                    .opacity(((list_t - 0.14) / 0.86).clamp(0., 1.))
                    .px(px(4.))
                    .py(px(4.))
                    .gap(px(1.))
                    .child(
                        div()
                            .h(px(26.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .px(px(8.))
                            .pt(px(2.))
                            .text_size(px(12.))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(rgb(c.muted))
                            .child(tr("Выбрать модель")),
                    )
                    .child(
                        col()
                            .relative()
                            .w_full()
                            .when(models_scrollable, |s| s.h(px(scroll_h)))
                            .overflow_hidden()
                            .child(list_scroll)
                            .when(show_fade, |s| {
                                s.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .right_0()
                                        .bottom_0()
                                        .h(px(24.))
                                        .bg(gpui::linear_gradient(
                                            180.,
                                            gpui::linear_color_stop(rgba(fade_rgb << 8), 0.),
                                            gpui::linear_color_stop(
                                                rgba((fade_rgb << 8) | 0xdc),
                                                1.,
                                            ),
                                        )),
                                )
                            })
                            .when(models_scrollable, |s| {
                                s.child(typography::menu_scrollbar(
                                    &self.reasoning_picker.models_scroll,
                                    light,
                                ))
                            }),
                    )
                    .into_any_element(),
            )
        } else {
            None
        };

        let card = col()
            .id("reasoning-card")
            .relative()
            .top(px(6. * (1. - enter)))
            .opacity(enter)
            .w(px(CARD_WIDTH))
            .h(px(card_h))
            .overflow_hidden()
            .when(self.menu.is_some(), |card| card.occlude())
            .rounded(px(16.))
            .bg(c.pop_bg())
            .backdrop_blur(px(8.))
            .border_1()
            .border_color(card_border)
            .text_color(rgb(c.fg))
            .shadow_lg()
            .on_mouse_down_out(cx.listener(|t, event: &MouseDownEvent, _, cx| {
                if t.menu.is_none() {
                    return;
                }
                if t.reasoning_picker
                    .button
                    .get()
                    .is_some_and(|bounds| bounds.contains(&event.position))
                {
                    return;
                }
                t.reasoning_picker.pressed_at = None;
                t.reasoning_picker.drag = None;
                t.reasoning_picker.thumb_hovered = false;
                t.reasoning_picker.opened_anchor = None;
                t.menu = None;
                cx.notify();
            }))
            .children(slider_layer)
            .children(list_layer);

        Some(deferred(
            anchored()
                .anchor(Anchor::BottomCenter)
                .position(point(pos_anchor.center().x, pos_anchor.top() - px(6.)))
                .snap_to_window_with_margin(px(8.))
                .child(card),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{is_ultra_effort, ratio_at, should_show_reset, step_at};
    use crate::{
        i18n::{self, UiLanguage},
        model::{Model, effort_label},
    };
    use gpui::{Bounds, point, px, size};
    use serde_json::json;
    use std::collections::HashSet;

    #[test]
    fn discrete_positions_snap_and_clamp() {
        let bounds = Bounds::new(point(px(10.), px(0.)), size(px(236.), px(36.)));
        assert_eq!(step_at(bounds, px(0.), 5), 0);
        assert_eq!(step_at(bounds, px(78.), 5), 1);
        assert_eq!(step_at(bounds, px(128.), 5), 2);
        assert_eq!(step_at(bounds, px(250.), 5), 4);
        assert_eq!(step_at(bounds, px(180.), 1), 0);
    }

    #[test]
    fn click_keeps_the_motion_track_until_drag_threshold() {
        let mut picker = super::Picker {
            pressed_at: Some(gpui::px(30.)),
            ..Default::default()
        };
        assert!(!picker.moved_enough_to_drag(gpui::px(30.)));
        assert!(!picker.moved_enough_to_drag(gpui::px(32.)));
        assert!(picker.moved_enough_to_drag(gpui::px(33.)));
        picker.drag = Some(0.5);
        assert!(picker.moved_enough_to_drag(gpui::px(30.)));
    }

    #[test]
    fn continuous_drag_ratio_tracks_pointer_smoothly() {
        // Track width 232px -> inner 228px -> travel 200px; left edge at 10 + 2 + 14 = 26, right at 226
        let bounds = Bounds::new(point(px(10.), px(0.)), size(px(232.), px(32.)));
        assert!((ratio_at(bounds, px(26.)) - 0.0).abs() < 1e-4);
        assert!((ratio_at(bounds, px(126.)) - 0.5).abs() < 1e-4);
        assert!((ratio_at(bounds, px(176.)) - 0.75).abs() < 1e-4);
        assert!((ratio_at(bounds, px(226.)) - 1.0).abs() < 1e-4);
        assert!((ratio_at(bounds, px(-50.)) - 0.0).abs() < 1e-4);
        assert!((ratio_at(bounds, px(400.)) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn ultra_styling_applies_strictly_to_ultra_only() {
        assert!(is_ultra_effort("ultra"));
        for level in [
            "none",
            "minimal",
            "low",
            "medium",
            "high",
            "xhigh",
            "max",
            "persistent",
            "",
        ] {
            assert!(!is_ultra_effort(level), "{level} must not trigger Ultra");
        }
    }

    #[test]
    fn reasoning_effort_labels_are_unique_and_match_official_locale() {
        let levels = [
            "none",
            "minimal",
            "low",
            "medium",
            "high",
            "xhigh",
            "max",
            "ultra",
            "persistent",
        ];
        let prev = i18n::current();
        i18n::set(UiLanguage::Ru);
        let ru: Vec<String> = levels.iter().map(|l| effort_label(l)).collect();
        assert_eq!(
            ru,
            [
                "Ничего",
                "Минимальное",
                "Лёгкое",
                "Среднее",
                "Высокое",
                "Очень высокое",
                "Max",
                "Ultra",
                "Persistent",
            ]
        );
        assert_eq!(ru.iter().collect::<HashSet<_>>().len(), levels.len());

        i18n::set(UiLanguage::En);
        let en: Vec<String> = levels.iter().map(|l| effort_label(l)).collect();
        assert_eq!(
            en,
            [
                "None",
                "Minimal",
                "Light",
                "Medium",
                "High",
                "Extra High",
                "Max",
                "Ultra",
                "Persistent",
            ]
        );
        assert_eq!(en.iter().collect::<HashSet<_>>().len(), levels.len());
        i18n::set(prev);
    }

    #[test]
    fn model_parse_deduplicates_efforts_and_reset_visibility() {
        let model = Model::parse(&json!({
            "model": "gpt-6.2-sol",
            "defaultReasoningEffort": "low",
            "supportedReasoningEfforts": [
                {"reasoningEffort": "low"},
                {"reasoningEffort": "medium"},
                {"reasoningEffort": "high"},
                {"reasoningEffort": "xhigh"},
                {"reasoningEffort": "max"},
                {"reasoningEffort": "max"},
                {"reasoningEffort": "ultra"},
                {"reasoningEffort": ""}
            ]
        }));
        assert_eq!(
            model.efforts,
            ["low", "medium", "high", "xhigh", "max", "ultra"]
        );
        assert!(!should_show_reset(&model, "low"));
        assert!(should_show_reset(&model, "max"));
        assert!(should_show_reset(&model, "ultra"));
    }

    #[test]
    fn persistent_hold_ticks_and_clears_cleanly() {
        let mut picker = super::Picker::default();
        let t0 = std::time::Instant::now();
        assert!(!picker.is_holding());
        picker.hold_started = Some(t0);
        assert!(picker.tick_hold(t0 + std::time::Duration::from_millis(425), false));
        assert!(picker.hold_progress > 0.45 && picker.hold_progress < 0.55);
        assert!(!picker.hold_ready);
        assert!(!picker.tick_hold(t0 + std::time::Duration::from_millis(900), false));
        assert!(picker.hold_ready);
        assert_eq!(picker.hold_progress, 1.);
        picker.clear_hold();
        assert!(!picker.is_holding());
        assert!(!picker.hold_ready);
        assert_eq!(picker.hold_progress, 0.);
    }
}
