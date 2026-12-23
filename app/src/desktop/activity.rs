//! Compact tool activity. Each run, command and output block can be expanded separately.
use super::*;
use crate::model::Role;
use std::ops::Range;

pub(super) fn activity_tint(message: &Message, c: Colors) -> u32 {
    if message.running && !message.failed {
        c.subtle
    } else {
        c.muted
    }
}

pub(super) fn file_link(tile: Tile, group: SharedString, c: Colors) -> Tile {
    tile.border_b_1()
        .border_dashed()
        .border_color(rgba(0x00000000))
        .group_hover(group, move |s| s.border_color(rgb(c.strong())))
}
#[derive(Default)]
pub(super) struct ShellScroll {
    views: std::cell::RefCell<std::collections::VecDeque<Output>>,
}
struct Output {
    thread: String,
    command: String,
    revision: u64,
    scroll: ScrollHandle,
}
impl ShellScroll {
    fn get(&self, thread: &str, message: &Message) -> ScrollHandle {
        let mut entries = self.views.borrow_mut();
        let index = entries
            .iter()
            .position(|v| v.thread == thread && v.command == message.id);
        let revision = message.output_revision;
        let out = if let Some(i) = index {
            let mut old = entries.remove(i).unwrap();
            let tail = f32::from(old.scroll.max_offset().y + old.scroll.offset().y) < 12.;
            if tail && old.revision != revision {
                old.scroll.scroll_to_bottom()
            }
            old.revision = revision;
            old
        } else {
            let scroll = ScrollHandle::new();
            scroll.scroll_to_bottom();
            Output {
                thread: thread.into(),
                command: message.id.clone(),
                scroll,
                revision,
            }
        };
        let handle = out.scroll.clone();
        entries.push_front(out);
        entries.truncate(128);
        handle
    }
}
pub(super) fn shell_status(msg: &Message) -> (String, &'static str) {
    if msg.running {
        (tr("Running").to_owned(), "clock")
    } else if msg.failed || msg.exit_code.is_some_and(|code| code != 0) {
        let label = msg.exit_code.map_or_else(
            || tr("Failed").to_owned(),
            |code| crate::i18n::message("Exit code {}", code),
        );
        (label, "x")
    } else {
        (tr("Успех").to_owned(), "check")
    }
}

fn shell_text(detail: &str) -> (String, usize) {
    let mut columns = 0;
    let mut lines = detail.lines().rev();
    let mut preview = lines
        .by_ref()
        .take(2800)
        .map(|line| {
            let text = if let Some((start, _)) = line
                .char_indices()
                .nth(1600)
                .filter(|_| line.chars().count() > 2400)
            {
                let end = line
                    .char_indices()
                    .rev()
                    .nth(798)
                    .map(|(i, _)| i)
                    .unwrap_or(line.len());
                format!("{}…{}", &line[..start], &line[end..])
            } else {
                line.to_owned()
            };
            columns = columns.max(
                text.chars()
                    .map(|v| {
                        if v == '\t' {
                            4
                        } else if v as u32 > 0x2e80 {
                            2
                        } else {
                            1
                        }
                    })
                    .sum::<usize>(),
            );
            text
        })
        .collect::<Vec<_>>();
    if lines.next().is_some() {
        preview.push("[… earlier lines hidden …]".into())
    }
    preview.reverse();
    (preview.join("\n"), columns)
}
pub(super) fn work_groups(
    messages: &[Message],
    range: Range<usize>,
) -> Vec<Vec<(usize, &Message)>> {
    let worker_key = |w: &crate::model::agents::Worker| -> String {
        if !w.id.is_empty() {
            w.id.clone()
        } else {
            w.title()
        }
    };
    let turn = messages.get(range.start).and_then(Message::turn_id);
    let turn_begin = if let Some(turn_id) = turn {
        messages[..range.start]
            .iter()
            .position(|m| m.turn_id() == Some(turn_id))
            .unwrap_or(range.start)
    } else {
        messages[..range.start]
            .iter()
            .rposition(|m| m.role == Role::User)
            .map_or(0, |i| i + 1)
    };
    let mut finished_workers = std::collections::HashSet::<String>::new();
    for prev in &messages[turn_begin..range.start] {
        if let Some(turn_id) = turn
            && prev.turn_id() != Some(turn_id)
        {
            continue;
        }
        if !crate::model::is_worker_step(prev) || crate::model::is_worker_update(prev) {
            continue;
        }
        match prev.worker_action {
            Some("{} finished" | "{} closed") => {
                for w in &prev.workers {
                    finished_workers.insert(worker_key(w));
                }
            }
            Some("{} started" | "{} starting" | "{} resumed") => {
                for w in &prev.workers {
                    finished_workers.remove(&worker_key(w));
                }
            }
            _ => {}
        }
    }
    let mut tools = Vec::new();
    let mut workers = Vec::new();
    for i in range {
        let item = &messages[i];
        if item.role == Role::Reasoning && item.text.trim().is_empty() {
            continue;
        }
        if crate::model::is_worker_step(item) {
            if !crate::model::is_worker_update(item) {
                let duplicate_done =
                    matches!(item.worker_action, Some("{} finished" | "{} closed"))
                        && !item.workers.is_empty()
                        && item
                            .workers
                            .iter()
                            .all(|w| finished_workers.contains(&worker_key(w)));
                if duplicate_done {
                    continue;
                }
                match item.worker_action {
                    Some("{} finished" | "{} closed") => {
                        for w in &item.workers {
                            finished_workers.insert(worker_key(w));
                        }
                    }
                    Some("{} started" | "{} starting" | "{} resumed") => {
                        for w in &item.workers {
                            finished_workers.remove(&worker_key(w));
                        }
                    }
                    _ => {}
                }
                workers.push((i, item));
            }
        } else {
            tools.push((i, item));
        }
    }
    if tools.iter().any(|(_, item)| item.role != Role::Reasoning) {
        tools.retain(|(_, item)| item.role != Role::Reasoning);
    } else if !workers.is_empty() {
        tools.clear();
    }
    let mut groups: Vec<_> = [tools, workers]
        .into_iter()
        .filter(|items| !items.is_empty())
        .collect();
    groups.sort_by_key(|items| items[0].0);
    groups
}

