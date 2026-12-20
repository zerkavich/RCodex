//! Command activity labels are based on typed commandActions. Keep an
//! unclassified record as a shell command, including multi-action commands.
use super::*;

#[derive(Debug, Clone, Default)]
pub enum Category {
    #[default]
    Shell,
    File(String),
    Folder(String),
    Search,
}
impl Category {
    pub fn symbol(&self) -> &'static str {
        match self {
            Self::Shell => "square-terminal",
            Self::File(_) => "file-text",
            Self::Folder(_) => "folder",
            Self::Search => "search",
        }
    }
    pub fn target(&self) -> Option<&str> {
        match self {
            Self::File(path) | Self::Folder(path) if !path.is_empty() => Some(path),
            _ => None,
        }
    }
    pub fn is_shell(&self) -> bool {
        matches!(self, Self::Shell)
    }
}
fn target(action: &Value, cwd: &str) -> String {
    let part = s(action, "path");
    if part.is_empty() {
        return String::new();
    }
    let path = Path::new(part);
    if path.is_absolute() {
        part.into()
    } else if Path::new(cwd).is_absolute() {
        Path::new(cwd).join(path).to_string_lossy().into_owned()
    } else {
        part.into()
    }
}
pub fn summarize(items: &[&Message]) -> (&'static str, &'static str) {
    let any = items.iter().any(|m| m.running);
    let commands = items.iter().filter(|m| m.activity.is_shell()).count();
    let reads = items.len() - commands;
    if reads == 0 {
        return (
            "square-terminal",
            if any {
                "Running commands"
            } else {
                "Ran commands"
            },
        );
    }
    if commands == 0 {
        return ("files", if any { "Reading files" } else { "Read files" });
    }
    if any {
        return ("square-terminal", "Reading files and running commands");
    }
    (
        "square-terminal",
        if commands == 1 {
            "Read files and ran a command"
        } else {
            "Read files and ran commands"
        },
    )
}
fn unwrap_command(command: &str) -> String {
    let tail = ["-Command ", "-command ", "-lc "]
        .into_iter()
        .find_map(|flag| command.split_once(&format!(" {flag}")).map(|(_, t)| t))
        .unwrap_or(command)
        .trim();
    if tail.len() >= 2 {
        if let Some(inner) = tail.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
            return inner.replace("'\\''", "'");
        }
        if let Some(inner) = tail.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            return inner.to_owned();
        }
    }
    tail.to_owned()
}
impl Message {
    pub(super) fn shell_item(&mut self, data: &Value) {
        let command = s(data, "command");
        let brief = unwrap_command(command);
        self.command = Some(brief.clone());
        self.exit_code = data["exitCode"].as_i64();
        self.failed |= self.exit_code.is_some_and(|n| n != 0);
        self.append_output(s(data, "aggregatedOutput"));
        self.elapsed_ms = data["durationMs"].as_u64();
        let running = self.running;
        let short = one_line(&brief, 180);
        let prefix = if running {
            "Running"
        } else if s(data, "status") == "declined" {
            "Stopped"
        } else if self.failed {
            "Failed"
        } else {
            "Ran"
        };
        self.text = format!(
            "{prefix} {}",
            if short.is_empty() { "command" } else { &short }
        );
        if self.failed {
            return;
        }
        let [action] = list(data, "commandActions") else {
            return;
        };
        let path = target(action, s(data, "cwd"));
        let base = file_name(&path);
        match s(action, "type") {
            "read" => {
                let name = if s(action, "name").is_empty() {
                    &base
                } else {
                    s(action, "name")
                };
                if name.is_empty() {
                    return;
                }
                let label = if base.eq_ignore_ascii_case("SKILL.md") {
                    Path::new(&path)
                        .parent()
                        .and_then(Path::file_name)
                        .map(|f| format!("{} skill", f.to_string_lossy()))
                        .unwrap_or_else(|| name.to_owned())
                } else {
                    one_line(name, 100)
                };
                self.text = format!("{} {label}", if running { "Reading" } else { "Read" });
                self.activity = Category::File(path)
            }
            "listFiles" => {
                let folder = if base.is_empty() {
                    String::new()
                } else {
                    format!(" in {base} folder")
                };
                self.text = format!(
                    "{} files{folder}",
                    if running { "Listing" } else { "Listed" }
                );
                self.activity = Category::Folder(path)
            }
            "search" => {
                let query = one_line(s(action, "query"), 110);
                let subject = if !query.is_empty() {
                    format!("for {query}")
                } else if !base.is_empty() {
                    format!("files in {base} folder")
                } else {
                    "files".into()
                };
                self.text = format!(
                    "{} {subject}",
                    if running { "Searching" } else { "Searched" }
                );
                self.activity = Category::Search
            }
            _ => {}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_actions_do_not_hide_failed_or_compound_commands() {
        let mock = |actions: Value, exit: i32| {
            Message::parse(&json!({"type":"commandExecution","command":"pwsh -Command \"Get-Content data\"","status":"completed",
            "commandActions":actions,"cwd":r"D:\proj","exitCode":exit,"durationMs":200})).unwrap()
        };
        let lookup = json!([{"type":"read","path":r"skills\review\SKILL.md","name":"SKILL.md"}]);
        let read = mock(lookup.clone(), 0);
        assert_eq!(read.text, "Read review skill");
        assert_eq!(read.command.as_deref(), Some("Get-Content data"));
        assert_eq!(
            read.activity.target(),
            Some(r"D:\proj\skills\review\SKILL.md")
        );
        let exited = mock(lookup, 1);
        assert!(exited.failed && exited.text.starts_with("Failed "));
        let compound = mock(json!([{"type":"read"},{"type":"search"}]), 0);
        assert!(compound.activity.is_shell());
        assert_eq!(compound.elapsed_ms, Some(200));
        let search = mock(json!([{"type":"search","query":"layout"}]), 0);
        assert_eq!(search.text, "Searched for layout");
        let list = mock(json!([{"type":"listFiles","path":"src"}]), 0);
        assert_eq!(list.text, "Listed files in src folder");
        assert_eq!(summarize(&[&read, &search]).1, "Read files");
        assert_eq!(
            summarize(&[&read, &compound]).1,
            "Read files and ran a command"
        );
    }
    #[test]
    fn powershell_outer_quotes_are_unwrapped_once() {
        assert_eq!(
            unwrap_command("powershell.exe -NoProfile -Command 'Get-Content app/src/desktop/reasoning_picker.rs -TotalCount 365'"),
            "Get-Content app/src/desktop/reasoning_picker.rs -TotalCount 365"
        );
        assert_eq!(
            unwrap_command("pwsh -Command \"rg -n 'foo' src\""),
            "rg -n 'foo' src"
        );
        assert_eq!(
            unwrap_command("pwsh -Command 'echo '\\''hi'\\'''"),
            "echo 'hi'"
        );
    }
}
