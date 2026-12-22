use super::*;
use crate::startup::Location;

pub(super) struct Start {
    original: String,
    pending: bool,
    explicit: Option<String>,
}
impl Start {
    pub fn new(s: &Session, opening: Option<Option<String>>) -> Self {
        if let Some(explicit) = opening {
            return Self {
                original: s.chat().draft_id.clone(),
                pending: explicit.is_some(),
                explicit,
            };
        }
        let explicit = std::env::args()
            .skip_while(|v| v != "--thread")
            .nth(1)
            .map(|v| v.trim_start_matches("codex://threads/").to_string());
        Self {
            original: s.chat().draft_id.clone(),
            pending: s.prefs.remember_last || explicit.is_some(),
            explicit,
        }
    }
    pub fn cancel(&mut self) {
        self.pending = false;
        self.original.clear()
    }
    pub fn is_pending(&self) -> bool {
        self.pending
    }
}
impl Desktop {
    fn pristine(&self) -> bool {
        self.chat().draft_id == self.start.original
            && self.session.is_new()
            && self.chat().draft.empty()
            && self.chat().info.cwd.is_empty()
            && self.chat().temporary.is_none()
            && self.chat().messages.is_empty()
            && !self.chat().busy()
            && self.modal.is_none()
            && self.menu.is_none()
            && self.panel.is_none()
            && !self.dictation.active()
            && self.session.back.is_empty()
            && !self.motion.drawer_open
    }
    pub(super) fn resolve_startup_candidate(
        remember_last: bool,
        pref_last: Option<&str>,
        location_last: Option<&str>,
    ) -> Option<String> {
        if !remember_last {
            return None;
        }
        pref_last
            .filter(|id| crate::startup::valid(id))
            .or_else(|| location_last.filter(|id| crate::startup::valid(id)))
            .map(str::to_owned)
    }
    pub(super) fn check_selection(&mut self) {
        if self.start.pending && self.session.account_loaded && self.session.ready {
            if !self.session.signed_in || self.session.offline {
                return;
            }
            self.start.pending = false;
            if self.pristine() {
                if let Some(id) = self.start.explicit.take() {
                    self.session.locate(&id, true)
                } else if self.prefs().remember_last {
                    let from_location = self
                        .session
                        .recovery_scope()
                        .and_then(|scope| Location::current(scope).read().ok().flatten());
                    let candidate = Self::resolve_startup_candidate(
                        self.prefs().remember_last,
                        self.prefs().last_thread_id.as_deref(),
                        from_location.as_deref(),
                    );
                    if let Some(id) = candidate {
                        self.session.locate(&id, true)
                    }
                }
            }
        }
        let pristine = self.pristine();
        if !pristine {
            let _ = self.session.take_selection(false);
            return;
        }
        let can_apply = self.modal.is_none() && self.menu.is_none() && !self.dictation.active();
        if can_apply && let Some(id) = self.session.take_selection(true) {
            self.prev_scroll();
            self.session.switch(id, false)
        }
    }
    fn persist_startup(&mut self) -> anyhow::Result<()> {
        if cfg!(test) || cfg!(debug_assertions) && std::env::args().any(|v| v == "--qa") {
            return Ok(());
        }
        // Never overwrite saved last chat ID with temporary, scratch, side, unsaved, or archived chats.
        let is_persistable = self.session.stored()
            && self.chat().temporary.is_none()
            && !self.chat().info.archived
            && crate::startup::valid(&self.session.active);
        if !self.prefs().remember_last {
            if self.session.prefs.last_thread_id.take().is_some() {
                self.session.save();
            }
            if let Some(scope) = self.session.recovery_scope() {
                Location::current(scope).write(None)?;
            }
            return Ok(());
        }
        if is_persistable {
            let active = self.session.active.clone();
            if self.session.prefs.last_thread_id.as_deref() != Some(active.as_str()) {
                self.session.prefs.last_thread_id = Some(active.clone());
                self.session.save();
            }
            if let Some(scope) = self.session.recovery_scope() {
                Location::current(scope).write(Some(&active))?;
            }
        }
        Ok(())
    }
    pub(super) fn remember_selection(&mut self) {
        if self.prefs().remember_last && self.persist_startup().is_err() {
            self.session.banner = Some("Couldn’t save the last chat.".into())
        }
    }
    pub(super) fn toggle_start_screen(&mut self) {
        self.start.cancel();
        self.session.selection.cancel();
        self.session.prefs.remember_last = !self.prefs().remember_last;
        self.session.save();
        if self.persist_startup().is_err() {
            self.session.banner =
                Some("Couldn’t update the last chat saved on this computer.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Desktop, Start};
    use crate::{
        model::{Settings, Thread},
        session::Session,
        transport::Client,
    };
    use serde_json::json;
    use std::time::Duration;

    #[test]
    fn startup_migrates_legacy_default_once_and_preserves_new_opt_out() {
        let mut legacy: Settings = serde_json::from_str(r#"{"remember_last":false}"#).unwrap();
        legacy.migrate_startup();
        assert!(legacy.remember_last && legacy.startup_default_applied);
        legacy.remember_last = false;
        let mut saved: Settings =
            serde_json::from_str(&serde_json::to_string(&legacy).unwrap()).unwrap();
        saved.migrate_startup();
        assert!(!saved.remember_last);
    }

    #[test]
    fn settings_remembers_last_thread_id_by_default() {
        let defaults: Settings = serde_json::from_str("{}").unwrap();
        assert!(defaults.remember_last);
        assert_eq!(defaults.last_thread_id, None);

        let id = uuid::Uuid::new_v4().to_string();
        let raw = format!(r#"{{"remember_last":true,"last_thread_id":"{id}"}}"#);
        let loaded: Settings = serde_json::from_str(&raw).unwrap();
        assert_eq!(loaded.last_thread_id.as_deref(), Some(id.as_str()));
        assert!(crate::startup::valid(&id));
        assert!(!crate::startup::valid("temporary-scratch"));
    }

    #[test]
    fn restart_cycle_reopens_saved_last_thread_after_async_locate() {
        let saved_id = uuid::Uuid::new_v4().to_string();
        let stale_loc = uuid::Uuid::new_v4().to_string();

        // Simulate first run persisting last_thread_id on switch/close.
        let mut prefs = Settings::default();
        assert!(prefs.remember_last);
        prefs.last_thread_id = Some(saved_id.clone());
        let saved_json = serde_json::to_string(&prefs).unwrap();

        // Simulate restart with fresh session loaded from saved preferences.
        let restored: Settings = serde_json::from_str(&saved_json).unwrap();
        let (client, sent_rx) = Client::test_channel();
        let mut session = Session::with_client(client, restored);
        let mut start = Start::new(&session, None);
        assert!(start.is_pending());
        assert!(session.is_new());

        // Account arrives asynchronously after init.
        session.ready = true;
        session.account_loaded = true;
        session.signed_in = true;
        session.offline = false;

        // Prefers saved last_thread_id over stale encrypted location, ignores when disabled.
        assert_eq!(
            Desktop::resolve_startup_candidate(false, Some(&saved_id), Some(&stale_loc),),
            None
        );
        let candidate = Desktop::resolve_startup_candidate(
            session.prefs.remember_last,
            session.prefs.last_thread_id.as_deref(),
            Some(&stale_loc),
        )
        .expect("saved last thread must be selected on restart");
        assert_eq!(candidate, saved_id);

        // Locate runs asynchronously while session sits on blank new_chat draft.
        session.locate(&candidate, true);
        let req = sent_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(req["method"], "thread/list");
        assert_eq!(req["params"]["includedThreadIds"], json!([saved_id]));

        // Even if index/other threads arrived first, locate resolves target thread cleanly.
        session.threads.push(Thread {
            id: stale_loc,
            title: "Other".into(),
            ..Default::default()
        });
        session.event(json!({
            "id": req["id"],
            "result": { "data": [{ "id": saved_id, "name": "Last Chat", "cwd": "D:\\CodexRust" }] }
        }));

        // Applying startup selection switches cleanly into saved chat without polluting Back stack.
        let selected = session.take_selection(true).expect("located thread ready");
        assert_eq!(selected, saved_id);
        session.switch(selected, false);
        assert_eq!(session.active, saved_id);
        assert!(!session.is_new());
        assert!(session.back.is_empty());

        // Explicit cancel still works.
        start.cancel();
        assert!(!start.is_pending());
    }
}
