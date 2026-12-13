use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ReviewKind {
    #[default]
    Working,
    Base,
    Commit,
    Instructions,
}
impl ReviewKind {
    pub const ALL: [Self; 4] = [Self::Working, Self::Base, Self::Commit, Self::Instructions];
    pub fn label(self) -> &'static str {
        match self {
            Self::Working => "Uncommitted changes",
            Self::Base => "Compare to a branch",
            Self::Commit => "A specific commit",
            Self::Instructions => "Custom instructions",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Self::Working => "",
            Self::Base => "Base branch",
            Self::Commit => "Commit SHA",
            Self::Instructions => "What should Codex review?",
        }
    }
    pub fn params(self, text: &str) -> Option<Value> {
        let text = text.trim();
        if text.contains(['\n', '\r', '\0']) || text.len() > 8192 {
            return None;
        }
        Some(match self {
            Self::Working => json!({"type":"uncommittedChanges"}),
            Self::Base
                if !text.is_empty() && !text.starts_with('-') && !text.contains([' ', '\t']) =>
            {
                json!({"type":"baseBranch","branch":text})
            }
            Self::Commit
                if (7..=64).contains(&text.len())
                    && text.bytes().all(|v| v.is_ascii_hexdigit()) =>
            {
                json!({"type":"commit","sha":text})
            }
            Self::Instructions if !text.is_empty() => json!({"type":"custom","instructions":text}),
            _ => return None,
        })
    }
}
