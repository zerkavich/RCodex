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
impl Desktop {
    pub(super) fn notify_success(&mut self, text: impl Into<String>, cx: &mut Cx) {
        self.toast = Some(text.into());
        self.toast_shown_since = None;
        cx.notify();
    }

    pub(super) fn update_success_toast(&mut self, visible: bool, cx: &mut Cx) {
        if !visible || self.toast.is_none() {
            self.toast_shown_since = None;
        } else if self.toast_shown_since.get_or_insert_with(std::time::Instant::now).elapsed()
            >= Duration::from_millis(2600)
        {
            self.toast = None;
            self.toast_shown_since = None;
            cx.notify();
        }
    }
    pub(super) fn toast_view(&self, width: f32, cx: &mut Cx) -> Option<Div> {
        let c = self.colors();
        let busy = self.session.reading_transcript();
        let text = if busy {
            "Loading conversation…".into()
        } else {
            self.toast.as_ref()?.clone()
        };
        let message = row()
            .id("toast-content")
            .bg(rgb(c.pop))
            .border_1()
            .border_color(rgb(c.border))
            .shadow_md()
            .max_w(px(width - 18.))
            .h(px(38.))
            .rounded(px(14.))
            .px(px(13.))
            .gap(px(8.))
            .text_size(px(13.))
            .child(if busy {
                self.spinner(808, c.muted)
            } else {
                icon("check", 15., c.fg).into_any_element()
            })
            .child(label(text))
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
                .top(px(61.))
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
