//! Switching is a two-phase local operation. The preview binds the current
//! checkout, the root (including projects opened in a subfolder), and each
//! candidate's exact commit. Never fetch, force, prune, merge, or stash.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub oid: String,
    pub occupied: bool,
}
#[derive(Clone, Debug)]
pub struct Inventory {
    pub cwd: String,
    pub root: String,
    pub branch: String,
    pub head: Option<String>,
    pub files: usize,
    pub entries: Vec<Entry>,
}
#[derive(Clone, Debug)]
pub enum Choice {
    Existing(Entry),
    Create(String),
}
impl Choice {
    pub fn name(&self) -> &str {
        match self {
            Self::Existing(e) => &e.name,
            Self::Create(s) => s,
        }
    }
}

pub fn current(dir: &str) -> Option<String> {
    let full = trim(run(dir, &["symbolic-ref", "--quiet", "HEAD"]).ok()?);
    let name = full.strip_prefix("refs/heads/")?;
    (!name.is_empty() && !name.chars().any(char::is_control)).then(|| name.to_owned())
}

pub fn list(dir: &str) -> Result<Inventory> {
    let p = plan(dir)?;
    let name = current(&p.root).context("Switching requires an attached local branch.")?;
    ensure!(
        name == p.branch,
        "The current branch has an ambiguous name. Check it in Git."
    );
    let refs = run(
        &p.root,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname:strip=2)%00%(objectname)%00%(if)%(worktreepath)%(then)busy%(end)",
            "refs/heads/",
        ],
    )?;
    let mut entries = Vec::new();
    for line in refs.lines() {
        let mut parts = line.split('\0');
        let (Some(name), Some(oid), Some(busy), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            bail!("Git returned incomplete branch information.")
        };
        ensure!(
            !name.is_empty()
                && matches!(oid.len(), 40 | 64)
                && oid.bytes().all(|b| b.is_ascii_hexdigit()),
            "Git returned invalid branch information."
        );
        entries.push(Entry {
            name: name.into(),
            oid: oid.into(),
            occupied: !busy.is_empty(),
        })
    }
    if let Some(head) = &p.head {
        ensure!(
            entries.iter().any(|e| e.name == name && e.oid == *head),
            "The checkout changed. Refresh the branch list."
        )
    }
    Ok(Inventory {
        cwd: dir.into(),
        root: p.root.clone(),
        branch: name,
        head: p.head.clone(),
        files: p.changes.len(),
        entries,
    })
}

