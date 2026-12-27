//! Conversation file changes keep their own immutable source, independent of
//! the working tree and the most recent turn.
use super::*;
use crate::model::edits::{Edit, Kind, Set};
use std::{cell::RefCell, collections::VecDeque, ops::Range};

#[derive(Default)]
pub(super) struct DiffScroll {
    views: RefCell<VecDeque<(String, ScrollHandle)>>,
}

impl DiffScroll {
    fn get(&self, key: &str) -> ScrollHandle {
        let mut entries = self.views.borrow_mut();
        if let Some(pos) = entries.iter().position(|(k, _)| k == key) {
            let entry = entries.remove(pos).unwrap();
            let handle = entry.1.clone();
            entries.push_front(entry);
            return handle;
        }
        let handle = ScrollHandle::new();
        entries.push_front((key.to_owned(), handle.clone()));
        entries.truncate(128);
        handle
    }
}

fn strip_diff_sigil(kind: workspace::review::Kind, text: &str) -> &str {
    use workspace::review::Kind as LineKind;
    match kind {
        LineKind::Removed => text.strip_prefix('-').unwrap_or(text),
        LineKind::Added => text.strip_prefix('+').unwrap_or(text),
        LineKind::Context => text.strip_prefix(' ').unwrap_or(text),
        _ => text,
    }
}

fn is_keyword(word: &str, ext: &str) -> bool {
    match ext {
        "py" => matches!(
            word,
            "def"
                | "class"
                | "if"
                | "elif"
                | "else"
                | "for"
                | "while"
                | "return"
                | "import"
                | "from"
                | "as"
                | "with"
                | "try"
                | "except"
                | "finally"
                | "raise"
                | "pass"
                | "break"
                | "continue"
                | "and"
                | "or"
                | "not"
                | "in"
                | "is"
                | "lambda"
                | "yield"
                | "async"
                | "await"
                | "True"
                | "False"
                | "None"
        ),
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" => matches!(
            word,
            "function"
                | "const"
                | "let"
                | "var"
                | "return"
                | "if"
                | "else"
                | "for"
                | "while"
                | "switch"
                | "case"
                | "default"
                | "break"
                | "continue"
                | "import"
                | "export"
                | "from"
                | "class"
                | "extends"
                | "new"
                | "this"
                | "super"
                | "async"
                | "await"
                | "try"
                | "catch"
                | "finally"
                | "throw"
                | "type"
                | "interface"
                | "enum"
                | "typeof"
                | "true"
                | "false"
                | "null"
                | "undefined"
        ),
        _ => matches!(
            word,
            "fn" | "let"
                | "mut"
                | "pub"
                | "use"
                | "mod"
                | "impl"
                | "struct"
                | "enum"
                | "trait"
                | "type"
                | "const"
                | "static"
                | "where"
                | "if"
                | "else"
                | "match"
                | "for"
                | "while"
                | "loop"
                | "in"
                | "return"
                | "break"
                | "continue"
                | "async"
                | "await"
                | "move"
                | "ref"
                | "as"
                | "unsafe"
                | "extern"
                | "crate"
                | "super"
                | "self"
                | "dyn"
                | "true"
                | "false"
                | "func"
                | "package"
                | "defer"
                | "go"
                | "chan"
                | "select"
                | "void"
                | "int"
                | "bool"
                | "char"
                | "class"
                | "namespace"
                | "template"
                | "typename"
                | "virtual"
                | "override"
                | "nullptr"
                | "function"
                | "param"
        ),
    }
}

