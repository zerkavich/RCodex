//! Local scheduled automations & inbox store (`D:\CodexRust\data\automations.json`).
//! Zero new dependencies; runs scheduled prompts on an interval when RCodex is open.
use crate::transport::DATA;
use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Automation {
    pub id: String,
    pub name: String,
    pub prompt: String,
    pub cwd: String,
    pub interval_minutes: u64,
    pub enabled: bool,
    pub last_run: Option<i64>,
    pub next_run: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct InboxItem {
    pub id: String,
    pub automation_id: String,
    pub title: String,
    pub body: String,
    pub created_at: i64,
    pub read: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub automations: Vec<Automation>,
    pub inbox: Vec<InboxItem>,
}

impl Store {
    fn path() -> PathBuf {
        PathBuf::from(DATA).join("automations.json")
    }

    pub fn load() -> Self {
        fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let p = Self::path();
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = serde_json::to_string_pretty(self)?;
        fs::write(p, body)?;
        Ok(())
    }

    pub fn upsert(&mut self, name: &str, prompt: &str, cwd: &str, interval_minutes: u64) -> Automation {
        let now = Utc::now().timestamp();
        let mins = interval_minutes.max(1);
        if let Some(existing) = self.automations.iter_mut().find(|a| a.name.eq_ignore_ascii_case(name)) {
            existing.prompt = prompt.to_owned();
            existing.cwd = cwd.to_owned();
            existing.interval_minutes = mins;
            existing.enabled = true;
            existing.next_run = now + (mins as i64) * 60;
            return existing.clone();
        }
        let item = Automation {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.to_owned(),
            prompt: prompt.to_owned(),
            cwd: cwd.to_owned(),
            interval_minutes: mins,
            enabled: true,
            last_run: None,
            next_run: now + (mins as i64) * 60,
        };
        self.automations.push(item.clone());
        item
    }

    pub fn toggle(&mut self, id: &str) -> bool {
        let now = Utc::now().timestamp();
        if let Some(a) = self.automations.iter_mut().find(|a| a.id == id) {
            a.enabled = !a.enabled;
            if a.enabled && a.next_run <= now {
                a.next_run = now + (a.interval_minutes.max(1) as i64) * 60;
            }
            return true;
        }
        false
    }

    pub fn remove(&mut self, id: &str) {
        self.automations.retain(|a| a.id != id);
    }

    pub fn take_due(&mut self, now: i64) -> Vec<Automation> {
        let mut due = Vec::new();
        for a in &mut self.automations {
            if a.enabled && a.next_run <= now {
                a.last_run = Some(now);
                a.next_run = now + (a.interval_minutes.max(1) as i64) * 60;
                due.push(a.clone());
                self.inbox.insert(
                    0,
                    InboxItem {
                        id: uuid::Uuid::new_v4().to_string(),
                        automation_id: a.id.clone(),
                        title: a.name.clone(),
                        body: a.prompt.chars().take(180).collect(),
                        created_at: now,
                        read: false,
                    },
                );
            }
        }
        self.inbox.truncate(100);
        due
    }

    pub fn unread_count(&self) -> usize {
        self.inbox.iter().filter(|i| !i.read).count()
    }

    pub fn mark_all_read(&mut self) {
        for i in &mut self.inbox {
            i.read = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedules_and_advances_due_automation() {
        let mut store = Store::default();
        let a = store.upsert("Daily summary", "Summarize changes", r"D:\proj", 30);
        assert_eq!(store.unread_count(), 0);
        let due_none = store.take_due(a.next_run - 1);
        assert!(due_none.is_empty());
        let due = store.take_due(a.next_run);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].name, "Daily summary");
        assert_eq!(store.unread_count(), 1);
        assert!(store.automations[0].next_run > a.next_run);
        store.mark_all_read();
        assert_eq!(store.unread_count(), 0);
    }
}
