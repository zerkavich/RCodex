use super::*;
use crate::recovery::Record;
fn same_dir(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let norm = |s: &str| {
        s.trim()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    };
    norm(a) == norm(b)
}

impl Desktop {
    // Called on the one-second tick, after a send and synchronously on close.
    // Empty or unchanged drafts do not cause DPAPI or disk work.
    pub(super) fn checkpoint(&mut self) -> bool {
        let mut changed = false;
        let issue = self
            .browser
            .sync_tabs(&self.session.chats)
            .err()
            .map(|e| format!("{} {e}", tr("Unable to save browser tabs.")));
        if self.tabs_error != issue {
            self.tabs_error = issue.clone();
            if let Some(message) = issue {
                self.session.banner = Some(message)
            }
            changed = true;
        }
        if !self.shelf.connected() {
            self.shelf.connect(self.session.recovery_scope());
        }
        if !self.shelf.connected() {
            return changed;
        }
        let mut error = None;
        for (key, chat) in &self.session.chats {
            if chat.temporary.is_some() {
                continue;
            }
            if (!chat.draft.empty() || self.shelf.entries.contains_key(&chat.draft_id))
                && !self.session.client.draft(&chat.draft_id, true)
            {
                error = Some("A draft is open in another window. Close it there first.".into());
                continue;
            }
            match self
                .shelf
                .sync(key, chat, self.session.prefs.remember_drafts)
            {
                Ok(saved) => changed |= saved,
                Err(e) => error = Some(format!("Could not save a local draft. {e}")),
            }
        }
        if self.shelf.error != error {
            self.shelf.error = error.clone();
            if let Some(message) = error {
                self.session.banner = Some(message)
            }
            changed = true
        }
        changed
    }
    pub(super) fn draft_at_risk(&self) -> bool {
        self.session.chats.values().any(|c| {
            !c.draft.empty()
                && self
                    .shelf
                    .entries
                    .get(&c.draft_id)
                    .is_none_or(|saved| saved.draft != c.draft)
        })
    }
    pub(super) fn needs_confirmation(&mut self) -> bool {
        self.checkpoint();
        self.files.dirty()
            || self.downloads.running()
            || self.dictation.active()
            || self.terminal.any_live()
            || self.active_work()
            || self
                .session
                .chats
                .values()
                .any(|c| c.temporary.is_some() && !c.messages.is_empty())
            || self.draft_at_risk()
    }
    pub(super) fn draft_count(&self) -> usize {
        let current = &self.chat().draft_id;
        let saved = self
            .shelf
            .entries
            .keys()
            .filter(|id| *id != current && self.session.client.draft(id, false))
            .count();
        saved
            + self
                .session
                .chats
                .values()
                .filter(|c| {
                    c.temporary.is_none()
                        && c.draft_id != *current
                        && !c.draft.empty()
                        && !self.shelf.entries.contains_key(&c.draft_id)
                })
                .count()
    }
    pub(super) fn local_drafts(&self) -> Vec<Record> {
        let mut saved = self.shelf.entries.clone();
        saved.retain(|id, _| self.session.client.draft(id, false));
        for (key, c) in &self.session.chats {
            if c.temporary.is_some() || c.draft.empty() {
                continue;
            }
            let edited = saved
                .get(&c.draft_id)
                .map_or_else(|| chrono::Utc::now().timestamp(), |r| r.edited);
            saved.insert(
                c.draft_id.clone(),
                Record {
                    id: c.draft_id.clone(),
                    dir: c.info.cwd.clone(),
                    title: c.info.title.clone(),
                    thread: (!key.starts_with('@')).then_some(key.clone()),
                    draft: c.draft.clone(),
                    edited,
                },
            );
        }
        let mut rows = saved.into_values().collect::<Vec<_>>();
        rows.sort_by_key(|v| std::cmp::Reverse(v.edited));
        rows
    }
    // Associate the most recent saved draft with the exact thread (or with the
    // new-chat slot when switching back to a blank draft chat).
    pub(super) fn recover_active(&mut self) {
        if !self.chat().draft.empty()
            || self.chat().busy()
            || self.chat().info.archived
            || !self.prefs().remember_drafts
        {
            return;
        }
        let is_new = self.session.is_new();
        let key = &self.session.active;
        let cwd = &self.chat().info.cwd;
        let Some(item) = self
            .shelf
            .entries
            .values()
            .filter(|r| {
                let target_ok = if is_new {
                    r.thread.is_none()
                        && (cwd.is_empty() || r.dir.is_empty() || same_dir(&r.dir, cwd))
                        && !self.session.chats.values().any(|c| c.draft_id == r.id)
                } else {
                    r.thread.as_ref() == Some(key)
                        && (cwd.is_empty() || r.dir.is_empty() || same_dir(&r.dir, cwd))
                };
                target_ok && self.session.client.draft(&r.id, false)
            })
            .max_by_key(|r| r.edited)
        else {
            return;
        };
        // Never resurrect a just-sent or deliberately emptied draft between ticks.
        if item.id == self.chat().draft_id
            || self.chat().draft_version > 0
            || !self.session.client.draft(&item.id, true)
        {
            return;
        }
        let chat = self.session.chat_mut();
        chat.draft_id = item.id.clone();
        chat.restore_draft(item.draft.clone())
    }
    pub(super) fn restore_draft(&mut self, id: &str, w: &mut Win, cx: &mut Cx) {
        if let Some((key, _)) = self
            .session
            .chats
            .iter()
            .find(|(_, c)| c.draft_id == id && !c.draft.empty())
        {
            self.switch(key.clone(), w, cx);
            return;
        }
        let Some(item) = self.shelf.entries.get(id).cloned() else {
            return;
        };
        if !self.session.client.draft(id, true) {
            self.session.banner = Some("This draft is already open in another window.".into());
            return;
        }
        if let Some(key) = &item.thread
            && self
                .session
                .threads
                .iter()
                .any(|t| t.id == *key && t.cwd == item.dir && !t.archived)
            && self
                .session
                .chats
                .get(key)
                .is_none_or(|c| !c.busy() && c.draft.empty())
        {
            self.prev_scroll();
            self.session.switch(key.clone(), true);
        } else {
            self.prev_scroll();
            self.session.new_chat(item.dir);
        }
        let c = self.session.chat_mut();
        c.draft_id = item.id;
        c.restore_draft(item.draft);
        self.changed_thread(w, cx)
    }
    pub(super) fn discard_draft(&mut self, w: &mut Win, cx: &mut Cx) {
        if !self.session.client.draft(&self.target, true) {
            self.session.banner = Some("This draft is open in another window.".into());
            return;
        }
        if let Err(err) = self.shelf.remove(&self.target) {
            self.session.banner = Some(format!("{} {err}", tr("Unable to remove the saved draft.")));
            return;
        }
        if let Some(c) = self
            .session
            .chats
            .values_mut()
            .find(|c| c.draft_id == self.target)
        {
            c.draft = Draft::default();
            c.draft_version += 1
        }
        self.sync_editor(w, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::same_dir;

    #[test]
    fn same_dir_normalizes_windows_separators_and_case() {
        assert!(same_dir(r"D:\CodexRust\", "d:/codexrust"));
        assert!(same_dir("", ""));
        assert!(!same_dir(r"D:\A", r"D:\B"));
        assert!(!same_dir("", r"D:\A"));
    }
}
