//! The server returns a suggestion only. Acceptance inserts editable text.
//! Nothing in this code calls turn/start, steering, or the queue.
use super::*;

#[derive(Debug, Default)]
pub struct Suggestion {
    requested: Option<String>,
    text: Option<String>,
    pub unavailable: bool,
}
impl Suggestion {
    pub fn dismiss(&mut self) {
        self.requested = None;
        self.text = None
    }
    #[cfg(debug_assertions)]
    pub fn example(&mut self) {
        self.text = Some("Run the tests and check the new layout.".into())
    }
}
impl Chat {
    fn empty_for_suggestion(&self) -> bool {
        !self.busy()
            && !self.loading
            && self.requests.is_empty()
            && !self.info.archived
            && self.temporary.is_none()
            && self.queue.rows.is_empty()
            && !self.queue.pending
            && self.queue.incoming.is_none()
            && self.draft.text.is_empty()
            && self.draft.empty()
            && self.planning != Some(true)
            && self.goal.as_ref().is_none_or(|g| g.status != "active")
    }
}
impl Session {
    pub fn toggle_predictions(&mut self) {
        self.prefs.predictions = !self.prefs.predictions;
        for c in self.chats.values_mut() {
            c.suggestion = Suggestion::default()
        }
        self.save()
    }
    pub fn suggestion(&self) -> Option<&str> {
        let c = self.chat();
        if !self.prefs.predictions || !c.empty_for_suggestion() {
            return None;
        }
        c.suggestion.text.as_deref()
    }
    pub(super) fn suggest(&mut self, key: &str, source: &str) {
        if self.active != key
            || !self.ready
            || !self.signed_in
            || !self.prefs.predictions
            || source.is_empty()
            || !self.client.controls(key)
        {
            return;
        }
        let Some(c) = self.chats.get_mut(key) else {
            return;
        };
        if c.suggestion.unavailable
            || !c.resumed
            || !c.empty_for_suggestion()
            || c.last_finished.as_deref() != Some(source)
        {
            return;
        }
        c.suggestion.requested = Some(source.into());
        self.ask(
            Request::Prediction(key.into(), source.into()),
            "thread/prediction/request",
            json!({"threadId":key,"sourceTurnId":source}),
        )
    }
    pub(super) fn prediction_error(&mut self, key: &str, source: &str) {
        if let Some(c) = self.chats.get_mut(key)
            && c.suggestion.requested.as_deref() == Some(source)
        {
            c.suggestion.dismiss();
            c.suggestion.unavailable = true
        }
    }
    pub(super) fn prediction_updated(&mut self, key: &str, p: &Value) {
        let Some(c) = self.chats.get_mut(key) else {
            return;
        };
        let source = s(p, "sourceTurnId");
        if c.suggestion.requested.as_deref() != Some(source) {
            return;
        }
        c.suggestion.dismiss();
        if !self.prefs.predictions
            || self.active != key
            || !c.empty_for_suggestion()
            || c.last_finished.as_deref() != Some(source)
        {
            return;
        }
        let result = &p["result"];
        let value = s(result, "text").trim();
        if result["type"] != "completed"
            || value.is_empty()
            || value.len() > 4096
            || value
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\r'))
        {
            return;
        }
        c.suggestion.text = Some(value.into())
    }
}
