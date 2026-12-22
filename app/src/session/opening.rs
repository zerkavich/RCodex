//! Opening a link or the last chat uses a restricted, account-scoped list.
//! An explicit navigation or a subsequent selection invalidates the result.
use super::*;

#[derive(Default)]
pub struct Selection {
    revision: u64,
    ready: Option<(Thread, bool)>,
    locating: Option<u64>,
}
impl Selection {
    pub fn cancel(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.ready = None;
        self.locating = None;
    }
    pub fn is_pending(&self) -> bool {
        self.locating.is_some() || self.ready.is_some()
    }
}
impl Session {
    pub fn locate(&mut self, id: &str, startup: bool) {
        self.selection.cancel();
        if !crate::startup::valid(id)
            || !self.account_loaded
            || !self.signed_in
            || !self.ready
            || self.offline
        {
            if !startup {
                self.banner = Some("This chat link isn’t available in the current account.".into())
            }
            return;
        }
        self.selection.locating = Some(self.selection.revision);
        self.ask(Request::Locate{id:id.to_owned(),revision:self.selection.revision,startup},"thread/list",
            json!({"currentAccountOnly":true,"archived":false,"includedThreadIds":[id],"limit":1,"modelProviders":[]}))
    }
    pub(super) fn found_thread(&mut self, id: String, revision: u64, startup: bool, page: &Value) {
        if self.selection.revision != revision || !self.ready || !self.signed_in {
            return;
        }
        self.selection.locating = None;
        let row = list(page, "data")
            .iter()
            .find(|r| s(r, "id") == id && r["archived"] != true && r["ephemeral"] != true);
        if let Some(v) = row
            && self
                .chats
                .get(&id)
                .is_none_or(|c| !c.info.archived && c.temporary.is_none())
        {
            if let Some(state) = page["readStates"].get(&id) {
                self.projects.receipt(&id, state)
            }
            self.selection.ready = Some((Thread::parse(v), startup))
        } else if !startup {
            self.banner = Some("This chat is unavailable or archived.".into())
        }
    }
    pub fn take_selection(&mut self, allow_startup: bool) -> Option<String> {
        let (thread, startup) = self.selection.ready.take()?;
        if startup && !allow_startup {
            return None;
        }
        let id = thread.id.clone();
        if !self.threads.iter().any(|t| t.id == id) {
            self.threads.push(thread)
        }
        Some(id)
    }
}
