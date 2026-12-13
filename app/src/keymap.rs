//! Application-level shortcuts. Only actions in the allowlist are remappable.
//! Input, terminal and browser-specific accelerators retain their own scope.
use gpui::Keystroke;
use std::collections::BTreeMap;
pub type Assignments = BTreeMap<String, String>;
pub struct Binding {
    pub group: &'static str,
    pub name: &'static str,
    pub key: &'static str,
    pub editable: bool,
}
const fn app(group: &'static str, name: &'static str, key: &'static str) -> Binding {
    Binding {
        group,
        name,
        key,
        editable: true,
    }
}
const fn fixed(group: &'static str, name: &'static str, key: &'static str) -> Binding {
    Binding {
        group,
        name,
        key,
        editable: false,
    }
}
pub const GROUPS: &[&str] = &["All", "General", "Coding", "Browsers", "Documents", "Voice"];
pub const ACTIONS: &[Binding] = &[
    app("General", "New chat", "ctrl-n"),
    app("General", "Open a project", "ctrl-o"),
    app("General", "New Temporary Chat", "ctrl-shift-n"),
    app("General", "Command menu", "ctrl-k"),
    app("General", "Search files", "ctrl-p"),
    app("General", "Search actions", "ctrl-shift-p"),
    fixed("General", "Switch search scope", "Tab"),
    fixed("General", "Find in chat, page, file or diff", "Ctrl+F"),
    fixed("General", "Previous or next result", "Shift+Enter / Enter"),
    app("General", "Toggle sidebar", "ctrl-b"),
    fixed("General", "Back or forward", "Alt+← / Alt+→"),
    fixed("General", "Previous or next chat", "Ctrl+Alt+[ / ]"),
    fixed("General", "Go to recent chat", "Ctrl+Alt+1–9"),
    fixed("General", "Go to chat", "Ctrl+1–9"),
    app("General", "Next chat needing attention", "ctrl-alt-a"),
    app("General", "Activity view", "ctrl-alt-u"),
    fixed("General", "Mark all as read", "Shift+Esc"),
    app("General", "Rename chat", "ctrl-alt-r"),
    app("General", "Archive chat", "ctrl-shift-a"),
    app("General", "Mark chat unread", "ctrl-shift-u"),
    app("General", "Toggle pin", "ctrl-alt-p"),
    app("General", "Copy chat link", "ctrl-alt-l"),
    fixed("General", "Refresh chats", "Ctrl+R"),
    fixed("General", "Zoom", "Ctrl+− / Ctrl++"),
    app("General", "Settings", "ctrl-,"),
    app("General", "Keyboard shortcuts", "ctrl-/"),
    app("Coding", "Open side chat", "ctrl-alt-s"),
    app("Coding", "Choose project", "ctrl-alt-shift-o"),
    app("Coding", "Attach files…", "ctrl-u"),
    app("Coding", "Select model", "ctrl-shift-m"),
    app("Coding", "Copy last code block", "ctrl-shift-;"),
    app("Coding", "Copy working directory", "ctrl-shift-c"),
    app("Coding", "Focus composer", "ctrl-i"),
    fixed("Coding", "New line", "Shift+Enter"),
    fixed("Coding", "Plan mode", "Shift+Tab"),
    fixed("Coding", "Chat commands", "/"),
    fixed("Coding", "Mention an app or project file", "@"),
    fixed("Coding", "Mention a skill", "$"),
    fixed("Coding", "Set a chat goal", "/goal"),
    fixed("Coding", "Send or steer", "Enter"),
    fixed("Coding", "Queue while working", "Ctrl+Enter"),
    fixed("Coding", "Interrupt turn", "Esc"),
    app("Coding", "Review changes", "ctrl-shift-g"),
    app("Coding", "Terminal", "ctrl-j"),
    fixed("Coding", "New terminal", "Ctrl+Shift+\u{60}"),
    app("Coding", "Toggle side panel", "ctrl-alt-b"),
    app("Browsers", "Cycle workspace layout", "ctrl-shift-b"),
    app("Browsers", "Full view", "ctrl-shift-f"),
    fixed("Browsers", "Browser address", "Ctrl+L"),
    fixed("Browsers", "New tab", "Ctrl+T"),
    fixed("Browsers", "Annotate a page", "Ctrl+Shift+."),
    fixed("Browsers", "Add annotations to draft", "Ctrl+Enter"),
    fixed("Browsers", "Browse during annotation", "Hold Space"),
    fixed("Browsers", "Bookmark page", "Ctrl+D"),
    fixed("Browsers", "Manage bookmarks", "Ctrl+Shift+O"),
    fixed("Browsers", "Reopen closed tab", "Ctrl+Shift+T"),
    fixed("Browsers", "Close other tabs", "Ctrl+Alt+W"),
    fixed("Browsers", "Next browser tab", "Ctrl+Tab"),
    fixed("Browsers", "Previous browser tab", "Ctrl+Shift+Tab"),
    fixed("Browsers", "Close tab or pane", "Ctrl+W"),
    app("Documents", "Toggle files", "ctrl-shift-e"),
    fixed("Documents", "Save file", "Ctrl+S"),
    fixed("Documents", "Go to line", "Ctrl+L"),
    fixed("Documents", "Find and replace", "Ctrl+H"),
    app("Voice", "Tap to dictate", "ctrl-shift-d"),
];
pub fn canonical(k: &Keystroke) -> String {
    let mut text = String::new();
    if k.modifiers.control {
        text.push_str("ctrl-")
    }
    if k.modifiers.alt {
        text.push_str("alt-")
    }
    if k.modifiers.shift {
        text.push_str("shift-")
    }
    text.push_str(match k.key.as_str() {
        ":" => ";",
        ">" => ".",
        "<" => ",",
        "?" => "/",
        "{" => "[",
        "}" => "]",
        v => v,
    });
    text
}
pub fn display(id: &str) -> String {
    let mut suffix = id;
    let mut text = String::new();
    for (prefix, label) in [("ctrl-", "Ctrl+"), ("alt-", "Alt+"), ("shift-", "Shift+")] {
        if let Some(t) = suffix.strip_prefix(prefix) {
            suffix = t;
            text.push_str(label)
        }
    }
    text.push_str(&suffix.to_ascii_uppercase());
    text
}
pub fn keys(
    binding: &Binding,
    items: &Assignments,
    send_enter: bool,
    queue_default: bool,
) -> String {
    if binding.editable {
        return display(items.get(binding.key).map_or(binding.key, String::as_str));
    }
    match binding.name {
        "Send or steer" if !send_enter => "Ctrl+Enter",
        "New line" if !send_enter => "Enter",
        "Queue while working" if queue_default && send_enter => "Enter",
        "Queue while working" if queue_default => "Ctrl+Enter",
        "Queue while working" if !send_enter => "Ctrl+Shift+Enter",
        _ => binding.key,
    }
    .to_owned()
}
fn reserved(key: &str) -> bool {
    matches!(
        key,
        "ctrl-a"
            | "ctrl-c"
            | "ctrl-x"
            | "ctrl-v"
            | "ctrl-z"
            | "ctrl-y"
            | "ctrl-h"
            | "ctrl-s"
            | "ctrl-r"
            | "ctrl-d"
            | "ctrl-t"
            | "ctrl-f"
            | "ctrl-w"
            | "ctrl-l"
            | "ctrl-shift-z"
            | "ctrl-shift-v"
            | "ctrl-shift-r"
            | "ctrl-shift-t"
            | "ctrl-shift-o"
            | "ctrl-shift-s"
            | "ctrl-shift-n"
            | "ctrl-shift-f"
            | "ctrl-shift-h"
            | "ctrl-alt-s"
            | "ctrl-alt-u"
            | "ctrl-alt-o"
            | "ctrl-alt-w"
            | "ctrl-alt-shift-c"
            | "alt-l"
            | "alt-f4"
            | "ctrl-f4"
            | "ctrl-shift-f4"
            | "ctrl-alt-f4"
            | "ctrl-alt-h"
            | "ctrl-alt-z"
            | "ctrl-shift-i"
            | "ctrl-shift-j"
            | "ctrl-shift-w"
            | "f1"
            | "f3"
            | "f5"
            | "f11"
            | "f12"
            | "shift-f3"
            | "shift-f12"
    )
}
pub fn validate(items: &Assignments, base: &str, key: &str) -> Result<(), String> {
    if !ACTIONS.iter().any(|a| a.editable && a.key == base) {
        return Err("Unknown action".into());
    }
    if key == base {
        return Ok(());
    }
    let parsed = Keystroke::parse_with_os(key, gpui::OperatingSystem::Windows)
        .map_err(|_| "Press a single key combination.".to_string())?;
    let name = &parsed.key;
    let function = name
        .strip_prefix('f')
        .and_then(|v| v.parse::<u8>().ok())
        .is_some_and(|n| (1..=12).contains(&n));
    let letter = name.len() == 1 && name.as_bytes()[0].is_ascii_lowercase();
    if parsed.modifiers.platform
        || canonical(&parsed) != key
        || !function && (!letter || !parsed.modifiers.control && !parsed.modifiers.alt)
    {
        return Err("Use Ctrl or Alt with a letter, or a function key.".into());
    }
    if let Some(a) = ACTIONS.iter().find(|a| {
        a.editable && a.key != base && (a.key == key || items.get(a.key).is_some_and(|v| v == key))
    }) {
        return Err(format!("Already assigned to {}", a.name));
    }
    if reserved(key) {
        return Err("Reserved by Windows, the editor or an existing shortcut.".into());
    }
    Ok(())
}
pub fn sanitize(items: &mut Assignments) {
    let raw = std::mem::take(items);
    for (base, k) in raw {
        if k.len() <= 32 && k != base && validate(items, &base, &k).is_ok() {
            items.insert(base, k);
        }
    }
}
pub enum Route {
    Normal,
    Remap(Keystroke),
    Suppress,
}
pub fn route(items: &Assignments, key: &Keystroke) -> Route {
    if items.is_empty() || key.modifiers.platform {
        return Route::Normal;
    }
    let id = canonical(key);
    if let Some((base, _)) = items.iter().find(|(_, v)| **v == id)
        && let Ok(mapped) = Keystroke::parse_with_os(base, gpui::OperatingSystem::Windows)
    {
        return Route::Remap(mapped);
    }
    if items.contains_key(&id) {
        return Route::Suppress;
    }
    Route::Normal
}
pub fn hint(label: &str, items: &Assignments) -> String {
    if items.is_empty() {
        return label.into();
    }
    for (base, value) in items {
        let default = display(base);
        if label == default {
            return display(value);
        }
        if let Some(start) = label.strip_suffix(&default)
            && start.ends_with(' ')
        {
            return format!("{start}{}", display(value));
        }
    }
    label.into()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_editable_shortcuts_are_unique_and_round_trip() {
        let mut seen = std::collections::HashSet::new();
        for action in ACTIONS.iter().filter(|a| a.editable) {
            assert!(seen.insert(action.key));
            let k = Keystroke::parse(action.key).unwrap();
            assert_eq!(canonical(&k), action.key);
            assert!(validate(&Assignments::new(), action.key, action.key).is_ok())
        }
    }
    #[test]
    fn collision_free_changes_survive_serialization_and_invalid_input_is_discarded() {
        let mut map = Assignments::new();
        map.insert("ctrl-b".into(), "ctrl-alt-k".into());
        assert!(validate(&map, "ctrl-p", "ctrl-alt-k").is_err());
        for bad in [
            "ctrl-b",
            "ctrl-v",
            "ctrl-shift-n",
            "x",
            "f3",
            "ctrl-w",
            "alt-f4",
            "escape",
            "ctrl-enter",
            "ctrl-b ctrl-c",
        ] {
            assert!(validate(&map, "ctrl-p", bad).is_err(), "{bad}")
        }
        let mut raw: Assignments =
            serde_json::from_str(&serde_json::to_string(&map).unwrap()).unwrap();
        raw.insert("ctrl-p".into(), "enter".into());
        raw.insert("ctrl-delete".into(), "alt-e".into());
        sanitize(&mut raw);
        assert_eq!(raw, map);
        assert!(
            matches!(route(&raw,&Keystroke::parse("ctrl-alt-k").unwrap()),Route::Remap(k) if canonical(&k)=="ctrl-b")
        );
        assert!(matches!(
            route(&raw, &Keystroke::parse("ctrl-b").unwrap()),
            Route::Suppress
        ));
        assert_eq!(
            hint("Toggle sidebar  Ctrl+B", &raw),
            "Toggle sidebar  Ctrl+Alt+K"
        );
    }
}
