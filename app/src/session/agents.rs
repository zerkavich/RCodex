//! Read-only inspection of descendants. Never resume a worker or direct a
//! message to it. Ordinary history and approvals remain with the parent.
use super::*;
use crate::model::agents::{Status, Worker};
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub(super) enum Read {
    List {
        parent: String,
        version: u64,
    },
    Preview {
        parent: String,
        id: String,
        version: u64,
    },
    Turns {
        parent: String,
        id: String,
        version: u64,
        older: bool,
    },
}
fn latest_answer_from_turns(response: &Value) -> Option<String> {
    let mut fallback = None;
    for turn in list(response, "data") {
        for item in list(turn, "items").iter().rev() {
            let kind = s(item, "type");
            if !matches!(kind, "agentMessage" | "plan") {
                continue;
            }
            let text = s(item, "text").trim();
            if text.is_empty() {
                continue;
            }
            if kind == "agentMessage" && s(item, "phase") != "commentary" {
                return Some(truncate(text, 2400));
            }
            if fallback.is_none() {
                fallback = Some(truncate(text, 2400));
            }
        }
    }
    fallback
}
#[derive(Default)]
pub struct Board {
    pub parent: String,
    pub agents: Vec<Worker>,
    pub selected: String,
    pub timeline: Chat,
    pub loading: bool,
    pub error: Option<String>,
    pub history_error: Option<String>,
    list_epoch: u64,
    turn_epoch: u64,
    cursors: HashSet<String>,
    history_cursors: HashSet<String>,
    previewed: HashSet<String>,
    live: HashSet<String>,
    child_turns: HashMap<String, String>,
    origin_turns: HashMap<String, String>,
}
impl Board {
    pub fn reset(&mut self) {
        *self = Self {
            list_epoch: self.list_epoch + 1,
            turn_epoch: self.turn_epoch + 1,
            ..Self::default()
        }
    }
    pub fn back(&mut self) {
        self.selected.clear();
        self.history_error = None;
        self.timeline = Chat::default();
        self.turn_epoch += 1;
        self.history_cursors.clear()
    }
    pub fn current(&self) -> Option<&Worker> {
        self.agents.iter().find(|v| v.id == self.selected)
    }
    pub fn status(&mut self, key: &str, status: &Value) {
        if let Some(w) = self.agents.iter_mut().find(|w| w.id == key) {
            let kind = s(status, "type");
            if matches!(kind, "" | "notLoaded")
                || kind == "idle"
                    && matches!(
                        w.status,
                        Status::Closed | Status::Failed | Status::Interrupted
                    )
            {
                return;
            }
            self.live.insert(key.into());
            w.status = Status::from_thread(status);
            if w.status.active() {
                self.child_turns.entry(key.into()).or_default();
            } else {
                self.child_turns.remove(key);
            }
        }
    }
    fn update(&mut self, new: &Worker, state: bool) {
        if let Some(item) = self.agents.iter_mut().find(|v| v.id == new.id) {
            item.extend(new, state)
        } else if self.agents.len() < 800 {
            self.agents.push(new.clone())
        }
    }
    pub fn on_parent_item(&mut self, parent: &str, item: &Message) {
        if parent != self.parent {
            return;
        }
        for w in &item.workers {
            if w.id == parent {
                continue;
            }
            self.update(w, !w.status_unconfirmed);
            if !w.status_unconfirmed {
                self.live.insert(w.id.clone());
                if w.status.active()
                    && let Some((turn, _)) = item.id.split_once('/')
                {
                    self.origin_turns.insert(w.id.clone(), turn.into());
                }
            }
        }
    }
    fn finish_parent_turn(&mut self, turn: &str) {
        for worker in &mut self.agents {
            if self
                .origin_turns
                .get(&worker.id)
                .is_some_and(|id| id == turn)
                && !self.child_turns.contains_key(&worker.id)
                && worker.status.active()
            {
                worker.status = Status::Done;
                self.live.remove(&worker.id);
            }
        }
    }
    pub(super) fn observe(&mut self, method: &str, p: &Value) {
        let key = s(p, "threadId");
        let turn_id = s(&p["turn"], "id");
        if key == self.parent && method == "turn/completed" && !turn_id.is_empty() {
            self.finish_parent_turn(turn_id);
        }
        if let Some(worker) = self.agents.iter_mut().find(|w| w.id == key) {
            match method {
                "turn/started" if !turn_id.is_empty() => {
                    worker.status = Status::Working;
                    self.child_turns.insert(key.into(), turn_id.into());
                    self.live.insert(key.into());
                }
                "turn/completed"
                    if !turn_id.is_empty()
                        && self
                            .child_turns
                            .get(key)
                            .is_none_or(|id| id.is_empty() || id == turn_id) =>
                {
                    worker.status = Status::from_state(s(&p["turn"], "status"));
                    self.child_turns.remove(key);
                    self.live.insert(key.into());
                }
                "thread/closed" => {
                    worker.status = Status::Closed;
                    self.child_turns.remove(key);
                    self.live.insert(key.into());
                }
                _ => {}
            }
        }
        if key.is_empty() || self.selected != key {
            return;
        }
        let turn = s(p, "turnId");
        let id = item_key(turn, s(p, "itemId"));
        match method {
            "item/started" | "item/completed" => {
                if let Some(mut row) = Message::parse(&p["item"]) {
                    row.id = item_key(turn, &row.id);
                    if method == "item/completed" {
                        row.running = false
                    }
                    self.timeline.push(row)
                }
            }
            "item/agentMessage/delta" => self.timeline.delta(&id, Role::Agent, s(p, "delta")),
            "item/plan/delta" => self.timeline.delta(&id, Role::Plan, s(p, "delta")),
            "item/commandExecution/outputDelta" => {
                self.timeline.delta(&id, Role::Tool, s(p, "delta"))
            }
            _ => {}
        }
    }
}
impl Session {
    pub fn load_agents(&mut self) {
        let parent = self.active.clone();
        self.workers.reset();
        self.workers.parent = parent.clone();
        let chat = &self.chats[&parent];
        for row in &chat.messages {
            self.workers.on_parent_item(&parent, row)
        }
        let finished = self
            .workers
            .origin_turns
            .values()
            .filter(|id| Some(id.as_str()) != chat.turn.as_deref())
            .cloned()
            .collect::<HashSet<_>>();
        for turn in finished {
            self.workers.finish_parent_turn(&turn);
        }
        self.workers.live.clear();
        if !self.ready || !self.stored() {
            return;
        }
        self.workers.loading = true;
        self.worker_page(None)
    }
    fn worker_page(&mut self, cursor: Option<String>) {
        let board = &self.workers;
        let read = Read::List {
            parent: board.parent.clone(),
            version: board.list_epoch,
        };
        self.ask(Request::Workers(read),"thread/list",json!({"currentAccountOnly":true,"ancestorThreadId":self.active,
            "sourceKinds":["subAgent","subAgentThreadSpawn","subAgentReview","subAgentOther"],"limit":100,
            "modelProviders":[],"cursor":cursor,"sortKey":"updated_at"}))
    }
    fn request_agent_previews(&mut self) {
        if !self.ready || self.active != self.workers.parent {
            return;
        }
        let parent = self.workers.parent.clone();
        let version = self.workers.list_epoch;
        let ids: Vec<String> = self
            .workers
            .agents
            .iter()
            .filter(|w| {
                !w.status.active()
                    && w.answer.trim().is_empty()
                    && !self.workers.previewed.contains(&w.id)
            })
            .take(12)
            .map(|w| w.id.clone())
            .collect();
        for id in ids {
            self.workers.previewed.insert(id.clone());
            let read = Read::Preview {
                parent: parent.clone(),
                id: id.clone(),
                version,
            };
            self.ask(
                Request::Workers(read),
                "thread/turns/list",
                json!({"threadId":id,"sortDirection":"desc","limit":1,"itemsView":"full","cursor":null}),
            );
        }
    }
    pub fn inspect_agent(&mut self, id: &str) {
        if self.active != self.workers.parent || !self.workers.agents.iter().any(|a| a.id == id) {
            return;
        }
        self.workers.back();
        self.workers.selected = id.into();
        self.agent_history(false)
    }
    pub fn agent_history(&mut self, older: bool) {
        if !self.ready
            || self.active != self.workers.parent
            || self.workers.current().is_none()
            || self.workers.timeline.loading
        {
            return;
        }
        let cwd = self.chat().info.cwd.clone();
        let board = &mut self.workers;
        if !older {
            board.turn_epoch += 1;
            board.timeline = Chat::default();
            board.timeline.info.id = board.selected.clone();
            board.timeline.info.cwd = cwd;
            board.history_cursors.clear()
        }
        let cursor = board.timeline.older.clone();
        if older && cursor.is_none() {
            return;
        }
        board.timeline.loading = true;
        board.history_error = None;
        let id = board.selected.clone();
        let read = Read::Turns {
            parent: board.parent.clone(),
            id: id.clone(),
            version: board.turn_epoch,
            older,
        };
        self.ask(Request::Workers(read),"thread/turns/list",json!({"threadId":id,"sortDirection":"desc","limit":8,"itemsView":"full","cursor":cursor}))
    }
    pub(super) fn worker_result(&mut self, read: Read, result: Option<&Value>) {
        let board = &mut self.workers;
        match read {
            Read::List { parent, version }
                if parent == self.active
                    && parent == board.parent
                    && version == board.list_epoch =>
            {
                let Some(r) = result else {
                    board.loading = false;
                    board.error = Some("Some subagent details are unavailable.".into());
                    return;
                };
                for raw in list(r, "data") {
                    if let Some(mut worker) = Worker::read(raw)
                        && worker.id != parent
                    {
                        let status = s(&raw["status"], "type");
                        let fresh =
                            !board.live.contains(&worker.id) && !matches!(status, "notLoaded" | "");
                        if let Some(prev) = board.agents.iter().find(|v| v.id == worker.id)
                            && status == "idle"
                            && matches!(
                                prev.status,
                                Status::Interrupted | Status::Closed | Status::Failed
                            )
                        {
                            worker.status = prev.status
                        }
                        board.update(&worker, fresh)
                    }
                }
                let cursor = s(r, "nextCursor");
                if cursor.is_empty() {
                    board.loading = false;
                    self.request_agent_previews();
                } else if board.cursors.len() >= 8 || !board.cursors.insert(cursor.into()) {
                    board.loading = false;
                    board.error = Some("Showing part of the subagent list.".into());
                    self.request_agent_previews();
                } else {
                    self.worker_page(Some(cursor.into()))
                }
            }
            Read::Preview {
                parent,
                id,
                version,
            } if parent == self.active
                && parent == board.parent
                && version == board.list_epoch =>
            {
                if let Some(response) = result
                    && let Some(text) = latest_answer_from_turns(response)
                    && let Some(worker) = board.agents.iter_mut().find(|w| w.id == id)
                    && worker.answer.trim().is_empty()
                {
                    worker.answer = text;
                }
            }
            Read::Turns {
                parent,
                id,
                version,
                older,
            } if parent == self.active
                && parent == board.parent
                && version == board.turn_epoch
                && id == board.selected =>
            {
                board.timeline.loading = false;
                let Some(response) = result else {
                    board.history_error =
                        Some("The subagent’s conversation is unavailable.".into());
                    return;
                };
                let latest_has_final_answer = list(response, "data").first().is_some_and(|turn| {
                    list(turn, "items").iter().any(|item| {
                        s(item, "type") == "agentMessage"
                            && s(item, "phase") == "final_answer"
                            && !s(item, "text").trim().is_empty()
                    })
                });
                if let Some(worker) = board.agents.iter().find(|w| w.id == id) {
                    board.timeline.info.active = worker.status.active();
                }
                if !older
                    && !board.live.contains(&id)
                    && let Some(turn) = list(response, "data").first()
                    && let Some(worker) = board.agents.iter_mut().find(|w| w.id == id)
                    && worker.status != Status::Closed
                    && let status @ ("inProgress" | "completed" | "failed" | "interrupted") =
                        s(turn, "status")
                {
                    let keep_status = status == "interrupted"
                        && (worker.status.active()
                            || worker.status == Status::Done
                            || !worker.answer.is_empty()
                            || latest_has_final_answer);
                    if !keep_status {
                        worker.status = Status::from_state(status);
                    }
                }
                if !older
                    && let Some(text) = latest_answer_from_turns(response)
                    && let Some(worker) = board.agents.iter_mut().find(|w| w.id == id)
                    && worker.answer.trim().is_empty()
                {
                    worker.answer = text;
                }
                board.timeline.merge_older(response);
                if board.agents.iter().any(|w| w.id == id && w.status == Status::Done)
                    && let Some(turn) = list(response, "data").first()
                    && s(turn, "status") == "interrupted"
                    && board
                        .timeline
                        .messages
                        .iter()
                        .any(|m| m.turn_id() == Some(s(turn, "id")) && m.is_answer())
                {
                    let tid = s(turn, "id");
                    let interrupted_id = format!("interrupted-{tid}");
                    board.timeline.messages.retain(|m| m.id != interrupted_id);
                    if !tid.is_empty() {
                        board.timeline.completed_turns.entry(tid.to_owned()).or_default();
                    }
                }
                if let Some(cursor) = &board.timeline.older
                    && (!board.history_cursors.insert(cursor.clone())
                        || board.timeline.messages.len() > 2400)
                {
                    board.timeline.older = None;
                    board.history_error = Some("Showing the latest available messages.".into())
                }
            }
            _ => {}
        }
    }
}