impl Desktop {
    pub(super) fn work_summary(
        &self,
        items: &[&Message],
        live_phase: Option<&str>,
    ) -> (String, &'static str) {
        let worker_group = crate::model::is_worker_step(items[0]);
        let active = items.iter().rev().find(|m| m.running);
        let mut integrations = Vec::new();
        for server in items
            .iter()
            .filter_map(|m| m.sources.as_ref().and_then(|s| s.server.as_deref()))
        {
            let name = crate::model::sources::humanize_integration(server);
            if !name.is_empty() && !integrations.contains(&name) {
                integrations.push(name);
            }
        }
        let files = items
            .iter()
            .filter(|m| !m.failed)
            .filter_map(|m| m.edits.as_ref())
            .flat_map(|set| set.files.iter().map(|file| file.file()))
            .collect::<std::collections::HashSet<_>>()
            .len();
        let commands = items
            .iter()
            .filter(|m| m.command.is_some() && m.activity.is_shell())
            .count();
        let mut steps = Vec::new();
        if !integrations.is_empty() {
            steps.push(crate::i18n::message(
                "Used {} integration",
                integrations.join(", "),
            ));
        }
        for (n, one, many, forms) in [
            (
                files,
                "Edited {} file",
                "Edited {} files",
                ["файл", "файла", "файлов"],
            ),
            (
                commands,
                "Ran {} command",
                "Ran {} commands",
                ["команду", "команды", "команд"],
            ),
        ] {
            if n > 0 {
                steps.push(crate::i18n::counted_action(n, one, many, forms));
            }
        }
        let title = if worker_group {
            self.worker_summary(items)
        } else if let Some(phase) = live_phase.filter(|p| !p.trim().is_empty())
            && active.is_some()
        {
            phase.to_owned()
        } else if let Some(active) = active {
            self.activity_title(active)
        } else if steps.is_empty() {
            if items.iter().all(|m| m.role == Role::Reasoning) {
                tr("Reasoning").to_owned()
            } else if items.iter().all(|m| m.command.is_some()) {
                tr(commands::summarize(items).1).to_owned()
            } else {
                crate::i18n::counted_action(
                    items.len(),
                    "{} step",
                    "{} steps",
                    ["шаг", "шага", "шагов"],
                )
            }
        } else {
            steps.join(" · ")
        };
        let symbol = if active.is_some() {
            "clock"
        } else if !integrations.is_empty() {
            "mcp-badge"
        } else if files != 0 {
            "pencil"
        } else if commands != 0 {
            "square-terminal"
        } else if worker_group {
            "users-round"
        } else {
            "brain"
        };
        (title, symbol)
    }

