//! Non-blocking agent questions use a tagged user message on the normal turn
//! channel. These are separate from tool approvals and requestUserInput.
use super::*;
const OPEN: &str = "<send_user_message_question_reply>";
const CLOSE: &str = "</send_user_message_question_reply>";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub id: String,
    pub title: String,
    pub options: Vec<String>,
}
impl Prompt {
    pub fn read(item: &Value) -> Vec<Self> {
        let id = s(item, "id");
        if id.is_empty() {
            return Vec::new();
        }
        list(item, "questions")
            .iter()
            .enumerate()
            .filter_map(|(index, v)| {
                let question = s(v, "title");
                if question.trim().is_empty() {
                    return None;
                }
                let options = list(v, "options")
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|x| !x.trim().is_empty())
                    .map(str::to_owned)
                    .collect();
                let id = json!(["request_user_input_async", id, index]).to_string();
                Some(Self {
                    id,
                    title: question.to_string(),
                    options,
                })
            })
            .collect()
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub question_item_id: String,
    pub question: String,
    pub answer: String,
}
impl Reply {
    pub fn read(text: &str) -> Option<Vec<Self>> {
        let json = text.trim().strip_prefix(OPEN)?.strip_suffix(CLOSE)?.trim();
        let items = if json.starts_with('[') {
            serde_json::from_str::<Vec<Self>>(json).ok()?
        } else {
            vec![serde_json::from_str::<Self>(json).ok()?]
        };
        if items.is_empty()
            || items
                .iter()
                .any(|r| r.question_item_id.is_empty() || r.question.is_empty())
        {
            return None;
        }
        Some(items)
    }
    pub fn wire(items: &[Self]) -> String {
        format!(
            "{OPEN}\n{}\n{CLOSE}",
            serde_json::to_string(items).expect("Plain-text reply")
        )
    }
    pub fn display(items: &[Self]) -> String {
        items
            .iter()
            .map(|r| format!("{}\n{}", r.question, r.answer))
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}
#[derive(Default, Debug)]
pub struct Answers {
    pub drafts: HashMap<String, String>,
    pub skipped: HashSet<String>,
    pub selected: Option<String>,
    pub sending: Vec<Reply>,
    accepted: HashMap<String, String>,
}
impl Answers {
    pub fn finish(&mut self) {
        for reply in self.sending.drain(..) {
            let id = reply.question_item_id;
            if self
                .drafts
                .get(&id)
                .is_some_and(|v| v.trim() == reply.answer)
            {
                self.drafts.remove(&id);
            }
            self.skipped.remove(&id);
            self.accepted.insert(id, reply.answer);
        }
        self.selected = None
    }
}
impl Chat {
    /// A newer, ordinary user message starts a new context. A reply to a
    /// question does not hide other unanswered questions in the same set.
    pub fn prompts(&self) -> Vec<&Prompt> {
        let mut prompts = Vec::new();
        for m in self.messages.iter().rev() {
            if m.role == Role::User && m.replies.is_empty() {
                break;
            }
            prompts.extend(m.questions.iter().rev());
        }
        prompts.reverse();
        prompts
    }
    pub fn answer_of(&self, id: &str) -> Option<&str> {
        self.answers
            .accepted
            .get(id)
            .map(String::as_str)
            .or_else(|| {
                self.messages
                    .iter()
                    .rev()
                    .flat_map(|m| m.replies.iter())
                    .find(|r| r.question_item_id == id)
                    .map(|r| r.answer.as_str())
            })
    }
    pub fn active_prompt(&self) -> Option<&Prompt> {
        if self.info.archived || !self.answers.sending.is_empty() || !self.requests.is_empty() {
            return None;
        }
        let prompts = self.prompts();
        if let Some(id) = &self.answers.selected
            && let Some(p) = prompts.iter().find(|p| p.id == *id)
        {
            return Some(*p);
        }
        prompts
            .into_iter()
            .find(|p| !self.answers.skipped.contains(&p.id) && self.answer_of(&p.id).is_none())
    }
    pub fn reply_batch(&self) -> Vec<Reply> {
        self.prompts()
            .into_iter()
            .filter_map(|p| {
                let answer = self.answers.drafts.get(&p.id)?.trim();
                if self.answers.skipped.contains(&p.id)
                    || answer.is_empty()
                    || self.answer_of(&p.id) == Some(answer)
                {
                    return None;
                }
                Some(Reply {
                    question_item_id: p.id.clone(),
                    question: p.title.clone(),
                    answer: answer.into(),
                })
            })
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decode_question_key_and_plain_language_history() {
        let msg = Message::parse(
            &json!({"id":"tool/one","type":"agentMessage","text":"","questions":[{"title":" "},
            {"title":"Which folder?","options":["Project","Archive"]}]}),
        )
        .unwrap();
        let q = &msg.questions[0];
        assert_eq!(q.id, r#"["request_user_input_async","tool/one",1]"#);
        let r = Reply {
            question_item_id: q.id.clone(),
            question: q.title.clone(),
            answer: "D:\\Project 🦀".into(),
        };
        let wire = Reply::wire(std::slice::from_ref(&r));
        assert_eq!(
            Reply::read(&wire).unwrap().as_slice(),
            std::slice::from_ref(&r)
        );
        let raw = format!("{OPEN}{}{CLOSE}", serde_json::to_string(&r).unwrap());
        let m = Message::parse(
            &json!({"type":"userMessage","id":"u","content":[{"type":"text","text":raw}]}),
        )
        .unwrap();
        assert_eq!(m.text, "Which folder?\nD:\\Project 🦀");
        assert_eq!(m.replies, [r]);
        assert!(Reply::read(&format!("explain {wire}")).is_none());
        assert!(Reply::read(&format!("{OPEN}[]{CLOSE}")).is_none())
    }
}
