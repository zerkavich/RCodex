//! Explicit local Git actions. Names come from Git's NUL-delimited status.
//! No shell interpolation, automatic commit on send, or implicit push.
use super::*;
pub mod checkout;
pub mod patch;
pub mod worktree;
use anyhow::{Context, ensure};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};
const BYTES: u64 = 4 * 1024 * 1024;
const MAX_FILES: usize = 4096;

fn read_pipe(mut pipe: impl Read) -> std::io::Result<Vec<u8>> {
    let mut output = Vec::new();
    (&mut pipe).take(BYTES + 1).read_to_end(&mut output)?;
    std::io::copy(&mut pipe, &mut std::io::sink())?;
    Ok(output)
}
fn command(root: &str, args: &[&str], input: Option<Vec<u8>>, network: bool) -> Result<String> {
    let mut cmd = hidden("git.exe");
    cmd.args([
        "--literal-pathspecs",
        "--no-optional-locks",
        "--no-pager",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.quotePath=false",
        "-c",
        "color.ui=false",
        "-C",
        root,
    ])
    .args(args)
    .env("GIT_TERMINAL_PROMPT", "0")
    .env("GCM_INTERACTIVE", "Never")
    .env("GIT_EDITOR", ":")
    .env("GIT_MERGE_AUTOEDIT", "no")
    .env_remove("GIT_DIR")
    .env_remove("GIT_WORK_TREE")
    .env_remove("GIT_INDEX_FILE")
    .env_remove("GIT_COMMON_DIR")
    .stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    if args.first() == Some(&"apply")
        || args.get(2) == Some(&"apply")
        || args.first() == Some(&"switch")
        || args.first() == Some(&"for-each-ref")
    {
        cmd.env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "");
    }
    #[cfg(any(test, debug_assertions))]
    if cfg!(test) || std::env::args().any(|v| v == "--qa") {
        cmd.env("GIT_CONFIG_GLOBAL", "NUL")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Local QA")
            .env("GIT_COMMITTER_NAME", "Local QA")
            .env("GIT_AUTHOR_EMAIL", "qa@example.invalid")
            .env("GIT_COMMITTER_EMAIL", "qa@example.invalid");
    }
    let mut child = cmd.spawn().context("Git is unavailable")?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let out = thread::spawn(move || read_pipe(stdout));
    let err = thread::spawn(move || read_pipe(stderr));
    let writer = input.map(|data| {
        let mut stdin = child.stdin.take().unwrap();
        thread::spawn(move || stdin.write_all(&data))
    });
    let start = Instant::now();
    let status = loop {
        if let Some(result) = child.try_wait()? {
            break result;
        }
        if start.elapsed() > Duration::from_secs(if network { 120 } else { 60 }) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("Git timed out. Check the repository before retrying.")
        }
        thread::sleep(Duration::from_millis(12));
    };
    if !status.success() && network {
        // A server or a helper could echo a remote URL containing credentials.
        bail!(
            "Push failed. Check access, your network and the upstream branch. Pull remote changes before retrying if needed."
        )
    }
    let bytes = out
        .join()
        .map_err(|_| anyhow::anyhow!("Cannot read Git output"))??;
    let err = err
        .join()
        .map_err(|_| anyhow::anyhow!("Cannot read Git diagnostics"))??;
    if !status.success() {
        let msg = if !err.is_empty() { &err } else { &bytes };
        let msg = String::from_utf8_lossy(msg);
        let hint = msg
            .lines()
            .find(|s| {
                !s.is_empty() && !s.contains("://") && !s.trim_start().starts_with("warning:")
            })
            .unwrap_or("Git could not complete this action.");
        bail!("{}", hint.chars().take(270).collect::<String>())
    }
    if let Some(w) = writer {
        w.join()
            .map_err(|_| anyhow::anyhow!("Git stopped reading"))??
    }
    ensure!(
        bytes.len() as u64 <= BYTES,
        "This repository has too many changes to check. Use the terminal to review them."
    );
    String::from_utf8(bytes).context("Git returned a non-UTF-8 path")
}
#[cfg(test)]
pub(super) fn fixture_git(root: &str, args: &[&str]) -> Result<String> {
    run(root, args)
}
fn run(root: &str, args: &[&str]) -> Result<String> {
    command(root, args, None, false)
}
fn trim(input: String) -> String {
    input.trim_end_matches(['\n', '\r']).to_owned()
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub staged: bool,
    pub working: bool,
    pub conflict: bool,
    pub kind: &'static str,
    stamp: Option<(u64, Option<std::time::SystemTime>, bool)>,
}
pub fn status_change(root: &str, path: &str, x: u8, y: u8) -> Change {
    let conflict =
        matches!(x, b'U') || matches!(y, b'U') || matches!((x, y), (b'A', b'A') | (b'D', b'D'));
    let kind = match (x, y) {
        _ if conflict => "Conflict",
        (b'?', b'?') => "Untracked",
        (b'D', _) | (_, b'D') => "Deleted",
        (b'A', _) | (_, b'A') => "New",
        (b'R', _) => "Renamed",
        _ => "Modified",
    };
    let stamp = if y != b' ' {
        fs::symlink_metadata(Path::new(root).join(path))
            .ok()
            .map(|m| (m.len(), m.modified().ok(), m.file_type().is_dir()))
    } else {
        None
    };
    Change {
        staged: x != b' ' && x != b'?',
        working: y != b' ',
        kind,
        conflict,
        stamp,
    }
}
fn safe_name(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 32767
        && !path.contains(['\\', ':', '\0'])
        && path
            .split('/')
            .all(|p| !matches!(p, "" | "." | "..") && !p.eq_ignore_ascii_case(".git"))
}
/// Protect staged content, including partially staged files, from a stale UI.
pub(super) fn index_version(root: &str) -> Result<[u8; 32]> {
    let raw = run(
        root,
        &[
            "diff",
            "--raw",
            "--cached",
            "--no-abbrev",
            "--no-color",
            "--no-textconv",
            "--no-ext-diff",
            "--no-renames",
            "-z",
            "--",
        ],
    )?;
    Ok(Sha256::digest(raw.as_bytes()).into())
}
fn branch(root: &str) -> Result<String> {
    let branch = trim(
        run(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
            .context("Check out a local branch before committing.")?,
    );
    ensure!(
        !branch.is_empty() && !branch.starts_with('-'),
        "Invalid branch"
    );
    Ok(branch)
}
fn head(root: &str) -> Option<String> {
    run(root, &["rev-parse", "--verify", "HEAD"]).ok().map(trim)
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destination {
    pub name: String,
    pub branch: String,
    pub host: String,
    signature: [u8; 32],
    tracking: bool,
}
fn remote(root: &str, current: &str) -> Option<Destination> {
    let full = format!("refs/heads/{current}");
    let spec = trim(
        run(
            root,
            &[
                "for-each-ref",
                "--format=%(upstream:remotename)%00%(upstream:remoteref)",
                &full,
            ],
        )
        .ok()?,
    );
    let upstream = spec
        .split_once('\0')
        .filter(|(n, b)| !n.is_empty() && b.starts_with("refs/heads/"));
    let (name, branch) = upstream
        .map(|(n, b)| (n, &b["refs/heads/".len()..]))
        .unwrap_or(("origin", current));
    if name.starts_with('-')
        || name == "."
        || name.contains(['\n', '/', ':', '\\', '@'])
        || branch.is_empty()
    {
        return None;
    }
    let urls = trim(run(root, &["remote", "get-url", "--push", "--all", name]).ok()?);
    if urls.lines().count() != 1 || urls.contains("::") || urls.starts_with('-') {
        return None;
    }
    let host = if Path::new(&urls).is_absolute() {
        String::from("Local repository")
    } else if let Ok(url) = url::Url::parse(&urls) {
        match url.scheme() {
            "https" | "ssh" => url.host_str()?.to_owned(),
            "file" => "Local repository".into(),
            _ => return None,
        }
    } else if let Some((server, _)) = urls.split_once(':') {
        let host = server.rsplit('@').next()?;
        if host.is_empty() || host.contains([' ', '/', '\\']) {
            return None;
        }
        host.to_string()
    } else {
        "Local repository".into()
    };
    if run(
        root,
        &[
            "config",
            "--bool",
            "--get",
            &format!("remote.{name}.mirror"),
        ],
    )
    .is_ok_and(|x| trim(x) == "true")
    {
        return None;
    }
    Some(Destination {
        name: name.into(),
        branch: branch.into(),
        host,
        tracking: upstream.is_some(),
        signature: Sha256::digest(urls).into(),
    })
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub root: String,
    pub branch: String,
    pub head: Option<String>,
    pub to: Option<Destination>,
    pub changes: BTreeMap<String, Change>,
    index: [u8; 32],
}
impl Plan {
    pub fn selected(&self, all: bool) -> impl Iterator<Item = (&String, &Change)> {
        self.changes
            .iter()
            .filter(move |(_, v)| v.staged || all && v.working)
    }
    pub fn suggested(&self, all: bool) -> String {
        let mut selected = self.selected(all);
        let Some((first, v)) = selected.next() else {
            return String::new();
        };
        let verb = match v.kind {
            "New" | "Untracked" => "Add",
            "Deleted" => "Remove",
            _ => "Update",
        };
        let count = selected.count();
        let name = crate::model::file_name(first);
        if count == 0 {
            format!("{verb} {name}")
        } else {
            format!(
                "Update {name} and {count} other file{}",
                if count == 1 { "" } else { "s" }
            )
        }
    }
}

pub fn plan(dir: &str) -> Result<Arc<Plan>> {
    let root = trim(
        run(dir, &["rev-parse", "--show-toplevel"])
            .context("Open a Git project to use commit actions.")?,
    );
    ensure!(Path::new(&root).is_dir(), "Repository root is unavailable.");
    let branch = branch(&root)?;
    let head = head(&root);
    let status = run(
        &root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--ignore-submodules=dirty",
        ],
    )?;
    let mut changes = BTreeMap::new();
    for row in status.split_terminator('\0') {
        let Some(path) = row.get(3..) else {
            bail!("Git returned incomplete status.")
        };
        ensure!(
            safe_name(path),
            "Resolve unsupported paths in Git before committing."
        );
        let record = status_change(&root, path, row.as_bytes()[0], row.as_bytes()[1]);
        ensure!(
            !record.conflict,
            "Resolve merge conflicts before committing."
        );
        ensure!(
            changes.len() < MAX_FILES,
            "More than {MAX_FILES} changes. Use the terminal to narrow the selection."
        );
        changes.insert(path.to_owned(), record);
    }
    let dot = trim(run(&root, &["rev-parse", "--absolute-git-dir"])?);
    for marker in [
        "rebase-apply",
        "rebase-merge",
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "BISECT_LOG",
    ] {
        ensure!(
            !Path::new(&dot).join(marker).exists(),
            "Finish the current Git operation first."
        );
    }
    let index = index_version(&root)?;
    let to = remote(&root, &branch);
    Ok(Arc::new(Plan {
        root,
        branch,
        head,
        to,
        changes,
        index,
    }))
}

/// Only an exact, still current file from a local status snapshot can be
/// staged. Server-provided patches never feed this operation.
pub fn stage(
    dir: &str,
    path: &str,
    before: &Change,
    previous: &[u8; 32],
    unstage: bool,
) -> Result<()> {
    ensure!(safe_name(path), "Select a file in the project.");
    ensure!(!before.conflict, "Resolve the conflict first.");
    ensure!(
        if unstage {
            before.staged
        } else {
            before.working
        },
        "Refresh the changes list."
    );
    ensure!(
        index_version(dir)? == *previous,
        "Staged changes were modified. Review the latest diff and try again."
    );
    let prefix = trim(run(dir, &["rev-parse", "--show-prefix"])?);
    let status = run(
        dir,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--ignore-submodules=dirty",
            "--",
            path,
        ],
    )?;
    let mut rows = status.split_terminator('\0');
    let row = rows.next().unwrap_or_default();
    ensure!(
        row.get(3..) == Some(format!("{prefix}{path}").as_str()) && rows.next().is_none(),
        "The file moved or its status changed. Review the latest changes."
    );
    let after = status_change(dir, path, row.as_bytes()[0], row.as_bytes()[1]);
    ensure!(
        *before == after,
        "The file has changed. Review the latest version first."
    );
    if unstage {
        if head(dir).is_some() {
            run(dir, &["restore", "--staged", "--", path])?;
        } else {
            run(dir, &["rm", "--cached", "--quiet", "--", path])?;
        }
    } else {
        run(dir, &["add", "--", path])?;
    }
    Ok(())
}

