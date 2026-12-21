use super::*;
use crate::transport::Profile;
use std::{cell::Cell, rc::Rc};

pub(super) struct Picker {
    profiles: Vec<Profile>,
    anchor: Rc<Cell<Option<Bounds<Pixels>>>>,
    open: bool,
    editing: bool,
    saving: bool,
    error: Option<&'static str>,
    name: Entity<InputState>,
    model: Entity<InputState>,
    effort: &'static str,
    mcp: bool,
}

impl Picker {
    pub(super) fn new(w: &mut Win, cx: &mut Cx) -> Self {
        Self {
            profiles: Profile::ALL.into(),
            anchor: Default::default(),
            open: false,
            editing: false,
            saving: false,
            error: None,
            name: cx.new(|cx| InputState::new(w, cx)),
            model: cx.new(|cx| InputState::new(w, cx)),
            effort: "medium",
            mcp: true,
        }
    }
    pub(super) fn open(&self) -> bool {
        self.open
    }
    pub(super) fn editing(&self) -> bool {
        self.editing
    }
    pub(super) fn close_menu(&mut self) {
        self.open = false;
    }
}

impl Desktop {
    fn toggle_profile_menu(&mut self, cx: &mut Cx) {
        self.profile_picker.open = !self.profile_picker.open;
        if self.profile_picker.open {
            let load = cx.background_spawn(async { Profile::available() });
            cx.spawn(async move |weak, cx| {
                let profiles = load.await;
                let _ = weak.update(cx, |this, cx| {
                    this.profile_picker.profiles = profiles;
                    cx.notify();
                });
            }).detach();
        }
        cx.notify();
    }

