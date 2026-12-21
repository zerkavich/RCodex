//! Render rich mention labels while preserving the exact source for copying and editing.
use super::*;
use gpui_base::SelectableText;
use std::{
    ops::Range,
    sync::Mutex,
    time::{Duration, Instant},
};

static LAST_HEX_COPY: Mutex<Option<(String, Instant)>> = Mutex::new(None);
const HEX_COPY_FEEDBACK: Duration = Duration::from_millis(1400);

pub(super) fn parse_hex_color(raw: &str) -> Option<u32> {
    let hex = raw.trim().strip_prefix('#')?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let val = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        3 => {
            let r = ((val >> 8) & 0xf) * 0x11;
            let g = ((val >> 4) & 0xf) * 0x11;
            let b = (val & 0xf) * 0x11;
            Some((r << 24) | (g << 16) | (b << 8) | 0xff)
        }
        4 => {
            let r = ((val >> 12) & 0xf) * 0x11;
            let g = ((val >> 8) & 0xf) * 0x11;
            let b = ((val >> 4) & 0xf) * 0x11;
            let a = (val & 0xf) * 0x11;
            Some((r << 24) | (g << 16) | (b << 8) | a)
        }
        6 => Some((val << 8) | 0xff),
        8 => Some(val),
        _ => None,
    }
}

fn is_hex_copy_recent(hex: &str) -> bool {
    let Ok(guard) = LAST_HEX_COPY.lock() else {
        return false;
    };
    guard
        .as_ref()
        .is_some_and(|(last, at)| last.eq_ignore_ascii_case(hex) && at.elapsed() < HEX_COPY_FEEDBACK)
}

fn record_hex_copy(hex: String, cx: &mut App) {
    if let Ok(mut guard) = LAST_HEX_COPY.lock() {
        *guard = Some((hex.clone(), Instant::now()));
    }
    clipboard(hex, cx);
    cx.refresh_windows();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(HEX_COPY_FEEDBACK).await;
        let _ = cx.update(|cx| cx.refresh_windows());
    })
    .detach();
}

/// Find standalone CSS HEX colors (`#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`) in plain text
/// while rejecting Windows paths, URL fragments/anchors, and code tokens containing other text.
pub(super) fn find_hex_colors(source: &str) -> Vec<(Range<usize>, u32)> {
    let bytes = source.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            if let Some(rel_end) = source[i + 1..].find('`') {
                let inner = &source[i + 1..i + 1 + rel_end];
                let trimmed = inner.trim();
                if let Some(rgba_val) = parse_hex_color(trimmed) {
                    let lead = inner.len() - inner.trim_start().len();
                    let start = i + 1 + lead;
                    out.push((start..start + trimmed.len(), rgba_val));
                }
                i += 1 + rel_end + 1;
                continue;
            }
        }
        if bytes[i] != b'#' {
            i += 1;
            continue;
        }
        let prev = if i > 0 { Some(bytes[i - 1]) } else { None };
        let ok_prev = prev.is_none_or(|b| {
            b.is_ascii_whitespace()
                || matches!(b, b'(' | b'[' | b'{' | b'"' | b'\'' | b',' | b';' | b'=' | b'<' | b'>')
        });
        if !ok_prev {
            i += 1;
            continue;
        }
        let mut end = i + 1;
        while end < bytes.len() && bytes[end].is_ascii_hexdigit() {
            end += 1;
        }
        let len = end - (i + 1);
        let next = bytes.get(end).copied();
        let ok_next = next.is_none_or(|b| {
            b.is_ascii_whitespace()
                || matches!(
                    b,
                    b')' | b']' | b'}' | b'"' | b'\'' | b',' | b'.' | b';' | b':' | b'!' | b'?' | b'>'
                )
        });
        if matches!(len, 3 | 4 | 6 | 8) && ok_next {
            let token = &source[i..end];
            if let Some(rgba_val) = parse_hex_color(token) {
                out.push((i..end, rgba_val));
            }
        }
        i = end.max(i + 1);
    }
    out
}

