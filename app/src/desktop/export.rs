use super::*;
use std::{
    fs,
    io::{self, Write},
};

fn save_markdown(mut path: PathBuf, text: &str) -> io::Result<PathBuf> {
    if !path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("md"))
    {
        let mut name = path
            .file_name()
            .ok_or(io::ErrorKind::InvalidInput)?
            .to_owned();
        name.push(".md");
        path.set_file_name(name);
    }
    let mut tmp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    tmp.write_all(text.as_bytes())?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(&path).map_err(|e| e.error)?;
    Ok(path)
}
pub(super) enum Toast {
    Success(String),
    Archived(String),
    Restored,
    ArchiveFailed(bool),
}

impl Desktop {
    pub(super) fn archive_thread(&mut self, thread: String, archive: bool, cx: &mut Cx) {
        self.session.archive(thread, archive);
        self.collect_archive_toast(cx);
    }

    pub(super) fn collect_archive_toast(&mut self, cx: &mut Cx) {
        use crate::session::ArchiveOutcome;
        if self.toast.is_none() && let Some(outcome) = self.session.archive_outcomes.pop_front() {
            self.toast = Some(match outcome {
                ArchiveOutcome::Archived(thread) => Toast::Archived(thread),
                ArchiveOutcome::Restored => Toast::Restored,
                ArchiveOutcome::Failed(archive) => Toast::ArchiveFailed(archive),
            });
            self.toast_motion = Default::default();
            self.toast_motion.shown = Some(std::time::Instant::now());
            cx.notify();
        }
    }

    fn dismiss_desktop_toast(&mut self) {
        self.toast_motion.close(std::time::Instant::now(), self.prefs().reduce_motion);
    }

    pub(super) fn finish_desktop_toast(&mut self, now: std::time::Instant, cx: &mut Cx) {
        if self.toast_motion.closing()
            && self.toast_motion.progress(now, self.prefs().reduce_motion) <= 0.
        {
            self.toast = None;
            self.toast_motion = Default::default();
            self.collect_archive_toast(cx);
        }
    }

    pub(super) fn notify_success(&mut self, text: impl Into<String>, cx: &mut Cx) {
        self.toast = Some(Toast::Success(text.into()));
        self.toast_motion = Default::default();
        self.toast_motion.shown = Some(std::time::Instant::now());
        cx.notify();
    }

    pub(super) fn update_success_toast(&mut self, visible: bool, cx: &mut Cx) {
        self.collect_archive_toast(cx);
        let Some(toast) = &self.toast else { return };
        let duration = if matches!(toast, Toast::Archived(_)) { 8. } else { 3. };
        if self.toast_motion.closing() {
            return;
        }
        let now = std::time::Instant::now();
        if !visible {
            self.toast_motion.shown = None;
        } else if let Some(shown) = self.toast_motion.shown {
            if now.duration_since(shown) >= Duration::from_secs_f32(duration) {
                self.dismiss_desktop_toast();
                cx.notify();
            }
        } else {
            self.toast_motion.shown = Some(now);
            cx.notify();
        }
    }

