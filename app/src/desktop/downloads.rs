use super::*;
use browser::downloads::{self, Choice, Event, State};

pub(super) struct Entry {
    pub token: u64,
    pub tab: u64,
    pub name: String,
    pub site: String,
    pub bytes: u64,
    pub total: Option<u64>,
    pub state: State,
}
#[derive(Default)]
pub(super) struct Downloads {
    pub rows: Vec<Entry>,
}
fn size_text(bytes: u64) -> String {
    let n = bytes as f64;
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.1} GB", n / (1024. * 1024. * 1024.))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MB", n / (1024. * 1024.))
    } else if bytes >= 1024 {
        format!("{:.1} KB", n / 1024.)
    } else {
        format!("{bytes} B")
    }
}
impl Entry {
    fn status(&self) -> String {
        let text = match &self.state {
            State::Pending => self
                .total
                .map(size_text)
                .unwrap_or_else(|| "Waiting for approval".into()),
            State::Running | State::Paused => {
                let n = size_text(self.bytes);
                let rate = if let Some(total) = self.total {
                    format!("{n} / {}", size_text(total))
                } else {
                    n
                };
                if self.state == State::Paused {
                    format!("Paused · {rate}")
                } else {
                    rate
                }
            }
            State::Canceled => "Canceled".into(),
            State::Failed(error) => truncate(error, 120),
            State::Saved(_) => {
                if self.bytes > 0 {
                    format!("Saved · {}", size_text(self.bytes))
                } else {
                    "Saved".into()
                }
            }
        };
        format!("{}  ·  {text}", self.site)
    }
}
impl Downloads {
    pub fn running(&self) -> bool {
        self.rows
            .iter()
            .any(|r| matches!(r.state, State::Running | State::Paused))
    }
    pub fn pending(&self) -> bool {
        self.rows.iter().any(|r| r.state == State::Pending)
    }
    pub(super) fn clear(&mut self) {
        self.rows.retain(|r| r.state.active())
    }
}
impl Desktop {
    pub(super) fn download_event(&mut self, e: Event, w: &mut Win, cx: &mut Cx) {
        match e {
            Event::Offer {
                tab,
                token,
                site,
                name,
                total,
            } => {
                if self.browser.live_tab(tab).is_none() {
                    return;
                }
                if self.downloads.rows.len() >= 100 {
                    if let Some(index) = self.downloads.rows.iter().rposition(|v| !v.state.active())
                    {
                        self.downloads.rows.remove(index);
                    } else {
                        if let Some(view) = self.browser.live_tab(tab).and_then(|t| t.view.as_ref())
                        {
                            view.download(token, Choice::Cancel)
                        }
                        return;
                    }
                }
                self.downloads.rows.insert(
                    0,
                    Entry {
                        tab,
                        token,
                        site,
                        name,
                        total,
                        state: State::Pending,
                        bytes: 0,
                    },
                );
                if self.panel == Some(Panel::Browser)
                    && self.modal.is_none()
                    && self.menu.is_none()
                    && self.browser.current().is_some_and(|t| t.id == tab)
                {
                    self.show_modal(Modal::Downloads, w, cx)
                } else if self.modal != Some(Modal::Downloads) {
                    self.notify_success("A file is waiting in Downloads", cx)
                }
            }
            Event::Progress(token, bytes) => {
                if let Some(r) = self.downloads.rows.iter_mut().find(|v| v.token == token) {
                    r.bytes = bytes
                }
            }
            Event::Status(token, status) => {
                let Some(r) = self.downloads.rows.iter_mut().find(|v| v.token == token) else {
                    return;
                };
                if let State::Saved(path) = &status {
                    r.name = file_name(&path.to_string_lossy());
                    r.bytes = r.total.unwrap_or(r.bytes);
                }
                r.state = status;
                if self.modal != Some(Modal::Downloads) {
                    match r.state {
                        State::Saved(_) => {
                            let title = format!("{} {}", tr("Saved"), r.name);
                            self.notify_success(title, cx)
                        }
                        State::Failed(_) => {
                            self.session.banner = Some(
                                "A browser download failed. Open Downloads for details.".into(),
                            )
                        }
                        _ => {}
                    }
                }
            }
        }
        cx.notify()
    }
    pub(super) fn transfer(&mut self, id: u64, action: Choice) {
        let Some(job) = self
            .downloads
            .rows
            .iter_mut()
            .find(|r| r.token == id && r.state.active())
        else {
            return;
        };
        if let Some(view) = self.browser.live_tab(job.tab).and_then(|v| v.view.as_ref()) {
            view.download(id, action)
        } else {
            job.state = State::Canceled
        }
    }
    pub(super) fn download_view(&self, width: f32, height: f32, c: Colors, cx: &mut Cx) -> Div {
        let mut content = col().w_full().gap(px(10.)).text_size(px(13.));
        let can_clear = self.downloads.rows.iter().any(|v| !v.state.active());
        content = content.child(
            row()
                .w_full()
                .gap(px(7.))
                .flex_shrink_0()
                .child(icon("folder", 15., c.muted))
                .child(
                    label(downloads::folder().to_string_lossy().into_owned())
                        .text_color(rgb(c.muted))
                        .flex_1(),
                )
                .child(button(
                    "show-downloads",
                    "folder-open",
                    tr("Open Downloads folder"),
                    c,
                    cx,
                    |t, _, cx| {
                        let dir = downloads::folder();
                        match std::fs::create_dir_all(&dir) {
                            Ok(()) => cx.open_with_system(&dir),
                            Err(err) => t.session.banner = Some(err.to_string()),
                        }
                    },
                ))
                .when(can_clear, |s| {
                    s.child(pill(
                        "clear-transfers",
                        tr("Clear list"),
                        false,
                        c,
                        cx,
                        |t, _, _| t.downloads.clear(),
                    ))
                }),
        );
        if self.downloads.rows.is_empty() {
            return content.child(
                col()
                    .py(px(30.))
                    .items_center()
                    .gap(px(12.))
                    .child(icon("download", 34., c.dim))
                    .child(label(tr("No downloads yet")).text_color(rgb(c.muted))),
            );
        }
        if self.downloads.pending() || self.downloads.running() {
            content =
                content.child(div().flex_shrink_0().text_color(rgb(c.muted)).child(
                    "Save only files you trust. Keep the tab open until the download finishes.",
                ))
        }
        let mut rows = col()
            .id("downloads-rows")
            .max_h(px((height - 290.).clamp(76., 505.)))
            .overflow_y_scroll()
            .w_full();
        let compact = width < 435.;
        for (index, job) in self.downloads.rows.iter().enumerate() {
            let token = job.token;
            let mut actions = row().gap(px(5.)).flex_shrink_0();
            let make = |name: &'static str, ic: &'static str, action: Choice, cx: &mut Cx| {
                tile(
                    (SharedString::from(format!("download-{name}")), index),
                    cx,
                    move |t, _, _| t.transfer(token, action),
                )
                .size(px(28.))
                .justify_center()
                .rounded(px(7.))
                .hover(move |s| s.bg(rgb(c.hover)))
                .child(icon(ic, 15., c.subtle))
                .tooltip_show_delay(std::time::Duration::from_millis(200))
                .tooltip(move |w, cx| fast_tooltip(name, Some(340.), c, c.bg == 0xffffff, w, cx))
            };
            if job.state.active() {
                actions = actions.child(make("Cancel", "x", Choice::Cancel, cx))
            }
            match &job.state {
                State::Pending => {
                    actions = actions.child(
                        tile(("save-download", index), cx, move |t, _, _| {
                            t.transfer(token, Choice::Save)
                        })
                        .bg(rgb(c.fg))
                        .text_color(rgb(c.bg))
                        .h(px(29.))
                        .px(px(12.))
                        .rounded_full()
                        .hover(|s| s.opacity(0.8))
                        .child(tr("Save")),
                    )
                }
                State::Running => {
                    actions = actions.child(make("Pause", "pause", Choice::Pause, cx))
                }
                State::Paused => {
                    actions = actions.child(make("Resume", "play", Choice::Resume, cx))
                }
                State::Saved(path) => {
                    let file = path.clone();
                    let path = file.clone();
                    actions = actions
                        .child(
                            tile(("copy-download", index), cx, move |_, _, cx| {
                                clipboard(path.to_string_lossy(), cx)
                            })
                            .size(px(28.))
                            .justify_center()
                            .rounded(px(7.))
                            .hover(move |s| s.bg(rgb(c.hover)))
                            .child(icon("copy", 15., c.muted))
                            .tooltip_show_delay(Duration::from_millis(200))
                            .tooltip(move |w, cx| {
                                fast_tooltip(tr("Copy path"), None, c, c.bg == 0xffffff, w, cx)
                            }),
                        )
                        .child(
                            tile(("reveal-download", index), cx, move |_, _, cx| {
                                cx.reveal_path(&file)
                            })
                            .size(px(28.))
                            .justify_center()
                            .rounded(px(7.))
                            .hover(move |s| s.bg(rgb(c.hover)))
                            .child(icon("folder-open", 15., c.subtle))
                            .tooltip_show_delay(Duration::from_millis(200))
                            .tooltip(move |w, cx| {
                                fast_tooltip(
                                    tr("Show in Explorer"),
                                    None,
                                    c,
                                    c.bg == 0xffffff,
                                    w,
                                    cx,
                                )
                            }),
                        )
                }
                _ => {}
            }
            let tooltip = SharedString::from(format!("{}\n{}", job.name, job.status()));
            let mut center = col()
                .id(("download-label", index))
                .flex_1()
                .gap(px(3.))
                .child(label(job.name.clone()).font_weight(FontWeight::MEDIUM))
                .child(label(job.status()).text_size(px(12.)).text_color(rgb(
                    if matches!(job.state, State::Failed(_)) {
                        c.bad
                    } else {
                        c.muted
                    },
                )))
                .tooltip_show_delay(std::time::Duration::from_millis(200))
                .tooltip(move |w, cx| fast_tooltip(tooltip.clone(), Some(340.), c, c.bg == 0xffffff, w, cx));
            if matches!(job.state, State::Running | State::Paused)
                && let Some(total) = job.total.filter(|n| *n > 0)
            {
                center = center.child(
                    div()
                        .h(px(3.))
                        .rounded_full()
                        .w_full()
                        .bg(rgb(c.badge))
                        .child(
                            div()
                                .rounded_full()
                                .h_full()
                                .bg(rgb(c.good))
                                .w(relative((job.bytes as f32 / total as f32).min(1.))),
                        ),
                )
            }
            rows = rows.child(
                row()
                    .w_full()
                    .min_h(px(64.))
                    .flex_shrink_0()
                    .gap(px(11.))
                    .py(px(9.))
                    .border_t_1()
                    .border_color(rgb(c.border))
                    .when(!compact, |s| {
                        s.child(icon(
                            if matches!(job.state, State::Saved(_)) {
                                "file"
                            } else {
                                "download"
                            },
                            18.,
                            c.muted,
                        ))
                    })
                    .child(center)
                    .child(actions),
            )
        }
        content.child(rows)
    }
}
