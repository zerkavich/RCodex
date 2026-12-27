//! Terminal tabs are scoped to the working directory. Switching chats never
//! routes keystrokes to a shell in another project.
use super::*;
use crate::session::windows_key;
use std::collections::HashMap;

struct Shell {
    id: u64,
    root: String,
    pty: Terminal,
}

#[derive(Default)]
pub(super) struct Terminals {
    slots: Vec<Shell>,
    next: u64,
    selected: HashMap<String, u64>,
    key: String,
    scroll: ScrollHandle,
}

impl Terminals {
    pub(super) fn show(&mut self, dir: &str) {
        self.key = windows_key(dir)
    }
    pub(super) fn id(&self) -> Option<u64> {
        self.selected.get(&self.key).copied()
    }
    pub(super) fn as_ref(&self) -> Option<&Terminal> {
        let id = self.id()?;
        self.slots.iter().find(|t| t.id == id).map(|t| &t.pty)
    }
    pub(super) fn as_mut(&mut self) -> Option<&mut Terminal> {
        let id = self.id()?;
        self.get_mut(id)
    }
    fn get_mut(&mut self, id: u64) -> Option<&mut Terminal> {
        self.slots
            .iter_mut()
            .find(|t| t.id == id)
            .map(|t| &mut t.pty)
    }
    pub(super) fn is_some(&self) -> bool {
        self.as_ref().is_some()
    }
    pub(super) fn any_live(&self) -> bool {
        self.slots.iter().any(|t| !t.pty.closed)
    }
    fn list(&self) -> impl Iterator<Item = &Shell> {
        self.slots.iter().filter(|s| s.root == self.key)
    }
    fn add(&mut self, term: Terminal) -> u64 {
        self.show(&term.cwd);
        self.next += 1;
        let id = self.next;
        self.slots.push(Shell {
            id,
            root: self.key.clone(),
            pty: term,
        });
        self.selected.insert(self.key.clone(), id);
        id
    }
    fn choose(&mut self, id: u64) {
        if self.list().any(|tab| tab.id == id) {
            self.selected.insert(self.key.clone(), id);
        }
    }
    pub(super) fn clear(&mut self) {
        self.slots.clear();
        self.selected.clear();
        self.key.clear();
        // Retain monotonic IDs. Late reader events must not hit a new terminal.
    }
    fn remove(&mut self, id: u64) {
        let Some(i) = self.list().position(|tab| tab.id == id) else {
            return;
        };
        let active = self.id() == Some(id);
        self.slots.retain(|tab| tab.id != id);
        if active {
            self.selected.remove(&self.key);
            let new = self
                .list()
                .nth(i)
                .or_else(|| self.list().last())
                .map(|v| v.id);
            if let Some(id) = new {
                self.choose(id)
            }
        }
    }
}