impl Inventory {
    pub fn create_error(&self, name: &str) -> Option<&'static str> {
        if name.is_empty() {
            return Some("Enter a branch name.");
        }
        if name.ends_with('/') {
            return Some("Branch name cannot end with “/”.");
        }
        if name.len() > 240
            || name.starts_with(['-', '/'])
            || name.ends_with('.')
            || name.eq_ignore_ascii_case("HEAD")
            || name == "@"
            || name.contains("..")
            || name.contains("@{")
            || name.contains("//")
            || name.contains(['~', '^', ':', '?', '*', '[', '\\', '<', '>', '"', '|'])
            || name.chars().any(|c| c.is_control() || c.is_whitespace())
            || name.split('/').any(|s| {
                s.starts_with('.') || s.ends_with('.') || s.to_ascii_lowercase().ends_with(".lock")
            })
        {
            return Some("Choose a valid Git branch name.");
        }
        let name = name.to_lowercase();
        if self.entries.iter().any(|b| b.name.to_lowercase() == name) {
            return Some("Branch already exists.");
        }
        if self.entries.iter().any(|b| {
            let old = b.name.to_lowercase();
            old.strip_prefix(&name)
                .is_some_and(|tail| tail.starts_with('/'))
                || name
                    .strip_prefix(&old)
                    .is_some_and(|tail| tail.starts_with('/'))
        }) {
            return Some("Another branch uses that path.");
        }
        None
    }
    pub fn validate(&self, choice: &Choice) -> Result<()> {
        ensure!(
            self.head.is_some(),
            "Create the first commit before switching branches."
        );
        ensure!(self.files == 0, "Commit changes to switch branch.");
        match choice {
            Choice::Create(name) => {
                if let Some(msg) = self.create_error(name) {
                    bail!(msg)
                }
            }
            Choice::Existing(entry) => {
                ensure!(entry.name != self.branch, "Already on this branch.");
                ensure!(
                    self.entries.contains(entry),
                    "The branch changed. Refresh before switching."
                );
                ensure!(!entry.occupied, "This branch is open in another worktree.");
            }
        }
        Ok(())
    }
}
pub fn apply(original: &Inventory, choice: &Choice) -> Result<String> {
    original.validate(choice)?;
    let name = choice.name();
    ensure!(
        !name.starts_with('-') && !name.contains("@{") && !name.chars().any(char::is_control),
        "Invalid branch name."
    );
    let checked = trim(
        run(&original.root, &["check-ref-format", "--branch", name])
            .context("Choose a valid Git branch name.")?,
    );
    ensure!(name == checked, "Enter the branch name directly.");
    let fresh = list(&original.cwd)?;
    ensure!(
        fresh.root == original.root
            && fresh.branch == original.branch
            && fresh.head == original.head,
        "The current branch changed. Refresh before switching."
    );
    fresh.validate(choice)?;
    let mut args = vec![
        "switch",
        "--quiet",
        "--no-guess",
        "--no-recurse-submodules",
        "--no-overwrite-ignore",
    ];
    let expected = match choice {
        Choice::Create(_) => {
            args.extend(["-c", name]);
            original.head.as_deref().unwrap()
        }
        Choice::Existing(e) => {
            args.extend(["--", name]);
            e.oid.as_str()
        }
    };
    run(&fresh.root, &args)?;
    ensure!(
        current(&fresh.root).as_deref() == Some(name)
            && head(&fresh.root).as_deref() == Some(expected),
        "Git changed the checkout during this operation. Check the branch and files before continuing."
    );
    Ok(name.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn repo() -> (tempfile::TempDir, String) {
        let dir = tempfile::Builder::new()
            .prefix("checkout-")
            .tempdir()
            .unwrap();
        let root = dir.path().to_str().unwrap().to_owned();
        run(&root, &["init", "-q", "-b", "main"]).unwrap();
        run(&root, &["config", "core.hooksPath", "NUL"]).unwrap();
        run(&root, &["commit", "--allow-empty", "-qm", "Initial"]).unwrap();
        (dir, root)
    }
    #[test]
    fn create_switch_and_reject_dirty_or_stale() {
        let (dir, root) = repo();
        let nested = dir.path().join("nested");
        fs::create_dir(&nested).unwrap();
        let p = list(nested.to_str().unwrap()).unwrap();
        assert_eq!(p.branch, "main");
        assert_eq!(
            apply(&p, &Choice::Create("feature/مرحبا".into())).unwrap(),
            "feature/مرحبا"
        );
        let next = list(&root).unwrap();
        let pick = Choice::Existing(
            next.entries
                .iter()
                .find(|e| e.name == "main")
                .unwrap()
                .clone(),
        );
        assert!(apply(&p, &Choice::Create("stale".into())).is_err());
        fs::write(nested.join("local.txt"), "unsent").unwrap();
        assert!(apply(&next, &pick).is_err());
        assert_eq!(
            fs::read_to_string(nested.join("local.txt")).unwrap(),
            "unsent"
        );
        fs::remove_file(nested.join("local.txt")).unwrap();
        assert_eq!(apply(&next, &pick).unwrap(), "main");
        run(&root, &["commit", "--allow-empty", "-qm", "main changed"]).unwrap();
        run(&root, &["switch", "-q", "feature/مرحبا"]).unwrap();
        assert!(apply(&next, &pick).is_err());
        assert_eq!(current(&root).unwrap(), "feature/مرحبا")
    }
    #[test]
    fn never_overwrites_an_ignored_file() {
        let (dir, root) = repo();
        run(&root, &["switch", "-qc", "tracked"]).unwrap();
        fs::write(dir.path().join("local.txt"), "from branch").unwrap();
        run(&root, &["add", "local.txt"]).unwrap();
        run(&root, &["commit", "-qm", "track file"]).unwrap();
        run(&root, &["switch", "-q", "main"]).unwrap();
        fs::write(dir.path().join(".git/info/exclude"), "local.txt\n").unwrap();
        fs::write(dir.path().join("local.txt"), "keep").unwrap();
        let p = list(&root).unwrap();
        assert_eq!(p.files, 0);
        let target = p
            .entries
            .iter()
            .find(|e| e.name == "tracked")
            .unwrap()
            .clone();
        assert!(apply(&p, &Choice::Existing(target)).is_err());
        assert_eq!(current(&root).unwrap(), "main");
        assert_eq!(
            fs::read_to_string(dir.path().join("local.txt")).unwrap(),
            "keep"
        )
    }
    #[test]
    fn invalid_names_and_occupied_branches_are_refused() {
        let (_dir, root) = repo();
        let mut p = list(&root).unwrap();
        for name in [
            "",
            "-f",
            "@{-1}",
            "../branch",
            "MAIN",
            "main/sub",
            "HEAD",
            "A B",
            "a/.b",
            "a//b",
            "test/",
            "x.lock",
            "a~",
            "a:",
            "a\nb",
        ] {
            assert!(p.create_error(name).is_some(), "{name}")
        }
        let busy = Entry {
            name: "other".into(),
            oid: p.head.clone().unwrap(),
            occupied: true,
        };
        p.entries.push(busy.clone());
        assert!(p.validate(&Choice::Existing(busy)).is_err())
    }
}
