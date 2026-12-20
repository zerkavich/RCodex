use super::*;
use crate::model::agents::{Status, Worker};
use crate::model::{Role, is_work_step, is_worker_step};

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
    detail.join(" · ")
}
fn agent_icon(name: &str, size: f32, light: bool) -> Div {
    let hash = name.bytes().fold(0usize, |hash, byte| {
        hash.wrapping_mul(31).wrapping_add(usize::from(byte))
    });
    let variant = hash % crate::assets::AGENT_EMBLEM_COUNT;
    let mode = if light { "light" } else { "dark" };
    row()
        .size(px(size))
        .justify_center()
        .flex_shrink_0()
        .child(
            img(SharedString::from(format!(
                "icons/agent-emblem-{variant}-{mode}.svg"
            )))
            .size(px(size))
            .flex_shrink_0(),
        )
}

pub(super) fn worker_icons(desktop: &Desktop, items: &[&Message], _c: Colors) -> Div {
    let light = desktop.prefs().light;
    let mut seen = std::collections::HashSet::new();
    row().flex_shrink_0().gap(px(3.)).children(
        items
            .iter()
            .flat_map(|item| &item.workers)
            .filter(|worker| seen.insert(worker.id.as_str()))
            .take(3)
            .map(|worker| agent_icon(&desktop.worker_display_title(worker), 15., light)),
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
            s.child(
                row().flex_shrink_0().gap(px(3.)).children(
                    agents
                        .iter()
                        .take(5)
                        .map(|worker| agent_icon(&self.worker_display_title(worker), 15., light)),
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
        let row_fg = animation::lerp_rgb(c.muted, c.fg, h);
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
            .h(px(27. * z))
            .rounded(px(8.))
            .gap(px(8.))
            .bg(animation::fade_rgba(rgb(c.hover), h))
            .text_color(row_fg)
            .child(if m.worker_action == Some("Waited for {}") {
                row()
                    .size(px(19.))
                    .justify_center()
                    .flex_shrink_0()
                    .child(icon("clock", 14., c.muted))
            } else if crate::model::is_worker_message(m) {
                row()
                    .size(px(19.))
                    .justify_center()
                    .flex_shrink_0()
                    .child(icon("message-square", 14., c.muted))
            } else {
                worker_icons(self, &[m], c)
            })
            .child(
                label(self.activity_title(m))
                    .flex_1()
                    .text_size(px(14. * z)),
            )
            .tooltip(|w, cx| Tooltip::new(tr("View subagents")).build(w, cx)),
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
        let timeline = &board.timeline;
        let status = worker.status;
        let details = subtitle(worker);
        let details = if details.is_empty() {
            worker.role.clone()
        } else {
            details
        };
        let answer_prefix = worker.answer.trim().trim_end_matches('…').trim();
        let has_matching_answer = !answer_prefix.is_empty()
            && timeline.messages.iter().any(|m| {
                m.role == Role::Agent
                    && !m.text.trim().is_empty()
                    && (m.text.trim() == answer_prefix || m.text.trim().starts_with(answer_prefix))
            });
        let final_answer = (!worker.status.active())
            .then(|| {
                (!answer_prefix.is_empty())
                    .then(|| {
                        timeline.messages.iter().rposition(|item| {
                            item.is_answer()
                                && (item.text.trim() == answer_prefix
                                    || item.text.trim().starts_with(answer_prefix))
                        })
                    })
                    .flatten()
                    .or_else(|| timeline.messages.iter().rposition(Message::is_answer))
            })
            .flatten();
        if timeline.loading {
            feed = feed.child(
                label(tr("Loading messages…"))
                    .text_size(px(13.))
                    .text_color(rgb(c.muted)),
            )
        }
        if let Some(error) = &board.history_error {
            feed = feed.child(
                div()
                    .text_color(rgb(c.muted))
                    .text_size(px(13.))
                    .child(tr(error).to_owned()),
            )
        }
        if timeline.older.is_some() && !timeline.loading {
            feed = feed.child(row().justify_center().child(pill(
                "worker-older",
                tr("Load earlier messages"),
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
                    .child(
                        label(tr("Task"))
                            .text_size(px(12.5))
                            .text_color(rgb(c.muted)),
                    )
                    .child(gpui_base::SelectableText::new(
                        "worker-task",
                        worker.task.clone(),
                    )),
            )
        }
        for range in timeline_runs(&timeline.messages, 0, self.prefs().show_work) {
            let i = range.start;
            let item = &timeline.messages[i];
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
                        (i, final_answer == Some(i)),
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
                Role::Info | Role::Error => {
                    block = block.child(
                        div()
                            .text_color(rgb(if item.role == Role::Error {
                                c.bad
                            } else {
                                c.muted
                            }))
                            .text_size(px(13.))
                            .child(tr(&item.text).to_owned()),
                    )
                }
                Role::Reasoning => continue,
                _ if is_work_step(item) => {
                    for group in super::activity::work_groups(&timeline.messages, range) {
                        let (i, first) = group[0];
                        let workers = is_worker_step(first);
                        if group.len() == 1 && first.command.is_some() && !workers {
                            block = block.child(self.agent_activity_row(first, i, c, cx));
                            continue;
                        }
                        let items: Vec<_> = group.iter().map(|&(_, item)| item).collect();
                        if items.iter().all(|item| item.role == Role::Reasoning) {
                            continue;
                        }
                        let (title, symbol) = self.work_summary(&items, None);
                        let title = if items.len() == 1 && first.worker_action == Some(crate::model::WORKER_MESSAGE) {
                            tr("Update from 1 agent").into()
                        } else {
                            title
                        };
                        let key = format!("activity/{}", first.id);
                        let open = timeline.expanded.contains(&key);
                        let hover_text = c.strong();
                        let icon_color = if symbol == "mcp-badge" {
                            MCP_ACCENT
                        } else {
                            c.muted
                        };
                        block = block.child(
                            tile(("agent-work", i), cx, move |t, _, _| {
                                t.toggle_agent_activity(&key)
                            })
                            .h(px(22.))
                            .gap(px(6.))
                            .text_size(px(13.))
                            .text_color(rgb(c.muted))
                            .rounded(px(5.))
                            .hover(move |s| s.text_color(rgb(hover_text)))
                            .child(if workers {
                                worker_icons(self, &items, c)
                            } else {
                                row().child(icon(symbol, 14., icon_color))
                            })
                            .child(label(title).flex_initial())
                            .child(icon(
                                if open { "chevron-up" } else { "chevron-down" },
                                12.,
                                c.muted,
                            )),
                        );
                        if open {
                            let mut rows = self.work_group_rows(body_width, workers);
                            for (j, item) in group {
                                rows = rows.child(self.agent_activity_row(item, j, c, cx));
                            }
                            block = block.child(rows);
                        }
                    }
                }
                _ => block = block.child(self.agent_activity_row(item, i, c, cx)),
            }
            feed = feed.child(block)
        }
        if !worker.answer.is_empty() && !has_matching_answer {
            feed = feed
                .child(
                    label(tr("Result"))
                        .text_size(px(12.5))
                        .text_color(rgb(c.muted)),
                )
                .child(self.worker_answer(
                    worker,
                    &worker.answer,
                    None,
                    (timeline.messages.len(), !worker.status.active()),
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
                        tr("Back to subagents"),
                        c,
                        cx,
                        Self::workers_back,
                    ))
                    .child(
                        agent_icon(
                            &self.worker_display_title(worker),
                            16.,
                            self.prefs().light,
                        )
                        .id("worker-header-icon")
                        .tooltip(move |w, cx| Tooltip::new(tr(status.label())).build(w, cx)),
                    )
                    .child(
                        label(self.worker_display_title(worker))
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .min_w_0()
                            .flex_1(),
                    )
                    .child(
                        label(details)
                            .text_color(rgb(c.muted))
                            .max_w(px(width * 0.45))
                            .text_size(px(12.)),
                    ),
            )
            .child(feed)
    }
    fn toggle_agent_activity(&mut self, id: &str) {
        let expanded = &mut self.session.workers.timeline.expanded;
        if !expanded.remove(id) {
            expanded.insert(id.to_owned());
        }
    }

    fn agent_activity_row(&self, item: &Message, i: usize, c: Colors, cx: &mut Cx) -> Div {
        let open = self.session.workers.timeline.expanded.contains(&item.id);
        let id = item.id.clone();
        let body = if item.role == Role::Reasoning {
            &item.text
        } else {
            &item.detail
        };
        let workers = is_worker_step(item);
        let shell = item.command.is_some() && item.activity.is_shell();
        let expandable = shell || !body.is_empty();
        col()
            .gap(px(4.))
            .child(
                tile(("worker-activity", i), cx, move |t, _, _| {
                    t.toggle_agent_activity(&id)
                })
                .gap(px(7.))
                .w_full()
                .text_size(px(13.))
                .text_color(rgb(c.muted))
                .child(if crate::model::is_worker_message(item) {
                    row()
                        .size(px(19.))
                        .justify_center()
                        .flex_shrink_0()
                        .child(icon("message-square", 14., c.muted))
                } else if workers {
                    worker_icons(self, &[item], c)
                } else if item.sources.as_ref().is_some_and(|r| r.tool.is_some()) {
                    row().child(icon(
                        "mcp-badge",
                        14.,
                        if item.failed { c.bad } else { MCP_ACCENT },
                    ))
                } else {
                    row().child(icon(item.activity.symbol(), 14., c.muted))
                })
                .child(label(self.activity_title(item)).min_w_0().flex_1())
                .when(expandable && !workers, |row| {
                    row.child(icon(
                        if open { "chevron-up" } else { "chevron-down" },
                        13.,
                        c.muted,
                    ))
                }),
            )
            .when(open && expandable, |block| {
                if shell {
                    let (status, status_icon) = super::activity::shell_status(item);
                    block.child(
                        col()
                            .w_full()
                            .rounded(px(10.))
                            .border_1()
                            .border_color(rgb(c.shell_border))
                            .bg(rgb(c.shell))
                            .child(
                                row()
                                    .px(px(10.))
                                    .pt(px(10.))
                                    .gap(px(5.))
                                    .text_size(px(12.))
                                    .child(label("Shell").text_color(rgb(c.fg)))
                                    .child(space())
                                    .child(icon(status_icon, 12., c.muted))
                                    .child(label(status).text_color(rgb(c.muted))),
                            )
                            .child(self.agent_activity_output(
                                i,
                                if body.is_empty() {
                                    tr("No output").to_owned()
                                } else {
                                    body.clone()
                                },
                                c,
                                true,
                            )),
                    )
                } else {
                    block.child(self.agent_activity_output(i, body.clone(), c, false))
                }
            })
    }

    fn agent_activity_output(
        &self,
        i: usize,
        text: String,
        c: Colors,
        shell: bool,
    ) -> impl IntoElement {
        div()
            .id(("worker-output", i))
            .w_full()
            .max_h(px(250.))
            .overflow_y_scroll()
            .p(px(10.))
            .when(!shell, |output| output.bg(rgb(c.raised)).rounded(px(10.)))
            .font_family(self.prefs().fonts.mono())
            .text_size(px(12.))
            .line_height(px(19.))
            .child(gpui_base::SelectableText::new(("worker-content", i), text))
    }

    fn worker_answer(
        &self,
        worker: &Worker,
        text: &str,
        id: Option<&str>,
        (index, final_answer): (usize, bool),
        c: Colors,
        cx: &mut Cx,
    ) -> Div {
        let copy = text.to_owned();
        let target = worker.id.clone();
        let key = id.map(str::to_owned);
        let tx = self.browser.events.clone();
        let parent = self.session.active.clone();
        let hover = SharedString::from(format!("worker-answer-{index}"));
        col()
            .group(hover.clone())
            .w_full()
            .gap(px(4.))
            .flex_shrink_0()
            .child(
                chat_markdown_style(
                    TextView::markdown(
                        SharedString::from(format!("sub-answer-{target}-{index}")),
                        copy.clone(),
                    )
                    .selectable(true)
                    .scrollable(false),
                    c,
                    self.prefs().zoom,
                    self.prefs().light,
                )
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
                    .when(!final_answer, |row| {
                        row.opacity(0.).group_hover(hover, |s| s.opacity(1.))
                    })
                    .child(
                        tile(("worker-copy", index), cx, move |_, _, cx| {
                            clipboard(copy.clone(), cx)
                        })
                        .size(px(24.))
                        .justify_center()
                        .rounded(px(6.))
                        .hover(move |s| s.bg(rgb(c.raised)))
                        .child(icon("copy", 13., c.muted))
                        .tooltip(|w, cx| Tooltip::new(tr("Copy message")).build(w, cx)),
                    )
                    .when(!final_answer, |row| {
                        row.child(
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
                                label(tr("Add to chat"))
                                    .text_color(rgb(c.muted))
                                    .text_size(px(12.5)),
                            ),
                        )
                    }),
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
