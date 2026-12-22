//! Bounded project reads and explicit conflict-checked saves.
use super::*;
use anyhow::Context;
use std::{
    os::windows::fs::OpenOptionsExt,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use windows::{
    Win32::Storage::FileSystem::{
        FILE_SHARE_DELETE, FILE_SHARE_READ, REPLACE_FILE_FLAGS, ReplaceFileW,
    },
    core::{HSTRING, PCWSTR},
};
const SIZE: usize = 1_048_576;
const BOM: &[u8] = b"\xef\xbb\xbf";
static NONCE: AtomicU64 = AtomicU64::new(0);

pub enum Loaded {
    Folder(Vec<Entry>),
    Text(Document),
    Image,
}
#[derive(Clone, Debug)]
pub struct Document {
    pub path: PathBuf,
    pub root: PathBuf,
    pub text: Arc<str>,
    pub crlf: bool,
    pub read_only: bool,
    raw: Arc<[u8]>,
    complete: bool,
    identity: PathBuf,
}

fn checked(root: &Path, path: &Path) -> Result<PathBuf> {
    let path = path.canonicalize()?;
    anyhow::ensure!(
        path.starts_with(root.canonicalize()?),
        "Choose a file inside this project."
    );
    Ok(path)
}
fn bytes(file: &fs::File) -> Result<Vec<u8>> {
    let mut raw = Vec::new();
    file.take(SIZE as u64 + 1).read_to_end(&mut raw)?;
    Ok(raw)
}
pub fn open(root: &Path, path: &Path) -> Result<Loaded> {
    let actual = checked(root, path)?;
    if actual.is_dir() {
        return Ok(Loaded::Folder(browse(root, path)?));
    }
    if !actual.is_file() {
        bail!("Select a regular file.")
    }
    if matches!(
        extension(path).as_str(),
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp"
    ) {
        if actual.metadata()?.len() > 32 * 1024 * 1024 {
            bail!("Image previews are limited to 32 MB.")
        }
        return Ok(Loaded::Image);
    }
    let file = fs::File::open(&actual)?;
    let force_readonly = path.symlink_metadata()?.is_symlink() || extension(path) == "ps1";
    read_text(root, path, actual, file, force_readonly).map(Loaded::Text)
}

pub fn open_chat_text(root: &Path, path: &Path) -> Result<Document> {
    let file = super::links::open_local_preview(path)?;
    read_text(root, path, path.to_owned(), file, true)
}

pub fn open_referenced_text(root: &Path, path: &Path) -> Result<Document> {
    let file = super::links::open_referenced_file(path)?;
    read_text(root, path, path.to_owned(), file, true)
}

pub fn open_attachment_text(root: &Path, path: &Path) -> Result<Document> {
    let raw_s = path.to_string_lossy();
    let norm = raw_s
        .strip_prefix(r"\\?\UNC\")
        .map(|u| format!(r"\\{u}"))
        .or_else(|| raw_s.strip_prefix(r"\\?\").map(str::to_owned))
        .unwrap_or_else(|| raw_s.into_owned());
    let p = PathBuf::from(norm);
    let meta = fs::metadata(&p)?;
    if !meta.is_file() {
        bail!("Select a regular file.")
    }
    let file = fs::File::open(&p)?;
    read_text(root, &p, p.clone(), file, true)
}

fn read_text(
    root: &Path,
    path: &Path,
    actual: PathBuf,
    file: fs::File,
    force_readonly: bool,
) -> Result<Document> {
    let mut raw = bytes(&file)?;
    let truncated = raw.len() > SIZE;
    if truncated {
        raw.truncate(SIZE)
    }
    if raw.contains(&0) {
        bail!("This file contains binary data. Use the folder button to find it in Explorer.")
    }
    let content = raw.strip_prefix(BOM).unwrap_or(&raw);
    let string = String::from_utf8_lossy(content);
    let crlf = string.contains("\r\n");
    let mixed = crlf && string.split("\r\n").any(|line| line.contains('\n'));
    let readonly = truncated
        || mixed
        || matches!(string, std::borrow::Cow::Owned(_))
        || file.metadata()?.permissions().readonly()
        || force_readonly;
    let complete = !truncated && !matches!(string, std::borrow::Cow::Owned(_));
    let mut text = string.replace("\r\n", "\n");
    if truncated {
        text.push_str("\n… Preview limited to 1 MB")
    }
    Ok(Document {
        path: path.to_owned(),
        root: root.to_owned(),
        text: text.into(),
        crlf,
        read_only: readonly,
        raw: raw.into(),
        complete,
        identity: actual,
    })
}
fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}
pub fn language(path: &Path) -> String {
    match extension(path).as_str() {
        "rs" => "rust",
        "ts" | "mts" | "cts" => "typescript",
        "js" | "mjs" | "cjs" => "javascript",
        "py" => "python",
        "ps1" | "psm1" => "powershell",
        "cs" => "c#",
        "md" | "mkd" | "markdown" | "mdown" | "mkdn" => "markdown",
        "rb" => "ruby",
        "sh" | "zsh" => "bash",
        "yml" => "yaml",
        "h" | "cc" | "hpp" => "cpp",
        "htm" => "html",
        "" => "text",
        ext => ext,
    }
    .into()
}
impl Document {
    pub fn save(&self, text: &str) -> Result<Document> {
        if self.read_only {
            bail!("This preview is read-only.")
        }
        if text == self.text.as_ref() {
            return Ok(self.clone());
        }
        let target = checked(&self.root, &self.path)?;
        if target != self.identity || self.path.symlink_metadata()?.is_symlink() {
            bail!("The file location changed. Reopen the file before saving.")
        }
        let parent = target
            .parent()
            .context("Cannot find the parent directory")?;
        let raw = self.copy_bytes(text)?;
        let text = text.replace("\r\n", "\n");
        let temp = parent.join(format!(
            ".codex-{}-{}-{}.tmp",
            std::process::id(),
            chrono::Utc::now().timestamp_micros(),
            NONCE.fetch_add(1, Ordering::Relaxed)
        ));
        let mut staging = fs::File::create_new(&temp)?;
        let replace = (|| -> Result<()> {
            staging.write_all(&raw)?;
            staging.sync_all()?;
            drop(staging);
            let existing = fs::OpenOptions::new()
                .read(true)
                .share_mode((FILE_SHARE_READ | FILE_SHARE_DELETE).0)
                .open(&target)?;
            if bytes(&existing)?.as_slice() != &*self.raw {
                bail!(
                    "This file changed on disk. Copy your edits and reopen the file before saving."
                )
            }
            let dest = HSTRING::from(target.as_os_str());
            let stage = HSTRING::from(temp.as_os_str());
            // SAFETY: Both paths are live, NUL-terminated wide strings. We
            // request a same-directory replacement with no backup pointer.
            unsafe {
                ReplaceFileW(
                    &dest,
                    &stage,
                    PCWSTR::null(),
                    REPLACE_FILE_FLAGS(0),
                    None,
                    None,
                )
            }?;
            Ok(())
        })();
        if let Err(e) = replace {
            let _ = fs::remove_file(&temp);
            return Err(e);
        }
        Ok(Document {
            raw: raw.into(),
            text: text.into(),
            ..self.clone()
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn scratch(name: &str) -> PathBuf {
        let path = Path::new(r"D:\CodexRust\work").join(format!(
            "{name}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_micros()
        ));
        fs::create_dir(&path).unwrap();
        path
    }
    #[test]
    fn saves_bom_tabs_crlf_and_refuses_stale_writes() {
        let root = scratch("source-save");
        let path = root.join("hello.rs");
        fs::write(&path, b"\xef\xbb\xbflet a;\r\n\tfoo\r\n").unwrap();
        let Loaded::Text(doc) = open(&root, &path).unwrap() else {
            panic!()
        };
        assert!(doc.crlf);
        assert_eq!(language(&path), "rust");
        assert_eq!(doc.text.as_ref(), "let a;\n\tfoo\n");
        let saved = doc.save("let a;\n\tbar\n").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"\xef\xbb\xbflet a;\r\n\tbar\r\n");
        let saved = saved.save("let b;\n\tمرحبا 🦀\n").unwrap();
        assert_eq!(
            fs::read(&path).unwrap(),
            "\u{feff}let b;\r\n\tمرحبا 🦀\r\n".as_bytes()
        );
        fs::write(&path, b"newer").unwrap();
        assert!(saved.save("mine").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"newer");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn unknown_and_large_documents_are_never_silently_rewritten() {
        let root = scratch("source-bounds");
        let path = root.join("text.txt");
        for raw in [
            vec![0xff, 0xfc],
            vec![b'A'; SIZE + 20],
            b"\r\nhello\n".to_vec(),
        ] {
            fs::write(&path, &raw).unwrap();
            let Loaded::Text(doc) = open(&root, &path).unwrap() else {
                panic!()
            };
            assert!(doc.read_only);
            assert!(doc.save("truncated").is_err());
            assert_eq!(fs::read(&path).unwrap(), raw)
        }
        fs::write(&path, [0, 0, 0]).unwrap();
        assert!(open(&root, &path).is_err());
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap()
    }
}

/// Creation takes exactly one component underneath the folder on screen.
/// Reject alternate data streams, relative paths, device aliases and names
/// whose Win32-normalized spelling would differ from what was confirmed.
pub fn new_name(name: &str) -> Result<()> {
    anyhow::ensure!(!name.trim().is_empty(), "Enter a name.");
    anyhow::ensure!(
        name == name.trim() && !name.ends_with('.'),
        "Remove spaces at the edges and any final period."
    );
    anyhow::ensure!(name.encode_utf16().count() <= 255, "Choose a shorter name.");
    anyhow::ensure!(
        !name
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c)),
        "Enter a file name without a path or special characters."
    );
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || base
        .strip_prefix("COM")
        .or_else(|| base.strip_prefix("LPT"))
        .is_some_and(|tail| {
            matches!(
                tail,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        });
    anyhow::ensure!(
        !device && !name.eq_ignore_ascii_case(".git"),
        "Choose a different name. This name is reserved."
    );
    Ok(())
}

pub fn create(root: &Path, dir: &Path, name: &str, contents: Option<Vec<u8>>) -> Result<PathBuf> {
    new_name(name)?;
    let parent = checked(root, dir)?;
    anyhow::ensure!(parent.is_dir(), "Open a project folder first.");
    let dest = parent.join(name);
    let original = dir.join(name);
    let result = if let Some(data) = contents {
        anyhow::ensure!(data.len() <= SIZE, "The editor supports files up to 1 MB.");
        let mut temp = tempfile::Builder::new()
            .prefix(".codex-edit-")
            .tempfile_in(&parent)?;
        temp.write_all(&data)?;
        temp.as_file_mut().sync_all()?;
        temp.persist_noclobber(&dest)
            .map(|_| ())
            .map_err(|e| e.error)
    } else {
        fs::create_dir(&dest)
    };
    if let Err(e) = result {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            bail!("That name is taken. Choose a different one.")
        }
        return Err(e.into());
    }
    Ok(original)
}

impl Document {
    pub fn copy_bytes(&self, text: &str) -> Result<Vec<u8>> {
        anyhow::ensure!(
            self.complete,
            "This file cannot be saved as UTF-8 from a preview."
        );
        if text == self.text.as_ref() {
            return Ok(self.raw.to_vec());
        }
        anyhow::ensure!(!self.read_only, "This preview is read-only.");
        let mut raw = Vec::new();
        if self.raw.starts_with(BOM) {
            raw.extend_from_slice(BOM)
        }
        let text = text.replace("\r\n", "\n");
        if self.crlf {
            raw.extend_from_slice(text.replace('\n', "\r\n").as_bytes())
        } else {
            raw.extend_from_slice(text.as_bytes())
        }
        anyhow::ensure!(
            raw.len() <= SIZE,
            "Edits larger than 1 MB need to be saved in an external editor."
        );
        Ok(raw)
    }
    pub fn can_copy(&self) -> bool {
        self.complete
    }
}

#[cfg(test)]
mod create_tests {
    use super::*;
    #[test]
    fn creates_a_new_file_with_exact_bytes_and_no_clobber() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path();
        let dir = create(root, root, "مجلد", None).unwrap();
        let data = b"\xef\xbb\xbfhello\r\n";
        let file = create(root, &dir, "note.md", Some(data.to_vec())).unwrap();
        assert!(create(root, &dir, "NOTE.md", Some(b"bad".to_vec())).is_err());
        assert!(create(root, &dir, "note.md", None).is_err());
        let Loaded::Text(doc) = open(root, &file).unwrap() else {
            panic!()
        };
        assert_eq!(doc.copy_bytes("new\n").unwrap(), b"\xef\xbb\xbfnew\r\n");
        assert_eq!(fs::read(file).unwrap(), data);
        let outside = tempfile::tempdir().unwrap();
        assert!(create(root, outside.path(), "no", Some(vec![])).is_err());
        assert!(!outside.path().join("no").exists())
    }
    #[test]
    fn rejects_hidden_path_changes_and_windows_devices() {
        for name in [
            ".",
            "..",
            "a/b",
            "\\",
            "dir\\name",
            "c:thing",
            " NUL",
            "con",
            "Aux.LOG",
            "COM1.txt",
            "Lpt¹.cfg",
            "file.",
            ".git",
            "file:stream",
            "x\0y",
            "NUL .rs",
            "*.rs",
        ] {
            assert!(new_name(name).is_err(), "{name}")
        }
        for name in ["nulled.rs", "café.md", "main.rs", ".env", "COM12", "🪴.txt"] {
            assert!(new_name(name).is_ok())
        }
    }
}
