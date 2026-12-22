//! Non-destructive branching. Source history and pending user text stay intact.
//! A regular branch stays a draft. Inline Send requires a verified fresh fork.
//! Neither operation inherits elevated access.
use super::*;

#[derive(Debug, Clone)]
pub(super) struct Branch {
    source: String,
    access: Access,
    prompt: Option<String>,
    edit: Option<Box<Edit>>,
}

impl Session {
    pub fn fork(&mut self) {
        self.branch(None)
    }
    pub fn branch(&mut self, message_id: Option<&str>) {
        if !self.stored() || self.chat().info.archived || !self.ready {
            return;
        }
        if self.chat().loading && message_id.is_some() {
            return;
        }
        if self
            .calls
            .values()
            .any(|r| matches!(r,Request::Fork(b) if b.source==self.active))
        {
            return;
        }
        let source = self.active.clone();
        let access = if self.prefs.default_read_only || self.chat().access == Access::ReadOnly {
            Access::ReadOnly
        } else {
            Access::Workspace
        };
        let mut params = json!({"threadId":source,"excludeTurns":true,"deferGoalContinuation":true,
            "sandbox":access.mode(),"approvalPolicy":access.policy()});
        let mut prompt = None;
        if let Some(id) = message_id {
            let Some(m) = self.chat().messages.iter().find(|item| item.id == id) else {
                return;
            };
            let Some((turn, _)) = id.split_once('/') else {
                return;
            };
            if turn.is_empty() || self.chat().turn.as_deref() == Some(turn) || m.running {
                return;
            }
            match m.role {
                Role::Agent | Role::Plan => params["lastTurnId"] = json!(turn),
                Role::User => {
                    params["beforeTurnId"] = json!(turn);
                    prompt = Some(m.text.clone())
                }
                _ => return,
            }
        }
        self.ask(
            Request::Fork(Branch {
                source,
                access,
                prompt,
                edit: None,
            }),
            "thread/fork",
            params,
        )
    }
    pub(super) fn forked(&mut self, request: Branch, response: &Value) {
        let mut meta = Thread::parse(&response["thread"]);
        let id = meta.id.clone();
        if id.is_empty() || id == request.source || self.chats.contains_key(&id) {
            self.banner = Some("Codex did not return a distinct branch.".into());
            return;
        }
        let check = request.edit.is_some()
            && self.active == request.source
            && s(&response["thread"], "forkedFromId") == request.source
            && !meta.active
            && !meta.cwd.is_empty()
            && response["thread"]["canAcceptDirectInput"] != false;
        if let Some(parent) = self.chats.get(&request.source) {
            if meta.cwd.is_empty() {
                meta.cwd = parent.info.cwd.clone()
            }
            if meta.model.is_empty() {
                meta.model = parent.info.model.clone()
            }
            if meta.effort.is_empty() {
                meta.effort = parent.info.effort.clone()
            }
        }
        self.threads.retain(|t| t.id != id);
        self.threads.insert(0, meta.clone());
        let mut chat = Chat::new(meta);
        chat.resumed = true;
        chat.access = request.access;
        if let Some(text) = request.prompt {
            chat.draft.text = text;
            chat.draft_version += 1
        }
        if let Some(edit) = request.edit {
            chat.info.model = edit.opts.model.clone();
            chat.info.effort = edit.opts.effort.clone();
            chat.planning = edit.opts.planning;
            chat.speed.selected = edit.opts.speed.clone();
            if check && chat.info.cwd == edit.opts.cwd {
                chat.history_generation = chat.history_generation.wrapping_add(1);
                chat.loading = true;
                self.chats.insert(id.clone(), chat);
                self.switch(id.clone(), true);
                self.ask(Request::EditedHistory(id.clone(),edit),"thread/turns/list",json!({"threadId":id,"itemsView":"full","limit":8,"sortDirection":"desc","cursor":null}));
                return;
            }
            chat.notice =
                Some("The edit is saved as a draft. Check the new chat before sending.".into())
        }
        self.chats.insert(id.clone(), chat);
        if self.active == request.source {
            self.switch(id, true)
        } else {
            self.banner = Some("Branch created. You can open it in Recents.".into())
        }
    }

