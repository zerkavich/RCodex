use super::*;
use crate::model::Role;
use crate::model::agents::{Status, Worker};

fn preview(text: &str) -> String {
    static MARKS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?m)^#{1,6}\s+|!?\[([^\]\n]+)\]\([^)\n]+\)|(\*\*|__|\x60+)([^\n*_\x60]+?)(?:\*\*|__|\x60+)").unwrap()
    });
    let input = truncate(text, 1100);
    let clean = MARKS.replace_all(&input, "$1$3");
    one_line(&clean, 240)
}
fn subtitle(worker: &Worker) -> String {
    let mut detail = Vec::new();
    if !worker.model.is_empty() {
        detail.push(display_model(&worker.model))
    }
    if !worker.effort.is_empty() {
        detail.push(effort_label(&worker.effort))
    }
    detail.join("  ·  ")
}
fn tint(status: Status, c: Colors) -> u32 {
    match status {
        Status::Working => c.purple,
        Status::Waiting => 0xd79a42,
        Status::Done => c.good,
        Status::Failed => c.bad,
        _ => c.muted,
    }
}
impl Desktop {
    fn indicator(&self, status: Status, idx: usize, c: Colors) -> Div {
        let color = tint(status, c);
        let name = match status {
            Status::Working => "loader-circle",
            Status::Waiting => "clock-3",
            Status::Done => "check",
            Status::Failed => "circle-alert",
            Status::Interrupted => "pause",
            Status::Closed => "circle-x",
        };
        let glyph = icon(name, 15., color);
        let holder = row().w(px(19.)).h(px(19.)).justify_center().flex_shrink_0();
        if status == Status::Working && !self.motion.reduced {
            holder.child(
                glyph.with_animation(
                    ("worker-busy", idx),
                    Animation::new(Duration::from_millis(1200))
                        .repeat_synced()
                        .with_max_fps(30.),
                    |v, t| v.with_transformation(Transformation::rotate(percentage(t))),
                ),
            )
        } else {
            holder.child(glyph)
        }
    }
    pub(super) fn worker_message(&self, m: &Message, i: usize, width: f32, cx: &mut Cx) -> Div {
        let target = if m.workers.len() == 1 {
            Some(m.workers[0].id.clone())
        } else {
            None
        };
        let c = self.colors();
        let z = self.prefs().zoom;
        let symbols = m
            .workers
            .iter()
            .take(4)
            .enumerate()
            .map(|(j, v)| self.indicator(v.status, i * 8 + j + 1_000_000, c));
        col().w(px(width)).mb(px(12. * z)).flex_shrink_0().child(
            tile(("worker-item", i), cx, move |t, w, cx| {
                t.open_panel(Panel::Agents, w, cx);
                if let Some(id) = &target {
                    t.session.inspect_agent(id)
                }
            })
            .w_full()
            .h(px(27. * z))
            .rounded(px(8.))
            .gap(px(8.))
            .text_color(rgb(c.muted))
            .hover(move |s| s.bg(rgb(c.hover)).text_color(rgb(c.fg)))
            .child(icon("users-round", 14., c.muted))
            .child(label(m.text.clone()).flex_1().text_size(px(14. * z)))
            .child(row().children(symbols))
            .child(icon("chevron-right", 13., c.muted))
            .tooltip(|w, cx| Tooltip::new("View subagents").build(w, cx)),
        )
    }
    pub(super) fn workers_back(&mut self, w: &mut Win, cx: &mut Cx) {
        self.session.workers.back();
        w.focus(&self.focus, cx);
        cx.notify()
    }
    pub(super) fn add_worker_response(
        &mut self,
        id: &str,
        item: Option<&str>,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        let board = &self.session.workers;
        if board.parent != self.session.active || board.selected != id {
            return;
        }
        let reply = if let Some(msg) = item {
            board
                .timeline
                .messages
                .iter()
                .find(|m| m.id == msg && matches!(m.role, Role::Agent | Role::Plan))
                .map(|m| &m.text)
        } else {
            board.current().map(|a| &a.answer)
        };
        let Some(reply) = reply.cloned().filter(|s| !s.is_empty()) else {
            return;
        };
        if self.last_bounds.0 < 700. {
            self.close_panel(w, cx)
        } else {
            self.web_zoom = false
        }
        let draft = self.session.chat_mut();
        if !draft.draft.text.is_empty() {
            draft.draft.text.push_str("\n\n")
        }
        draft.draft.text.push_str(&reply);
        draft.draft_version += 1;
        self.sync_editor(w, cx);
        self.focus_editor(w, cx);
        cx.notify()
    }
    pub(super) fn agents_panel(&self, width: f32, c: Colors, cx: &mut Cx) -> Div {
        let board = &self.session.workers;
        if board.parent != self.session.active {
            return col();
        }
        if let Some(current) = board.current() {
            return self.agent_detail(current, width, c, cx);
        }
        let mut panel = col()
            .id("workers")
            .w_full()
            .flex_1()
            .overflow_y_scroll()
            .px(px(12.))
            .py(px(20.))
            .gap(px(9.));
        let count_waiting = board
            .agents
            .iter()
            .filter(|w| w.status == Status::Waiting)
            .count();
        for active in [true, false] {
            let group = board
                .agents
                .iter()
                .enumerate()
                .filter(|(_, w)| w.status.active() == active)
                .collect::<Vec<_>>();
            if group.is_empty() && !active {
                continue;
            }
            let summary = format!(
                "{}  ·  {}",
                if active { "Active" } else { "Done" },
                group.len()
            );
            panel = panel.child(
                row()
                    .w_full()
                    .flex_shrink_0()
                    .px(px(8.))
                    .mb(px(4.))
                    .mt(px(if active { 0. } else { 13. }))
                    .text_color(rgb(c.muted))
                    .text_size(px(13.))
                    .child(label(summary))
                    .child(space())
                    .when(active && count_waiting > 0, |v| {
                        v.child(label(format!("{count_waiting} waiting")).text_size(px(12.)))
                    }),
            );
            if group.is_empty() {
                panel = panel.child(
                    label(if board.loading {
                        "Loading subagents…"
                    } else {
                        "No active subagents"
                    })
                    .px(px(8.))
                    .py(px(4.))
                    .text_size(px(13.))
                    .text_color(rgb(c.muted))
                    .flex_shrink_0(),
                )
            }
            for (index, worker) in group {
                let id = worker.id.clone();
                let detail = subtitle(worker);
                let when = if worker.updated > 0 {
                    short_time(worker.updated)
                } else {
                    String::new()
                };
                let status = worker.status;
                let latest = if worker.answer.is_empty() {
                    &worker.task
                } else {
                    &worker.answer
                };
                panel = panel.child(
                    tile(("agent-card", index), cx, move |t, _, _| {
                        t.session.inspect_agent(&id)
                    })
                    .w_full()
                    .flex_shrink_0()
                    .p(px(15.))
                    .rounded(px(22.))
                    .border_1()
                    .border_color(rgb(c.border))
                    .bg(rgb(if self.prefs().light {
                        0xfafafa
                    } else {
                        0x212223
                    }))
                    .shadow_sm()
                    .hover(move |v| v.bg(rgb(c.raised)))
                    .child(
                        col()
                            .w_full()
                            .gap(px(6.))
                            .child(
                                row()
                                    .gap(px(7.))
                                    .child(self.indicator(status, index, c))
                                    .child(
                                        label(worker.title())
                                            .text_size(px(14.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .flex_1(),
                                    )
                                    .when(!when.is_empty(), |s| {
                                        s.child(
                                            label(when)
                                                .text_color(rgb(c.muted))
                                                .text_size(px(11.8)),
                                        )
                                    })
                                    .child(icon("chevron-right", 13., c.muted)),
                            )
                            .when(!latest.is_empty(), |v| {
                                v.child(
                                    div()
                                        .max_h(px(42.))
                                        .overflow_hidden()
                                        .text_size(px(13.5))
                                        .text_color(rgb(c.subtle))
                                        .line_height(px(20.))
                                        .child(preview(latest)),
                                )
                            })
                            .child(
                                row()
                                    .gap(px(8.))
                                    .text_size(px(12.))
                                    .child(label(status.label()).text_color(rgb(tint(status, c))))
                                    .child(space())
                                    .child(label(detail).text_color(rgb(c.muted))),
                            ),
                    ),
                )
            }
        }
        if let Some(error) = &board.error {
            panel = panel.child(
                div()
                    .text_size(px(13.))
                    .text_color(rgb(c.muted))
                    .child(error.clone()),
            )
        }
        col().w_full().flex_1().child(panel)
    }

    fn agent_detail(&self, worker: &Worker, width: f32, c: Colors, cx: &mut Cx) -> Div {
        let board = &self.session.workers;
        let body_width = (width - 40.).max(120.);
        let mut feed = col()
            .id(SharedString::from(format!("worker-{}", worker.id)))
            .w_full()
            .flex_1()
            .overflow_y_scroll()
            .p(px(18.))
            .gap(px(16.));
        let status = worker.status;
        let timeline = &board.timeline;
        let details = subtitle(worker);
        feed = feed.child(
            row()
                .w_full()
                .gap(px(5.))
                .text_size(px(12.8))
                .flex_shrink_0()
                .child(self.indicator(status, 0, c))
                .child(label(status.label()).text_color(rgb(tint(status, c))))
                .child(space())
                .child(label(details).text_color(rgb(c.muted))),
        );
        if timeline.loading {
            feed = feed.child(
                label("Loading messages…")
                    .text_size(px(13.))
                    .text_color(rgb(c.muted)),
            )
        }
        if let Some(error) = &board.history_error {
            feed = feed.child(
                div()
                    .text_color(rgb(c.muted))
                    .text_size(px(13.))
                    .child(error.clone()),
            )
        }
        if timeline.older.is_some() && !timeline.loading {
            feed = feed.child(row().justify_center().child(pill(
                "worker-older",
                "Load earlier messages",
                false,
                c,
                cx,
                |t, _, _| t.session.agent_history(true),
            )))
        }
        if !worker.task.is_empty() && !timeline.messages.iter().any(|m| m.role == Role::User) {
            feed = feed.child(
                col()
                    .w_full()
                    .gap(px(6.))
                    .flex_shrink_0()
                    .child(label("Task").text_size(px(12.5)).text_color(rgb(c.muted)))
                    .child(gpui_base::SelectableText::new(
                        "worker-task",
                        worker.task.clone(),
                    )),
            )
        }
        for (i, item) in timeline.messages.iter().enumerate() {
            if item.text.is_empty() {
                continue;
            }
            let mut block = col()
                .w(px(body_width))
                .gap(px(4.))
                .text_size(px(14.))
                .line_height(px(22.))
                .flex_shrink_0();
            match item.role {
                Role::Agent | Role::Plan => {
                    block = block.child(self.worker_answer(
                        worker,
                        &item.text,
                        Some(&item.id),
                        i,
                        c,
                        cx,
                    ))
                }
                Role::User => {
                    block = block.items_end().child(
                        div()
                            .max_w(px(body_width * 0.85))
                            .px(px(14.))
                            .py(px(9.))
                            .rounded(px(18.))
                            .text_color(rgb(0xffffff))
                            .bg(rgb(self.prefs().accent))
                            .child(typography::user_message(("worker-user", i), &item.text)),
                    )
                }
                _ => {
                    let expanded = timeline.expanded.contains(&item.id);
                    let id = item.id.clone();
                    let body = if item.role == Role::Reasoning {
                        &item.text
                    } else {
                        &item.detail
                    };
                    block = block.child(
                        tile(("worker-activity", i), cx, move |t, _, _| {
                            let open = &mut t.session.workers.timeline.expanded;
                            if !open.remove(&id) {
                                open.insert(id.clone());
                            }
                        })
                        .gap(px(7.))
                        .w_full()
                        .text_size(px(13.))
                        .text_color(rgb(if item.failed { c.bad } else { c.muted }))
                        .child(icon(
                            if item.role == Role::Reasoning {
                                "brain"
                            } else if item.edits.is_some() {
                                "file-pen-line"
                            } else {
                                "square-terminal"
                            },
                            14.,
                            c.muted,
                        ))
                        .child(
                            label(if item.role == Role::Reasoning {
                                "Thinking".to_string()
                            } else {
                                item.text.clone()
                            })
                            .flex_1(),
                        )
                        .when(!body.is_empty(), |v| {
                            v.child(icon(
                                if expanded {
                                    "chevron-up"
                                } else {
                                    "chevron-down"
                                },
                                13.,
                                c.muted,
                            ))
                        }),
                    );
                    if expanded && !body.is_empty() {
                        block = block.child(
                            div()
                                .id(("worker-output", i))
                                .w_full()
                                .max_h(px(250.))
                                .overflow_y_scroll()
                                .p(px(10.))
                                .bg(rgb(c.raised))
                                .rounded(px(10.))
                                .font_family(self.prefs().fonts.mono())
                                .text_size(px(12.5))
                                .line_height(px(19.))
                                .child(gpui_base::SelectableText::new(
                                    ("worker-content", i),
                                    body.clone(),
                                )),
                        )
                    }
                }
            }
            feed = feed.child(block)
        }
        if !worker.answer.is_empty()
            && !timeline
                .messages
                .iter()
                .any(|m| m.role == Role::Agent && m.text.trim() == worker.answer.trim())
        {
            feed = feed
                .child(label("Result").text_size(px(12.5)).text_color(rgb(c.muted)))
                .child(self.worker_answer(
                    worker,
                    &worker.answer,
                    None,
                    timeline.messages.len(),
                    c,
                    cx,
                ))
        }
        col()
            .flex_1()
            .w_full()
            .child(
                row()
                    .h(px(38.))
                    .px(px(13.))
                    .gap(px(9.))
                    .flex_shrink_0()
                    .child(button(
                        "agent-back",
                        "arrow-left",
                        "Back to subagents",
                        c,
                        cx,
                        Self::workers_back,
                    ))
                    .child(
                        label(worker.title())
                            .text_size(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .flex_1(),
                    )
                    .child(
                        label(worker.role.clone())
                            .text_color(rgb(c.muted))
                            .max_w(px(width * 0.45))
                            .text_size(px(12.)),
                    ),
            )
            .child(feed)
    }
    fn worker_answer(
        &self,
        worker: &Worker,
        text: &str,
        id: Option<&str>,
        index: usize,
        c: Colors,
        cx: &mut Cx,
    ) -> Div {
        let copy = text.to_owned();
        let target = worker.id.clone();
        let key = id.map(str::to_owned);
        let tx = self.browser.events.clone();
        let parent = self.session.active.clone();
        col()
            .w_full()
            .gap(px(4.))
            .flex_shrink_0()
            .child(
                TextView::markdown(
                    SharedString::from(format!("sub-answer-{target}-{index}")),
                    copy.clone(),
                )
                .selectable(true)
                .scrollable(false)
                .on_link_click(move |href, _, _, _| {
                    if browser::allowed(href.as_ref()) {
                        let _ = tx.try_send(WebEvent::New(href.to_string()));
                    } else {
                        let _ = tx.try_send(WebEvent::LocalLink(parent.clone(), href.to_string()));
                    }
                }),
            )
            .child(
                row()
                    .gap(px(7.))
                    .child(
                        tile(("worker-copy", index), cx, move |_, _, cx| {
                            clipboard(copy.clone(), cx)
                        })
                        .size(px(24.))
                        .justify_center()
                        .rounded(px(6.))
                        .hover(move |s| s.bg(rgb(c.raised)))
                        .child(icon("copy", 13., c.muted))
                        .tooltip(|w, cx| Tooltip::new("Copy message").build(w, cx)),
                    )
                    .child(
                        tile(("worker-add", index), cx, move |t, w, cx| {
                            t.add_worker_response(&target, key.as_deref(), w, cx)
                        })
                        .px(px(6.))
                        .h(px(25.))
                        .gap(px(6.))
                        .rounded(px(7.))
                        .hover(move |s| s.bg(rgb(c.raised)))
                        .child(icon("corner-up-left", 13., c.muted))
                        .child(
                            label("Add to chat")
                                .text_color(rgb(c.muted))
                                .text_size(px(12.5)),
                        ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::preview;
    #[test]
    fn compact_cards_hide_markup_and_keep_the_real_text() {
        assert_eq!(
            preview(
                "## Motion\nThe **composer** uses \x60ease\x60. See [the file](file:///D:/src/main.rs)"
            ),
            "Motion The composer uses ease. See the file"
        );
        assert_eq!(preview("مراجعة **النص**"), "مراجعة النص")
    }
}