    fn worker_summary(&self, items: &[&Message]) -> String {
        let mut finished = Vec::new();
        for item in items
            .iter()
            .filter(|item| item.worker_action == Some("{} finished"))
        {
            for worker in &item.workers {
                let name = self.worker_display_title(worker);
                if !finished.contains(&name) {
                    finished.push(name);
                }
            }
        }
        let join_names = |names: &[String]| -> String {
            match names.split_last() {
                Some((last, [])) => last.clone(),
                Some((last, earlier)) => format!("{} {} {}", earlier.join(", "), tr("and"), last),
                None => String::new(),
            }
        };
        if !finished.is_empty() {
            return if finished.len() == 1 {
                crate::i18n::message("{} finished", &finished[0])
            } else {
                crate::i18n::message("{} finished working", join_names(&finished))
            };
        }
        let mut seen = HashSet::new();
        let names: Vec<_> = items
            .iter()
            .flat_map(|item| &item.workers)
            .filter(|worker| seen.insert(worker.id.as_str()))
            .map(|worker| self.worker_display_title(worker))
            .collect();
        match names.len() {
            0 => tr("Subagents").to_owned(),
            1 => crate::i18n::message("{} started", &names[0]),
            _ => crate::i18n::message("{} started working", join_names(&names)),
        }
    }

