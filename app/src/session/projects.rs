use super::project_edit::{Change, Operation};
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub roots: Vec<String>,
}
#[derive(Debug, Clone)]
pub struct Receipt {
    pub revision: String,
    pub unread: bool,
}
#[derive(Debug, Clone)]
pub(super) enum ProjectRequest {
    List {
        epoch: u64,
        acc: Vec<Project>,
        cursor: Option<String>,
    },
    Check(Box<Change>),
    Write(Box<Change>),
    Assign(String, String),
    Mark(String, String),
}
#[derive(Default)]
pub struct Projects {
    pub(super) operation: Operation,
    pub items: Vec<Project>,
    pub available: bool,
    pub receipts: HashMap<String, Receipt>,
    epoch: u64,
}
pub fn windows_key(path: &str) -> String {
    let path = path.trim().trim_start_matches(r"\\?\");
    let path = path
        .strip_prefix(r"UNC\")
        .map(|x| format!(r"\\{x}"))
        .unwrap_or_else(|| path.to_string());
    path.replace('/', r"\")
        .trim_end_matches('\\')
        .to_lowercase()
}
impl Project {
    pub(super) fn parse(value: &Value) -> Option<Self> {
        let id = s(value, "id");
        let name = s(value, "name").trim();
        let roots = list(value, "roots")
            .iter()
            .map(|v| s(v, "path"))
            .filter(|p| !p.is_empty())
            .map(|p| {
                p.strip_prefix(r"\\?\UNC\")
                    .map(|p| format!(r"\\{p}"))
                    .unwrap_or_else(|| p.trim_start_matches(r"\\?\").to_string())
            })
            .collect::<Vec<_>>();
        if id.is_empty() || roots.is_empty() {
            return None;
        }
        let name = if name.is_empty() {
            file_name(&roots[0])
        } else {
            name.into()
        };
        Some(Self {
            id: id.into(),
            name,
            roots,
        })
    }
}
impl Projects {
    pub fn by_path(&self, path: &str) -> Option<&Project> {
        let key = windows_key(path);
        self.items
            .iter()
            .find(|p| p.roots.iter().any(|p| windows_key(p) == key))
    }
    pub fn label(&self, path: &str) -> String {
        if let Some(p) = self.by_path(path) {
            return p.name.clone();
        }
        let label = file_name(path);
        if label.is_empty() {
            path.to_owned()
        } else {
            label
        }
    }
    pub fn root<'a>(&'a self, thread: &'a Thread) -> &'a str {
        if !thread.project_id.is_empty()
            && let Some(p) = self.items.iter().find(|p| p.id == thread.project_id)
        {
            return &p.roots[0];
        }
        if let Some(p) = self.by_path(&thread.cwd) {
            return &p.roots[0];
        }
        &thread.cwd
    }
    pub(super) fn receipt(&mut self, key: &str, state: &Value) {
        let revision = s(state, "revision");
        if !revision.is_empty() {
            self.receipts.insert(
                key.to_owned(),
                Receipt {
                    revision: revision.to_owned(),
                    unread: !state["firstUnread"].is_null(),
                },
            );
        }
    }
}
impl Session {
    fn request_project_page(&mut self, epoch: u64, acc: Vec<Project>, cursor: Option<String>) {
        let params = json!({"limit":100,"cursor":cursor,"sortKey":"position"});
        self.ask(
            Request::Project(ProjectRequest::List { epoch, acc, cursor }),
            "project/list",
            params,
        )
    }
    pub fn projects(&mut self) {
        self.projects.epoch += 1;
        self.request_project_page(self.projects.epoch, vec![], None)
    }
    pub fn set_project(&mut self, key: &str, id: &str) {
        if key.is_empty() || key.starts_with('@') {
            return;
        }
        if !id.is_empty() && !self.projects.items.iter().any(|v| v.id == id) {
            self.banner = Some("Refresh the project list and choose again.".into());
            return;
        }
        self.ask(
            Request::Project(ProjectRequest::Assign(key.into(), id.into())),
            "thread/metadata/update",
            json!({"threadId":key,"projectId":id}),
        )
    }
    pub fn mark_unread(&mut self, key: &str, revision: &str, unread: bool) {
        // Never silently re-apply a change to a revision the person hasn't seen.
        if self
            .projects
            .receipts
            .get(key)
            .is_none_or(|r| r.revision != revision)
        {
            self.banner =
                Some("The chat changed. Open its menu again to update its read status.".into());
            return;
        }
        self.ask(Request::Project(ProjectRequest::Mark(key.into(),revision.into())),"thread/readState/update",json!({
            "threadId":key,"expectedRevision":revision,"operation":{"type":if unread{"unread"}else{"read"}}
        }))
    }
    pub fn unread(&self, key: &str) -> bool {
        self.chats.get(key).is_some_and(|c| c.unread)
            || self.projects.receipts.get(key).is_some_and(|r| r.unread)
    }
    pub(super) fn update_project(&mut self, key: &str, id: &str) {
        for thread in self
            .threads
            .iter_mut()
            .chain(&mut self.search)
            .chain(&mut self.archived)
            .filter(|t| t.id == key)
        {
            thread.project_id = id.into()
        }
        if let Some(chat) = self.chats.get_mut(key) {
            chat.info.project_id = id.into()
        }
    }
    pub(super) fn update_status(&mut self, key: &str, status: &Value) {
        for thread in self
            .threads
            .iter_mut()
            .chain(&mut self.search)
            .chain(&mut self.archived)
            .filter(|t| t.id == key)
        {
            thread.set_status(status)
        }
        if let Some(chat) = self.chats.get_mut(key) {
            chat.info.set_status(status);
            if chat.info.active
                && chat
                    .messages
                    .last()
                    .is_some_and(|m| m.role == Role::Info && m.id.starts_with("interrupted-"))
            {
                chat.messages.pop();
                chat.timeline_revision += 1;
            }
        }
    }
    pub(super) fn project_result(&mut self, req: ProjectRequest, r: &Value) {
        match req {
            ProjectRequest::List {
                epoch,
                mut acc,
                cursor,
            } => {
                if epoch != self.projects.epoch {
                    return;
                }
                for pr in list(r, "data").iter().filter_map(Project::parse) {
                    if !acc.iter().any(|v| v.id == pr.id) {
                        acc.push(pr)
                    }
                }
                if let Some(next) = r["nextCursor"]
                    .as_str()
                    .filter(|s| !s.is_empty() && Some(*s) != cursor.as_deref())
                {
                    self.request_project_page(epoch, acc, Some(next.into()));
                    return;
                }
                self.projects.items = acc;
                self.projects.available = true;
            }
            ProjectRequest::Check(change) => self.check_project(change, r),
            ProjectRequest::Write(change) => self.wrote_project(*change, r),
            ProjectRequest::Assign(key, id) => self.update_project(&key, &id),
            ProjectRequest::Mark(key, revision) => {
                if self
                    .projects
                    .receipts
                    .get(&key)
                    .is_none_or(|state| state.revision == revision)
                {
                    self.projects.receipt(&key, &r["readState"]);
                    if let Some(chat) = self.chats.get_mut(&key) {
                        chat.unread = false
                    }
                }
            }
        }
    }
    pub(super) fn project_error(&mut self, req: ProjectRequest, err: String) {
        match req {
            ProjectRequest::List { epoch, .. } => {
                if epoch == self.projects.epoch {
                    self.projects.available = false
                }
            }
            ProjectRequest::Check(change) | ProjectRequest::Write(change) => {
                self.projects.fail(change.ticket, err)
            }
            ProjectRequest::Mark(..) => {
                self.banner = Some(err);
                self.index(false, false)
            }
            _ => self.banner = Some(err),
        }
    }
}