    /// Called only from the explicit confirmation button. A preparation reply
    /// can arrive after a switch or a stop. It belongs to the new thread only.
    pub fn implement_plan(
        &mut self,
        id: &str,
        expected: &str,
        markdown: &str,
        fresh: bool,
    ) -> bool {
        let source = self.chat();
        if !self.stored()
            || !self.ready
            || !fresh && !self.client.writable(&self.active)
            || source.busy()
            || source.loading
            || source.info.archived
            || source.queue.pending
            || markdown.trim().is_empty()
            || source.info.model.is_empty()
            || !Path::new(&source.info.cwd).is_dir()
            || !source
                .messages
                .iter()
                .any(|m| m.id == id && m.role == Role::Plan && m.text == expected && !m.running)
        {
            return false;
        }
        if fresh {
            let (dir, model, effort, access) = (
                source.info.cwd.clone(),
                source.info.model.clone(),
                source.info.effort.clone(),
                if self.prefs.default_read_only || source.access == Access::ReadOnly {
                    Access::ReadOnly
                } else {
                    Access::Workspace
                },
            );
            self.new_chat(dir);
            let chat = self.chat_mut();
            chat.info.model = model;
            chat.info.effort = effort;
            chat.access = access;
        }
        let key = self.active.clone();
        let c = self.chat_mut();
        c.notice = None;
        c.auto_scroll = true;
        c.planning = Some(false);
        c.preparing_plan = fresh;
        let text = if fresh {
            markdown.trim().to_owned()
        } else {
            format!("Implement this plan:\n\n{}", markdown.trim())
        };
        c.sending = Some(Draft {
            text,
            ..Default::default()
        });
        c.submission = Some(Submission {
            speed: c.speed.selected.clone(),
            model: c.info.model.clone(),
            effort: c.info.effort.clone(),
            cwd: c.info.cwd.clone(),
            access: c.access.clone(),
            planning: Some(false),
        });
        self.prepare_turn(key, fresh);
        true
    }
    pub(super) fn prepared(&mut self, key: String, result: &Value) {
        let Some(c) = self.chats.get_mut(&key) else {
            return;
        };
        if !c.preparing_plan {
            return;
        }
        c.preparing_plan = false;
        if c.cancel_requested {
            c.fail("Canceled before sending.".into());
            return;
        }
        let prompt = s(result, "prompt");
        if prompt.trim().is_empty() {
            c.fail("No implementation prompt was returned.".into());
            return;
        }
        let Some(d) = c.sending.as_mut() else { return };
        d.text = prompt.to_owned();
        self.start_turn(key)
    }
}

