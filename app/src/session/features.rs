//! Extra app-server endpoints, kept separate so an older server can reject them
//! without losing the conversation list or a pending draft.
use super::*;
use std::path::Component;

#[derive(Clone, Default, Debug)]
pub struct FileMatches {
    pub root: String,
    pub query: String,
    pub files: Vec<(String, String)>,
    pub loading: bool,
    pub error: Option<String>,
    generation: u64,
}

#[derive(Debug, Clone)]
pub(super) enum FeatureRequest {
    Search(String, u64, bool),
    Files(u64),
    Goals {
        key: String,
        version: u64,
        write: bool,
    },
}

impl Session {
    pub fn match_files(&mut self, root: &str, query: &str) {
        let lookup = &mut self.matches;
        lookup.generation = lookup.generation.wrapping_add(1);
        let version = lookup.generation;
        lookup.root = root.into();
        lookup.query = query.into();
        lookup.files.clear();
        lookup.error = None;
        lookup.loading = self.ready && !root.is_empty() && !query.trim().is_empty();
        if lookup.loading {
            self.ask(
                Request::Feature(FeatureRequest::Files(version)),
                "fuzzyFileSearch",
                json!({"roots":[root],"query":query,"cancellationToken":"desktop-mention"}),
            );
        }
    }
    pub fn search_for(&mut self, term: String) {
        self.term = term.clone();
        self.search.clear();
        self.searching = false;
        self.search_more = None;
        self.search_version = self.search_version.wrapping_add(1);
        if term.trim().is_empty() || !self.ready {
            return;
        }
        self.searching = true;
        self.ask(
            Request::Feature(FeatureRequest::Search(
                term.clone(),
                self.search_version,
                false,
            )),
            "thread/search",
            json!({"currentAccountOnly":true,"limit":60,"searchTerm":term,"sortKey":"updated_at"}),
        )
    }
    pub fn load_more_search(&mut self) {
        if !self.ready || self.searching || self.term.trim().is_empty() {
            return;
        }
        let Some(cursor) = self.search_more.clone() else {
            return;
        };
        self.searching = true;
        self.ask(Request::Feature(FeatureRequest::Search(self.term.clone(),self.search_version,true)),"thread/search",
            json!({"currentAccountOnly":true,"limit":60,"searchTerm":self.term,"cursor":cursor,"sortKey":"updated_at"}))
    }
    pub fn get_goal(&mut self) {
        if !self.stored() || !self.ready || self.chat().goal_pending {
            return;
        }
        self.goal_request("thread/goal/get", json!({}), false)
    }
    pub fn set_goal(&mut self, objective: Option<&str>, status: &str) {
        if !matches!(status, "active" | "paused" | "complete") {
            return;
        }
        let mut p = json!({"status":status,"origin":"user"});
        if let Some(objective) = objective {
            if objective.trim().is_empty() {
                return;
            }
            p["objective"] = json!(objective.trim());
        } else if self.chat().goal.is_none() {
            return;
        }
        self.goal_request("thread/goal/set", p, true)
    }
    pub fn clear_goal(&mut self) {
        if self.chat().goal.is_some() {
            self.goal_request("thread/goal/clear", json!({}), true)
        }
    }
    fn goal_request(&mut self, method: &str, mut p: Value, write: bool) {
        if !self.stored() || self.chat().info.archived || !self.ready || self.chat().goal_pending {
            return;
        }
        let key = self.active.clone();
        p["threadId"] = json!(key);
        let c = self.chat_mut();
        c.goal_pending = true;
        c.goal_error = None;
        let version = c.goal_version;
        self.ask(
            Request::Feature(FeatureRequest::Goals {
                key,
                version,
                write,
            }),
            method,
            p,
        );
    }
    pub(super) fn feature_error(&mut self, req: FeatureRequest, err: String) {
        match req {
            FeatureRequest::Search(term, version, more)
                if self.term == term && self.search_version == version =>
            {
                if more {
                    self.searching = false;
                    self.banner = Some(err);
                    return;
                }
                // Newer app servers search message text. Keep the list-search fallback.
                self.ask(Request::Index{archived:false,next:false,term:Some((term.clone(),version)),revision:0},"thread/list",
                    json!({"currentAccountOnly":true,"limit":60,"searchTerm":term,"sortKey":"updated_at","modelProviders":[]}));
            }
            FeatureRequest::Files(generation) if generation == self.matches.generation => {
                self.matches.loading = false;
                self.matches.error = Some(err)
            }
            FeatureRequest::Goals { key, write, .. } => {
                if let Some(chat) = self.chats.get_mut(&key) {
                    chat.goal_pending = false;
                    chat.goal_error = Some(err.clone());
                    if write {
                        chat.notice = Some(err)
                    }
                }
            }
            _ => {}
        }
    }
    pub(super) fn feature_result(&mut self, req: FeatureRequest, r: &Value) {
        match req {
            FeatureRequest::Search(term, version, more)
                if self.term == term && self.search_version == version =>
            {
                self.searching = false;
                self.search_more = r["nextCursor"]
                    .as_str()
                    .filter(|v| !v.is_empty())
                    .map(Into::into);
                if !more {
                    self.search.clear()
                }
                let mut seen = self
                    .search
                    .iter()
                    .map(|t| t.id.clone())
                    .collect::<std::collections::HashSet<_>>();
                for entry in list(r, "data") {
                    let mut meta = Thread::parse(entry.get("thread").unwrap_or(entry));
                    meta.snippet = one_line(s(entry, "snippet"), 200);
                    if !meta.id.is_empty() && seen.insert(meta.id.clone()) {
                        self.search.push(meta)
                    }
                }
            }
            FeatureRequest::Files(generation) if generation == self.matches.generation => {
                self.matches.loading = false;
                let root = Path::new(&self.matches.root);
                self.matches.files = list(r, "files")
                    .iter()
                    .filter_map(|entry| {
                        if s(entry, "match_type") == "directory" {
                            return None;
                        }
                        let path = Path::new(s(entry, "path"));
                        let relative = if path.is_absolute() {
                            path.strip_prefix(root).ok()?
                        } else {
                            path
                        };
                        if relative.as_os_str().is_empty()
                            || relative
                                .components()
                                .any(|part| !matches!(part, Component::Normal(_)))
                        {
                            return None;
                        }
                        Some((
                            relative.to_string_lossy().into_owned(),
                            root.join(relative).to_string_lossy().into_owned(),
                        ))
                    })
                    .take(36)
                    .collect()
            }
            FeatureRequest::Goals {
                key,
                version,
                write,
            } => {
                if let Some(chat) = self.chats.get_mut(&key) {
                    chat.goal_pending = false;
                    // A previous mutation may notify after the next request has been sent.
                    // A write acknowledgement is authoritative. Only discard stale reads.
                    if write || chat.goal_version == version {
                        chat.update_goal(&r["goal"])
                    }
                }
            }
            _ => {}
        }
    }
}
