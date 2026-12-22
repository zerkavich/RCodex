use super::*;
use crate::session::UnreadSnapshot;

#[derive(Default)]
pub(super) struct Attention {
    pub active: bool,
    pub held: HashSet<String>,
    pub confirmation: UnreadSnapshot,
    alternate_scroll: ScrollHandle,
}
impl Attention {
    pub fn capture(&mut self, session: &Session) {
        if self.active {
            self.held.extend(
                session
                    .threads
                    .iter()
                    .filter(|t| session.priority(t))
                    .map(|t| t.id.clone()),
            );
        }
    }
}

fn day_group(time: i64, today: chrono::NaiveDate) -> usize {
    let Some(date) = chrono::DateTime::from_timestamp(time, 0) else {
        return 4;
    };
    match (today - date.with_timezone(&chrono::Local).date_naive()).num_days() {
        ..=0 => 0,
        1 => 1,
        2..=6 => 2,
        7..=29 => 3,
        _ => 4,
    }
}

impl Desktop {
    pub(super) fn toggle_priority_view(&mut self) {
        self.attention.active = !self.attention.active;
        self.attention.held.clear();
        self.attention.capture(&self.session);
        if self.attention.active {
            self.attention.alternate_scroll = ScrollHandle::new();
            self.web_zoom = false;
            if animation::drawer_mode(
                self.last_bounds.0,
                self.prefs().sidebar,
                self.panel.is_some(),
            ) {
                self.motion.drawer_open = true
            } else if self.prefs().sidebar_hidden {
                self.session.prefs.sidebar_hidden = false;
                self.session.save()
            }
        }
        std::mem::swap(&mut self.side_scroll, &mut self.attention.alternate_scroll)
    }
    pub(super) fn request_clear_unreads(&mut self) {
        self.attention.confirmation = self.session.unread_snapshot();
        if self.attention.confirmation.len() == 0 {
            self.session.banner = Some(tr("No unread chats in the sidebar.").into());
            return;
        }
        self.popup(Menu::MarkRead);
        self.menu_xy = (self.prefs().sidebar.min(self.last_bounds.0) * 0.16, 84.)
    }
    pub(super) fn confirm_clear_unreads(&mut self) {
        let snapshot = std::mem::take(&mut self.attention.confirmation);
        let total = snapshot.len();
        let sent = self.session.clear_unreads(snapshot);
        if sent < total {
            self.session.banner =
                Some(tr("Chats that changed or left the sidebar were skipped.").into())
        }
    }
    pub(super) fn activity_bar(&self, cx: &mut Cx) -> Div {
        let c = self.colors();
        row()
            .w_full()
            .h(px(37.))
            .px(px(10.))
            .gap(px(6.))
            .flex_shrink_0()
            .child(button(
                "exit-activity",
                "chevron-left",
                self.hint(tr("Turn off activity view  Ctrl+Alt+U")),
                c,
                cx,
                |t, _, _| t.toggle_priority_view(),
            ))
            .child(
                label(tr("Activity"))
                    .text_size(px(14.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .flex_1(),
            )
            .child(button(
                "clear-read",
                "refresh-cw",
                tr("Clear read chats"),
                c,
                cx,
                |t, _, _| {
                    t.attention.held.clear();
                    t.attention.capture(&t.session);
                    t.side_scroll.set_offset(Default::default())
                },
            ))
            .child(button(
                "priority-options",
                "ellipsis",
                tr("Activity view options"),
                c,
                cx,
                |t, _, _| t.popup(Menu::Activity),
            ))
    }
    pub(super) fn activity_list(&self, mut scroll: Tile, cx: &mut Cx) -> Tile {
        let c = self.colors();
        let z = self.prefs().zoom;
        let today = chrono::Local::now().date_naive();
        let mut groups: [Vec<&Thread>; 7] = Default::default();
        for thread in super::chrome::sidebar_threads(&self.session.threads) {
            let group = if self.prefs().activity_priority
                && (self.session.priority(thread) || self.attention.held.contains(&thread.id))
            {
                0
            } else if self.prefs().activity_pins && self.prefs().pinned.contains(&thread.id) {
                1
            } else {
                day_group(thread.updated, today) + 2
            };
            groups[group].push(thread);
        }
        groups[1].sort_by_key(|t| self.prefs().pinned.iter().position(|v| v == &t.id));
        let mut i = 0;
        let titles = [
            tr("Priority"),
            tr("Закреплённые"),
            tr("Today"),
            tr("Yesterday"),
            tr("Previous 7 days"),
            tr("Previous 30 days"),
            tr("Older"),
        ];
        for (g, items) in groups.into_iter().enumerate() {
            if items.is_empty() && (g > 0 || !self.prefs().activity_priority) {
                continue;
            }
            let n = items.len();
            let header = row()
                .w_full()
                .flex_shrink_0()
                .px(px(8.))
                .mt(px(if i == 0 { 6. } else { 16. }))
                .mb(px(6.))
                .gap(px(6.))
                .text_size(px(13. * z))
                .text_color(rgb(c.muted))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label(titles[g]))
                .when(g == 0 && n > 0, |s| {
                    s.child(label(n.to_string()).text_size(px(11.5)))
                });
            scroll = scroll.child(header);
            if n == 0 {
                scroll = scroll.child(
                    label(if self.session.listing {
                        tr("Checking unread chats…")
                    } else {
                        tr("Nothing needs attention")
                    })
                    .h(px(29.))
                    .mx(px(8.))
                    .flex_shrink_0()
                    .text_color(rgb(c.dim))
                    .text_size(px(13.)),
                )
            }
            let section = format!("activity/{g}");
            for thread in items {
                scroll = scroll.child(self.thread_row(thread, &section, false, i, cx));
                i += 1
            }
        }
        scroll
    }
}

#[cfg(test)]
mod tests {
    use super::day_group;
    #[test]
    fn calendar_sections_use_local_midnight() {
        let before = chrono::Local::now().date_naive().pred_opt().unwrap();
        let time = before
            .and_hms_opt(23, 58, 0)
            .unwrap()
            .and_local_timezone(chrono::Local)
            .earliest()
            .unwrap()
            .timestamp();
        assert_eq!(day_group(time, before), 0);
        assert_eq!(day_group(time, before.succ_opt().unwrap()), 1);
        assert_eq!(day_group(time, before + chrono::Days::new(8)), 3);
        assert_eq!(day_group(time, before + chrono::Days::new(34)), 4);
    }
}
