//! Account-scoped unsent drafts. Files are encrypted using the current Windows
//! user's DPAPI profile. No API keys, server messages, attachments or browser
//! state enter these files. The attachment list contains paths, not copies.
use crate::{
    model::{Chat, Draft},
    transport::DATA,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB as Blob, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
};

const MAX: usize = 8 * 1024 * 1024;
pub(crate) fn transform(bytes: &[u8], extra: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    fn blob(b: &[u8]) -> Blob {
        Blob {
            cbData: b.len() as u32,
            pbData: b.as_ptr().cast_mut(),
        }
    }
    ensure!(
        !bytes.is_empty() && bytes.len() <= MAX + 65536 && extra.len() <= 128,
        "Invalid recovery data size."
    );
    let input = blob(bytes);
    let entropy = blob(extra);
    let mut out = Blob::default();
    // SAFETY: both input slices stay live through the synchronous call. DPAPI
    // allocates the output with LocalAlloc. Do not use a machine-wide key.
    let ok = unsafe {
        if encrypt {
            CryptProtectData(
                &input,
                null(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    ensure!(
        !out.pbData.is_null(),
        "Windows returned an empty recovery buffer."
    );
    // SAFETY: on success DPAPI returns cbData valid bytes. The slice does not
    // escape this block. Release the Windows allocation on either path.
    let data = unsafe {
        let copy = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        copy
    };
    Ok(data)
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Record {
    pub id: String,
    pub thread: Option<String>,
    pub title: String,
    pub dir: String,
    pub draft: Draft,
    pub edited: i64,
}
#[derive(Default)]
pub struct Shelf {
    folder: PathBuf,
    account: String,
    pub entries: BTreeMap<String, Record>,
    pub warning: Option<String>,
    pub error: Option<String>,
}
impl Shelf {
    pub fn connect(&mut self, identity: Option<&str>) -> bool {
        let Some(key) = identity else { return false };
        let account = format!(
            "{:x}",
            Sha256::digest(format!("CodexRust/local-draft/1/{key}"))
        );
        if account == self.account {
            return false;
        }
        *self = Self::read(&Path::new(DATA).join("drafts"), account);
        true
    }
    pub fn connected(&self) -> bool {
        !self.account.is_empty()
    }
    #[cfg(debug_assertions)]
    pub fn fixture(parent: &Path) -> Self {
        Self::read(parent, "qa-local".into())
    }
    fn read(parent: &Path, account: String) -> Self {
        let mut state = Self {
            folder: parent.join(&account),
            account,
            ..Self::default()
        };
        if !state.folder.exists() {
            return state;
        }
        let Ok(files) = fs::read_dir(&state.folder) else {
            state.warning = Some("Could not open your local drafts folder.".into());
            return state;
        };
        for file in files.flatten() {
            let path = file.path();
            if path.extension().is_none_or(|s| s != "draft") {
                continue;
            }
            if let Ok(record) = state.decode(&path) {
                state.entries.insert(record.id.clone(), record);
            } else {
                state.warning = Some(
                    "One or more drafts could not be decrypted. The files are unchanged.".into(),
                )
            }
        }
        state
    }
    fn decode(&self, path: &Path) -> Result<Record> {
        let meta = fs::symlink_metadata(path)?;
        ensure!(
            meta.is_file() && meta.len() <= MAX as u64 + 65536,
            "Unexpected draft file."
        );
        let plain = transform(&fs::read(path)?, self.account.as_bytes(), false)?;
        let item: Record = serde_json::from_slice(&plain)?;
        ensure!(
            uuid::Uuid::try_parse(&item.id).is_ok() && path.file_stem() == Some(item.id.as_ref()),
            "Unexpected draft identifier."
        );
        Ok(item)
    }
    fn file(&self, id: &str) -> Result<PathBuf> {
        ensure!(
            self.connected() && uuid::Uuid::try_parse(id).is_ok(),
            "Invalid local draft identifier."
        );
        Ok(self.folder.join(format!("{id}.draft")))
    }
    pub fn refresh(&mut self, keep: impl Fn(&str) -> bool) {
        if !self.connected() {
            return;
        }
        let Some(parent) = self.folder.parent() else {
            return;
        };
        let mut read = Self::read(parent, self.account.clone());
        // Keep this window's baseline while a local editor is in use.
        read.entries.retain(|id, _| !keep(id));
        self.entries.retain(|id, _| keep(id));
        self.entries.extend(read.entries);
        self.warning = read.warning;
    }
    fn unchanged(&self, id: &str) -> Result<()> {
        let path = self.file(id)?;
        if let Some(base) = self.entries.get(id) {
            ensure!(
                self.decode(&path).is_ok_and(|current| &current == base),
                "Another window changed this draft. Both versions were left intact."
            )
        } else {
            ensure!(
                !path.try_exists()?,
                "A saved draft already exists with this ID."
            )
        }
        Ok(())
    }
    fn put(&mut self, item: Record) -> Result<()> {
        let dest = self.file(&item.id)?;
        let bytes = serde_json::to_vec(&item)?;
        ensure!(bytes.len() <= MAX, "Draft exceeds the 8 MB recovery limit.");
        let data = transform(&bytes, self.account.as_bytes(), true)
            .context("Windows could not protect the draft.")?;
        fs::create_dir_all(&self.folder)?;
        let tmp = self.folder.join(format!("{}.tmp", uuid::Uuid::new_v4()));
        let mut fd = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp)?;
        let written = fd.write_all(&data).and_then(|_| fd.sync_all());
        drop(fd);
        if let Err(err) = written
            .map_err(anyhow::Error::from)
            .and_then(|_| self.unchanged(&item.id))
            .and_then(|_| Ok(fs::rename(&tmp, &dest)?))
        {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        self.entries.insert(item.id.clone(), item);
        Ok(())
    }
    pub fn remove(&mut self, id: &str) -> Result<bool> {
        if !self.entries.contains_key(id) {
            return Ok(false);
        }
        self.unchanged(id)?;
        if let Err(err) = fs::remove_file(self.file(id)?)
            && err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(err.into());
        }
        self.entries.remove(id);
        Ok(true)
    }
    pub fn sync(&mut self, key: &str, chat: &Chat, enabled: bool) -> Result<bool> {
        if !self.connected() || chat.temporary.is_some() {
            return Ok(false);
        }
        let id = &chat.draft_id;
        if chat.draft.empty() {
            return self.remove(id);
        }
        if !enabled {
            return Ok(false);
        }
        let existing = self.entries.get(id);
        let thread = (!key.starts_with('@')).then_some(key);
        if existing.is_some_and(|item| {
            item.thread.as_deref() == thread
                && item.dir == chat.info.cwd
                && item.draft == chat.draft
        }) {
            return Ok(false);
        }
        let item = Record {
            id: id.clone(),
            thread: thread.map(Into::into),
            title: chat.info.title.clone(),
            dir: chat.info.cwd.clone(),
            draft: chat.draft.clone(),
            edited: chrono::Utc::now().timestamp(),
        };
        self.put(item)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protected_drafts_are_account_scoped_round_trip_and_clear() {
        let parent =
            Path::new(r"D:\CodexRust\work").join(format!("recovery-{}", uuid::Uuid::new_v4()));
        let mut chat = Chat::new(Default::default());
        chat.draft.text = "private-text-sample 🦀".into();
        chat.draft.files.push(r"D:\Private\setting.md".into());
        chat.draft
            .skills
            .push(("Example".into(), "app://example".into()));
        let mut shelf = Shelf::read(&parent, "first".into());
        assert!(!shelf.sync("@1", &chat, false).unwrap());
        assert!(shelf.sync("@1", &chat, true).unwrap());
        assert!(!shelf.sync("@1", &chat, true).unwrap());
        let raw = fs::read(shelf.file(&chat.draft_id).unwrap()).unwrap();
        assert!(!raw.windows(12).any(|w| w == b"private-text"));
        assert!(transform(&raw, b"second", false).is_err());
        assert!(Shelf::read(&parent, "second".into()).entries.is_empty());
        let mut loaded = Shelf::read(&parent, "first".into());
        assert_eq!(loaded.entries[&chat.draft_id].draft, chat.draft);
        chat.draft.text.push('!');
        assert!(loaded.sync("thread", &chat, true).unwrap());
        assert_eq!(
            Shelf::read(&parent, "first".into()).entries[&chat.draft_id]
                .thread
                .as_deref(),
            Some("thread")
        );
        assert!(shelf.remove(&chat.draft_id).is_err());
        assert!(shelf.sync("other", &chat, true).is_err());
        shelf.refresh(|_| false);
        assert_eq!(
            shelf.entries[&chat.draft_id].thread.as_deref(),
            Some("thread")
        );
        chat.draft = Draft::default();
        assert!(loaded.sync("thread", &chat, true).unwrap());
        assert!(Shelf::read(&parent, "first".into()).entries.is_empty());
        fs::remove_dir(&loaded.folder).unwrap();
        fs::remove_dir(parent).unwrap()
    }

    #[test]
    fn per_chat_and_new_chat_drafts_persist_independently_and_clear() {
        let parent =
            Path::new(r"D:\CodexRust\work").join(format!("per-chat-drafts-{}", uuid::Uuid::new_v4()));
        let mut shelf = Shelf::read(&parent, "acct".into());

        let mut chat_a = Chat::new(Default::default());
        chat_a.info.cwd = r"D:\ProjA".into();
        chat_a.draft.text = "draft for A".into();
        chat_a.draft.files.push(r"D:\ProjA\pasted-text-1.txt".into());

        let mut chat_b = Chat::new(Default::default());
        chat_b.info.cwd = r"D:\ProjB".into();
        chat_b.draft.text = "draft for B".into();

        let mut new_chat = Chat::new(Default::default());
        new_chat.info.cwd = r"D:\ProjA".into();
        new_chat.draft.text = "unsent new chat".into();

        assert!(shelf.sync("thread-a", &chat_a, true).unwrap());
        assert!(shelf.sync("thread-b", &chat_b, true).unwrap());
        assert!(shelf.sync("@1", &new_chat, true).unwrap());
        // No redundant disk write when unchanged
        assert!(!shelf.sync("thread-a", &chat_a, true).unwrap());

        let reloaded = Shelf::read(&parent, "acct".into());
        assert_eq!(reloaded.entries.len(), 3);
        let rec_a = reloaded
            .entries
            .values()
            .find(|r| r.thread.as_deref() == Some("thread-a"))
            .unwrap();
        assert_eq!(rec_a.draft, chat_a.draft);
        let rec_b = reloaded
            .entries
            .values()
            .find(|r| r.thread.as_deref() == Some("thread-b"))
            .unwrap();
        assert_eq!(rec_b.draft.text, "draft for B");
        let rec_new = reloaded
            .entries
            .values()
            .find(|r| r.thread.is_none())
            .unwrap();
        assert_eq!(rec_new.draft.text, "unsent new chat");

        // Sending chat_a clears only thread-a
        chat_a.draft = Draft::default();
        assert!(shelf.sync("thread-a", &chat_a, true).unwrap());
        let after_send = Shelf::read(&parent, "acct".into());
        assert_eq!(after_send.entries.len(), 2);
        assert!(
            after_send
                .entries
                .values()
                .all(|r| r.thread.as_deref() != Some("thread-a"))
        );

        let _ = fs::remove_dir_all(&parent);
    }

    #[test]
    fn drafts_persist_across_restart_for_empty_email_identity() {
        let parent =
            Path::new(r"D:\CodexRust\work").join(format!("recovery-restart-{}", uuid::Uuid::new_v4()));
        let scope = "true|apiKey|||acct-1";
        let account = format!("{:x}", Sha256::digest(format!("CodexRust/local-draft/1/{scope}")));

        let mut writer = Shelf::read(&parent, account.clone());
        let mut chat = Chat::new(Default::default());
        chat.info.cwd = r"D:\Project".into();
        chat.info.title = "Restart check".into();
        chat.draft.text = "unsent after restart".into();
        let draft_id = chat.draft_id.clone();
        assert!(writer.sync("thread-xyz", &chat, true).unwrap());
        drop(writer);

        // Simulate a fresh process re-reading the DPAPI shelf for the same scope.
        let reader = Shelf::read(&parent, account);
        assert!(reader.warning.is_none());
        let rec = reader.entries.get(&draft_id).expect("draft survived restart");
        assert_eq!(rec.thread.as_deref(), Some("thread-xyz"));
        assert_eq!(rec.draft.text, "unsent after restart");
        let _ = fs::remove_dir_all(&parent);
    }
}