pub(super) fn hex_swatch_chip(
    id: impl Into<ElementId>,
    raw: SharedString,
    rgba_val: u32,
    zoom: f32,
    light: bool,
    fg: u32,
    mono: SharedString,
) -> Stateful<Div> {
    let copied = is_hex_copy_recent(raw.as_ref());
    let copy_val = raw.trim().to_owned();
    let chip_bg = if copied {
        if light { 0x16a34a1f } else { 0x4ade8024 }
    } else if light {
        0x0000000d
    } else {
        0xffffff17
    };
    let chip_hover = if light { 0x00000018 } else { 0xffffff24 };
    let swatch_border = if light { 0x0000003d } else { 0xffffff52 };
    let tip_text = if copied {
        tr("Скопировано")
    } else {
        tr("Копировать HEX")
    };
    row()
        .id(id)
        .items_center()
        .gap(px(3.5 * zoom))
        .px(px(4.))
        .py(px(0.))
        .rounded(px(4.5))
        .bg(rgba(chip_bg))
        .border_1()
        .border_color(rgba(if copied {
            if light { 0x16a34a66 } else { 0x4ade8066 }
        } else {
            0x00000000
        }))
        .cursor_pointer()
        .hover(move |s| s.bg(rgba(chip_hover)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            record_hex_copy(copy_val.clone(), cx);
        })
        .tooltip(move |w, cx| Tooltip::new(tip_text).build(w, cx))
        .child(
            div()
                .size(px(10.5 * zoom))
                .flex_shrink_0()
                .rounded(px(2.5))
                .bg(rgba(rgba_val))
                .border_1()
                .border_color(rgba(swatch_border)),
        )
        .child(
            div()
                .font_family(mono)
                .text_size(px(11.6 * zoom))
                .line_height(px(15. * zoom))
                .text_color(rgb(fg))
                .child(raw),
        )
        .when(copied, |s| s.child(icon("check", 10. * zoom, if light { 0x15803d } else { 0x86efac })))
}

