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
    pub(super) fn check_selection(&mut self) {
        if self.start.pending && self.session.account_loaded && self.session.ready {
            self.start.pending = false;
            if self.pristine() {
                if let Some(id) = self.start.explicit.take() {
                    self.session.locate(&id, true)
                } else if self.prefs().remember_last {
                    let from_location = self
                        .session
                        .recovery_scope()
                        .and_then(|scope| Location::current(scope).read().ok().flatten());
                    let candidate = from_location.or_else(|| {
                        self.prefs()
                            .last_thread_id
                            .clone()
                            .filter(|id| crate::startup::valid(id))
                    });
                    if let Some(id) = candidate {
                        self.session.locate(&id, true)
                    }
                }
            }
        }
        let ready = self.pristine();
        if let Some(id) = self.session.take_selection(ready)
            && self.modal.is_none()
            && self.menu.is_none()
            && !self.dictation.active()
        {
            self.prev_scroll();
            self.session.switch(id, true)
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
    use crate::model::Settings;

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
}
