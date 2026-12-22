//! Non-blocking full-text search across all local chats and rollout sessions.
use super::*;
use crate::model::{Thread, is_worker_update};
use regex::{Regex, RegexBuilder};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{BufRead, BufReader},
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
pub(super) struct LoadedThread {
    pub id: String,
    pub title: String,
    pub cwd: String,
    pub updated: i64,
    pub path: String,
    pub messages: Vec<String>,
}

#[derive(Default)]
pub(super) struct State {
    pub term: String,
    pub hits: Vec<SearchHit>,
    pub busy: bool,
    pub truncated: bool,
    pub generation: u64,
    pub pending_find: Option<(String, String)>,
}

impl State {
    pub fn reset(&mut self) {
        self.term.clear();
        self.hits.clear();
        self.busy = false;
        self.truncated = false;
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

/// Extract searchable user/assistant text from a single Codex rollout JSONL line.
pub(super) fn extract_rollout_text(line: &str) -> Option<String> {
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
        return (!parts.is_empty()).then(|| parts.join("\n"));
    }
    if kind == "event_msg" {
        let payload = v.get("payload")?;
        let ptype = payload.get("type").and_then(Value::as_str).unwrap_or_default();
        if matches!(ptype, "user_message" | "agent_message") {
            return payload
                .get("message")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned);
        }
        return None;
    }
    // Generic fallback for simplified fixture JSONL entries.
    if let Some(role) = v.get("role").and_then(Value::as_str)
        && matches!(role, "user" | "assistant")
        && let Some(t) = v.get("text").and_then(Value::as_str)
        && !t.trim().is_empty()
    {
        return Some(t.to_owned());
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
        let Some(text) = extract_rollout_text(&line) else {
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
    BufReader::new(file).read_line(&mut first).ok()?;
    let v: Value = serde_json::from_str(first.trim()).ok()?;
    let payload = v.get("payload").unwrap_or(&v);
    let id = payload
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    if id.is_empty() {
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
        for msg in &l.messages {
            if count >= MAX_HITS_PER_THREAD {
                break;
            }
            if let Some(m) = re.find(msg) {
                let (snippet, hl) = make_snippet(msg, m.start()..m.end());
                if seen_snippets.insert(snippet.clone()) {
                    hits.push(SearchHit {
                        thread_id: l.id.clone(),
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
        let mut files = Vec::new();
        collect_rollout_files(&home.join("sessions"), 4, &mut files);
        collect_rollout_files(&home.join("archived_sessions"), 2, &mut files);
        for file in files {
            if hits.len() >= max_results {
                truncated = true;
                break;
            }
            let Some((id, cwd, mtime)) = rollout_session_meta(&file) else {
                continue;
            };
            if seen_threads.contains(&id) {
                continue;
            }
            let found = search_rollout_file(&file, &re, MAX_HITS_PER_THREAD);
            if found.is_empty() {
                continue;
            }
            seen_threads.insert(id.clone());
            let (title, real_cwd, updated, _) = thread_index
                .get(&id)
                .cloned()
                .unwrap_or_else(|| (tr("Локальный чат").to_owned(), cwd, mtime, String::new()));
            let title = if title.trim().is_empty() {
                tr("Локальный чат").to_owned()
            } else {
                title
            };
            for (snippet, hl) in found {
                hits.push(SearchHit {
                    thread_id: id.clone(),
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
    pub(super) fn open_global_search(&mut self, w: &mut Win, cx: &mut Cx) {
        self.show_modal(Modal::GlobalSearch, w, cx);
    }

    pub(super) fn schedule_global_search(&mut self, term: String, w: &mut Win, cx: &mut Cx) {
        self.global_search.generation += 1;
        let generation = self.global_search.generation;
        let trimmed = term.trim().to_owned();
        self.global_search.term = trimmed.clone();
        self.selected_index = 0;
        self.results_scroll.set_offset(point(px(0.), px(0.)));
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
                    .map(|m| m.text.clone())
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
                        && t.modal == Some(Modal::GlobalSearch)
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
                    && t.modal == Some(Modal::GlobalSearch)
                {
                    t.global_search.hits = hits;
                    t.global_search.truncated = truncated;
                    t.global_search.busy = false;
                    t.selected_index = 0;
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
        if self.session.active != target {
            self.switch(target.clone(), w, cx);
        }
        self.global_search.pending_find = Some((target, term.clone()));
        self.apply_pending_global_find(w, cx);
        cx.notify();
    }

    pub(super) fn apply_pending_global_find(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some((thread_id, term)) = self.global_search.pending_find.clone() else {
            return;
        };
        if self.session.active != thread_id {
            return;
        }
        if !self.chat().loaded && self.chat().loading {
            return;
        }
        self.global_search.pending_find = None;
        self.open_finder_with_term(term, w, cx);
    }

    pub(super) fn global_search_dialog(&self, width: f32, height: f32, cx: &mut Cx) -> Tile {
        let c = self.colors();
        let light = self.prefs().light;
        let w = (width - 40.).clamp(360., 600.);
        let max_h = (height - 120.).clamp(240., 520.);
        let match_mark = |active: bool| -> HighlightStyle {
            let (bg, fg) = if light {
                if active {
                    (0x0285ff2e, c.fg)
                } else {
                    (0x0285ff1a, c.fg)
                }
            } else if active {
                (0x99ceff3a, 0xffffff)
            } else {
                (0x99ceff22, c.fg)
            };
            HighlightStyle {
                color: Some(rgb(fg).into()),
                background_color: Some(rgba(bg).into()),
                ..Default::default()
            }
        };
        let mut card = col()
            .id("global-search-modal")
            .w(px(w))
            .max_h(px(max_h))
            .rounded(px(14.))
            .bg(rgb(c.pop))
            .border_1()
            .border_color(rgb(c.pop_border))
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                row()
                    .w_full()
                    .flex_shrink_0()
                    .h(px(48.))
                    .px(px(14.))
                    .gap(px(10.))
                    .items_center()
                    .child(icon("search", 16., c.muted))
                    .child(
                        div().min_w_0().flex_1().child(
                            Input::new(&self.query)
                                .appearance(false)
                                .bordered(false)
                                .aria_label(tr("Поиск по содержимому всех чатов")),
                        ),
                    )
                    .child(
                        label("Ctrl+Shift+F")
                            .flex_shrink_0()
                            .px(px(6.))
                            .py(px(2.))
                            .rounded(px(5.))
                            .bg(rgb(c.raised))
                            .border_1()
                            .border_color(rgb(c.border))
                            .text_size(px(11.))
                            .text_color(rgb(c.muted)),
                    ),
            )
            .child(line(c));

        let mut list = col()
            .id("global-search-results")
            .w_full()
            .flex_1()
            .min_h(px(120.))
            .max_h(px((max_h - 94.).max(140.)))
            .overflow_y_scroll()
            .track_scroll(&self.results_scroll)
            .px(px(8.))
            .py(px(6.))
            .gap(px(2.));

        if self.global_search.busy {
            list = list.child(
                row()
                    .w_full()
                    .justify_center()
                    .py(px(32.))
                    .child(
                        label(tr("Поиск…"))
                            .text_size(px(13.))
                            .text_color(rgb(c.muted)),
                    ),
            );
        } else if self.global_search.term.is_empty() {
            list = list.child(
                row()
                    .w_full()
                    .justify_center()
                    .py(px(32.))
                    .child(
                        label(tr("Введите текст для поиска по всем локальным чатам"))
                            .text_size(px(13.))
                            .text_color(rgb(c.muted)),
                    ),
            );
        } else if self.global_search.hits.is_empty() {
            list = list.child(
                row()
                    .w_full()
                    .justify_center()
                    .py(px(32.))
                    .child(
                        label(tr("Совпадений не найдено"))
                            .text_size(px(13.))
                            .text_color(rgb(c.muted)),
                    ),
            );
        } else {
            for (i, hit) in self.global_search.hits.iter().enumerate() {
                let selected = i == self.selected_index;
                let clicked = hit.clone();
                let meta = match (hit.date.is_empty(), hit.project.is_empty()) {
                    (false, false) => format!("{} · {}", hit.date, hit.project),
                    (false, true) => hit.date.clone(),
                    (true, false) => hit.project.clone(),
                    (true, true) => String::new(),
                };
                let snippet_el = StyledText::new(hit.snippet.clone())
                    .with_highlights([(hit.highlight.clone(), match_mark(selected))]);
                let item = tile(("gsearch-hit", i), cx, move |t, w, cx| {
                    t.open_global_search_hit(clicked.clone(), w, cx)
                })
                .w_full()
                .flex_col()
                .items_start()
                .gap(px(3.))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(9.))
                .when(selected, |s| s.bg(c.chrome_hover()))
                .hover(move |s| s.bg(c.chrome_hover()))
                .child(
                    row()
                        .w_full()
                        .gap(px(8.))
                        .items_center()
                        .child(
                            label(hit.title.clone())
                                .min_w_0()
                                .flex_1()
                                .truncate()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(c.fg)),
                        )
                        .when(!meta.is_empty(), |s| {
                            s.child(
                                label(meta)
                                    .flex_shrink_0()
                                    .text_size(px(11.5))
                                    .text_color(rgb(c.muted)),
                            )
                        }),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .truncate()
                        .text_size(px(12.5))
                        .text_color(rgb(c.subtle))
                        .child(snippet_el),
                );
                list = list.child(item);
            }
        }
        card = card
            .child(
                col()
                    .w_full()
                    .relative()
                    .child(list)
                    .child(typography::scrollbar(&self.results_scroll, light)),
            )
            .child(line(c))
            .child(
                row()
                    .w_full()
                    .flex_shrink_0()
                    .h(px(36.))
                    .px(px(14.))
                    .items_center()
                    .gap(px(10.))
                    .text_size(px(11.5))
                    .text_color(rgb(c.muted))
                    .child(label(tr("Поиск по всем чатам")))
                    .when(self.global_search.truncated, |s| {
                        s.child(label("·")).child(label(tr("Показаны первые совпадения")))
                    })
                    .child(space())
                    .child(label("Enter — открыть · Esc — закрыть")),
            );
        row()
            .id("modal-backdrop")
            .absolute()
            .inset_0()
            .size_full()
            .justify_center()
            .items_center()
            .opacity(self.motion.dialog_opacity)
            .bg(rgba(0x00000065))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|t, _, w, cx| t.dismiss(w, cx)),
            )
            .child(card)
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
            messages: vec!["Discussing NEEDLE-ALPHA behavior right now".into()],
        }];

        let (hits, truncated) = search_chats_blocking(&threads, &loaded, &dir, "needle-alpha", 20);
        assert!(!truncated);
        let ids: HashSet<&str> = hits.iter().map(|h| h.thread_id.as_str()).collect();
        assert!(ids.contains("t-live"));
        assert!(ids.contains("t-known"));
        assert!(ids.contains("t-disk"));
        assert!(hits.iter().all(|h| !h.highlight.is_empty()));
        assert!(hits.iter().any(|h| h.project == "ProjDisk"));

        let _ = fs::remove_dir_all(&dir);
    }
}