    pub(super) fn thinking(&self, width: f32, w: &Win) -> Div {
        let c = self.colors();
        let tail = if self.last_bounds.1 > 560. { 26. } else { 0. };
        let words = row()
            .w(px(width))
            .h(px(23. + tail))
            .pb(px(tail))
            .flex_shrink_0()
            .text_color(rgb(c.muted))
            .text_size(px(14. * self.prefs().zoom));
        let text: SharedString = self
            .chat()
            .live_phase
            .clone()
            .filter(|p| !p.trim().is_empty())
            .unwrap_or_else(|| tr("Thinking").to_owned())
            .into();
        if self.motion.reduced {
            return words.child(text);
        }
        // Keep the entire word in a single shaping run so glyphs remain kerned
        // while the highlight moves across the label.
        let size = 14.08 * self.prefs().zoom;
        let run = TextRun {
            len: text.len(),
            font: font(self.prefs().fonts.body()),
            color: rgb(c.muted).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let layout = w
            .text_system()
            .shape_line(text.clone(), px(size), &[run], None);
        let width = f32::from(layout.width).max(1.);
        let samples = text
            .char_indices()
            .map(|(start, ch)| {
                let end = start + ch.len_utf8();
                let center = (f32::from(layout.x_for_index(start))
                    + f32::from(layout.x_for_index(end)))
                    / (width * 2.);
                (start..end, center)
            })
            .collect::<Vec<_>>();
        words.child(
            div().relative().top(px(0.8)).with_animation(
                "thinking-sheen",
                Animation::new(Duration::from_millis(2000))
                    .repeat_synced()
                    .with_max_fps(60.),
                move |node, t| {
                    let highlights = samples.iter().map(|(range, center)| {
                        let strength = crate::motion::shimmer(t, *center);
                        let channel = |shift: u32| {
                            let from = ((c.muted >> shift) & 255) as f32;
                            let to = ((c.fg >> shift) & 255) as f32;
                            (from + (to - from) * strength).round() as u32
                        };
                        let color = channel(16) << 16 | channel(8) << 8 | channel(0);
                        (
                            range.clone(),
                            HighlightStyle {
                                color: Some(rgb(color).into()),
                                ..Default::default()
                            },
                        )
                    });
                    node.child(StyledText::new(text.clone()).with_highlights(highlights))
                },
            ),
        )
    }
    pub(super) fn toggle_activity(&mut self, id: &str) {
        self.toggle_activity_in(conversation::ChatSource::Main, id)
    }
    pub(super) fn open_activity(&self, id: &str) -> bool {
        self.open_activity_in(conversation::ChatSource::Main, id)
    }
    pub(super) fn toggle_activity_in(&mut self, src: conversation::ChatSource, id: &str) {
        let was_open = self.open_activity_in(src, id);
        let selected = &mut self.source_chat_mut(src).expanded;
        if !selected.remove(id) {
            selected.insert(id.to_string());
        }
        let motion_key = src.disclosure_key(id);
        self.motion.toggle_ui_disclosure(&motion_key, was_open);
    }
    pub(super) fn open_activity_in(&self, src: conversation::ChatSource, id: &str) -> bool {
        self.source_chat(src).expanded.contains(id) == self.prefs().compact_tools
    }
    pub(super) fn reveal(&self, content: Div, key: (&'static str, usize)) -> AnyElement {
        if self.motion.reduced {
            return content.into_any_element();
        }
        content
            .with_animation(
                key,
                Animation::new(Duration::from_millis(220)).with_easing(crate::motion::snappy),
                |node, t| node.relative().top(px((t - 1.) * 5.)).opacity(t),
            )
            .into_any_element()
    }
    pub(super) fn work_group_rows(&self, width: f32, _workers: bool) -> Div {
        let border = self.colors().border;
        col()
            .flex_shrink_0()
            .mt(px(4. * self.prefs().zoom))
            .ml(px(7.))
            .w(px((width - 7.).max(0.)))
            .border_l_1()
            .border_color(rgb(border))
            .pl(px(12.))
            .gap(px(8. * self.prefs().zoom))
    }

    pub(super) fn commands_in(
        &self,
        src: conversation::ChatSource,
        range: Range<usize>,
        width: f32,
        w: &Win,
        cx: &mut Cx,
    ) -> Div {
        let chat = self.source_chat(src);
        let groups = work_groups(&chat.messages, range.clone());
        if groups.is_empty() {
            return div();
        }
        let last_non_worker = (chat.turn.is_some() && range.end == chat.messages.len())
            .then(|| {
                groups
                    .iter()
                    .rposition(|g| !crate::model::is_worker_step(g[0].1))
            })
            .flatten();
        let before_user = chat
            .messages
            .get(range.end)
            .is_some_and(|m| m.role == Role::User);
        col()
            .w(px(width))
            .flex_shrink_0()
            .gap(px(10. * self.prefs().zoom))
            .mb(px(if before_user {
                28. * self.prefs().zoom
            } else {
                14. * self.prefs().zoom
            }))
            .children(groups.iter().enumerate().map(|(gi, group)| {
                let phase = (last_non_worker == Some(gi))
                    .then_some(chat.live_phase.as_deref())
                    .flatten();
                self.command_group_in(src, group, width, phase, w, cx)
            }))
    }

    fn command_group_in(
        &self,
        src: conversation::ChatSource,
        group: &[(usize, &Message)],
        width: f32,
        live_phase: Option<&str>,
        w: &Win,
        cx: &mut Cx,
    ) -> Div {
        let start = group[0].0;
        let start_ix = start + src.id_offset();
        let c = self.colors();
        let z = self.prefs().zoom;
        let code = z * self.prefs().fonts.scale();
        let mut parent = col()
            .w(px(width))
            .flex_shrink_0()
            .text_size(px(14. * z))
            .line_height(px(22. * z))
            .text_color(rgb(c.muted));
        let items: Vec<_> = group.iter().map(|&(_, item)| item).collect();
        let worker_group = crate::model::is_worker_step(items[0]);
        let grouped = group.len() > 1 || items[0].role == Role::Reasoning;
        let mut list = col().w_full().flex_shrink_0();
        let mut group_progress = 1.;
        if grouped {
            let (title, symbol) = self.work_summary(&items, live_phase);
            let key = format!("commands/{}", items[0].id);
            let open = self.open_activity_in(src, &key);
            group_progress = self
                .motion
                .ui_disclosure_progress(&src.disclosure_key(&key), open);
            let hover_text = c.strong();
            let hkey = SharedString::from(format!("{}-cmd-grp-{start}", src.prefix()));
            let hcb = hkey.clone();
            let h = self.motion.hover_progress(&hkey);
            let row_fg = animation::lerp_rgb(c.muted, hover_text, h);
            let chev_fg = animation::lerp_rgb(c.muted, c.fg, h);
            let icon_color = if symbol == "mcp-badge" {
                MCP_ACCENT
            } else {
                c.muted
            };
            parent = parent.child(
                tile(("commands", start_ix), cx, move |t, _, _| {
                    t.toggle_activity_in(src, &key)
                })
                .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                    t.motion.set_hover(hcb.clone(), *inside);
                    cx.notify();
                }))
                .w_full()
                .h(px(24. * z))
                .gap(px(6.))
                .text_color(row_fg)
                .child(if worker_group {
                    super::agents::worker_icons(self, &items, c)
                } else {
                    row().child(icon(symbol, 14., icon_color))
                })
                .child(label(title).flex_initial())
                .child(
                    svg()
                        .path(format!(
                            "icons/{}.svg",
                            if open { "chevron-up" } else { "chevron-down" }
                        ))
                        .size(px(12.))
                        .flex_shrink_0()
                        .text_color(chev_fg),
                ),
            );
            if !open && group_progress <= 0.005 {
                return parent;
            }
            list = self.work_group_rows(width, worker_group);
        }
        let first_reasoning = items
            .iter()
            .all(|m| m.role == Role::Reasoning)
            .then_some(start);
        for &(i, msg) in group {
            let id_ix = i + src.id_offset();
            if msg.command.is_none() {
                let row_width = if grouped {
                    (width - 20.).max(0.)
                } else {
                    width
                };
                let row = if msg.role == Role::Reasoning {
                    if first_reasoning != Some(i) {
                        continue;
                    }
                    let mut summary = msg.clone();
                    summary.text = items
                        .iter()
                        .filter(|m| m.role == Role::Reasoning && !m.text.trim().is_empty())
                        .map(|m| m.text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n\n");
                    if summary.text.trim().is_empty() {
                        continue;
                    }
                    self.message_in(src, &summary, i, row_width, w, cx)
                } else if crate::model::is_worker_step(msg) {
                    self.worker_message(msg, id_ix, row_width, cx)
                } else if let Some(edits) = msg.edits.as_deref() {
                    if grouped {
                        self.compact_edit_message_in(src, msg, edits, i, cx)
                    } else {
                        self.edit_message_in(src, msg, edits, i, row_width, cx)
                    }
                } else {
                    self.message_in(src, msg, i, row_width, w, cx)
                };
                list = list.child(row.mb_0());
                continue;
            }
            let key = msg.id.clone();
            let open = self.open_activity_in(src, &key);
            let shell_p = self
                .motion
                .ui_disclosure_progress(&src.disclosure_key(&key), open);
            let tint = activity_tint(msg, c);
            let name = SharedString::from(format!("{}-command-{i}", src.prefix()));
            let hover_group = name.clone();
            let hover_cb = name.clone();
            let h = self.motion.hover_progress(&name);
            let row_fg = animation::lerp_rgb(tint, c.strong(), h);
            let chev_opacity = if open { 1. } else { h };
            let mut wrap = col().w_full().flex_shrink_0().child(
                tile(("command-label", id_ix), cx, move |t, _, _| {
                    t.toggle_activity_in(src, &key)
                })
                .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                    t.motion.set_hover(hover_cb.clone(), *inside);
                    cx.notify();
                }))
                .group(hover_group.clone())
                .w_full()
                .h(px(24. * z))
                .gap(px(10.))
                .text_color(row_fg)
                .child(
                    svg()
                        .path(format!("icons/{}.svg", msg.activity.symbol()))
                        .size(px(14.))
                        .flex_shrink_0()
                        .text_color(row_fg),
                )
                .child({
                    let title_text = crate::i18n::activity_title(msg);
                    if let Some(target_path) = msg.activity.target().map(str::to_owned) {
                        let tip = target_path.clone();
                        let name = crate::model::file_name(&target_path);
                        let (before, after) = title_text
                            .rsplit_once(&name)
                            .map_or_else(|| (format!("{title_text} "), String::new()), |(a, b)| {
                                (a.to_owned(), b.to_owned())
                            });
                        row()
                            .flex_1()
                            .min_w_0()
                            .relative()
                            .top(px(-0.75))
                            .left(px(0.8))
                            .child(label(before))
                            .child(
                                file_link(
                                    tile(("activity-file-link", id_ix), cx, move |t, w, cx| {
                                        t.open_file_in_panel(&target_path, w, cx)
                                    })
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .min_w_0()
                                    .text_color(row_fg),
                                    hover_group.clone(),
                                    c,
                                )
                                .child(label(name))
                                .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)),
                            )
                            .child(label(after))
                            .into_any_element()
                    } else {
                        label(title_text)
                            .relative()
                            .top(px(-0.75))
                            .left(px(0.8))
                            .flex_1()
                            .into_any_element()
                    }
                })
                .when_some(msg.activity.target(), |v, path| {
                    let target = path.to_owned();
                    let tip = target.clone();
                    v.child(
                        tile(("activity-open", id_ix), cx, move |t, w, cx| {
                            t.open_file_in_panel(&target, w, cx)
                        })
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .size(px(21.))
                        .rounded(px(5.))
                        .justify_center()
                        .invisible()
                        .group_hover(hover_group.clone(), |s| s.visible())
                        .opacity(h)
                        .hover(move |s| s.bg(rgb(c.raised)))
                        .child(icon("arrow-up-right", 14., tint))
                        .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)),
                    )
                })
                .child(
                    div()
                        .opacity(chev_opacity)
                        .child(icon(
                            if open {
                                "chevron-down"
                            } else {
                                "chevron-right"
                            },
                            12.,
                            if h > 0.5 && !open { c.strong() } else { tint },
                        )),
                ),
            );
            if open || shell_p > 0.005 {
                let cmd = msg.command.as_deref().unwrap_or("");
                let copy_id = msg.id.clone();
                let ask_cmd_id = msg.id.clone();
                let (status, status_icon) = shell_status(msg);
                let scroll = self.shell_scroll.get(self.source_thread(src), msg);
                let surface = c.shell;
                let (lines, columns) = shell_text(&msg.detail);
                let scroll_wheel_handle = scroll.clone();
                let scroll_wheel_key =
                    SharedString::from(format!("{}-shell-wheel/{}", src.prefix(), msg.id));
                let output = col()
                    .id(("shell-output", id_ix))
                    .w_full()
                    .max_h(px(138. * z))
                    .track_scroll(&scroll)
                    .overflow_y_scroll()
                    .overflow_x_scroll()
                    .on_scroll(cx.listener(move |t, e: &ScrollEvent, _, cx| {
                        if scroll_wheel_handle.max_offset().y > px(0.5)
                            || scroll_wheel_handle.max_offset().x > px(0.5)
                        {
                            cx.stop_propagation();
                            if let ScrollDelta::Lines(delta) = e.delta
                                && delta.y.abs() > 0.001
                                && scroll_wheel_handle.max_offset().y > px(0.5)
                            {
                                let jumped = f32::from(e.delta.pixel_delta(px(19.5 * code)).y);
                                let reduced = t.motion.reduced;
                                if t.motion.absorb_nested_wheel(
                                    scroll_wheel_key.clone(),
                                    &scroll_wheel_handle,
                                    jumped,
                                    delta.y * 34.,
                                    reduced,
                                ) {
                                    cx.notify();
                                }
                            } else {
                                t.motion.cancel_nested_wheel();
                            }
                        }
                    }))
                    .p(px(10.))
                    .font_family(self.prefs().fonts.mono())
                    .text_size(px(13. * code))
                    .line_height(px(19.5 * code))
                    .child(
                        div()
                            .min_w(px(columns as f32 * (self.code_width(cx) * 1.036) * z))
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .child(typography::inline_hex_text(
                                "output-text",
                                id_ix,
                                lines.as_ref(),
                                self.detail_match_styles(src, msg, &lines),
                                z,
                                self.prefs().light,
                                c.fg,
                                self.prefs().fonts.mono(),
                            )),
                    );
                let output = col()
                    .relative()
                    .w_full()
                    .flex_shrink_0()
                    .child(output)
                    .when(scroll.offset().y < px(-6.), |s| {
                        s.child(div().absolute().left_0().right_0().top_0().h(px(18.)).bg(
                            linear_gradient(
                                180.,
                                linear_color_stop(rgb(surface), 0.),
                                linear_color_stop(rgba(surface << 8), 1.),
                            ),
                        ))
                    })
                    .child(scroll::rail(
                        ("output-vbar", id_ix),
                        &scroll,
                        true,
                        self.prefs().light,
                        None,
                    ))
                    .child(scroll::rail(
                        ("output-hbar", id_ix),
                        &scroll,
                        false,
                        self.prefs().light,
                        None,
                    ));
                let shell_group = SharedString::from(format!("{}-shell-{i}", src.prefix()));
                let block = col()
                    .group(shell_group.clone())
                    .w_full()
                    .mt(px(8. * z))
                    .pt(px(4.))
                    .pb(px(4.))
                    .bg(rgb(surface))
                    .rounded(px(10.))
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgb(c.shell_border))
                    .text_color(rgb(c.subtle))
                    .child(
                        row()
                            .px(px(10.))
                            .h(px(22.))
                            .gap(px(6.))
                            .child(
                                label("Shell")
                                    .relative()
                                    .top(px(-1.6))
                                    .text_color(rgb(c.subtle))
                                    .text_size(px(13.14 * z)),
                            )
                            .child(space())
                            .child(
                                tile(("ask-shell", id_ix), cx, move |t, w, cx| {
                                    if let Some(msg) = t
                                        .source_chat(src)
                                        .messages
                                        .get(i)
                                        .filter(|m| m.id == ask_cmd_id)
                                    {
                                        let cmd_str = msg.command.as_deref().unwrap_or("");
                                        let out_preview: String =
                                            msg.detail.lines().take(60).collect::<Vec<_>>().join("\n");
                                        let snippet = if out_preview.is_empty() {
                                            format!("Поясни команду:\n```\n$ {cmd_str}\n```")
                                        } else {
                                            format!(
                                                "Поясни команду и её вывод:\n```\n$ {cmd_str}\n{out_preview}\n```"
                                            )
                                        };
                                        let main = t.session.chat_mut();
                                        if !main.draft.text.is_empty() {
                                            main.draft.text.push_str("\n\n");
                                        }
                                        main.draft.text.push_str(&snippet);
                                        main.draft_version += 1;
                                        t.sync_editor(w, cx);
                                        t.focus_editor(w, cx);
                                        cx.notify();
                                    }
                                })
                                .size(px(22.))
                                .rounded_md()
                                .justify_center()
                                .opacity(0.)
                                .group_hover(shell_group.clone(), |s| s.opacity(1.))
                                .hover(move |s| s.bg(rgb(c.badge)))
                                .child(icon("message-square", 13., c.muted))
                                .tooltip(|w, cx| {
                                    Tooltip::new(tr("Спросить про команду")).build(w, cx)
                                }),
                            )
                            .child(
                                tile(("copy-shell", id_ix), cx, move |t, _, cx| {
                                    if let Some(msg) = t
                                        .source_chat(src)
                                        .messages
                                        .get(i)
                                        .filter(|m| m.id == copy_id)
                                    {
                                        clipboard(
                                            format!(
                                                "$ {}\n{}",
                                                msg.command.as_deref().unwrap_or(""),
                                                msg.detail
                                            ),
                                            cx,
                                        )
                                    }
                                })
                                .size(px(22.))
                                .rounded_md()
                                .justify_center()
                                .opacity(0.)
                                .group_hover(shell_group.clone(), |s| s.opacity(1.))
                                .hover(move |s| s.bg(rgb(c.badge)))
                                .child(icon("copy", 13., c.muted))
                                .tooltip(|w, cx| {
                                    Tooltip::new(tr("Copy command and output")).build(w, cx)
                                }),
                            ),
                    )
                    .child(
                        div().w_full().px(px(10.)).py(px(8. * z)).child(
                            div()
                                .id(("full-command", id_ix))
                                .w_full()
                                .max_h(px(39. * z))
                                .overflow_y_scroll()
                                .font_family(self.prefs().fonts.mono())
                                .text_size(px(13. * code))
                                .line_height(px(19.5 * code))
                                .child(gpui_base::SelectableText::new(
                                    ("cmd-text", id_ix),
                                    format!("$ {cmd}"),
                                ).highlights(
                                    self.chat_match_styles(src, &msg.id, cmd)
                                        .into_iter()
                                        .map(|(r, style)| (r.start + 2..r.end + 2, style)),
                                )),
                        ),
                    )
                    .when(!msg.detail.is_empty(), |s| s.child(output))
                    .when(msg.detail.is_empty() && !msg.running, |s| {
                        s.child(
                            label(tr("No output"))
                                .font_family(self.prefs().fonts.mono())
                                .text_size(px(13. * code))
                                .p(px(10.)),
                        )
                    })
                    .child(
                        row()
                            .w_full()
                            .justify_end()
                            .px(px(9.6))
                            .h(px(22.))
                            .gap(px(4.))
                            .text_size(px(12. * z))
                            .when_some(msg.elapsed_ms, |r, time| {
                                r.child(
                                    label(if time < 1000 {
                                        format!("{time} ms")
                                    } else {
                                        format!("{:.1} s", time as f64 / 1000.)
                                    })
                                    .text_size(px(12.))
                                    .text_color(rgb(c.muted))
                                    .opacity(0.)
                                    .group_hover(shell_group.clone(), |s| s.opacity(1.)),
                                )
                                .child(space())
                            })
                            .text_color(rgb(c.muted))
                            .child(icon(status_icon, 12., c.muted))
                            .child(status),
                    );
                wrap = wrap.child(self.disclose(block, shell_p))
            }
            list = list.child(wrap)
        }
        if grouped {
            parent.child(self.disclose(list, group_progress))
        } else {
            parent.child(list)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{shell_text, work_groups};
    use crate::model::{Message, Role};
    use serde_json::json;

    #[test]
    fn duplicate_subagent_completions_in_same_turn_are_suppressed() {
        let parse = |id: &str, value: serde_json::Value| {
            let mut m = Message::parse(&value).unwrap();
            m.id = format!("t1/{id}");
            m
        };
        let messages = vec![
            parse(
                "1",
                json!({"type":"subAgentActivity","id":"1","agentThreadId":"a1","agentLabel":"Polish","kind":"started"}),
            ),
            parse(
                "2",
                json!({"type":"subAgentActivity","id":"2","agentThreadId":"a1","agentLabel":"Polish","kind":"completed"}),
            ),
            parse(
                "2b",
                json!({"type":"collabAgentToolCall","id":"2b","tool":"send_input","receiverThreadIds":["a1"]}),
            ),
            Message::new("t1/3", Role::Agent, "Applying edits."),
            parse(
                "4",
                json!({"type":"commandExecution","id":"4","command":"cargo check","status":"completed"}),
            ),
            parse(
                "5",
                json!({"type":"subAgentActivity","id":"5","agentThreadId":"a1","agentLabel":"Polish","kind":"completed"}),
            ),
            Message::new("t1/6", Role::Agent, "More edits."),
            parse(
                "6b",
                json!({"type":"commandExecution","id":"6b","command":"cargo test","status":"completed"}),
            ),
            parse(
                "6c",
                json!({"type":"subAgentActivity","id":"6c","agentThreadId":"a1","agentLabel":"Polish","kind":"completed"}),
            ),
            Message::new("t1/7", Role::Agent, "Restarting worker."),
            parse(
                "8",
                json!({"type":"subAgentActivity","id":"8","agentThreadId":"a1","agentLabel":"Polish","kind":"started"}),
            ),
            parse(
                "9",
                json!({"type":"subAgentActivity","id":"9","agentThreadId":"a1","agentLabel":"Polish","kind":"completed"}),
            ),
        ];
        assert_eq!(work_groups(&messages, 0..3).len(), 1);
        let after_edits_1 = work_groups(&messages, 4..6);
        assert_eq!(after_edits_1.len(), 1);
        assert_eq!(after_edits_1[0][0].0, 4);
        let after_edits_2 = work_groups(&messages, 7..9);
        assert_eq!(after_edits_2.len(), 1);
        assert_eq!(after_edits_2[0][0].0, 7);
        let restarted = work_groups(&messages, 10..12);
        assert_eq!(restarted.len(), 1);
        assert_eq!(restarted[0].len(), 2);
    }

    #[test]
    fn preview_keeps_recent_lines_and_both_ends_of_a_wide_line() {
        let input = format!(
            "{}first{}last\nexit status 9\n",
            "ok\n".repeat(4000),
            "界".repeat(3300)
        );
        let (out, cols) = shell_text(&input);
        assert!(out.starts_with("[… earlier lines hidden …]\nok"));
        assert_eq!(out.lines().count(), 2801);
        assert!(out.contains("first界"));
        assert!(out.ends_with("界last\nexit status 9"));
        assert!((4500..=4800).contains(&cols));
    }
}
