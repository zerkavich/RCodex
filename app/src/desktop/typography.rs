//! Render rich mention labels while preserving the exact source for copying and editing.
use super::*;
use gpui_base::SelectableText;
use std::ops::Range;

fn readable_mentions(source: &str) -> (String, Vec<Range<usize>>) {
    let unescaped = source.replace("\\`", "`");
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
}