pub(super) fn inline_hex_text(
    id_prefix: &'static str,
    seed: usize,
    source: &str,
    mention_spans: Vec<Range<usize>>,
    zoom: f32,
    light: bool,
    fg: u32,
    mono: SharedString,
) -> Div {
    let matches = find_hex_colors(source);
    if matches.is_empty() {
        return col().child(
            SelectableText::new((id_prefix, seed), source.to_owned()).highlights(
                mention_spans.into_iter().map(|span| {
                    (
                        span,
                        HighlightStyle {
                            color: Some(rgb(0x71e878).into()),
                            font_weight: Some(FontWeight::SEMIBOLD),
                            ..Default::default()
                        },
                    )
                }),
            ),
        );
    }

    let mut line_els = Vec::new();
    let mut line_start = 0usize;
    let mut chip_ix = 0usize;
    let mut text_ix = 0usize;

    for raw_line in source.split('\n') {
        let line_end = line_start + raw_line.len();
        let line_str = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let eff_end = line_start + line_str.len();

        let line_matches: Vec<_> = matches
            .iter()
            .filter(|(r, _)| r.start >= line_start && r.end <= eff_end)
            .cloned()
            .collect();

        if line_matches.is_empty() {
            let local_spans: Vec<_> = mention_spans
                .iter()
                .filter_map(|s| {
                    let a = s.start.max(line_start);
                    let b = s.end.min(eff_end);
                    (a < b).then_some((a - line_start)..(b - line_start))
                })
                .collect();
            let txt = if line_str.is_empty() {
                " ".to_owned()
            } else {
                line_str.to_owned()
            };
            line_els.push(
                div()
                    .w_full()
                    .child(
                        SelectableText::new((id_prefix, seed.wrapping_mul(1009).wrapping_add(text_ix)), txt)
                            .highlights(local_spans.into_iter().map(|span| {
                                (
                                    span,
                                    HighlightStyle {
                                        color: Some(rgb(0x71e878).into()),
                                        font_weight: Some(FontWeight::SEMIBOLD),
                                        ..Default::default()
                                    },
                                )
                            })),
                    )
                    .into_any_element(),
            );
            text_ix += 1;
        } else {
            let mut segs: Vec<AnyElement> = Vec::new();
            let push_plain_words = |segs: &mut Vec<AnyElement>,
                                    text_ix: &mut usize,
                                    slice: &str,
                                    base_offset: usize| {
                let mut pos = 0usize;
                while pos < slice.len() {
                    if let Some(ws_len) = slice[pos..].chars().take_while(|c| c.is_whitespace()).map(char::len_utf8).reduce(|a, b| a + b) {
                        pos += ws_len;
                        continue;
                    }
                    let word_len = slice[pos..]
                        .chars()
                        .take_while(|c| !c.is_whitespace())
                        .map(char::len_utf8)
                        .sum::<usize>();
                    let w_start = pos;
                    let w_end = pos + word_len;
                    let word = &slice[w_start..w_end];
                    let abs_start = base_offset + w_start;
                    let abs_end = base_offset + w_end;
                    let local_spans: Vec<_> = mention_spans
                        .iter()
                        .filter_map(|s| {
                            let a = s.start.max(abs_start);
                            let b = s.end.min(abs_end);
                            (a < b).then_some((a - abs_start)..(b - abs_start))
                        })
                        .collect();
                    if local_spans.is_empty() {
                        segs.push(
                            div()
                                .text_color(rgb(fg))
                                .child(word.to_owned())
                                .into_any_element(),
                        );
                    } else {
                        segs.push(
                            SelectableText::new(
                                (id_prefix, seed.wrapping_mul(1009).wrapping_add(*text_ix)),
                                word.to_owned(),
                            )
                            .highlights(local_spans.into_iter().map(|span| {
                                (
                                    span,
                                    HighlightStyle {
                                        color: Some(rgb(0x71e878).into()),
                                        font_weight: Some(FontWeight::SEMIBOLD),
                                        ..Default::default()
                                    },
                                )
                            }))
                            .into_any_element(),
                        );
                        *text_ix += 1;
                    }
                    pos = w_end;
                }
            };
            let mut cursor = line_start;
            for (range, rgba_val) in line_matches {
                // Skip surrounding backticks if the HEX match was standalone `#hex` inside backticks.
                let mut seg_end = range.start;
                let mut after_start = range.end;
                if seg_end > line_start
                    && after_start < eff_end
                    && source.as_bytes()[seg_end - 1] == b'`'
                    && source.as_bytes()[after_start] == b'`'
                {
                    seg_end -= 1;
                    after_start += 1;
                }
                if cursor < seg_end {
                    push_plain_words(&mut segs, &mut text_ix, &source[cursor..seg_end], cursor);
                }
                // Attach immediately following punctuation (e.g. `,`, `.`, `)`) to the chip so it never wraps alone.
                let mut punct_end = after_start;
                while punct_end < eff_end {
                    let b = source.as_bytes()[punct_end];
                    if matches!(b, b',' | b'.' | b';' | b':' | b'!' | b'?' | b')' | b']' | b'}') {
                        punct_end += 1;
                    } else {
                        break;
                    }
                }
                let token = &source[range];
                let chip = hex_swatch_chip(
                    (id_prefix, seed.wrapping_mul(4099).wrapping_add(chip_ix)),
                    SharedString::from(token.to_owned()),
                    rgba_val,
                    zoom,
                    light,
                    fg,
                    mono.clone(),
                );
                chip_ix += 1;
                if punct_end > after_start {
                    let punct = source[after_start..punct_end].to_owned();
                    segs.push(
                        row()
                            .items_center()
                            .flex_shrink_0()
                            .child(chip)
                            .child(div().text_color(rgb(fg)).child(punct))
                            .into_any_element(),
                    );
                } else {
                    segs.push(chip.into_any_element());
                }
                cursor = punct_end;
            }
            if cursor < eff_end {
                push_plain_words(&mut segs, &mut text_ix, &source[cursor..eff_end], cursor);
            }
            line_els.push(
                div()
                    .min_w_0()
                    .max_w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(px(4. * zoom))
                    .gap_y(px(2. * zoom))
                    .children(segs)
                    .into_any_element(),
            );
        }

        line_start = line_end + 1;
    }

    col().min_w_0().max_w_full().children(line_els)
}

fn is_windows_path_token(token: &str) -> bool {
    let bytes = token.as_bytes();
    if bytes.starts_with(br"\\") {
        return true;
    }
    for i in 0..bytes.len().saturating_sub(2) {
        if bytes[i].is_ascii_alphabetic() && bytes[i + 1] == b':' && bytes[i + 2] == b'\\' {
            return true;
        }
    }
    false
}

