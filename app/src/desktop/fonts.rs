use super::settings::record;
use super::*;
use crate::model::Fonts;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Face {
    Interface,
    Content,
    Code,
}
impl Face {
    fn title(self) -> &'static str {
        match self {
            Self::Interface => "UI font",
            Self::Content => "Content font",
            Self::Code => "Code font",
        }
    }
    fn hint(self) -> &'static str {
        match self {
            Self::Interface => "Menus, controls, and the sidebar.",
            Self::Content => "Messages in your chats.",
            Self::Code => "Monospaced text in chats, files, and diffs.",
        }
    }
    fn value(self, f: &Fonts) -> &str {
        match self {
            Self::Interface => &f.interface,
            Self::Content => &f.content,
            Self::Code => &f.code,
        }
    }
    fn preview(self, f: &Fonts) -> SharedString {
        match self {
            Self::Interface => f.ui(),
            Self::Content => f.body(),
            Self::Code => f.mono(),
        }
    }
    fn set(self, f: &mut Fonts, value: String) {
        match self {
            Self::Interface => f.interface = value,
            Self::Content => f.content = value,
            Self::Code => f.code = value,
        }
    }
}
fn names(cx: &App) -> &'static [String] {
    static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let mut names = cx.text_system().all_font_names();
        names.retain(|s| {
            !s.is_empty()
                && !s.starts_with(['@', '.'])
                && !s.chars().any(char::is_control)
                && s.len() <= 192
                && ![
                    "outlook",
                    "bookshelf symbol",
                    "reference specialty",
                    "mt extra",
                    "webdings",
                    "dings",
                    "symbol",
                    "emoji",
                    "icons",
                    "assets",
                    "marlett",
                    "music",
                    "historic",
                ]
                .iter()
                .any(|pattern| s.to_lowercase().contains(pattern))
        });
        names.sort_by_cached_key(|s| s.to_lowercase());
        names.dedup();
        names
    })
}
fn monospaced(cx: &App) -> &'static [String] {
    static FIXED: OnceLock<Vec<String>> = OnceLock::new();
    FIXED.get_or_init(|| {
        names(cx)
            .iter()
            .filter(|s| {
                let id = cx.text_system().resolve_font(&font((*s).clone()));
                let width = |c| {
                    cx.text_system()
                        .advance(id, px(32.), c)
                        .ok()
                        .map(|a| f32::from(a.width))
                };
                let Some(w) = width('W') else { return false };
                w > 0.
                    && ['i', '0', 'a', '.', ' ']
                        .iter()
                        .all(|&c| width(c).is_some_and(|v| (v - w).abs() < 0.01))
            })
            .cloned()
            .collect()
    })
}
pub(super) struct Picker {
    pub input: Entity<InputState>,
    pub face: Option<Face>,
    pub selected: usize,
    pub offset: ScrollHandle,
    pub results: Vec<String>,
}
impl Picker {
    pub(super) fn new(w: &mut Win, cx: &mut Cx) -> Self {
        Self {
            input: cx.new(|c| InputState::new(w, c).placeholder("Search installed fonts")),
            face: None,
            selected: 0,
            offset: ScrollHandle::new(),
            results: vec![],
        }
    }
    pub fn filter(&mut self, text: &str, cx: &App) {
        let Some(face) = self.face else { return };
        let family = if face == Face::Code {
            monospaced(cx)
        } else {
            names(cx)
        };
        let q = text.trim().to_lowercase();
        self.selected = 0;
        self.offset.set_offset(point(px(0.), px(0.)));
        self.results.clear();
        if q.is_empty() || "default".contains(&q) {
            self.results.push(String::new())
        }
        self.results.extend(
            family
                .iter()
                .filter(|n| n.to_lowercase().contains(&q))
                .cloned(),
        )
    }
}
impl Desktop {
    pub(super) fn font_settings(&self, compact: bool, c: Colors, cx: &mut Cx) -> Div {
        let f = &self.prefs().fonts;
        let mut body = col().w_full().flex_shrink_0();
        for (i, face) in [Face::Interface, Face::Content, Face::Code]
            .into_iter()
            .enumerate()
        {
            let name = face.value(f);
            body = body.child(
                record(face.title(), face.hint(), c).child(
                    tile(("typeface", i), cx, move |t, w, cx| {
                        t.pick_font(face, w, cx)
                    })
                    .max_w(px(if compact { 140. } else { 290. }))
                    .h(px(32.))
                    .rounded_full()
                    .px(px(12.))
                    .bg(rgb(c.badge))
                    .gap(px(6.))
                    .hover(move |s| s.bg(rgb(c.selected)))
                    .child(
                        label(if name.is_empty() { "Default" } else { name }.to_string())
                            .font_family(face.preview(f))
                            .text_size(px(13.)),
                    )
                    .child(icon("chevron-down", 12., c.muted)),
                ),
            )
        }
        body.child(
            record(
                "Code font size",
                "Adjust the base size used for code across chats and diffs.",
                c,
            )
            .child(button(
                "smaller-code",
                "minus",
                "Smaller code",
                c,
                cx,
                |t, w, cx| t.resize_code(-1, w, cx),
            ))
            .child(
                tile("default-code", cx, |t, w, cx| t.resize_code(0, w, cx))
                    .child(label(format!("{} px", f.size)).text_size(px(13.))),
            )
            .child(button(
                "larger-code",
                "plus",
                "Larger code",
                c,
                cx,
                |t, w, cx| t.resize_code(1, w, cx),
            )),
        )
    }
    fn refresh_type(&mut self, w: &mut Win, cx: &mut Cx) {
        self.apply_theme(w, cx);
        self.session.save();
        self.width_anchor = None;
        if self.chat().auto_scroll {
            self.chat_scroll.scroll_to_bottom()
        }
        cx.refresh_windows()
    }
    pub(super) fn resize_code(&mut self, by: i8, w: &mut Win, cx: &mut Cx) {
        let size = &mut self.session.prefs.fonts.size;
        *size = if by == 0 {
            13
        } else {
            size.saturating_add_signed(by).clamp(10, 18)
        };
        self.refresh_type(w, cx)
    }
    pub(super) fn pick_font(&mut self, face: Face, w: &mut Win, cx: &mut Cx) {
        self.fonts.face = Some(face);
        self.fonts.offset = ScrollHandle::new();
        self.fonts.filter("", cx);
        self.fonts.selected = self
            .fonts
            .results
            .iter()
            .position(|v| v == face.value(&self.prefs().fonts))
            .unwrap_or(0);
        self.fonts.offset.scroll_to_item(self.fonts.selected);
        self.fonts.input.update(cx, |q, c| {
            q.set_value("", w, c);
            q.focus(w, c)
        });
        cx.notify()
    }
    fn close_fonts(&mut self, w: &mut Win, cx: &mut Cx) {
        self.fonts.face = None;
        w.focus(&self.focus, cx);
        cx.notify()
    }
    fn apply_font(&mut self, index: usize, w: &mut Win, cx: &mut Cx) {
        if let Some(face) = self.fonts.face
            && let Some(value) = self.fonts.results.get(index)
        {
            face.set(&mut self.session.prefs.fonts, value.clone());
            self.close_fonts(w, cx);
            self.refresh_type(w, cx)
        }
    }
    pub(super) fn font_key(&mut self, key: &str, w: &mut Win, cx: &mut Cx) -> bool {
        if self.modal != Some(Modal::Settings) || self.fonts.face.is_none() {
            return false;
        }
        match key {
            "escape" => self.close_fonts(w, cx),
            "up" | "down" => {
                let last = self.fonts.results.len().saturating_sub(1);
                self.fonts.selected = if key == "up" {
                    self.fonts.selected.saturating_sub(1)
                } else {
                    (self.fonts.selected + 1).min(last)
                };
                self.fonts.offset.scroll_to_item(self.fonts.selected);
                cx.notify()
            }
            "enter" => self.apply_font(self.fonts.selected, w, cx),
            _ => return false,
        }
        true
    }
    pub(super) fn font_view(&self, face: Face, compact: bool, c: Colors, cx: &mut Cx) -> Div {
        let picker = &self.fonts;
        let current = face.value(&self.prefs().fonts);
        let mut entries = col()
            .id("font-options")
            .w_full()
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(&picker.offset)
            .pb(px(20.));
        if picker.results.is_empty() {
            entries = entries.child(
                label("No matching fonts")
                    .text_color(rgb(c.muted))
                    .mt(px(16.)),
            )
        }
        for (i, name) in picker.results.iter().enumerate() {
            let shown = if name.is_empty() {
                match face {
                    Face::Code => "Default · Consolas",
                    Face::Content => "Default · UI font",
                    Face::Interface => "Default · Segoe UI Variable Text",
                }
                .to_string()
            } else {
                name.clone()
            };
            let family = if name.is_empty() {
                face.preview(&Fonts::default())
            } else {
                name.clone().into()
            };
            let picked = name == current;
            let sample = if face == Face::Code {
                "fn main() { 0x1F }"
            } else if compact {
                "Aa 123"
            } else {
                "The quick brown fox 123"
            };
            entries = entries.child(
                tile(("font-item", i), cx, move |t, w, cx| t.apply_font(i, w, cx))
                    .flex_shrink_0()
                    .w_full()
                    .h(px(40.))
                    .px(px(10.))
                    .gap(px(12.))
                    .rounded(px(9.))
                    .when(i == picker.selected, |s| s.bg(rgb(c.selected)))
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .child(label(shown).flex_1().text_size(px(13.5)))
                    .child(
                        label(sample)
                            .font_family(family)
                            .max_w(relative(0.48))
                            .text_size(px(15.))
                            .text_color(rgb(c.subtle)),
                    )
                    .child(
                        div()
                            .size(px(16.))
                            .when(picked, |s| s.child(icon("check", 15., c.fg))),
                    ),
            )
        }
        col()
            .w_full()
            .flex_1()
            .gap(px(12.))
            .px(px(if compact { 15. } else { 24. }))
            .child(
                row()
                    .gap(px(8.))
                    .flex_shrink_0()
                    .child(button(
                        "font-back",
                        "arrow-left",
                        "Back to Appearance  Esc",
                        c,
                        cx,
                        Self::close_fonts,
                    ))
                    .child(label(face.title()).font_weight(FontWeight::MEDIUM)),
            )
            .child(
                row()
                    .w_full()
                    .flex_shrink_0()
                    .rounded(px(10.))
                    .px(px(10.))
                    .py(px(3.))
                    .gap(px(6.))
                    .bg(rgb(c.bg))
                    .border_1()
                    .border_color(rgb(c.border))
                    .child(icon("search", 15., c.muted))
                    .child(
                        div().min_w_0().flex_1().child(
                            Input::new(&picker.input)
                                .appearance(false)
                                .bordered(false)
                                .aria_label("Search installed fonts"),
                        ),
                    ),
            )
            .child(
                col()
                    .relative()
                    .flex_1()
                    .child(entries)
                    .child(typography::scrollbar(&picker.offset, self.prefs().light)),
            )
    }
    pub(super) fn code_width(&self, cx: &App) -> f32 {
        let f = &self.prefs().fonts;
        if f.code.is_empty() && f.size == 13 {
            return 7.;
        }
        let id = cx.text_system().resolve_font(&font(f.mono()));
        cx.text_system()
            .advance(id, px(12.5 * f.scale()), 'M')
            .map(|s| f32::from(s.width))
            .unwrap_or(7. * f.scale())
            .max(4.)
    }
}
