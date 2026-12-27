//! File links in completed answers. Building a card never touches the file
//! system. Only the action the user chooses can read or copy an actual file.
use super::links;
use anyhow::{Context, Result, bail, ensure};
use markdown::{ParseOptions, mdast::Node};
use std::{
    collections::HashSet,
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::Storage::FileSystem::{CopyFileW, FILE_ATTRIBUTE_REPARSE_POINT},
    core::HSTRING,
};

const MAX: usize = 48;
pub fn file_links(body: &str) -> Vec<String> {
    if body.len() > 64 * 1024
        || !body.contains("](")
        || body
            .bytes()
            .filter(|b| matches!(b, b'>' | b'['))
            .take(512)
            .count()
            >= 512
    {
        return vec![];
    }
    let Ok(tree) = markdown::to_mdast(body, &ParseOptions::default()) else {
        return vec![];
    };
    let mut stack = vec![&tree];
    let mut links = vec![];
    while let Some(node) = stack.pop() {
        let href = match node {
            Node::Link(link) => &link.url,
            Node::Image(image) => &image.url,
            _ => {
                if let Some(children) = node.children() {
                    stack.extend(children.iter().rev())
                }
                continue;
            }
        };
        if href.is_empty()
            || href.len() > 4096
            || href.starts_with('#')
            || href.contains("://") && !href.starts_with("file:///")
        {
            continue;
        }
        // Source-line references belong inline. The card is for entire files.
        if href.contains('#') || href.contains('?') {
            continue;
        }
        links.push(href.clone());
        if links.len() >= MAX {
            break;
        }
    }
    links
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileLink {
    pub href: String,
    pub path: PathBuf,
    pub name: String,
    pub kind: &'static str,
    pub icon: &'static str,
    pub preview: bool,
}
fn classify(ext: &str) -> Option<(&'static str, &'static str, bool)> {
    Some(match ext {
        "md" | "markdown" | "mdown" => ("Markdown", "file-text", true),
        "txt" | "log" | "tex" => ("Text document", "file-text", true),
        "csv" | "tsv" => ("Delimited text", "file-spreadsheet", true),
        "json" | "jsonl" | "xml" | "yaml" | "yml" | "toml" => ("Data file", "file-code", true),
        "htm" | "html" | "css" | "svg" => ("Web source", "file-code", true),
        "rs" | "js" | "ts" | "tsx" | "jsx" | "go" | "java" | "cs" | "cpp" | "h" | "swift"
        | "py" | "rb" | "c" | "kt" | "sql" => ("Source code", "file-code", true),
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" => ("Image", "file-image", true),
        "pdf" => ("PDF document", "file-text", false),
        "docx" | "odt" | "rtf" => ("Document", "file-text", false),
        "pptx" | "odp" => ("Presentation", "presentation", false),
        "xlsx" | "ods" => ("Spreadsheet", "file-spreadsheet", false),
        "webm" | "mp4" | "mov" | "mkv" | "avi" => ("Video", "file-video-camera", false),
        "wav" | "mp3" | "ogg" | "flac" | "m4a" => ("Audio", "file-music", false),
        "zip" | "gz" | "7z" | "tar" | "rar" => ("Archive file", "file-archive", false),
        _ => return None,
    })
}
pub fn cards(root: &Path, raw: &[String]) -> Vec<FileLink> {
    let mut seen = HashSet::new();
    raw.iter()
        .filter_map(|href| {
            let (path, loc) = links::target(root, href)?;
            let rel = path.strip_prefix(root).ok()?;
            if !root.is_absolute() || loc.is_some() || rel.as_os_str().is_empty() {
                return None;
            }
            for component in rel.iter() {
                let part = component.to_str()?;
                if part.starts_with('.')
                    || part
                        .chars()
                        .any(|c| matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
                    || super::document::new_name(part).is_err()
                {
                    return None;
                }
            }
            let name = path.file_name()?.to_str()?.to_owned();
            let (kind, icon, preview) =
                classify(&path.extension()?.to_str()?.to_ascii_lowercase())?;
            if !seen.insert(path.to_str()?.to_lowercase()) {
                return None;
            }
            Some(FileLink {
                href: href.clone(),
                path,
                name,
                kind,
                icon,
                preview,
            })
        })
        .collect()
}
pub fn visible(total: usize, expanded: bool) -> usize {
    if expanded || total <= 4 { total } else { 3 }
}

impl FileLink {
    /// Recheck the full path after a menu selection. The card represents a
    /// local file, never a shortcut or a jump into another directory tree.
    pub fn checked(&self, root: &Path) -> Result<PathBuf> {
        let rel = self
            .path
            .strip_prefix(root)
            .context("This link belongs to another project.")?;
        let mut walk = root.to_owned();
        for part in rel {
            walk.push(part);
            let m = fs::symlink_metadata(&walk)
                .context("This file no longer exists in the project.")?;
            ensure!(
                m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0,
                "Open linked files from the Files panel."
            );
        }
        let actual = self.path.canonicalize()?;
        ensure!(
            actual.starts_with(root.canonicalize()?) && actual.is_file(),
            "Choose an existing file in the current project."
        );
        Ok(actual)
    }
    pub fn save_copy(&self, root: &Path, dest: &Path) -> Result<PathBuf> {
        let path = self.checked(root)?;
        fs::create_dir_all(dest)?;
        let stat = fs::symlink_metadata(dest)?;
        ensure!(
            stat.is_dir() && stat.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0,
            "The downloads folder is not a local directory."
        );
        let actual = dest.canonicalize()?;
        let stem = path
            .file_stem()
            .and_then(|x| x.to_str())
            .context("Missing file name.")?;
        let ext = path
            .extension()
            .and_then(|x| x.to_str())
            .context("Missing file type.")?;
        for index in 0..1000 {
            let name = if index == 0 {
                self.name.clone()
            } else {
                format!("{stem} ({index}).{ext}")
            };
            super::document::new_name(&name)?;
            let to = actual.join(&name);
            // CopyFileW preserves Windows file metadata. TRUE makes a collision
            // a failure even if another transfer finishes between attempts.
            let copy = unsafe {
                CopyFileW(
                    &HSTRING::from(path.as_path()),
                    &HSTRING::from(to.as_path()),
                    true,
                )
            };
            match copy {
                Ok(()) => return Ok(dest.join(name)),
                Err(e) if [0x80070050u32, 0x800700b7u32].contains(&(e.code().0 as u32)) => continue,
                Err(e) => return Err(e).context("Couldn’t save a copy to Downloads."),
            }
        }
        bail!("Too many files with this name in Downloads.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_only_explicit_document_links_and_respects_projection() {
        let root = Path::new(r"D:\project");
        let text = r#"[Docs](file:///D:/project/Guide%20today.md) [Repeated](guide%20today.md)
[One line](src/foo.rs#L2) [More lines](foo.rs:3:4) [Path](../x.txt) ![A](images/one.png)
[Other](D:/outside/File.pdf) [Site](https://example.org/a.pdf)
[Hidden](.env.json) [Directory](.git/HEAD.txt) [Shortcut](bad.lnk)
[Right](./stats.xlsx) [Alias](NUL.txt) [Wrong](x%3Astream.pdf)
`[literal](code.txt)`
```text
[example](never.md)
```"#;
        let list = cards(root, &file_links(text));
        assert_eq!(
            list.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
            ["Guide today.md", "one.png", "stats.xlsx"]
        );
        assert!(list[0].preview && !list[2].preview);
        assert_eq!(visible(4, false), 4);
        assert_eq!(visible(5, false), 3);
        assert_eq!(visible(6, true), 6);
        assert!(cards(root, &file_links("[Misleading](foo%E2%80%AE.txt)")).is_empty());
    }
    #[test]
    fn download_copy_is_explicit_confined_and_keeps_earlier_versions() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("chat");
        let dest = folder.path().join("results");
        fs::create_dir(&root).unwrap();
        let f = cards(&root, &file_links("[Answer](demo.png)"))
            .pop()
            .unwrap();
        assert!(f.checked(&root).is_err() && !dest.exists());
        fs::write(root.join("demo.png"), [137, 80, 78, 71]).unwrap();
        assert!(f.save_copy(&dest, &dest).is_err());
        let p = f.save_copy(&root, &dest).unwrap();
        fs::write(root.join("demo.png"), [65, 66]).unwrap();
        let q = f.save_copy(&root, &dest).unwrap();
        assert_eq!(q, dest.join("demo (1).png"));
        assert_eq!(fs::read(&p).unwrap(), [137, 80, 78, 71]);
        assert_eq!(fs::read(&q).unwrap(), [65, 66]);
        let outside = folder.path().join("other.md");
        fs::write(&outside, "other").unwrap();
        let other = cards(&root, &file_links("[Outside](other.md)"))
            .pop()
            .unwrap();
        if std::os::windows::fs::symlink_file(&outside, &other.path).is_ok() {
            assert!(other.save_copy(&root, &dest).is_err());
            assert!(!dest.join("other.md").exists());
        }
    }
    #[test]
    fn long_or_deep_markdown_and_unrelated_protocols_stay_inline() {
        assert!(file_links(&format!("{} [Link](x.md)", ">".repeat(900))).is_empty());
        assert!(file_links(&format!("{} [Link](x.md)", "🦀".repeat(18_000))).is_empty());
        assert!(
            file_links("[App](codex://threads/uuid) [Net](https://example.org/index.md)")
                .is_empty()
        );
    }
}