/// Strip markdown escape backslashes (trailing hard-break `\` and escaped punctuation like `\*`)
/// for display in user bubbles without modifying the underlying source used for copy/edit
/// or breaking Windows paths like `D:\CodexRust`.
fn unescape_markdown_display(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for chunk in source.split_inclusive('\n') {
        let (content, newline) = if let Some(stripped) = chunk.strip_suffix("\r\n") {
            (stripped, "\r\n")
        } else if let Some(stripped) = chunk.strip_suffix('\n') {
            (stripped, "\n")
        } else {
            (chunk, "")
        };
        let mut line = String::with_capacity(content.len());
        let mut i = 0;
        let bytes = content.as_bytes();
        while i < bytes.len() {
            if bytes[i].is_ascii_whitespace() {
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                line.push_str(&content[start..i]);
                continue;
            }
            let start = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let token = &content[start..i];
            let at_eol = content[i..].trim().is_empty();
            let path_like = is_windows_path_token(token);
            let mut chars = token.char_indices().peekable();
            while let Some((pos, ch)) = chars.next() {
                if ch == '\\' {
                    let prev_was_backslash = token[..pos].ends_with('\\');
                    if let Some(&(next_pos, next)) = chars.peek() {
                        let always_unescape =
                            next == '`' || (!path_like && matches!(next, '*' | '<' | '>' | '|'));
                        let md_punct = !path_like
                            && matches!(next, '_' | '[' | ']' | '(' | ')' | '#' | '~' | '-');
                        let before_ellipsis = !path_like
                            && !prev_was_backslash
                            && (next == '…' || token[next_pos..].starts_with("..."));
                        if always_unescape || md_punct {
                            line.push(next);
                            chars.next();
                            continue;
                        }
                        if before_ellipsis {
                            continue;
                        }
                    } else if at_eol && !path_like && !prev_was_backslash {
                        // Trailing CommonMark hard line break backslash (e.g. `...отлично.\`).
                        continue;
                    }
                }
                line.push(ch);
            }
        }
        out.push_str(&line);
        out.push_str(newline);
    }
    out
}

fn readable_mentions(source: &str) -> (String, Vec<Range<usize>>) {
    let unescaped = unescape_markdown_display(source);
    let source = unescaped.as_str();
    let mut text = String::with_capacity(source.len());
    let mut ranges = Vec::new();
    let mut rest = source;
    while let Some(at) = rest.find('[') {
        text.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let found = rest.split_once("](").and_then(|(name, tail)| {
            if name.is_empty() || name.len() > 180 || name.contains(['[', ']', '\n', '\r']) {
                return None;
            }
            let (url, remaining) = tail.split_once(')')?;
            let scheme = url.split_once("://")?.0;
            if !matches!(scheme, "plugin" | "app" | "skill") || url.contains(['\n', '\r']) {
                return None;
            }
            let label = name.trim_start_matches(['@', '$']).trim();
            (!label.is_empty()).then_some((label, scheme, remaining))
        });
        if let Some((label, scheme, remaining)) = found {
            if scheme == "plugin" && label.eq_ignore_ascii_case("Capture") {
                text.push_str("🎬 ")
            } else if scheme == "skill" {
                text.push('$')
            } else {
                text.push('@')
            }
            let start = text.len();
            text.push_str(label);
            ranges.push(start..text.len());
            rest = remaining;
        } else {
            text.push('[')
        }
    }
    text.push_str(rest);
    (text, ranges)
}

pub(super) fn plain_display_text(source: &str) -> String {
    readable_mentions(source).0
}

pub(super) fn user_message_with_swatches(
    _id: impl Into<ElementId>,
    seed: usize,
    source: &str,
    zoom: f32,
    light: bool,
    fg: u32,
    mono: SharedString,
) -> Div {
    let (text, spans) = readable_mentions(source);
    inline_hex_text("user-text", seed, &text, spans, zoom, light, fg, mono)
}

pub(super) fn scrollbar(handle: &ScrollHandle, light: bool) -> impl IntoElement {
    let base = if light { 0x00000014 } else { 0xffffff18 };
    let hover = if light { 0x0000002e } else { 0xffffff33 };
    let active = if light { 0x0000004a } else { 0xffffff4d };
    gpui_component::scroll::Scrollbar::vertical(handle)
        .mode(gpui_base::ScrollbarMode::Always)
        .styles(move |s| {
            s.thumb(|t| t.width(px(4.0)).bg(rgba(base)).inset(px(2.)))
                .thumb_hover(|t| t.width(px(4.0)).bg(rgba(hover)).inset(px(2.)))
                .thumb_active(|t| t.width(px(4.0)).bg(rgba(active)).inset(px(2.)))
        })
        .viewport_from_layout()
}

