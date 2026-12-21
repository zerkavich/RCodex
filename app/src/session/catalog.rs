use super::*;

#[derive(Debug, Clone)]
pub struct Section {
    pub id: String,
    pub name: String,
}
#[derive(Debug, Clone)]
pub struct Mention {
    pub name: String,
    pub description: String,
    pub path: String,
    pub brand_color: Option<u32>,
    pub icon_path: Option<String>,
}
#[derive(Debug, Clone)]
pub(super) enum CatalogRequest {
    List(bool),
    Save(Option<String>),
    Delete(String),
    Move(String, Option<String>),
    Apps,
}
#[derive(Default)]
pub struct Catalog {
    pub sections: Vec<Section>,
    pub more: Option<String>,
    pub available: bool,
    pub apps: Vec<Mention>,
    pub loading_apps: bool,
    pub loading_plugins: bool,
    pub loading_skills: bool,
}
impl Section {
    fn parse(v: &Value) -> Option<Self> {
        let name = s(v, "name").trim();
        let id = s(v, "id");
        if name.is_empty() || id.is_empty() {
            return None;
        }
        Some(Self {
            id: id.into(),
            name: name.into(),
        })
    }
}
impl Session {
    pub fn sections(&mut self, next: bool) {
        let cursor = if next {
            let Some(c) = self.catalog.more.clone() else {
                return;
            };
            Some(c)
        } else {
            None
        };
        self.ask(
            Request::Catalog(CatalogRequest::List(next)),
            "threadSection/list",
            json!({"limit":100,"cursor":cursor}),
        );
    }
    pub fn save_section(&mut self, id: Option<String>, name: &str, thread: Option<String>) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let (method, params) = if let Some(id) = id {
            ("threadSection/update", json!({"sectionId":id,"name":name}))
        } else {
            ("threadSection/create", json!({"name":name}))
        };
        self.ask(
            Request::Catalog(CatalogRequest::Save(thread)),
            method,
            params,
        )
    }
    pub fn delete_section(&mut self, id: String) {
        if self.catalog.sections.iter().any(|section| section.id == id) {
            self.ask(
                Request::Catalog(CatalogRequest::Delete(id.clone())),
                "threadSection/delete",
                json!({"sectionId":id}),
            )
        }
    }
    pub fn move_thread(&mut self, key: String, id: Option<String>) {
        if key.is_empty() || key.starts_with('@') {
            return;
        }
        self.ask(
            Request::Catalog(CatalogRequest::Move(key.clone(), id.clone())),
            "thread/section/move",
            json!({"threadId":key,"sectionId":id}),
        )
    }
    pub(super) fn update_section(&mut self, thread: &str, id: &str) {
        let name = self
            .catalog
            .sections
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let apply = |t: &mut Thread| {
            if t.id == thread {
                t.section_id = id.into();
                t.section = name.clone()
            }
        };
        self.threads
            .iter_mut()
            .chain(&mut self.search)
            .chain(&mut self.archived)
            .for_each(apply);
        if let Some(c) = self.chats.get_mut(thread) {
            apply(&mut c.info)
        }
    }
    fn sync_section_labels(&mut self) {
        let sync = |t: &mut Thread| {
            if let Some(item) = self.catalog.sections.iter().find(|c| c.id == t.section_id) {
                t.section.clone_from(&item.name)
            }
        };
        self.threads
            .iter_mut()
            .chain(&mut self.search)
            .chain(&mut self.archived)
            .for_each(sync);
        for c in self.chats.values_mut() {
            sync(&mut c.info)
        }
    }
    pub(super) fn catalog_error(&mut self, req: CatalogRequest, err: String) {
        match req {
            CatalogRequest::List(_) => self.catalog.available = false,
            CatalogRequest::Apps => self.catalog.loading_apps = false,
            _ => self.banner = Some(err),
        }
    }
    pub(super) fn catalog_result(&mut self, req: CatalogRequest, r: &Value) {
        match req {
            CatalogRequest::List(next) => {
                if !next {
                    self.catalog.sections.clear()
                }
                self.catalog.available = true;
                self.catalog.more = r["nextCursor"].as_str().map(String::from);
                for item in list(r, "data").iter().filter_map(Section::parse) {
                    if !self.catalog.sections.iter().any(|o| o.id == item.id) {
                        self.catalog.sections.push(item)
                    }
                }
                self.sync_section_labels()
            }
            CatalogRequest::Save(thread) => {
                let Some(section) = Section::parse(&r["section"]) else {
                    self.sections(false);
                    return;
                };
                let id = section.id.clone();
                if let Some(entry) = self.catalog.sections.iter_mut().find(|c| c.id == id) {
                    *entry = section
                } else {
                    self.catalog.sections.push(section)
                }
                self.sync_section_labels();
                if let Some(key) = thread {
                    self.move_thread(key, Some(id))
                }
            }
            CatalogRequest::Delete(id) => {
                self.catalog.sections.retain(|section| section.id != id);
                let remove = |t: &mut Thread| {
                    if t.section_id == id {
                        t.section.clear();
                        t.section_id.clear()
                    }
                };
                self.threads
                    .iter_mut()
                    .chain(&mut self.search)
                    .chain(&mut self.archived)
                    .for_each(remove);
                for c in self.chats.values_mut() {
                    remove(&mut c.info)
                }
                self.prefs.collapsed.remove(&format!("section/{id}"));
            }
            CatalogRequest::Move(thread, section) => {
                self.update_section(&thread, section.as_deref().unwrap_or_default())
            }
            CatalogRequest::Apps => {
                self.catalog.loading_apps = false;
                self.catalog.apps = list(r, "apps")
                    .iter()
                    .filter(|v| v["enabled"] == true && v["callable"] == true)
                    .filter_map(|v| {
                        let id = s(v, "id");
                        let name = s(v, "runtimeName");
                        if id.is_empty() || name.is_empty() {
                            return None;
                        }
                        Some(Mention {
                            name: name.to_owned(),
                            description: "Connected app".into(),
                            path: format!("app://{id}"),
                            brand_color: None,
                            icon_path: None,
                        })
                    })
                    .collect();
                self.catalog.apps.sort_by_key(|m| m.name.to_lowercase());
            }
        }
    }
    pub(super) fn parse_plugins(&mut self, r: &Value) {
        self.catalog.loading_plugins = false;
        self.extensions.installed(r);
        self.plugins.clear();
        for market in list(r, "marketplaces") {
            for v in list(market, "plugins")
                .iter()
                .filter(|v| v["installed"] == true && v["enabled"] != false)
            {
                let short = s(v, "name");
                let path = extensions::plugin_key(s(market, "name"), v);
                let title = s(&v["interface"], "displayName");
                let name = if title.is_empty() { short } else { title };
                if name.is_empty() || self.plugins.iter().any(|m| m.path == path) {
                    continue;
                }
                let brand_color = extensions::parse_hex_color(s(&v["interface"], "brandColor"))
                    .or_else(|| extensions::default_plugin_color(short));
                let icon_path = [
                    s(&v["interface"], "composerIcon"),
                    s(&v["interface"], "logo"),
                ]
                .into_iter()
                .find(|p| !p.is_empty() && Path::new(p).is_file())
                .map(str::to_owned);
                self.plugins.push(Mention {
                    name: name.into(),
                    path,
                    description: one_line(s(&v["interface"], "shortDescription"), 180),
                    brand_color,
                    icon_path,
                });
            }
        }
        if !self.client.is_fixture() {
            self.merge_local_plugins_and_mcp();
        }
        self.plugins.sort_by_key(|m| m.name.to_lowercase());
    }
}
