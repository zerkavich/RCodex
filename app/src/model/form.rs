//! Standard MCP elicitation forms. Choices retain their wire values. The last
//! step always shows the data and requires a separate, explicit send action.
use super::*;
use serde_json::Map;

#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    pub title: String,
    pub description: String,
    pub required: bool,
    pub options: Vec<(String, Value)>,
    pub multiple: bool,
    schema: Value,
}
#[derive(Debug)]
pub enum FormAction {
    Toggle(usize),
    Next(String),
    Skip,
    Back,
}
#[derive(Debug, Default)]
pub struct Form {
    pub fields: Vec<Field>,
    pub selected: Vec<usize>,
    pub error: Option<String>,
    pub values: Map<String, Value>,
}
impl Field {
    fn parse(name: &str, schema: &Value, required: bool) -> Option<Self> {
        let title = s(schema, "title");
        let kind = s(schema, "type");
        if !matches!(kind, "boolean" | "string" | "number" | "integer" | "array") {
            return None;
        }
        if schema["writeOnly"] == true
            || matches!(s(schema, "format"), "password" | "secret" | "token")
        {
            return None;
        }
        let multiple = kind == "array";
        let def = if multiple { &schema["items"] } else { schema };
        let mut options = Vec::new();
        if kind == "boolean" {
            options = vec![("Yes".into(), json!(true)), ("No".into(), json!(false))]
        } else if def["enum"].is_array() {
            for (i, v) in list(def, "enum").iter().enumerate() {
                let label = def["enumNames"][i].as_str().or_else(|| v.as_str())?;
                options.push((label.into(), v.clone()))
            }
        } else {
            for item in list(def, if multiple { "anyOf" } else { "oneOf" }) {
                let value = item.get("const")?;
                let label = item["title"].as_str().or_else(|| value.as_str())?;
                options.push((label.into(), value.clone()))
            }
        }
        if (multiple || def.get("enum").is_some() || def.get("oneOf").is_some())
            && options.is_empty()
        {
            return None;
        }
        if options.len() > 1000 {
            return None;
        }
        Some(Self {
            name: name.into(),
            title: if title.is_empty() {
                name.into()
            } else {
                title.into()
            },
            description: s(schema, "description").into(),
            required,
            options,
            multiple,
            schema: schema.clone(),
        })
    }
    fn read(&self, selected: &[usize], text: &str) -> Result<Value, String> {
        let v = &self.schema;
        if !self.options.is_empty() {
            let picked: Vec<Value> = selected
                .iter()
                .filter_map(|&i| self.options.get(i).map(|v| v.1.clone()))
                .collect();
            if self.multiple {
                let count = picked.len() as u64;
                if let Some(min) = v["minItems"].as_u64()
                    && count < min
                {
                    return Err(format!("Choose at least {min}."));
                }
                if let Some(max) = v["maxItems"].as_u64()
                    && count > max
                {
                    return Err(format!("Choose no more than {max}."));
                }
                return Ok(Value::Array(picked));
            }
            return picked
                .into_iter()
                .next()
                .ok_or_else(|| "Choose an option first.".into());
        }
        let text = text.trim();
        if text.is_empty() {
            return Err(if self.required {
                "Enter a value to continue."
            } else {
                "Enter a value or skip this field."
            }
            .into());
        }
        if matches!(s(v, "type"), "number" | "integer") {
            let n = if s(v, "type") == "integer" {
                json!(text.parse::<i64>().map_err(|_| "Enter a whole number.")?)
            } else {
                let value = text.parse::<f64>().map_err(|_| "Enter a number.")?;
                if !value.is_finite() {
                    return Err("Enter a finite number.".into());
                }
                json!(value)
            };
            let x = n.as_f64().unwrap_or_default();
            if let Some(min) = v["minimum"].as_f64()
                && x < min
            {
                return Err(format!("Use a value of {min} or higher."));
            }
            if let Some(max) = v["maximum"].as_f64()
                && x > max
            {
                return Err(format!("Use a value of {max} or lower."));
            }
            return Ok(n);
        }
        let n = text.chars().count() as u64;
        if let Some(min) = v["minLength"].as_u64()
            && n < min
        {
            return Err(format!("Use at least {min} characters."));
        }
        if let Some(max) = v["maxLength"].as_u64()
            && n > max
        {
            return Err(format!("Use at most {max} characters."));
        }
        match s(v, "format") {
            "email"
                if text.contains(char::is_whitespace)
                    || text.split_once('@').is_none_or(|(first, end)| {
                        first.is_empty() || end.is_empty() || end.contains('@')
                    }) =>
            {
                Err("Enter an email address.".into())
            }
            "date" if chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").is_err() => {
                Err("Enter a date in YYYY-MM-DD format.".into())
            }
            "date-time" if chrono::DateTime::parse_from_rfc3339(text).is_err() => {
                Err("Include a date, time and time zone.".into())
            }
            "uri" if url::Url::parse(text).is_err() => Err("Enter an absolute URL.".into()),
            _ => Ok(Value::String(text.into())),
        }
    }
}
impl Form {
    pub fn parse(params: &Value) -> Option<Self> {
        if !matches!(s(params, "mode"), "form" | "openai/form" | "openaiForm") {
            return None;
        }
        let schema = &params["requestedSchema"];
        if s(schema, "type") != "object" {
            return None;
        }
        let props = schema["properties"].as_object()?;
        let required = list(schema, "required");
        if props.len() > 80
            || required
                .iter()
                .any(|v| v.as_str().is_none_or(|name| !props.contains_key(name)))
        {
            return None;
        }
        let fields = props
            .iter()
            .map(|(k, v)| {
                Field::parse(
                    k,
                    v,
                    required.iter().any(|x| x.as_str() == Some(k.as_str())),
                )
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            fields,
            ..Default::default()
        })
    }
    pub fn initial_text(&self, index: usize) -> String {
        let Some(field) = self.fields.get(index) else {
            return String::new();
        };
        self.values
            .get(&field.name)
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| v.to_string())
            })
            .unwrap_or_default()
    }
    pub fn step(&mut self, index: &mut usize, action: FormAction) {
        self.error = None;
        if matches!(action, FormAction::Back) {
            *index = index.saturating_sub(1);
            self.selected.clear();
            if let Some(field) = self.fields.get(*index)
                && let Some(value) = self.values.get(&field.name)
            {
                self.selected = field
                    .options
                    .iter()
                    .enumerate()
                    .filter(|(_, (_, v))| {
                        v == value || value.as_array().is_some_and(|a| a.contains(v))
                    })
                    .map(|(i, _)| i)
                    .collect()
            }
            return;
        }
        let Some(field) = self.fields.get(*index) else {
            return;
        };
        match action {
            FormAction::Back => return,
            FormAction::Toggle(i) => {
                if i >= field.options.len() {
                    return;
                }
                if !field.multiple {
                    self.selected.clear()
                }
                if self.selected.contains(&i) {
                    self.selected.retain(|n| *n != i)
                } else {
                    self.selected.push(i)
                }
                return;
            }
            FormAction::Next(text) => match field.read(&self.selected, &text) {
                Ok(value) => {
                    self.values.insert(field.name.clone(), value);
                }
                Err(e) => {
                    self.error = Some(e);
                    return;
                }
            },
            FormAction::Skip => {
                if field.required {
                    return;
                }
                self.values.remove(&field.name);
            }
        }
        self.selected.clear();
        *index += 1;
    }
}
impl Question {
    pub fn mcp_url(&self) -> Option<&str> {
        let link = s(&self.params, "url");
        (self.method == "mcpServer/elicitation/request"
            && s(&self.params, "mode") == "url"
            && crate::browser::allowed(link)
            && (link.starts_with("https://")
                || matches!(
                    crate::browser::host(link).as_str(),
                    "localhost" | "127.0.0.1" | "[::1]"
                )))
        .then_some(link)
    }
    pub fn can_accept(&self) -> bool {
        if self.method == "mcpServer/elicitation/request" {
            return self
                .form
                .as_ref()
                .is_some_and(|f| self.index == f.fields.len())
                || self.mcp_url().is_some();
        }
        if self.method == "item/commandExecution/requestApproval" {
            let p = &self.params;
            if !matches!(s(p, "kind"), "" | "command" | "humanCommand" | "writeStdin") {
                return false;
            }
            if s(p, "kind") == "humanCommand" && s(p, "command").trim().is_empty() {
                return false;
            }
            if !p["networkApprovalContext"].is_null()
                && s(&p["networkApprovalContext"], "host").is_empty()
            {
                return false;
            }
            return !p["availableDecisions"].is_array()
                || list(p, "availableDecisions").iter().any(|v| *v == "accept");
        }
        true
    }
}
