use super::projects::Project;
use super::*;
use std::collections::HashSet;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct ProjectEdit {
    pub before: Option<Project>,
    pub roots: Vec<String>,
    key: uuid::Uuid,
}
impl Default for ProjectEdit {
    fn default() -> Self {
        Self {
            before: None,
            roots: vec![],
            key: uuid::Uuid::new_v4(),
        }
    }
}
impl ProjectEdit {
    pub fn existing(p: &Project) -> Self {
        Self {
            before: Some(p.clone()),
            roots: p.roots.clone(),
            ..Default::default()
        }
    }
    pub fn add(&mut self, path: String) -> Result<(), String> {
        if !Path::new(&path).is_absolute() {
            return Err("Choose a folder using its full path.".into());
        }
        let key = windows_key(&path);
        if self.roots.iter().any(|p| windows_key(p) == key) {
            return Err("That folder is already in this project.".into());
        }
        self.roots.push(path);
        Ok(())
    }
    pub fn promote(&mut self, at: usize) {
        if at < self.roots.len() {
            self.roots[..=at].rotate_right(1)
        }
    }
    pub fn remove(&mut self, at: usize) {
        if at < self.roots.len() {
            self.roots.remove(at);
        }
    }
}
#[derive(Clone, Debug)]
pub(super) struct Change {
    pub ticket: u64,
    pub draft: ProjectEdit,
    pub name: String,
    pub delete: bool,
}
#[derive(Clone, Debug)]
pub enum ProjectResult {
    Created(String),
    Updated,
    Removed,
}
#[derive(Default)]
pub(super) struct Operation {
    serial: u64,
    pending: Option<u64>,
    result: Option<(u64, Result<ProjectResult, String>)>,
}
impl Projects {
    pub fn writing(&self) -> bool {
        self.operation.pending.is_some()
    }
    pub fn take_result(&mut self) -> Option<(u64, Result<ProjectResult, String>)> {
        self.operation.result.take()
    }
    pub(super) fn interrupted(&mut self) {
        if let Some(id) = self.operation.pending.take() {
            self.operation.result = Some((
                id,
                Err("Connection lost. Refresh the project list before retrying.".into()),
            ))
        }
    }
    pub(super) fn fail(&mut self, ticket: u64, err: String) {
        if self.operation.pending == Some(ticket) {
            self.operation.pending = None;
            self.operation.result = Some((ticket, Err(err)))
        }
    }
    pub fn validate(&self, draft: &ProjectEdit, name: &str, delete: bool) -> Result<(), String> {
        if !self.available {
            return Err("Refresh the project list first.".into());
        }
        if self.writing() {
            return Err("Another project change is still in progress.".into());
        }
        if let Some(p) = &draft.before {
            if !self.items.contains(p) {
                return Err("This project changed. Reopen it to see the latest folders.".into());
            }
            if delete {
                return Ok(());
            }
        } else if delete {
            return Err("Choose an existing project first.".into());
        }
        if name.trim().is_empty() || name.chars().any(char::is_control) {
            return Err("Enter a project name.".into());
        }
        if draft.roots.is_empty() {
            return Err("Add at least one folder.".into());
        }
        let mut seen = HashSet::new();
        for path in &draft.roots {
            if !Path::new(path).is_absolute() {
                return Err("Select a folder using its full path.".into());
            }
            let key = windows_key(path);
            if !seen.insert(key.clone()) {
                return Err("Choose each folder only once.".into());
            }
            if draft
                .before
                .as_ref()
                .is_some_and(|p| p.roots.iter().any(|r| windows_key(r) == key))
            {
                continue;
            }
            if let Some(registered) = self.by_path(path) {
                return Err(format!(
                    "{} already belongs to {}.",
                    file_name(path),
                    registered.name
                ));
            }
        }
        Ok(())
    }
}

impl Session {
    pub fn edit_project(
        &mut self,
        draft: &ProjectEdit,
        name: &str,
        delete: bool,
    ) -> Result<u64, String> {
        if !self.ready {
            return Err("Reconnect to Codex to save this project.".into());
        }
        let name = name.trim();
        self.projects.validate(draft, name, delete)?;
        self.projects.operation.serial += 1;
        let ticket = self.projects.operation.serial;
        self.projects.operation.pending = Some(ticket);
        let change = Box::new(Change {
            ticket,
            draft: draft.clone(),
            name: name.into(),
            delete,
        });
        if let Some(p) = &draft.before {
            self.ask(
                Request::Project(ProjectRequest::Check(change)),
                "project/read",
                json!({"projectId":p.id}),
            )
        } else {
            self.write_project(change)
        }
        Ok(ticket)
    }
    pub(super) fn check_project(&mut self, change: Box<Change>, reply: &Value) {
        if self.projects.operation.pending != Some(change.ticket) {
            return;
        }
        let live = Project::parse(&reply["project"]);
        if live.is_none()
            || live != change.draft.before
            || !self.projects.items.contains(live.as_ref().unwrap())
        {
            self.projects.fail(
                change.ticket,
                "This project changed. Reopen it before saving again.".into(),
            );
            self.projects();
            return;
        }
        self.write_project(change)
    }
    fn write_project(&mut self, change: Box<Change>) {
        let roots = change
            .draft
            .roots
            .iter()
            .map(|path| json!({"path":path}))
            .collect::<Vec<_>>();
        let (method, params) = match &change.draft.before {
            Some(p) if change.delete => ("project/delete", json!({"projectId":p.id})),
            Some(p) => (
                "project/update",
                json!({"projectId":p.id,"name":change.name,"roots":roots}),
            ),
            None => (
                "project/create",
                json!({"idempotencyKey":change.draft.key.to_string(),"name":change.name,"roots":roots}),
            ),
        };
        self.ask(
            Request::Project(ProjectRequest::Write(change)),
            method,
            params,
        )
    }
    pub(super) fn wrote_project(&mut self, change: Change, reply: &Value) {
        if self.projects.operation.pending != Some(change.ticket) {
            return;
        }
        let result = if let Some(p) = change.draft.before.as_ref().filter(|_| change.delete) {
            self.projects.items.retain(|item| item.id != p.id);
            for thread in self
                .threads
                .iter_mut()
                .chain(&mut self.search)
                .chain(&mut self.archived)
                .chain(self.chats.values_mut().map(|chat| &mut chat.info))
            {
                if thread.project_id == p.id {
                    thread.project_id.clear()
                }
            }
            Ok(ProjectResult::Removed)
        } else if let Some(project) = Project::parse(&reply["project"]) {
            let result = if change.draft.before.is_some() {
                ProjectResult::Updated
            } else {
                ProjectResult::Created(project.roots[0].clone())
            };
            if let Some(row) = self.projects.items.iter_mut().find(|p| p.id == project.id) {
                *row = project
            } else {
                self.projects.items.push(project)
            }
            Ok(result)
        } else {
            Err("Codex did not return the saved project. Check the project list.".into())
        };
        self.projects.operation.pending = None;
        self.projects.operation.result = Some((change.ticket, result));
        self.projects()
    }
}
