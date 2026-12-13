//! Each conversation owns a distinct live tab set, including its own undo-close
//! stack. Only explicit opt-in enables on-disk snapshots. The disk copy has no
//! cookies, DOM, POST data, screenshots, form values or navigation stacks.
use super::*;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{ErrorKind, Write},
    path::Path,
};
const MAX_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Group {
    tabs: Vec<Tab>,
    active: usize,
    closed: Vec<String>,
    open: bool,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Address {
    title: String,
    alias: String,
    url: String,
    zoom: f64,
    muted: bool,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Saved {
    active: usize,
    tabs: Vec<Address>,
    updated: i64,
}
#[derive(Default)]
pub(super) struct Groups {
    owner: String,
    hidden: HashMap<String, Group>,
    store: Option<Archive>,
}
struct Archive {
    path: PathBuf,
    entropy: String,
    sha: Option<[u8; 32]>,
    sessions: BTreeMap<String, Saved>,
    baseline: BTreeMap<String, Saved>,
    dirty: bool,
}
fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    let meta = match fs::symlink_metadata(path) {
        Ok(value) => value,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    ensure!(
        meta.is_file() && meta.len() <= MAX_BYTES + 65536,
        "Unexpected saved browser session."
    );
    Ok(Some(fs::read(path)?))
}
impl Archive {
    fn open(dir: &Path, account: &str) -> Result<Self> {
        let entropy = format!(
            "{:x}",
            Sha256::digest(format!("CodexRust/Browser/1/{account}"))
        );
        let path = dir.join(format!("{entropy}.tabs"));
        let mut archive = Self {
            entropy,
            path,
            sha: None,
            sessions: BTreeMap::new(),
            baseline: BTreeMap::new(),
            dirty: false,
        };
        if let Some(bytes) = read(&archive.path)? {
            archive.sha = Some(Sha256::digest(&bytes).into());
            archive.sessions = archive.decode(&bytes)?;
            archive.baseline = archive.sessions.clone()
        }
        Ok(archive)
    }
    fn decode(&self, bytes: &[u8]) -> Result<BTreeMap<String, Saved>> {
        let data = crate::recovery::transform(bytes, self.entropy.as_bytes(), false)?;
        let sessions: BTreeMap<String, Saved> = serde_json::from_slice(&data)?;
        ensure!(
            sessions.values().all(|v| v.active < v.tabs.len()
                && v.tabs.len() <= 64
                && v.tabs.iter().all(|t| (t.url.is_empty() || allowed(&t.url))
                    && t.url.len() <= 16384
                    && (0.5..=2.5).contains(&t.zoom))),
            "A saved tab cannot be restored."
        );
        Ok(sessions)
    }
    fn same_version(&self) -> Result<()> {
        ensure!(
            read(&self.path)?.map(|b| <[u8; 32]>::from(Sha256::digest(b))) == self.sha,
            "Browser sessions changed in another window. Restart to reload them."
        );
        Ok(())
    }
    fn record(&mut self, key: &str, tabs: &[Tab], active: usize) {
        if key.is_empty() || key.starts_with('@') {
            return;
        }
        let start = active.saturating_sub(63);
        let mut data = Vec::new();
        let mut index = 0;
        for (i, tab) in tabs.iter().enumerate().skip(start).take(64) {
            if tab.url.len() > 16384 || !tab.url.is_empty() && !allowed(&tab.url) {
                continue;
            }
            if active == i {
                index = data.len()
            }
            data.push(Address {
                url: tab.url.clone(),
                title: tab.title.clone(),
                alias: tab.alias.clone(),
                zoom: tab.zoom,
                muted: tab.muted,
            })
        }
        if data.iter().all(|page| page.url.is_empty()) {
            self.dirty |= self.sessions.remove(key).is_some();
            return;
        }
        if self
            .sessions
            .get(key)
            .is_some_and(|old| old.tabs == data && old.active == index)
        {
            return;
        }
        self.sessions.insert(
            key.to_owned(),
            Saved {
                active: index,
                tabs: data,
                updated: chrono::Utc::now().timestamp_millis(),
            },
        );
        self.dirty = true;
    }
    fn flush(&mut self) -> Result<()> {
        if !self.dirty {
            return Ok(());
        }
        // Merge edits made to different chats. A concurrent edit of the
        // same chat leaves both sets open and the first stored version intact.
        let current = read(&self.path)?;
        ensure!(
            current.is_some() || self.sha.is_none(),
            "Saved tabs were removed in another window."
        );
        let mut merged = match &current {
            Some(bytes) => self.decode(bytes)?,
            None => BTreeMap::default(),
        };
        let keys = self
            .baseline
            .keys()
            .chain(self.sessions.keys())
            .collect::<std::collections::BTreeSet<_>>();
        for key in keys {
            let before = self.baseline.get(key);
            let after = self.sessions.get(key);
            if before == after {
                continue;
            }
            let remote = merged.get(key);
            ensure!(
                before == remote || after == remote,
                "Another window saved different tabs for this chat. The tabs here remain open."
            );
            if let Some(next) = after {
                merged.insert(key.clone(), next.clone());
            } else {
                merged.remove(key);
            }
        }
        let data = loop {
            let data = serde_json::to_vec(&merged)?;
            if data.len() as u64 <= MAX_BYTES && merged.len() <= 120 {
                break data;
            }
            let Some((old, _)) = merged.iter().min_by_key(|(_, s)| s.updated) else {
                break data;
            };
            let key = old.clone();
            merged.remove(&key);
        };
        let dir = self.path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let encrypted = crate::recovery::transform(&data, self.entropy.as_bytes(), true)?;
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        temp.write_all(&encrypted)?;
        temp.as_file().sync_all()?;
        ensure!(
            read(&self.path)? == current,
            "Browser tab data changed during save."
        );
        if current.is_none() {
            temp.persist_noclobber(&self.path)?;
        } else {
            temp.persist(&self.path)?;
        }
        self.baseline = self.sessions.clone();
        self.sha = Some(Sha256::digest(&encrypted).into());
        self.dirty = false;
        Ok(())
    }
}
impl Browser {
    pub fn identify(&mut self, owner: &str) {
        self.groups.owner = owner.to_owned()
    }
    pub fn clear_account(&mut self) {
        self.hide();
        self.groups = Groups::default();
        self.backdrop = None;
        self.tabs.clear();
        self.active = 0;
        self.closed.clear()
    }
    pub fn live_tab(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs
            .iter_mut()
            .chain(
                self.groups
                    .hidden
                    .values_mut()
                    .flat_map(|g| g.tabs.iter_mut()),
            )
            .find(|t| t.id == id)
    }
    /// None denotes the same chat, e.g. when a new draft receives a thread ID.
    pub fn switch_chat(&mut self, owner: &str, thread: &str, visible: bool) -> Option<bool> {
        if self.groups.owner == owner {
            return None;
        }
        self.hide();
        self.backdrop = None;
        let prior = std::mem::replace(&mut self.groups.owner, owner.into());
        let old = Group {
            tabs: std::mem::take(&mut self.tabs),
            active: std::mem::take(&mut self.active),
            closed: std::mem::take(&mut self.closed),
            open: visible,
        };
        if !prior.is_empty() {
            self.groups.hidden.insert(prior, old);
        }
        if let Some(group) = self.groups.hidden.remove(owner) {
            self.tabs = group.tabs;
            self.active = group.active;
            self.closed = group.closed;
            Some(group.open && !self.tabs.is_empty())
        } else {
            self.restore_saved(thread);
            Some(false)
        }
    }
    fn restore_saved(&mut self, thread: &str) {
        if !self.tabs.is_empty() || thread.starts_with('@') {
            return;
        }
        let Some(saved) = self
            .groups
            .store
            .as_ref()
            .and_then(|a| a.sessions.get(thread))
            .cloned()
        else {
            return;
        };
        for page in saved.tabs {
            self.add();
            let tab = &mut self.tabs[self.active];
            tab.alias = page.alias;
            tab.title = page.title;
            tab.url = page.url;
            tab.zoom = page.zoom;
            tab.muted = page.muted;
            // An address stays dormant until the user actually opens that tab.
            tab.loading = false
        }
        self.active = saved.active;
    }
    pub fn connect_tabs(&mut self, identity: &str, thread: &str) -> Result<()> {
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--qa") {
            return Ok(());
        }
        if self.groups.store.is_none() {
            self.groups.store = Some(Archive::open(
                &PathBuf::from(DATA).join("sessions"),
                identity,
            )?);
            self.restore_saved(thread);
        }
        Ok(())
    }
    pub fn pause_storage(&mut self) {
        self.groups.store = None
    }
    pub fn forget_saved_tabs(&mut self) -> Result<()> {
        if let Some(store) = &mut self.groups.store {
            store.same_version()?;
            if store.sha.is_some() {
                fs::remove_file(&store.path)?;
            }
        }
        self.groups.store = None;
        Ok(())
    }
    pub fn sync_tabs(&mut self, chats: &HashMap<String, crate::model::Chat>) -> Result<()> {
        if !self.groups.hidden.is_empty() {
            let current: std::collections::HashSet<_> =
                chats.values().map(|c| c.draft_id.as_str()).collect();
            self.groups
                .hidden
                .retain(|owner, _| current.contains(owner.as_str()))
        }
        let Some(store) = &mut self.groups.store else {
            return Ok(());
        };
        for (key, chat) in chats {
            if chat.temporary.is_some() || chat.info.archived {
                store.dirty |= store.sessions.remove(key).is_some();
                continue;
            }
            if chat.draft_id == self.groups.owner {
                store.record(key, &self.tabs, self.active)
            } else if let Some(group) = self.groups.hidden.get(&chat.draft_id) {
                store.record(key, &group.tabs, group.active)
            }
        }
        store.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Chat, Thread};
    fn chat(id: &str) -> Chat {
        Chat::new(Thread {
            id: id.into(),
            ..Default::default()
        })
    }
    fn new() -> Browser {
        Browser::new(async_channel::unbounded().0)
    }
    #[test]
    fn tabs_switch_without_reuse_and_account_change_drops_old_ids() {
        let mut b = new();
        b.identify("one");
        b.add();
        b.navigate("https://example.org/first");
        b.add();
        b.navigate("https://example.org/next");
        b.close(1);
        let id = b.current().unwrap().id;
        assert_eq!(b.switch_chat("two", "b", true), Some(false));
        assert!(b.tabs.is_empty() && b.closed.is_empty());
        b.add();
        b.navigate("https://example.com/");
        b.live_tab(id).unwrap().title = "Updated after switch".into();
        assert_eq!(b.switch_chat("one", "a", true), Some(true));
        assert_eq!(b.closed.as_slice(), ["https://example.org/next"]);
        assert_eq!(b.current().unwrap().title, "Updated after switch");
        assert_eq!(b.switch_chat("one", "a", true), None);
        b.clear_account();
        b.add();
        assert!(b.live_tab(id).is_none());
        assert_ne!(id, b.current().unwrap().id);
    }
    #[test]
    fn independent_window_sessions_merge_separate_chats_and_protect_overlaps() {
        let dir = tempfile::tempdir().unwrap();
        let read = || Archive::open(dir.path(), "account fixture").unwrap();
        let mut one = read();
        let mut two = read();
        let mut b = new();
        b.add();
        b.navigate("https://example.org/one");
        one.record("one", &b.tabs, 0);
        one.flush().unwrap();
        b.navigate("https://example.org/two");
        two.record("two", &b.tabs, 0);
        two.flush().unwrap();
        assert_eq!(read().sessions.len(), 2);
        let mut conflict = read();
        b.navigate("https://example.org/changed");
        one.record("one", &b.tabs, 0);
        one.flush().unwrap();
        b.navigate("https://example.org/other");
        conflict.record("one", &b.tabs, 0);
        assert!(conflict.flush().is_err());
        let final_state = read();
        assert_eq!(
            final_state.sessions["one"].tabs[0].url,
            "https://example.org/changed"
        );
        assert_eq!(
            final_state.sessions["two"].tabs[0].url,
            "https://example.org/two"
        )
    }
    #[test]
    fn protected_sessions_do_not_reload_sites_or_save_unsent_chats() {
        let dir = tempfile::tempdir().unwrap();
        let mut b = new();
        let chats = HashMap::from([
            ("one".to_string(), chat("one")),
            ("@draft".to_string(), chat("")),
        ]);
        b.groups.store = Some(Archive::open(dir.path(), "profile_a").unwrap());
        b.identify(&chats["one"].draft_id);
        b.add();
        b.navigate("https://example.org/");
        b.add();
        b.navigate("https://example.net/?q=text");
        b.scale(0.3);
        b.tabs[1].muted = true;
        b.tabs[1].alias = "Page alias".into();
        b.switch_chat(&chats["@draft"].draft_id, "@draft", false);
        b.add();
        b.navigate("https://example.com/");
        b.sync_tabs(&chats).unwrap();
        let path = b.groups.store.as_ref().unwrap().path.clone();
        let bytes = fs::read(&path).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("example.net"));
        let mut old = Archive::open(dir.path(), "profile_a").unwrap();
        assert_eq!(old.sessions.len(), 1);
        assert!(
            Archive::open(dir.path(), "profile_b")
                .unwrap()
                .sessions
                .is_empty()
        );
        b.sync_tabs(&chats).unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
        let mut resumed = new();
        resumed.groups.store = Some(Archive::open(dir.path(), "profile_a").unwrap());
        assert_eq!(resumed.switch_chat("new", "one", false), Some(false));
        assert_eq!(resumed.active, 1);
        assert_eq!(resumed.tabs.len(), 2);
        assert!(
            resumed
                .tabs
                .iter()
                .all(|t| !t.visible && !t.loading && t.view.is_none())
        );
        let tab = resumed.current().unwrap();
        assert_eq!(tab.label(), "Page alias");
        assert!(tab.muted);
        assert_eq!(tab.zoom, 1.3);
        assert_eq!(tab.url, "https://example.net/?q=text");
        resumed.forget_saved_tabs().unwrap();
        assert!(!path.exists());
        assert_eq!(resumed.tabs.len(), 2);
        old.dirty = true;
        assert!(old.flush().is_err())
    }
}
