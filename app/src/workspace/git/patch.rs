//! Apply one explicitly selected message to the working tree. Derive headers
//! from checked project paths, validate hunks, ask Git for a second path list,
//! and recheck each file at confirmation time. No staging or partial rejects.
use super::*;
use crate::model::edits::{Kind, Set};
use crate::workspace::document;
use std::collections::HashSet;
use std::os::windows::fs::MetadataExt;

#[derive(Debug, PartialEq, Eq)]
struct State {
    digest: [u8; 32],
    canonical: [u8; 32],
    attrs: u32,
}
#[derive(Debug)]
pub struct Target {
    pub relative: String,
    pub action: &'static str,
    pub path: PathBuf,
    key: String,
    before: Option<State>,
}
#[derive(Debug)]
pub struct Prepared {
    root: String,
    dir: String,
    patch: Vec<u8>,
    pub undo: bool,
    pub files: Vec<Target>,
}
fn state(root: &Path, key: &str) -> Result<Option<State>> {
    let mut path = root.to_owned();
    for part in key.split('/') {
        document::new_name(part)?;
        path.push(part);
        match path.symlink_metadata() {
            Ok(meta) => {
                ensure!(
                    meta.file_attributes() & 0x400 == 0,
                    "This file or folder is a link. Open the real project folder first."
                );
                ensure!(
                    !meta.permissions().readonly() || meta.is_dir(),
                    "File is read-only."
                );
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        }
    }
    let file = fs::File::open(path)?;
    let info = file.metadata()?;
    ensure!(
        info.is_file() && info.len() <= 8_388_608,
        "Only regular files under 8 MB are supported."
    );
    let mut data = Vec::new();
    file.take(8_388_609).read_to_end(&mut data)?;
    ensure!(
        data.len() <= 8_388_608 && !data.contains(&0),
        "Binary or large file. Review this change manually."
    );
    let text = std::str::from_utf8(&data).context("Only UTF-8 files are supported.")?;
    Ok(Some(State {
        digest: Sha256::digest(&data).into(),
        canonical: Sha256::digest(text.replace("\r\n", "\n").as_bytes()).into(),
        attrs: info.file_attributes(),
    }))
}
fn root(dir: &str) -> Result<String> {
    let value = trim(
        run(dir, &["rev-parse", "--show-toplevel"])
            .context("Open a Git repository to undo or reapply edits.")?,
    );
    ensure!(
        !value.is_empty()
            && Path::new(&value).is_absolute()
            && Path::new(dir)
                .canonicalize()?
                .starts_with(Path::new(&value).canonicalize()?),
        "Git returned a different working directory."
    );
    Ok(value)
}
fn numbers(field: Option<&str>, prefix: char) -> Option<usize> {
    let field = field?.strip_prefix(prefix)?;
    let (a, b) = field.split_once(',').unwrap_or((field, "1"));
    a.parse::<u32>().ok()?;
    b.parse::<usize>().ok()
}
fn validate(hunks: &str) -> Result<()> {
    ensure!(!hunks.contains('\0'), "Binary data cannot be applied.");
    let (mut left, mut right, mut changed, mut last_was_line) = (0usize, 0usize, false, false);
    for row in hunks.lines() {
        if let Some(header) = row.strip_prefix("@@ ") {
            ensure!(left == 0 && right == 0, "An edit is incomplete.");
            let mut words = header.split_ascii_whitespace();
            left = numbers(words.next(), '-').context("Invalid original line range.")?;
            right = numbers(words.next(), '+').context("Invalid edited line range.")?;
            ensure!(
                words.next() == Some("@@") && (left > 0 || right > 0),
                "Invalid diff section."
            );
            last_was_line = false;
            continue;
        }
        if last_was_line && row == "\\ No newline at end of file" {
            last_was_line = false;
            continue;
        }
        match row.as_bytes().first() {
            Some(b' ') if left > 0 && right > 0 => {
                left -= 1;
                right -= 1
            }
            Some(b'-') if left > 0 => {
                changed = true;
                left -= 1
            }
            Some(b'+') if right > 0 => {
                changed = true;
                right -= 1
            }
            _ => bail!("This edit has an unsupported patch format."),
        }
        last_was_line = true
    }
    ensure!(
        changed && left == 0 && right == 0,
        "Incomplete or empty patch. Review the file manually."
    );
    Ok(())
}
impl Prepared {
    pub fn prepare(dir: &str, set: &Set, undo: bool) -> Result<Self> {
        ensure!(
            set.omitted == 0 && !set.files.is_empty() && set.files.len() <= 256,
            "Select an edit containing up to 256 complete files."
        );
        let root = root(dir)?;
        let project = Path::new(dir);
        let prefix = trim(run(dir, &["rev-parse", "--show-prefix"])?);
        let mut files = vec![];
        let mut text = String::new();
        let mut names = HashSet::new();
        for edit in &set.files {
            ensure!(
                edit.complete && !matches!(edit.kind, Kind::Move | Kind::Unknown),
                "Renamed or incomplete files need a manual review."
            );
            let source = Path::new(&edit.path);
            let rel = if source.is_absolute() {
                source
                    .strip_prefix(project)
                    .context("Only changes in this project can be applied.")?
                    .to_string_lossy()
                    .into_owned()
            } else {
                edit.path.clone()
            };
            let relative = rel.replace('\\', "/");
            let key = format!("{prefix}{relative}");
            ensure!(
                safe_name(&relative) && safe_name(&key),
                "The patch contains a path outside the project."
            );
            for part in key.split('/') {
                document::new_name(part)?
            }
            ensure!(
                names.insert(key.to_lowercase()),
                "The edit lists the same file twice."
            );
            let before = state(Path::new(&root), &key)?;
            let action = match (edit.kind, undo) {
                (Kind::Add, true) | (Kind::Delete, false) => "Remove",
                (Kind::Add, false) | (Kind::Delete, true) => "Create",
                _ => "Update",
            };
            if action == "Create" {
                ensure!(before.is_none(), "File already exists: {relative}")
            } else {
                ensure!(before.is_some(), "File is missing: {relative}")
            }
            if action == "Remove"
                && let Some(current) = &before
            {
                let expected: [u8; 32] =
                    Sha256::digest(edit.content.replace("\r\n", "\n").as_bytes()).into();
                ensure!(
                    expected == current.canonical,
                    "{relative} has additional changes and cannot be removed."
                );
            }
            let hunks = edit.hunks();
            validate(&hunks)?;
            text.push_str(&format!("diff --git \"a/{key}\" \"b/{key}\"\n"));
            if edit.kind == Kind::Add {
                text.push_str("new file mode 100644\n")
            }
            if edit.kind == Kind::Delete {
                text.push_str("deleted file mode 100644\n")
            }
            if edit.kind == Kind::Add {
                text.push_str("--- /dev/null\n")
            } else {
                text.push_str(&format!("--- \"a/{key}\"\n"))
            }
            if edit.kind == Kind::Delete {
                text.push_str("+++ /dev/null\n")
            } else {
                text.push_str(&format!("+++ \"b/{key}\"\n"))
            }
            text.push_str(&hunks.replace("\r\n", "\n"));
            if !text.ends_with('\n') {
                text.push('\n')
            }
            files.push(Target {
                path: project.join(&relative),
                relative,
                action,
                before,
                key,
            })
        }
        let bytes = text.into_bytes();
        ensure!(
            bytes.len() <= BYTES as usize,
            "Edit too large for a single patch."
        );
        let stats = command(
            &root,
            &["apply", "--numstat", "-z", "-"],
            Some(bytes.clone()),
            false,
        )?;
        let checked = stats
            .split_terminator('\0')
            .filter_map(|v| v.splitn(3, '\t').nth(2))
            .collect::<Vec<_>>();
        ensure!(
            checked.len() == files.len()
                && checked
                    .iter()
                    .zip(&files)
                    .all(|(name, file)| *name == file.key),
            "Git reported unexpected files. No changes were made."
        );
        let result = Self {
            root,
            dir: dir.into(),
            patch: bytes,
            undo,
            files,
        };
        result.apply(true)?;
        Ok(result)
    }
    fn apply(&self, check: bool) -> Result<()> {
        let mut args = vec![
            "-c",
            "apply.ignoreWhitespace=no",
            "apply",
            "--whitespace=nowarn",
        ];
        if self.undo {
            args.push("--reverse")
        }
        if check {
            args.push("--check")
        }
        args.push("-");
        command(&self.root, &args, Some(self.patch.clone()), false)?;
        Ok(())
    }
    pub fn execute(&self) -> Result<()> {
        ensure!(
            root(&self.dir)? == self.root,
            "The project moved. Review changes again."
        );
        self.apply(true)?;
        for file in &self.files {
            let current = state(Path::new(&self.root), &file.key)?;
            ensure!(
                current == file.before,
                "{} changed since the preview. Review the file again.",
                file.relative
            )
        }
        self.apply(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn example() -> (tempfile::TempDir, String, Arc<Set>) {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let dir = root.join("Sub folder");
        fs::create_dir(&dir).unwrap();
        let parent = root.to_str().unwrap();
        run(parent, &["init", "-q", "-b", "main"]).unwrap();
        run(parent, &["config", "core.autocrlf", "false"]).unwrap();
        fs::write(dir.join("work.rs"), "a\nold\nend\n").unwrap();
        fs::write(dir.join("obsolete"), "obsolete\n").unwrap();
        fs::write(root.join("staged"), "untouched").unwrap();
        run(parent, &["add", "."]).unwrap();
        run(parent, &["commit", "-qm", "base"]).unwrap();
        fs::write(root.join("staged"), "staged change").unwrap();
        run(parent, &["add", "staged"]).unwrap();
        fs::write(dir.join("work.rs"), "a\nnew\nend\n").unwrap();
        fs::write(dir.join("new él.rs"), "hello\nlast").unwrap();
        fs::remove_file(dir.join("obsolete")).unwrap();
        let data = json!([
            {"path":dir.join("work.rs"),"kind":{"type":"update"},"diff":"@@ -1,3 +1,3 @@\n a\n-old\n+new\n end\n"},
            {"path":"new él.rs","kind":{"type":"add"},"diff":"hello\nlast"},
            {"path":"obsolete","kind":{"type":"delete"},"diff":"obsolete\n"}]);
        (
            folder,
            dir.to_string_lossy().into_owned(),
            Set::parse(data.as_array().unwrap()),
        )
    }
    #[test]
    fn undo_reapply_roundtrip_subfolder_does_not_touch_staging() {
        let (_tmp, dir, edits) = example();
        let path = Path::new(&dir);
        let index = index_version(&dir).unwrap();
        let preview = Prepared::prepare(&dir, &edits, true).unwrap();
        assert!(!path.join("obsolete").exists());
        preview.execute().unwrap();
        assert_eq!(fs::read(path.join("work.rs")).unwrap(), b"a\nold\nend\n");
        assert_eq!(fs::read(path.join("obsolete")).unwrap(), b"obsolete\n");
        assert!(!path.join("new él.rs").exists());
        assert_eq!(index, index_version(&dir).unwrap());
        Prepared::prepare(&dir, &edits, false)
            .unwrap()
            .execute()
            .unwrap();
        assert_eq!(fs::read(path.join("work.rs")).unwrap(), b"a\nnew\nend\n");
        assert_eq!(fs::read(path.join("new él.rs")).unwrap(), b"hello\nlast");
        assert!(!path.join("obsolete").exists());
        assert_eq!(index, index_version(&dir).unwrap());
    }
    #[test]
    fn refusing_a_stale_patch_does_not_modify_other_files() {
        let (_tmp, dir, edits) = example();
        let path = Path::new(&dir);
        let preview = Prepared::prepare(&dir, &edits, true).unwrap();
        fs::write(path.join("work.rs"), "preface\na\nnew\nend\n").unwrap();
        assert!(preview.execute().is_err());
        assert_eq!(
            fs::read(path.join("work.rs")).unwrap(),
            b"preface\na\nnew\nend\n"
        );
        assert!(path.join("new él.rs").exists());
        assert!(!path.join("obsolete").exists());
    }
    #[test]
    fn malformed_patches_and_escaped_paths_are_rejected() {
        assert!(validate("@@ -1 +1 @@\n-ok\n+ok\ndiff --git a/another b/another\n").is_err());
        assert!(validate("@@ -1,2 +1 @@\n-old\n+new\n").is_err());
        let (_tmp, dir, _) = example();
        for name in [
            "../staged",
            ".git/config",
            r"..\escape",
            "work.rs:stream",
            "a\r\n+++ b/evil",
        ] {
            let val = json!([{"path":name,"kind":{"type":"delete"},"diff":"no\n"}]);
            assert!(Prepared::prepare(&dir, &Set::parse(val.as_array().unwrap()), true).is_err())
        }
    }
}