impl Desktop {
    pub(super) fn reveal_terminal(&mut self, w: &mut Win, cx: &mut Cx) {
        if let Some(id) = self.terminal.id()
            && let Some(i) = self.terminal.list().position(|v| v.id == id)
        {
            let scroll = self.terminal.scroll.clone();
            w.on_next_frame(move |_, _| scroll.scroll_to_item(i));
        }
        w.focus(&self.term_focus, cx);
        cx.notify()
    }
    pub(super) fn cycle_terminal(&mut self, reverse: bool, w: &mut Win, cx: &mut Cx) {
        let ids: Vec<_> = self.terminal.list().map(|v| v.id).collect();
        let Some(active) = self.terminal.id() else {
            return;
        };
        let Some(i) = ids.iter().position(|v| *v == active) else {
            return;
        };
        let i = if reverse {
            (i + ids.len() - 1) % ids.len()
        } else {
            (i + 1) % ids.len()
        };
        self.terminal.choose(ids[i]);
        self.reveal_terminal(w, cx)
    }
    pub(super) fn end_current_terminal(&mut self, w: &mut Win, cx: &mut Cx) {
        if let Some(id) = self.terminal.id() {
            self.end_terminal(id, w, cx)
        }
    }
    fn end_terminal(&mut self, id: u64, w: &mut Win, cx: &mut Cx) {
        self.terminal.remove(id);
        if self.terminal.is_some() {
            self.reveal_terminal(w, cx)
        } else {
            self.close_panel(w, cx)
        }
    }
    pub(super) fn start_terminal(&mut self, w: &mut Win, cx: &mut Cx) {
        let cwd = self.cwd();
        self.panel = Some(Panel::Terminal);
        self.terminal.show(&cwd);
        match Terminal::start(&cwd) {
            Err(e) => {
                self.session.banner = Some(format!("{}: {e}", tr("Terminal")));
                if !self.terminal.is_some() {
                    self.panel = None
                }
            }
            Ok((term, rx)) => {
                let id = self.terminal.add(term);
                self.reveal_terminal(w, cx);
                cx.spawn_in(w, async move |weak, ctx| {
                    while let Ok(data) = rx.recv().await {
                        let res = weak.update(ctx, |t, cx| {
                            if let Some(term) = t.terminal.get_mut(id) {
                                term.process(&data);
                                for _ in 0..32 {
                                    if let Ok(bytes) = rx.try_recv() {
                                        term.process(&bytes)
                                    } else {
                                        break;
                                    }
                                }
                                if t.panel == Some(Panel::Terminal) && t.terminal.id() == Some(id) {
                                    t.refresh_terminal_matches(cx);
                                    cx.notify()
                                }
                                true
                            } else {
                                false
                            }
                        });
                        if !res.unwrap_or(false) {
                            return;
                        }
                        ctx.background_executor()
                            .timer(Duration::from_millis(16))
                            .await;
                    }
                    let _ = weak.update(ctx, |t, cx| {
                        if let Some(term) = t.terminal.get_mut(id) {
                            term.closed = true;
                            cx.notify()
                        }
                    });
                })
                .detach()
            }
        }
    }
    pub(super) fn restart_terminal(&mut self, w: &mut Win, cx: &mut Cx) {
        if let Some(id) = self.terminal.id()
            && self.terminal.as_ref().is_some_and(|p| p.closed)
        {
            self.terminal.remove(id)
        }
        self.start_terminal(w, cx)
    }
    pub(super) fn terminal_tabs(&self, cx: &mut Cx) -> Tile {
        let c = self.colors();
        let mut tabs = row()
            .id("terminal-tabs")
            .track_scroll(&self.terminal.scroll)
            .overflow_x_scroll()
            .flex_shrink_0()
            .h(px(36.))
            .w_full()
            .gap(px(4.))
            .px(px(8.))
            .border_b_1()
            .border_color(rgb(c.border));
        for (i, shell) in self.terminal.list().enumerate() {
            let id = shell.id;
            let path = shell.pty.cwd.clone();
            let active = self.terminal.id() == Some(id);
            let title = if shell.pty.closed {
                format!("{} {}", tr("Exited"), i + 1)
            } else if i == 0 {
                "PowerShell".into()
            } else {
                format!("PowerShell {}", i + 1)
            };
            tabs = tabs.child(
                tile(("term-tab", i), cx, move |t, w, cx| {
                    t.terminal.choose(id);
                    t.reveal_terminal(w, cx)
                })
                .h(px(26.))
                .rounded(px(7.))
                .flex_shrink_0()
                .pl(px(8.))
                .pr(px(4.))
                .gap(px(6.))
                .when(active, |v| v.bg(rgb(c.raised)))
                .hover(move |s| s.bg(rgb(c.hover)))
                .child(icon(
                    "square-terminal",
                    14.,
                    if active { c.fg } else { c.muted },
                ))
                .child(label(title).text_size(px(12.5)).text_color(rgb(if active {
                    c.fg
                } else {
                    c.muted
                })))
                .child(
                    tile(("term-close", i), cx, move |t, w, cx| {
                        t.end_terminal(id, w, cx)
                    })
                    .size(px(18.))
                    .rounded(px(5.))
                    .justify_center()
                    .hover(move |s| s.bg(rgb(c.badge)))
                    .child(icon("x", 12., c.muted))
                    .tooltip_show_delay(Duration::from_millis(200))
                    .tooltip(move |w, cx| {
                        fast_tooltip(
                            tr("End terminal session"),
                            None,
                            c,
                            c.bg == 0xffffff,
                            w,
                            cx,
                        )
                    }),
                )
                .tooltip_show_delay(std::time::Duration::from_millis(200))
                .tooltip(move |w, cx| fast_tooltip(path.clone(), Some(340.), c, c.bg == 0xffffff, w, cx)),
            )
        }
        tabs
    }
}

pub(super) fn clean_paste(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
                ' '
            } else {
                c
            }
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::clean_paste;
    #[test]
    fn terminal_paste_cannot_submit_commands() {
        assert_eq!(clean_paste("a\r\nb\t\u{1b}[3~\u{3}"), "a  b  [3~ ");
        assert_eq!(clean_paste("مرحبا こんにちは"), "مرحبا こんにちは");
    }
}