pub(super) fn menu_scrollbar(handle: &ScrollHandle, light: bool) -> impl IntoElement {
    let base = if light { 0x0000001e } else { 0xffffff26 };
    let hover = if light { 0x00000038 } else { 0xffffff42 };
    let active = if light { 0x00000052 } else { 0xffffff5e };
    gpui_component::scroll::Scrollbar::vertical(handle)
        .mode(gpui_base::ScrollbarMode::Always)
        .styles(move |s| {
            s.thumb(|t| t.width(px(4.5)).bg(rgba(base)).inset(px(2.)))
                .thumb_hover(|t| t.width(px(4.5)).bg(rgba(hover)).inset(px(2.)))
                .thumb_active(|t| t.width(px(4.5)).bg(rgba(active)).inset(px(2.)))
        })
        .viewport_from_layout()
}

#[cfg(test)]
mod tests {
    use super::{find_hex_colors, parse_hex_color, readable_mentions};
    #[test]
    fn hex_color_parser_and_finder_handle_variants_and_skip_noise() {
        assert_eq!(parse_hex_color("#3B82F6"), Some(0x3b82f6ff));
        assert_eq!(parse_hex_color("#fff"), Some(0xffffffff));
        assert_eq!(parse_hex_color("#0f88"), Some(0x00ff8888));
        assert_eq!(parse_hex_color("#181818a6"), Some(0x181818a6));
        assert_eq!(parse_hex_color(" #141416 "), Some(0x141416ff));
        assert_eq!(parse_hex_color("#12"), None);
        assert_eq!(parse_hex_color("#12345"), None);
        assert_eq!(parse_hex_color("#GGGGGG"), None);
        assert_eq!(parse_hex_color("3B82F6"), None);
        assert_eq!(parse_hex_color("#3B82F6 extra"), None);

        let src = r"bg #141416, fg `#fff`, alpha #181818a6, path D:\CodexRust\#fff, url https://x.dev/a#123456, code `let x = #abc;`";
        let found: Vec<_> = find_hex_colors(src).into_iter().map(|(r, _)| &src[r]).collect();
        assert_eq!(found, vec!["#141416", "#fff", "#181818a6"]);
    }
    #[test]
    fn mentions_preserve_bytes_and_unrecognized_links() {
        let (display, spans) =
            readable_mentions("📎 [@Capture](plugin://x) [@اختبار](app://x) [link](https://host)");
        assert_eq!(display, "📎 🎬 Capture @اختبار [link](https://host)");
        assert_eq!(&display[spans[0].clone()], "Capture");
        assert_eq!(&display[spans[1].clone()], "اختبار");
        assert_eq!(readable_mentions("[a [@b](app://x) [bad").0, "[a @b [bad");
        assert_eq!(
            readable_mentions(r"fix in \`D:\CodexRust\` now").0,
            r"fix in `D:\CodexRust` now"
        );
    }

    #[test]
    fn unescapes_markdown_noise_without_breaking_windows_paths() {
        assert_eq!(
            readable_mentions("...отлично.\\\n\\* \\*Ограничения по скорости:\\* \\*").0,
            "...отлично.\n* *Ограничения по скорости:* *"
        );
        assert_eq!(readable_mentions("конец строки.\\").0, "конец строки.");
        assert_eq!(readable_mentions("конец строки.\\   ").0, "конец строки.   ");
        assert_eq!(readable_mentions("конец строки.\\…").0, "конец строки.…");
        assert_eq!(readable_mentions("конец строки.\\...").0, "конец строки....");
        assert_eq!(readable_mentions(r"D:\CodexRust").0, r"D:\CodexRust");
        assert_eq!(readable_mentions(r"D:\CodexRust\").0, r"D:\CodexRust\");
        assert_eq!(readable_mentions(r"D:\CodexRust\…").0, r"D:\CodexRust\…");
        assert_eq!(
            readable_mentions(r"D:\CodexRust\_meta\file[1].rs").0,
            r"D:\CodexRust\_meta\file[1].rs"
        );
        assert_eq!(
            readable_mentions(r"\\server\share\dir").0,
            r"\\server\share\dir"
        );
        assert_eq!(readable_mentions(r"\[тест\] и \_курсив\_").0, "[тест] и _курсив_");
        assert_eq!(readable_mentions(r"C:\*").0, r"C:\*");
    }
}
