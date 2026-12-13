use super::*;
use crate::session::windows_key;
use std::{cell::Cell, rc::Rc};

#[derive(Clone, PartialEq)]
pub(super) enum Group {
    Pins,
    Projects,
    Threads(String),
}

#[derive(Clone)]
struct MovedRow {
    group: Group,
    epoch: u64,
    key: String,
    label: String,
    width: f32,
    colors: Colors,
}
impl MovedRow {
    fn same_group(&self, other: &Self) -> bool {
        self.epoch == other.epoch && self.group == other.group && self.key != other.key
    }
}
impl Render for MovedRow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let c = self.colors;
        row()
            .h(px(31.))
            .w(px(self.width))
            .px(px(9.))
            .gap(px(8.))
            .bg(rgb(c.pop))
            .text_color(rgb(c.fg))
            .rounded(px(9.))
            .shadow_md()
            .text_size(px(14.))
            .border_1()
            .border_color(rgb(c.badge))
            .child(icon(
                match self.group {
                    Group::Projects => "folder",
                    Group::Pins => "pin",
                    Group::Threads(_) => "message-circle",
                },
                14.,
                c.muted,
            ))
            .child(label(self.label.clone()).flex_1())
    }
}
#[derive(Default)]
pub(super) struct Reveal(Rc<Cell<bool>>);
impl Reveal {
    pub fn request(&self) {
        self.0.set(true)
    }
    pub fn pending(&self) -> bool {
        self.0.get()
    }
    pub fn attach(&self, element: Tile, scroll: &ScrollHandle) -> Tile {
        if !self.pending() {
            return element;
        }
        let once = self.0.clone();
        let viewport = scroll.clone();
        element.child(
            canvas(
                move |bounds, window, cx| {
                    let port = viewport.bounds();
                    if port.size.height < px(10.)
                        || bounds.size.height < px(5.)
                        || !once.replace(false)
                    {
                        return;
                    }
                    let margin = px(5.);
                    let top = bounds.top() - port.top() - margin;
                    let bottom = bounds.bottom() - port.bottom() + margin;
                    let delta = if top < px(0.) {
                        top
                    } else if bottom > px(0.) {
                        bottom
                    } else {
                        return;
                    };
                    let viewport = viewport.clone();
                    window.defer(cx, move |w, _| {
                        let mut offset = viewport.offset();
                        offset.y = (offset.y - delta).clamp(-viewport.max_offset().y, px(0.));
                        viewport.set_offset(offset);
                        w.refresh()
                    })
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
    }
}

impl Desktop {
    pub(super) fn thread_group(&self, t: &Thread, indent: bool) -> Group {
        if self.prefs().pinned.contains(&t.id) {
            return Group::Pins;
        }
        if !indent {
            return Group::Threads("recents".into());
        }
        Group::Threads(if t.section.is_empty() {
            windows_key(self.session.projects.root(t))
        } else {
            format!(
                "section/{}",
                if t.section_id.is_empty() {
                    &t.section
                } else {
                    &t.section_id
                }
            )
        })
    }
    pub(super) fn ordered_row(
        &self,
        entry: Tile,
        group: Group,
        key: &str,
        name: &str,
        cx: &mut Cx,
    ) -> Tile {
        if self.attention.active {
            return entry;
        }
        let colors = self.colors();
        let item = MovedRow {
            group,
            epoch: self.session.account_epoch,
            key: key.to_owned(),
            label: name.to_string(),
            width: (self.prefs().sidebar - 32.).clamp(190., 312.),
            colors,
        };
        let hover = item.clone();
        entry
            .on_drag(item.clone(), |row, _, _, cx| cx.new(|_| row.clone()))
            .drag_over::<MovedRow>(move |s, drag, _, _| {
                if hover.same_group(drag) {
                    s.bg(rgb(colors.selected))
                        .border_1()
                        .border_color(rgb(colors.muted))
                } else {
                    s
                }
            })
            .on_drop(cx.listener(move |t, drag: &MovedRow, _, cx| {
                if !item.same_group(drag) || t.session.account_epoch != item.epoch {
                    return;
                }
                let from = drag.key.as_str();
                let to = item.key.as_str();
                let changed =
                    match &item.group {
                        Group::Projects => {
                            let dirs = t.project_paths();
                            t.session.prefs.order.move_folder(&dirs, from, to)
                        }
                        Group::Pins => {
                            crate::model::order::move_to(&mut t.session.prefs.pinned, from, to)
                        }
                        Group::Threads(group) => {
                            let valid =
                                |key: &str| {
                                    t.session.threads.iter().find(|x| x.id == key).is_some_and(
                                        |row| t.thread_group(row, group != "recents") == item.group,
                                    )
                                };
                            if !valid(from) || !valid(to) {
                                return;
                            }
                            let prefs = &mut t.session.prefs;
                            prefs
                                .order
                                .move_chat(&t.session.threads, prefs.newest_first, from, to)
                        }
                    };
                if changed {
                    t.session.save();
                    cx.notify()
                }
                cx.stop_propagation()
            }))
    }
}

impl Desktop {
    pub(super) fn prepare_reveal(&mut self) {
        let Some(current) = self
            .session
            .threads
            .iter()
            .find(|t| t.id == self.session.active)
        else {
            return;
        };
        self.reveal.request();
        if self.attention.active || self.prefs().pinned.contains(&current.id) {
            return;
        }
        let (group, mut items) = if !current.section.is_empty() {
            let id = if current.section_id.is_empty() {
                &current.section
            } else {
                &current.section_id
            };
            (
                format!("section/{id}"),
                self.session
                    .threads
                    .iter()
                    .filter(|t| t.section == current.section && t.section_id == current.section_id)
                    .collect::<Vec<_>>(),
            )
        } else {
            if !self.prefs().show_projects {
                return;
            }
            let root = self.session.projects.root(current);
            let Some(dir) = self
                .project_paths()
                .into_iter()
                .take(if self.wide_projects { usize::MAX } else { 6 })
                .find(|p| p.eq_ignore_ascii_case(root))
            else {
                return;
            };
            (
                dir,
                self.session
                    .threads
                    .iter()
                    .filter(|t| {
                        t.section.is_empty()
                            && self.session.projects.root(t).eq_ignore_ascii_case(root)
                    })
                    .collect(),
            )
        };
        self.prefs()
            .order
            .sort_chats(&mut items, self.prefs().newest_first);
        let skip = self.prefs().limit_project_threads;
        if items.iter().skip(skip).any(|v| v.id == current.id) {
            self.expanded.insert(group.clone());
        }
        self.session.prefs.collapsed.remove(&group);
    }
}
