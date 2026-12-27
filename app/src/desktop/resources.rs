//! Output cards are projections of local links in a completed Codex reply.
//! They retain the original Markdown and resolve the path only on request.
use super::*;
use workspace::resources::{self, FileLink};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Open,
    Reveal,
    Attach,
    Save,
}
pub(super) fn can_loopback_preview(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "pdf" | "html" | "htm" | "svg" | "docx" | "xlsx" | "pptx"
            )
        })
}
pub(super) fn short_path(path: &str, max_chars: usize) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= max_chars || max_chars < 16 {
        return path.to_owned();
    }
    let sep = path.rfind(['\\', '/']).map(|idx| path[..idx].chars().count());
    let file_len = sep.map(|s| chars.len().saturating_sub(s)).unwrap_or(0);
    let tail_keep = if file_len > 0 && file_len + 12 < max_chars {
        file_len
    } else {
        (max_chars / 2).saturating_sub(1)
    };
    let head_keep = max_chars.saturating_sub(tail_keep + 1).max(6);
    let mut out = String::with_capacity(max_chars + 4);
    out.extend(&chars[..head_keep]);
    out.push('…');
    out.extend(&chars[chars.len() - tail_keep..]);
    out
}
impl Desktop {
    pub(super) fn output_menu(&mut self, href: &str) {
        self.target = href.to_owned();
        self.popup(Menu::Output);
    }
    pub(super) fn find_output(&self, href: &str) -> Option<FileLink> {
        if !self
            .chat()
            .messages
            .iter()
            .any(|m| m.linked_files.iter().any(|s| s == href))
        {
            return None;
        }
        resources::cards(Path::new(&self.chat().info.cwd), &[href.to_owned()]).pop()
    }
    pub(super) fn output_action(&mut self, href: &str, action: Action, w: &mut Win, cx: &mut Cx) {
        let Some(file) = self.find_output(href) else {
            self.session.banner = Some("This file is no longer linked in this chat.".into());
            cx.notify();
            return;
        };
        let slot = self.chat().draft_id.clone();
        let root = PathBuf::from(self.cwd());
        let uri = file.href.clone();
        let task = cx.background_executor().spawn(async move {
            if action == Action::Save {
                file.save_copy(&root, &browser::downloads::folder())
            } else {
                file.checked(&root).map(|_| file.path)
            }
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let result = task.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                if t.chat().draft_id != slot {
                    return;
                }
                match result {
                    Err(error) => t.session.banner = Some(error.to_string()),
                    Ok(_) if action == Action::Save => {
                        t.notify_success("Saved a copy to Downloads", cx)
                    }
                    Ok(path) => {
                        let Some(active) = t.find_output(&uri).filter(|item| item.path == path)
                        else {
                            return;
                        };
                        if t.modal.is_some() {
                            return;
                        }
                        match action {
                            Action::Open if active.preview => t.follow_local(&uri, w, cx),
                            Action::Open if can_loopback_preview(&path) => {
                                let ext = path
                                    .extension()
                                    .and_then(|e| e.to_str())
                                    .unwrap_or_default()
                                    .to_ascii_lowercase();
                                if matches!(ext.as_str(), "docx" | "xlsx" | "pptx") {
                                    t.preview_office_file_in_browser(path, w, cx);
                                } else {
                                    t.preview_local_file_in_browser(&path, w, cx);
                                }
                            }
                            Action::Open | Action::Reveal => cx.reveal_path(&path),
                            Action::Attach => {
                                t.attach(&[path]);
                                t.return_from_web(w, cx)
                            }
                            Action::Save => {}
                        }
                    }
                }
                cx.notify()
            });
        })
        .detach()
    }
    pub(super) fn outputs(
        &self,
        message: &Message,
        i: usize,
        width: f32,
        cx: &mut Cx,
    ) -> Option<Div> {
        if message.running || message.linked_files.is_empty() {
            return None;
        }
        let files = resources::cards(Path::new(&self.chat().info.cwd), &message.linked_files);
        if files.is_empty() {
            return None;
        }
        let key = format!("outputs/{}", message.id);
        let count = resources::visible(files.len(), self.chat().expanded.contains(&key));
        let c = self.colors();
        let mut group = col()
            .w_full()
            .mt(px(11.))
            .rounded(px(15.))
            .border_1()
            .border_color(rgb(c.badge))
            .overflow_hidden()
            .flex_shrink_0();
        for (j, file) in files.iter().enumerate().take(count) {
            if j > 0 {
                group = group.child(line(c))
            }
            let open = file.href.clone();
            let open_btn = file.href.clone();
            let more = file.href.clone();
            let context = more.clone();
            let raw_hint = file.path.to_string_lossy();
            let hint = short_path(&raw_hint, 64);
            let light = self.prefs().light;
            let can_open = file.preview || can_loopback_preview(&file.path);
            let action = tr(if can_open {
                "Open"
            } else {
                "Show in folder"
            });
            let open_id = SharedString::from(format!("open-answer-output-{i}-{j}"));
            let open_pill_id = SharedString::from(format!("open-answer-pill-{i}-{j}"));
            let more_id = SharedString::from(format!("choose-answer-output-{i}-{j}"));
            let row_id = SharedString::from(format!("answer-output-row-{i}-{j}"));
            let wide = width > if can_open { 265. } else { 380. };
            let glyph: AnyElement = if file.icon == "file-image" {
                row()
                    .justify_center()
                    .size(px(34.))
                    .flex_shrink_0()
                    .rounded(px(9.))
                    .bg(rgb(c.raised))
                    .child(icon(file.icon, 19., c.purple))
                    .into_any_element()
            } else {
                row()
                    .justify_center()
                    .size(px(34.))
                    .flex_shrink_0()
                    .rounded(px(9.))
                    .bg(rgb(c.raised))
                    .child(super::conversation::file_card_icon(
                        &raw_hint,
                        light,
                        self.last_scale,
                    ))
                    .into_any_element()
            };
            let primary = tile(open_id, cx, move |t, w, cx| {
                t.output_action(&open, Action::Open, w, cx)
            })
            .flex_1()
            .min_w_0()
            .h_full()
            .gap(px(12.))
            .pl(px(14.))
            .pr(px(6.))
            .child(glyph)
            .child(
                col()
                    .flex_1()
                    .gap(px(1.))
                    .overflow_hidden()
                    .child(
                        label(file.name.clone())
                            .text_size(px(13.8))
                            .line_height(px(19.))
                            .font_weight(FontWeight::MEDIUM),
                    )
                    .child(
                        label(tr(file.kind))
                            .text_size(px(12.5))
                            .line_height(px(17.))
                            .text_color(rgb(c.muted)),
                    ),
            )
            .tooltip_show_delay(Duration::from_millis(200))
            .tooltip(move |w, cx| fast_tooltip(hint.clone(), Some(460.), c, light, w, cx));
            let open_pill = wide.then(|| {
                tile(open_pill_id, cx, move |t, w, cx| {
                    t.output_action(&open_btn, Action::Open, w, cx)
                })
                .h(px(28.))
                .px(px(11.))
                .mr(px(4.))
                .flex_shrink_0()
                .border_1()
                .border_color(rgb(c.badge))
                .rounded(px(9.))
                .text_size(px(12.8))
                .hover(move |v| v.bg(rgb(c.raised)))
                .child(action)
            });
            let menu = tile(more_id, cx, move |t, _, _| t.output_menu(&more))
                .size(px(28.))
                .justify_center()
                .flex_shrink_0()
                .rounded(px(8.))
                .hover(move |s| s.bg(rgb(c.raised)))
                .child(icon(
                    if wide { "chevron-down" } else { "ellipsis" },
                    15.,
                    c.subtle,
                ))
                .tooltip_show_delay(Duration::from_millis(200))
                .tooltip(move |w, cx| {
                    fast_tooltip(tr("Choose where to open"), None, c, light, w, cx)
                });
            group = group.child(
                row()
                    .id(row_id)
                    .h(px(64.))
                    .w_full()
                    .pr(px(11.))
                    .flex_shrink_0()
                    .when(j == 0, |s| s.rounded_tl(px(14.)).rounded_tr(px(14.)))
                    .when(j + 1 == files.len(), |s| {
                        s.rounded_bl(px(14.)).rounded_br(px(14.))
                    })
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .child(primary)
                    .children(open_pill)
                    .child(menu)
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |t, e: &MouseDownEvent, _, cx| {
                            t.click_xy = (e.position.x.into(), e.position.y.into());
                            t.output_menu(&context);
                            cx.stop_propagation();
                            cx.notify()
                        }),
                    ),
            );
        }
        if count < files.len() {
            group = group.child(line(c)).child(
                tile(("show-outputs", i), cx, move |t, _, _| {
                    t.session.chat_mut().expanded.insert(key.clone());
                })
                .h(px(38.))
                .rounded_bl(px(14.))
                .rounded_br(px(14.))
                .w_full()
                .justify_center()
                .gap(px(5.))
                .text_color(rgb(c.subtle))
                .text_size(px(13.))
                .hover(move |s| s.bg(rgb(c.hover)))
                .child(crate::i18n::message(
                    "Show {} more files",
                    files.len() - count,
                ))
                .child(icon("chevron-down", 14., c.muted)),
            )
        }
        Some(group)
    }
    #[cfg(debug_assertions)]
    pub(super) fn example_outputs(&mut self) {
        let chat = self.session.chat_mut();
        chat.info.cwd = r"D:\CodexRust".into();
        chat.turn = None;
        chat.started = None;
        chat.push(Message::parse(&serde_json::json!({"type":"agentMessage","phase":"final_answer","id":"outputs",
            "text":"The release is ready. Start with the [Windows guide](README.md), then open the [source archive](Codex%20Rust%20source.zip) for the code.\n\nThe [reconstruction notes](RECONSTRUCTION.md) document motion and layout checks. The [dependency list](THIRD_PARTY_NOTICES.md) and [timing samples](app/tests/motion.jsonl) are included."})).unwrap());
    }
}
