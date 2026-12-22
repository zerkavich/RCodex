//! Non-blocking full-text search across all local chats and rollout sessions.
use super::*;
use crate::model::{Role, Thread, is_worker_update};
use regex::{Regex, RegexBuilder};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{BufRead, BufReader, Read},
    ops::Range,
    path::{Path, PathBuf},
};

const MAX_RESULTS: usize = 80;
const MAX_HITS_PER_THREAD: usize = 3;
const MAX_ROLLOUT_BYTES: u64 = 12 * 1024 * 1024;
const MAX_ROLLOUT_LINES: usize = 20_000;

#[derive(Clone, Debug)]
pub(super) struct SearchHit {
    pub thread_id: String,
    pub rollout: Option<Thread>,
    pub message_id: Option<String>,
    pub title: String,
    pub project: String,
    pub date: String,
    pub snippet: String,
    pub highlight: Range<usize>,
    pub term: String,
    pub updated_at: i64,
    pub title_match: bool,
}

#[derive(Clone, Debug)]
pub(super) struct PendingFind {
    pub thread_id: String,
    pub term: String,
    pub message_id: Option<String>,
    pub started: std::time::Instant,
}

#[derive(Clone, Debug)]
pub(super) struct LoadedThread {
    pub id: String,
    pub title: String,
    pub cwd: String,
    pub updated: i64,
    pub path: String,
    pub messages: Vec<(Option<String>, String)>,
}

#[derive(Default)]
pub(super) struct State {
    pub term: String,
    pub hits: Vec<SearchHit>,
    pub busy: bool,
    pub truncated: bool,
    pub generation: u64,
    pub pending_find: Option<PendingFind>,
    pub rollouts: Vec<Thread>,
    pub rollout_generation: u64,
}

impl State {
    pub fn reset(&mut self) {
        self.term.clear();
        self.hits.clear();
        self.busy = false;
        self.truncated = false;
        self.pending_find = None;
        self.generation += 1;
    }
}

fn compile_literal(query: &str) -> Option<Regex> {
    let trimmed = query.trim();
    if trimmed.is_empty() || trimmed.len() > 512 || trimmed.contains('\0') {
        return None;
    }
    RegexBuilder::new(&regex::escape(trimmed))
        .case_insensitive(true)
        .build()
        .ok()
}

pub(super) fn make_snippet(text: &str, span: Range<usize>) -> (String, Range<usize>) {
    let begin = text[..span.start]
        .char_indices()
        .rev()
        .nth(40)
        .map(|(i, _)| i)
        .unwrap_or(0);
    let end = text[span.end..]
        .char_indices()
        .nth(96)
        .map(|(i, _)| span.end + i)
        .unwrap_or(text.len());
    let mut snippet = String::new();
    if begin > 0 {
        snippet.push('…');
    }
    let start = snippet.len() + span.start - begin;
    snippet.push_str(&text[begin..end].replace(['\r', '\n', '\t'], " "));
    if end < text.len() {
        snippet.push('…');
    }
    let hl_end = (start + span.len()).min(snippet.len());
    (snippet, start..hl_end)
}

fn format_date(ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|dt| dt.with_timezone(&chrono::Local).format("%d.%m.%Y").to_string())
        .unwrap_or_default()
}

fn project_label(cwd: &str) -> String {
    let trimmed = cwd.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    Path::new(trimmed)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(trimmed)
        .to_owned()
}

