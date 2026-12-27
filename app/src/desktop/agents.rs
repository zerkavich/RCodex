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
pub(super) fn subtitle(worker: &Worker) -> String {
    let mut detail = Vec::new();
    if !worker.model.is_empty() {
        detail.push(display_model(&worker.model))
    }
    if !worker.effort.is_empty() {
        detail.push(effort_label(&worker.effort))
    }
    detail.join(" · ")
}
pub(super) fn agent_icon(name: &str, size: f32, light: bool, scale: f32) -> Div {
    let hash = name.bytes().fold(0usize, |hash, byte| {
        hash.wrapping_mul(31).wrapping_add(usize::from(byte))
    });
    let variant = hash % crate::assets::AGENT_EMBLEM_COUNT;
    let device_px = (size * scale.max(1.)).round().clamp(14., 64.) as u32;
    row()
        .size(px(size))
        .justify_center()
        .flex_shrink_0()
        .child(
            img(crate::assets::agent_emblem_image(variant, light, device_px))
                .size(px(size))
                .flex_shrink_0(),
        )
}

pub(super) fn worker_icons(desktop: &Desktop, items: &[&Message], _c: Colors) -> Div {
    let light = desktop.prefs().light;
    let scale = desktop.last_scale;
    let mut seen = std::collections::HashSet::new();
    row().flex_shrink_0().gap(px(3.)).children(
        items
            .iter()
            .flat_map(|item| &item.workers)
            .filter(|worker| seen.insert(worker.id.as_str()))
            .take(3)
            .map(|worker| agent_icon(&desktop.worker_display_title(worker), 15., light, scale)),
    )
}

impl Desktop {
    pub(super) fn agents_summary(&self, c: Colors, cx: &mut Cx) -> Tile {
        let board = &self.session.workers;
        let agents = if board.parent == self.session.active {
            board.agents.as_slice()
        } else {
            &[]
        };
        let active = agents
            .iter()
            .filter(|worker| worker.status.active())
            .count();
        let completed = agents
            .iter()
            .filter(|worker| worker.status == Status::Done)
            .count();
        let done = crate::i18n::message("Done: {}", completed);
        let status = if active > 0 {
            format!(
                "{} · {done}",
                crate::i18n::message("In progress: {}", active)
            )
        } else {
            done
        };
        tile("summary-subagents", cx, |t, w, cx| {
            t.open_panel(Panel::Agents, w, cx);
            t.session.workers.back();
        })
        .w_full()
        .gap(px(7.))
        .h(px(32.))
        .px(px(6.))
        .rounded_md()
        .hover(move |s| s.bg(rgb(c.hover)))
        .when(!agents.is_empty(), |s| {
            let light = self.prefs().light;
            let scale = self.last_scale;
            s.child(
                row().flex_shrink_0().gap(px(3.)).children(
                    agents
                        .iter()
                        .take(5)
                        .map(|worker| {
                            agent_icon(&self.worker_display_title(worker), 15., light, scale)
                        }),
                ),
            )
        })
        .child(
            label(status)
                .flex_1()
                .text_size(px(13.))
                .text_color(rgb(c.muted)),
        )
    }

    pub(super) fn activity_title(&self, item: &Message) -> String {
        crate::i18n::activity_title_with(item, |worker| self.worker_display_title(worker))
    }

    pub(super) fn worker_display_title(&self, worker: &Worker) -> String {
        let label = self
            .chat()
            .messages
            .iter()
            .rev()
            .flat_map(|item| &item.workers)
            .filter(|event| event.id == worker.id && !event.name.trim().is_empty());
        let mut path_label = None;
        for event in label {
            if !event.name_from_path {
                return crate::i18n::worker_title(event);
            }
            if path_label.is_none() {
                path_label = Some(event);
            }
        }
        let current = self
            .session
            .workers
            .agents
            .iter()
            .find(|agent| agent.id == worker.id);
        crate::i18n::worker_title(path_label.or(current).unwrap_or(worker))
    }

