//! Per-thread goal and collaboration controls. Goal changes only originate
//! from explicit actions and are sent through the same app-server connection.
use super::*;
impl Desktop {
    pub(super) fn toggle_planning(&mut self, w: &mut Win, cx: &mut Cx) {
        self.menu = None;
        let next = self.chat().planning != Some(true);
        self.session.chat_mut().planning = Some(next);
        self.focus_editor(w, cx);
        cx.notify()
    }
    pub(super) fn toggle_goal_mode(&mut self, w: &mut Win, cx: &mut Cx) {
        self.menu = None;
        let active = self.chat().goal_mode || self.chat().goal.is_some();
        if active {
            self.session.chat_mut().goal_mode = false;
            if self.session.stored() && self.chat().goal.is_some() {
                self.session.clear_goal();
            }
        } else {
            self.session.chat_mut().goal_mode = true;
        }
        self.focus_editor(w, cx);
        cx.notify()
    }
    pub(super) fn goal_indicator(&self, width: f32, cx: &mut Cx) -> Option<Tile> {
        let goal = self.chat().goal.as_ref()?;
        let c = self.colors();
        if goal.status == "complete" {
            return None;
        }
        let color = if goal.status == "active" {
            c.good
        } else {
            c.muted
        };
        Some(
            tile("goal-status", cx, |t, w, cx| {
                t.show_modal(Modal::Goal, w, cx)
            })
            .w(px(width))
            .h(px(34.))
            .mb(px(6.))
            .flex_shrink_0()
            .rounded(px(10.))
            .px(px(10.))
            .gap(px(7.))
            .text_size(px(13.))
            .text_color(rgb(c.subtle))
            .hover(move |s| s.bg(rgb(c.raised)))
            .child(icon("target", 14., color))
            .child(label(one_line(&goal.objective, 160)).flex_1())
            .child(label(goal_status(&goal.status)).text_color(rgb(color)))
            .child(icon("chevron-right", 13., c.muted)),
        )
    }
    pub(super) fn goal_view(&self, cx: &mut Cx) -> Div {
        let c = self.colors();
        let mut block = col().w_full().gap(px(13.));
        if self.session.is_new() {
            return block
                .child(div().child(tr("Send a first message to create a chat before adding a goal.")));
        }
        if self.chat().goal_pending {
            return block.child(
                row()
                    .gap(px(8.))
                    .child(self.spinner(1, c.muted))
                    .child("Loading goal…"),
            );
        }
        if let Some(err) = &self.chat().goal_error {
            return block
                .child(div().text_color(rgb(c.bad)).child(err.clone()))
                .child(row().justify_end().child(pill(
                    "retry-goal",
                    "Try again",
                    false,
                    c,
                    cx,
                    |t, _, _| t.session.get_goal(),
                )));
        }
        if let Some(goal) = &self.chat().goal {
            let active = goal.status == "active";
            let units = if let Some(limit) = goal.budget {
                format!("{} / {limit} tokens", goal.tokens)
            } else {
                format!("{} tokens", goal.tokens)
            };
            block = block
                .child(
                    row()
                        .gap(px(8.))
                        .text_color(rgb(c.muted))
                        .text_size(px(13.))
                        .child(icon("target", 15., if active { c.good } else { c.muted }))
                        .child(goal_status(&goal.status))
                        .child(space())
                        .child(format!(
                            "{}m {}s   ·   {units}",
                            goal.seconds / 60,
                            goal.seconds % 60
                        )),
                )
                .child(
                    div()
                        .id("goal-objective")
                        .w_full()
                        .overflow_y_scroll()
                        .max_h(px((self.last_bounds.1 - 310.).max(80.)))
                        .line_height(px(23.))
                        .child(gpui_base::SelectableText::new(
                            "goal-text",
                            goal.objective.clone(),
                        )),
                )
                .child(line(c))
                .child(
                    row()
                        .w_full()
                        .gap(px(6.))
                        .child(button(
                            "delete-goal",
                            "trash",
                            "Remove goal",
                            c,
                            cx,
                            |t, w, cx| t.show_modal(Modal::ClearGoal, w, cx),
                        ))
                        .child(button(
                            "edit-goal",
                            "pencil",
                            "Edit goal",
                            c,
                            cx,
                            |t, w, cx| t.show_modal(Modal::EditGoal, w, cx),
                        ))
                        .child(space())
                        .when(goal.status != "complete", |s| {
                            s.child(pill(
                                "complete-goal",
                                "Mark complete",
                                false,
                                c,
                                cx,
                                |t, w, cx| {
                                    t.session.set_goal(None, "complete");
                                    t.dismiss(w, cx)
                                },
                            ))
                        })
                        .child(pill(
                            "goal-toggle",
                            if active { tr("Pause") } else { tr("Resume") },
                            true,
                            c,
                            cx,
                            move |t, w, cx| {
                                t.session
                                    .set_goal(None, if active { "paused" } else { "active" });
                                t.dismiss(w, cx)
                            },
                        )),
                )
        } else {
            block=block.child(div().text_color(rgb(c.subtle)).child(tr("Give this chat an objective. Codex can keep working until it completes the goal, reaches a limit, or you pause it.")))
                .child(row().justify_end().child(pill("goal-new",tr("Create a goal"),true,c,cx,|t,w,cx|t.show_modal(Modal::EditGoal,w,cx))))
        }
        block
    }
}
fn goal_status(value: &str) -> &'static str {
    match value {
        "paused" => tr("Paused"),
        "active" => tr("Active"),
        "blocked" => tr("Blocked"),
        "usageLimited" => "Usage limit",
        "budgetLimited" => "Budget limit",
        "complete" => tr("Complete"),
        _ => tr("Goal"),
    }
}
