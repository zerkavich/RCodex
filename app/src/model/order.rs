//! Stable, local ordering of rows. A drag never changes a server assignment.
use super::Thread;
use crate::session::windows_key;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Default, Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Order {
    pub manual: bool,
    pub folders: Vec<String>,
    pub chats: Vec<String>,
}

pub fn move_to(items: &mut Vec<String>, from: &str, to: &str) -> bool {
    let (Some(a), Some(b)) = (
        items.iter().position(|v| v == from),
        items.iter().position(|v| v == to),
    ) else {
        return false;
    };
    if a == b {
        return false;
    }
    let item = items.remove(a);
    items.insert(b, item);
    true
}

fn ranks(list: &[String]) -> HashMap<&str, usize> {
    list.iter()
        .enumerate()
        .map(|(i, item)| (item.as_str(), i))
        .collect()
}
fn replace_loaded(order: &mut Vec<String>, mut sorted: Vec<String>) {
    // Keep pages we haven't loaded yet, including a project hidden for now.
    let mut seen = HashSet::new();
    sorted.extend(std::mem::take(order));
    sorted.retain(|v| !v.is_empty() && seen.insert(v.clone()));
    *order = sorted;
}

impl Order {
    pub fn sort_folders(&self, items: &mut [String]) {
        if self.folders.is_empty() {
            return;
        }
        let by_id = ranks(&self.folders);
        items.sort_by_cached_key(|v| {
            by_id
                .get(windows_key(v).as_str())
                .copied()
                .unwrap_or(usize::MAX)
        })
    }
    pub fn move_folder(&mut self, items: &[String], from: &str, to: &str) -> bool {
        let mut keys = items.iter().map(|p| windows_key(p)).collect();
        if !move_to(&mut keys, &windows_key(from), &windows_key(to)) {
            return false;
        }
        replace_loaded(&mut self.folders, keys);
        true
    }
    pub fn sort_chats(&self, list: &mut [&Thread], newest: bool) {
        if !newest {
            list.reverse()
        }
        if self.manual && !self.chats.is_empty() {
            let by_id = ranks(&self.chats);
            list.sort_by_key(|v| by_id.get(v.id.as_str()).copied().unwrap_or(usize::MAX))
        }
    }
    pub fn move_chat(&mut self, threads: &[Thread], newest: bool, from: &str, to: &str) -> bool {
        let mut items = threads.iter().collect::<Vec<_>>();
        self.sort_chats(&mut items, newest);
        let mut keys = items.into_iter().map(|t| t.id.clone()).collect();
        if !move_to(&mut keys, from, to) {
            return false;
        }
        replace_loaded(&mut self.chats, keys);
        self.manual = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn order_preserves_unknown_rows_and_hidden_projects() {
        let mut order = Order {
            chats: vec!["earlier".into()],
            folders: vec![r"d:\hidden".into()],
            ..Default::default()
        };
        let mut projects = vec!["D:/One".into(), "D:/Two".into(), "D:/Three".into()];
        assert!(order.move_folder(&projects, r"d:\three\", r"d:\one"));
        order.sort_folders(&mut projects);
        assert_eq!(projects, ["D:/Three", "D:/One", "D:/Two"]);
        assert!(order.folders.contains(&r"d:\hidden".into()));
        let threads = ["a", "b", "c"].map(|s| Thread {
            id: s.into(),
            ..Default::default()
        });
        assert!(!order.move_chat(&threads, true, "missing", "b"));
        assert!(!order.manual);
        assert!(order.move_chat(&threads, true, "a", "c"));
        assert_eq!(order.chats, ["b", "c", "a", "earlier"]);
        assert!(order.move_chat(&threads, true, "c", "b"));
        assert_eq!(order.chats, ["c", "b", "a", "earlier"]);
        let mut list = threads.iter().collect::<Vec<_>>();
        order.manual = false;
        order.sort_chats(&mut list, false);
        assert_eq!(list[0].id, "c");
        assert_eq!(list[1].id, "b");
    }
}
