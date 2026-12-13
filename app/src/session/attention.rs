//! Activity is computed from the open server index. Marking a group as read
//! must never consume a newer revision or include an unseen conversation.
use super::*;
use std::collections::HashSet;

#[derive(Default)]
pub struct UnreadSnapshot {
    epoch: u64,
    items: Vec<(String, Option<String>, u64)>,
}
impl UnreadSnapshot {
    pub fn len(&self) -> usize {
        self.items.len()
    }
}
impl Session {
    pub fn priority(&self, t: &Thread) -> bool {
        t.active
            || t.waiting
            || self
                .chats
                .get(&t.id)
                .is_some_and(|c| c.busy() || !c.requests.is_empty())
            || self.unread(&t.id)
    }
    pub fn unread_snapshot(&self) -> UnreadSnapshot {
        let mut items = Vec::new();
        for t in &self.threads {
            if t.archived || !self.unread(&t.id) {
                continue;
            }
            let server = self
                .projects
                .receipts
                .get(&t.id)
                .map(|r| r.revision.clone());
            let version = self.chats.get(&t.id).map_or(0, |c| c.timeline_revision);
            items.push((t.id.clone(), server, version))
        }
        UnreadSnapshot {
            epoch: self.account_epoch,
            items,
        }
    }
    pub fn clear_unreads(&mut self, snapshot: UnreadSnapshot) -> usize {
        if self.account_epoch != snapshot.epoch || !self.ready {
            return 0;
        }
        let loaded: HashSet<_> = self
            .threads
            .iter()
            .filter(|t| !t.archived)
            .map(|t| t.id.clone())
            .collect();
        let mut count = 0;
        for (id, seen, version) in snapshot.items {
            if !loaded.contains(&id) || !self.unread(&id) {
                continue;
            }
            if self.chats.get(&id).map_or(0, |chat| chat.timeline_revision) != version {
                continue;
            }
            let current = self.projects.receipts.get(&id);
            if current.map(|v| &v.revision) != seen.as_ref() {
                continue;
            }
            if let Some(rev) = seen
                && current.is_some_and(|r| r.unread)
            {
                if self.calls.values().any(
                    |req| matches!(req,Request::Project(ProjectRequest::Mark(key,_)) if key==&id),
                ) {
                    continue;
                }
                self.mark_unread(&id, &rev, false)
            } else if let Some(chat) = self.chats.get_mut(&id) {
                chat.unread = false
            }
            count += 1
        }
        count
    }
}