/// Validates that a single path can safely be restored as a tracked Git file.
pub fn can_restore_tracked(path: &str, before: &Change) -> Result<()> {
    ensure!(
        safe_name(path) && !path.starts_with('-'),
        "Select a valid tracked file in the project."
    );
    ensure!(!before.conflict, "Resolve the conflict first.");
    ensure!(
        before.kind != "Untracked",
        "Untracked files cannot be restored with Git."
    );
    ensure!(
        before.working || before.staged,
        "Refresh the changes list."
    );
    Ok(())
}

/// Restores a single tracked file from the local Git status snapshot.
/// Never runs on untracked files, conflicts, or unsafe paths.
pub fn restore_file(
    dir: &str,
    path: &str,
    before: &Change,
    previous: &[u8; 32],
) -> Result<()> {
    can_restore_tracked(path, before)?;
    ensure!(
        index_version(dir)? == *previous,
        "Staged changes were modified. Review the latest diff and try again."
    );
    let prefix = trim(run(dir, &["rev-parse", "--show-prefix"])?);
    let status = run(
        dir,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--ignore-submodules=dirty",
            "--",
            path,
        ],
    )?;
    let mut rows = status.split_terminator('\0');
    let row = rows.next().unwrap_or_default();
    ensure!(
        row.get(3..) == Some(format!("{prefix}{path}").as_str()) && rows.next().is_none(),
        "The file moved or its status changed. Review the latest changes."
    );
    let after = status_change(dir, path, row.as_bytes()[0], row.as_bytes()[1]);
    ensure!(
        *before == after,
        "The file has changed. Review the latest version first."
    );
    if before.working {
        run(dir, &["restore", "--worktree", "--", path])?;
    } else if before.staged && head(dir).is_some() {
        run(
            dir,
            &["restore", "--source=HEAD", "--staged", "--worktree", "--", path],
        )?;
    } else {
        bail!("Cannot restore this file automatically before the first commit.");
    }
    Ok(())
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    #[default]
    Commit,
    CommitPush,
    Push,
}
impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Self::Commit => "Commit",
            Self::CommitPush => "Commit and push",
            Self::Push => "Push",
        }
    }
    pub fn pushing(self) -> bool {
        !matches!(self, Self::Commit)
    }
    pub fn committing(self) -> bool {
        !matches!(self, Self::Push)
    }
}
pub struct Options {
    pub action: Action,
    pub include: bool,
    pub message: String,
    pub new_branch: String,
}
fn push(root: &str, dest: &Destination, source: &str, oid: &str) -> Result<()> {
    ensure!(
        branch(root)? == source && head(root).as_deref() == Some(oid),
        "Your branch changed before pushing."
    );
    ensure!(
        remote(root, source).as_ref() == Some(dest),
        "Push destination changed. Check your remote before retrying."
    );
    let target = format!("refs/heads/{source}:refs/heads/{}", dest.branch);
    let mut args = vec![
        "push",
        "--porcelain",
        "--no-follow-tags",
        "--recurse-submodules=no",
    ];
    if !dest.tracking {
        args.push("--set-upstream")
    }
    args.extend_from_slice(&["--", &dest.name, &target]);
    command(root, &args, None, true)?;
    Ok(())
}
pub fn fetch_all(root: &str) -> Result<String> {
    let out = command(root, &["fetch", "--prune", "--no-recurse-submodules"], None, true)?;
    let msg = out.trim();
    Ok(if msg.is_empty() {
        "Fetched latest refs from remote.".into()
    } else {
        msg.lines().next().unwrap_or("Fetched.").chars().take(180).collect()
    })
}

