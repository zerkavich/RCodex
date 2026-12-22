//! Parse chat file references without invoking the Windows URL handler. Local
//! jumps always go through the same checked document reader as the Files pane.
use std::{
    ops::Range,
    path::{Component, Path, PathBuf, Prefix},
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
fn reference(href: &str) -> Option<(String, Option<Location>)> {
    let href = unquote(href.trim());
    if href.len() > 32767 || href.is_empty() {
        return None;
    }
    let (path, fragment) = href
        .split_once('#')
        .map_or((href, None), |(a, b)| (a, Location::parse(b)));
    let path = unquote(path.trim());
    let path = path.strip_prefix("file:///").unwrap_or(path);
    let decoded = percent_encoding::percent_decode_str(path)
        .decode_utf8()
        .ok()?;
    let mut path = unquote(decoded.trim());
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
    Some((path.replace('/', r"\"), loc))
}

fn unquote(mut text: &str) -> &str {
    while let Some(inner) = [('<', '>'), ('"', '"'), ('\'', '\'')]
        .into_iter()
        .find_map(|(left, right)| text.strip_prefix(left)?.strip_suffix(right))
    {
        text = inner.trim();
    }
    text
}

pub fn target(root: &Path, href: &str) -> Option<(PathBuf, Option<Location>)> {
    let (clean, loc) = reference(href)?;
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

pub fn preview_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png"
                    | "jpg"
                    | "jpeg"
                    | "gif"
                    | "bmp"
                    | "webp"
                    | "txt"
                    | "md"
                    | "log"
                    | "json"
                    | "jsonl"
                    | "csv"
                    | "tsv"
                    | "toml"
                    | "yaml"
                    | "yml"
                    | "xml"
                    | "ini"
                    | "rs"
                    | "py"
                    | "ps1"
                    | "diff"
                    | "patch"
                    | "c"
                    | "h"
                    | "cc"
                    | "cpp"
                    | "hpp"
            )
        })
}

pub fn absolute_preview(href: &str) -> Option<(PathBuf, Option<Location>)> {
    let (path, loc) = reference(href)?;
    let path = PathBuf::from(path);
    let _ = disk_components(&path)?;
    Some((path, loc))
}

pub fn relative_preview(root: &Path, href: &str) -> Option<(PathBuf, Option<Location>)> {
    let (path, _) = reference(href)?;
    if path.contains(':') {
        return None;
    }
    let normal = root.to_str()?;
    let root = Path::new(normal.strip_prefix(r"\\?\").unwrap_or(normal));
    let (path, loc) = target(root, href)?;
    disk_components(&path)?;
    Some((path, loc))
}

fn disk_components(path: &Path) -> Option<(u8, Vec<&str>)> {
    let mut components = path.components();
    let Component::Prefix(prefix) = components.next()? else {
        return None;
    };
    let Prefix::Disk(disk) = prefix.kind() else {
        return None;
    };
    if components.next()? != Component::RootDir {
        return None;
    }
    let tail = path.to_str()?.get(3..)?.trim_end_matches(['/', '\\']);
    if tail.is_empty() {
        return Some((disk, Vec::new()));
    }
    let names = tail
        .split(['/', '\\'])
        .map(|name| super::document::new_name(name).ok().map(|_| name))
        .collect::<Option<Vec<_>>>()?;
    Some((disk, names))
}

pub fn open_local_preview(path: &Path) -> anyhow::Result<std::fs::File> {
    anyhow::ensure!(preview_path(path), "Unsupported preview format");
    open_referenced_file(path)
}

pub fn open_referenced_file(path: &Path) -> anyhow::Result<std::fs::File> {
    let file = open_local_target(path, true)?;
    anyhow::ensure!(file.metadata()?.is_file(), "Select a regular file");
    Ok(file)
}

fn open_local_target(path: &Path, read: bool) -> anyhow::Result<std::fs::File> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use windows::{
        Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
            FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW,
        },
        core::{HSTRING, PCWSTR},
    };
    let (disk, names) = disk_components(path)
        .ok_or_else(|| anyhow::anyhow!("Invalid local path"))?;
    let root = format!("{}:\\", char::from(disk));
    let wide = HSTRING::from(&root);
    let kind = unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) };
    anyhow::ensure!(matches!(kind, 2 | 3 | 5 | 6), "Local disk required");
    let mut path = PathBuf::from(root);
    if names.is_empty() {
        return Ok(std::fs::OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES.0)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(path)?);
    }
    // Hold directory handles without write/delete sharing throughout the walk.
    let mut parents = Vec::new();
    for (i, name) in names.iter().enumerate() {
        path.push(name);
        let last = i + 1 == names.len();
        let mut opts = std::fs::OpenOptions::new();
        opts.read(true)
            .share_mode(FILE_SHARE_READ.0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0);
        if last {
            opts.share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0);
        }
        if !last || !read {
            opts.access_mode(FILE_READ_ATTRIBUTES.0);
        }
        let file = opts.open(&path)?;
        let meta = file.metadata()?;
        anyhow::ensure!(
            meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0,
            "Reparse points are unavailable for chat previews"
        );
        if last {
            return Ok(file);
        }
        anyhow::ensure!(meta.is_dir(), "Invalid parent directory");
        parents.push(file);
    }
    anyhow::bail!("Select a regular file")
}

pub fn reveal_local_target(path: &Path) -> anyhow::Result<bool> {
    use std::os::windows::process::CommandExt;
    let is_executable = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe"));
    let file = open_local_target(path, false)?;
    if !file.metadata()?.is_dir() && !is_executable {
        return Ok(false);
    }
    let path = path.to_str().ok_or_else(|| anyhow::anyhow!("Invalid local path"))?;
    let explorer = PathBuf::from(std::env::var_os("SystemRoot").ok_or_else(|| anyhow::anyhow!("Windows directory missing"))?)
        .join("explorer.exe");
    let mut command = crate::transport::hidden(explorer);
    let selection = path.trim_end_matches('\\');
    if selection.ends_with(':') {
        command.arg(path);
    } else {
        command.raw_arg(format!("/select,\"{selection}\""));
    }
    command.spawn()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absolute_chat_previews_allow_only_regular_disk_paths_and_safe_formats() {
        let (path, loc) = absolute_preview("file:///D:/Other/a%20b.json#L2").unwrap();
        assert_eq!(path, Path::new(r"D:\Other\a b.json"));
        assert_eq!(loc, Location::parse("2"));
        for href in [
            r"\\host\share\file.png",
            r"\\?\D:\file.png",
            r"\\.\D:\file.png",
            "D:/a/../file.png",
            "D:/a/%2e/file.png",
            "D:/a/CON.txt",
            "D:/COM¹/a.txt",
            "D:/a.txt:secret",
            "a.png",
        ] {
            assert!(absolute_preview(href).is_none(), "{href}");
        }
        assert_eq!(
            absolute_preview(r#"<"D:/CodexRust/Codex%20Rust.exe">"#).unwrap().0,
            Path::new(r"D:\CodexRust\Codex Rust.exe")
        );
        assert!(preview_path(Path::new("x.ps1")));
        for unsafe_ext in ["x.exe", "x.cmd", "x.bat"] {
            assert!(absolute_preview(&format!("D:/{unsafe_ext}")).is_some());
            assert!(!preview_path(Path::new(unsafe_ext)));
        }
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("test.json");
        std::fs::write(&path, b"{}").unwrap();
        assert!(open_local_preview(&path).is_ok());
        assert!(open_local_preview(&temp.path().join("missing.json")).is_err());
    }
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
