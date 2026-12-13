use super::*;

#[derive(Debug, Clone)]
pub(super) enum QueueAction {
    List {
        epoch: u64,
        acc: Vec<Queued>,
        cursor: Option<String>,
    },
    Add,
    Edit(Queued),
    Reorder,
    Delete(String),
    Resume(Queued),
    Start(Queued),
}

impl Session {
    pub fn load_queue(&mut self, key: &str) {
        if !self.ready || key.starts_with('@') {
            return;
        }
        let Some(chat) = self.chats.get_mut(key) else {
            return;
        };
        if chat.temporary.is_some() || chat.info.archived {
            return;
        }
        chat.queue.epoch += 1;
        let epoch = chat.queue.epoch;
        self.queue_page(key, epoch, vec![], None)
    }
    fn queue_page(&mut self, key: &str, epoch: u64, acc: Vec<Queued>, cursor: Option<String>) {
        let params = json!({"threadId":key,"limit":100,"cursor":cursor});
        self.ask(
            Request::Queue(key.into(), QueueAction::List { epoch, acc, cursor }),
            "thread/queue/list",
            params,
        )
    }
    pub fn enqueue(&mut self) {
        if !self.ready || !self.stored() || self.chat().draft.empty() {
            return;
        }
        let key = self.active.clone();
        if !self.client.writable(&key) {
            self.banner = Some("Queue follow-ups in the window running this turn.".into());
            return;
        }
        let chat = self.chat_mut();
        if chat.queue.pending || chat.loading || chat.info.archived || chat.sending.is_some() {
            return;
        }
        if chat.turn.is_none() || chat.cancel_requested || chat.pending_review.is_some() {
            return;
        }
        let draft = std::mem::take(&mut chat.draft);
        let params = json!({"threadId":key,"clientUserMessageId":uuid::Uuid::new_v4().to_string(),"input":draft.input()});
        chat.draft_version += 1;
        chat.notice = None;
        chat.queue.incoming = Some(draft);
        chat.queue.pending = true;
        self.ask(
            Request::Queue(key, QueueAction::Add),
            "thread/queue/add",
            params,
        )
    }
    fn queue_change(&mut self, row: &Queued, action: QueueAction, method: &str, mut params: Value) {
        if !self.ready || self.is_new() || self.chat().queue.pending {
            return;
        }
        let key = self.active.clone();
        let chat = self.chat_mut();
        if chat.queue.find(&row.id) != Some(row) {
            chat.notice =
                Some("This queued message changed. Check the queue and try again.".into());
            return;
        }
        chat.queue.pending = true;
        params["threadId"] = json!(key);
        self.ask(Request::Queue(key, action), method, params)
    }
    pub fn edit_queued(&mut self, row: &Queued, text: &str) {
        let Some(input) = row.with_text(text) else {
            return;
        };
        self.queue_change(
            row,
            QueueAction::Edit(row.clone()),
            "thread/queue/update",
            json!({"queuedSubmissionId":row.id,"input":input}),
        )
    }
    pub fn remove_queued(&mut self, row: &Queued) {
        self.queue_change(
            row,
            QueueAction::Delete(row.id.clone()),
            "thread/queue/delete",
            json!({"queuedSubmissionId":row.id}),
        )
    }
    pub fn reorder_queued(&mut self, row: &Queued, delta: isize) {
        let rows = &self.chat().queue.rows;
        let Some(from) = rows.iter().position(|v| v == row) else {
            return;
        };
        let to = from.saturating_add_signed(delta).min(rows.len() - 1);
        if from == to {
            return;
        }
        let mut ids = rows.iter().map(|v| v.id.clone()).collect::<Vec<_>>();
        let id = ids.remove(from);
        ids.insert(to, id);
        self.queue_change(
            row,
            QueueAction::Reorder,
            "thread/queue/reorder",
            json!({"queuedSubmissionIds":ids}),
        )
    }
    pub fn run_queued(&mut self, row: &Queued) {
        let key = self.active.clone();
        self.start_queued(&key, row)
    }
    fn start_queued(&mut self, key: &str, row: &Queued) {
        if !self.ready || !self.client.writable(key) {
            return;
        }
        let Some(chat) = self.chats.get_mut(key) else {
            return;
        };
        if chat.busy()
            || chat.info.archived
            || chat.loading
            || chat.queue.pending
            || !chat.requests.is_empty()
            || chat.queue.find(&row.id) != Some(row)
        {
            return;
        }
        if !Path::new(&chat.info.cwd).is_dir() {
            chat.notice = Some("The project folder is unavailable. Queue paused.".into());
            chat.queue.paused = true;
            return;
        }
        if !chat.resumed {
            let mut params = json!({"threadId":key,"cwd":chat.info.cwd,"approvalPolicy":chat.access.policy(),"sandbox":chat.access.mode(),"excludeTurns":true});
            if !chat.info.model.is_empty() {
                params["model"] = json!(chat.info.model)
            }
            chat.queue.pending = true;
            chat.queue.dispatching = true;
            self.ask(
                Request::Queue(key.into(), QueueAction::Resume(row.clone())),
                "thread/resume",
                params,
            );
            return;
        }
        chat.queue.pending = true;
        chat.queue.paused = false;
        chat.queue.dispatching = true;
        chat.notice = None;
        chat.auto_scroll = true;
        chat.cancel_requested = false;
        chat.started = Some(Instant::now());
        self.ask(
            Request::Queue(key.into(), QueueAction::Start(row.clone())),
            "thread/queue/start",
            json!({"threadId":key,"queuedSubmissionId":row.id}),
        )
    }
    pub(super) fn queue_result(&mut self, key: &str, action: QueueAction, r: &Value) {
        let Some(chat) = self.chats.get_mut(key) else {
            return;
        };
        if let QueueAction::List {
            epoch,
            mut acc,
            cursor,
        } = action
        {
            if epoch != chat.queue.epoch {
                return;
            }
            for item in list(r, "data").iter().filter_map(Queued::parse) {
                if !acc.iter().any(|row| row.id == item.id) {
                    acc.push(item)
                }
            }
            if let Some(next) = r["nextCursor"]
                .as_str()
                .filter(|s| !s.is_empty() && Some(*s) != cursor.as_deref())
            {
                self.queue_page(key, epoch, acc, Some(next.into()));
                return;
            }
            chat.queue.loaded = true;
            chat.queue.rows = acc;
            return;
        }
        chat.queue.pending = false;
        chat.queue.dispatching = false;
        match action {
            QueueAction::List { .. } => unreachable!(),
            QueueAction::Add => {
                chat.queue.incoming = None;
                if let Some(row) = Queued::parse(&r["queuedSubmission"]) {
                    if chat.queue.find(&row.id).is_none() {
                        chat.queue.rows.push(row)
                    }
                } else {
                    chat.notice=Some("Queue confirmation was incomplete. Check the saved messages before retrying.".into())
                }
            }
            QueueAction::Edit(old) => {
                if let Some(row) = Queued::parse(&r["queuedSubmission"])
                    && row.id == old.id
                    && let Some(saved) = chat.queue.rows.iter_mut().find(|v| v.id == old.id)
                {
                    *saved = row
                }
            }
            QueueAction::Reorder => {}
            QueueAction::Delete(id) => {
                if r["deleted"] == true {
                    chat.queue.rows.retain(|row| row.id != id);
                } else {
                    chat.notice = Some("This message is no longer queued.".into())
                }
            }
            QueueAction::Resume(row) => {
                chat.resumed = true;
                if chat.cancel_requested {
                    chat.cancel_requested = false;
                    chat.queue.paused = true;
                    return;
                }
                if chat.queue.find(&row.id) != Some(&row) {
                    chat.notice = Some("The queue changed before the chat was ready.".into());
                    return;
                }
                self.start_queued(key, &row);
                return;
            }
            QueueAction::Start(row) => {
                chat.queue.rows.retain(|v| v.id != row.id);
                let id = s(&r["turn"], "id");
                if !id.is_empty()
                    && chat.last_finished.as_deref() != Some(id)
                    && chat.turn.as_ref().is_none_or(|t| t == id)
                {
                    chat.turn = Some(id.to_owned());
                }
                if chat.cancel_requested && chat.turn.is_some() {
                    self.stop(key.to_owned())
                }
            }
        }
        self.load_queue(key)
    }
    pub(super) fn queue_error(&mut self, key: &str, action: QueueAction, err: String) {
        let Some(chat) = self.chats.get_mut(key) else {
            return;
        };
        if let QueueAction::List { epoch, .. } = action {
            if epoch == chat.queue.epoch {
                chat.queue.loaded = false;
                if !chat.queue.rows.is_empty() {
                    chat.queue.paused = true;
                    chat.notice = Some(err)
                }
            }
            return;
        }
        if matches!(action, QueueAction::Start(_)) && chat.turn.is_none() {
            chat.started = None
        }
        chat.queue.pending = false;
        chat.queue.dispatching = false;
        chat.queue.paused = true;
        if let Some(draft) = chat.queue.incoming.take() {
            chat.restore_draft(draft)
        }
        chat.notice = Some(err);
        self.load_queue(key)
    }
}
