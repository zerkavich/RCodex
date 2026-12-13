//! Normalize file-change items without conflating plain new-file data with
//! unified patches. An edit belongs to its own message, even in older history.
use super::*;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Add,
    Delete,
    Update,
    Move,
    Unknown,
}
#[derive(Debug)]
pub struct Edit {
    pub path: String,
    pub destination: String,
    pub kind: Kind,
    pub content: String,
    pub complete: bool,
    pub added: usize,
    pub removed: usize,
}
#[derive(Debug, Default)]
pub struct Set {
    pub files: Vec<Edit>,
    pub omitted: usize,
    pub added: usize,
    pub removed: usize,
}
fn count(body: &str) -> (usize, usize) {
    let (mut a, mut d, mut started) = (0, 0, false);
    for line in body.lines() {
        if line.starts_with("@@ ") {
            started = true
        } else if started {
            if line.starts_with('+') {
                a += 1
            }
            if line.starts_with('-') {
                d += 1
            }
        }
    }
    (a, d)
}
impl Edit {
    pub fn file(&self) -> &str {
        if self.destination.is_empty() {
            &self.path
        } else {
            &self.destination
        }
    }
    pub fn action(&self) -> &'static str {
        match self.kind {
            Kind::Add => "Added",
            Kind::Delete => "Deleted",
            Kind::Move => "Moved",
            _ => "Edited",
        }
    }
    pub fn from_json(value: &Value, budget: &mut usize) -> Option<Self> {
        let path = s(value, "path");
        if path.is_empty() || path.len() > 32767 {
            return None;
        }
        let kind = &value["kind"];
        let mut dest = s(kind, "move_path");
        if dest.is_empty() {
            dest = s(kind, "movePath")
        }
        let kind = match s(kind, "type") {
            "add" => Kind::Add,
            "delete" => Kind::Delete,
            "update" if !dest.is_empty() => Kind::Move,
            "update" => Kind::Update,
            _ => Kind::Unknown,
        };
        let text = s(value, "diff");
        let content = if kind == Kind::Move {
            text.strip_suffix(&format!("\n\nMoved to: {dest}"))
                .unwrap_or(text)
        } else {
            text
        };
        let take = content.len().min(*budget);
        *budget -= take;
        let complete = value["diff"].is_string() && take == content.len();
        let content = &content[..content.floor_char_boundary(take)];
        let (added, removed) = match kind {
            Kind::Add => (content.lines().count(), 0),
            Kind::Delete => (0, content.lines().count()),
            _ => count(content),
        };
        Some(Self {
            path: path.into(),
            destination: dest.into(),
            kind,
            content: content.to_owned(),
            complete,
            added,
            removed,
        })
    }
    pub fn hunks(&self) -> String {
        if matches!(self.kind, Kind::Update | Kind::Move) {
            let value = &self.content;
            if value.starts_with("@@ ") {
                return value.clone();
            }
            if let Some((_, first)) = value.split_once("\n@@ ") {
                return format!("@@ {first}");
            }
            return String::new();
        }
        let mut body = String::new();
        if self.content.is_empty() {
            return body;
        }
        let prefix = match self.kind {
            Kind::Add => {
                body.push_str(&format!("@@ -0,0 +1,{} @@\n", self.added));
                '+'
            }
            Kind::Delete => {
                body.push_str(&format!("@@ -1,{} +0,0 @@\n", self.removed));
                '-'
            }
            _ => return self.content.clone(),
        };
        for line in self.content.lines() {
            body.push(prefix);
            body.push_str(line);
            body.push('\n')
        }
        if !self.content.ends_with('\n') {
            body.push_str("\\ No newline at end of file\n")
        }
        body
    }
    pub fn label(&self, dir: &str) -> String {
        let path = self.file();
        Path::new(path)
            .strip_prefix(dir)
            .ok()
            .filter(|v| !v.as_os_str().is_empty())
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|| path.replace('\\', "/"))
    }
}
impl Set {
    pub fn parse(raw: &[Value]) -> Arc<Self> {
        let mut left = 2 * 1024 * 1024;
        let mut set = Self::default();
        for value in raw.iter().take(512) {
            if let Some(file) = Edit::from_json(value, &mut left) {
                set.added += file.added;
                set.removed += file.removed;
                set.files.push(file)
            }
        }
        set.omitted = raw.len() - set.files.len();
        Arc::new(set)
    }
    pub fn summary(&self, running: bool, failed: bool) -> String {
        let count = self.files.len() + self.omitted;
        if failed {
            return "File changes not applied".into();
        }
        let action = if running { "Editing" } else { "Edited" };
        if count == 0 {
            format!("{action} files")
        } else if count == 1 && !self.files.is_empty() {
            let change = &self.files[0];
            let file = file_name(change.file());
            if running {
                format!("Editing {file}")
            } else {
                format!("{} {file}", change.action())
            }
        } else {
            format!("{action} {count} files")
        }
    }
    pub fn detail(&self) -> String {
        let mut text = String::new();
        for item in &self.files {
            if !text.is_empty() {
                text.push_str("\n\n")
            }
            text.push_str(item.file());
            text.push('\n');
            let len = item
                .content
                .len()
                .min((96usize * 1024).saturating_sub(text.len()));
            text.push_str(&item.content[..item.content.floor_char_boundary(len)]);
            if !item.complete || len < item.content.len() {
                text.push_str("\n[… preview limited …]");
                break;
            }
        }
        text
    }
}
impl Message {
    pub fn changed_files(&mut self, raw: &[Value]) {
        let set = Set::parse(raw);
        self.text = set.summary(self.running, self.failed);
        self.detail = set.detail();
        self.edits = Some(set);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whole_files_and_unified_hunks_have_distinct_line_counts() {
        let data = json!([
            {"path":r"D:\P\src\new.rs","diff":"-looks removed\r\n+looks added","kind":{"type":"add"}},
            {"path":"gone","diff":"deleted\n","kind":{"type":"delete"}},
            {"path":"old","kind":{"type":"update","move_path":"now"},"diff":"--- a/old\n+++ b/now\n@@ -3 +3,2 @@\n-last\n+new\n+value\n\nMoved to: now"},
        ]);
        let set = Set::parse(data.as_array().unwrap());
        assert_eq!((set.added, set.removed), (4, 2));
        assert_eq!(set.files[0].label("D:\\P"), "src/new.rs");
        assert!(
            set.files[0]
                .hunks()
                .contains("+-looks removed\n++looks added\n\\ No newline")
        );
        assert_eq!(set.files[2].file(), "now");
        assert!(!set.files[2].hunks().contains("Moved to:"));
        assert_eq!(set.summary(false, false), "Edited 3 files");
    }
    #[test]
    fn bounded_edits_keep_unicode_and_indicator() {
        let v = json!({"kind":{"type":"add"},"path":"one","diff":"123🌳"});
        let mut budget = 6;
        let edit = Edit::from_json(&v, &mut budget).unwrap();
        assert_eq!(budget, 0);
        assert_eq!(edit.content, "123");
        assert!(!edit.complete);
    }
}
