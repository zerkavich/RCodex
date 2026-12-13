//! Temporary chats live on one app-server connection. A side chat is created
//! lazily from the active conversation only when the first follow-up is sent.
use super::*;
impl Session {
    pub fn new_temporary(&mut self) {
        self.new_chat(String::new());
        let chat = self.chat_mut();
        chat.temporary = Some(Temporary::Scratch);
        chat.info.title = "Temporary chat".into();
    }
    pub fn stored(&self) -> bool {
        !self.is_new() && self.chat().temporary.is_none()
    }
    pub fn can_side_chat(&self) -> bool {
        self.stored()
            && !self.chat().info.archived
            && self.chat().loaded
            && !self.chat().loading
            && !self.chat().info.cwd.is_empty()
    }
    pub fn side_chat(&mut self, new: bool) -> Option<String> {
        if !self.can_side_chat() {
            self.banner = Some("Open a saved chat to ask a side question.".into());
            return None;
        }
        let latest = self
            .chats
            .values()
            .filter_map(|c| match &c.temporary {
                Some(Temporary::Side { parent, number }) if parent == &self.active => {
                    Some((*number, c.draft_id.clone()))
                }
                _ => None,
            })
            .max_by_key(|v| v.0);
        if !new && let Some((_, slot)) = &latest {
            return Some(slot.clone());
        }
        let number = latest.map_or(1, |v| v.0.saturating_add(1));
        self.seq += 1;
        let key = format!("@{}", self.seq);
        let source = self.chat();
        let title = if number == 1 {
            "Side chat".to_owned()
        } else {
            format!("Side chat {number}")
        };
        let mut chat = Chat::new(Thread {
            title,
            cwd: source.info.cwd.clone(),
            model: source.info.model.clone(),
            effort: source.info.effort.clone(),
            ..Default::default()
        });
        chat.loaded = true;
        // A side question doesn't need the parent's write or full access.
        chat.access = Access::ReadOnly;
        chat.temporary = Some(Temporary::Side {
            parent: self.active.clone(),
            number,
        });
        let slot = chat.draft_id.clone();
        self.chats.insert(key, chat);
        Some(slot)
    }
    pub fn temporary_slot(&self, slot: &str) -> Option<(&str, &Chat)> {
        self.chats
            .iter()
            .find(|(_, c)| c.draft_id == slot && c.temporary.is_some())
            .map(|(k, c)| (k.as_str(), c))
    }
    pub fn submit_side(&mut self, slot: &str) {
        let Some((id, c)) = self.temporary_slot(slot) else {
            return;
        };
        if !matches!(&c.temporary,Some(Temporary::Side{parent,..}) if *parent==self.active)
            || !c.requests.is_empty()
        {
            return;
        }
        self.submit_for(id.to_owned())
    }
    pub fn release_temporary(&mut self, slot: &str) -> bool {
        let Some((id, chat)) = self.temporary_slot(slot) else {
            return false;
        };
        if chat.busy() || !chat.requests.is_empty() {
            self.banner = Some("Finish or stop this conversation before closing.".into());
            return false;
        }
        let id = id.to_string();
        let parent = chat.side_parent().map(ToOwned::to_owned);
        if !id.starts_with('@') && chat.resumed && self.ready {
            self.client
                .request("thread/unsubscribe", json!({"threadId":id}));
        }
        self.back.retain(|v| v != &id);
        self.forward.retain(|v| v != &id);
        if self.active == id {
            // Switch before removing the active state. Never leave a ghost
            // history entry for a temporary conversation.
            let next = parent
                .filter(|p| self.chats.contains_key(p))
                .or_else(|| self.back.pop().filter(|p| self.chats.contains_key(p)));
            if let Some(key) = next {
                self.switch(key, false)
            } else {
                self.active.clear();
                self.new_chat(String::new())
            }
        }
        self.chats.remove(&id);
        true
    }
}