    pub(super) fn profile_button(&self, width: f32, cx: &mut Cx) -> Tile {
        let profile = self.session.profile();
        let anchor = self.profile_picker.anchor.clone();
        let c = self.colors();
        let fill = if self.prefs().light { c.hover } else { 0x474647 };
        let open = self.profile_picker.open();
        tile("connection-profile", cx, |t, _, cx| t.toggle_profile_menu(cx))
            .relative()
            .flex_shrink_0()
            .min_w(px(28.))
            .h(px(28.))
            .px(px(7.2))
            .gap(px(5.))
            .rounded_full()
            .when(open, |s| s.bg(rgb(fill)))
            .hover(move |s| s.bg(rgb(fill)))
            .aria_label(format!("{} · {}", tr("Профили"), profile.label()))
            .aria_expanded(open)
            .child(icon("settings", 14., if open { c.fg } else { c.muted }))
            .when(width >= 490., |s| {
                s.child(
                    label(profile.label().to_owned())
                        .max_w(px(84.))
                        .truncate()
                        .text_size(px(13. * self.prefs().zoom))
                        .text_color(rgb(if open { c.fg } else { c.muted })),
                )
                .child(icon("chevron-down", 11., c.muted))
            })
            .child(
                canvas(|_, _, _| (), move |bounds, _, _, _| anchor.set(Some(bounds)))
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
    }

    pub(super) fn profile_menu(&self, cx: &mut Cx) -> Option<impl IntoElement> {
        let picker = &self.profile_picker;
        let enter = self.motion.profile_menu_opacity;
        if enter <= 0.005 || self.modal.is_some() || picker.editing || self.hud.modal_open() {
            return None;
        }
        let anchor = picker.anchor.get()?;
        let c = self.colors();
        let active = self.session.profile();
        let hover = if self.prefs().light { c.hover } else { c.pop_hover };
        let profile_list = col().id("connection-profiles-list").overflow_y_scroll()
            .max_h(px((f32::from(anchor.top()) - 100.).clamp(65., 220.)))
            .children(picker.profiles.iter().enumerate().map(|(index, profile)| {
                let selected = profile == &active;
                let name = profile.label().to_owned();
                let profile = profile.clone();
                tile(("connection-choice", index), cx, move |t, w, cx| {
                    t.profile_picker.close_menu();
                    t.choose_megabuild_profile(profile.clone(), w, cx);
                })
                .w_full().h(px(28.)).flex_shrink_0().px(px(8.)).rounded(px(6.))
                .hover(move |s| s.bg(rgb(hover)))
                .child(label(name).flex_1().truncate())
                .when(selected, |s| s.child(icon("check", 12., c.subtle)))
            }));
        let menu = col().id("connection-profiles")
            .relative()
            .top(px(6. * (1. - enter)))
            .opacity(enter)
            .when(picker.open(), |s| s.occlude())
            .w(px(203.)).p(px(5.))
            .gap(px(4.)).rounded(px(16.)).border_1().border_color(c.pop_border_rgba())
            .bg(c.pop_bg()).backdrop_blur(px(8.)).shadow_lg().text_size(px(13.))
            .on_mouse_down_out(cx.listener(|t, event: &MouseDownEvent, _, cx| {
                if !t.profile_picker.open() {
                    return;
                }
                if !t.profile_picker.anchor.get().is_some_and(|bounds| bounds.contains(&event.position)) {
                    t.profile_picker.close_menu();
                    cx.notify();
                }
            }))
            .child(profile_list)
            .child(line(c))
            .child(
                tile("new-connection-profile", cx, |t, w, cx| t.open_profile_form(w, cx))
                    .h(px(28.)).px(px(8.)).gap(px(6.)).rounded(px(6.))
                    .hover(move |s| s.bg(rgb(hover)))
                    .child(icon("plus", 12., c.muted))
                    .child(tr("Добавить профиль")),
            );
        Some(deferred(anchored().anchor(Anchor::BottomCenter)
            .position(point(anchor.center().x, anchor.top() - px(6.)))
            .snap_to_window_with_margin(px(8.)).child(menu)))
    }

    fn open_profile_form(&mut self, w: &mut Win, cx: &mut Cx) {
        let model = self.chat().info.model.clone();
        self.profile_picker.close_menu();
        self.profile_picker.editing = true;
        self.profile_picker.error = None;
        self.profile_picker.effort = "medium";
        self.profile_picker.mcp = true;
        self.profile_picker.name.update(cx, |input, cx| {
            input.set_value("", w, cx);
            input.focus(w, cx);
        });
        self.profile_picker.model.update(cx, |input, cx| input.set_value(model, w, cx));
        cx.notify();
    }

    pub(super) fn dismiss_profile_form(&mut self, w: &mut Win, cx: &mut Cx) {
        if !self.profile_picker.saving {
            self.profile_picker.editing = false;
            self.focus_editor(w, cx);
            cx.notify();
        }
    }

    fn save_profile(&mut self, w: &mut Win, cx: &mut Cx) {
        let picker = &mut self.profile_picker;
        if picker.saving {
            return;
        }
        let name = picker.name.read(cx).value().trim().to_owned();
        let model = picker.model.read(cx).value().trim().to_owned();
        if name.is_empty() || model.is_empty() {
            picker.error = Some("Укажите имя профиля и идентификатор модели.");
            cx.notify();
            return;
        }
        let (effort, mcp) = (picker.effort, picker.mcp);
        picker.error = None;
        picker.saving = true;
        let work = cx.background_spawn(async move { Profile::save(&name, &model, effort, mcp) });
        cx.spawn_in(w, async move |weak, cx| {
            let result = work.await;
            let _ = weak.update_in(cx, |this, w, cx| {
                this.profile_picker.saving = false;
                match result {
                    Ok(profile) => {
                        this.profile_picker.profiles.push(profile.clone());
                        this.dismiss_profile_form(w, cx);
                        this.choose_megabuild_profile(profile, w, cx);
                    }
                    Err(_) => {
                        this.profile_picker.error = Some("Не удалось сохранить профиль. Проверьте имя и доступ к папке профилей.");
                    }
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub(super) fn profile_form(&self, cx: &mut Cx) -> Option<Div> {
        let p = &self.profile_picker;
        if !p.editing {
            return None;
        }
        let c = self.colors();
        let efforts = row().gap(px(4.)).flex_wrap().children(
            ["low", "medium", "high", "xhigh"].into_iter().map(|effort| {
                pill(effort, &effort_label(effort), p.effort == effort, c, cx,
                    move |t, _, _| t.profile_picker.effort = effort)
            }),
        );
        Some(row().absolute().inset_0().justify_center().occlude().bg(rgba(0x00000088))
            .child(col().w(px(365.)).max_w_full().p(px(16.)).gap(px(8.))
                .rounded(px(12.)).border_1().border_color(rgb(c.border)).bg(rgb(c.pop))
                .child(label(tr("Добавить профиль")).font_weight(FontWeight(650.)))
                .child(label(tr("Имя профиля")))
                .child(Input::new(&p.name))
                .child(label(tr("Идентификатор модели")))
                .child(Input::new(&p.model))
                .child(label(tr("Уровень рассуждений")))
                .child(efforts)
                .child(pill("profile-mcp", if p.mcp { tr("MCP · Вкл") } else { tr("MCP · Выкл") }, p.mcp, c, cx,
                    |t, _, _| t.profile_picker.mcp = !t.profile_picker.mcp))
                .when_some(p.error, |s, error| s.child(label(tr(error)).text_size(px(12.)).text_color(rgb(0xef7474))))
                .child(row().justify_end().gap(px(6.))
                    .child(pill("profile-cancel", tr("Отмена"), false, c, cx, |t, w, cx| t.dismiss_profile_form(w, cx)))
                    .child(pill("profile-save", if p.saving { tr("Сохранение…") } else { tr("Сохранить") }, true, c, cx,
                        |t, w, cx| t.save_profile(w, cx))))))
    }
}