    pub(super) fn worker_message(&self, m: &Message, i: usize, width: f32, cx: &mut Cx) -> Div {
        let target = if m.workers.len() == 1 {
            Some(m.workers[0].id.clone())
        } else {
            None
        };
        let c = self.colors();
        let z = self.prefs().zoom;
        let hkey = SharedString::from(format!("worker-row-{i}"));
        let hcb = hkey.clone();
        let h = self.motion.hover_progress(&hkey);
        let row_fg = animation::lerp_rgb(c.muted, c.strong(), h);
        col().w(px(width)).mb(px(12. * z)).flex_shrink_0().child(
            tile(("worker-item", i), cx, move |t, w, cx| {
                t.open_panel(Panel::Agents, w, cx);
                if let Some(id) = &target {
                    t.session.inspect_agent(id)
                }
            })
            .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                t.motion.set_hover(hcb.clone(), *inside);
                cx.notify();
            }))
            .w_full()
            .h(px(24. * z))
            .gap(px(8.))
            .text_color(row_fg)
            .child(if m.worker_action == Some("Waited for {}") {
                row()
                    .size(px(19.))
                    .justify_center()
                    .flex_shrink_0()
                    .child(
                        svg()
                            .path("icons/clock.svg")
                            .size(px(14.))
                            .flex_shrink_0()
                            .text_color(row_fg),
                    )
            } else if crate::model::is_worker_message(m) {
                row()
                    .size(px(19.))
                    .justify_center()
                    .flex_shrink_0()
                    .child(
                        svg()
                            .path("icons/message-square.svg")
                            .size(px(14.))
                            .flex_shrink_0()
                            .text_color(row_fg),
                    )
            } else {
                worker_icons(self, &[m], c)
            })
            .child(
                label(self.activity_title(m))
                    .flex_1()
                    .text_size(px(14. * z)),
            )
            .tooltip_show_delay(std::time::Duration::from_millis(200))
            .tooltip(move |w, cx| fast_tooltip(tr("View subagents"), None, c, c.bg == 0xffffff, w, cx)),
        )
    }
    pub(super) fn workers_back(&mut self, w: &mut Win, cx: &mut Cx) {
        self.session.workers.back();
        self.agent_scroll = ScrollHandle::new();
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
    pub(super) fn agents_panel(&self, width: f32, c: Colors, w: &Win, cx: &mut Cx) -> Div {
        let board = &self.session.workers;
        if board.parent != self.session.active {
            return col();
        }
        if let Some(current) = board.current() {
            return self.agent_detail(current, width, c, w, cx);
        }
        let mut panel = col()
            .id("workers")
            .w_full()
            .flex_1()
            .overflow_y_scroll()
            .px(px(16.))
            .py(px(20.))
            .gap(px(4.));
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
            if group.is_empty() {
                continue;
            }
            let summary = crate::i18n::message(
                if active {
                    "Active · {}"
                } else {
                    "Completed · {}"
                },
                group.len(),
            );
            panel = panel.child(
                row()
                    .w_full()
                    .flex_shrink_0()
                    .px(px(8.))
                    .mb(px(6.))
                    .mt(px(if active { 0. } else { 18. }))
                    .text_color(rgb(c.muted))
                    .text_size(px(13.))
                    .child(label(summary))
                    .child(space())
                    .when(active && count_waiting > 0, |v| {
                        v.child(
                            label(crate::i18n::message("Waiting · {}", count_waiting))
                                .text_size(px(12.)),
                        )
                    }),
            );
            for (index, worker) in group {
                let id = worker.id.clone();
                let when = if worker.updated > 0 {
                    let elapsed = short_time(worker.updated);
                    if elapsed.starts_with(|ch: char| ch.is_ascii_digit()) {
                        format!("-{elapsed}")
                    } else {
                        elapsed
                    }
                } else {
                    String::new()
                };
                let latest = if !worker.answer.trim().is_empty() {
                    worker.answer.as_str()
                } else if !worker.task.trim().is_empty() {
                    worker.task.as_str()
                } else if !worker.role.trim().is_empty() {
                    worker.role.as_str()
                } else {
                    tr(worker.status.label())
                };
                let snippet = preview(latest);
                panel = panel.child(
                    tile(("agent-card", index), cx, move |t, _, _| {
                        t.agent_scroll = ScrollHandle::new();
                        t.session.inspect_agent(&id)
                    })
                    .w_full()
                    .flex_shrink_0()
                    .px(px(8.))
                    .py(px(8.))
                    .gap(px(12.))
                    .items_center()
                    .rounded(px(8.))
                    .hover(move |v| v.bg(rgb(c.hover)))
                    .child(agent_icon(
                        &self.worker_display_title(worker),
                        22.,
                        self.prefs().light,
                        self.last_scale,
                    ))
                    .child(
                        col()
                            .flex_1()
                            .w_full()
                            .min_w_0()
                            .overflow_hidden()
                            .gap(px(1.))
                            .child(
                                row()
                                    .w_full()
                                    .min_h(px(22.))
                                    .gap(px(8.))
                                    .child(
                                        label(self.worker_display_title(worker))
                                            .text_size(px(13.))
                                            .text_color(rgb(c.fg))
                                            .flex_1(),
                                    )
                                    .when(!when.is_empty(), |s| {
                                        s.child(
                                            label(when)
                                                .flex_shrink_0()
                                                .text_color(rgb(c.muted))
                                                .text_size(px(12.)),
                                        )
                                    }),
                            )
                            .when(!snippet.is_empty(), |v| {
                                v.child(
                                    label(snippet)
                                        .w_full()
                                        .min_w_0()
                                        .text_size(px(13.))
                                        .line_height(px(19.))
                                        .text_color(rgb(c.muted)),
                                )
                            }),
                    ),
                )
            }
        }
        if board.agents.is_empty() {
            panel = panel.child(
                label(tr(if board.loading {
                    "Loading subagents…"
                } else {
                    "No subagents"
                }))
                .px(px(8.))
                .text_size(px(13.))
                .text_color(rgb(c.muted)),
            );
        }
        if let Some(error) = &board.error {
            panel = panel.child(
                div()
                    .text_size(px(13.))
                    .text_color(rgb(c.muted))
                    .child(tr(error).to_owned()),
            )
        }
        col().w_full().flex_1().child(panel)
    }

    fn agent_detail(&self, worker: &Worker, width: f32, c: Colors, w: &Win, cx: &mut Cx) -> Div {
        let board = &self.session.workers;
        let margin = if width < 420. { 16. } else { 20. };
        let body_width = (width - margin * 2. - 10.).clamp(140., 768.);
        let scroll_handle = self.agent_scroll.clone();
        let wheel_key = SharedString::from(format!("agent-feed-wheel/{}", worker.id));
        let mut feed = col()
            .id(SharedString::from(format!("worker-{}", worker.id)))
            .w_full()
            .flex_1()
            .items_center()
            .overflow_y_scroll()
            .track_scroll(&self.agent_scroll)
            .on_scroll(cx.listener(move |t, e: &ScrollEvent, _, cx| {
                if let ScrollDelta::Lines(delta) = e.delta
                    && delta.y.abs() > 0.001
                {
                    let jumped = f32::from(e.delta.pixel_delta(px(21. * t.prefs().zoom)).y);
                    let reduced = t.motion.reduced;
                    if t.motion.absorb_nested_wheel(
                        wheel_key.clone(),
                        &scroll_handle,
                        jumped,
                        delta.y * 42.,
                        reduced,
                    ) {
                        cx.notify();
                    }
                } else {
                    t.motion.cancel_nested_wheel();
                }
            }))
            .pt(px(14.))
            .pb(px(24.));
        let timeline = &board.timeline;
        let answer_prefix = worker.answer.trim().trim_end_matches('…').trim();
        let has_matching_answer = !answer_prefix.is_empty()
            && timeline.messages.iter().any(|m| {
                m.role == Role::Agent
                    && !m.text.trim().is_empty()
                    && (m.text.trim() == answer_prefix || m.text.trim().starts_with(answer_prefix))
            });
        if timeline.loading {
            feed = feed.child(
                row()
                    .w(px(body_width))
                    .mb(px(10.))
                    .gap(px(8.))
                    .child(self.spinner(94100, c.muted))
                    .child(
                        label(tr("Loading messages…"))
                            .text_size(px(13.))
                            .text_color(rgb(c.muted)),
                    ),
            )
        }
        if let Some(error) = &board.history_error {
            feed = feed.child(
                div()
                    .w(px(body_width))
                    .mb(px(10.))
                    .text_color(rgb(c.muted))
                    .text_size(px(13.))
                    .child(tr(error).to_owned()),
            )
        }
        if timeline.older.is_some() && !timeline.loading {
            feed = feed.child(
                row().w(px(body_width)).mb(px(12.)).justify_center().child(pill(
                    "worker-older",
                    tr("Load earlier messages"),
                    false,
                    c,
                    cx,
                    |t, _, _| t.session.agent_history(true),
                )),
            )
        }
        if !worker.task.is_empty() && !timeline.messages.iter().any(|m| m.role == Role::User) {
            let task_id = format!("worker-task/{}", worker.id);
            let task_msg = Message::new(&task_id, Role::User, &worker.task);
            feed = feed.child(self.message_with_footer_in(
                (conversation::ChatSource::Subagent, false),
                &task_msg,
                usize::MAX - 2 - conversation::ChatSource::Subagent.id_offset(),
                body_width,
                w,
                cx,
            ));
        }
        feed = feed.children(self.render_timeline_rows(
            conversation::ChatSource::Subagent,
            0,
            None,
            body_width,
            w,
            cx,
        ));
        if !worker.answer.is_empty() && !has_matching_answer {
            let answer_id = format!("worker-result/{}", worker.id);
            let answer_msg = Message::new(&answer_id, Role::Agent, &worker.answer);
            feed = feed.child(self.message_with_footer_in(
                (conversation::ChatSource::Subagent, !worker.status.active()),
                &answer_msg,
                timeline.messages.len(),
                body_width,
                w,
                cx,
            ));
        }
        col()
            .relative()
            .flex_1()
            .w_full()
            .child(feed)
            .child(scroll::rail(
                "agent-scrollbar",
                &self.agent_scroll,
                true,
                self.prefs().light,
                None,
            ))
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
