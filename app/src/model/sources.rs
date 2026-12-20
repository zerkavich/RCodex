//! Public links are kept as plain metadata. Merely displaying a result never
//! loads the destination, requests its favicon or invokes any protocol handler.
use super::*;
use crate::browser;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Opened,
    Result,
    Source,
    Read,
    Created,
    Updated,
    Attached,
    Referenced,
    Search,
    Tool,
}
impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Opened => "Opened",
            Self::Result => "Search result",
            Self::Source => "Link",
            Self::Read => "Read during the chat",
            Self::Created => "Created during the chat",
            Self::Updated => "Updated during the chat",
            Self::Attached => "Attached to the conversation",
            Self::Referenced => "Referenced in an answer",
            Self::Search => "Web search",
            Self::Tool => "Tool",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Self::Opened | Self::Result | Self::Source => "globe",
            Self::Read => "file-text",
            Self::Created => "file-plus",
            Self::Updated => "file-pen-line",
            Self::Attached => "paperclip",
            Self::Referenced => "file-text",
            Self::Search => "search",
            Self::Tool => "blocks",
        }
    }
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub title: String,
    pub note: String,
    pub target: String,
    pub kind: Kind,
}
impl Entry {
    pub fn key(&self) -> String {
        match self.kind {
            Kind::Search | Kind::Tool => format!("item/{}", self.target),
            Kind::Opened | Kind::Source | Kind::Result => format!("web/{}", self.target),
            _ => format!("file/{}", self.target),
        }
    }
    fn file(path: &str, kind: Kind) -> Self {
        Self {
            title: file_name(path),
            note: path.into(),
            target: path.into(),
            kind,
        }
    }
}
pub fn humanize_tool(raw: &str) -> String {
    let cleaned = one_line(&raw.replace(['_', '-'], " "), 80);
    let mut chars = cleaned.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}
