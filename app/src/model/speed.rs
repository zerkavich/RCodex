//! Catalog-defined service tiers. An override is confined to this chat and
//! window. It goes only on ordinary turn/start, never on steering or a queue.
use super::*;

#[derive(Clone, Debug)]
pub struct Tier {
    pub id: String,
    pub title: String,
    pub note: String,
}

fn canonical(id: &str) -> &str {
    match id {
        "standard" | "default" | "auto" | "" => "default",
        "fast" => "priority",
        other => other,
    }
}
impl Tier {
    fn name(id: &str) -> &str {
        match id {
            "default" => "Standard",
            "priority" => "Fast",
            "ultrafast" => "Ultrafast",
            _ => id,
        }
    }
    pub fn advertised(model: &Value) -> Vec<Tier> {
        let mut result = vec![Tier {
            id: "default".into(),
            title: "Standard".into(),
            note: "Standard response speed".into(),
        }];
        let mut push = |id: &str, name: &str, description: &str| {
            let id = canonical(id);
            if id.len() > 60
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                || result.iter().any(|v| v.id == id)
            {
                return;
            }
            let title = if name.trim().is_empty() {
                Self::name(id)
            } else {
                name
            };
            let note = if description.trim().is_empty() {
                "May use more of your allowance"
            } else {
                description
            };
            result.push(Tier {
                id: id.to_string(),
                title: one_line(title, 40),
                note: one_line(note, 150),
            })
        };
        let catalog = list(model, "serviceTiers");
        for entry in catalog {
            push(s(entry, "id"), s(entry, "name"), s(entry, "description"))
        }
        if catalog.is_empty() {
            for id in list(model, "additionalSpeedTiers")
                .iter()
                .filter_map(Value::as_str)
            {
                push(id, "", "")
            }
        }
        result
    }
}
#[derive(Default, Debug)]
pub struct Choice {
    pub selected: Option<String>,
    pub inherited: Option<String>,
}
impl Choice {
    pub fn observe(&mut self, response: &Value) {
        if let Some(value) = response.get("serviceTier") {
            self.inherited = Some(canonical(value.as_str().unwrap_or("")).to_string())
        }
    }
    pub fn effective<'a>(&'a self, default: &'a str) -> &'a str {
        let id = self
            .selected
            .as_deref()
            .or(self.inherited.as_deref())
            .unwrap_or(default);
        canonical(id)
    }
    pub fn reconcile(&mut self, model: &Model) {
        if self
            .selected
            .as_ref()
            .is_some_and(|s| !model.tiers.iter().any(|t| &t.id == s))
        {
            self.selected = Some("default".into())
        }
    }
}
impl crate::session::Session {
    pub fn tier(&self) -> Option<&Tier> {
        let model = self.model()?;
        let fallback = if self.config_speed.is_empty() {
            &model.default_tier
        } else {
            &self.config_speed
        };
        let id = self.chat().speed.effective(fallback);
        model
            .tiers
            .iter()
            .find(|v| v.id == id)
            .or_else(|| model.tiers.first())
    }
    pub fn speed_label(&self) -> String {
        self.tier()
            .map_or_else(|| "Standard".into(), |t| t.title.clone())
    }
    pub fn set_speed(&mut self, choice: Option<&str>) -> bool {
        if let Some(id) = choice
            && self.model().is_none_or(|m| {
                m.id != self.chat().info.model || !m.tiers.iter().any(|v| v.id == id)
            })
        {
            self.banner = Some("That speed is unavailable for the selected model.".into());
            return false;
        }
        self.chat_mut().speed.selected = choice.map(str::to_owned);
        true
    }
    pub fn change_effort(&mut self, increase: bool) {
        let Some(model) = self.model() else { return };
        if let Some(i) = model
            .efforts
            .iter()
            .position(|effort| effort == &self.chat().info.effort)
        {
            let next = if increase {
                i.saturating_add(1)
            } else {
                i.saturating_sub(1)
            };
            if let Some(effort) = model.efforts.get(next) {
                self.choose_effort(effort.clone())
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tier_choices_follow_the_catalog_and_handle_old_servers() {
        let tiers = Tier::advertised(
            &json!({"serviceTiers":[{"id":"priority","name":"Fast","description":"More usage"},{"id":"fast"},{"id":""},{"id":"bad id"}],"additionalSpeedTiers":["ultrafast"]}),
        );
        assert_eq!(
            tiers.iter().map(|t| &*t.id).collect::<Vec<_>>(),
            ["default", "priority"]
        );
        assert_eq!(tiers[1].note, "More usage");
        let old = Tier::advertised(&json!({"additionalSpeedTiers":["fast","ultrafast"]}));
        assert_eq!(
            old.iter().map(|t| &*t.id).collect::<Vec<_>>(),
            ["default", "priority", "ultrafast"]
        );
        let mut choice = Choice::default();
        choice.observe(&json!({"serviceTier":"fast"}));
        assert_eq!(choice.effective("default"), "priority");
        choice.selected = Some("ultrafast".into());
        choice.reconcile(&Model {
            tiers,
            ..Default::default()
        });
        assert_eq!(choice.effective("default"), "default");
    }
}
