//! Map the request kinds to display data and the choices offered by this server.
//! Only explicit actions are sent. Managed checkpoints never get session scope.
use super::*;
use crate::i18n::{message, tr};
pub struct Approval {
    pub title: String,
    pub icon: &'static str,
    pub kind: &'static str,
    pub reason: String,
    pub code: Option<String>,
    pub details: Vec<(String, String)>,
}
fn json_value(v: &Value) -> String {
    if let Some(t) = v.as_str() {
        t.to_owned()
    } else {
        serde_json::to_string_pretty(v).unwrap_or_default()
    }
}
fn path(v: &Value) -> String {
    if v.is_string() {
        return json_value(v);
    }
    match s(v, "type") {
        "path" if v["path"].is_string() => json_value(&v["path"]),
        "glob_pattern" if v["pattern"].is_string() => json_value(&v["pattern"]),
        _ => json_value(v),
    }
}
fn add_permissions(rows: &mut Vec<(String, String)>, value: &Value) {
    if value.is_null() {
        return;
    }
    let initial = rows.len();
    if let Some(net) = value["network"]["enabled"].as_bool() {
        rows.push((
            tr("Доступ к сети").into(),
            if net {
                tr("Запрошен")
            } else {
                tr("Отключён")
            }
            .into(),
        ))
    }
    let fs = &value["fileSystem"];
    for (key, label) in [("read", tr("Чтение")), ("write", tr("Запись"))] {
        for v in list(fs, key) {
            rows.push((label.into(), path(v)))
        }
    }
    for entry in list(fs, "entries") {
        let label = match s(entry, "access") {
            "read" => tr("Чтение"),
            "write" => tr("Запись"),
            "deny" => tr("Запрет"),
            v => v,
        };
        rows.push((label.to_owned(), path(&entry["path"])))
    }
    if !fs["globScanMaxDepth"].is_null() {
        rows.push((
            tr("Глубина поиска").into(),
            json_value(&fs["globScanMaxDepth"]),
        ))
    }
    let extra = |v: &Value, known: &[&str]| {
        v.as_object().is_some_and(|m| {
            m.iter()
                .any(|(k, v)| !v.is_null() && !known.contains(&k.as_str()))
        })
    };
    if rows.len() == initial
        || extra(value, &["fileSystem", "network"])
        || extra(&value["network"], &["enabled"])
        || extra(fs, &["entries", "globScanMaxDepth", "read", "write"])
    {
        rows.push((tr("Запрошенные разрешения").into(), json_value(value)))
    }
}
impl Question {
    pub fn approval(&self, chat: &Chat) -> Approval {
        let p = &self.params;
        let command = s(p, "command");
        let mut info = Approval {
            title: tr("Разрешить Codex выполнить эту команду?").into(),
            icon: "square-terminal",
            kind: tr("Терминал"),
            reason: s(p, "reason").trim().to_owned(),
            code: None,
            details: Vec::new(),
        };
        match self.method.as_str() {
            "item/fileChange/requestApproval" | "applyPatchApproval" => {
                info.icon = "file-pen-line";
                info.kind = tr("Изменение файлов");
                info.title = tr("Разрешить эти изменения файлов?").into();
                let root = s(p, "grantRoot");
                if !root.is_empty() {
                    info.details.push((
                        tr("Доступ на запись до конца сессии").into(),
                        root.to_owned(),
                    ))
                }
                let id = item_key(s(p, "turnId"), s(p, "itemId"));
                if let Some(m) = chat
                    .messages
                    .iter()
                    .rev()
                    .find(|m| !id.is_empty() && m.id == id)
                {
                    info.code = Some(if m.detail.is_empty() {
                        m.text.clone()
                    } else {
                        m.detail.clone()
                    })
                } else if !p["fileChanges"].is_null() {
                    info.code = Some(json_value(&p["fileChanges"]))
                } else if !id.is_empty() {
                    info.details.push((
                        tr("Изменение файла").into(),
                        tr("Сервер не прислал предварительный просмотр изменений.").into(),
                    ))
                }
            }
            "item/permissions/requestApproval" => {
                info.icon = "shield";
                info.kind = tr("Запрос разрешений");
                info.title = tr("Выдать эти разрешения на один ход?").into();
                add_permissions(&mut info.details, &p["permissions"])
            }
            _ => {
                let network = &p["networkApprovalContext"];
                if !network.is_null() {
                    info.icon = "globe";
                    info.kind = tr("Доступ к сети");
                    let host = s(network, "host");
                    let protocol = s(network, "protocol");
                    info.title = if host.is_empty() {
                        tr("Разрешить это сетевое подключение?").into()
                    } else {
                        message("Разрешить Codex подключиться к {}?", host)
                    };
                    info.details.push((
                        tr("Адрес").into(),
                        if protocol.is_empty() {
                            host.into()
                        } else {
                            format!("{protocol}://{host}")
                        },
                    ));
                    info.details.push((
                        tr("Область действия").into(),
                        tr("Ожидающие запросы к этому адресу могут использовать это разрешение.")
                            .into(),
                    ));
                } else {
                    match s(p, "kind") {
                        "humanCommand" => {
                            info.kind = tr("Требуется подтверждение");
                            info.title = tr("Выполнить эту команду?").into()
                        }
                        "writeStdin" => {
                            info.kind = tr("Ввод в терминал");
                            info.title = tr("Разрешить отправку этого ввода в терминал?").into()
                        }
                        _ => {}
                    }
                    if !command.is_empty() {
                        info.code = Some(command.to_owned())
                    } else if p["command"].is_array() {
                        info.code = Some(json_value(&p["command"]))
                    } else if !p["commandActions"].is_null() {
                        info.code = Some(json_value(&p["commandActions"]))
                    }
                }
                add_permissions(&mut info.details, &p["additionalPermissions"])
            }
        }
        for (k, label) in [
            ("cwd", tr("Рабочая папка")),
            ("environmentId", tr("Окружение")),
        ] {
            if !s(p, k).is_empty() {
                info.details.push((label.into(), s(p, k).to_owned()))
            }
        }
        info
    }
    pub fn session_scope(&self) -> Option<&'static str> {
        let p = &self.params;
        match self.method.as_str() {
            "item/permissions/requestApproval" if self.can_accept() => {
                Some(tr("Сохранить эти разрешения до конца сессии."))
            }
            "item/fileChange/requestApproval" if s(p, "grantRoot").is_empty() => {
                Some(tr("Разрешить изменения этих файлов до конца сессии."))
            }
            "item/commandExecution/requestApproval"
                if matches!(s(p, "kind"), "" | "command")
                    && (if p["networkApprovalContext"].is_null() {
                        !s(p, "command").trim().is_empty()
                    } else {
                        !s(&p["networkApprovalContext"], "host").trim().is_empty()
                    })
                    && list(p, "availableDecisions")
                        .iter()
                        .any(|v| v == "acceptForSession") =>
            {
                Some(if p["networkApprovalContext"].is_null() {
                    tr("Разрешить совпадающие команды до конца сессии.")
                } else {
                    tr("Разрешить подключения к этому адресу до конца сессии.")
                })
            }
            _ => None,
        }
    }
    pub fn session_decision(&self) -> Option<Value> {
        self.session_scope()?;
        Some(if self.method == "item/permissions/requestApproval" {
            json!({"permissions":self.params["permissions"],"scope":"session"})
        } else {
            json!({"decision":"acceptForSession"})
        })
    }
    pub fn one_time_label(&self) -> &'static str {
        if self.method == "item/permissions/requestApproval" {
            tr("Разрешить на этот ход")
        } else if !s(&self.params, "grantRoot").is_empty() {
            tr("Выдать запрошенный доступ")
        } else {
            tr("Разрешить один раз")
        }
    }
    pub fn negative_label(&self) -> &'static str {
        if self.method == "item/commandExecution/requestApproval"
            && self.decision(false)["decision"] == "cancel"
        {
            tr("Отменить ход")
        } else {
            tr("Отклонить")
        }
    }
    pub fn previous_answer(&self) -> String {
        if self.method != "item/tool/requestUserInput" || self.item()["isSecret"] == true {
            return String::new();
        }
        self.answers
            .get(s(self.item(), "id"))
            .and_then(|v| v["answers"][0].as_str())
            .unwrap_or_default()
            .to_owned()
    }
}
