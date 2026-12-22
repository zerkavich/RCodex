//! Read-only Git inspection. Keep the staged and unstaged snapshots separate.
//! The parser also accepts unified diffs streamed by the Codex server.
use super::*;
use anyhow::Context;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    Message,
    Turn,
    Chat,
    #[default]
    All,
    Staged,
    Unstaged,
    Branch,
}
pub mod compare;
impl Scope {
    pub const ITEMS: [Self; 7] = [
        Self::Message,
        Self::Turn,
        Self::Chat,
        Self::All,
        Self::Staged,
        Self::Unstaged,
        Self::Branch,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Message => "Selected edit",
            Self::Turn => "Last turn",
            Self::Chat => "Изменения в чате",
            Self::All => "All changes",
            Self::Staged => "Staged",
            Self::Unstaged => "Unstaged",
            Self::Branch => "Branch",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Hunk,
    Context,
    Added,
    Removed,
    Notice,
}
#[derive(Debug)]
pub struct Line {
    pub kind: Kind,
    pub left: Option<u32>,
    pub right: Option<u32>,
    pub text: String,
}
#[derive(Default, Debug)]
pub struct File {
    pub path: String,
    pub lines: Vec<Line>,
    pub added: usize,
    pub removed: usize,
    pub flag: &'static str,
}
#[derive(Debug, Default)]
pub struct Patch {
    pub raw: String,
    pub files: Vec<File>,
    pub added: usize,
    pub removed: usize,
}
#[derive(Debug, Default)]
pub struct Review {
    pub actions: std::collections::BTreeMap<String, super::git::Change>,
    pub version: Option<[u8; 32]>,
    pub branch: String,
    pub error: Option<String>,
    pub all: Arc<Patch>,
    pub staged: Arc<Patch>,
    pub working: Arc<Patch>,
}
fn hunk_header(text: &str) -> Option<(u32, u32)> {
    let mut n = text.strip_prefix("@@ ")?.split_ascii_whitespace();
    let parse = |field: &str, sign| {
        field
            .strip_prefix(sign)?
            .split(',')
            .next()?
            .parse::<u32>()
            .ok()
    };
    Some((parse(n.next()?, '-')?, parse(n.next()?, '+')?))
}
fn name(raw: &str) -> String {
    let path = raw.split('\t').next().unwrap_or(raw).trim_matches('"');
    path.strip_prefix("b/")
        .or_else(|| path.strip_prefix("a/"))
        .unwrap_or(path)
        .to_owned()
}
impl Patch {
    pub fn for_message(dir: &str, edits: &crate::model::edits::Set) -> Self {
        use crate::model::edits::Kind as Action;
        let mut patch = Self::default();
        let mut remaining = 65_536;
        for edit in &edits.files {
            let path = edit.label(dir);
            let action = match edit.kind {
                Action::Add => "New",
                Action::Delete => "Deleted",
                Action::Move => "Renamed",
                _ => "",
            };
            let title = path.replace(['\n', '\r', '\t'], " ");
            let mut body = format!(
                "diff --git a/{title} b/{title}\n--- {}\n+++ {}\n",
                if edit.kind == Action::Add {
                    "/dev/null".into()
                } else {
                    format!("a/{title}")
                },
                if edit.kind == Action::Delete {
                    "/dev/null".into()
                } else {
                    format!("b/{title}")
                }
            );
            let hunks = edit.hunks();
            for row in hunks.lines().take(remaining) {
                body.push_str(row);
                body.push('\n')
            }
            let mut parsed = Self::parse(body);
            let mut file = parsed.files.drain(..).next().unwrap_or_default();
            remaining = remaining.saturating_sub(file.lines.len());
            file.path = path;
            file.flag = action;
            if !edit.complete || remaining == 0 || edits.omitted != 0 {
                file.lines.push(Line {
                    kind: Kind::Notice,
                    left: None,
                    right: None,
                    text: "Only part of this edit is shown.".into(),
                })
            }
            patch.added += file.added;
            patch.removed += file.removed;
            patch.files.push(file);
            patch.raw.push_str(&parsed.raw);
        }
        patch
    }

