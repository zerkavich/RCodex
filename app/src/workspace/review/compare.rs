//! Resolve existing local and remote-tracking refs to object IDs. Never
//! check out a branch, update the index, fetch, or include uncommitted work.
use super::{Patch, diff, git};
use anyhow::{Context, Result, ensure};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Branch {
    pub name: String,
    pub full: String,
    pub object: String,
    pub remote: bool,
}
#[derive(Debug)]
pub struct Comparison {
    pub base: Branch,
    pub head: String,
    pub commits: usize,
    pub patch: Arc<Patch>,
}

fn valid_oid(id: &str) -> bool {
    matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn refs(dir: &str) -> Result<Vec<Branch>> {
    let output = git(
        dir,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname)%00%(objectname)%00%(HEAD)%00%(symref)",
            "refs/heads/",
            "refs/remotes/",
        ],
    )?;
    let mut refs = Vec::new();
    for row in output.lines() {
        let mut fields = row.split('\0');
        let (Some(full), Some(object), Some(active), Some(link)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if active == "*" || !link.is_empty() || !valid_oid(object) {
            continue;
        }
        let remote = full.starts_with("refs/remotes/");
        let Some(name) = full.strip_prefix(if remote {
            "refs/remotes/"
        } else {
            "refs/heads/"
        }) else {
            continue;
        };
        if name.contains(char::REPLACEMENT_CHARACTER) {
            continue;
        }
        refs.push(Branch {
            name: name.into(),
            full: full.into(),
            object: object.into(),
            remote,
        })
    }
    refs.sort_by_key(|b| match b.name.as_str() {
        "main" => 0,
        "master" => 1,
        "origin/main" => 2,
        "origin/master" => 3,
        _ if !b.remote => 4,
        _ => 5,
    });
    Ok(refs)
}
pub fn read(dir: &str, full: &str) -> Result<Comparison> {
    let base = refs(dir)?
        .into_iter()
        .find(|v| v.full == full)
        .context("The selected branch is unavailable. Choose another base.")?;
    let head = git(dir, &["rev-parse", "--verify", "HEAD^{commit}"])
        .context("Commit at least once before comparing branches.")?
        .trim()
        .to_string();
    ensure!(
        valid_oid(&head),
        "Git could not resolve the current commit."
    );
    let shared = git(dir, &["merge-base", &base.object, &head])
        .context("Git could not find a common ancestor in the available history.")?
        .trim()
        .to_owned();
    ensure!(
        valid_oid(&shared),
        "Git could not resolve the common ancestor."
    );
    let commits = git(dir, &["rev-list", "--count", &format!("{shared}..{head}")])?
        .trim()
        .parse()?;
    let patch = Arc::new(diff(dir, &[&shared, &head])?);
    Ok(Comparison {
        base,
        head,
        commits,
        patch,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn branch_diff_uses_shared_history_and_preserves_the_checkout() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path();
        let cwd = path.to_str().unwrap();
        let run = |args: &[&str]| crate::workspace::git::fixture_git(cwd, args).unwrap();
        let commit = |name: &str, value: &str| {
            fs::write(path.join(name), value).unwrap();
            run(&["add", "--", name]);
            run(&["commit", "-m", value]);
        };
        run(&["init", "-q", "-b", "main"]);
        run(&["config", "core.hooksPath", "NUL"]);
        commit("initial", "base");
        run(&["branch", "feature"]);
        commit("main-only", "from main");
        run(&["switch", "-q", "feature"]);
        commit("feature.txt", "new feature");
        fs::write(path.join("feature.txt"), "draft").unwrap();
        let current = run(&["status", "--porcelain=v1"]);
        let data = read(cwd, "refs/heads/main").unwrap();
        assert_eq!(data.commits, 1);
        assert_eq!(data.patch.files.len(), 1);
        assert_eq!(data.patch.files[0].path, "feature.txt");
        assert!(data.patch.raw.contains("new feature"));
        assert!(!data.patch.raw.contains("draft") && !data.patch.raw.contains("main-only"));
        assert!(read(cwd, "--help").is_err());
        assert_eq!(run(&["branch", "--show-current"]).trim(), "feature");
        assert_eq!(run(&["status", "--porcelain=v1"]), current)
    }
}