fn rollout_message(line: &str) -> Option<(Role, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() || !trimmed.starts_with('{') {
        return None;
    }
    let v: Value = serde_json::from_str(trimmed).ok()?;
    let kind = v.get("type").and_then(Value::as_str).unwrap_or_default();
    if kind == "response_item" {
        let payload = v.get("payload")?;
        let ptype = payload.get("type").and_then(Value::as_str).unwrap_or_default();
        if ptype != "message" {
            return None;
        }
        let role = payload.get("role").and_then(Value::as_str).unwrap_or_default();
        if !matches!(role, "user" | "assistant") {
            return None;
        }
        let mut parts = Vec::new();
        if let Some(items) = payload.get("content").and_then(Value::as_array) {
            for item in items {
                if let Some(t) = item.get("text").and_then(Value::as_str)
                    && !t.trim().is_empty()
                {
                    parts.push(t);
                }
            }
        }
        return (!parts.is_empty()).then(|| (
            if role == "user" { Role::User } else { Role::Agent },
            parts.join("\n"),
        ));
    }
    if kind == "event_msg" {
        let payload = v.get("payload")?;
        let ptype = payload.get("type").and_then(Value::as_str).unwrap_or_default();
        if matches!(ptype, "user_message" | "agent_message") {
            return payload
                .get("message")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(|text| (
                    if ptype == "user_message" { Role::User } else { Role::Agent },
                    text.to_owned(),
                ));
        }
        return None;
    }
    // Generic fallback for simplified fixture JSONL entries.
    if let Some(role) = v.get("role").and_then(Value::as_str)
        && matches!(role, "user" | "assistant")
        && let Some(t) = v.get("text").and_then(Value::as_str)
        && !t.trim().is_empty()
    {
        return Some((if role == "user" { Role::User } else { Role::Agent }, t.to_owned()));
    }
    None
}

fn search_rollout_file(path: &Path, re: &Regex, max_hits: usize) -> Vec<(String, Range<usize>)> {
    let Ok(meta) = fs::metadata(path) else {
        return Vec::new();
    };
    if !meta.is_file() || meta.len() > MAX_ROLLOUT_BYTES {
        return Vec::new();
    }
    let Ok(file) = fs::File::open(path) else {
        return Vec::new();
    };
    let reader = BufReader::new(file);
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    for (idx, line) in reader.lines().enumerate() {
        if idx >= MAX_ROLLOUT_LINES || hits.len() >= max_hits {
            break;
        }
        let Ok(line) = line else {
            break;
        };
        let Some((_, text)) = rollout_message(&line) else {
            continue;
        };
        if let Some(m) = re.find(&text) {
            let (snippet, hl) = make_snippet(&text, m.start()..m.end());
            if seen.insert(snippet.clone()) {
                hits.push((snippet, hl));
            }
        }
    }
    hits
}

fn collect_rollout_files(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    if depth == 0 || !dir.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_rollout_files(&p, depth - 1, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("jsonl")
            && p.file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.starts_with("rollout-"))
        {
            out.push(p);
        }
    }
}

fn rollout_session_meta(path: &Path) -> Option<(String, String, i64)> {
    let file = fs::File::open(path).ok()?;
    let mut first = String::new();
    BufReader::new(file.take(64 * 1024)).read_line(&mut first).ok()?;
    let v: Value = serde_json::from_str(first.trim()).ok()?;
    let payload = v.get("payload").unwrap_or(&v);
    let id = payload
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    if id.is_empty() || id.starts_with('@') {
        return None;
    }
    let cwd = payload
        .get("cwd")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let ts = fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Some((id, cwd, ts))
}

fn local_rollouts(home: &Path) -> Vec<Thread> {
    let mut titles = HashMap::new();
    if let Ok(file) = fs::File::open(home.join("session_index.jsonl")) {
        for line in BufReader::new(file.take(MAX_ROLLOUT_BYTES)).lines().map_while(Result::ok) {
            if let Ok(row) = serde_json::from_str::<Value>(&line)
                && let (Some(id), Some(title)) = (row["id"].as_str(), row["thread_name"].as_str())
                && !title.trim().is_empty()
            {
                titles.insert(id.to_owned(), one_line(title, 160));
            }
        }
    }
    let mut rows = Vec::new();
    for (folder, depth, archived) in [("sessions", 4, false), ("archived_sessions", 2, true)] {
        let mut paths = Vec::new();
        collect_rollout_files(&home.join(folder), depth, &mut paths);
        rows.extend(paths.into_iter().filter_map(|path| {
            let (id, cwd, updated) = rollout_session_meta(&path)?;
            Some(Thread {
                title: titles.get(&id).cloned().unwrap_or_else(|| tr("Локальный чат").to_owned()),
                id,
                cwd,
                updated,
                path: path.to_string_lossy().into_owned(),
                archived,
                ..Thread::default()
            })
        }));
    }
    rows.sort_by(|a, b| b.updated.cmp(&a.updated).then_with(|| a.archived.cmp(&b.archived)));
    let mut seen = HashSet::new();
    rows.retain(|row| seen.insert(row.id.clone()));
    rows
}