pub fn humanize_integration(raw: &str) -> String {
    raw.split(['-', '_', ' '])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
#[derive(Clone, Debug, Default)]
pub struct Context {
    pub pages: Vec<Entry>,
    pub tool: Option<String>,
    pub server: Option<String>,
    pub tool_name: Option<String>,
    pub search: bool,
}
impl Context {
    fn page(&mut self, url: &str, title: &str, kind: Kind) {
        if self.pages.len() >= 64
            || url.len() > 8192
            || !browser::allowed(url)
            || self.pages.iter().any(|v| v.target == url)
        {
            return;
        }
        let title = if title.trim().is_empty() {
            browser::host(url)
        } else {
            one_line(title, 200)
        };
        if !title.is_empty() {
            self.pages.push(Entry {
                title,
                note: url.into(),
                target: url.into(),
                kind,
            })
        }
    }
    fn result(&mut self, item: &Value, depth: usize, budget: &mut usize) {
        if *budget == 0 || depth > 3 || self.pages.len() >= 64 {
            return;
        }
        *budget -= 1;
        if item.is_array() {
            for sub in item.as_array().unwrap().iter().take(160) {
                self.result(sub, depth + 1, budget)
            }
        } else if item.is_object() {
            let url = ["url", "href", "link"]
                .into_iter()
                .map(|k| s(item, k))
                .find(|u| !u.is_empty())
                .unwrap_or("");
            let name = ["title", "name"]
                .into_iter()
                .map(|k| s(item, k))
                .find(|v| !v.is_empty())
                .unwrap_or("");
            self.page(url, name, Kind::Result);
            for key in ["results", "sources", "links", "items", "source"] {
                if let Some(v) = item.get(key) {
                    self.result(v, depth + 1, budget)
                }
            }
        }
    }
}
impl Message {
    pub(super) fn web_search(&mut self, item: &Value) {
        let action = &item["action"];
        let url = s(action, "url");
        let mut terms: Vec<&str> = list(action, "queries")
            .iter()
            .filter_map(Value::as_str)
            .filter(|q| !q.is_empty())
            .take(32)
            .collect();
        for term in [s(action, "query"), s(item, "query")] {
            if !term.is_empty() && !terms.contains(&term) {
                terms.push(term)
            }
        }
        let mut resource = Context::default();
        let valid = browser::allowed(url);
        let host = browser::host(url);
        match s(action, "type") {
            "openPage" if valid => {
                self.text = format!("Opened {host}");
                self.detail = url.into();
                resource.page(url, "", Kind::Opened)
            }
            "findInPage" if valid => {
                self.text = format!("Searched {host}");
                self.detail = format!("{}\n{}", s(action, "pattern"), url);
                resource.page(url, "", Kind::Opened)
            }
            _ => {
                let first = one_line(terms.first().copied().unwrap_or(""), 180);
                self.text = if first.is_empty() {
                    "Searched the web".into()
                } else {
                    format!("Searched {first}")
                };
                self.detail = truncate(&terms.join("\n"), 5000);
                resource.search = true;
            }
        }
        resource.result(&item["results"], 0, &mut 200);
        if self.detail.is_empty() && resource.pages.is_empty() {
            self.detail = "Web search".into()
        }
        self.sources = Some(Box::new(resource))
    }
    pub(super) fn tool_result(&mut self, item: &Value) {
        let server = [
            s(&item["appContext"], "appName"),
            s(item, "server"),
            s(item, "namespace"),
        ]
        .into_iter()
        .find(|v| !v.is_empty())
        .unwrap_or("");
        let tool = if s(item, "tool").is_empty() {
            s(item, "name")
        } else {
            s(item, "tool")
        };
        let title = one_line(&format!("{server} {tool}"), 120);
        self.failed |= item["success"] == false
            || item["result"]["isError"] == true
            || !item["error"].is_null();
        self.elapsed_ms = item["durationMs"].as_u64();
        self.text = format!(
            "{} {}",
            if self.running {
                "Using"
            } else if self.failed {
                "Failed to use"
            } else {
                "Used"
            },
            title
        );
        let mut resource = Context {
            tool: Some(title),
            server: (!server.is_empty()).then(|| server.to_owned()),
            tool_name: (!tool.is_empty()).then(|| humanize_tool(tool)),
            ..Default::default()
        };
        if !item["arguments"].is_null() {
            self.append_output(&pretty(&item["arguments"], 4200))
        }
        if let Some(error) = item.get("error").filter(|e| !e.is_null()) {
            self.append_output(&format!("\n{}", pretty(error, 2600)))
        }
        let output = &item["output"];
        if let Some(text) = output.as_str() {
            self.append_output(&truncate(text, 65536))
        }
        let mut has_text = false;
        let items = list(&item["result"], "content")
            .iter()
            .chain(list(item, "contentItems"))
            .chain(list(item, "output"));
        for entry in items.take(100) {
            match s(entry, "type") {
                "text" | "inputText" | "input_text" => {
                    let text = s(entry, "text");
                    if !text.is_empty() {
                        self.append_output(&format!("\n{}", truncate(text, 32000)));
                        has_text = true
                    }
                }
                "inputImage" | "input_image" | "image" if self.images.len() < 5 => {
                    let raw = s(entry, "type") == "image";
                    let data = if raw {
                        s(entry, "data")
                    } else if entry["imageUrl"].is_string() {
                        s(entry, "imageUrl")
                    } else {
                        s(entry, "image_url")
                    };
                    if let Some(pic) = picture::Picture::inline(data, raw) {
                        self.images.push(pic)
                    } else {
                        self.append_output("\nImage unavailable.")
                    }
                }
                "resource_link" | "resourceLink" => {
                    resource.page(s(entry, "uri"), s(entry, "name"), Kind::Source)
                }
                "resource" => {
                    let entry = &entry["resource"];
                    resource.page(s(entry, "uri"), s(entry, "name"), Kind::Source);
                    if let Some(text) = entry["text"].as_str() {
                        self.append_output(&format!("\n{}", truncate(text, 10000)));
                        has_text = true
                    }
                }
                "inputAudio" | "input_audio" | "audio" => self.append_output("\nAudio result"),
                _ => {}
            }
        }
        if !has_text && !item["result"]["structuredContent"].is_null() {
            self.append_output(&format!(
                "\n{}",
                pretty(&item["result"]["structuredContent"], 12000)
            ))
        }
        self.detail = self.detail.trim_start_matches('\n').to_owned();
        self.sources = Some(Box::new(resource))
    }
}
fn pretty(value: &Value, limit: usize) -> String {
    if let Some(text) = value.as_str() {
        return truncate(text, limit);
    }
    // Bound allocation when a call carries data URLs or a large document.
    let mut bytes = vec![0; limit];
    let mut dest = &mut bytes[..];
    let overflow = serde_json::to_writer_pretty(&mut dest, value).is_err();
    let n = limit - dest.len();
    let mut text = String::from_utf8_lossy(&bytes[..n]).into_owned();
    if overflow {
        text.push('…')
    }
    text
}
impl Chat {
    pub fn sources(&self) -> Vec<Entry> {
        let mut rows = Vec::new();
        let mut seen = HashSet::new();
        let mut push = |e: Entry| {
            if rows.len() >= 500 || e.target.is_empty() {
                return;
            }
            let key = e.key();
            let identity = if key.starts_with("file/") {
                key.to_lowercase()
            } else {
                key
            };
            if seen.insert(identity) {
                rows.push(e)
            }
        };
        for msg in self.messages.iter().rev() {
            if let Some(resources) = &msg.sources {
                for page in &resources.pages {
                    push(page.clone())
                }
                if let Some(tool) = &resources.tool {
                    push(Entry {
                        title: tool.clone(),
                        note: msg.text.clone(),
                        kind: Kind::Tool,
                        target: msg.id.clone(),
                    })
                } else if resources.search {
                    push(Entry {
                        title: msg.text.clone(),
                        note: "View search details".into(),
                        kind: Kind::Search,
                        target: msg.id.clone(),
                    })
                }
            }
            if !msg.linked_files.is_empty() {
                for file in
                    crate::workspace::resources::cards(Path::new(&self.info.cwd), &msg.linked_files)
                {
                    push(Entry {
                        title: file.name,
                        note: file.path.to_string_lossy().into_owned(),
                        target: file.href,
                        kind: Kind::Referenced,
                    })
                }
            }
            if let Some(path) = msg.activity.target() {
                push(Entry::file(path, Kind::Read))
            }
            if let Some(edits) = &msg.edits {
                for edit in &edits.files {
                    if edit.kind != edits::Kind::Delete {
                        let path = if edit.destination.is_empty() {
                            &edit.path
                        } else {
                            &edit.destination
                        };
                        push(Entry::file(
                            path,
                            if edit.kind == edits::Kind::Add {
                                Kind::Created
                            } else {
                                Kind::Updated
                            },
                        ))
                    }
                }
            }
            for picture in &msg.images {
                if let Some(path) = picture.path() {
                    push(Entry::file(
                        path,
                        if msg.role == Role::User {
                            Kind::Attached
                        } else {
                            Kind::Read
                        },
                    ))
                }
            }
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn structured_search_handles_nested_results_and_deduplicates() {
        let mut c = Chat::default();
        let web = json!({"type":"webSearch","id":"search","query":"preview","action":{"type":"search","queries":["preview","Rust"]},
            "results":[{"type":"search","sources":[{"title":"Rust","url":"https://rust-lang.org/"},{"url":"https://rust-lang.org/"},
                {"url":"https://user:password@example.org/"},{"link":"file:///D:/outside.txt"},{"url":"javascript:bad"}]},
                {"name":"Docs","href":"https://docs.rs"}]});
        let item = Message::parse(&web).unwrap();
        assert_eq!(item.detail, "preview\nRust");
        assert_eq!(item.sources.as_ref().unwrap().pages.len(), 2);
        c.push(item);
        c.push(Message::parse(&json!({"type":"webSearch","id":"open","query":"","action":{"type":"openPage","url":"https://docs.rs"}})).unwrap());
        let entries = c.sources();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].kind, Kind::Opened);
        assert_eq!(entries[1].title, "Rust");
        assert!(entries.iter().all(|e| !e.key().contains("password")));
    }
    #[test]
    fn native_and_dynamic_tool_results_handle_media_safely() {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD.encode(picture::tiny_png());
        let item=Message::parse(&json!({"type":"mcpToolCall","server":"photos","tool":"inspect","status":"completed","appContext":{"appName":"Photos"},
            "arguments":{"path":"demo.png"},"durationMs":10,"result":{"content":[{"type":"image","data":bytes},
                {"type":"text","text":"Size 12x6"},{"type":"resource_link","name":"Sample","uri":"https://example.org"},
                {"type":"resource_link","name":"Unsuitable","uri":"file:///sample.png"}]}})).unwrap();
        assert_eq!(item.text, "Used Photos inspect");
        assert_eq!(item.images.len(), 1);
        assert!(item.detail.ends_with("Size 12x6"));
        assert_eq!(item.sources.unwrap().pages.len(), 1);
        let item=Message::parse(&json!({"type":"dynamicToolCall","tool":"info","namespace":"app","id":"dyn",
            "success":false,"contentItems":[{"type":"inputText","text":"No results"},{"type":"inputImage","imageUrl":"https://example.org/remote.jpg"}]})).unwrap();
        assert!(item.failed && item.images.is_empty());
        assert!(!item.detail.contains("https://"));
        assert!(item.detail.contains("No results"));
        let output=Message::parse(&json!({"type":"functionCallOutput","name":"read","output":[{"type":"input_text","text":"read file"}]})).unwrap();
        assert_eq!(output.detail, "read file");
        assert!(pretty(&json!({"data":"α".repeat(10000)}), 4096).len() <= 4102);
    }
    #[test]
    fn mcp_names_are_compact_and_readable() {
        assert_eq!(humanize_tool("ctx_resume"), "Ctx resume");
        assert_eq!(humanize_tool("list-files"), "List files");
        assert_eq!(humanize_integration("context-mode"), "Context Mode");
        assert_eq!(humanize_integration("my_mcp"), "My Mcp");
    }
}
