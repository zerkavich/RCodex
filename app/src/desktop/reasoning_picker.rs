use super::*;
use std::{cell::Cell, rc::Rc};

#[derive(Default)]
pub(super) struct Picker {
    pub(super) button: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub(super) track: Rc<Cell<Option<Bounds<Pixels>>>>,
    models_scroll: ScrollHandle,
    drag: Option<f32>,
    selected: usize,
}

impl Picker {
    pub(super) fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }
}

fn name(model: &str) -> &str {
    model.strip_prefix("GPT-").unwrap_or(model)
}

const TRACK_HEIGHT: f32 = 22.;
const THUMB_RADIUS: f32 = TRACK_HEIGHT / 2.;

fn ratio_at(track: Bounds<Pixels>, x: Pixels) -> f32 {
    let travel = (f32::from(track.size.width) - TRACK_HEIGHT).max(1.);
    ((f32::from(x - track.left()) - THUMB_RADIUS) / travel).clamp(0., 1.)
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
        row()
            .id("reasoning-picker")
            .cursor_pointer()
            .on_click(cx.listener(|this, e: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.click_xy = (e.position().x.into(), e.position().y.into());
                this.reasoning_picker.drag = None;
                if matches!(this.menu, Some(Menu::Reasoning | Menu::ReasoningModels)) {
                    this.menu = None;
                } else {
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
        .child(
            label(effort)
                .text_color(rgb(c.muted))
                .text_size(px(13. * zoom)),
        )
    }

    fn select_picker_model(&mut self, index: usize) {
        if let Some(model) = self.session.models.get(index) {
            self.session.choose_model(model.id.clone());
        }
        self.menu = Some(Menu::Reasoning);
    }

    pub(super) fn drag_effort(&mut self, x: Pixels, cx: &mut Cx) {
        if self.reasoning_picker.drag.is_some()
            && let Some(bounds) = self.reasoning_picker.track.get()
        {
            self.reasoning_picker.drag = Some(ratio_at(bounds, x));
            cx.notify();
        }
    }

    pub(super) fn finish_effort_drag(&mut self, x: Pixels, cx: &mut Cx) {
        if self.reasoning_picker.drag.take().is_some()
            && let Some(bounds) = self.reasoning_picker.track.get()
            && let Some(model) = self.session.model()
            && let Some(effort) = model
                .efforts
                .get(step_at(bounds, x, model.efforts.len()))
                .cloned()
            && self.chat().info.effort != effort
        {
            self.session.choose_effort(effort);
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

    pub(super) fn current_effort_ratio(&self) -> (f32, bool) {
        if let Some(drag_ratio) = self.reasoning_picker.drag {
            return (drag_ratio.clamp(0., 1.), true);
        }
        let ratio = self
            .session
            .model()
            .filter(|m| !m.efforts.is_empty())
            .map_or(0., |model| {
                let count = model.efforts.len();
                let index = self.effort_step(model).min(count - 1);
                index as f32 / count.saturating_sub(1).max(1) as f32
            });
        (ratio, false)
    }

    pub(super) fn reasoning_view(&self, menu: Menu, w: &Win, cx: &mut Cx) -> Option<Deferred> {
        let anchor = self.reasoning_picker.button.get()?;
        let locked = self.session.profile().locked_model();
        let model = self.session.model();
        let model_list = menu == Menu::ReasoningModels;
        let enter = self.motion.menu_opacity;
        let c = Colors::new(false);
        let mut card = col()
            .id("reasoning-card")
            .relative()
            .top(px(6. * (1. - enter)))
            .opacity(enter)
            .w(px(252.))
            .max_h(px((f32::from(w.viewport_size().height) - 55.)
                .clamp(140., if model_list { 240. } else { 320. })))
            .overflow_y_scroll()
            .when(model_list, |card| {
                card.track_scroll(&self.reasoning_picker.models_scroll)
            })
            .when(self.menu.is_some(), |card| card.occlude())
            .rounded(px(14.))
            .bg(rgb(c.pop))
            .border_1()
            .border_color(rgb(c.pop_border))
            .text_color(rgb(c.fg))
            .shadow_lg()
            .px(px(if model_list { 6. } else { 14. }))
            .pt(px(if model_list { 6. } else { 10. }))
            .pb(px(if model_list { 6. } else { 12. }))
            .gap(px(if model_list { 4. } else { 0. }))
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
                t.reasoning_picker.drag = None;
                t.menu = None;
                cx.notify();
            }));
        if model_list {
            card = card.child(
                tile("reasoning-back", cx, |t, _, _| {
                    t.menu = Some(Menu::Reasoning)
                })
                .gap(px(6.))
                .h(px(26.))
                .flex_shrink_0()
                .px(px(6.))
                .text_size(px(12.5))
                .rounded(px(7.))
                .hover(move |s| s.bg(rgb(c.pop_hover)))
                .child(icon("chevron-left", 14., c.muted))
                .child(tr("Models")),
            );
            for (index, model) in self.session.models.iter().enumerate() {
                card = card.child(
                    tile(("reasoning-model-choice", index), cx, move |t, _, _| {
                        t.select_picker_model(index)
                    })
                    .h(px(26.))
                    .flex_shrink_0()
                    .px(px(6.))
                    .gap(px(6.))
                    .text_size(px(12.5))
                    .rounded(px(8.))
                    .when(index == self.reasoning_picker.selected, |s| {
                        s.bg(rgb(c.pop_hover))
                    })
                    .hover(move |s| s.bg(rgb(c.pop_hover)))
                    .child(label(name(&model.label).to_owned()).flex_1())
                    .when(model.id == self.chat().info.model, |s| {
                        s.child(icon("check", 13., 0x60a5fa))
                    }),
                );
            }
        } else {
            let effort = locked.map_or(self.chat().info.effort.as_str(), |(_, effort)| effort);
            let model_name = model
                .filter(|m| m.id == self.chat().info.model)
                .map(|m| m.label.clone())
                .unwrap_or_else(|| {
                    display_model(locked.map_or(self.chat().info.model.as_str(), |(id, _)| id))
                });
            let selected = model
                .and_then(|m| {
                    self.reasoning_picker
                        .drag
                        .and_then(|r| m.efforts.get(step_for_ratio(r, m.efforts.len())))
                })
                .map_or(effort, String::as_str);
            let can_choose = locked.is_none() && !self.session.models.is_empty();
            let effort_label = label(effort_label(selected))
                .text_size(px(13.5))
                .line_height(px(19.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(0x79b8ff));
            let model_label = row()
                .gap(px(4.))
                .justify_center()
                .text_size(px(12.))
                .line_height(px(17.))
                .text_color(rgb(c.muted))
                .child(name(&model_name).to_owned())
                .when(can_choose, |row| {
                    row.child(icon("chevron-right", 11., c.muted))
                });
            let header_content = col()
                .items_center()
                .px(px(10.))
            .py(px(3.))
            .gap(px(2.))
                .rounded(px(8.))
                .child(effort_label)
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
            if let Some(model) = model.filter(|_| locked.is_none()) {
                let reset = model.default_effort.clone();
                header = header.child(
                    tile("reasoning-reset", cx, move |t, _, _| {
                        t.session.choose_effort(reset.clone());
                        t.menu = Some(Menu::Reasoning);
                    })
                    .absolute()
                    .right_0()
                    .top_0()
                    .size(px(18.))
                    .justify_center()
                    .rounded_full()
                    .aria_label(tr("Reset"))
                    .hover(move |s| s.bg(rgb(c.pop_hover)))
                    .child(icon("rotate-ccw", 13., c.muted)),
                );
            }
            card = card.child(header);
            if let Some(model) = model.filter(|m| locked.is_none() && !m.efforts.is_empty()) {
                let track = self.reasoning_picker.track.clone();
                let count = model.efforts.len();
                let ratio = self.motion.effort_ratio;
                card = card.child(
                    div()
                        .id("reasoning-slider")
                        .relative()
                        .mt(px(10.))
                        .h(px(TRACK_HEIGHT))
                        .rounded_full()
                        .bg(rgb(0x3f3e3f))
                        .cursor_pointer()
                        .aria_label(tr("Reasoning effort"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|t, e: &MouseDownEvent, _, cx| {
                                if let Some(bounds) = t.reasoning_picker.track.get() {
                                    t.reasoning_picker.drag = Some(ratio_at(bounds, e.position.x));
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
                                    let travel = bounds.size.width - px(TRACK_HEIGHT);
                                    let fill = px(TRACK_HEIGHT) + travel * ratio;
                                    let end = bounds.left() + px(THUMB_RADIUS) + travel * ratio;
                                    w.paint_quad(fill_quad(
                                        bounds.origin,
                                        size(fill, px(TRACK_HEIGHT)),
                                        THUMB_RADIUS,
                                        0x0a84ff,
                                    ));
                                    for i in 0..count {
                                        let dot_ratio =
                                            i as f32 / count.saturating_sub(1).max(1) as f32;
                                        let pos =
                                            bounds.left() + px(THUMB_RADIUS) + travel * dot_ratio;
                                        w.paint_quad(fill_quad(
                                            point(pos - px(1.5), bounds.center().y - px(1.5)),
                                            size(px(3.), px(3.)),
                                            1.5,
                                            if dot_ratio <= ratio + 0.01 {
                                                0xa7d4ff
                                            } else {
                                                0x7a797a
                                            },
                                        ));
                                    }
                                    w.paint_quad(gpui::quad(
                                        bounds,
                                        px(THUMB_RADIUS),
                                        gpui::transparent_black(),
                                        px(1.),
                                        rgb(0x4a494a),
                                        gpui::BorderStyle::Solid,
                                    ));
                                    w.paint_quad(fill_quad(
                                        point(end - px(THUMB_RADIUS), bounds.top()),
                                        size(px(TRACK_HEIGHT), px(TRACK_HEIGHT)),
                                        THUMB_RADIUS,
                                        0xffffff,
                                    ));
                                },
                            )
                            .size_full(),
                        ),
                );
            }
        }
        Some(deferred(
            anchored()
                .anchor(Anchor::BottomCenter)
                .position(point(
                    anchor.center().x,
                    anchor.top() - px(if model_list { 8. } else { 6. }),
                ))
                .snap_to_window_with_margin(px(8.))
                .child(card),
        ))
    }
}

fn fill_quad(origin: Point<Pixels>, size: Size<Pixels>, radius: f32, color: u32) -> PaintQuad {
    gpui::fill(Bounds::new(origin, size), rgb(color)).corner_radii(px(radius))
}

#[cfg(test)]
mod tests {
    use super::{ratio_at, step_at};
    use gpui::{Bounds, point, px, size};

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
    fn continuous_drag_ratio_tracks_pointer_smoothly() {
        let bounds = Bounds::new(point(px(10.), px(0.)), size(px(222.), px(22.)));
        assert!((ratio_at(bounds, px(21.)) - 0.0).abs() < 1e-4);
        assert!((ratio_at(bounds, px(121.)) - 0.5).abs() < 1e-4);
        assert!((ratio_at(bounds, px(171.)) - 0.75).abs() < 1e-4);
        assert!((ratio_at(bounds, px(221.)) - 1.0).abs() < 1e-4);
        assert!((ratio_at(bounds, px(-50.)) - 0.0).abs() < 1e-4);
        assert!((ratio_at(bounds, px(400.)) - 1.0).abs() < 1e-4);
    }
}