fn syntax_runs(text: &str, ext: &str, light: bool) -> Vec<(Range<usize>, u32)> {
    let kw = if light { 0xcf222e } else { 0xff7b72 };
    let str_c = if light { 0x116329 } else { 0x7ee787 };
    let num_c = if light { 0x0550ae } else { 0x79c0ff };
    let fn_c = if light { 0x8250df } else { 0xd2a8ff };
    let type_c = if light { 0x0550ae } else { 0x79c0ff };
    let const_c = if light { 0x953800 } else { 0xffa657 };
    let comment_c = if light { 0x6e7781 } else { 0x8b949e };

    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;
    let mut prev_word = "";
    let mut in_attr = false;
    let hash_comment = matches!(ext, "py" | "sh" | "bash" | "ps1" | "toml" | "yaml" | "yml");

    while i < len {
        let b = bytes[i];
        // Line comments
        if (b == b'/' && i + 1 < len && bytes[i + 1] == b'/')
            || (hash_comment && b == b'#')
        {
            out.push((i..len, comment_c));
            break;
        }
        // Rust attribute `#[...]` prefix `#`
        if b == b'#' && i + 1 < len && bytes[i + 1] == b'[' {
            out.push((i..i + 1, type_c));
            in_attr = true;
            i += 1;
            continue;
        }
        if b == b']' {
            in_attr = false;
        }
        // Double-quoted or backtick strings
        if b == b'"' || b == b'`' {
            let start = i;
            let quote = b;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push((start..i, str_c));
            continue;
        }
        // Single-quoted string (skip Rust lifetimes like `'a` or `'static`)
        if b == b'\'' {
            let start = i;
            let mut j = i + 1;
            let mut closed = false;
            while j < len {
                if bytes[j] == b'\\' && j + 1 < len {
                    j += 2;
                    continue;
                }
                if bytes[j] == b'\'' {
                    j += 1;
                    closed = true;
                    break;
                }
                if j - start > 64 && ext == "rs" {
                    break;
                }
                j += 1;
            }
            if closed {
                out.push((start..j, str_c));
                i = j;
                continue;
            }
            i += 1;
            continue;
        }
        // Numeric literals
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
            {
                i += 1;
            }
            out.push((start..i, num_c));
            continue;
        }
        // Identifiers / keywords / macros / types / functions
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &text[start..i];
            let is_macro = i < len && bytes[i] == b'!';
            let end = if is_macro { i + 1 } else { i };
            let next_non_ws = bytes[end..].iter().copied().find(|c| !c.is_ascii_whitespace());
            let color = if is_macro {
                i = end;
                Some(fn_c)
            } else if is_keyword(word, ext) {
                Some(kw)
            } else if matches!(prev_word, "mod" | "fn" | "def" | "function") || next_non_ws == Some(b'(') {
                Some(fn_c)
            } else if in_attr {
                Some(type_c)
            } else if word.len() > 1
                && word
                    .bytes()
                    .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == b'_')
                && word.bytes().any(|ch| ch.is_ascii_uppercase())
            {
                Some(const_c)
            } else if word.as_bytes()[0].is_ascii_uppercase()
                || (next_non_ws == Some(b':') && end + 1 < len && bytes[end + 1] == b':')
            {
                Some(type_c)
            } else if !light {
                Some(const_c)
            } else {
                None
            };
            prev_word = word;
            if let Some(c) = color {
                out.push((start..i, c));
            }
            continue;
        }
        // Advance to next UTF-8 char boundary safely
        i += text[i..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

fn merge_highlights(
    len: usize,
    syntax: &[(Range<usize>, u32)],
    bg_span: Option<Range<usize>>,
    bg_color: Rgba,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let mut cuts = vec![0usize, len];
    for (r, _) in syntax {
        if r.start < len {
            cuts.push(r.start);
        }
        if r.end <= len {
            cuts.push(r.end);
        }
    }
    if let Some(bg) = &bg_span {
        cuts.push(bg.start.min(len));
        cuts.push(bg.end.min(len));
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = Vec::new();
    for pair in cuts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a >= b {
            continue;
        }
        let fg = syntax
            .iter()
            .find(|(r, _)| r.start <= a && b <= r.end)
            .map(|(_, c)| rgb(*c).into());
        let bg = bg_span
            .as_ref()
            .filter(|r| r.start <= a && b <= r.end)
            .map(|_| bg_color.into());
        if fg.is_some() || bg.is_some() {
            out.push((
                a..b,
                HighlightStyle {
                    color: fg,
                    background_color: bg,
                    ..Default::default()
                },
            ));
        }
    }
    out
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn diff_span(old: &str, new: &str) -> (Range<usize>, Range<usize>) {
    let mut prefix = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();
    let mid_word_prefix = old[..prefix].chars().next_back().is_some_and(is_word_char)
        && (old[prefix..].chars().next().is_some_and(is_word_char)
            || new[prefix..].chars().next().is_some_and(is_word_char));
    if mid_word_prefix {
        while let Some(ch) = old[..prefix].chars().next_back() {
            if is_word_char(ch) {
                prefix -= ch.len_utf8();
            } else {
                break;
            }
        }
    }
    let old_rem = &old[prefix..];
    let new_rem = &new[prefix..];
    let mut suffix = old_rem
        .chars()
        .rev()
        .zip(new_rem.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();
    let mut old_end = old.len().saturating_sub(suffix).max(prefix);
    let mut new_end = new.len().saturating_sub(suffix).max(prefix);
    let mid_word_suffix = old[old_end..].chars().next().is_some_and(is_word_char)
        && (old[prefix..old_end]
            .chars()
            .next_back()
            .is_some_and(is_word_char)
            || new[prefix..new_end]
                .chars()
                .next_back()
                .is_some_and(is_word_char));
    if mid_word_suffix {
        while let Some(ch) = old[old_end..].chars().next() {
            if is_word_char(ch) {
                let n = ch.len_utf8();
                suffix = suffix.saturating_sub(n);
                old_end = old.len().saturating_sub(suffix).max(prefix);
                new_end = new.len().saturating_sub(suffix).max(prefix);
            } else {
                break;
            }
        }
    }
    (prefix..old_end, prefix..new_end)
}

fn single_edit_lines(dir: &str, edit: &Edit) -> Vec<workspace::review::Line> {
    let title = edit.label(dir).replace(['\n', '\r', '\t'], " ");
    let mut body = format!(
        "diff --git a/{title} b/{title}\n--- {}\n+++ {}\n",
        if edit.kind == Kind::Add {
            "/dev/null".into()
        } else {
            format!("a/{title}")
        },
        if edit.kind == Kind::Delete {
            "/dev/null".into()
        } else {
            format!("b/{title}")
        }
    );
    for row in edit.hunks().lines().take(600) {
        body.push_str(row);
        body.push('\n');
    }
    workspace::review::Patch::parse(body)
        .files
        .into_iter()
        .next()
        .map(|file| file.lines)
        .unwrap_or_default()
}

fn stats(add: usize, del: usize, c: Colors) -> Div {
    row()
        .flex_shrink_0()
        .gap(px(5.))
        .text_size(px(12.8))
        .child(label(format!("+{add}")).text_color(rgb(c.good)))
        .child(label(format!("−{del}")).text_color(rgb(c.bad)))
}
fn arrow(
    id: usize,
    index: usize,
    label: &'static str,
    name: &'static str,
    c: Colors,
    cx: &mut Cx,
    f: impl Fn(&mut Desktop, &mut Win, &mut Cx) + 'static,
) -> Tile {
    tile(("edit-action", id * 4 + index), cx, f)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .size(px(26.))
        .justify_center()
        .rounded(px(7.))
        .flex_shrink_0()
        .hover(move |s| s.bg(rgb(c.badge)))
        .child(icon(name, 15., c.subtle))
        .tooltip_show_delay(std::time::Duration::from_millis(200))
        .tooltip(move |w, cx| fast_tooltip(label, Some(340.), c, c.bg == 0xffffff, w, cx))
}
impl Desktop {
    fn toggle_inline_edit(&mut self, src: conversation::ChatSource, key: &str, motion: &str) {
        let expanded = &mut self.source_chat_mut(src).expanded;
        let was_open = expanded.remove(key);
        if !was_open {
            expanded.insert(key.to_owned());
        }
        self.motion.toggle_ui_disclosure(motion, was_open);
    }

    pub(super) fn compact_edit_message_in(
        &self,
        src: conversation::ChatSource,
        message: &Message,
        edits: &Set,
        index: usize,
        cx: &mut Cx,
    ) -> Div {
        let c = self.colors();
        let z = self.prefs().zoom;
        let id = message.id.clone();
        let id_ix = index + src.id_offset();
        let tint = activity::activity_tint(message, c);
        if edits.files.is_empty() {
            let group = SharedString::from(format!("{}-edit-row-{index}", src.prefix()));
            let row_fg = animation::lerp_rgb(tint, c.strong(), self.motion.hover_progress(&group));
            return row().w_full().child(
                tile(("message-edits", id_ix), cx, move |t, w, cx| {
                    t.inspect_edit(&id, None, w, cx)
                })
                .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                    t.motion.set_hover(group.clone(), *inside);
                    cx.notify();
                }))
                .w_full()
                .h(px(24. * z))
                .gap(px(8.))
                .text_color(row_fg)
                .child(svg().path("icons/pencil.svg").size(px(14.)).flex_shrink_0().text_color(row_fg))
                .child(label(crate::i18n::activity_title(message))),
            );
        }
        let hover_fg = c.strong();
        let mut rows = col().w_full().gap(px(6. * z));
        for (file_idx, edit) in edits.files.iter().enumerate() {
            let inline_key = format!("inline-edit/{id}/{file_idx}");
            let motion_key = src.disclosure_key(&inline_key);
            let open = self.source_chat(src).expanded.contains(&inline_key);
            let p = self.motion.ui_disclosure_progress(&motion_key, open);
            let toggle_key = inline_key.clone();
            let toggle_motion = motion_key.clone();
            let hover_key = SharedString::from(format!("{}-edit-row-{index}-{file_idx}", src.prefix()));
            let hover_cb = hover_key.clone();
            let file_hover_key = SharedString::from(format!("{hover_key}/file"));
            let file_h = self.motion.hover_progress(&file_hover_key);
            let h = self.motion.hover_progress(&hover_key) * (1. - file_h);
            let row_fg = animation::lerp_rgb(tint, hover_fg, h);
            let add_fg = animation::lerp_rgb(c.muted, c.good, h);
            let del_fg = animation::lerp_rgb(c.muted, c.bad, h);
            let action = tr(if message.running {
                "Editing"
            } else {
                edit.action()
            });
            let name = file_name(edit.file());
            let open_target = edit.file().to_owned();
            let open_tip = open_target.clone();
            let mut item = col().w_full().flex_shrink_0().child(
                tile(
                    ("message-edits", id_ix * 512 + file_idx),
                    cx,
                    move |t, _, _| t.toggle_inline_edit(src, &toggle_key, &toggle_motion),
                )
                .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                    t.motion.set_hover(hover_cb.clone(), *inside);
                    cx.notify();
                }))
                .group(hover_key.clone())
                .w_full()
                .h(px(24. * z))
                .gap(px(7.))
                .text_color(row_fg)
                .child(svg().path("icons/pencil.svg").size(px(14.)).flex_shrink_0().text_color(row_fg))
                .child(label(action).flex_shrink_0())
                .child(
                    activity::edit_file_link(tile(
                        ("compact-edit-open-file", id_ix * 512 + file_idx),
                        cx,
                        move |t, w, cx| t.open_file_in_panel(&open_target, w, cx),
                    )
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    , file_hover_key, file_h, h, c, cx)
                    .child(label(name))
                    .tooltip_show_delay(std::time::Duration::from_millis(200))
                    .tooltip(move |w, cx| fast_tooltip(open_tip.clone(), Some(340.), c, c.bg == 0xffffff, w, cx)),
                )
                .child(
                    row()
                        .flex_shrink_0()
                        .gap(px(4.))
                        .text_size(px(12.8 * z))
                        .child(label(format!("+{}", edit.added)).text_color(add_fg))
                        .child(label(format!("−{}", edit.removed)).text_color(del_fg)),
                )
                .child(
                    div()
                        .opacity(h)
                        .flex_shrink_0()
                        .child(icon(
                            if open { "chevron-down" } else { "chevron-right" },
                            12.,
                            if open { c.subtle } else { hover_fg },
                        )),
                ),
            );
            if open || p > 0.005 {
                let card = self.inline_diff_card_in(src, message, edit, file_idx, index, cx);
                item = item.child(self.disclose(card, p));
            }
            rows = rows.child(item);
        }
        rows
    }

    fn inline_diff_card_in(
        &self,
        src: conversation::ChatSource,
        message: &Message,
        edit: &Edit,
        file_idx: usize,
        index: usize,
        cx: &mut Cx,
    ) -> Div {
        use workspace::review::Kind as LineKind;
        let c = self.colors();
        let light = self.prefs().light;
        let z = self.prefs().zoom;
        let code = z * self.prefs().fonts.scale();
        let name = file_name(edit.file());
        let ext = Path::new(edit.file())
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let open_id = message.id.clone();
        let copy_hunk = edit.hunks();
        let lines = single_edit_lines(&self.cwd(), edit);
        let stripped: Vec<&str> = lines
            .iter()
            .map(|entry| strip_diff_sigil(entry.kind, &entry.text))
            .collect();

        // Precompute inline word/char highlight ranges on sigil-stripped code lines.
        let mut spans: Vec<Option<Range<usize>>> = vec![None; lines.len()];
        let mut k = 0;
        while k < lines.len() {
            if lines[k].kind == LineKind::Removed {
                let rem_start = k;
                while k < lines.len() && lines[k].kind == LineKind::Removed {
                    k += 1;
                }
                let add_start = k;
                while k < lines.len() && lines[k].kind == LineKind::Added {
                    k += 1;
                }
                let pairs = (add_start - rem_start).min(k - add_start);
                for p in 0..pairs {
                    let old_t = stripped[rem_start + p];
                    let new_t = stripped[add_start + p];
                    let (r_span, a_span) = diff_span(old_t, new_t);
                    let full_old = r_span.start == 0 && r_span.end == old_t.len();
                    let full_new = a_span.start == 0 && a_span.end == new_t.len();
                    if !(full_old && full_new) {
                        if !r_span.is_empty() {
                            spans[rem_start + p] = Some(r_span);
                        }
                        if !a_span.is_empty() {
                            spans[add_start + p] = Some(a_span);
                        }
                    }
                }
            } else {
                k += 1;
            }
        }

        // Pixel-exact palette matched from official Codex Desktop diff card.
        let card_bg = if light { 0xfafafa } else { 0x191819 };
        let header_bg = if light { 0xf3f3f4 } else { 0x242324 };
        let hunk_bg = if light { 0xeaecef } else { 0x2f2f2f };
        let track_bg = if light { 0xf0f1f3 } else { 0x292829 };
        let rem_gut = if light { 0xfbe9e9 } else { 0x28130e };
        let add_gut = if light { 0xe8f5eb } else { 0x132017 };
        let rem_bg = rgb(if light { 0xfceeed } else { 0x3b1f1a });
        let add_bg = rgb(if light { 0xedf8f0 } else { 0x1f3124 });
        let rem_bar = rgb(if light { 0xd9383a } else { 0xfa423e });
        let add_bar = rgb(if light { 0x1a7f37 } else { 0x40c977 });
        let rem_hi = rgba(if light { 0xd9383a34 } else { 0x612621ff });
        let add_hi = rgba(if light { 0x1a7f3730 } else { 0x2c5637ff });

        let id_ix = index + src.id_offset();
        let scroll_key = format!("{}/{}/{file_idx}", self.source_thread(src), message.id);
        let scroll = self.diff_scroll.get(&scroll_key);
        let wheel_handle = scroll.clone();
        let wheel_key = SharedString::from(format!("diff-wheel/{scroll_key}"));
        let has_vbar = scroll.max_offset().y > px(0.5);
        let max_cols = stripped
            .iter()
            .map(|line| line.chars().count())
            .max()
            .unwrap_or(0);
        let min_content_w = (max_cols as f32 * self.code_width(cx) * 1.02 + 84.).max(0.);

        let mut rows_col = col()
            .w_full()
            .min_w(px(min_content_w))
            .flex_shrink_0();

        let mut shown_hunk = false;
        for (li, entry) in lines.iter().enumerate() {
            match entry.kind {
                LineKind::Hunk => {
                    if shown_hunk {
                        rows_col = rows_col.child(
                            div()
                                .w_full()
                                .h(px(5.))
                                .bg(rgb(hunk_bg)),
                        );
                    }
                    shown_hunk = true;
                }
                LineKind::Notice => {
                    rows_col = rows_col.child(
                        row()
                            .w_full()
                            .px(px(12.))
                            .text_color(rgb(c.dim))
                            .child(entry.text.clone()),
                    );
                }
                LineKind::Context | LineKind::Added | LineKind::Removed => {
                    let is_rem = entry.kind == LineKind::Removed;
                    let is_add = entry.kind == LineKind::Added;
                    let num = if is_rem {
                        entry.left
                    } else {
                        entry.right.or(entry.left)
                    };
                    let num_text = num.map(|n| n.to_string()).unwrap_or_default();
                    let num_color = if is_rem {
                        if light { c.bad } else { 0xe56b6f }
                    } else if is_add {
                        if light { c.good } else { 0x56d364 }
                    } else {
                        c.muted
                    };
                    let gut_bg = if is_rem {
                        rem_gut
                    } else if is_add {
                        add_gut
                    } else {
                        card_bg
                    };
                    let raw_code = stripped[li];
                    let display = if raw_code.is_empty() {
                        " ".to_owned()
                    } else {
                        raw_code.to_owned()
                    };
                    let syn = syntax_runs(&display, &ext, light);
                    let hi = merge_highlights(
                        display.len(),
                        &syn,
                        spans[li].clone(),
                        if is_rem { rem_hi } else { add_hi },
                    );
                    let code_el = if hi.is_empty() {
                        div().whitespace_nowrap().child(display).into_any_element()
                    } else {
                        div()
                            .whitespace_nowrap()
                            .child(StyledText::new(display).with_highlights(hi))
                            .into_any_element()
                    };
                    rows_col = rows_col.child(
                        row()
                            .w_full()
                            .min_h(px(21. * code))
                            .items_stretch()
                            .child(
                                div()
                                    .w(px(3.))
                                    .flex_shrink_0()
                                    .when(is_rem, |b| b.bg(rem_bar))
                                    .when(is_add, |b| b.bg(add_bar)),
                            )
                            .child(
                                row()
                                    .w(px(42.))
                                    .pr(px(11.))
                                    .flex_shrink_0()
                                    .justify_end()
                                    .bg(rgb(gut_bg))
                                    .text_color(rgb(num_color))
                                    .child(num_text),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .pl(px(10.))
                                    .pr(px(if has_vbar { 22. } else { 12. }))
                                    .when(is_rem, |r| r.bg(rem_bg))
                                    .when(is_add, |r| r.bg(add_bg))
                                    .text_color(rgb(c.fg))
                                    .child(code_el),
                            ),
                    );
                }
            }
        }
        if lines.is_empty() {
            rows_col = rows_col.child(
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .text_color(rgb(c.muted))
                    .child(tr("No diff preview available")),
            );
        }

        let body = col()
            .id(("inline-diff-body", id_ix * 512 + file_idx))
            .w_full()
            .max_h(px(320.))
            .track_scroll(&scroll)
            .overflow_y_scroll()
            .overflow_x_scroll()
            .on_scroll(cx.listener(move |t, e: &ScrollEvent, _, cx| {
                let can_y = wheel_handle.max_offset().y > px(0.5);
                let can_x = wheel_handle.max_offset().x > px(0.5);
                if can_y || can_x {
                    cx.stop_propagation();
                    if let ScrollDelta::Lines(delta) = e.delta
                        && delta.y.abs() > 0.001
                        && can_y
                    {
                        let jumped = f32::from(e.delta.pixel_delta(px(21. * code)).y);
                        let reduced = t.motion.reduced;
                        if t.motion.absorb_nested_wheel(
                            wheel_key.clone(),
                            &wheel_handle,
                            jumped,
                            delta.y * 36.,
                            reduced,
                        ) {
                            cx.notify();
                        }
                    } else {
                        t.motion.cancel_nested_wheel();
                    }
                }
            }))
            .font_family(self.prefs().fonts.mono())
            .text_size(px(12.5 * code))
            .line_height(px(21. * code))
            .child(rows_col);

        let body_wrap = col()
            .relative()
            .w_full()
            .flex_shrink_0()
            .child(body)
            .when(has_vbar, |s| {
                s.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right_0()
                        .w(px(11.))
                        .bg(rgb(track_bg)),
                )
            })
            .child(scroll::rail(
                ("inline-diff-vbar", id_ix * 512 + file_idx),
                &scroll,
                true,
                light,
                None,
            ))
            .child(scroll::rail(
                ("inline-diff-hbar", id_ix * 512 + file_idx),
                &scroll,
                false,
                light,
                None,
            ));

        let ask_id = open_id.clone();
        let file_open_target = edit.file().to_owned();
        let file_name_target = file_open_target.clone();
        col()
            .w_full()
            .mt(px(6.))
            .mb(px(4.))
            .rounded(px(10.))
            .overflow_hidden()
            .border_1()
            .border_color(c.surface_border())
            .bg(rgb(card_bg))
            .child(
                row()
                    .w_full()
                    .h(px(34.))
                    .px(px(12.))
                    .gap(px(6.))
                    .bg(rgb(header_bg))
                    .border_b_1()
                    .border_color(c.surface_border())
                    .child(
                        tile(
                            ("inline-diff-open-panel", id_ix * 512 + file_idx),
                            cx,
                            move |t, w, cx| t.inspect_edit(&open_id, Some(file_idx), w, cx),
                        )
                        .gap(px(7.))
                        .text_size(px(12.5 * z))
                        .text_color(rgb(c.subtle))
                        .child(
                            tile(("inline-diff-filename", id_ix * 512 + file_idx), cx, move |t, w, cx| {
                                t.open_file_in_panel(&file_name_target, w, cx)
                            })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .min_w_0()
                            .hover(move |s| s.text_color(rgb(c.fg)).underline())
                            .child(label(name)),
                        )
                        .child(stats(edit.added, edit.removed, c))
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
                        .tooltip(move |w, cx| fast_tooltip(tr("View changes"), None, c, c.bg == 0xffffff, w, cx)),
                    )
                    .child(space())
                    .child(
                        tile(
                            ("inline-diff-ask", id_ix * 512 + file_idx),
                            cx,
                            move |t, w, cx| t.ask_about_edit(&ask_id, Some(file_idx), w, cx),
                        )
                        .size(px(24.))
                        .rounded_md()
                        .justify_center()
                        .hover(move |s| s.bg(rgb(c.hover)))
                        .child(icon("message-square", 13.5, c.muted))
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
                        .tooltip(move |w, cx| fast_tooltip(tr("Спросить про diff"), None, c, c.bg == 0xffffff, w, cx)),
                    )
                    .child(
                        tile(
                            ("inline-diff-open-file", id_ix * 512 + file_idx),
                            cx,
                            move |t, w, cx| {
                                t.open_file_in_panel(&file_open_target, w, cx);
                            },
                        )
                        .size(px(24.))
                        .rounded_md()
                        .justify_center()
                        .hover(move |s| s.bg(rgb(c.hover)))
                        .child(icon("arrow-up-right", 13.5, c.muted))
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
                        .tooltip(move |w, cx| fast_tooltip(tr("Открыть файл"), None, c, c.bg == 0xffffff, w, cx)),
                    )
                    .child(
                        tile(
                            ("inline-diff-copy", id_ix * 512 + file_idx),
                            cx,
                            move |_, _, cx| clipboard(copy_hunk.clone(), cx),
                        )
                        .size(px(24.))
                        .rounded_md()
                        .justify_center()
                        .hover(move |s| s.bg(rgb(c.hover)))
                        .child(icon("copy", 13.5, c.muted))
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
                        .tooltip(move |w, cx| fast_tooltip(tr("Copy diff"), None, c, c.bg == 0xffffff, w, cx)),
                    ),
            )
            .child(body_wrap)
    }

    pub(super) fn edit_message_in(
        &self,
        src: conversation::ChatSource,
        message: &Message,
        edits: &Set,
        index: usize,
        width: f32,
        cx: &mut Cx,
    ) -> Div {
        let c = self.colors();
        let z = self.prefs().zoom;
        let chat = self.source_chat(src);
        let id_ix = index + src.id_offset();
        let group = SharedString::from(format!("{}-edits-{}", src.prefix(), message.id));
        let key = format!("edit/{}", message.id);
        let expanded = chat.expanded.contains(&key) == self.prefs().compact_tools;
        let all_key = format!("all-edits/{}", message.id);
        let all = chat.expanded.contains(&all_key);
        let id = message.id.clone();
        let focus = id.clone();
        let title = crate::i18n::activity_title(message);
        let tint = activity::activity_tint(message, c);
        let count = edits.files.len();
        let single_inline_key = (count == 1).then(|| format!("inline-edit/{}/0", message.id));
        let single_motion_key = single_inline_key.as_ref().map(|k| src.disclosure_key(k));
        let single_open = single_inline_key
            .as_ref()
            .is_some_and(|k| chat.expanded.contains(k));
        let single_p = single_motion_key
            .as_ref()
            .map_or(0., |k| self.motion.ui_disclosure_progress(k, single_open));
        let header_click_key = single_inline_key.clone();
        let header_motion_key = single_motion_key.clone();
        let hover_fg = c.strong();
        let hover_cb = group.clone();
        let list_open = count > 1 && expanded;
        let file_hover_key = SharedString::from(format!("{group}/file"));
        let file_h = if count == 1 { self.motion.hover_progress(&file_hover_key) } else { 0. };
        let h = self.motion.hover_progress(&group) * (1. - file_h);
        let row_fg = animation::lerp_rgb(tint, hover_fg, h);
        let add_fg = animation::lerp_rgb(c.muted, c.good, h);
        let del_fg = animation::lerp_rgb(c.muted, c.bad, h);
        let action = |el: Tile| el.opacity(h).when(h <= 0., |s| s.invisible());
        let toggle_list = move |t: &mut Desktop, _: &mut Win, _: &mut Cx| {
            let set = &mut t.source_chat_mut(src).expanded;
            if !set.remove(&key) {
                set.insert(key.clone());
            }
        };
        let toggle_header_list = toggle_list.clone();
        let mut header = tile(("message-edits", id_ix), cx, move |t, w, cx| {
            if let (Some(k), Some(mk)) = (&header_click_key, &header_motion_key) {
                t.toggle_inline_edit(src, k, mk);
            } else if count > 1 {
                toggle_header_list(t, w, cx);
            } else {
                t.inspect_edit(&id, None, w, cx);
            }
        })
            .group(group.clone())
            .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                t.motion.set_hover(hover_cb.clone(), *inside);
                cx.notify();
            }))
            .w_full()
            .h(px(30. * z))
            .gap(px(5.))
            .flex_shrink_0()
            .child(
                row()
                .flex_1()
                .min_w_0()
                .h_full()
                .rounded(px(9.))
                .gap(px(7.))
                .px(px(2.))
                .text_color(row_fg)
                .child(svg().path("icons/pencil.svg").size(px(14.)).flex_shrink_0().text_color(row_fg))
                .child(if count == 1 {
                    let edit = &edits.files[0];
                    let action = tr(if message.running {
                        "Editing"
                    } else {
                        edit.action()
                    });
                    let open_target = edit.file().to_owned();
                    let open_tip = open_target.clone();
                    row()
                        .gap(px(7.))
                        .min_w_0()
                        .text_size(px(14. * z))
                        .text_color(row_fg)
                        .child(label(action).flex_shrink_0())
                        .child(
                            activity::edit_file_link(tile(
                                ("single-edit-open-file", id_ix),
                                cx,
                                move |t, w, cx| t.open_file_in_panel(&open_target, w, cx),
                            )
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            , file_hover_key, file_h, h, c, cx)
                            .child(label(file_name(edit.file())))
                            .tooltip_show_delay(std::time::Duration::from_millis(200))
                            .tooltip(move |w, cx| fast_tooltip(open_tip.clone(), Some(340.), c, c.bg == 0xffffff, w, cx)),
                        )
                        .into_any_element()
                } else {
                    label(title)
                        .flex_initial()
                        .text_color(row_fg)
                        .text_size(px(14. * z))
                        .into_any_element()
                })
                .when(count != 0, |s| {
                    s.child(
                        row()
                            .flex_shrink_0()
                            .gap(px(4.))
                            .text_size(px(12.8 * z))
                            .child(label(format!("+{}", edits.added)).text_color(add_fg))
                            .child(label(format!("−{}", edits.removed)).text_color(del_fg)),
                    )
                    .child(
                        div()
                            .opacity(if single_open || list_open { 1. } else { h })
                            .flex_shrink_0()
                            .child(
                                svg()
                                    .path(format!(
                                        "icons/{}.svg",
                                        if single_open || list_open {
                                            "chevron-down"
                                        } else {
                                            "chevron-right"
                                        }
                                    ))
                                    .size(px(12.))
                                    .flex_shrink_0()
                                    .text_color(row_fg),
                            ),
                    )
                }),
            )
            .tooltip_show_delay(std::time::Duration::from_millis(200))
            .tooltip(move |w, cx| fast_tooltip(tr("View changes"), None, c, c.bg == 0xffffff, w, cx));
        if count == 0 {
            return col().w(px(width)).mb(px(11.)).child(header);
        }
        if src == conversation::ChatSource::Main
            && !message.running
            && !message.failed
            && !chat.busy()
            && !edits
                .files
                .iter()
                .any(|f| !f.complete || matches!(f.kind, Kind::Unknown | Kind::Move))
        {
            let slot = chat.draft_id.clone();
            let item = message.id.clone();
            let undo = !self.changes.reversed.contains(&(slot, item.clone()));
            header = header.child(action(arrow(
                id_ix,
                0,
                tr(if undo { "Undo" } else { "Reapply" }),
                if undo { "undo-2" } else { "redo-2" },
                c,
                cx,
                move |t, w, cx| t.check_edit(&item, undo, w, cx),
            )))
        }
        let ask_focus = focus.clone();
        header = header.child(action(arrow(
            id_ix,
            3,
            tr("Спросить про diff"),
            "message-square",
            c,
            cx,
            move |t, w, cx| t.ask_about_edit(&ask_focus, None, w, cx),
        )));
        header = header.child(action(arrow(
            id_ix,
            1,
            tr("View changed files"),
            "panel-right-open",
            c,
            cx,
            move |t, w, cx| t.inspect_edit(&focus, None, w, cx),
        )));
        if count > 1 {
            header = header.child(action(arrow(
                id_ix,
                2,
                tr(if expanded {
                    "Collapse files"
                } else {
                    "Expand files"
                }),
                if expanded {
                    "chevron-up"
                } else {
                    "chevron-down"
                },
                c,
                cx,
                toggle_list,
            )));
        }
        let mut view = col()
            .w(px(width))
            .mb(px(11. * z))
            .flex_shrink_0()
            .child(header);
        if single_open || single_p > 0.005 {
            let card = self.inline_diff_card_in(src, message, &edits.files[0], 0, index, cx);
            view = view.child(self.disclose(card, single_p));
        }
        if expanded && count > 1 {
            let folder = self.cwd();
            let mut body = col()
                .w_full()
                .flex_shrink_0()
                .mt(px(5.))
                .rounded(px(12.))
                .overflow_hidden()
                .border_1()
                .border_color(rgb(c.border))
                .bg(rgb(if self.prefs().light {
                    0xf9f9f9
                } else {
                    c.raised
                }));
            let limit = if all { count } else { count.min(5) };
            for (i, edit) in edits.files.iter().enumerate().take(limit) {
                let path = edit.label(&folder);
                let display = path
                    .rsplit_once('/')
                    .map(|(p, n)| (p.to_owned(), n.to_owned()))
                    .unwrap_or_else(|| (String::new(), path.clone()));
                let source = message.id.clone();
                let ask_source = message.id.clone();
                let open_target = edit.file().to_owned();
                let symbol = match edit.kind {
                    Kind::Add => "file-plus",
                    Kind::Delete => "file-minus",
                    Kind::Move => "file-symlink",
                    _ => "file-code",
                };
                if i > 0 {
                    body = body.child(line(c))
                }
                let inline_key = format!("inline-edit/{}/{i}", message.id);
                let motion_key = src.disclosure_key(&inline_key);
                let open = chat.expanded.contains(&inline_key);
                let p = self.motion.ui_disclosure_progress(&motion_key, open);
                let group = SharedString::from(format!("edit-file-row/{id_ix}/{i}"));
                let hover_cb = group.clone();
                let file_hover_key = SharedString::from(format!("{group}/file"));
                let file_h = self.motion.hover_progress(&file_hover_key);
                let h = self.motion.hover_progress(&group) * (1. - file_h);
                let row_fg = animation::lerp_rgb(tint, hover_fg, h);
                let row_key = id_ix * 512 + i;
                body = body.child(
                    tile(("edit-file-row", row_key), cx, move |t, _, _| {
                        t.toggle_inline_edit(src, &inline_key, &motion_key);
                    })
                    .group(group.clone())
                    .on_hover(cx.listener(move |t, inside: &bool, _, cx| {
                        t.motion.set_hover(hover_cb.clone(), *inside);
                        cx.notify();
                    }))
                    .px(px(11.))
                    .gap(px(8.))
                    .w_full()
                    .h(px(36. * z))
                    .bg(animation::fade_rgba(rgb(c.hover), h))
                    .child(svg().path(format!("icons/{symbol}.svg")).size(px(14.)).flex_shrink_0().text_color(row_fg))
                    .child(
                        activity::edit_file_link(tile(("edit-file", id_ix * 512 + i), cx, move |t, w, cx| {
                            t.open_file_in_panel(&open_target, w, cx)
                        })
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .min_w_0()
                        .max_w(px(width * 0.5))
                        .text_size(px(13. * z)), file_hover_key, file_h, h, c, cx)
                        .child(label(display.1))
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
                        .tooltip(move |w, cx| fast_tooltip(path.clone(), Some(340.), c, c.bg == 0xffffff, w, cx)),
                    )
                    .child(
                        label(display.0)
                            .flex_1()
                            .text_size(px(12. * z))
                            .text_color(rgb(c.muted)),
                    )
                    .when(!edit.complete, |s| {
                        s.child(label(tr("Partial")).text_size(px(12.)).text_color(rgb(c.muted)))
                    })
                    .child(
                        tile(("edit-file-diff", id_ix * 512 + i), cx, move |t, w, cx| {
                            t.inspect_edit(&source, Some(i), w, cx)
                        })
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .size(px(22.))
                        .flex_shrink_0()
                        .rounded_md()
                        .justify_center()
                        .opacity(h)
                        .when(h <= 0., |s| s.invisible())
                        .hover(move |s| s.bg(rgb(c.badge)))
                        .child(icon("git-branch", 12.5, c.muted))
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
                        .tooltip(move |w, cx| fast_tooltip(tr("Показать изменения"), None, c, c.bg == 0xffffff, w, cx)),
                    )
                    .child(
                        tile(("edit-file-ask", id_ix * 512 + i), cx, move |t, w, cx| {
                            t.ask_about_edit(&ask_source, Some(i), w, cx)
                        })
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .size(px(22.))
                        .flex_shrink_0()
                        .rounded_md()
                        .justify_center()
                        .opacity(h)
                        .when(h <= 0., |s| s.invisible())
                        .hover(move |s| s.bg(rgb(c.badge)))
                        .child(icon("message-square", 12.5, c.muted))
                        .tooltip_show_delay(std::time::Duration::from_millis(200))
                        .tooltip(move |w, cx| fast_tooltip(tr("Спросить про diff"), None, c, c.bg == 0xffffff, w, cx)),
                    )
                     .child(row().gap(px(4.)).flex_shrink_0().text_size(px(12.8 * z))
                        .child(label(format!("+{}", edit.added)).text_color(animation::lerp_rgb(c.muted, c.good, h)))
                        .child(label(format!("−{}", edit.removed)).text_color(animation::lerp_rgb(c.muted, c.bad, h))))
                    .child(
                        div()
                            .opacity(h)
                            .child(icon(if open { "chevron-down" } else { "chevron-right" }, 12., c.subtle)),
                    ),
                );
                if open || p > 0.005 {
                    let card = self.inline_diff_card_in(src, message, edit, i, index, cx);
                    body = body.child(self.disclose(card, p));
                }
            }
            if count > 5 {
                body = body.child(line(c)).child(
                    tile(("more-edits", id_ix), cx, move |t, _, _| {
                        let set = &mut t.source_chat_mut(src).expanded;
                        if !set.remove(&all_key) {
                            set.insert(all_key.clone());
                        }
                    })
                    .w_full()
                    .h(px(33.))
                    .justify_center()
                    .text_size(px(12.5))
                    .text_color(rgb(c.muted))
                    .hover(move |s| s.bg(rgb(c.hover)))
                    .child(if all {
                        tr("Show fewer files").to_string()
                    } else {
                        crate::i18n::message("Show {} more files", count - 5)
                    }),
                );
            }
            if edits.omitted > 0 {
                body = body.child(
                    label(crate::i18n::message("{} files omitted", edits.omitted))
                        .text_size(px(12.))
                        .p(px(10.))
                        .text_color(rgb(c.muted)),
                )
            }
            view = view.child(self.reveal(body, ("edit-list-open", id_ix)))
        }
        view
    }
}

