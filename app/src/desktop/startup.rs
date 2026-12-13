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
                } else if self.prefs().remember_last
                    && let Some(scope) = self.session.recovery_scope()
                {
                    match Location::current(scope).read() {
                        Ok(Some(id)) => self.session.locate(&id, true),
                        Ok(None) => {}
                        Err(_) => {
                            self.session.banner =
                                Some("Couldn’t reopen the last conversation.".into())
                        }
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
    fn persist_startup(&self) -> anyhow::Result<()> {
        if cfg!(test) || cfg!(debug_assertions) && std::env::args().any(|v| v == "--qa") {
            return Ok(());
        }
        if let Some(scope) = self.session.recovery_scope() {
            let saved =
                self.prefs().remember_last && self.session.stored() && !self.chat().info.archived;
            Location::current(scope).write(saved.then_some(&self.session.active))?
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
