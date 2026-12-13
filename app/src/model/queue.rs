use super::*;

#[derive(Debug, Clone, PartialEq)]
pub struct Queued {
    pub id: String,
    pub client_id: String,
    pub input: Value,
}
impl Queued {
    pub fn parse(row: &Value) -> Option<Self> {
        let id = s(row, "id");
        let client_id = s(row, "clientUserMessageId");
        if id.is_empty() || client_id.is_empty() || !row["input"].is_array() {
            return None;
        }
        Some(Self {
            id: id.into(),
            client_id: client_id.into(),
            input: row["input"].clone(),
        })
    }
    fn parts(&self) -> &[Value] {
        self.input.as_array().map(Vec::as_slice).unwrap_or_default()
    }
    pub fn editable(&self) -> bool {
        let mut text = self.parts().iter().filter(|v| s(v, "type") == "text");
        text.next()
            .is_none_or(|part| list(part, "text_elements").is_empty())
            && text.next().is_none()
    }
    pub fn text(&self) -> String {
        self.parts()
            .iter()
            .filter(|v| s(v, "type") == "text")
            .map(|v| s(v, "text"))
            .collect::<Vec<_>>()
            .join("\n\n")
    }
    pub fn preview(&self) -> String {
        let mut parts = vec![];
        for v in self.parts() {
            parts.push(match s(v, "type") {
                "text" => s(v, "text").to_owned(),
                "localImage" | "localAudio" => file_name(s(v, "path")),
                "image" => "Image".to_string(),
                "skill" | "mention" => format!("@{}", s(v, "name")),
                _ => "Attachment".into(),
            })
        }
        one_line(&parts.join("  ·  "), 180)
    }
    pub fn with_text(&self, text: &str) -> Option<Value> {
        if !self.editable() || text.trim().is_empty() {
            return None;
        }
        let mut input = self.input.clone();
        let parts = input.as_array_mut()?;
        if let Some(row) = parts.iter_mut().find(|v| s(v, "type") == "text") {
            row["text"] = json!(text)
        } else {
            parts.insert(0, json!({"type":"text","text":text,"text_elements":[]}))
        }
        Some(input)
    }
}
#[derive(Debug, Default)]
pub struct Queue {
    pub rows: Vec<Queued>,
    pub pending: bool,
    pub dispatching: bool,
    pub incoming: Option<Draft>,
    pub paused: bool,
    pub editing: Option<Queued>,
    pub epoch: u64,
    pub loaded: bool,
}
impl Queue {
    pub fn find(&self, id: &str) -> Option<&Queued> {
        self.rows.iter().find(|q| q.id == id)
    }
    pub fn reset(&mut self) -> Option<Draft> {
        self.epoch += 1;
        self.pending = false;
        self.dispatching = false;
        self.paused = true;
        self.incoming.take()
    }
}