    pub(super) fn toast_view(&self, width: f32, cx: &mut Cx) -> Option<Div> {
        let c = self.colors();
        let busy = self.session.reading_transcript();
        let (text, symbol, bg, border, fg, undo) = if busy {
            (tr("Loading conversation…"), "check", c.pop, c.border, c.fg, None)
        } else {
            match self.toast.as_ref()? {
                Toast::Success(text) => (tr(text), "check", c.pop, c.border, c.fg, None),
                Toast::Archived(thread) => (
                    tr("Chat archived"), "archive", c.pop, c.border, c.fg, Some(thread.clone()),
                ),
                Toast::Restored => (tr("Chat restored"), "circle-check", 0x14271c, 0x376548, 0xb9edc9, None),
                Toast::ArchiveFailed(archive) => (tr(if *archive { "Could not archive chat" } else { "Could not restore chat" }), "circle-alert", 0x311a1d, 0x7d363c, 0xffc7c7, None),
            }
        };
        let p = if busy { 1. } else {
            self.toast_motion.progress(std::time::Instant::now(), self.motion.reduced)
        };
        let message = row()
            .id("toast-content")
            .occlude()
            .bg(rgb(bg))
            .border_1()
            .border_color(rgb(border))
            .text_color(rgb(fg))
            .shadow_md()
            .max_w(px(width - 18.))
            .h(px(if undo.is_some() { 42. } else { 36. }))
            .rounded_full()
            .pl(px(13.))
            .pr(px(7.))
            .gap(px(8.))
            .text_size(px(13.))
            .child(if busy {
                self.spinner(808, c.muted)
            } else {
                icon(symbol, 16., fg).into_any_element()
            })
            .child(label(text))
            .when_some(undo, |s, thread| {
                s.child(
                    tile("undo-archive-toast", cx, move |t, _, cx| {
                        if !t.toast_motion.closing() {
                            t.dismiss_desktop_toast();
                            t.archive_thread(thread.clone(), false, cx);
                        }
                    })
                    .rounded_full()
                    .bg(rgb(0xf0f0ef))
                    .text_color(rgb(0x171717))
                    .px(px(11.))
                    .h(px(25.))
                    .hover(|s| s.bg(rgb(0xffffff)))
                    .child(tr("Undo")),
                )
            })
            .when(!busy, |s| {
                s.child(
                    tile("dismiss-desktop-toast", cx, |t, _, _| t.dismiss_desktop_toast())
                        .size(px(20.))
                        .justify_center()
                        .rounded_full()
                        .hover(move |s| s.bg(rgba(0xffffff16)))
                        .child(icon("x", 13., fg)),
                )
            })
            .when(busy, |s| {
                s.child(
                    button("stop-export", "x", "Cancel export", c, cx, |t, _, _| {
                        t.session.stop_transcript()
                    })
                    .size(px(19.)),
                )
            });
        Some(
            row()
                .absolute()
                .top(px(61. - 9. * (1. - p)))
                .opacity(p)
                .w(px(width))
                .justify_center()
                .child(message),
        )
    }
    pub(super) fn deliver_transcript(&mut self, save: bool, md: String, w: &mut Win, cx: &mut Cx) {
        if !save {
            clipboard(md, cx);
            self.notify_success("Copied conversation as Markdown", cx);
            return;
        }
        let root = Path::new(DATA).parent().unwrap().join("Exports");
        if let Err(e) = fs::create_dir_all(&root) {
            self.session.banner = Some(format!("Cannot prepare the export folder. {e}"));
            return;
        }
        let file = format!(
            "Codex chat {}.md",
            chrono::Local::now().format("%Y-%m-%d %H%M%S")
        );
        let picker = cx.prompt_for_new_path(&root, Some(&file));
        let scope = (self.session.account_epoch, self.session_generation);
        cx.spawn_in(w, async move |weak, cx| {
            let outcome = match picker.await {
                Ok(Ok(Some(file))) => {
                    if !weak
                        .update(cx, |t, _| {
                            (t.session.account_epoch, t.session_generation) == scope
                        })
                        .unwrap_or(false)
                    {
                        return;
                    }
                    cx.background_executor()
                        .spawn(async move { save_markdown(file, &md) })
                        .await
                        .map_err(|e| {
                            if e.kind() == io::ErrorKind::AlreadyExists {
                                "A file with that name already exists. Choose another name."
                                    .to_string()
                            } else {
                                format!("Cannot save Markdown. {e}")
                            }
                        })
                }
                Ok(Err(e)) => Err(format!("Cannot open Save As. {e}")),
                _ => return,
            };
            let _ = weak.update(cx, |t, cx| {
                if (t.session.account_epoch, t.session_generation) != scope {
                    return;
                }
                match outcome {
                    Ok(path) => t.notify_success(
                        format!(
                            "Saved {}",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        ),
                        cx,
                    ),
                    Err(e) => t.session.banner = Some(e),
                }
                cx.notify()
            });
        })
        .detach()
    }
}
#[cfg(test)]
mod tests {
    use super::save_markdown;
    use std::{fs, io};
    #[test]
    fn markdown_saves_utf8_only_to_a_new_file() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("example.txt");
        let saved = save_markdown(path.clone(), "Hello مرحبا\n").unwrap();
        assert_eq!(saved, root.path().join("example.txt.md"));
        assert_eq!(
            save_markdown(saved.clone(), "overwritten")
                .unwrap_err()
                .kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read_to_string(&saved).unwrap(), "Hello مرحبا\n");
        assert!(!path.exists());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }
}