use std::sync::Arc;
use workspace::git::patch::Prepared;
#[derive(Default)]
pub(super) struct Actions {
    generation: u64,
    pending: Option<Check>,
    reversed: HashSet<(String, String)>,
}
struct Check {
    slot: String,
    dir: String,
    id: String,
    set: Arc<Set>,
    undo: bool,
    state: Option<Result<Arc<Prepared>, String>>,
}
impl Actions {
    pub(super) fn dismiss(&mut self) {
        self.generation += 1;
        self.pending = None
    }
    pub(super) fn undo(&self) -> bool {
        self.pending.as_ref().is_none_or(|v| v.undo)
    }
    #[cfg(debug_assertions)]
    pub(super) fn ready(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|p| p.state.as_ref().is_some_and(|s| s.is_ok()))
    }
}
impl Desktop {
    pub(super) fn check_edit(&mut self, id: &str, undo: bool, w: &mut Win, cx: &mut Cx) {
        if self.git.busy || self.chat().busy() {
            self.notify_success("Wait for work to finish first.", cx);
            return;
        }
        let Some(set) = self
            .chat()
            .messages
            .iter()
            .find(|m| m.id == id && !m.failed && !m.running)
            .and_then(|m| m.edits.clone())
        else {
            return;
        };
        let dir = self.cwd();
        let slot = self.chat().draft_id.clone();
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--qa")
            && !Path::new(&dir).starts_with(r"D:\CodexRust\work")
        {
            self.notify_success("The preview uses example files.", cx);
            return;
        }
        self.changes.dismiss();
        let generation = self.changes.generation;
        self.changes.pending = Some(Check {
            slot,
            dir: dir.clone(),
            id: id.to_string(),
            set: set.clone(),
            undo,
            state: None,
        });
        self.show_modal(Modal::Patch, w, cx);
        let work = cx.background_executor().spawn(async move {
            Prepared::prepare(&dir, &set, undo)
                .map(Arc::new)
                .map_err(|err| err.to_string())
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let result = work.await;
            let _ = weak.update(ctx, |t, cx| {
                if t.modal == Some(Modal::Patch)
                    && t.changes.generation == generation
                    && let Some(p) = &mut t.changes.pending
                {
                    p.state = Some(result);
                    cx.notify()
                }
            });
        })
        .detach()
    }
    fn patch_error(&self, check: &Check, plan: &Prepared) -> Option<String> {
        if self.chat().draft_id != check.slot
            || self.cwd() != check.dir
            || self.chat().busy()
            || self.git.busy
            || !self.chat().messages.iter().any(|m| {
                m.id == check.id
                    && !m.running
                    && !m.failed
                    && m.edits.as_ref().is_some_and(|s| Arc::ptr_eq(s, &check.set))
            })
        {
            return Some("The conversation changed. Open the edit again.".into());
        }
        if self.files.overlap(plan) {
            return Some("Save or discard your edits to these files first.".into());
        }
        None
    }
    pub(super) fn apply_edit(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.modal != Some(Modal::Patch) {
            return;
        }
        let Some(check) = &self.changes.pending else {
            return;
        };
        let Some(Ok(plan)) = &check.state else { return };
        if self.patch_error(check, plan).is_some() {
            return;
        }
        let plan = plan.clone();
        let key = (check.slot.clone(), check.id.clone());
        let dir = check.dir.clone();
        let account = self.session.account_epoch;
        self.git.busy = true;
        self.dismiss(w, cx);
        let action = plan.clone();
        let work = cx
            .background_executor()
            .spawn(async move { action.execute() });
        cx.spawn_in(w, async move |weak, ctx| {
            let result = work.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                if result.is_ok() && t.session.account_epoch == account {
                    if plan.undo {
                        t.changes.reversed.insert(key);
                    } else {
                        t.changes.reversed.remove(&key);
                    }
                    t.files.invalidate_patch(&plan)
                }
                let reply = result.map(|_| {
                    if plan.undo {
                        "Changes reverted".into()
                    } else {
                        "Changes reapplied".into()
                    }
                });
                t.git_finished(reply, &dir, account, false, w, cx);
            });
        })
        .detach()
    }
    pub(super) fn patch_confirmation(&self, height: f32, c: Colors, cx: &mut Cx) -> Div {
        let Some(check) = &self.changes.pending else {
            return div();
        };
        let mut body = col().w_full().gap(px(10.));
        let Some(state) = &check.state else {
            return body.child(label(tr("Checking the working tree…")).text_color(rgb(c.muted)));
        };
        let id = check.id.clone();
        let undo = check.undo;
        let issue = match state {
            Err(err) => Some(err.clone()),
            Ok(plan) => {
                body=body.child(div().text_size(px(13.5)).line_height(px(20.)).child(tr("Apply this message’s changes to the working tree. Staged changes stay in the index and the chat is preserved.")))
                    .child(label(check.dir.clone()).text_size(px(12.5)).text_color(rgb(c.muted)));
                let mut rows = col()
                    .id("patch-files")
                    .max_h(px((height - 350.).clamp(84., 320.)))
                    .overflow_y_scroll()
                    .py(px(4.))
                    .bg(rgb(c.bg))
                    .rounded(px(11.));
                for (i, file) in plan.files.iter().enumerate() {
                    let tip = file.relative.clone();
                    let tint = match file.action {
                        "Remove" => c.bad,
                        "Create" => c.good,
                        _ => c.subtle,
                    };
                    rows = rows.child(
                        row()
                            .id(("patch-path", i))
                            .px(px(10.))
                            .gap(px(9.))
                            .w_full()
                            .h(px(32.))
                            .flex_shrink_0()
                            .child(
                                label(file.action)
                                    .w(px(60.))
                                    .text_color(rgb(tint))
                                    .text_size(px(12.5)),
                            )
                            .child(label(file.relative.clone()).flex_1().text_size(px(13.)))
                            .tooltip_show_delay(std::time::Duration::from_millis(200))
                            .tooltip(move |w, cx| fast_tooltip(tip.clone(), Some(340.), c, c.bg == 0xffffff, w, cx)),
                    );
                }
                body = body.child(rows);
                self.patch_error(check, plan)
            }
        };
        if let Some(msg) = &issue {
            body = body.child(
                div()
                    .text_color(rgb(c.bad))
                    .line_height(px(20.))
                    .text_size(px(13.))
                    .child(msg.clone()),
            )
        }
        body.child(
            row()
                .w_full()
                .gap(px(9.))
                .mt(px(4.))
                .child(
                    tile("patch-switch", cx, move |t, w, cx| {
                        t.check_edit(&id, !undo, w, cx)
                    })
                    .text_size(px(12.5))
                    .text_color(rgb(c.muted))
                    .hover(move |s| s.text_color(rgb(c.fg)))
                    .child(if undo { "Check reapply" } else { "Check undo" }),
                )
                .child(space())
                .child(pill("patch-cancel", tr("Cancel"), false, c, cx, |t, w, cx| {
                    t.dismiss(w, cx)
                }))
                .when(issue.is_none(), |s| {
                    s.child(pill(
                        "patch-confirm",
                        if undo { "Undo" } else { "Reapply" },
                        true,
                        c,
                        cx,
                        Self::apply_edit,
                    ))
                }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{diff_span, merge_highlights, strip_diff_sigil, syntax_runs};
    use crate::workspace::review::Kind as LineKind;

    #[test]
    fn inline_diff_span_highlights_inner_change_safely() {
        let old = strip_diff_sigil(LineKind::Removed, "-    use super::{MAX_LINES, sample};");
        let new = strip_diff_sigil(
            LineKind::Added,
            "+    use super::{MAX_CHARS, MAX_LINES, sample};",
        );
        assert_eq!(old, "    use super::{MAX_LINES, sample};");
        assert_eq!(new, "    use super::{MAX_CHARS, MAX_LINES, sample};");
        let (r, a) = diff_span(old, new);
        assert_eq!(&old[r], "");
        assert_eq!(&new[a.clone()], "MAX_CHARS, ");

        let syn = syntax_runs(new, "rs", false);
        assert!(!syn.is_empty());
        let merged = merge_highlights(new.len(), &syn, Some(a), gpui::rgba(0x3fb95052));
        assert!(merged.windows(2).all(|w| w[0].0.end <= w[1].0.start));

        let old_ru = "привет мир!";
        let new_ru = "привет код!";
        let (r2, a2) = diff_span(old_ru, new_ru);
        assert_eq!(&old_ru[r2], "мир");
        assert_eq!(&new_ru[a2], "код");
    }
}