fn read_rollout(thread: &Thread, home: &Path) -> Option<Vec<Message>> {
    let path = Path::new(&thread.path).canonicalize().ok()?;
    let home = home.canonicalize().ok()?;
    if !path.starts_with(home.join("sessions"))
        && !path.starts_with(home.join("archived_sessions"))
    {
        return None;
    }
    if rollout_session_meta(&path)?.0 != thread.id {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let mut messages: Vec<Message> = Vec::new();
    for (index, line) in BufReader::new(file.take(MAX_ROLLOUT_BYTES))
        .lines()
        .take(MAX_ROLLOUT_LINES)
        .enumerate()
    {
        let Ok(line) = line else { break };
        let Some((role, text)) = rollout_message(&line) else { continue };
        if messages.last().is_some_and(|msg| msg.role == role && msg.text == text) {
            continue;
        }
        messages.push(Message::new(&format!("rollout-{index}"), role, text));
    }
    Some(messages)
}

pub(super) fn search_chats_blocking(
    threads: &[Thread],
    loaded: &[LoadedThread],
    home: &Path,
    query: &str,
    max_results: usize,
) -> (Vec<SearchHit>, bool) {
    let Some(re) = compile_literal(query) else {
        return (Vec::new(), false);
    };
    let term = query.trim().to_owned();
    let mut hits = Vec::new();
    let mut seen_threads = HashSet::new();
    let mut thread_index: HashMap<String, (String, String, i64, String)> = HashMap::new();
    for t in threads {
        thread_index.insert(
            t.id.clone(),
            (t.title.clone(), t.cwd.clone(), t.updated, t.path.clone()),
        );
    }
    for l in loaded {
        thread_index
            .entry(l.id.clone())
            .or_insert_with(|| (l.title.clone(), l.cwd.clone(), l.updated, l.path.clone()));
    }

    let mut truncated = false;

    // 1) In-memory loaded messages (instant results for open/recent chats).
    for l in loaded {
        seen_threads.insert(l.id.clone());
        let title = if l.title.trim().is_empty() {
            tr("Без названия").to_owned()
        } else {
            l.title.clone()
        };
        let mut count = 0;
        if let Some(m) = re.find(&title) {
            let (snippet, hl) = make_snippet(&title, m.start()..m.end());
            hits.push(SearchHit {
                thread_id: l.id.clone(),
                rollout: None,
                message_id: None,
                title: title.clone(),
                project: project_label(&l.cwd),
                date: format_date(l.updated),
                snippet,
                highlight: hl,
                term: term.clone(),
                updated_at: l.updated,
                title_match: true,
            });
            count += 1;
        }
        let mut seen_snippets = HashSet::new();
        for (msg_id, msg) in &l.messages {
            if count >= MAX_HITS_PER_THREAD {
                break;
            }
            if let Some(m) = re.find(msg) {
                let (snippet, hl) = make_snippet(msg, m.start()..m.end());
                if seen_snippets.insert(snippet.clone()) {
                    hits.push(SearchHit {
                        thread_id: l.id.clone(),
                        rollout: None,
                        message_id: msg_id.clone(),
                        title: title.clone(),
                        project: project_label(&l.cwd),
                        date: format_date(l.updated),
                        snippet,
                        highlight: hl,
                        term: term.clone(),
                        updated_at: l.updated,
                        title_match: false,
                    });
                    count += 1;
                }
            }
        }
        if hits.len() >= max_results {
            truncated = true;
            break;
        }
    }

    // 2) Known threads from sidebar index (title + rollout file on disk).
    if !truncated {
        for t in threads {
            if seen_threads.contains(&t.id) {
                continue;
            }
            seen_threads.insert(t.id.clone());
            let title = if t.title.trim().is_empty() {
                tr("Без названия").to_owned()
            } else {
                t.title.clone()
            };
            let mut count = 0;
            if let Some(m) = re.find(&title) {
                let (snippet, hl) = make_snippet(&title, m.start()..m.end());
                hits.push(SearchHit {
                    thread_id: t.id.clone(),
                    rollout: None,
                    message_id: None,
                    title: title.clone(),
                    project: project_label(&t.cwd),
                    date: format_date(t.updated),
                    snippet,
                    highlight: hl,
                    term: term.clone(),
                    updated_at: t.updated,
                    title_match: true,
                });
                count += 1;
            }
            let path = Path::new(&t.path);
            if count < MAX_HITS_PER_THREAD && !t.path.is_empty() && path.is_file() {
                for (snippet, hl) in search_rollout_file(path, &re, MAX_HITS_PER_THREAD - count) {
                    hits.push(SearchHit {
                        thread_id: t.id.clone(),
                        rollout: None,
                        message_id: None,
                        title: title.clone(),
                        project: project_label(&t.cwd),
                        date: format_date(t.updated),
                        snippet,
                        highlight: hl,
                        term: term.clone(),
                        updated_at: t.updated,
                        title_match: false,
                    });
                    count += 1;
                }
            }
            if count == 0
                && !t.snippet.is_empty()
                && let Some(m) = re.find(&t.snippet)
            {
                let (snippet, hl) = make_snippet(&t.snippet, m.start()..m.end());
                hits.push(SearchHit {
                    thread_id: t.id.clone(),
                    rollout: None,
                    message_id: None,
                    title,
                    project: project_label(&t.cwd),
                    date: format_date(t.updated),
                    snippet,
                    highlight: hl,
                    term: term.clone(),
                    updated_at: t.updated,
                    title_match: false,
                });
            }
            if hits.len() >= max_results {
                truncated = true;
                break;
            }
        }
    }

    // 3) Fallback scan of local CODEX_HOME/sessions & archived_sessions for any unindexed rollouts.
    if !truncated {
        for row in local_rollouts(home) {
            if hits.len() >= max_results {
                truncated = true;
                break;
            }
            let id = &row.id;
            if seen_threads.contains(id) {
                continue;
            }
            let found = search_rollout_file(Path::new(&row.path), &re, MAX_HITS_PER_THREAD);
            if found.is_empty() {
                continue;
            }
            seen_threads.insert(id.clone());
            let (title, real_cwd, updated, _) = thread_index
                .get(id)
                .cloned()
                .unwrap_or_else(|| (row.title.clone(), row.cwd.clone(), row.updated, row.path.clone()));
            let title = if title.trim().is_empty() {
                tr("Локальный чат").to_owned()
            } else {
                title
            };
            for (snippet, hl) in found {
                hits.push(SearchHit {
                    thread_id: id.clone(),
                    rollout: Some(row.clone()),
                    message_id: None,
                    title: title.clone(),
                    project: project_label(&real_cwd),
                    date: format_date(updated),
                    snippet,
                    highlight: hl,
                    term: term.clone(),
                    updated_at: updated,
                    title_match: false,
                });
                if hits.len() >= max_results {
                    truncated = true;
                    break;
                }
            }
        }
    }

    hits.sort_by(|a, b| {
        b.title_match
            .cmp(&a.title_match)
            .then_with(|| b.updated_at.cmp(&a.updated_at))
    });
    if hits.len() > max_results {
        hits.truncate(max_results);
        truncated = true;
    }
    (hits, truncated)
}

impl Desktop {
    pub(super) fn refresh_rollout_catalog(&mut self, w: &mut Win, cx: &mut Cx) {
        self.global_search.rollout_generation += 1;
        let generation = self.global_search.rollout_generation;
        let epoch = self.session.account_epoch;
        let home = crate::transport::codex_home();
        let work = cx.background_executor().spawn(async move { local_rollouts(&home) });
        cx.spawn_in(w, async move |weak, ctx| {
            let rows = work.await;
            let _ = weak.update(ctx, |t, cx| {
                if t.global_search.rollout_generation == generation && t.session.account_epoch == epoch {
                    t.global_search.rollouts = rows;
                    cx.notify();
                }
            });
        }).detach();
    }

    pub(super) fn open_rollout_fallback(&mut self, w: &mut Win, cx: &mut Cx) {
        let chat = self.chat();
        if chat.loaded || chat.loading || (self.session.ready && chat.history_error != Some(false)) {
            return;
        }
        let mut thread = chat.info.clone();
        if thread.path.is_empty()
            && let Some(local) = self.global_search.rollouts.iter().find(|row| row.id == thread.id)
        {
            thread.path.clone_from(&local.path);
        }
        if thread.path.is_empty() {
            return;
        }
        let epoch = self.session.account_epoch;
        let slot = chat.draft_id.clone();
        let chat = self.session.chat_mut();
        chat.history_generation = chat.history_generation.wrapping_add(1);
        let generation = chat.history_generation;
        chat.loading = true;
        let home = crate::transport::codex_home();
        let work = cx.background_executor().spawn(async move {
            let messages = read_rollout(&thread, &home);
            (thread.id, messages)
        });
        cx.spawn_in(w, async move |weak, ctx| {
            let (id, messages) = work.await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                if t.session.account_epoch != epoch
                    || !t.session.chats.get(&id).is_some_and(|chat| {
                        chat.draft_id == slot
                            && chat.history_generation == generation
                            && chat.loading
                            && !chat.loaded
                    })
                {
                    return;
                }
                let chat = t.session.chats.get_mut(&id).unwrap();
                chat.loading = false;
                if !chat.loaded {
                    if let Some(messages) = messages {
                        chat.messages = messages;
                        chat.timeline_revision += 1;
                        chat.loaded = true;
                        chat.history_error = None;
                    } else {
                        chat.history_error = Some(false);
                    }
                }
                if t.session.active == id {
                    t.apply_pending_global_find(w, cx);
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn schedule_global_search(&mut self, term: String, w: &mut Win, cx: &mut Cx) {
        self.global_search.generation += 1;
        let generation = self.global_search.generation;
        let trimmed = term.trim().to_owned();
        self.global_search.term = trimmed.clone();
        if self.modal == Some(Modal::GlobalSearch) {
            self.selected_index = 0;
            self.results_scroll.set_offset(point(px(0.), px(0.)));
        }
        if trimmed.is_empty() {
            self.global_search.hits.clear();
            self.global_search.busy = false;
            self.global_search.truncated = false;
            cx.notify();
            return;
        }
        self.global_search.busy = true;
        let threads: Vec<Thread> = self
            .session
            .threads
            .iter()
            .chain(self.session.archived.iter())
            .cloned()
            .collect();
        let loaded: Vec<LoadedThread> = self
            .session
            .chats
            .iter()
            .filter(|(k, _)| !k.starts_with('@'))
            .map(|(id, c)| LoadedThread {
                id: id.clone(),
                title: c.info.title.clone(),
                cwd: c.info.cwd.clone(),
                updated: c.info.updated,
                path: c.info.path.clone(),
                messages: c
                    .messages
                    .iter()
                    .filter(|m| !is_worker_update(m) && !m.text.trim().is_empty())
                    .map(|m| (Some(m.id.clone()), m.text.clone()))
                    .collect(),
            })
            .collect();
        let home = crate::transport::codex_home();
        cx.spawn_in(w, async move |weak, ctx| {
            ctx.background_executor()
                .timer(Duration::from_millis(160))
                .await;
            let still_current = weak
                .update(ctx, |t, _| {
                    t.global_search.generation == generation
                        && (t.modal == Some(Modal::GlobalSearch)
                            || (t.modal == Some(Modal::Search)
                                && matches!(t.scope, palette::Scope::All | palette::Scope::Text)))
                })
                .unwrap_or(false);
            if !still_current {
                return;
            }
            let (hits, truncated) = ctx
                .background_executor()
                .spawn(async move {
                    search_chats_blocking(&threads, &loaded, &home, &trimmed, MAX_RESULTS)
                })
                .await;
            let _ = weak.update(ctx, |t, cx| {
                if t.global_search.generation == generation
                    && (t.modal == Some(Modal::GlobalSearch)
                        || (t.modal == Some(Modal::Search)
                            && matches!(t.scope, palette::Scope::All | palette::Scope::Text)))
                {
                    t.global_search.hits = hits;
                    t.global_search.truncated = truncated;
                    t.global_search.busy = false;
                    if t.modal == Some(Modal::GlobalSearch) || t.scope == palette::Scope::Text {
                        t.selected_index = 0;
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn commit_global_search(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some(hit) = self
            .global_search
            .hits
            .get(self.selected_index)
            .cloned()
        else {
            return;
        };
        self.open_global_search_hit(hit, w, cx);
    }

    pub(super) fn open_global_search_hit(&mut self, hit: SearchHit, w: &mut Win, cx: &mut Cx) {
        self.modal = None;
        let term = hit.term;
        let target = hit.thread_id;
        let message_id = hit.message_id;
        if let Some(thread) = hit.rollout {
            self.switch_displayed(thread, w, cx);
        } else if self.session.active != target {
            self.switch(target.clone(), w, cx);
        }
        if self.session.active != target {
            self.session.banner = Some(tr("Chat unavailable").to_owned());
            cx.notify();
            return;
        }
        self.global_search.pending_find = Some(PendingFind {
            thread_id: target,
            term,
            message_id,
            started: std::time::Instant::now(),
        });
        self.apply_pending_global_find(w, cx);
        cx.notify();
    }

    pub(super) fn apply_pending_global_find(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some(pending) = self.global_search.pending_find.clone() else {
            return;
        };
        if self.session.active != pending.thread_id {
            return;
        }
        let timed_out = pending.started.elapsed() > Duration::from_secs(10);
        let still_loading = self.chat().loading
            || (!self.chat().loaded && self.chat().messages.is_empty() && self.session.ready);
        if still_loading && !timed_out {
            return;
        }
        self.global_search.pending_find = None;
        self.open_finder_with_target(pending.term, pending.message_id, w, cx);
    }

}

#[cfg(test)]
mod tests {
    use super::{LoadedThread, Thread, search_chats_blocking};
    use std::{collections::HashSet, fs, path::Path};

    #[core::prelude::v1::test]
    fn indexes_and_searches_loaded_and_rollout_chats() {
        let dir = Path::new(r"D:\CodexRust\work")
            .join(format!("global-search-test-{}", uuid::Uuid::new_v4()));
        let sess = dir.join("sessions").join("2026").join("12").join("22");
        fs::create_dir_all(&sess).unwrap();

        let rollout = sess.join("rollout-2026-12-22-t-disk.jsonl");
        let lines = [
            serde_json::json!({"type":"session_meta","payload":{"id":"t-disk","cwd":"D:\\ProjDisk"}}).to_string(),
            serde_json::json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"How do we fix the needle-alpha bug?"}]}}).to_string(),
            serde_json::json!({"type":"event_msg","payload":{"type":"agent_message","message":"Try updating the needle-alpha parser"}}).to_string(),
        ];
        fs::write(&rollout, lines.join("\n")).unwrap();

        let threads = vec![Thread {
            id: "t-known".into(),
            title: "Known chat".into(),
            cwd: r"D:\ProjKnown".into(),
            updated: 1_766_361_600,
            path: String::new(),
            snippet: "summary mentions needle-alpha".into(),
            ..Thread::default()
        }];
        let loaded = vec![LoadedThread {
            id: "t-live".into(),
            title: "Active chat".into(),
            cwd: r"D:\ProjLive".into(),
            updated: 1_766_400_000,
            path: String::new(),
            messages: vec![(Some("m-1".into()), "Discussing NEEDLE-ALPHA behavior right now".into())],
        }];

        let (hits, truncated) = search_chats_blocking(&threads, &loaded, &dir, "needle-alpha", 20);
        assert!(!truncated);
        let ids: HashSet<&str> = hits.iter().map(|h| h.thread_id.as_str()).collect();
        assert!(ids.contains("t-live"));
        assert!(ids.contains("t-known"));
        assert!(ids.contains("t-disk"));
        assert!(hits.iter().all(|h| !h.highlight.is_empty()));
        assert!(hits.iter().any(|h| h.project == "ProjDisk"));
        let thread = hits.iter().find_map(|hit| hit.rollout.as_ref()).unwrap();
        let messages = super::read_rollout(thread, &dir).unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, crate::model::Role::User);
        assert_eq!(messages[1].role, crate::model::Role::Agent);
        assert!(super::read_rollout(&threads[0], &dir).is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
