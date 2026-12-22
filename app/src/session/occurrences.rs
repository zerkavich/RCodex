//! Literal search for the active thread. A match outside the loaded window
//! can be opened with a single inclusive turn cursor. It never overwrites the
//! live timeline or consumes its independent pagination cursor.
use super::*;
use regex::{Regex, RegexBuilder};
use std::{collections::HashSet, ops::Range};
const MAX_HITS: usize = 2000;
#[derive(Clone, Debug)]
pub struct Hit {
    pub id: String,
    pub excerpt: String,
    #[cfg_attr(not(test), allow(dead_code))]
    pub highlight: Range<usize>,
    pub cursor: Option<String>,
    pub ordinal: usize,
}
#[derive(Clone, Debug)]
pub(super) enum SearchRequest {
    Page(u64, Option<String>),
    Turn(u64, String),
}
#[derive(Default)]
pub struct Results {
    pub term: String,
    pub hits: Vec<Hit>,
    pub selected: usize,
    pub earlier: Option<Vec<Message>>,
    pub pending: bool,
    pub loading_turn: bool,
    pub more: Option<String>,
    pub capped: bool,
    pub local_only: bool,
    pub missing: bool,
    pub version: u64,
    re: Option<Regex>,
    generation: u64,
    fetch: u64,
    thread: String,
}
fn byte_offset(text: &str, units: u64) -> Option<usize> {
    let mut at = 0;
    for (i, c) in text.char_indices() {
        if at == units {
            return Some(i);
        }
        at += c.len_utf16() as u64;
        if at > units {
            return None;
        }
    }
    (at == units).then_some(text.len())
}
fn capture(text: &str, span: Range<usize>) -> (String, Range<usize>) {
    let begin = text[..span.start]
        .char_indices()
        .rev()
        .nth(35)
        .map(|(i, _)| i)
        .unwrap_or(0);
    let end = text[span.end..]
        .char_indices()
        .nth(86)
        .map(|(i, _)| span.end + i)
        .unwrap_or(text.len());
    let mut snippet = String::new();
    if begin > 0 {
        snippet.push('…')
    }
    let i = snippet.len() + span.start - begin;
    snippet.push_str(&text[begin..end].replace(['\r', '\n', '\t'], " "));
    if end < text.len() {
        snippet.push('…')
    }
    (snippet, i..i + span.len())
}
pub fn literal(text: &str, case: bool) -> Option<Regex> {
    if text.is_empty() || text.len() > 4096 || text.contains('\0') {
        return None;
    }
    RegexBuilder::new(&regex::escape(text))
        .case_insensitive(!case)
        .build()
        .ok()
}
impl Results {
    pub fn active(&self) -> Option<&Hit> {
        self.hits.get(self.selected)
    }
    pub fn pattern(&self) -> Option<&Regex> {
        self.re.as_ref()
    }
    fn matches_local(&mut self, chat: &Chat, work: bool) {
        let Some(re) = &self.re else { return };
        for msg in &chat.messages {
            if crate::model::is_worker_update(msg)
                || (!work && matches!(msg.role, Role::Reasoning | Role::Tool))
            {
                continue;
            }
            let text = if let Some(command) = &msg.command { command } else { &msg.text };
            let details = if msg.role == Role::Tool { msg.detail.as_str() } else { "" };
            let (user_text, pasted) = if msg.role == Role::User {
                crate::model::parse_pasted_text_blocks(&msg.text)
            } else {
                Default::default()
            };
            let mut sources = if msg.role == Role::User {
                vec![user_text.as_str()]
            } else {
                vec![text.as_str(), details]
            };
            sources.extend(pasted.iter().map(|block| block.body.as_str()));
            for (ordinal, (source, range)) in sources
                .into_iter()
                .flat_map(|source| re.find_iter(source).map(move |m| (source, m.range())))
                .enumerate()
            {
                if self.hits.len() >= MAX_HITS {
                    self.capped = true;
                    return;
                }
                let (excerpt, highlight) = capture(source, range);
                self.hits.push(Hit {
                    id: msg.id.clone(),
                    cursor: None,
                    ordinal,
                    excerpt,
                    highlight,
                })
            }
        }
    }
    fn append_page(&mut self, v: &Value) {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for prior in &self.hits {
            *counts.entry(prior.id.clone()).or_default() += 1
        }
        for hit in list(v, "data") {
            if self.hits.len() >= MAX_HITS {
                self.capped = true;
                break;
            }
            let snippet = s(hit, "snippet");
            if snippet.len() > 65536 || snippet.is_empty() {
                continue;
            }
            let cursor = s(hit, "turnCursor");
            let turn = s(hit, "turnId");
            let item = s(hit, "itemId");
            if turn.is_empty() || item.is_empty() {
                continue;
            }
            let id = item_key(turn, item);
            let span = &hit["snippetMatchRange"];
            let offsets = span["start"]
                .as_u64()
                .zip(span["end"].as_u64())
                .and_then(|(a, b)| byte_offset(snippet, a).zip(byte_offset(snippet, b)))
                .and_then(|(a, b)| (a < b).then_some(a..b))
                .or_else(|| self.re.as_ref()?.find(snippet).map(|v| v.range()));
            let Some(span) = offsets else { continue };
            let (excerpt, highlight) = capture(snippet, span);
            let n = counts.entry(id.clone()).or_default();
            self.hits.push(Hit {
                id,
                excerpt,
                highlight,
                cursor: (!cursor.is_empty()).then(|| cursor.into()),
                ordinal: *n,
            });
            *n += 1;
        }
    }
}
impl Session {
    pub fn stop_find(&mut self) {
        self.calls
            .retain(|_, action| !matches!(action, Request::Occurrences(_)));
        self.found = Results {
            generation: self.found.generation.wrapping_add(1),
            version: self.found.version.wrapping_add(1),
            ..Default::default()
        };
    }
    pub fn find_in_chat(&mut self, text: String) {
        self.stop_find();
        let Some(re) = literal(&text, false) else {
            return;
        };
        let mut results = Results {
            term: text,
            thread: self.active.clone(),
            re: Some(re),
            ..std::mem::take(&mut self.found)
        };
        results.matches_local(self.chat(), self.prefs.show_work);
        results.selected = results.hits.len().saturating_sub(1);
        self.found = results;
        #[cfg(debug_assertions)]
        if std::env::args().any(|v| v == "--qa") {
            return;
        }
        if self.ready && self.stored() {
            self.fetch_occurrences(None)
        } else {
            self.found.local_only = true
        }
    }
    fn fetch_occurrences(&mut self, cursor: Option<String>) {
        self.found.pending = true;
        let args = json!({"threadId":self.active,"searchTerm":self.found.term,"limit":100,"cursor":cursor});
        self.ask(
            Request::Occurrences(SearchRequest::Page(self.found.generation, cursor)),
            "thread/searchOccurrences",
            args,
        )
    }
    pub fn move_find(&mut self, previous: bool) {
        let n = self.found.hits.len();
        if !previous
            && self.found.selected + 1 >= n
            && self.found.more.is_some()
            && !self.found.capped
            && !self.found.pending
        {
            let cursor = self.found.more.take();
            self.fetch_occurrences(cursor);
            return;
        }
        if n == 0 {
            return;
        }
        self.found.selected = if previous {
            (self.found.selected + n - 1) % n
        } else {
            (self.found.selected + 1) % n
        };
        self.resolve_hit()
    }
    pub fn select_hit_by_message(&mut self, msg_id: &str) -> bool {
        if let Some(pos) = self.found.hits.iter().position(|h| h.id == msg_id) {
            self.found.selected = pos;
            self.resolve_hit();
            true
        } else {
            false
        }
    }
    fn resolve_hit(&mut self) {
        self.found.version = self.found.version.wrapping_add(1);
        self.found.fetch = self.found.fetch.wrapping_add(1);
        self.found.earlier = None;
        self.found.missing = false;
        self.found.loading_turn = false;
        let Some(hit) = self.found.active() else {
            return;
        };
        if self.chat().messages.iter().any(|m| m.id == hit.id) {
            return;
        }
        let Some(cursor) = &hit.cursor else {
            self.found.missing = true;
            return;
        };
        let req = SearchRequest::Turn(self.found.fetch, hit.id.clone());
        let params = json!({"threadId":self.active,"itemsView":"full","cursor":cursor,"sortDirection":"desc","limit":1});
        self.found.loading_turn = true;
        self.ask(Request::Occurrences(req), "thread/turns/list", params)
    }
    pub(super) fn occurrence_reply(&mut self, request: SearchRequest, value: Option<&Value>) {
        if self.found.thread != self.active {
            return;
        }
        match request {
            SearchRequest::Page(generation, cursor) => {
                if generation != self.found.generation {
                    return;
                }
                self.found.pending = false;
                let Some(v) = value else {
                    self.found.local_only = true;
                    return;
                };
                let local = cursor.is_none();
                let mut previous = None;
                let mut saved = None;
                if local {
                    previous = self.found.active().map(|m| (m.id.clone(), m.ordinal));
                    saved = Some(std::mem::take(&mut self.found.hits));
                    self.found.capped = false;
                }
                let start = self.found.hits.len();
                self.found.append_page(v);
                let next = s(v, "nextCursor");
                self.found.more = (!next.is_empty()
                    && Some(next) != cursor.as_deref()
                    && self.found.hits.len() > start)
                    .then(|| next.into());
                if let Some(saved) = saved {
                    if self.found.hits.is_empty() && !saved.is_empty() {
                        self.found.local_only = true;
                    }
                    let loaded: HashSet<_> = self.chat().messages.iter().map(|m| m.id.clone()).collect();
                    self.found.hits.retain(|hit| !loaded.contains(&hit.id));
                    self.found.hits.extend(saved);
                }
                if self.found.hits.len() >= MAX_HITS && self.found.more.is_some() {
                    self.found.capped = true
                }
                self.found.selected = if local {
                    previous
                        .and_then(|(id, n)| {
                            self.found
                                .hits
                                .iter()
                                .position(|h| h.id == id && h.ordinal == n)
                        })
                        .unwrap_or_else(|| self.found.hits.len().saturating_sub(1))
                } else {
                    start.min(self.found.hits.len().saturating_sub(1))
                };
                self.resolve_hit()
            }
            SearchRequest::Turn(fetch, id) => {
                if fetch != self.found.fetch || self.found.active().is_none_or(|hit| hit.id != id) {
                    return;
                }
                self.found.loading_turn = false;
                if let Some(v) = value {
                    let mut temp = Chat::default();
                    temp.merge_older(v);
                    if temp.messages.iter().any(|msg| msg.id == id) {
                        self.found.earlier = Some(temp.messages);
                        self.found.version = self.found.version.wrapping_add(1);
                        return;
                    }
                }
                self.found.missing = true
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn server_utf16_offsets_preserve_emoji_and_non_latin_text() {
        let input = "A🍎 مرحبا\n界";
        assert_eq!(byte_offset(input, 1), Some(1));
        assert_eq!(byte_offset(input, 2), None);
        assert_eq!(byte_offset(input, 3), Some(5));
        assert_eq!(byte_offset(input, 11), Some(input.len()));
        let mut results = Results::default();
        results.append_page(&json!({"data":[{"itemId":"x","turnId":"t","turnCursor":"u","snippet":input,"snippetMatchRange":{"start":4,"end":9}}]}));
        let hit = results.active().unwrap();
        assert_eq!(&hit.excerpt[hit.highlight.clone()], "مرحبا");
    }
    #[test]
    fn literal_punctuation_and_multibyte_excerpt_ranges() {
        let re = literal("Ρ.*", false).unwrap();
        let full = format!("{}ρ.*{}", "🍒".repeat(500), "é".repeat(1000));
        let (excerpt, span) = capture(&full, re.find(&full).unwrap().range());
        assert_eq!(&excerpt[span], "ρ.*");
        assert!(excerpt.starts_with('…'));
        assert!(excerpt.ends_with('…'));
        assert!(!re.is_match("Ρabc"))
    }
}
