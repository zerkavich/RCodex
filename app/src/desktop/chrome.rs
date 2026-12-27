use super::*;
use std::{collections::HashMap, io::Read};

#[derive(Default)]
pub(super) struct WorldNames {
    dirs: HashSet<String>,
    names: HashMap<String, String>,
}

fn section_display_name(name: &str) -> String {
    if matches!(name, "Pinned" | "Закреплённые") {
        tr("Pinned").to_owned()
    } else {
        name.to_owned()
    }
}

fn bedrock_label(root: &Path) -> Option<String> {
    if !root
        .parent()?
        .file_name()?
        .to_str()?
        .eq_ignore_ascii_case("minecraftWorlds")
    {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(root.join("levelname.txt"))
        .ok()?
        .take(512)
        .read_to_end(&mut bytes)
        .ok()?;
    let title = one_line(
        std::str::from_utf8(&bytes)
            .ok()?
            .trim_start_matches('\u{feff}'),
        80,
    );
    (!title.is_empty()).then_some(title)
}

impl Desktop {
    pub(super) fn panel_menu_button(&self, id: &'static str, c: Colors, cx: &mut Cx) -> Tile {
        button(id, "list-tree", tr("Open a panel"), c, cx, |t, _, _| {
            t.popup(Menu::Panels)
        })
    }

    pub(super) fn right_panel_toggle(&self, id: &'static str, c: Colors, cx: &mut Cx) -> Tile {
        button(
            id,
            "panel-right",
            tr(if self.panel.is_some() {
                "Close panel"
            } else {
                "Show right panel"
            }),
            c,
            cx,
            Self::toggle_workspace,
        )
    }

    pub(super) fn titlebar(&self, maximized: bool, cx: &mut Cx) -> Div {
        let c = self.colors();
        let z = self.prefs().zoom;
        let menu_fg = if self.prefs().light { c.muted } else { 0x9f9d9f };
        let drag = |n: f32| {
            div()
                .h_full()
                .w(px(n))
                .window_control_area(WindowControlArea::Drag)
        };
        let mut title = row()
            .h(px(36.))
            .w_full()
            .flex_shrink_0()
            .text_size(px(14. * z))
            .text_color(rgb(menu_fg))
            .child(drag(10.))
            .child(button(
                "sidebar",
                "panel-left",
                self.hint(tr("Боковая панель · Ctrl+B")),
                c,
                cx,
                |t, _, _| t.toggle_sidebar(),
            ))
            .child(div().w(px(10.)))
            .child(
                button(
                    "back",
                    "chevron-left",
                    tr("Назад · Alt+←"),
                    c,
                    cx,
                    |t, w, cx| t.navigate(true, w, cx),
                )
                .opacity(if self.session.back.is_empty() {
                    0.35
                } else {
                    0.85
                }),
            )
            .child(div().w(px(10.)))
            .child(
                button(
                    "forward",
                    "chevron-right",
                    tr("Вперёд · Alt+→"),
                    c,
                    cx,
                    |t, w, cx| t.navigate(false, w, cx),
                )
                .opacity(if self.session.forward.is_empty() {
                    0.35
                } else {
                    0.85
                }),
            )
            .child(div().w(px(12.)));
        for (i, (name, menu)) in [
            (tr("Файл"), Menu::File),
            (tr("Правка"), Menu::Edit),
            (tr("Вид"), Menu::View),
            (tr("Справка"), Menu::Help),
        ]
        .into_iter()
        .enumerate()
        {
            let hkey = SharedString::from(format!("title-menu-{i}"));
            let hcb = hkey.clone();
            let h = self.motion.hover_progress(&hkey);
            title = title.child(
                tile(("title-menu", i), cx, move |t, _, _| t.popup(menu))
                    .h(px(28.))
                    .pl(px(10.4))
                    .pr(px(if i == 0 { 11.7 } else { 10.55 }))
                    .rounded_md()
                    .bg(animation::fade_rgba(c.chrome_hover(), h))
                    .text_color(animation::lerp_rgb(menu_fg, c.fg, h))
                    .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                        t.motion.set_hover(hcb.clone(), *inside);
                        cx.notify();
                    }))
                    .aria_label(if menu == Menu::View {
                        tr("Вид · Alt+V")
                    } else {
                        name
                    })
                    .child(name),
            )
        }
        title = title.child(
            space()
                .h_full()
                .window_control_area(WindowControlArea::Drag),
        );
        for (name, area) in [
            ("minus", WindowControlArea::Min),
            ("square", WindowControlArea::Max),
            ("x", WindowControlArea::Close),
        ] {
            let n = match name {
                "square" => 12.5,
                "minus" => 16.,
                _ => 18.,
            };
            let hkey = SharedString::from(format!("win-ctrl-{name}"));
            let hcb = hkey.clone();
            let h = self.motion.hover_progress(&hkey);
            let hover_bg = if name == "x" {
                animation::fade_rgba(rgba(0xbf333cff), h)
            } else {
                animation::fade_rgba(c.chrome_hover(), h)
            };
            let fg_color = if name == "x" {
                animation::lerp_rgb(c.fg, 0xffffff, h)
            } else {
                rgb(c.fg)
            };
            title = title.child(
                row()
                    .id(name)
                    .h_full()
                    .w(px(45.7))
                    .justify_center()
                    .window_control_area(area)
                    .text_color(fg_color)
                    .bg(hover_bg)
                    .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                        t.motion.set_hover(hcb.clone(), *inside);
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .path(format!(
                                "icons/{}.svg",
                                if name == "square" && maximized {
                                    "restore-window"
                                } else {
                                    name
                                }
                            ))
                            .size(px(n))
                            .text_color(fg_color),
                    ),
            )
        }
        title
    }
    pub(super) fn project_paths(&self) -> Vec<String> {
        let mut paths = vec![];
        let mut seen = HashSet::new();
        use crate::session::windows_key;
        let projects = &self.session.projects;
        let hidden = self
            .prefs()
            .hidden
            .iter()
            .map(|p| windows_key(p))
            .collect::<HashSet<_>>();
        let named = projects.items.iter().map(|p| &p.roots[0]);
        let inferred = self
            .session
            .threads
            .iter()
            .filter(|t| projects.items.is_empty() && !projectless(&t.cwd))
            .map(|t| &t.cwd);
        for path in self.prefs().projects.iter().chain(named).chain(inferred) {
            let path = projects.by_path(path).map(|p| &p.roots[0]).unwrap_or(path);
            let key = windows_key(path);
            if !path.is_empty() && !hidden.contains(&key) && seen.insert(key) {
                paths.push(path.clone())
            }
        }
        self.prefs().order.sort_folders(&mut paths);
        paths
    }
    pub(super) fn refresh_sidebar_labels(&mut self, cx: &mut Cx) {
        let mut seen = HashSet::new();
        self.repeated_titles.clear();
        for thread in &self.session.threads {
            let prefix = one_line(&crate::model::display_thread_title(&thread.title), 28);
            if !seen.insert(prefix.clone()) {
                self.repeated_titles.insert(prefix);
            }
        }
        let dirs: HashSet<String> = self
            .project_paths()
            .into_iter()
            .filter(|dir| {
                self.session.projects.label(dir) == file_name(dir)
                    && Path::new(dir)
                        .parent()
                        .and_then(Path::file_name)
                        .is_some_and(|name| name.eq_ignore_ascii_case("minecraftWorlds"))
            })
            .collect();
        if dirs == self.world_names.dirs {
            return;
        }
        self.world_names.dirs.clone_from(&dirs);
        let lookup = dirs.clone();
        let job = cx.background_spawn(async move {
            lookup
                .into_iter()
                .filter_map(|dir| bedrock_label(Path::new(&dir)).map(|label| (dir, label)))
                .collect()
        });
        cx.spawn(async move |weak, cx| {
            let names = job.await;
            let _ = weak.update(cx, |this, cx| {
                if this.world_names.dirs == dirs {
                    this.world_names.names = names;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn thread_row(
        &self,
        t: &Thread,
        section: &str,
        indent: bool,
        index: usize,
        cx: &mut Cx,
    ) -> Tile {
        let c = self.colors();
        let id = t.id.clone();
        let target = id.clone();
        let right = target.clone();
        let selected = self.session.active == id;
        let chat = self.session.chats.get(&id);
        let busy = t.active || chat.is_some_and(Chat::busy);
        let waiting = t.waiting || chat.is_some_and(|c| !c.requests.is_empty());
        let z = self.prefs().zoom;
        let row_key = format!("{}/{section}/{}", section.len(), t.id);
        let grp = SharedString::from(format!("history/{row_key}"));
        let title = crate::model::display_thread_title(&t.title);
        let wt_branch = self.linked_worktree_badge(&t.cwd);
        let hint = SharedString::from(if let Some(ref b) = wt_branch {
            format!("{}\nWorktree: {b}\n{}", title, t.cwd)
        } else {
            format!("{}\n{}", title, t.cwd)
        });
        let similar = self.repeated_titles.contains(&one_line(&title, 28));
        let can_manage = !t.id.starts_with('@')
            && !chat.is_some_and(|c| c.temporary.is_some());
        let pinned = self.prefs().pinned.contains(&t.id);
        let pin_id = t.id.clone();
        let archive_id = target;
        let row_id = SharedString::from(format!("thread/{row_key}"));
        let pin_el_id = SharedString::from(format!("thread-pin/{row_key}"));
        let archive_el_id = SharedString::from(format!("thread-archive/{row_key}"));

        let h = self.motion.hover_progress(&grp);
        let row_alpha = if selected { c.chrome_selected().a } else { 0. };
        let surface = animation::lerp_rgb(
            c.top,
            if self.prefs().light { 0x0d0d0d } else { 0xffffff },
            row_alpha,
        );
        let edge_fade = |end| linear_gradient(
            90.,
            linear_color_stop(Rgba { a: 0., ..surface }, 0.),
            linear_color_stop(surface, end),
        );
        let hover_key = grp.clone();
        let displayed = t.clone();
        let mut entry = tile(row_id, cx, move |t, w, cx| {
            t.switch_displayed(displayed.clone(), w, cx)
        })
        .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
            t.motion.set_hover(hover_key.clone(), *inside);
            cx.notify();
        }))
        .w_full()
        .relative()
        .overflow_hidden()
        .flex_shrink_0()
        .h(px(30. * z))
        .mb(px(1. * z))
        .rounded(px(10.))
        .pl(px(if indent { 32. } else { 8. }))
        .pr(px(11.))
        .gap(px(5.))
        .when(selected, |s| s.bg(c.chrome_selected()))
        .text_color(animation::lerp_rgb(c.muted, c.fg, if selected { 1. } else { h }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |t, e: &MouseDownEvent, _, cx| {
                t.click_xy = (e.position.x.into(), e.position.y.into());
                t.target = right.clone();
                t.popup(Menu::Thread);
                cx.stop_propagation();
                cx.notify()
            }),
        )
        .when(wt_branch.is_some(), |s| {
            s.child(icon("git-fork", 12., self.prefs().accent).flex_shrink_0())
        })
        .child(
            div()
                .id("thread-title")
                .relative()
                .flex_1()
                .min_w_0()
                .pr(px(4.))
                .overflow_hidden()
                .whitespace_nowrap()
                .child(title)
                .child(
                    div()
                        .absolute()
                        .right_0()
                        .top_0()
                        .bottom_0()
                        .w(px(14. * z))
                        .bg(edge_fade(1.)),
                ),
        )
        .tooltip_show_delay(std::time::Duration::from_millis(200))
        .tooltip(move |w, cx| fast_tooltip(hint.clone(), Some(340.), c, c.bg == 0xffffff, w, cx));
        entry = self.ordered_row(entry, self.thread_group(t, indent), &t.id, &t.title, cx);
        if selected {
            entry = self.reveal.attach(entry, &self.side_scroll)
        }
        if waiting {
            entry = entry.child(icon("circle-alert", 14., 0xf0b063))
        } else if busy {
            entry = entry.child(self.spinner(index, c.subtle))
        } else if self.session.unread(&t.id) {
            entry = entry.child(div().size(px(6.)).flex_shrink_0().rounded_full().bg(rgb(0x55a7ff)))
        } else if self.prefs().show_times || similar {
            entry = entry.child(
                label(short_time(t.updated))
                    .flex_shrink_0()
                    .pl(px(4.))
                    .text_size(px(12. * z))
                    .text_color(rgb(c.muted)),
            )
        }
        if can_manage {
            let pin_tip = if pinned {
                tr("Открепить")
            } else {
                tr("Pin chat")
            };
            let actions = row()
                .id("thread-actions")
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .opacity(h)
                .when(h <= 0., |s| s.invisible())
                .gap(px(2.))
                .pl(px(15. * z))
                .pr(px(5.))
                .bg(edge_fade((15. * z) / (51. + 15. * z)))
                .child(
                    tile(pin_el_id, cx, move |t, _, _| {
                        if t.session.prefs.pinned.contains(&pin_id) {
                            t.session.prefs.pinned.retain(|v| v != &pin_id);
                        } else {
                            t.session.prefs.pinned.push(pin_id.clone());
                        }
                        t.session.save();
                    })
                    .size(px(22.))
                    .rounded_full()
                    .justify_center()
                    .hover(move |s| s.bg(rgb(c.badge)))
                    .child(icon(
                        if pinned { "thread-pin-filled" } else { "thread-pin" },
                        16.,
                        if pinned { c.fg } else { c.muted },
                    ))
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(pin_tip, Some(340.), c, c.bg == 0xffffff, w, cx)),
                )
                .child(
                    tile(archive_el_id, cx, move |t, _, cx| {
                        t.archive_thread(archive_id.clone(), true, cx);
                    })
                    .size(px(22.))
                    .rounded_full()
                    .justify_center()
                    .hover(move |s| s.bg(rgb(c.badge)))
                    .child(icon("archive", 13.5, c.subtle))
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(tr("Архивировать"), None, c, c.bg == 0xffffff, w, cx)),
                );
            entry = entry.child(actions);
        }
        entry
    }
    pub(super) fn sidebar(&self, width: f32, cx: &mut Cx) -> Div {
        let c = self.colors();
        let z = self.prefs().zoom;
        let mica = super::mica_supported();
        let mut side = col()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .text_color(rgb(c.subtle))
            .text_size(px(14. * z))
            .child(
                row()
                    .h(px(45.5))
                    .flex_shrink_0()
                    .pl(px(12.))
                    .pr(px(18.5))
                    .child(
                        tile("product", cx, |t, _, _| t.popup(Menu::Product))
                            .gap(px(7.))
                            .pl(px(4.))
                            .pr(px(9.))
                            .h(px(34.))
                            .rounded_md()
                            .hover(move |s| s.bg(c.chrome_hover()))
                            .aria_label("Codex")
                            .child(
                                svg()
                                    .path("codex-caption.svg")
                                    .relative()
                                    .top(px(0.5))
                                    .w(px(58. * z))
                                    .h(px(14.9 * z))
                                    .text_color(rgb(if self.prefs().light {
                                        c.fg
                                    } else {
                                        0xd0cfd1
                                    })),
                            )
                            .child(icon("chevron-down", 12., c.muted).relative().top(px(2.4))),
                    )
                    .child(space())
                    .child(
                        button(
                            "sort",
                            if self.attention.active {
                                "activity"
                            } else {
                                "list-filter"
                            },
                            tr("Фильтр и сортировка"),
                            c,
                            cx,
                            |t, _, _| t.popup(Menu::Sort),
                        )
                        .text_color(rgb(c.muted)),
                    )
                    .child(div().w(px(6.)))
                    .child(
                        button(
                            "search",
                            "search",
                            self.hint(tr("Поиск · Ctrl+K / Ctrl+Shift+F")),
                            c,
                            cx,
                            |t, w, cx| t.open_search(palette::Scope::All, w, cx),
                        )
                        .text_color(rgb(c.muted)),
                    ),
            )
            .child(
                col()
                    .flex_shrink_0()
                    .px(px(8.))
                    .pr(px(17.))
                    .pt(px(8.4))
                    .pb(px(2.4))
                    .child(
                        tile("new-chat", cx, |t, w, cx| t.new_chat(String::new(), w, cx))
                            .gap(px(9.))
                            .px(px(8.))
                            .h(px(31. * z))
                            .rounded(px(10.))
                            .hover(move |s| s.bg(c.chrome_hover()).text_color(rgb(c.fg)))
                            .child(icon("square-pen", 15., c.subtle))
                            .child(tr("Новый чат")),
                    )
                    .child(
                        tile("open-project", cx, |t, w, cx| t.picker(true, w, cx))
                            .gap(px(9.))
                            .px(px(8.))
                            .h(px(31. * z))
                            .rounded(px(10.))
                            .hover(move |s| s.bg(c.chrome_hover()).text_color(rgb(c.fg)))
                            .child(icon("folder-plus", 15., c.subtle))
                            .child(tr("Открыть проект"))
                            .child(space())
                            .child(
                                label(self.hint("Ctrl+O"))
                                    .text_size(px(12. * z))
                                    .text_color(rgb(c.dim)),
                            ),
                    )
                    .child({
                        let count = self.session.plugins.len()
                            + self.session.catalog.apps.len()
                            + self
                                .session
                                .extensions
                                .servers
                                .iter()
                                .filter(|srv| {
                                    !self
                                        .session
                                        .plugins
                                        .iter()
                                        .any(|p| p.name.eq_ignore_ascii_case(&srv.name))
                                })
                                .count();
                        tile("sidebar-plugins", cx, |t, w, cx| {
                            t.open_integrations_page(settings::Page::Plugins, w, cx)
                        })
                        .gap(px(9.))
                        .px(px(8.))
                        .h(px(31. * z))
                        .rounded(px(10.))
                        .hover(move |s| s.bg(c.chrome_hover()).text_color(rgb(c.fg)))
                        .child(icon("puzzle", 15., c.subtle))
                        .child(tr("Плагины"))
                        .child(space())
                        .when(count > 0, |s| {
                            s.child(
                                label(count.to_string())
                                    .text_size(px(12. * z))
                                    .text_color(rgb(c.dim)),
                            )
                        })
                    })
                    .child({
                        let count = self.session.skills.len();
                        tile("sidebar-skills", cx, |t, w, cx| {
                            t.open_integrations_page(settings::Page::Skills, w, cx)
                        })
                        .gap(px(9.))
                        .px(px(8.))
                        .h(px(31. * z))
                        .rounded(px(10.))
                        .hover(move |s| s.bg(c.chrome_hover()).text_color(rgb(c.fg)))
                        .child(icon("blocks", 15., c.subtle))
                        .child(tr("Скиллы"))
                        .child(space())
                        .when(count > 0, |s| {
                            s.child(
                                label(count.to_string())
                                    .text_size(px(12. * z))
                                    .text_color(rgb(c.dim)),
                            )
                        })
                    }),
            );
        let mut scroll = col()
            .id("sidebar-scroll")
            .flex_1()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.side_scroll)
            .on_scroll(cx.listener(|t, e: &ScrollEvent, _, cx| {
                if let ScrollDelta::Lines(delta) = e.delta
                    && delta.y.abs() > 0.001
                {
                    let jumped = f32::from(e.delta.pixel_delta(px(21. * t.prefs().zoom)).y);
                    let reduced = t.motion.reduced;
                    if t.motion
                        .side_wheel
                        .absorb_wheel(&t.side_scroll, jumped, delta.y * 36., reduced)
                    {
                        cx.notify();
                    }
                } else {
                    t.motion.side_wheel.cancel();
                }
            }))
            .px(px(8.))
            .pr(px(12.))
            .pt(px(5.))
            .pb(px(15.));
        let mut ix = 0;
        let section = |name: &str| {
            label(name.to_string())
                .text_size(px(15. * z))
                .text_color(rgb(c.muted))
                .font_weight(FontWeight::SEMIBOLD)
                .flex_shrink_0()
                .mx(px(8.))
                .mt(px(16.))
                .mb(px(6.))
        };
        let mut local: Vec<_> = self
            .session
            .chats
            .iter()
            .filter(|(_, v)| v.temporary.is_some())
            .collect();
        local.sort_by_key(|(_, chat)| std::cmp::Reverse(chat.info.updated));
        if !local.is_empty() {
            scroll = scroll.child(section(tr("Временные")));
            for (i, (key, chat)) in local.into_iter().enumerate() {
                let key = key.clone();
                let is_side = chat.side_parent().is_some();
                let slot = chat.draft_id.clone();
                let active = key == self.session.active
                    || self.panel == Some(Panel::Side) && slot == self.side.slot;
                let open = slot.clone();
                let name = if let Some(parent) =
                    chat.side_parent().and_then(|p| self.session.chats.get(p))
                {
                    format!("{} · {}", chat.info.title, parent.info.title)
                } else if let Some(prompt) = chat
                    .messages
                    .iter()
                    .find(|v| v.role == crate::model::Role::User)
                {
                    one_line(&crate::model::display_thread_title(&prompt.text), 66)
                } else {
                    crate::model::display_thread_title(&chat.info.title)
                };
                scroll = scroll.child(
                    tile(("local", i), cx, move |t, w, cx| {
                        if let Some((_, v)) = t.session.temporary_slot(&open)
                            && v.side_parent() == Some(t.session.active.as_str())
                            && v.requests.is_empty()
                        {
                            t.select_side(&open, w, cx)
                        } else {
                            t.switch(key.clone(), w, cx)
                        }
                    })
                    .w_full()
                    .flex_shrink_0()
                    .h(px(31. * z))
                    .rounded(px(10.))
                    .gap(px(9.))
                    .px(px(8.))
                    .when(active, |s| s.bg(c.chrome_selected()).text_color(rgb(c.fg)))
                    .when(!active, |s| s.hover(move |s| s.bg(c.chrome_hover())))
                    .child(icon(
                        if is_side {
                            "messages-square"
                        } else {
                            "message-circle-dashed"
                        },
                        15.,
                        c.muted,
                    ))
                    .child(label(name).flex_1())
                    .when(chat.unread || !chat.requests.is_empty(), |s| {
                        s.child(div().size(px(7.)).rounded_full().bg(rgb(self.prefs().accent)))
                    })
                    .when(chat.busy(), |s| {
                        s.child(icon("loader-circle", 14., c.subtle))
                    })
                    .when(!chat.busy(), |s| {
                        s.child(
                            tile(("close-local", i), cx, move |t, w, cx| {
                                t.request_temp_close(&slot, w, cx)
                            })
                            .size(px(20.))
                            .justify_center()
                            .rounded_md()
                            .hover(move |s| s.bg(rgb(c.badge)))
                            .child(icon("x", 12., c.muted)),
                        )
                    }),
                )
            }
        }
        let drafts = self.draft_count();
        if drafts > 0 {
            scroll = scroll.child(
                tile("drafts", cx, |t, w, cx| t.show_modal(Modal::Drafts, w, cx))
                    .w_full()
                    .h(px(31. * z))
                    .rounded(px(10.))
                    .gap(px(9.))
                    .px(px(8.))
                    .flex_shrink_0()
                    .hover(move |s| s.bg(c.chrome_hover()))
                    .child(icon("pencil", 15., c.muted))
                    .child(tr("Черновики"))
                    .child(space())
                    .child(
                        label(drafts.to_string())
                            .text_color(rgb(c.muted))
                            .text_size(px(12.)),
                    ),
            )
        }
        if self.attention.active {
            side = side.child(self.activity_bar(cx));
            scroll = self.activity_list(scroll, cx);
        } else {
            let mut shown = HashSet::new();
            let threads = sidebar_threads(&self.session.threads).collect::<Vec<_>>();
            for key in &self.prefs().pinned {
                if let Some(&t) = threads.iter().find(|t| &t.id == key)
                    && shown.insert(t.id.clone())
                {
                    if ix == 0 {
                        scroll = scroll.child(section(tr("Закреплённые")))
                    }
                    scroll = scroll.child(self.thread_row(t, "pinned", false, ix, cx));
                    ix += 1;
                }
            }
            let mut groups: Vec<(String, String, Vec<&Thread>)> = self
                .session
                .catalog
                .sections
                .iter()
                .map(|s| {
                    (
                        format!("section/{}", s.id),
                        section_display_name(&s.name),
                        vec![],
                    )
                })
                .collect();
            for &t in &threads {
                if t.section.is_empty() || shown.contains(&t.id) {
                    continue;
                }
                let stable = if t.section_id.is_empty() {
                    &t.section
                } else {
                    &t.section_id
                };
                let key = format!("section/{stable}");
                if let Some(g) = groups.iter_mut().find(|g| g.0 == key) {
                    g.2.push(t)
                } else {
                    groups.push((key, section_display_name(&t.section), vec![t]))
                }
            }
            let dirs = self.project_paths();
            let limit = if self.wide_projects { dirs.len() } else { 6 };
            if self.prefs().show_projects {
                if !dirs.is_empty() {
                    scroll = scroll.child(section(tr("Проекты")));
                }
                for dir in dirs.iter().take(limit) {
                    let items = threads
                        .iter()
                        .copied()
                        .filter(|t| {
                            t.section.is_empty()
                                && self.session.projects.root(t).eq_ignore_ascii_case(dir)
                                && !shown.contains(&t.id)
                        })
                        .collect::<Vec<_>>();
                    let name = self
                        .world_names
                        .names
                        .get(dir)
                        .cloned()
                        .unwrap_or_else(|| self.session.projects.label(dir));
                    groups.push((dir.clone(), name, items))
                }
            }
            for (i, (dir, name, mut items)) in groups.into_iter().enumerate() {
                self.prefs()
                    .order
                    .sort_chats(&mut items, self.prefs().newest_first);
                let is_section = dir.starts_with("section/");
                let group_key = dir.clone();
                let collapsed = self.prefs().collapsed.contains(&dir);
                let group = SharedString::from(format!("folder-{i}"));
                let folder_h = self.motion.hover_progress(&group);
                let folder_hover_cb = group.clone();
                let progress = self.motion.progress(&dir, !collapsed);
                let k = dir.clone();
                let path = dir.clone();
                let context = dir.clone();
                items.retain(|t| shown.insert(t.id.clone()));
                let mut folder = tile(("folder", i), cx, move |t, _, _| {
                    t.motion.disclosure(&k, !t.prefs().collapsed.contains(&k));
                    if !t.session.prefs.collapsed.remove(&k) {
                        t.session.prefs.collapsed.insert(k.clone());
                    }
                    t.session.save()
                })
                .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                    t.motion.set_hover(folder_hover_cb.clone(), *inside);
                    cx.notify();
                }))
                .group(group.clone())
                .mt(px(if i == 0 { 0. } else { 6. }))
                .h(px(31. * z))
                .flex_shrink_0()
                .w_full()
                .rounded(px(9.))
                .px(px(8.))
                .gap(px(9.))
                .text_color(animation::lerp_rgb(c.muted, c.fg, folder_h))
                .child(
                    svg()
                        .path(format!(
                            "icons/{}.svg",
                            if is_section { "layers" } else { "folder" }
                        ))
                        .size(px(15.))
                        .flex_shrink_0()
                        .text_color(animation::lerp_rgb(
                            if items.is_empty() { c.dim } else { c.subtle },
                            c.fg,
                            folder_h,
                        )),
                )
                .child(label(name.clone()).flex_1())
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |t, e: &MouseDownEvent, _, cx| {
                        t.click_xy = (e.position.x.into(), e.position.y.into());
                        t.target = context.clone();
                        t.popup(Menu::Project);
                        cx.notify();
                    }),
                );
                if is_section {
                    let section = dir.clone();
                    folder = folder.child(
                        tile(("section-options", i), cx, move |t, _, _| {
                            t.target = section.clone();
                            t.popup(Menu::Project)
                        })
                        .size(px(22.))
                        .justify_center()
                        .rounded_md()
                        .opacity(folder_h)
                        .when(folder_h <= 0., |s| s.invisible())
                        .hover(move |s| s.bg(rgb(c.selected)))
                        .child(icon("ellipsis", 15., c.subtle)),
                    );
                } else {
                    folder = self.ordered_row(folder, ordering::Group::Projects, &dir, &name, cx);
                    folder = folder
                        .child(
                            tile(("project-options", i), cx, move |t, _, _| {
                                t.target = path.clone();
                                t.popup(Menu::Project)
                            })
                            .size(px(22.))
                            .justify_center()
                            .rounded_md()
                            .opacity(folder_h)
                            .when(folder_h <= 0., |s| s.invisible())
                            .hover(move |s| s.bg(rgb(c.selected)))
                            .child(icon("ellipsis", 15., c.subtle)),
                        )
                        .child(
                            tile(("project-chat", i), cx, move |t, w, cx| {
                                t.new_chat(dir.clone(), w, cx)
                            })
                            .size(px(22.))
                            .justify_center()
                            .rounded_md()
                            .opacity(folder_h)
                            .when(folder_h <= 0., |s| s.invisible())
                            .hover(move |s| s.bg(rgb(c.selected)))
                            .child(icon("square-pen", 14., c.subtle)),
                        )
                }
                scroll = scroll.child(folder);
                if progress > 0.001 {
                    let mut content = col().flex_shrink_0().w_full().overflow_hidden();
                    let name = group_key.clone();
                    let lim = if self.expanded.contains(&name) {
                        usize::MAX
                    } else {
                        self.prefs().limit_project_threads
                    };
                    for t in items.iter().take(lim) {
                        content = content.child(self.thread_row(t, &group_key, true, ix, cx));
                        ix += 1
                    }
                    if items.len() > self.prefs().limit_project_threads {
                        content = content.child(
                            tile(("show-more", i), cx, move |t, _, _| {
                                if !t.expanded.remove(&name) {
                                    t.expanded.insert(name.clone());
                                }
                            })
                            .h(px(29.))
                            .flex_shrink_0()
                            .pl(px(32.))
                            .text_color(rgb(c.muted))
                            .hover(move |s| s.text_color(rgb(c.fg)))
                            .child(if lim == usize::MAX {
                                tr("Показать меньше")
                            } else {
                                tr("Показать ещё")
                            }),
                        )
                    }
                    let height = items.len().min(lim) as f32 * 31. * z
                        + if items.len() > self.prefs().limit_project_threads {
                            29.
                        } else {
                            0.
                        };
                    scroll = scroll.child(content.when(progress < 1., |s| {
                        s.h(px(height * progress)).opacity(progress)
                    }));
                }
            }
            if self.prefs().show_projects && dirs.len() > 6 {
                scroll = scroll.child(
                    tile("more-projects", cx, |t, _, _| {
                        t.wide_projects = !t.wide_projects
                    })
                    .h(px(31. * z))
                    .flex_shrink_0()
                    .pl(px(8.))
                    .text_color(rgb(c.muted))
                    .hover(move |s| s.text_color(rgb(c.fg)))
                    .child(if self.wide_projects {
                        tr("Показать меньше")
                    } else {
                        tr("Показать ещё")
                    }),
                )
            }
            scroll = scroll.child(section(tr("Недавние")));
            let mut recent = threads
                .into_iter()
                .filter(|t| !shown.contains(&t.id))
                .collect::<Vec<_>>();
            self.prefs()
                .order
                .sort_chats(&mut recent, self.prefs().newest_first);
            for thread in recent {
                scroll = scroll.child(self.thread_row(thread, "recent", false, ix, cx));
                ix += 1
            }
        }
        if self.session.listing || !self.session.ready || self.session.threads.is_empty() {
            let status = if self.session.offline {
                tr("Сервер недоступен")
            } else if self.session.listing || !self.session.ready {
                tr("Загрузка чатов…")
            } else {
                tr("Чатов пока нет")
            };
            scroll = scroll.child(
                label(status)
                    .flex_shrink_0()
                    .mx(px(8.))
                    .text_color(rgb(c.muted))
                    .text_size(px(13.)),
            )
        } else if self.session.more.is_some() {
            scroll = scroll.child(
                tile("more-threads", cx, |t, _, _| t.session.index(false, true))
                    .pl(px(8.))
                    .h(px(32.))
                    .flex_shrink_0()
                    .text_color(rgb(c.muted))
                    .hover(move |s| s.text_color(rgb(c.fg)))
                    .child(tr("Показать ещё")),
            )
        }
        let name = self.session.name();
        let initials = name.chars().take(2).collect::<String>().to_uppercase();
        side = side
            .child(
                col()
                    .relative()
                    .flex_1()
                    .child(scroll)
                    .when(
                        self.side_scroll.max_offset().y + self.side_scroll.offset().y > px(7.),
                        |s| {
                            let color = if mica {
                                if self.prefs().light {
                                    0xffffff
                                } else {
                                    0x181818
                                }
                            } else {
                                c.bottom
                            };
                            let end = rgba((color << 8) | if mica { 0xa6 } else { 0xff });
                            s.child(
                                div()
                                    .absolute()
                                    .bottom_0()
                                    .left_0()
                                    .right(px(10.))
                                    .h(px(18.))
                                    .bg(linear_gradient(
                                        180.,
                                        linear_color_stop(rgba(color << 8), 0.),
                                        linear_color_stop(end, 1.),
                                    )),
                            )
                        },
                    )
                    .child(typography::scrollbar(&self.side_scroll, self.prefs().light)),
            )
            .child(
                row()
                    .h(px(44.))
                    .flex_shrink_0()
                    .pl(px(8.))
                    .pr(px(21.))
                    .gap(px(7.))
                    .child(
                        tile("account", cx, |t, _, _| {
                            t.session.limits();
                            t.popup(Menu::Account)
                        })
                        .flex_1()
                        .min_w_0()
                        .pl(px(8.))
                        .h(px(33.))
                        .rounded(px(9.))
                        .gap(px(6.))
                        .hover(move |s| s.bg(c.chrome_hover()))
                        .child(self.user_avatar(initials, 19.))
                        .child(label(name).text_color(rgb(c.muted))),
                    )
                    .child(self.usage_indicator(c, cx)),
            );
        side
    }
}

pub(super) fn sidebar_threads(threads: &[Thread]) -> impl Iterator<Item = &Thread> {
    let mut ids = HashSet::new();
    threads.iter().filter(move |t| ids.insert(t.id.as_str()))
}

#[cfg(test)]
mod tests {
    use super::{Thread, sidebar_threads};

    #[test]
    fn sidebar_keeps_distinct_ids_with_the_same_title_and_deduplicates_rows() {
        let thread = Thread {
            id: "first".into(),
            title: "Same conversation title".into(),
            ..Default::default()
        };
        let threads = [
            thread.clone(),
            Thread {
                section: "Other section".into(),
                ..thread.clone()
            },
            Thread { id: "second".into(), ..thread },
        ];
        let ids = sidebar_threads(&threads).map(|t| t.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids, ["first", "second"]);
    }
}
