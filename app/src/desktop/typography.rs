//! Render rich mention labels while preserving the exact source for copying and editing.
use super::*;
use gpui_base::SelectableText;
use std::ops::Range;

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

pub(super) fn user_message(id: impl Into<ElementId>, source: &str) -> SelectableText {
    let (text, spans) = readable_mentions(source);
    SelectableText::new(id, text).highlights(spans.into_iter().map(|span| {
        (
            span,
            HighlightStyle {
                color: Some(rgb(0x71e878).into()),
                font_weight: Some(FontWeight::SEMIBOLD),
                ..Default::default()
            },
        )
    }))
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
    use super::readable_mentions;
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