/// The edit is tied to the exact saved prompt and source instance. We never
/// replace the source draft, roll back a thread, or resend a steered message.
#[derive(Debug, Clone)]
pub(super) struct Edit {
    source: String,
    slot: String,
    id: String,
    original: String,
    text: String,
    prior: Option<String>,
    opts: Submission,
}
impl Session {
    pub fn pending_branch(&self) -> bool {
        self.calls
            .values()
            .any(|r| matches!(r,Request::Fork(b) if b.source==self.active))
    }
    pub fn editable_message(&self, m: &Message) -> bool {
        let c = self.chat();
        if !m.plain_user
            || m.role != Role::User
            || m.running
            || m.text.trim().is_empty()
            || !self.stored()
            || c.info.archived
            || !c.loaded
            || c.busy()
            || c.loading
            || !c.requests.is_empty()
            || c.queue.pending
            || !self.ready
            || !self.client.writable(&self.active)
        {
            return false;
        }
        let Some((turn, item)) = m.id.split_once('/') else {
            return false;
        };
        !turn.is_empty()
            && !item.is_empty()
            && c.messages
                .iter()
                .find(|p| {
                    p.role == Role::User && p.id.split_once('/').is_some_and(|(t, _)| t == turn)
                })
                .is_some_and(|p| p.id == m.id && p.text == m.text)
    }
    pub fn send_edit(&mut self, slot: &str, id: &str, original: &str, text: &str) -> bool {
        if self.pending_branch() || text.trim().is_empty() || text.trim() == original.trim() {
            return false;
        }
        let c = self.chat();
        let Some(index) = c
            .messages
            .iter()
            .position(|m| m.id == id && m.text == original)
        else {
            return false;
        };
        if c.draft_id != slot
            || !self.editable_message(&c.messages[index])
            || !Path::new(&c.info.cwd).is_dir()
        {
            return false;
        }
        let Some((turn, _)) = id.split_once('/') else {
            return false;
        };
        let prior = c.messages[..index]
            .iter()
            .rev()
            .filter_map(|p| p.id.split_once('/').map(|(t, _)| t))
            .find(|t| !t.is_empty() && *t != turn)
            .map(str::to_owned);
        let source = self.active.clone();
        let access = if self.prefs.default_read_only || c.access == Access::ReadOnly {
            Access::ReadOnly
        } else {
            Access::Workspace
        };
        let opts = Submission {
            speed: c.speed.selected.clone(),
            model: c.info.model.clone(),
            effort: c.info.effort.clone(),
            cwd: c.info.cwd.clone(),
            access: access.clone(),
            planning: c.planning,
        };
        let params = json!({"threadId":source,"beforeTurnId":turn,"excludeTurns":true,"deferGoalContinuation":true,
            "sandbox":access.mode(),"approvalPolicy":access.policy()});
        let edit = Edit {
            source: source.clone(),
            slot: slot.to_owned(),
            id: id.to_owned(),
            original: original.to_owned(),
            text: text.to_owned(),
            prior,
            opts,
        };
        self.ask(
            Request::Fork(Branch {
                source,
                access,
                prompt: Some(text.to_owned()),
                edit: Some(Box::new(edit)),
            }),
            "thread/fork",
            params,
        );
        true
    }
    pub(super) fn finish_edit(&mut self, key: &str, edit: Edit, resp: &Value) {
        let Some(chat) = self.chats.get_mut(key) else {
            return;
        };
        chat.merge_older(resp);
        let latest = list(resp, "data").first();
        let upto = latest.map(|turn| s(turn, "id"));
        let source_ok = self.chats.get(&edit.source).is_some_and(|source| {
            source.draft_id == edit.slot
                && !source.busy()
                && !source.info.archived
                && source.info.cwd == edit.opts.cwd
                && source.messages.iter().any(|m| {
                    m.id == edit.id && m.text == edit.original && m.plain_user && !m.running
                })
        });
        let chat = &self.chats[key];
        if self.active == key
            && source_ok
            && self.ready
            && self.client.writable(key)
            && !chat.busy()
            && !chat.info.archived
            && chat.draft.text == edit.text
            && chat.draft.files.is_empty()
            && chat.draft.skills.is_empty()
            && chat.draft_version == 1
            && chat.info.cwd == edit.opts.cwd
            && chat.access == edit.opts.access
            && chat.info.model == edit.opts.model
            && chat.info.effort == edit.opts.effort
            && chat.planning == edit.opts.planning
            && chat.speed.selected == edit.opts.speed
            && resp["data"].is_array()
            && upto == edit.prior.as_deref()
            && latest.is_none_or(|v| v["status"] != "inProgress")
        {
            self.submit()
        } else if let Some(chat) = self.chats.get_mut(key) {
            chat.notice = Some("Chat or settings changed. Review the draft before sending.".into())
        }
    }
}
