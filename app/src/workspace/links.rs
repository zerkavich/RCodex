//! Parse chat file references without invoking the Windows URL handler. Local
//! jumps always go through the same checked document reader as the Files pane.
use std::{
    ops::Range,
    path::{Component, Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Location {
    pub line: u32,
    pub column: Option<u32>,
    pub end: Option<u32>,
}
fn natural(v: &str) -> Option<u32> {
    if !v.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    v.parse::<u32>().ok().filter(|&x| x > 0)
}
impl Location {
    /// Human-facing positions are one-based. Accept GitHub-style fragments,
    /// editor line:column syntax and line ranges.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s
            .trim()
            .trim_start_matches('#')
            .trim_start_matches(['l', 'L', ':']);
        if let Some((a, b)) = s.split_once('-') {
            let line = natural(a)?;
            return Some(Self {
                line,
                end: Some(natural(b.trim_start_matches(['l', 'L']))?.max(line)),
                column: None,
            });
        }
        let (line, column) = if let Some((a, b)) = s.split_once(['C', 'c', ':', ',']) {
            (natural(a)?, Some(natural(b.trim())?))
        } else {
            (natural(s)?, None)
        };
        Some(Self {
            line,
            column,
            end: None,
        })
    }
    pub fn range(self, text: &str) -> Range<usize> {
        let mut start = 0;
        let mut stop = text.len();
        for (row, (pos, _)) in (1..).zip(text.match_indices('\n')) {
            if row >= self.end.unwrap_or(self.line) {
                stop = pos;
                break;
            }
            if row < self.line {
                start = pos + 1
            }
        }
        if let Some(col) = self.column {
            let line = &text[start..stop];
            let i = line
                .char_indices()
                .nth(col.saturating_sub(1) as usize)
                .map_or(stop, |(i, _)| i + start);
            i..i
        } else {
            start..stop
        }
    }
}
pub fn target(root: &Path, href: &str) -> Option<(PathBuf, Option<Location>)> {
    let href = href.trim();
    if href.len() > 32767 || href.is_empty() {
        return None;
    }
    let (path, fragment) = href
        .split_once('#')
        .map_or((href, None), |(a, b)| (a, Location::parse(b)));
    let path = path.strip_prefix("file:///").unwrap_or(path);
    let decoded = percent_encoding::percent_decode_str(path)
        .decode_utf8()
        .ok()?;
    let mut path = decoded.as_ref();
    if let Some(s) = path.strip_prefix('/')
        && s.as_bytes().get(1) == Some(&b':')
    {
        path = s
    }
    let mut loc = fragment;
    if let Some((left, end)) = path.rsplit_once(':')
        && let Some(n) = natural(end)
    {
        if let Some((a, line)) = left.rsplit_once(':')
            && let Some(line) = natural(line)
        {
            loc = Some(Location {
                line,
                column: Some(n),
                end: None,
            });
            path = a
        } else {
            loc = Some(Location {
                line: n,
                column: None,
                end: None,
            });
            path = left
        }
    }
    if path.is_empty() || path.starts_with(['/', '\\']) || path.chars().any(char::is_control) {
        return None;
    }
    let clean = path.replace('/', r"\");
    let path = Path::new(&clean);
    let clean = if path.is_absolute() {
        let root = root
            .to_str()?
            .trim_start_matches(r"\\?\")
            .replace('/', r"\");
        let prefix = format!("{}\\", root.trim_end_matches('\\'));
        if !clean.get(..prefix.len())?.eq_ignore_ascii_case(&prefix) {
            return None;
        }
        &clean[prefix.len()..]
    } else {
        &clean
    };
    if clean.is_empty() || clean.contains([':', '?', '*', '"', '<', '>', '|']) {
        return None;
    }
    let mut dest = root.to_path_buf();
    for piece in Path::new(clean).components() {
        match piece {
            Component::CurDir => continue,
            Component::Normal(s) => {
                let raw = s.to_str()?;
                if raw.ends_with(['.', ' ']) {
                    return None;
                }
                let base = raw.split('.').next()?.trim_end().to_uppercase();
                if matches!(
                    base.as_str(),
                    "AUX" | "PRN" | "CON" | "NUL" | "CONIN$" | "CONOUT$"
                ) || ((base.starts_with("COM") || base.starts_with("LPT"))
                    && base.len() == 4
                    && base.as_bytes()[3].is_ascii_digit())
                {
                    return None;
                }
                dest.push(s)
            }
            _ => return None,
        }
    }
    Some((dest, loc))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links_map_to_local_file_and_source_range() {
        let root = Path::new(r"D:\Workspace");
        for href in [
            "file:///D:/Workspace/foo%20bar.rs#L3C2",
            "/D:/Workspace/foo%20bar.rs:3:2",
            r"d:\workspace\foo bar.rs:3:2",
            "./foo%20bar.rs#L3:2",
        ] {
            let (path, loc) = target(root, href).unwrap();
            assert_eq!(path, root.join("foo bar.rs"));
            assert_eq!(loc, Location::parse("3:2"))
        }
        for href in [
            "file://server/f/x",
            "https://example.com",
            "../outside.txt",
            "%2e%2e/file",
            "%5C%5Cserver/x",
            "D:/workspace2/file",
            r"C:\file",
            r"\\.\NUL",
            "entry.txt:data",
            "NUL.txt",
            "./COM1",
            "about:blank",
            "javascript:alert(1)",
            "./dir/%00",
        ] {
            assert_eq!(target(root, href), None, "{href}")
        }
    }
    #[test]
    fn jump_uses_utf8_boundaries_for_selection() {
        let text = "abc\nمثال🦀\nlast";
        assert_eq!(&text[Location::parse("2").unwrap().range(text)], "مثال🦀");
        assert_eq!(
            &text[Location::parse("L1-L2").unwrap().range(text)],
            "abc\nمثال🦀"
        );
        assert_eq!(Location::parse("2:2").unwrap().range(text), 6..6);
        assert_eq!(
            Location::parse("999:500").unwrap().range(text),
            text.len()..text.len()
        );
        for invalid in ["", ":", "0", "foo", "-2", "2:0", "1e9"] {
            assert!(Location::parse(invalid).is_none())
        }
    }
}
