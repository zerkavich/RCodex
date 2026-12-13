//! Manually saved bookmarks in the Rust browser's own Windows user profile.
//! Never import another browser's history or cookies.
use super::{allowed, host};
use crate::{recovery::transform, transport::DATA};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};

const PURPOSE: &[u8] = b"CodexRust/Browser/Bookmarks/v1";
const LIMIT: u64 = 4 * 1024 * 1024;
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Bookmark {
    pub id: String,
    pub name: String,
    pub url: String,
    pub folder: String,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default, Copy)]
pub enum Bar {
    Always,
    #[default]
    NewTab,
    Never,
}
impl Bar {
    pub fn visible(self, empty: bool) -> bool {
        self == Self::Always || self == Self::NewTab && empty
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Always => "Always show",
            Self::Never => "Always hide",
            Self::NewTab => "Only on new tabs",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Always => Self::NewTab,
            Self::NewTab => Self::Never,
            Self::Never => Self::Always,
        }
    }
}
#[derive(Default)]
pub struct Library {
    pub items: Vec<Bookmark>,
    pub error: Option<String>,
    path: Option<PathBuf>,
    signature: Option<[u8; 32]>,
    failed: bool,
}
fn read(path: &PathBuf) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            ensure!(
                meta.is_file() && meta.len() <= LIMIT + 65536,
                "Unexpected bookmark library."
            );
            Ok(Some(fs::read(path)?))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
impl Library {
    pub fn open() -> Self {
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--qa") {
            return Self::default();
        }
        Self::load(PathBuf::from(DATA).join("bookmarks.dat"))
    }
    fn load(file: PathBuf) -> Self {
        let mut this = Self {
            path: Some(file.clone()),
            ..Self::default()
        };
        let mut go = || -> Result<()> {
            let Some(data) = read(&file)? else {
                return Ok(());
            };
            this.signature = Some(Sha256::digest(&data).into());
            let bytes = transform(&data, PURPOSE, false)?;
            let items: Vec<Bookmark> = serde_json::from_slice(&bytes)?;
            ensure!(
                items.iter().all(|b| allowed(&b.url)),
                "A bookmark cannot be opened."
            );
            this.items = items;
            Ok(())
        };
        if let Err(e) = go() {
            this.error = Some(format!("Unable to open bookmarks. {e}"));
            this.failed = true
        }
        this
    }
    pub fn get(&self, id: &str) -> Option<&Bookmark> {
        self.items.iter().find(|b| b.id == id)
    }
    pub fn entry(&self, name: &str, url: &str) -> Bookmark {
        self.items
            .iter()
            .find(|b| b.url == url)
            .cloned()
            .unwrap_or_else(|| Bookmark {
                name: name.to_owned(),
                url: url.to_owned(),
                ..Bookmark::default()
            })
    }
    pub fn save(&mut self, mut entry: Bookmark) -> Result<()> {
        entry.url = entry.url.trim().to_owned();
        ensure!(
            entry.url.len() <= 12_000 && allowed(&entry.url),
            "Enter a valid HTTP or HTTPS address."
        );
        entry.name = crate::model::one_line(&entry.name, 180);
        entry.folder = crate::model::one_line(&entry.folder, 70);
        if entry.name.is_empty() {
            entry.name = host(&entry.url)
        }
        let mut items = self.items.clone();
        if entry.id.is_empty() {
            entry.id = uuid::Uuid::new_v4().to_string();
            items.push(entry)
        } else {
            let current = items
                .iter_mut()
                .find(|b| b.id == entry.id)
                .context("The bookmark was removed.")?;
            *current = entry;
        }
        self.commit(items)
    }
    pub fn remove(&mut self, id: &str) -> Result<()> {
        ensure!(self.get(id).is_some(), "The bookmark no longer exists.");
        self.commit(self.items.iter().filter(|b| b.id != id).cloned().collect())
    }
    fn commit(&mut self, items: Vec<Bookmark>) -> Result<()> {
        ensure!(
            !self.failed,
            "Close and reopen the app to reload bookmarks."
        );
        if let Some(path) = &self.path {
            let bytes = serde_json::to_vec(&items)?;
            ensure!(
                bytes.len() as u64 <= LIMIT,
                "This bookmark library is full."
            );
            let enc = transform(&bytes, PURPOSE, true)?;
            let current = read(path)?.map(|v| <[u8; 32]>::from(Sha256::digest(&v)));
            ensure!(
                current == self.signature,
                "Bookmarks changed in another window. Reopen the app to load those changes."
            );
            let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
            if let Err(err) = fs::write(&tmp, &enc).and_then(|_| fs::rename(&tmp, path)) {
                let _ = fs::remove_file(tmp);
                return Err(err.into());
            }
            self.signature = Some(Sha256::digest(&enc).into());
        }
        self.items = items;
        self.error = None;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn save_edit_and_remove_bookmarks_while_rejecting_a_stale_writer() {
        let path = PathBuf::from(r"D:\CodexRust\work")
            .join(format!("book-test-{}.dat", uuid::Uuid::new_v4()));
        let mut a = Library::load(path.clone());
        let mut b = Library::load(path.clone());
        assert!(a.save(a.entry("Invalid", "file:///D:/private")).is_err());
        a.save(a.entry("", "https://example.com/demo")).unwrap();
        let mut c = Library::load(path.clone());
        let mut item = c.entry("Test", "https://example.com/demo");
        assert_eq!(item.name, "example.com");
        item.name = "My example".into();
        item.folder = "Tests".into();
        c.save(item.clone()).unwrap();
        assert!(b.save(b.entry("Conflict", "https://example.org/")).is_err());
        let mut d = Library::load(path.clone());
        assert_eq!(d.items, vec![item.clone()]);
        d.remove(&item.id).unwrap();
        assert!(Library::load(path.clone()).items.is_empty());
        fs::remove_file(path).unwrap()
    }
}
