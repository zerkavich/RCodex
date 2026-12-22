//! Isolated Git worktree lifecycle: creation outside the main repo tree,
//! fast metadata detection for UI badges, safe merge-back (--no-ff with abort
//! on conflict), and safe removal (refusing dirty worktrees, no force flags).
use super::*;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeInfo {
    pub path: String,
    pub main_repo: String,
    pub branch: String,
    pub is_linked: bool,
    pub dirty_count: usize,
    pub base_branch: Option<String>,
    pub main_dirty_count: usize,
}

pub fn sanitize_slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(32));
    let mut last_dash = false;
    for ch in raw.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 32 {
            break;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "wt".into()
    } else {
        out
    }
}

pub fn make_branch_and_path(
    data_root: &Path,
    repo_path: &str,
    label: &str,
    short_id: &str,
) -> (String, PathBuf) {
    let repo_name = Path::new(repo_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("repo");
    let repo_slug = sanitize_slug(repo_name);
    let label_slug = sanitize_slug(label);
    let id_slug = {
        let s = sanitize_slug(short_id);
        let cut: String = s.chars().take(8).collect();
        let trimmed = cut.trim_end_matches('-');
        if trimmed.is_empty() {
            "01".to_owned()
        } else {
            trimmed.to_owned()
        }
    };
    let name = format!("{label_slug}-{id_slug}");
    let branch = format!("codex/{name}");
    let wt_path = data_root.join("worktrees").join(repo_slug).join(name);
    (branch, wt_path)
}

fn norm_path(p: &str) -> String {
    let s = p.trim_start_matches(r"\\?\").replace('/', "\\");
    let trimmed = s.trim_end_matches('\\');
    if cfg!(windows) {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_owned()
    }
}

fn same_path(a: &str, b: &str) -> bool {
    !a.is_empty() && norm_path(a) == norm_path(b)
}

fn clean_path(p: &str) -> String {
    p.trim_start_matches(r"\\?\").to_owned()
}

/// Fast zero-subprocess check: a linked Git worktree has a `.git` file
/// containing `gitdir: ...`, whereas a normal repository has a `.git` directory.
/// Returns `Some(branch_or_detached)` if `dir` is a linked worktree root.
pub fn linked_worktree_badge(dir: &str) -> Option<String> {
    if dir.is_empty() {
        return None;
    }
    let dot_git = Path::new(dir).join(".git");
    if !dot_git.is_file() {
        return None;
    }
    let content = fs::read_to_string(&dot_git).ok()?;
    let gitdir_raw = content
        .lines()
        .find_map(|l| l.strip_prefix("gitdir:").map(str::trim))?;
    let gitdir = {
        let p = Path::new(gitdir_raw);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            Path::new(dir).join(p)
        }
    };
    let head_text = fs::read_to_string(gitdir.join("HEAD")).ok()?;
    let head_line = head_text.trim();
    if let Some(branch) = head_line.strip_prefix("refs/heads/") {
        return Some(branch.to_owned());
    }
    if let Some(ref_name) = head_line.strip_prefix("ref: refs/heads/") {
        return Some(ref_name.to_owned());
    }
    let short: String = head_line.chars().take(7).collect();
    if short.is_empty() {
        Some("worktree".into())
    } else {
        Some(short)
    }
}

fn status_count(dir: &str) -> Result<usize> {
    let raw = run(dir, &["status", "--porcelain=v1", "-z"])?;
    if raw.is_empty() {
        return Ok(0);
    }
    let mut count = 0usize;
    let mut parts = raw.split('\0');
    while let Some(entry) = parts.next() {
        if entry.len() < 3 {
            continue;
        }
        let bytes = entry.as_bytes();
        // Renames/copies emit an extra NUL-separated origin path.
        if bytes[0] == b'R' || bytes[0] == b'C' {
            let _ = parts.next();
        }
        count += 1;
    }
    Ok(count)
}

fn main_repo_root(dir: &str) -> Result<String> {
    let out = run(dir, &["worktree", "list", "--porcelain"])?;
    out.lines()
        .find_map(|line| line.strip_prefix("worktree ").map(clean_path))
        .context("Не удалось определить основной репозиторий для worktree.")
}

pub fn inspect(dir: &str) -> Result<WorktreeInfo> {
    let wt_root = clean_path(&trim(
        run(dir, &["rev-parse", "--show-toplevel"])
            .context("Папка не является Git-репозиторием.")?,
    ));
    let main_repo = main_repo_root(&wt_root)?;
    let is_linked = !same_path(&main_repo, &wt_root);
    let branch = checkout::current(&wt_root).unwrap_or_default();
    let dirty_count = status_count(&wt_root)?;
    let (base_branch, main_dirty_count) = if is_linked {
        (checkout::current(&main_repo), status_count(&main_repo)?)
    } else {
        (None, dirty_count)
    };
    Ok(WorktreeInfo {
        path: wt_root,
        main_repo,
        branch,
        is_linked,
        dirty_count,
        base_branch,
        main_dirty_count,
    })
}

pub fn create(
    repo_dir: &str,
    data_root: &Path,
    label: &str,
    short_id: &str,
) -> Result<WorktreeInfo> {
    let top = clean_path(&trim(
        run(repo_dir, &["rev-parse", "--show-toplevel"])
            .context("Папка не является Git-репозиторием.")?,
    ));
    let main_repo = main_repo_root(&top)?;
    ensure!(
        head(&main_repo).is_some(),
        "В репозитории ещё нет коммитов. Создайте первый коммит перед запуском worktree."
    );
    let (branch, wt_path) = make_branch_and_path(data_root, &main_repo, label, short_id);
    ensure!(
        !wt_path.exists(),
        "Директория worktree уже существует: {}",
        wt_path.display()
    );
    if let Some(parent) = wt_path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Не удалось создать папку {}", parent.display()))?;
    }
    let wt_str = wt_path
        .to_str()
        .context("Путь worktree содержит некорректные символы UTF-8.")?;
    run(&main_repo, &["worktree", "add", "-b", &branch, wt_str, "HEAD"])
        .context("Не удалось создать Git worktree.")?;
    inspect(wt_str)
}

pub fn merge_into_base(worktree_dir: &str) -> Result<String> {
    let info = inspect(worktree_dir)?;
    ensure!(info.is_linked, "Эта папка не является изолированным worktree.");
    ensure!(
        !info.branch.is_empty(),
        "Нельзя перенести изменения из detached HEAD. Сначала создайте ветку в worktree."
    );
    ensure!(
        info.dirty_count == 0,
        "В worktree есть незакоммиченные изменения ({}). Закоммитьте их перед слиянием.",
        info.dirty_count
    );
    let base = info
        .base_branch
        .context("Базовый репозиторий в detached HEAD. Переключите его на ветку перед слиянием.")?;
    ensure!(
        info.main_dirty_count == 0,
        "Базовый репозиторий содержит незакоммиченные изменения ({}). Сначала закоммитьте или очистите их.",
        info.main_dirty_count
    );
    match run(
        &info.main_repo,
        &["merge", "--no-ff", "--no-edit", &info.branch],
    ) {
        Ok(_) => Ok(format!(
            "Ветка «{}» перенесена в «{}» (merge --no-ff).",
            info.branch, base
        )),
        Err(err) => {
            let _ = run(&info.main_repo, &["merge", "--abort"]);
            bail!(
                "Конфликт при слиянии «{}» в «{}». Слияние отменено, базовое репо не изменено. ({})",
                info.branch,
                base,
                err
            )
        }
    }
}

pub fn remove(worktree_dir: &str, delete_branch: bool) -> Result<String> {
    let info = inspect(worktree_dir)?;
    ensure!(info.is_linked, "Эта папка не является изолированным worktree.");
    ensure!(
        info.dirty_count == 0,
        "Нельзя удалить worktree: есть незакоммиченные изменения ({}).",
        info.dirty_count
    );
    run(&info.main_repo, &["worktree", "remove", &info.path])
        .context("Не удалось удалить Git worktree.")?;
    if delete_branch && !info.branch.is_empty() {
        match run(&info.main_repo, &["branch", "-d", &info.branch]) {
            Ok(_) => Ok(format!(
                "Worktree и ветка «{}» удалены.",
                info.branch
            )),
            Err(err) => Ok(format!(
                "Worktree удалён. Ветка «{}» сохранена (не влита): {}",
                info.branch, err
            )),
        }
    } else {
        Ok(format!(
            "Worktree удалён (ветка «{}» сохранена).",
            info.branch
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init_repo() -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("My Repo");
        fs::create_dir_all(&repo).unwrap();
        let repo_str = repo.to_str().unwrap().to_owned();
        run(&repo_str, &["init", "-q", "-b", "main"]).unwrap();
        fs::write(repo.join("README.md"), "hello\n").unwrap();
        run(&repo_str, &["add", "--", "README.md"]).unwrap();
        run(&repo_str, &["commit", "-q", "-m", "initial"]).unwrap();
        (dir, repo_str)
    }

    #[test]
    fn sanitize_and_path_stay_outside_main_repo() {
        assert_eq!(sanitize_slug("My Cool Repo!!"), "my-cool-repo");
        assert_eq!(sanitize_slug("---"), "wt");
        let data = Path::new(r"D:\CodexRust\data");
        let (branch, path) = make_branch_and_path(data, r"D:\Projects\My Repo", "Fix Auth!", "a1b2c3d4e5");
        assert_eq!(branch, "codex/fix-auth-a1b2c3d4");
        assert!(path.starts_with(data.join("worktrees").join("my-repo")));
        assert!(!path.starts_with(Path::new(r"D:\Projects\My Repo")));
    }

    #[test]
    fn worktree_create_dirty_guard_merge_and_remove_cycle() {
        let (tmp, repo) = init_repo();
        let data_root = tmp.path().join("app-data");
        let wt = create(&repo, &data_root, "Feature Test", "abc12345").unwrap();
        assert!(wt.is_linked);
        assert_eq!(wt.branch, "codex/feature-test-abc12345");
        assert_eq!(wt.base_branch.as_deref(), Some("main"));
        assert!(wt.path.contains("worktrees"));
        assert_eq!(
            linked_worktree_badge(&wt.path).as_deref(),
            Some("codex/feature-test-abc12345")
        );
        assert!(linked_worktree_badge(&repo).is_none());

        // Dirty guard blocks removal and merge.
        let wt_file = Path::new(&wt.path).join("note.txt");
        fs::write(&wt_file, "change\n").unwrap();
        assert!(remove(&wt.path, true).is_err());
        assert!(merge_into_base(&wt.path).is_err());

        // Commit inside worktree, merge into main with --no-ff, then remove cleanly.
        run(&wt.path, &["add", "--", "note.txt"]).unwrap();
        run(&wt.path, &["commit", "-q", "-m", "add note"]).unwrap();
        let merged = merge_into_base(&wt.path).unwrap();
        assert!(merged.contains("merge --no-ff"));
        assert!(Path::new(&repo).join("note.md").exists() == false);
        assert!(Path::new(&repo).join("note.txt").exists());

        let removed = remove(&wt.path, true).unwrap();
        assert!(removed.contains("удалены"));
        assert!(!Path::new(&wt.path).exists());
    }

    #[test]
    fn merge_conflict_aborts_cleanly_leaving_base_repo_intact() {
        let (tmp, repo) = init_repo();
        let data_root = tmp.path().join("app-data");
        let wt = create(&repo, &data_root, "Conflict Case", "99887766").unwrap();

        fs::write(Path::new(&wt.path).join("README.md"), "from wt\n").unwrap();
        run(&wt.path, &["add", "--", "README.md"]).unwrap();
        run(&wt.path, &["commit", "-q", "-m", "wt edit"]).unwrap();

        fs::write(Path::new(&repo).join("README.md"), "from main\n").unwrap();
        run(&repo, &["add", "--", "README.md"]).unwrap();
        run(&repo, &["commit", "-q", "-m", "main edit"]).unwrap();

        let err = merge_into_base(&wt.path).unwrap_err().to_string();
        assert!(err.contains("Конфликт"));
        assert_eq!(status_count(&repo).unwrap(), 0);
        assert_eq!(
            fs::read_to_string(Path::new(&repo).join("README.md")).unwrap(),
            "from main\n"
        );
        // Clean up unmerged branch without force: branch is preserved, worktree removed.
        let removed = remove(&wt.path, true).unwrap();
        assert!(removed.contains("сохранена"));
    }
}
