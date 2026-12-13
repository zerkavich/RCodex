//! Agent identifiers come only from typed app-server items, never chat prose.
use super::*;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    Working,
    Waiting,
    #[default]
    Done,
    Failed,
    Interrupted,
    Closed,
}
impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Working => "Working",
            Self::Waiting => "Waiting",
            Self::Done => "Done",
            Self::Failed => "Failed",
            Self::Interrupted => "Interrupted",
            Self::Closed => "Closed",
        }
    }
    pub fn active(self) -> bool {
        matches!(self, Self::Working | Self::Waiting)
    }
    pub fn from_state(state: &str) -> Self {
        match state {
            "started" | "interacted" | "running" | "inProgress" | "pendingInit" | "active" => {
                Self::Working
            }
            "errored" | "failed" | "systemError" | "notFound" => Self::Failed,
            "interrupted" => Self::Interrupted,
            "shutdown" => Self::Closed,
            _ => Self::Done,
        }
    }
    pub fn from_thread(value: &Value) -> Self {
        if !list(value, "activeFlags").is_empty() {
            Self::Waiting
        } else {
            Self::from_state(s(value, "type"))
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Worker {
    pub id: String,
    pub name: String,
    pub role: String,
    pub model: String,
    pub effort: String,
    pub task: String,
    pub answer: String,
    pub status: Status,
    pub updated: i64,
}
impl Worker {
    pub fn title(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.clone();
        }
        if !self.role.is_empty() {
            return self.role.clone();
        }
        format!(
            "Subagent · {}",
            self.id
                .chars()
                .rev()
                .take(6)
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>()
        )
    }
    pub fn read(v: &Value) -> Option<Self> {
        let id = s(v, "id");
        if id.is_empty() {
            return None;
        }
        let spawn = &v["source"]["subAgent"]["thread_spawn"];
        let name = [
            s(v, "agentNickname"),
            s(spawn, "agent_nickname"),
            s(spawn, "agent_path"),
            s(v, "name"),
        ]
        .into_iter()
        .find(|s| !s.trim().is_empty())
        .unwrap_or_default();
        let role = if s(v, "agentRole").is_empty() {
            s(spawn, "agent_role")
        } else {
            s(v, "agentRole")
        };
        Some(Self {
            id: id.to_owned(),
            name: one_line(name, 120),
            role: one_line(role, 120),
            model: s(v, "model").into(),
            effort: s(v, "reasoningEffort").into(),
            task: truncate(s(v, "preview"), 2400),
            status: Status::from_thread(&v["status"]),
            updated: v["updatedAt"].as_i64().unwrap_or_default(),
            ..Default::default()
        })
    }
    pub fn extend(&mut self, new: &Self, state: bool) {
        macro_rules! replace{($($key:ident),*)=>{$(if !new.$key.is_empty(){self.$key.clone_from(&new.$key)})*}}
        replace!(name, role, model, effort, answer);
        if self.task.is_empty() {
            self.task.clone_from(&new.task)
        }
        if state {
            self.status = new.status
        }
        self.updated = self.updated.max(new.updated)
    }
}
impl Message {
    pub(super) fn record_workers(&mut self, v: &Value) {
        let mut ids = vec![];
        let sub = s(v, "type") == "subAgentActivity";
        let tool = s(v, "tool");
        let kind = s(v, "kind");
        let status = if sub {
            Status::from_state(kind)
        } else if self.failed {
            Status::Failed
        } else if tool == "closeAgent" {
            Status::Closed
        } else if tool == "interruptAgent" {
            Status::Interrupted
        } else if tool == "wait" && !self.running {
            Status::Done
        } else {
            Status::Working
        };
        if sub {
            ids.push(s(v, "agentThreadId"))
        } else {
            ids.extend(
                list(v, "receiverThreadIds")
                    .iter()
                    .filter_map(Value::as_str),
            );
            if let Some(agents) = v["agentsStates"].as_object() {
                ids.extend(agents.keys().map(String::as_str))
            }
        }
        let mut seen = HashSet::new();
        let prompt = truncate(s(v, "prompt"), 8192);
        for id in ids
            .into_iter()
            .filter(|id| !id.is_empty() && seen.insert(*id))
            .take(100)
        {
            let state = &v["agentsStates"][id];
            let status = if s(state, "status").is_empty() {
                status
            } else {
                Status::from_state(s(state, "status"))
            };
            let name = if sub {
                s(v, "agentPath").to_owned()
            } else {
                String::new()
            };
            self.workers.push(Worker {
                id: id.into(),
                status,
                model: s(v, "model").into(),
                effort: s(v, "reasoningEffort").into(),
                name,
                task: prompt.clone(),
                answer: truncate(s(state, "message"), 16000),
                ..Default::default()
            })
        }
        let what = if sub {
            match kind {
                "started" => "Started",
                "interrupted" => "Interrupted",
                "completed" => "Finished",
                _ => "Updated",
            }
        } else {
            match tool {
                "spawnAgent" => {
                    if self.running {
                        "Starting"
                    } else {
                        "Started"
                    }
                }
                "wait" => {
                    if self.running {
                        "Waiting for"
                    } else {
                        "Waited for"
                    }
                }
                "closeAgent" => "Closed",
                "resumeAgent" => "Resumed",
                "interruptAgent" => "Interrupted",
                "listAgents" => "Listed",
                "sendInput" | "sendMessage" | "followupTask" => "Sent a message to",
                _ => "Updated",
            }
        };
        let n = self.workers.len();
        self.text = if n == 1 && !self.workers[0].name.is_empty() {
            format!("{what} {}", self.workers[0].title())
        } else if n == 0 {
            format!("{what} subagents")
        } else if n == 1 {
            format!("{what} a subagent")
        } else {
            format!("{what} {n} subagents")
        };
        self.detail = prompt;
        for worker in &self.workers {
            if !worker.answer.is_empty() && self.detail.len() < 64000 {
                if !self.detail.is_empty() {
                    self.detail.push_str("\n\n")
                }
                self.detail.push_str(&worker.answer)
            }
        }
    }
}
