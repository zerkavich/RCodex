use super::*;
use anyhow::{Context, Result, ensure};
use std::path::PathBuf;

impl Settings {
    pub fn chat_root(&self) -> &str {
        if self.chats_folder.is_empty() {
            DEFAULT_PROJECT
        } else {
            &self.chats_folder
        }
    }
    pub fn new_working_folder(&self) -> Result<String> {
        let parent = Path::new(self.chat_root());
        ensure!(
            parent.is_absolute() && parent.is_dir(),
            "Your folder for chats outside projects is unavailable. Choose a folder in Settings."
        );
        let now = chrono::Local::now();
        let date = parent.join(now.format("%Y-%m-%d").to_string());
        fs::create_dir_all(&date).context("Could not open the folder for today's chats")?;
        let canonical = fs::canonicalize(parent)?;
        ensure!(
            fs::canonicalize(&date)?.starts_with(canonical),
            "The dated folder points outside your selected location."
        );
        // Never reuse the scratch directory of a second window, even when
        // simultaneous first sends land within the same millisecond.
        let random = uuid::Uuid::new_v4().simple().to_string();
        let folder: PathBuf = date.join(format!(
            "chat-{}-{}",
            now.format("%H%M%S-%3f"),
            &random[..8]
        ));
        fs::create_dir(&folder).context("Could not create a folder for this chat")?;
        Ok(folder.to_string_lossy().into_owned())
    }
}

pub fn is_scratch(dir: &str) -> bool {
    if dir.is_empty() {
        return true;
    }
    let path = dir.to_lowercase().replace('/', r"\");
    let path = path.trim_end_matches('\\');
    if path == DEFAULT_PROJECT.to_lowercase() {
        return true;
    }
    let components = path.split('\\').collect::<Vec<_>>();
    let date = |s: &str| {
        s.len() == 10
            && s.as_bytes().iter().enumerate().all(|(n, &ch)| {
                if n == 4 || n == 7 {
                    ch == b'-'
                } else {
                    ch.is_ascii_digit()
                }
            })
    };
    components
        .windows(3)
        .any(|a| a[0] == "documents" && a[1] == "codex" && date(a[2]))
        || components
            .windows(2)
            .last()
            .is_some_and(|a| date(a[0]) && a[1].starts_with("chat-"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_standalone_chat_uses_its_own_working_folder() {
        let root = tempfile::tempdir().unwrap();
        let mut prefs = Settings {
            chats_folder: root.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        let a = prefs.new_working_folder().unwrap();
        let b = prefs.new_working_folder().unwrap();
        assert_ne!(a, b);
        assert!(is_scratch(&a) && is_scratch(&b));
        assert!(Path::new(&a).is_dir() && Path::new(&b).starts_with(root.path()));
        assert!(!is_scratch(r"D:\CodexRust\Projects\Example"));
        assert!(!is_scratch(r"D:\CodexRust\Projects-old"));
        assert!(is_scratch(
            r"C:\Users\local\Documents\Codex\2026-01-01\work"
        ));
        prefs.chats_folder = root.path().join("missing").to_string_lossy().into_owned();
        assert!(prefs.new_working_folder().is_err())
    }
}
