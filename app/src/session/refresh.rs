//! A focus change can mean that another Codex window updated a thread.
//! Refreshing reads the latest page only. It never resumes the thread or
//! requests write access, and it cannot replace a live turn or an editor.
use super::*;
impl Session {
    pub fn refresh(&mut self, manual: bool) {
        if !self.ready || self.offline {
            return;
        }
        if !self.listing {
            self.index(false, false)
        }
        if !self.stored() {
            return;
        }
        let chat = self.chat();
        if chat.loading || chat.busy() || !chat.requests.is_empty() || !manual && chat.resumed {
            return;
        }
        if !chat.loaded {
            if self.chat().history_error.is_none() {
                self.history(false)
            }
            return;
        }
        if self
            .calls
            .values()
            .any(|v| matches!(v,Request::Latest{key,..} if key==&self.active))
        {
            return;
        }
        let revision = chat.timeline_revision;
        self.ask(Request::Latest{key:self.active.clone(),revision,manual},"thread/turns/list",
            json!({"threadId":self.active,"itemsView":"full","limit":8,"sortDirection":"desc","cursor":null}));
    }
    pub(super) fn latest(&mut self, key: &str, revision: u64, data: &Value) {
        let Some(chat) = self.chats.get_mut(key) else {
            return;
        };
        if chat.timeline_revision != revision
            || chat.loading
            || chat.busy()
            || !chat.requests.is_empty()
            || !data["data"].is_array()
        {
            return;
        }
        let mut page = Chat {
            info: chat.info.clone(),
            turn: chat.turn.clone(),
            completed_turns: chat.completed_turns.clone(),
            ..Default::default()
        };
        page.merge_older(data);
        for (turn_id, elapsed) in page.completed_turns {
            chat.completed_turns
                .entry(turn_id)
                .and_modify(|cur| *cur = cur.or(elapsed))
                .or_insert(elapsed);
        }
        // Keep an already loaded older prefix if this page has a turn in
        // common with it. Replacing the entire overlapping turn may remove a
        // stale command that is no longer present in the authoritative page.
        let mut offset = None;
        if page.older.is_some() {
            for turn in list(data, "data").iter().rev() {
                let id = s(turn, "id");
                if id.is_empty() {
                    continue;
                }
                let failed = format!("failed-{id}");
                let interrupted = format!("interrupted-{id}");
                if let Some(i) = chat.messages.iter().position(|m| {
                    m.id.split_once('/').is_some_and(|p| p.0 == id)
                        || m.id == failed
                        || m.id == interrupted
                }) {
                    offset = Some(i);
                    break;
                }
            }
        }
        let kept = offset.unwrap_or(0);
        if kept == 0 {
            chat.older = page.older
        }
        let prefix = chat.messages[..kept]
            .iter()
            .map(|m| m.id.as_str())
            .collect::<std::collections::HashSet<_>>();
        if page.messages.iter().any(|m| prefix.contains(m.id.as_str())) {
            // A non-contiguous branch or rollback invalidated the old cursor.
            chat.messages = page.messages;
            chat.older = data["nextCursor"].as_str().map(Into::into)
        } else {
            let old_len = chat.messages.len();
            chat.messages.truncate(kept);
            chat.messages.append(&mut page.messages);
            if !chat.auto_scroll {
                chat.visible_messages += chat.messages.len().saturating_sub(old_len)
            }
        }
        chat.timeline_revision += 1;
    }
    pub(super) fn sync_thread_names(&mut self, rows: &[Thread]) {
        for item in rows {
            if let Some(chat) = self.chats.get_mut(&item.id) {
                if chat.info.updated > item.updated || chat.busy() {
                    continue;
                }
                chat.info.title = item.title.clone();
                chat.info.updated = item.updated;
                chat.info.branch = item.branch.clone();
                chat.info.active = item.active;
                chat.info.waiting = item.waiting;
                chat.info.section = item.section.clone();
                chat.info.section_id = item.section_id.clone();
                chat.info.project_id = item.project_id.clone();
                chat.info.archived = item.archived
            }
        }
    }
}
