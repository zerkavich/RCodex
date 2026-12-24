use super::{Chat, Value};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, time::Duration};

pub const AUTO_RETRY_DELAY: Duration = Duration::from_millis(2500);
pub const MAX_AUTO_RETRIES: u8 = 1;

fn contains_status_code(lower: &str, code: &str) -> bool {
    let bytes = lower.as_bytes();
    let needle = code.as_bytes();
    let mut start = 0;
    while let Some(pos) = lower[start..].find(code) {
        let abs = start + pos;
        let end = abs + needle.len();
        let before_ok = abs == 0 || !bytes[abs - 1].is_ascii_alphanumeric();
        let after_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

/// Detects transient proxy/upstream errors eligible for one soft automatic retry.
pub fn is_transient_proxy_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("session_initialization_in_progress")
        || lower.contains("bad gateway")
        || lower.contains("service unavailable")
        || lower.contains("gateway timeout")
        || lower.contains("too many requests")
        || lower.contains("rate limit")
    {
        return true;
    }
    ["409", "429", "502", "503", "504"]
        .iter()
        .any(|code| contains_status_code(&lower, code))
}

pub fn can_auto_retry(msg: &str, attempts_done: u8) -> bool {
    attempts_done < MAX_AUTO_RETRIES && is_transient_proxy_error(msg)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
pub enum When {
    Never,
    #[default]
    Unfocused,
    Always,
}
impl When {
    pub fn label(self) -> &'static str {
        match self {
            Self::Never => "Never",
            Self::Unfocused => "Only when unfocused",
            Self::Always => "Always",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Never => Self::Unfocused,
            Self::Unfocused => Self::Always,
            Self::Always => Self::Never,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub completion: When,
    pub permissions: bool,
    pub questions: bool,
    pub taskbar: bool,
    pub titles: bool,
    pub sound: bool,
    pub sound_file: String,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            completion: When::default(),
            permissions: true,
            questions: true,
            taskbar: true,
            titles: true,
            sound: false,
            sound_file: String::new(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Complete,
    Failed,
    Approval,
    Question,
}
impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Complete => "Turn completed",
            Self::Failed => "Turn failed",
            Self::Approval => "Approval needed",
            Self::Question => "Question from Codex",
        }
    }
    pub fn enabled(self, p: &Preferences, foreground: bool) -> bool {
        match self {
            Self::Complete | Self::Failed => {
                p.completion == When::Always || (p.completion == When::Unfocused && !foreground)
            }
            Self::Approval => p.permissions,
            Self::Question => p.questions,
        }
    }
    pub fn request(self) -> bool {
        matches!(self, Self::Approval | Self::Question)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    pub slot: String,
    pub kind: Kind,
    pub token: Value,
}
impl Alert {
    pub fn belongs_to(&self, chat: &Chat) -> bool {
        self.slot == chat.draft_id && (!self.kind.request() || self.valid(chat))
    }
    pub fn valid(&self, chat: &Chat) -> bool {
        if chat.draft_id != self.slot {
            return false;
        }
        if let Some(id) = self.token.get("asyncQuestion").and_then(Value::as_str) {
            return chat.prompts().iter().any(|q| q.id == id)
                && chat.answer_of(id).is_none()
                && !chat.answers.skipped.contains(id);
        }
        if self.kind.request() {
            chat.requests.iter().any(|r| r.id == self.token)
        } else {
            !chat.busy()
                && chat
                    .last_finished
                    .as_deref()
                    .is_some_and(|s| !s.is_empty() && s == self.token.as_str().unwrap_or_default())
        }
    }
}
#[derive(Default)]
pub struct Events {
    seen: VecDeque<Alert>,
    pending: VecDeque<Alert>,
}
impl Events {
    pub fn add(&mut self, c: &Chat, kind: Kind, token: Value) {
        if token.is_null() {
            return;
        }
        let alert = Alert {
            slot: c.draft_id.clone(),
            kind,
            token,
        };
        if self.seen.contains(&alert) {
            return;
        }
        self.seen.push_front(alert.clone());
        self.seen.truncate(96);
        self.pending.push_front(alert);
    }
    pub fn pop(&mut self) -> Option<Alert> {
        self.pending.pop_back()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disabled_and_unfocused_modes_are_independent_of_questions() {
        let mut p = Preferences::default();
        assert!(!p.sound);
        assert!(!Kind::Complete.enabled(&p, true) && Kind::Complete.enabled(&p, false));
        p.completion = p.completion.next();
        assert!(Kind::Failed.enabled(&p, true));
        p.completion = p.completion.next();
        assert!(!Kind::Failed.enabled(&p, false) && Kind::Question.enabled(&p, false));
        p.questions = false;
        assert!(!Kind::Question.enabled(&p, true) && Kind::Approval.enabled(&p, true));
    }

    #[test]
    fn transient_proxy_error_detector_and_retry_limit() {
        assert!(is_transient_proxy_error("HTTP 409 Conflict: session_initialization_in_progress"));
        assert!(is_transient_proxy_error("502 Bad Gateway"));
        assert!(is_transient_proxy_error("upstream returned 503 Service Unavailable"));
        assert!(is_transient_proxy_error("504 Gateway Timeout"));
        assert!(is_transient_proxy_error("429 Too Many Requests"));
        assert!(is_transient_proxy_error("session_initialization_in_progress"));
        assert!(!is_transient_proxy_error("401 Unauthorized"));
        assert!(!is_transient_proxy_error("Invalid prompt near line 1409"));
        assert!(!is_transient_proxy_error("token count 5020 exceeded"));

        assert!(can_auto_retry("503 Service Unavailable", 0));
        assert!(!can_auto_retry("503 Service Unavailable", 1));
        assert!(!can_auto_retry("401 Unauthorized", 0));
    }
}
