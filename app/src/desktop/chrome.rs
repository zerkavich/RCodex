use super::*;
impl Desktop {
    pub(super) fn titlebar(&self, width: f32, cx: &mut Cx) -> Div {
        let c = self.colors();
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
            .text_size(px(14.65))
            .text_color(rgb(c.muted))
            .child(drag(if width > 1120. { 142.5 } else { 6. }))
            .child(
                button(
                    "sidebar",
                    "panel-left",
                    self.hint("Toggle sidebar  Ctrl+B"),
                    c,
                    cx,
                    |t, _, _| t.toggle_sidebar(),
                )
                .text_color(rgb(c.muted)),
            )
            .child(div().w(px(7.)))
            .child(
                button(
                    "back",
                    "chevron-left",
                    "Back  Alt+Left",
                    c,
                    cx,
                    |t, w, cx| t.navigate(true, w, cx),
                )
                .opacity(if self.session.back.is_empty() {
                    0.38
                } else {
                    0.82
                }),
            )
            .child(
                button(
                    "forward",
                    "chevron-right",
                    "Forward  Alt+Right",
                    c,
                    cx,
                    |t, w, cx| t.navigate(false, w, cx),
                )
                .opacity(if self.session.forward.is_empty() {
                    0.38
                } else {
                    0.82
                }),
            )
            .child(div().w(px(9.5)));
        for (i, (name, menu)) in [
            ("File", Menu::File),
            ("Edit", Menu::Edit),
            ("View", Menu::View),
            ("Help", Menu::Help),
        ]
        .into_iter()
        .enumerate()
        {
            title = title.child(
                tile(("title-menu", i), cx, move |t, _, _| t.popup(menu))
                    .h(px(28.))
                    .pl(px(10.4))
                    .pr(px(if i == 0 { 11.7 } else { 10.55 }))
                    .rounded_md()
                    .hover(move |s| s.bg(rgb(c.hover)).text_color(rgb(c.fg)))
                    .child(name),
            )
        }
        title = title.child(
            space()
                .h_full()
                .window_control_area(WindowControlArea::Drag),
        );
        for (name, area) in [
            ("x", WindowControlArea::Close),
            ("square", WindowControlArea::Max),
            ("minus", WindowControlArea::Min),
        ] {
            let n = match name {
                "square" => 12.5,
                "minus" => 16.,
                _ => 18.,
            };
            title = title.child(
                row()
                    .id(name)
                    .h_full()
                    .w(px(45.7))
                    .justify_center()
                    .window_control_area(area)
                    .text_color(rgb(c.fg))
                    .hover(move |s| s.bg(rgb(if name == "x" { 0xbf333c } else { c.badge })))
                    .child(
                        svg()
                            .path(format!("icons/{name}.svg"))
                            .size(px(n))
                            .text_color(rgb(c.fg)),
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
    pub(super) fn thread_row(&self, t: &Thread, indent: bool, index: usize, cx: &mut Cx) -> Tile {
        let c = self.colors();
        let id = t.id.clone();
        let target = id.clone();
        let right = target.clone();
        let selected = self.session.active == id;
        let chat = self.session.chats.get(&id);
        let busy = t.active || chat.is_some_and(Chat::busy);
        let waiting = t.waiting || chat.is_some_and(|c| !c.requests.is_empty());
        let z = self.prefs().zoom;
        let grp = SharedString::from(format!("history-{index}"));
        let title = t.title.clone();
        let mut entry = tile(("thread", index), cx, move |t, w, cx| {
            t.switch(id.clone(), w, cx)
        })
        .group(grp.clone())
        .w_full()
        .flex_shrink_0()
        .h(px(30. * z))
        .mb(px(1. * z))
        .rounded(px(10.))
        .pl(px(if indent { 32. } else { 8. }))
        .pr(px(11.))
        .gap(px(5.))
        .when(selected, |s| s.bg(rgb(c.selected)).text_color(rgb(c.fg)))
        .when(!selected, |s| s.hover(move |s| s.bg(rgb(c.hover))))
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
        .child(label(title).flex_1());
        entry = self.ordered_row(entry, self.thread_group(t, indent), &t.id, &t.title, cx);
        if selected {
            entry = self.reveal.attach(entry, &self.side_scroll)
        }
        if waiting {
            entry = entry.child(icon("circle-alert", 14., 0xf0b063))
        } else if busy {
            entry = entry.child(self.spinner(index, c.subtle))
        } else if self.session.unread(&t.id) {
            entry = entry.child(div().size(px(7.)).rounded_full().bg(rgb(c.good)))
        } else if self.prefs().show_times {
            entry = entry.child(
                label(short_time(t.updated))
                    .text_size(px(11.5))
                    .text_color(rgb(c.muted)),
            )
        }
        entry.child(
            tile(("thread-more", index), cx, move |t, _, _| {
                t.target = target.clone();
                t.popup(Menu::Thread)
            })
            .absolute()
            .right(px(5.))
            .size(px(23.))
            .rounded_md()
            .justify_center()
            .bg(rgb(if selected { c.selected } else { c.hover }))
            .opacity(0.)
            .group_hover(grp, |s| s.opacity(1.))
            .hover(move |s| s.bg(rgb(c.badge)))
            .child(icon("ellipsis", 15., c.subtle)),
        )
    }
    pub(super) fn sidebar(&self, width: f32, cx: &mut Cx) -> Div {
        let c = self.colors();
        let z = self.prefs().zoom;
        let mut side = col()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .text_color(rgb(c.subtle))
            .text_size(px(14.12 * z))
            .child(
                row()
                    .h(px(45.5))
                    .flex_shrink_0()
                    .pl(px(12.))
                    .pr(px(18.5))
                    .child(
                        tile("product", cx, |t, _, _| t.popup(Menu::Product))
                            .gap(px(6.))
                            .pl(px(4.))
                            .pr(px(9.))
                            .h(px(34.))
                            .rounded_md()
                            .hover(move |s| s.bg(rgb(c.hover)))
                            .aria_label("Codex")
                            .child(
                                svg()
                                    .path("codex-caption.svg")
                                    .relative()
                                    .top(px(0.48))
                                    .w(px(56. * z))
                                    .h(px(14.4 * z))
                                    .text_color(rgb(c.subtle)),
                            )
                            .child(icon("chevron-down", 12., c.muted)),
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
                            "Filter and sort",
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
                            self.hint("Open command menu  Ctrl+K"),
                            c,
                            cx,
                            |t, w, cx| t.show_modal(Modal::Search, w, cx),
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
                            .hover(move |s| s.bg(rgb(c.hover)))
                            .child(icon("square-pen", 15., c.subtle))
                            .child("New chat"),
                    )
                    .when(self.prefs().show_dot, |s| {
                        s.child(
                            tile("open-dot", cx, |_, _, cx| cx.open_url("codex://dots"))
                                .gap(px(9.))
                                .px(px(8.))
                                .h(px(31. * z))
                                .rounded(px(10.))
                                .hover(move |s| s.bg(rgb(c.hover)))
                                .child(icon("dot-link", 15., c.subtle))
                                .child(label(self.prefs().dot_name.clone()).flex_1())
                                .tooltip(|w, cx| {
                                    Tooltip::new("Open Dot in the installed Codex app").build(w, cx)
                                }),
                        )
                    })
                    .when(!self.prefs().show_dot, |s| {
                        s.child(
                            tile("open-project", cx, |t, w, cx| t.picker(true, w, cx))
                                .gap(px(9.))
                                .px(px(8.))
                                .h(px(31. * z))
                                .rounded(px(10.))
                                .hover(move |s| s.bg(rgb(c.hover)))
                                .child(icon("folder-plus", 15., c.subtle))
                                .child("Open project")
                                .child(space())
                                .child(
                                    label(self.hint("Ctrl+O"))
                                        .text_size(px(11.))
                                        .text_color(rgb(c.dim)),
                                ),
                        )
                    }),
            )
            .child(line(c));
        let mut scroll = col()
            .id("sidebar-scroll")
            .flex_1()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.side_scroll)
            .px(px(8.))
            .pr(px(18.))
            .pt(px(5.))
            .pb(px(15.));
        let mut ix = 0;
        let section = |name: &str| {
            label(name.to_string())
                .text_size(px(13. * z))
                .text_color(rgb(c.muted))
                .font_weight(FontWeight::SEMIBOLD)
                .flex_shrink_0()
                .mx(px(8.))
                .mt(px(17.))
                .mb(px(7.))
        };
        let mut local: Vec<_> = self
            .session
            .chats
            .iter()
            .filter(|(_, v)| v.temporary.is_some())
            .collect();
        local.sort_by_key(|(_, chat)| std::cmp::Reverse(chat.info.updated));
        if !local.is_empty() {
            scroll = scroll.child(section("Temporary"));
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
                    one_line(&prompt.text, 66)
                } else {
                    chat.info.title.clone()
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
                    .when(active, |s| s.bg(rgb(c.selected)))
                    .when(!active, |s| s.hover(move |s| s.bg(rgb(c.hover))))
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
                        s.child(div().size(px(7.)).rounded_full().bg(rgb(c.good)))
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
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .child(icon("pencil", 15., c.muted))
                    .child("Drafts")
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
            for key in &self.prefs().pinned {
                if let Some(t) = self.session.threads.iter().find(|t| &t.id == key) {
                    if ix == 0 {
                        scroll = scroll.child(section("Pinned"))
                    }
                    scroll = scroll.child(self.thread_row(t, false, ix, cx));
                    ix += 1;
                    shown.insert(t.id.clone());
                }
            }
            let mut groups: Vec<(String, String, Vec<&Thread>)> = self
                .session
                .catalog
                .sections
                .iter()
                .map(|s| (format!("section/{}", s.id), s.name.clone(), vec![]))
                .collect();
            for t in &self.session.threads {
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
                    groups.push((key, t.section.clone(), vec![t]))
                }
            }
            let dirs = self.project_paths();
            let limit = if self.wide_projects { dirs.len() } else { 6 };
            if self.prefs().show_projects {
                for dir in dirs.iter().take(limit) {
                    let threads = self
                        .session
                        .threads
                        .iter()
                        .filter(|t| {
                            t.section.is_empty()
                                && self.session.projects.root(t).eq_ignore_ascii_case(dir)
                                && !shown.contains(&t.id)
                        })
                        .collect::<Vec<_>>();
                    groups.push((dir.clone(), self.session.projects.label(dir), threads))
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
                let progress = self.motion.progress(&dir, !collapsed);
                let k = dir.clone();
                let path = dir.clone();
                let context = dir.clone();
                for t in &items {
                    shown.insert(t.id.clone());
                }
                let mut folder = tile(("folder", i), cx, move |t, _, _| {
                    t.motion.disclosure(&k, !t.prefs().collapsed.contains(&k));
                    if !t.session.prefs.collapsed.remove(&k) {
                        t.session.prefs.collapsed.insert(k.clone());
                    }
                    t.session.save()
                })
                .group(group.clone())
                .mt(px(if i == 0 { 0. } else { 6. }))
                .h(px(31. * z))
                .flex_shrink_0()
                .w_full()
                .rounded(px(9.))
                .px(px(8.))
                .gap(px(9.))
                .hover(move |s| s.bg(rgb(c.hover)))
                .child(icon(
                    if is_section { "layers" } else { "folder" },
                    15.,
                    if items.is_empty() { c.dim } else { c.subtle },
                ))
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
                        .opacity(0.)
                        .group_hover(group.clone(), |s| s.opacity(1.))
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
                            .opacity(0.)
                            .group_hover(group.clone(), |s| s.opacity(1.))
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
                            .opacity(0.)
                            .group_hover(group, |s| s.opacity(1.))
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
                        content = content.child(self.thread_row(t, true, ix, cx));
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
                                "Show less"
                            } else {
                                "Show more"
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
                        "Show fewer"
                    } else {
                        "Show more"
                    }),
                )
            }
            scroll = scroll.child(section("Recents"));
            let mut recent = self
                .session
                .threads
                .iter()
                .filter(|t| !shown.contains(&t.id))
                .collect::<Vec<_>>();
            self.prefs()
                .order
                .sort_chats(&mut recent, self.prefs().newest_first);
            for thread in recent {
                scroll = scroll.child(self.thread_row(thread, false, ix, cx));
                ix += 1
            }
        }
        if self.session.listing || !self.session.ready || self.session.threads.is_empty() {
            let status = if self.session.offline {
                "Server unavailable"
            } else if self.session.listing || !self.session.ready {
                "Loading chats…"
            } else {
                "No chats yet"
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
                    .child("Show more"),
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
                            let color = if self.prefs().light {
                                c.bottom
                            } else {
                                0x191d27
                            };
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
                                        linear_color_stop(rgb(color), 1.),
                                    )),
                            )
                        },
                    )
                    .child(scroll::rail(
                        "sidebar-scrollbar",
                        &self.side_scroll,
                        true,
                        self.prefs().light,
                        None,
                    )),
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
                        .hover(move |s| s.bg(rgb(c.hover)))
                        .child(
                            row()
                                .size(px(19.))
                                .flex_shrink_0()
                                .rounded_full()
                                .justify_center()
                                .bg(rgb(0xa43e35))
                                .text_size(px(8.))
                                .text_color(rgb(0xffffff))
                                .child(initials),
                        )
                        .child(label(name).text_color(rgb(c.muted))),
                    )
                    .child(self.usage_indicator(c, cx)),
            );
        side
    }
}