pub fn pull_ff_only(root: &str) -> Result<String> {
    let out = command(root, &["pull", "--ff-only", "--no-recurse-submodules"], None, true)?;
    let line = out.lines().find(|l| !l.trim().is_empty()).unwrap_or("Already up to date.");
    Ok(line.chars().take(180).collect())
}

pub fn stash_save(root: &str, message: &str) -> Result<String> {
    let clean = message.trim();
    let msg = if clean.is_empty() { "RCodex stash" } else { clean };
    let out = run(root, &["stash", "push", "-u", "-m", msg])?;
    let n = stash_count(root);
    let head = out.lines().next().unwrap_or("Stashed changes.");
    Ok(format!("{} (stash: {n})", head.chars().take(160).collect::<String>()))
}

pub fn stash_pop(root: &str) -> Result<String> {
    let out = run(root, &["stash", "pop"])?;
    let n = stash_count(root);
    let head = out.lines().next().unwrap_or("Restored latest stash.");
    Ok(format!("{} (remaining: {n})", head.chars().take(160).collect::<String>()))
}

pub fn stash_count(root: &str) -> usize {
    run(root, &["stash", "list"])
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullRequestInfo {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub url: String,
}

fn find_gh_cli() -> Option<std::path::PathBuf> {
    let path = std::path::Path::new(r"C:\Program Files\GitHub CLI\gh.exe");
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    if let Ok(found) = hidden("where.exe").arg("gh").output()
        && found.status.success()
        && let Some(line) = String::from_utf8_lossy(&found.stdout).lines().next()
    {
        let p = std::path::PathBuf::from(line.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn run_gh(root: &str, args: &[&str]) -> Result<String> {
    let gh = find_gh_cli().context("GitHub CLI (gh) not found. Install gh and run `gh auth login`.")?;
    let mut cmd = hidden(gh);
    cmd.current_dir(root)
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = cmd.output().context("Failed to execute gh CLI")?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let msg = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("gh command failed.");
        bail!("{}", msg.chars().take(240).collect::<String>());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn pr_status(root: &str) -> Result<Option<PullRequestInfo>> {
    let out = match run_gh(root, &["pr", "view", "--json", "number,title,state,url"]) {
        Ok(s) => s,
        Err(e) if e.to_string().to_lowercase().contains("no pull requests found") => return Ok(None),
        Err(e) => return Err(e),
    };
    let v: serde_json::Value = serde_json::from_str(&out).context("Invalid gh pr JSON")?;
    let url = v["url"].as_str().unwrap_or("").to_owned();
    let number = v["number"].as_u64().unwrap_or(0);
    if number == 0 || url.is_empty() {
        return Ok(None);
    }
    Ok(Some(PullRequestInfo {
        number,
        title: v["title"].as_str().unwrap_or("").to_owned(),
        state: v["state"].as_str().unwrap_or("").to_owned(),
        url,
    }))
}

pub fn pr_create(root: &str, title: &str, body: &str, draft: bool) -> Result<String> {
    let title = title.trim();
    ensure!(!title.is_empty(), "Enter a pull request title.");
    let mut args = vec!["pr", "create", "--title", title, "--body", body.trim()];
    if draft {
        args.push("--draft");
    }
    let out = run_gh(root, &args)?;
    Ok(out.lines().last().unwrap_or("Pull request created.").trim().to_owned())
}

pub fn apply(original: &Plan, options: Options) -> Result<String> {
    let Options {
        action,
        include,
        message,
        new_branch,
    } = options;
    let root = &original.root;
    let current = plan(root)?;
    ensure!(
        original.root == current.root
            && original.branch == current.branch
            && original.head == current.head,
        "The current branch changed. Review the repository again."
    );
    ensure!(
        !action.pushing() || (original.to.is_some() && original.to == current.to),
        "The push destination changed or is unavailable."
    );
    if !action.committing() {
        let oid = current.head.as_deref().context("Nothing to push yet.")?;
        let dest = current.to.as_ref().unwrap();
        push(root, dest, &current.branch, oid)?;
        return Ok(format!("Pushed to {}/{}", dest.name, dest.branch));
    }
    ensure!(
        original.index == current.index && original.selected(include).eq(current.selected(include)),
        "The selected changes have been modified. Refresh and review them first."
    );
    ensure!(
        current.selected(include).next().is_some(),
        "No changes to commit."
    );
    let message = message.trim();
    ensure!(
        !message.is_empty() && !message.contains('\0') && message.len() <= 65_536,
        "Enter a commit message of up to 64 KB."
    );
    let new_branch = new_branch.trim();
    let target = if !new_branch.is_empty() {
        ensure!(
            !action.pushing() && current.head.is_some(),
            "Commit locally before publishing a new branch."
        );
        ensure!(
            !new_branch.starts_with(['-', '@'])
                && !new_branch.contains(['\n', '\r', '\0'])
                && new_branch.len() < 256,
            "Enter a valid branch name."
        );
        run(
            root,
            &["check-ref-format", &format!("refs/heads/{new_branch}")],
        )
        .context("Enter a valid branch name.")?;
        run(root, &["switch", "-c", new_branch])
            .context("Couldn't create and check out that branch. Check the branch name.")?;
        new_branch
    } else {
        current.branch.as_str()
    };
    ensure!(
        branch(root)? == target
            && head(root) == original.head
            && index_version(root)? == original.index,
        "The repository changed before committing. Check the current branch and staging area."
    );
    if include {
        let mut paths = Vec::new();
        for (path, change) in &current.changes {
            if !change.working {
                continue;
            }
            paths.extend_from_slice(path.as_bytes());
            paths.push(0);
        }
        if !paths.is_empty() {
            command(
                root,
                &[
                    "add",
                    "--all",
                    "--pathspec-from-file=-",
                    "--pathspec-file-nul",
                ],
                Some(paths),
                false,
            )?;
        }
    }
    let mut data = message.as_bytes().to_vec();
    data.push(b'\n');
    let result = command(root, &["commit", "--quiet", "--file=-"], Some(data), false);
    if let Err(error) = result {
        let suffix = if !new_branch.is_empty() || include {
            " Check your branch and staged files."
        } else {
            ""
        };
        bail!("{error}{suffix}")
    }
    if action.pushing() {
        let dest = current.to.as_ref().unwrap();
        let oid = head(root).context("Committed, but the new commit could not be verified.")?;
        if let Err(err) = push(root, dest, target, &oid) {
            bail!("Committed locally to {target}. {err}")
        }
        Ok(format!(
            "Committed and pushed to {}/{}",
            dest.name, dest.branch
        ))
    } else {
        Ok(format!("Committed to {target}"))
    }
}

#[cfg(debug_assertions)]
fn qa_prefix() -> String {
    let id = std::process::id()
        .to_string()
        .bytes()
        .map(|b| (b - b'0' + b'a') as char)
        .collect::<String>();
    format!("interactive-{id}-")
}
#[cfg(debug_assertions)]
pub fn qa_name() -> String {
    // Do not let PID or timestamp digits in the prompt match the output
    // of the terminal search fixture.
    let suffix = uuid::Uuid::new_v4()
        .as_bytes()
        .iter()
        .flat_map(|b| [(b >> 4), b & 15])
        .map(|v| (b'a' + v) as char)
        .collect::<String>();
    qa_prefix() + &suffix
}
#[cfg(debug_assertions)]
pub fn qa_repository(folder: &Path, preview: bool) -> Result<()> {
    let parent = Path::new(r"D:\CodexRust\work");
    ensure!(
        folder.parent() == Some(parent)
            && folder
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(&qa_prefix()),
        "Use an isolated test folder."
    );
    let dir = folder.to_str().unwrap();
    run(dir, &["init", "-q", "-b", "main"])?;
    run(dir, &["config", "core.hooksPath", "NUL"])?;
    if preview {
        fs::create_dir(folder.join("src"))?;
        fs::write(folder.join("src/main.rs"), "fn main() {}\n")?;
        fs::write(
            folder.join("src/animation.rs"),
            "pub const DURATION: f32 = 0.35;\n",
        )?;
        run(dir, &["add", "--", "src"])?;
        run(dir, &["commit", "-qm", "Initial"])?;
        fs::write(folder.join("src/main.rs"), "mod animation;\nfn main() {}\n")?;
        fs::write(
            folder.join("src/animation.rs"),
            "pub const DURATION: f32 = 0.3;\n",
        )?;
        run(dir, &["add", "--", "src"])?;
        fs::write(folder.join("README.md"), "Project notes.\n")?;
    }
    Ok(())
}

#[cfg(debug_assertions)]
pub fn qa_feature_branch(folder: &Path) -> Result<()> {
    let parent = Path::new(r"D:\CodexRust\work");
    ensure!(
        folder.parent() == Some(parent)
            && folder
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(&qa_prefix())
            && folder.join(".git/refs/heads/main").is_file(),
        "Expected the QA checkout."
    );
    let dir = folder.to_str().unwrap();
    run(dir, &["switch", "-q", "-c", "feature/toolbar"])?;
    fs::write(
        folder.join("sample.rs"),
        "fn main() { println!(\"ready\"); }\n// مرحبا\n",
    )?;
    run(dir, &["add", "--", "sample.rs"])?;
    run(dir, &["commit", "-qm", "Update sample"])?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn temporary() -> (tempfile::TempDir, String) {
        let folder = tempfile::Builder::new()
            .prefix("git-fixture-")
            .tempdir()
            .unwrap();
        let repo = folder.path().join("project");
        fs::create_dir(&repo).unwrap();
        let dir = repo.to_str().unwrap().to_owned();
        run(&dir, &["init", "-q", "-b", "main"]).unwrap();
        run(&dir, &["config", "core.hooksPath", "NUL"]).unwrap();
        run(&dir, &["config", "core.autocrlf", "false"]).unwrap();
        (folder, dir)
    }
    fn toggle(dir: &str, name: &str, unstage: bool) {
        let view = review::snapshot(dir).unwrap();
        stage(
            dir,
            name,
            &view.actions[name],
            &view.version.unwrap(),
            unstage,
        )
        .unwrap()
    }
    fn opts(action: Action, include: bool, new_branch: &str) -> Options {
        Options {
            action,
            include,
            message: "Local test\n\nمرحبا".into(),
            new_branch: new_branch.into(),
        }
    }
    #[test]
    fn restore_guard_rejects_unsafe_and_untracked_targets() {
        let tracked = Change {
            staged: false,
            working: true,
            conflict: false,
            kind: "Modified",
            stamp: None,
        };
        assert!(can_restore_tracked("src/main.rs", &tracked).is_ok());
        assert!(can_restore_tracked("-f", &tracked).is_err());
        assert!(can_restore_tracked("--source=HEAD", &tracked).is_err());
        assert!(can_restore_tracked("../outside.rs", &tracked).is_err());
        assert!(can_restore_tracked(".git/config", &tracked).is_err());
        assert!(can_restore_tracked(r"src\main.rs", &tracked).is_err());
        assert!(can_restore_tracked("C:/temp/a.rs", &tracked).is_err());
        assert!(can_restore_tracked("", &tracked).is_err());

        let untracked = Change {
            kind: "Untracked",
            ..tracked.clone()
        };
        assert!(can_restore_tracked("new.rs", &untracked).is_err());

        let conflict = Change {
            conflict: true,
            kind: "Conflict",
            ..tracked
        };
        assert!(can_restore_tracked("src/main.rs", &conflict).is_err());
    }

    #[test]
    fn stage_and_restore_only_the_literal_selected_name_in_subdirectory() {
        let (_keep, dir) = temporary();
        let nested = Path::new(&dir).join("sub dir");
        fs::create_dir(&nested).unwrap();
        let cwd = nested.to_str().unwrap();
        for f in ["a[1].txt", "a1.txt", "-flag.txt", "عربي.txt"] {
            fs::write(nested.join(f), f).unwrap()
        }
        toggle(cwd, "a[1].txt", false);
        let view = review::snapshot(cwd).unwrap();
        assert_eq!(view.staged.files.len(), 1);
        assert_eq!(view.staged.files[0].path, "a[1].txt");
        assert!(
            stage(
                cwd,
                "../outside",
                &view.actions["a[1].txt"],
                &view.version.unwrap(),
                true
            )
            .is_err()
        );
        toggle(cwd, "a[1].txt", true);
        assert!(nested.join("a[1].txt").exists());
        toggle(cwd, "-flag.txt", false);
        toggle(cwd, "عربي.txt", false);
        let snapshot = plan(cwd).unwrap();
        assert_eq!(snapshot.selected(false).count(), 2);
        assert_eq!(snapshot.selected(true).count(), 4);
        apply(&snapshot, opts(Action::Commit, false, "")).unwrap();
        assert_eq!(
            trim(run(&dir, &["log", "-1", "--format=%B"]).unwrap()),
            "Local test\n\nمرحبا"
        );
        assert_eq!(plan(cwd).unwrap().selected(true).count(), 2);
        fs::write(nested.join("عربي.txt"), "second").unwrap();
        toggle(cwd, "عربي.txt", false);
        toggle(cwd, "عربي.txt", true);
        assert_eq!(
            fs::read_to_string(nested.join("عربي.txt")).unwrap(),
            "second"
        );
        assert_eq!(plan(cwd).unwrap().selected(false).count(), 0);
    }
    #[test]
    fn stale_staging_and_commit_requests_leave_the_repo_intact() {
        let (_keep, dir) = temporary();
        let p = Path::new(&dir).join("sample");
        fs::write(&p, "before").unwrap();
        let v = review::snapshot(&dir).unwrap();
        let proposal = plan(&dir).unwrap();
        fs::write(&p, "new content").unwrap();
        assert!(
            stage(
                &dir,
                "sample",
                &v.actions["sample"],
                &v.version.unwrap(),
                false
            )
            .is_err()
        );
        assert!(apply(&proposal, opts(Action::Commit, true, "")).is_err());
        assert!(head(&dir).is_none());
        toggle(&dir, "sample", false);
        let proposal = plan(&dir).unwrap();
        fs::write(&p, "changed again").unwrap();
        toggle(&dir, "sample", false);
        assert!(apply(&proposal, opts(Action::Commit, false, "")).is_err());
        assert!(head(&dir).is_none());
        apply(&plan(&dir).unwrap(), opts(Action::Commit, false, "")).unwrap();
        let id = head(&dir);
        fs::write(&p, "third").unwrap();
        let snapshot = plan(&dir).unwrap();
        assert!(apply(&snapshot, opts(Action::Commit, true, "-bad")).is_err());
        assert_eq!(head(&dir), id);
        apply(&snapshot, opts(Action::Commit, true, "feature/fixture")).unwrap();
        assert_eq!(branch(&dir).unwrap(), "feature/fixture");
        assert_ne!(head(&dir), id);
        fs::remove_file(&p).unwrap();
        let s = plan(&dir).unwrap();
        assert_eq!(s.changes["sample"].kind, "Deleted");
        apply(&s, opts(Action::Commit, true, "")).unwrap();
        assert!(plan(&dir).unwrap().changes.is_empty());
    }
    #[test]
    fn push_is_explicit_and_destination_is_reverified_on_local_repositories() {
        let (keep, dir) = temporary();
        let bare = keep.path().join("bare remote.git");
        let remote = bare.to_str().unwrap();
        run(&dir, &["init", "--bare", "-q", "-b", "main", remote]).unwrap();
        run(&dir, &["remote", "add", "origin", remote]).unwrap();
        let file = Path::new(&dir).join("test");
        fs::write(&file, "a").unwrap();
        let propose = plan(&dir).unwrap();
        assert_eq!(propose.to.as_ref().unwrap().host, "Local repository");
        apply(&plan(&dir).unwrap(), opts(Action::Commit, true, "")).unwrap();
        assert!(head(remote).is_none());
        let publish = plan(&dir).unwrap();
        run(
            &dir,
            &["remote", "set-url", "origin", keep.path().to_str().unwrap()],
        )
        .unwrap();
        assert!(apply(&publish, opts(Action::Push, false, "")).is_err());
        assert!(head(remote).is_none());
        run(&dir, &["remote", "set-url", "origin", remote]).unwrap();
        apply(&publish, opts(Action::Push, false, "")).unwrap();
        assert_eq!(head(&dir), head(remote));
        fs::write(&file, "b\n").unwrap();
        let combined = plan(&dir).unwrap();
        assert!(combined.to.as_ref().unwrap().tracking);
        apply(&combined, opts(Action::CommitPush, true, "")).unwrap();
        assert_ne!(combined.head, head(remote));
        assert_eq!(head(&dir), head(remote));
    }
}
