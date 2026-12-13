//! Compact tool activity. Each run, command and output block can be expanded separately.
use super::*;
use std::ops::Range;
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
impl Desktop {
    pub(super) fn thinking(&self, width: f32, w: &Win) -> Div {
        let c = self.colors();
        let tail = if self.last_bounds.1 > 560. { 26. } else { 0. };
        let words = row()
            .w(px(width))
            .h(px(23. + tail))
            .pb(px(tail))
            .flex_shrink_0()
            .text_color(rgb(c.muted))
            .text_size(px(14.08 * self.prefs().zoom));
        if self.motion.reduced {
            return words.child("Thinking");
        }
        // Keep the entire word in a single shaping run so glyphs remain kerned
        // while the highlight moves across the label.
        let text = "Thinking";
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
            .shape_line(text.into(), px(size), &[run], None);
        let width = f32::from(layout.width).max(1.);
        let samples: [f32; 8] = std::array::from_fn(|i| {
            (f32::from(layout.x_for_index(i)) + f32::from(layout.x_for_index(i + 1))) / (width * 2.)
        });
        words.child(
            div().relative().top(px(0.8)).with_animation(
                "thinking-sheen",
                Animation::new(Duration::from_millis(2000))
                    .repeat_synced()
                    .with_max_fps(48.),
                move |node, t| {
                    let highlights = (0..text.len()).map(|i| {
                        let strength = crate::motion::shimmer(t, samples[i]);
                        let channel = |shift: u32| {
                            let from = ((c.muted >> shift) & 255) as f32;
                            let to = ((c.fg >> shift) & 255) as f32;
                            (from + (to - from) * strength).round() as u32
                        };
                        let color = channel(16) << 16 | channel(8) << 8 | channel(0);
                        (
                            i..i + 1,
                            HighlightStyle {
                                color: Some(rgb(color).into()),
                                ..Default::default()
                            },
                        )
                    });
                    node.child(StyledText::new(text).with_highlights(highlights))
                },
            ),
        )
    }
    fn toggle_activity(&mut self, id: &str) {
        let selected = &mut self.session.chat_mut().expanded;
        if !selected.remove(id) {
            selected.insert(id.to_string());
        }
    }
    fn open_activity(&self, id: &str) -> bool {
        self.chat().expanded.contains(id) == self.prefs().compact_tools
    }
    fn reveal(&self, content: Div, key: (&'static str, usize)) -> AnyElement {
        if self.motion.reduced {
            return content.into_any_element();
        }
        content
            .with_animation(
                key,
                Animation::new(Duration::from_millis(200)).with_easing(crate::motion::snappy),
                |node, t| node.relative().top(px((t - 1.) * 6.)).opacity(t),
            )
            .into_any_element()
    }
    pub(super) fn commands(&self, range: Range<usize>, width: f32, cx: &mut Cx) -> Div {
        let start = range.start;
        let c = self.colors();
        let z = self.prefs().zoom;
        let code = z * self.prefs().fonts.scale();
        let before_user = self
            .chat()
            .messages
            .get(range.end)
            .is_some_and(|m| m.role == crate::model::Role::User);
        let mut parent = col()
            .w(px(width))
            .mb(px(if before_user { 32. * z } else { 12. * z }))
            .flex_shrink_0()
            .text_size(px(14.03 * z))
            .line_height(px(22. * z))
            .text_color(rgb(if self.prefs().light {
                c.muted
            } else {
                0x7c7e80
            }));
        let grouped = range.len() > 1;
        let mut list = col().w_full().flex_shrink_0().gap(px(10. * z));
        if grouped {
            let items = &self.chat().messages[range.clone()];
            let (symbol, title) = commands::summarize(items);
            let key = format!("commands/{}", items[0].id);
            let open = self.open_activity(&key);
            parent = parent.child(
                tile(("commands", start), cx, move |t, _, _| {
                    t.toggle_activity(&key)
                })
                .w_full()
                .h(px(24. * z))
                .gap(px(10.))
                .hover(move |s| s.text_color(rgb(c.fg)))
                .child(
                    icon(
                        symbol,
                        14.,
                        if self.prefs().light {
                            c.muted
                        } else {
                            0x727477
                        },
                    )
                    .relative()
                    .left(px(0.8)),
                )
                .child(
                    label(title)
                        .relative()
                        .top(px(-0.75))
                        .left(px(0.8))
                        .flex_initial()
                        .mr(px(-3.)),
                )
                .child(icon(
                    if open {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    12.,
                    c.muted,
                )),
            );
            if !open {
                return parent;
            }
            list = list
                .mt(px(10. * z))
                .ml(px(8.))
                .w(px((width - 8.).max(0.)))
                .border_l_1()
                .border_color(rgb(c.border))
                .pl(px(15.));
        }
        for i in range {
            let msg = &self.chat().messages[i];
            let key = msg.id.clone();
            let open = self.open_activity(&key);
            let tint = if msg.failed {
                c.bad
            } else if msg.running {
                c.subtle
            } else {
                c.muted
            };
            let name = SharedString::from(format!("command-{i}"));
            let mut wrap = col().w_full().flex_shrink_0().child(
                tile(("command-label", i), cx, move |t, _, _| {
                    t.toggle_activity(&key)
                })
                .group(name.clone())
                .w_full()
                .h(px(24. * z))
                .gap(px(10.))
                .text_color(rgb(tint))
                .hover(move |s| s.text_color(rgb(c.fg)))
                .child(icon(msg.activity.symbol(), 14., tint))
                .child(
                    label(msg.text.clone())
                        .relative()
                        .top(px(-0.75))
                        .left(px(0.8))
                        .flex_1(),
                )
                .when_some(msg.activity.target(), |v, path| {
                    let target = path.to_owned();
                    let tip = target.clone();
                    v.child(
                        tile(("activity-open", i), cx, move |t, w, cx| {
                            if let Some((path, _)) =
                                workspace::links::target(Path::new(&t.cwd()), &target)
                            {
                                t.panel = Some(Panel::Files);
                                t.open_files(Some(path), w, cx)
                            } else {
                                t.session.banner =
                                    Some("The file is outside the current project.".into())
                            }
                        })
                        .size(px(21.))
                        .rounded(px(5.))
                        .justify_center()
                        .opacity(0.)
                        .group_hover(name.clone(), |s| s.opacity(1.))
                        .hover(move |s| s.bg(rgb(c.raised)))
                        .child(icon("arrow-up-right", 14., tint))
                        .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)),
                    )
                })
                .child(
                    div()
                        .opacity(if open { 1. } else { 0. })
                        .group_hover(name, |s| s.opacity(1.))
                        .child(icon(
                            if open {
                                "chevron-down"
                            } else {
                                "chevron-right"
                            },
                            12.,
                            tint,
                        )),
                ),
            );
            if open {
                let cmd = msg.command.as_deref().unwrap_or("");
                let copy_id = msg.id.clone();
                let status = if msg.running {
                    "Running".to_owned()
                } else if msg.failed {
                    msg.exit_code
                        .map_or("Failed".into(), |n| format!("Exit code {n}"))
                } else {
                    "Success".to_owned()
                };
                let scroll = self.shell_scroll.get(&self.session.active, msg);
                let surface = if self.prefs().light {
                    0xf6f6f6
                } else {
                    0x292a2b
                };
                let (lines, columns) = shell_text(&msg.detail);
                let output = col()
                    .id(("shell-output", i))
                    .w_full()
                    .max_h(px(138. * z))
                    .track_scroll(&scroll)
                    .overflow_y_scroll()
                    .overflow_x_scroll()
                    .px(px(8.))
                    .pt(px(4.))
                    .pb(px(20.))
                    .font_family(self.prefs().fonts.mono())
                    .text_size(px(13. * code))
                    .line_height(px(19.5 * code))
                    .child(
                        div()
                            .min_w(px(columns as f32 * (self.code_width(cx) * 1.036) * z))
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .child(gpui_base::SelectableText::new(("output-text", i), lines)),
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
                        ("output-vbar", i),
                        &scroll,
                        true,
                        self.prefs().light,
                        None,
                    ))
                    .child(scroll::rail(
                        ("output-hbar", i),
                        &scroll,
                        false,
                        self.prefs().light,
                        None,
                    ));
                let block = col()
                    .group(SharedString::from(format!("shell-{i}")))
                    .w_full()
                    .mt(px(10.))
                    .pt(px(4.))
                    .pb(px(4.))
                    .bg(rgb(surface))
                    .rounded(px(10.))
                    .overflow_hidden()
                    .border_1()
                    .border_color(rgb(if self.prefs().light {
                        0xdedede
                    } else {
                        0x49494a
                    }))
                    .text_color(rgb(c.subtle))
                    .child(
                        row()
                            .px(px(8.))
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
                                tile(("copy-shell", i), cx, move |t, _, cx| {
                                    if let Some(msg) =
                                        t.chat().messages.get(i).filter(|m| m.id == copy_id)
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
                                .group_hover(SharedString::from(format!("shell-{i}")), |s| {
                                    s.opacity(1.)
                                })
                                .hover(move |s| s.bg(rgb(c.badge)))
                                .child(icon("copy", 13., c.muted))
                                .tooltip(|w, cx| {
                                    Tooltip::new("Copy command and output").build(w, cx)
                                }),
                            ),
                    )
                    .child(
                        div().w_full().px(px(8.)).py(px(8. * z)).child(
                            div()
                                .id(("full-command", i))
                                .w_full()
                                .max_h(px(39. * z))
                                .overflow_y_scroll()
                                .font_family(self.prefs().fonts.mono())
                                .text_size(px(13. * code))
                                .line_height(px(19.5 * code))
                                .child(gpui_base::SelectableText::new(
                                    ("cmd-text", i),
                                    format!("$ {cmd}"),
                                )),
                        ),
                    )
                    .when(!msg.detail.is_empty(), |s| s.child(output))
                    .when(msg.detail.is_empty() && !msg.running, |s| {
                        s.child(
                            label("No output")
                                .font_family(self.prefs().fonts.mono())
                                .text_size(px(13. * code))
                                .px(px(8.))
                                .py(px(6.)),
                        )
                    })
                    .child(
                        row()
                            .w_full()
                            .justify_end()
                            .px(px(9.6))
                            .h(px(22.))
                            .gap(px(4.))
                            .text_size(px(14. * z))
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
                                    .group_hover(SharedString::from(format!("shell-{i}")), |s| {
                                        s.opacity(1.)
                                    }),
                                )
                                .child(space())
                            })
                            .text_color(rgb(
                                if !self.prefs().light && !msg.running && !msg.failed {
                                    0x929497
                                } else {
                                    tint
                                },
                            ))
                            .child(icon(
                                if msg.running {
                                    "clock"
                                } else if msg.failed {
                                    "x"
                                } else {
                                    "check"
                                },
                                12.,
                                tint,
                            ))
                            .child(status),
                    );
                wrap = wrap.child(self.reveal(block, ("shell-open", i)))
            }
            list = list.child(wrap)
        }
        if grouped {
            parent.child(self.reveal(list, ("commands-open", start)))
        } else {
            parent.child(list)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::shell_text;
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
