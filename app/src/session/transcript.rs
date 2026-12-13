//! Build a chat transcript separately from the virtualized, paged timeline.
//! Only visible conversation text is included. Tool logs, reasoning, attachment
//! bytes, authentication details, metadata and unsent drafts stay out.
use super::*;
use std::collections::{HashSet, VecDeque};
const MAX_MARKDOWN: usize = 32 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Reading {
    key: String,
    save: bool,
    pages: VecDeque<String>,
    turns: HashSet<String>,
    cursors: HashSet<String>,
    size: usize,
    complete: bool,
}

impl Reading {
    fn page(&mut self, page: &Value) -> Result<Option<String>, String> {
        let failure = || "The server returned incomplete chat history. Try again.".to_string();
        let data = page["data"].as_array().ok_or_else(failure)?;
        let mut block = String::new();
        // The server returns newest turns first. Items inside a turn are in
        // forward order. Identical item IDs may occur in distinct turns.
        for turn in data.iter().rev() {
            let id = turn["id"]
                .as_str()
                .filter(|k| !k.is_empty())
                .ok_or_else(failure)?;
            if !self.turns.insert(id.into()) {
                continue;
            }
            let items = turn["items"].as_array().ok_or_else(failure)?;
            for v in items {
                if !matches!(s(v, "type"), "userMessage" | "agentMessage" | "plan") {
                    continue;
                }
                let Some(m) = Message::parse(v) else { continue };
                let body = if m.questions.is_empty() {
                    m.text
                } else {
                    std::iter::once(m.text)
                        .chain(m.questions.into_iter().map(|q| q.title))
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n\n")
                };
                if body.trim().is_empty() {
                    continue;
                }
                let label = match m.role {
                    Role::User => "You",
                    Role::Agent => "Codex",
                    Role::Plan => "Plan",
                    _ => continue,
                };
                let size = body.len() + label.len() + 8;
                if size > MAX_MARKDOWN.saturating_sub(self.size) {
                    return Err("This conversation exceeds the 32 MB Markdown export limit.".into());
                }
                self.size += size;
                if !block.is_empty() {
                    block.push_str("\n\n")
                }
                block.push_str("**");
                block.push_str(label);
                block.push_str("**\n\n");
                block.push_str(body.trim_end_matches(['\n', '\r']));
            }
        }
        if !block.is_empty() {
            self.pages.push_front(block)
        }
        match page.get("nextCursor") {
            Some(Value::String(k)) if !k.is_empty() => {
                if !self.cursors.insert(k.clone()) || self.cursors.len() > 10_000 {
                    return Err(failure());
                }
                Ok(Some(k.clone()))
            }
            None | Some(Value::Null | Value::String(_)) => {
                if self.pages.is_empty() {
                    return Err("There are no messages to export yet.".into());
                }
                self.complete = true;
                Ok(None)
            }
            _ => Err(failure()),
        }
    }
}
impl Session {
    pub fn stop_transcript(&mut self) {
        self.reading = None;
        self.calls
            .retain(|_, req| !matches!(req, Request::Transcript));
    }
    pub fn reading_transcript(&self) -> bool {
        self.reading.is_some()
    }
    pub fn request_transcript(&mut self, save: bool) {
        self.stop_transcript();
        if !self.stored() {
            self.banner = Some("Open a saved chat to export a transcript.".into());
            return;
        }
        if !self.ready || self.offline {
            self.banner = Some("Connect to the local server to load the full conversation.".into());
            return;
        }
        self.reading = Some(Reading {
            key: self.active.clone(),
            save,
            ..Default::default()
        });
        self.next_transcript(None)
    }
    fn next_transcript(&mut self, cursor: Option<String>) {
        self.ask(Request::Transcript,"thread/turns/list",json!({"threadId":self.active,"itemsView":"full","limit":32,"sortDirection":"desc","cursor":cursor}))
    }
    pub(super) fn transcript_page(&mut self, page: &Value) {
        let Some(job) = self.reading.as_mut() else {
            return;
        };
        if job.key != self.active {
            self.stop_transcript();
            return;
        }
        match job.page(page) {
            Ok(Some(next)) => self.next_transcript(Some(next)),
            Ok(None) => {}
            Err(error) => {
                self.stop_transcript();
                self.banner = Some(error)
            }
        }
    }
    pub fn take_transcript(&mut self) -> Option<(bool, String)> {
        if !self.reading.as_ref()?.complete {
            return None;
        }
        let job = self.reading.take()?;
        if job.key != self.active {
            return None;
        }
        let mut output = String::with_capacity(job.size);
        for page in job.pages {
            if !output.is_empty() {
                output.push_str("\n\n")
            }
            output.push_str(&page)
        }
        output.push('\n');
        Some((job.save, output))
    }
}
