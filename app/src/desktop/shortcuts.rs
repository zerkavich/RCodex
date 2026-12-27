use super::*;
use crate::keymap::{self, ACTIONS, GROUPS};
#[derive(Default)]
enum Mode {
    #[default]
    Normal,
    Listen,
    Edit(usize),
    Reset,
}
pub(super) struct Editor {
    pub input: Entity<InputState>,
    mode: Mode,
    filter: usize,
    query: String,
    candidate: String,
    error: Option<String>,
}
impl Editor {
    pub fn new(window: &mut Win, cx: &mut Cx) -> Self {
        Self {
            input: cx.new(|c| InputState::new(window, c).placeholder(tr("Search shortcuts"))),
            mode: Mode::Normal,
            filter: 0,
            query: String::new(),
            candidate: String::new(),
            error: None,
        }
    }
    #[cfg(debug_assertions)]
    pub(super) fn failed(&self) -> bool {
        self.error.is_some()
    }
    pub fn clear(&mut self) {
        self.mode = Mode::Normal;
        self.candidate.clear();
        self.error = None
    }
    pub fn filter(&mut self, value: String) {
        self.query = value;
        self.clear()
    }
}
fn normalized(word: &str) -> String {
    word.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
}
impl Desktop {
    pub(super) fn open_keys(&mut self, w: &mut Win, cx: &mut Cx) {
        self.show_modal(Modal::Settings, w, cx);
        self.select_page(settings::Page::Keys, cx);
        self.key_editor.input.update(cx, |s, c| {
            s.focus(w, c);
            s.select_all(w, c)
        })
    }
    pub(super) fn hint(&self, text: &str) -> String {
        keymap::hint(text, &self.prefs().shortcuts)
    }
    pub(super) fn edit_key(&mut self, index: usize, w: &mut Win, cx: &mut Cx) {
        if !ACTIONS.get(index).is_some_and(|a| a.editable) {
            return;
        }
        self.key_editor.clear();
        self.key_editor.mode = Mode::Edit(index);
        w.focus(&self.focus, cx);
        cx.notify()
    }
    fn apply_key(&mut self, index: usize, value: String) {
        let Some(entry) = ACTIONS.get(index) else {
            return;
        };
        if let Err(reason) = keymap::validate(&self.prefs().shortcuts, entry.key, &value) {
            self.key_editor.error = Some(reason);
            return;
        }
        if value == entry.key {
            self.session.prefs.shortcuts.remove(entry.key);
        } else {
            self.session.prefs.shortcuts.insert(entry.key.into(), value);
        }
        self.key_editor.clear();
        self.session.save()
    }
    fn save_key(&mut self) {
        if let Mode::Edit(i) = self.key_editor.mode
            && !self.key_editor.candidate.is_empty()
            && self.key_editor.error.is_none()
        {
            self.apply_key(i, self.key_editor.candidate.clone())
        }
    }
    pub(super) fn capture_binding(&mut self, e: &KeyDownEvent, w: &mut Win, cx: &mut Cx) -> bool {
        if self.modal != Some(Modal::Settings) || self.settings_page != settings::Page::Keys {
            return false;
        }
        let key = &e.keystroke;
        if key.key == "escape" && !matches!(self.key_editor.mode, Mode::Normal) {
            self.key_editor.clear();
            return true;
        }
        match self.key_editor.mode {
            Mode::Normal => false,
            Mode::Reset => true,
            Mode::Listen => {
                if key.modifiers.platform {
                    return true;
                }
                let pressed = keymap::display(&keymap::canonical(key));
                self.key_editor.filter(pressed.clone());
                self.key_editor.filter = 0;
                self.key_editor
                    .input
                    .update(cx, |s, c| s.set_value(pressed, w, c));
                self.settings_scroll.set_offset(point(px(0.), px(0.)));
                true
            }
            Mode::Edit(index) => {
                if e.is_held {
                    return true;
                }
                if key.key == "enter" {
                    self.save_key();
                    return true;
                }
                let value = keymap::canonical(key);
                self.key_editor.error = if key.modifiers.platform {
                    Some("Choose a shortcut without the Windows key.".into())
                } else {
                    keymap::validate(&self.prefs().shortcuts, ACTIONS[index].key, &value).err()
                };
                self.key_editor.candidate = value;
                true
            }
        }
    }
    pub(super) fn shortcut_toolbar(&self, compact: bool, c: Colors, cx: &mut Cx) -> Div {
        let editor = &self.key_editor;
        let mut toolbar = col()
            .w_full()
            .flex_shrink_0()
            .gap(px(9.))
            .pt(px(8.))
            .pb(px(9.));
        if let Mode::Edit(i) = editor.mode {
            let msg = editor
                .error
                .clone()
                .unwrap_or_else(|| "Press a shortcut, then Enter to save.".into());
            let hint = if editor.candidate.is_empty() {
                "Press keys…".to_owned()
            } else {
                keymap::display(&editor.candidate)
            };
            return toolbar.child(
                col()
                    .px(px(14.))
                    .py(px(12.))
                    .gap(px(7.))
                    .rounded(px(12.))
                    .bg(rgb(c.raised))
                    .child(label(ACTIONS[i].name).font_weight(FontWeight::SEMIBOLD))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(rgb(if editor.error.is_some() {
                                c.bad
                            } else {
                                c.muted
                            }))
                            .child(msg),
                    )
                    .child(
                        row()
                            .gap(px(6.))
                            .w_full()
                            .child(
                                label(hint)
                                    .rounded(px(6.))
                                    .px(px(9.))
                                    .py(px(4.))
                                    .bg(rgb(c.bg))
                                    .text_size(px(13.)),
                            )
                            .child(space())
                            .child(pill("key-cancel", tr("Cancel"), false, c, cx, |t, _, _| {
                                t.key_editor.clear()
                            }))
                            .child(
                                pill("key-apply", tr("Save"), true, c, cx, |t, _, _| t.save_key())
                                    .opacity(
                                        if editor.candidate.is_empty() || editor.error.is_some() {
                                            0.4
                                        } else {
                                            1.
                                        },
                                    ),
                            ),
                    ),
            );
        }
        if matches!(editor.mode, Mode::Reset) {
            return toolbar.child(col().px(px(14.)).py(px(12.)).gap(px(7.)).rounded(px(12.)).bg(rgb(c.raised))
                .child(label(tr("Reset all keyboard shortcuts?")).font_weight(FontWeight::SEMIBOLD))
                .child(div().text_size(px(13.)).text_color(rgb(c.muted)).child(tr("This restores the defaults for every shortcut, including hidden shortcuts.")))
                .child(row().gap(px(7.)).child(space())
                    .child(pill("key-keep",tr("Cancel"),false,c,cx,|t,_,_|t.key_editor.clear()))
                    .child(pill("key-reset",tr("Reset all"),true,c,cx,|t,_,_|{
                        t.session.prefs.shortcuts.clear();t.session.save();t.key_editor.clear()
                    }))));
        }
        let listening = matches!(editor.mode, Mode::Listen);
        let mut search = row().w_full().gap(px(7.)).child(
            row()
                .flex_1()
                .min_w_0()
                .px(px(10.))
                .h(px(35.))
                .gap(px(8.))
                .bg(rgb(c.raised))
                .rounded(px(10.))
                .border_1()
                .border_color(rgb(if listening { c.muted } else { c.border }))
                .child(icon("search", 15., c.muted))
                .when(!listening, |s| {
                    s.child(
                        div().min_w_0().flex_1().child(
                            Input::new(&editor.input)
                                .bordered(false)
                                .appearance(false)
                                .aria_label(tr("Search keyboard shortcuts"))
                                .text_size(px(13.5)),
                        ),
                    )
                })
                .when(listening, |s| {
                    s.child(
                        label(tr("Press shortcut to search"))
                            .text_color(rgb(c.muted))
                            .flex_1()
                            .text_size(px(13.5)),
                    )
                })
                .when(!editor.query.is_empty() && !listening, |s| {
                    s.child(button(
                        "keys-clear",
                        "x",
                        "Clear search",
                        c,
                        cx,
                        |t, w, cx| {
                            t.key_editor.filter(String::new());
                            t.key_editor.input.update(cx, |s, c| {
                                s.set_value("", w, c);
                                s.focus(w, c)
                            })
                        },
                    ))
                })
                .child(
                    button(
                        "key-listen",
                        "keyboard",
                        tr("Search by keystrokes"),
                        c,
                        cx,
                        move |t, w, cx| {
                            t.key_editor.mode = if listening {
                                Mode::Normal
                            } else {
                                Mode::Listen
                            };
                            w.focus(&t.focus, cx)
                        },
                    )
                    .when(listening, |s| s.bg(rgb(c.selected))),
                ),
        );
        if !self.prefs().shortcuts.is_empty() {
            search = search.child(pill(
                "keys-reset-all",
                if compact {
                    tr("Reset all")
                } else {
                    tr("Reset all to defaults")
                },
                false,
                c,
                cx,
                |t, w, cx| {
                    t.key_editor.mode = Mode::Reset;
                    w.focus(&t.focus, cx)
                },
            ))
        }
        toolbar = toolbar.child(search);
        let mut filters = row()
            .id("shortcut-filters")
            .w_full()
            .h(px(34.))
            .gap(px(3.))
            .overflow_x_scroll();
        for (i, &name) in GROUPS.iter().enumerate() {
            filters = filters.child(
                tile(("shortcut-filter", i), cx, move |t, _, _| {
                    t.key_editor.filter = i;
                    t.settings_scroll.set_offset(point(px(0.), px(0.)));
                })
                .h(px(28.))
                .px(px(if compact { 7. } else { 11. }))
                .flex_shrink_0()
                .rounded_full()
                .text_size(px(if compact { 12. } else { 13. }))
                .when(i == editor.filter, |s| s.bg(rgb(c.selected)))
                .when(i != editor.filter, |s| {
                    s.text_color(rgb(c.subtle))
                        .hover(move |s| s.bg(rgb(c.raised)))
                })
                .child(name),
            )
        }
        toolbar.child(filters)
    }
    pub(super) fn shortcut_list(&self, c: Colors, cx: &mut Cx) -> Div {
        let mut list = col().w_full().flex_shrink_0();
        let mut heading = "";
        let prefs = self.prefs();
        let query = normalized(&self.key_editor.query);
        for (i, act) in ACTIONS.iter().enumerate() {
            if self.key_editor.filter > 0 && GROUPS[self.key_editor.filter] != act.group {
                continue;
            }
            let keys = keymap::keys(
                act,
                &prefs.shortcuts,
                prefs.enter_submits(&self.chat().draft.text),
                prefs.queue_default,
            );
            if !query.is_empty()
                && ![act.name, act.group, &keys]
                    .iter()
                    .any(|v| normalized(v).contains(&query))
            {
                continue;
            }
            if act.group != heading {
                heading = act.group;
                list = list.child(
                    label(heading)
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(c.muted))
                        .mt(px(14.))
                        .mb(px(5.))
                        .flex_shrink_0(),
                )
            }
            let custom = prefs.shortcuts.contains_key(act.key);
            let mut line = row()
                .w_full()
                .min_h(px(43.))
                .py(px(6.))
                .gap(px(8.))
                .flex_shrink_0()
                .border_b_1()
                .border_color(rgb(c.border))
                .child(div().min_w_0().flex_1().text_size(px(13.6)).child(act.name));
            if custom {
                line = line.child(
                    tile(("key-restore", i), cx, move |t, _, _| {
                        t.apply_key(i, ACTIONS[i].key.into())
                    })
                    .size(px(25.))
                    .justify_center()
                    .rounded_md()
                    .hover(move |s| s.bg(rgb(c.raised)))
                    .child(icon("rotate-ccw", 14., c.muted))
                    .tooltip_show_delay(Duration::from_millis(200))
                    .tooltip(move |w, cx| {
                        fast_tooltip(tr("Restore default"), None, c, c.bg == 0xffffff, w, cx)
                    }),
                )
            }
            let badge = div()
                .rounded(px(6.))
                .bg(rgb(c.raised))
                .px(px(8.))
                .py(px(3.))
                .border_1()
                .border_color(rgb(if custom { c.muted } else { c.badge }))
                .text_size(px(12.5))
                .text_color(rgb(if custom { c.fg } else { c.subtle }))
                .child(keys);
            if act.editable {
                let group = SharedString::from(format!("key-edit-{i}"));
                line = line.child(
                    tile(("edit-binding", i), cx, move |t, w, cx| {
                        t.edit_key(i, w, cx)
                    })
                    .group(group.clone())
                    .gap(px(7.))
                    .child(
                        div()
                            .opacity(0.)
                            .group_hover(group, |s| s.opacity(1.))
                            .child(icon("pencil", 13., c.muted)),
                    )
                    .child(badge)
                    .tooltip_show_delay(Duration::from_millis(200))
                    .tooltip(move |w, cx| {
                        fast_tooltip(tr("Edit shortcut"), None, c, c.bg == 0xffffff, w, cx)
                    }),
                )
            } else {
                line = line.child(badge)
            }
            list = list.child(line)
        }
        if heading.is_empty() {
            list = list.child(
                label(tr("No matching shortcuts"))
                    .w_full()
                    .text_center()
                    .py(px(42.))
                    .text_color(rgb(c.muted)),
            )
        }
        list
    }
}
