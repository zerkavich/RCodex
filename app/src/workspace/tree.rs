//! Local folder and name filtering. Only entry names are searched.
use super::*;
use std::{
    os::windows::fs::MetadataExt,
    sync::atomic::{AtomicBool, Ordering},
};

pub fn include(path: &Path) -> bool {
    let Some(name) = path.file_name() else {
        return true;
    };
    if name.eq_ignore_ascii_case(".git") {
        return false;
    }
    path.symlink_metadata()
        .is_ok_and(|m| m.file_attributes() & 0x400 == 0 && (m.is_dir() || m.is_file()))
}

#[derive(Default)]
pub struct Matches {
    pub entries: Vec<Entry>,
    pub limited: bool,
}
fn score(relative: &str, name: &str, query: &str) -> Option<usize> {
    let title = name.to_lowercase();
    if title == query {
        return Some(0);
    }
    if title.starts_with(query) {
        return Some(1);
    }
    if title.contains(query) {
        return Some(2);
    }
    let path = relative.to_lowercase().replace('\\', "/");
    if path.contains(query) {
        return Some(3);
    }
    let mut chars = path.chars();
    if query
        .chars()
        .filter(|c| !c.is_whitespace())
        .all(|q| chars.any(|c| c == q))
    {
        Some(4)
    } else {
        None
    }
}

pub fn search(root: &Path, dir: &Path, query: &str, stop: &AtomicBool) -> Result<Matches> {
    let base = dir.canonicalize()?;
    if !base.starts_with(root.canonicalize()?) || !base.is_dir() {
        bail!("This folder is outside the project.")
    }
    let mut hits = vec![];
    let mut limited = false;
    let q = query.trim().to_lowercase().replace('\\', "/");
    if q.is_empty() {
        return Ok(Matches::default());
    }
    let walk = ignore::WalkBuilder::new(&base)
        .hidden(false)
        .follow_links(false)
        .max_depth(Some(32))
        .parents(false)
        .git_global(false)
        .require_git(false)
        .filter_entry(|e| e.depth() == 0 || include(e.path()))
        .build();
    for (i, entry) in walk.enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Ok(Matches::default());
        }
        if i >= 60000 {
            limited = true;
            break;
        }
        let Ok(entry) = entry else { continue };
        if entry.depth() == 0 {
            continue;
        }
        let part = entry.path().strip_prefix(&base)?;
        let name = entry.file_name().to_string_lossy().to_string();
        let relative = part.to_string_lossy();
        let Some(rank) = score(&relative, &name, &q) else {
            continue;
        };
        let dir_entry = entry.file_type().is_some_and(|t| t.is_dir());
        hits.push((
            rank,
            relative.len(),
            relative.to_lowercase(),
            Entry {
                dir: dir_entry,
                path: dir.join(part),
                name,
            },
        ));
        if hits.len() >= 8192 {
            limited = true;
            break;
        }
    }
    hits.sort_unstable_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    limited |= hits.len() > 250;
    Ok(Matches {
        entries: hits.into_iter().take(250).map(|v| v.3).collect(),
        limited,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tree_filter_is_cancellable_scoped_and_respects_ignored_paths() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        for folder in ["app", ".git", "target", "docs"] {
            fs::create_dir(root.join(folder)).unwrap()
        }
        for file in [
            "app/مجلد.rs",
            "docs/other.rs",
            "app/main.rs",
            "target/main.rs",
            ".git/main.rs",
        ] {
            fs::write(root.join(file), "unmatched content").unwrap()
        }
        fs::write(root.join(".gitignore"), "target/\n").unwrap();
        let stop = AtomicBool::new(false);
        let find = |q| search(root, root, q, &stop).unwrap().entries;
        assert_eq!(find("mnr")[0].name, "main.rs");
        assert_eq!(find("main").len(), 1);
        assert_eq!(find("app/مجلد").len(), 1);
        assert!(find("unmatched").is_empty());
        assert!(
            search(root, &root.join("docs"), "main", &stop)
                .unwrap()
                .entries
                .is_empty()
        );
        stop.store(true, Ordering::Relaxed);
        assert!(find("main").is_empty());
    }
}