    pub fn for_chat(dir: &str, messages: &[crate::model::Message]) -> Self {
        let mut patch = Self::default();
        let mut by_path: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for msg in messages {
            let Some(edits) = msg.edits.as_deref() else {
                continue;
            };
            if edits.files.is_empty() {
                continue;
            }
            let part = Self::for_message(dir, edits);
            patch.raw.push_str(&part.raw);
            for file in part.files {
                patch.added += file.added;
                patch.removed += file.removed;
                if let Some(&idx) = by_path.get(&file.path) {
                    let dst = &mut patch.files[idx];
                    dst.added += file.added;
                    dst.removed += file.removed;
                    if !file.flag.is_empty() {
                        dst.flag = file.flag;
                    }
                    dst.lines.extend(file.lines);
                } else {
                    let idx = patch.files.len();
                    by_path.insert(file.path.clone(), idx);
                    patch.files.push(file);
                }
            }
        }
        patch
    }
    pub fn parse(raw: String) -> Self {
        let mut patch = Self::default();
        let mut current = None::<File>;
        let mut position = None::<(u32, u32)>;
        for (i, text) in raw.lines().enumerate() {
            if i >= 65_536 {
                if let Some(file) = &mut current {
                    file.lines.push(Line {
                        kind: Kind::Notice,
                        left: None,
                        right: None,
                        text: "Display limited to 65,536 lines.".into(),
                    })
                }
                break;
            }
            if let Some(head) = text.strip_prefix("diff --git ") {
                if let Some(file) = current.take() {
                    patch.files.push(file)
                }
                let label = head
                    .rsplit_once(" b/")
                    .map(|(_, p)| p.to_owned())
                    .unwrap_or_else(|| name(head));
                current = Some(File {
                    path: label,
                    ..Default::default()
                });
                position = None;
                continue;
            }
            let file = current.get_or_insert_with(|| File {
                path: "Changes".into(),
                ..Default::default()
            });
            if let Some((a, b)) = hunk_header(text) {
                position = Some((a, b))
            }
            if position.is_none() {
                if let Some(path) = text.strip_prefix("+++ ") {
                    if path != "/dev/null" {
                        file.path = name(path)
                    }
                    continue;
                }
                if let Some(path) = text.strip_prefix("--- ") {
                    if path != "/dev/null" {
                        file.path = name(path)
                    }
                    continue;
                }
                if text.starts_with("index ") {
                    continue;
                }
                if text.starts_with("new file mode") {
                    file.flag = "New";
                    continue;
                }
                if text.starts_with("deleted file mode") {
                    file.flag = "Deleted";
                    continue;
                }
                if let Some(new) = text.strip_prefix("rename to ") {
                    file.flag = "Renamed";
                    file.path = new.to_owned();
                    continue;
                }
            }
            let mut left = None;
            let mut right = None;
            let kind = if text.starts_with("@@") {
                Kind::Hunk
            } else if let Some((old, new)) = &mut position {
                match text.as_bytes().first() {
                    Some(b'+') => {
                        right = Some(*new);
                        *new = new.saturating_add(1);
                        file.added += 1;
                        patch.added += 1;
                        Kind::Added
                    }
                    Some(b'-') => {
                        left = Some(*old);
                        *old = old.saturating_add(1);
                        file.removed += 1;
                        patch.removed += 1;
                        Kind::Removed
                    }
                    Some(b' ') => {
                        left = Some(*old);
                        right = Some(*new);
                        *old = old.saturating_add(1);
                        *new = new.saturating_add(1);
                        Kind::Context
                    }
                    _ => Kind::Notice,
                }
            } else {
                Kind::Notice
            };
            let text = crate::model::truncate(text, 4000).replace('\t', "    ");
            file.lines.push(Line {
                kind,
                left,
                right,
                text,
            });
        }
        if let Some(file) = current {
            patch.files.push(file)
        }
        patch.raw = raw;
        patch
    }
    fn add_status(&mut self, path: &str, flag: &'static str) {
        if self.files.iter().any(|f| f.path == path) {
            return;
        }
        self.files.push(File {
            path: path.into(),
            flag,
            ..Default::default()
        })
    }
}
fn git(dir: &str, args: &[&str]) -> Result<String> {
    let mut child = hidden("git.exe")
        .args([
            "--no-optional-locks",
            "--no-pager",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.quotePath=false",
            "-C",
            dir,
        ])
        .args(args)
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .context("Git is unavailable")?;
    let mut bytes = vec![];
    let mut reader = child
        .stdout
        .take()
        .context("Cannot read Git output")?
        .take(1_000_000);
    reader.read_to_end(&mut bytes)?;
    drop(reader);
    if bytes.len() >= 1_000_000 {
        let _ = child.kill();
        let last = bytes
            .iter()
            .rposition(|&b| b == b'\n' || b == 0)
            .unwrap_or(0);
        bytes.truncate(last + 1);
        if args.first() == Some(&"diff") {
            bytes.extend_from_slice(b"\nPreview limited to 1 MB\n")
        }
    }
    let status = child.wait()?;
    if !status.success() && bytes.is_empty() {
        bail!("This folder is not an accessible Git repository.")
    }
    Ok(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}
fn diff(dir: &str, mode: &[&str]) -> Result<Patch> {
    let mut args = vec![
        "diff",
        "--no-renames",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--relative",
        "--src-prefix=a/",
        "--dst-prefix=b/",
    ];
    args.extend_from_slice(mode);
    args.extend_from_slice(&["--", "."]);
    git(dir, &args).map(Patch::parse)
}
pub fn snapshot(dir: &str) -> Result<Review> {
    let status = git(
        dir,
        &[
            "status",
            "--porcelain=v1",
            "--branch",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--ignore-submodules=dirty",
            "--",
            ".",
        ],
    )?;
    let prefix = git(dir, &["rev-parse", "--show-prefix"]).unwrap_or_default();
    let mut rows = status.split_terminator('\0');
    let branch = rows
        .next()
        .unwrap_or_default()
        .trim_start_matches("## ")
        .to_owned();
    let mut staged = diff(dir, &["--cached"])?;
    let mut working = diff(dir, &[])?;
    let mut all =
        diff(dir, &["HEAD"]).unwrap_or_else(|_| Patch::parse(staged.raw.clone() + &working.raw));
    let mut actions = std::collections::BTreeMap::new();
    let version = super::git::index_version(dir).ok();
    for _ in 0..4096 {
        let Some(entry) = rows.next() else { break };
        let Some(path) = entry.get(3..) else { continue };
        let Some(path) = path.strip_prefix(prefix.trim_end_matches(['\r', '\n'])) else {
            continue;
        };
        let x = entry.as_bytes()[0];
        let y = entry.as_bytes()[1];
        if matches!(x, b'R' | b'C') || matches!(y, b'R' | b'C') {
            rows.next();
        }
        let change = super::git::status_change(dir, path, x, y);
        let flag = change.kind;
        if !change.conflict && version.is_some() {
            actions.insert(path.to_owned(), change);
        }
        if x != b' ' && x != b'?' {
            staged.add_status(path, flag)
        }
        if y != b' ' {
            working.add_status(path, flag)
        }
        all.add_status(path, flag)
    }
    Ok(Review {
        actions,
        version,
        branch,
        error: None,
        all: Arc::new(all),
        staged: Arc::new(staged),
        working: Arc::new(working),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diff_tracks_both_line_numbers_and_utf8() {
        let raw = "diff --git a/path with spaces.txt b/path with spaces.txt\n--- a/path with spaces.txt\n+++ b/path with spaces.txt\n@@ -5,2 +20,3 @@ fn example\n context\n-old\n+مرحبا\n+++plus\n@@ -10 +26 @@\n-line\n+again\n";
        let patch = Patch::parse(raw.into());
        assert_eq!((patch.added, patch.removed), (3, 2));
        let f = &patch.files[0];
        assert_eq!(f.path, "path with spaces.txt");
        assert_eq!((f.lines[1].left, f.lines[1].right), (Some(5), Some(20)));
        assert_eq!(f.lines[3].right, Some(21));
        assert_eq!(f.lines[4].kind, Kind::Added);
        assert_eq!(f.lines.last().unwrap().right, Some(26))
    }
    #[test]
    fn reads_staged_unstaged_and_untracked_without_a_commit() {
        let root =
            Path::new(r"D:\CodexRust\work").join(format!("git-check-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let dir = root.to_str().unwrap();
        git(dir, &["init", "-q", "-b", "qa"]).unwrap();
        fs::write(root.join("new file.txt"), "initial\n").unwrap();
        git(
            dir,
            &["-c", "core.hooksPath=NUL", "add", "--", "new file.txt"],
        )
        .unwrap();
        fs::write(root.join("new file.txt"), "edited\n").unwrap();
        fs::write(root.join("ملاحظة.txt"), "only on disk\n").unwrap();
        let r = snapshot(dir).unwrap();
        assert!(r.branch.contains("qa"));
        assert!(r.staged.raw.contains("+initial"));
        assert!(r.working.raw.contains("-initial") && r.working.raw.contains("+edited"));
        assert!(
            r.working
                .files
                .iter()
                .any(|f| f.path == "ملاحظة.txt" && f.flag == "Untracked")
        );
        assert!(!r.staged.files.iter().any(|f| f.path == "ملاحظة.txt"));
        assert!(!r.all.raw.contains("only on disk"));
        let canonical = root.canonicalize().unwrap();
        assert_eq!(
            canonical.parent().unwrap(),
            Path::new(r"D:\CodexRust\work").canonicalize().unwrap()
        );
        assert!(
            canonical
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("git-check-")
        );
        fs::remove_dir_all(canonical).unwrap()
    }

    #[test]
    fn for_chat_aggregates_edits_across_messages() {
        use crate::model::{Message, Role, edits::{Edit, Kind as EditKind, Set}};
        use std::sync::Arc;
        let mut m1 = Message::new("1", Role::Tool, "edit 1");
        m1.edits = Some(Arc::new(Set {
            files: vec![Edit {
                path: "src/main.rs".into(),
                destination: String::new(),
                kind: EditKind::Update,
                added: 1,
                removed: 1,
                content: "@@ -1,1 +1,1 @@\n-old\n+new\n".into(),
                complete: true,
            }],
            added: 1,
            removed: 1,
            omitted: 0,
        }));
        let mut m2 = Message::new("2", Role::Tool, "edit 2");
        m2.edits = Some(Arc::new(Set {
            files: vec![Edit {
                path: "src/lib.rs".into(),
                destination: String::new(),
                kind: EditKind::Add,
                added: 1,
                removed: 0,
                content: "pub fn ok() {}\n".into(),
                complete: true,
            }],
            added: 1,
            removed: 0,
            omitted: 0,
        }));
        let patch = Patch::for_chat("", &[m1, m2]);
        assert_eq!(patch.files.len(), 2);
        assert_eq!(patch.added, 2);
        assert_eq!(patch.removed, 1);
    }
}
