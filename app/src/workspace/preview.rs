//! Presentation choices for local documents. Resolve Markdown destinations
//! relative to the containing document, then pass through project checks.
use super::{
    Path, PathBuf,
    links::{self, Location},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Source,
    #[default]
    Preview,
    Split,
}
impl Mode {
    pub fn label(self) -> &'static str {
        crate::i18n::tr(match self {
            Self::Source => "View source",
            Self::Preview => "Preview",
            Self::Split => "Side by side",
        })
    }
}
pub fn ready(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "md" | "mdown" | "markdown" | "mkd" | "mkdn"
    )
}
pub fn from_file(root: &Path, file: &Path, href: &str) -> Option<(PathBuf, Option<Location>)> {
    let href = href.trim();
    if href.is_empty() || href.len() > 32767 || !file.starts_with(root) {
        return None;
    }
    if let Some(loc) = href.strip_prefix('#') {
        return Some((file.to_path_buf(), Some(Location::parse(loc)?)));
    }
    if Path::new(href).is_absolute()
        || href.starts_with("file:///")
        || href.starts_with(['\\', '/'])
    {
        return links::target(root, href);
    }
    let mut parent = file.parent()?;
    let mut rel = href;
    while let Some((segment, rest)) = rel.split_once(['/', '\\']) {
        if segment == ".." {
            parent = parent.parent()?;
            if !parent.starts_with(root) {
                return None;
            }
        } else if segment != "." {
            break;
        }
        rel = rest;
    }
    if rel.is_empty() || rel.starts_with(['/', '\\']) || Path::new(rel).is_absolute() {
        return None;
    }
    let (path, at) = links::target(parent, rel)?;
    if !path.starts_with(root) {
        return None;
    }
    Some((path, at))
}
pub fn heading(text: &str, fragment: &str) -> Option<Location> {
    let fragment = percent_encoding::percent_decode_str(fragment.strip_prefix('#')?)
        .decode_utf8()
        .ok()?
        .to_lowercase();
    if fragment.is_empty() {
        return None;
    }
    let mut fence = None;
    for (i, line) in text.lines().enumerate() {
        let s = line.trim_start();
        if s.starts_with("~~~") || s.starts_with("```") {
            let ch = s.as_bytes()[0];
            if fence.is_none() {
                fence = Some(ch)
            } else if fence == Some(ch) {
                fence = None
            }
            continue;
        }
        if fence.is_some() {
            continue;
        }
        let title = s.trim_start_matches('#');
        if !(1..=6).contains(&(s.len() - title.len())) || !title.starts_with([' ', '\t']) {
            continue;
        }
        let slug = title
            .trim()
            .trim_end_matches('#')
            .trim_end()
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace() || matches!(c, '-' | '_'))
            .map(|c| if c.is_whitespace() { '-' } else { c })
            .collect::<String>();
        if slug == fragment {
            return Some(Location {
                line: i as u32 + 1,
                column: None,
                end: None,
            });
        }
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readme_links_resolve_within_the_open_project() {
        let root = Path::new(r"D:\repo");
        let doc = root.join("docs/manual.MD");
        assert!(ready(&doc));
        assert!(!ready(Path::new("chapter.md.txt")));
        let (p, l) = from_file(root, &doc, "../src/main.rs#L19-L24").unwrap();
        assert_eq!(p, root.join("src/main.rs"));
        assert_eq!(l, Location::parse("19-24"));
        assert_eq!(
            from_file(root, &doc, "./a%20b.md").unwrap().0,
            root.join("docs/a b.md")
        );
        assert_eq!(from_file(root, &doc, "#L9").unwrap().0, doc);
        for bad in [
            "../../outside.txt",
            "..//file.txt",
            "../%2e%2e/o.txt",
            "D:/outside.md",
            "https://example.org/a.md",
            "mailto:test@example.org",
            r"\\server\test\item",
            "data:text/html,payload",
            "CON",
        ] {
            assert_eq!(from_file(root, &doc, bad), None, "{bad}")
        }
        let sample = "~~~rs\n# Quick start\n~~~\n# Quick start!\nText\n## δ";
        assert_eq!(heading(sample, "#quick-start").unwrap().line, 4);
        assert_eq!(heading(sample, "#%CE%B4").unwrap().line, 6);
        assert_eq!(heading(sample, "#missing"), None);
    }
}
