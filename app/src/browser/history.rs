//! Recently visited pages in just this window, separate from WebView2 storage.
use super::{Url, allowed, host};

pub struct Visit {
    pub title: String,
    pub url: String,
}
#[derive(Default)]
pub struct History {
    pub rows: Vec<Visit>,
}
fn address(value: &str) -> Option<String> {
    if value.len() > 4096 || !allowed(value) {
        return None;
    }
    let mut url = Url::parse(value).ok()?;
    url.set_fragment(None);
    if url.query_pairs().any(|(k, _)| {
        let key = k.to_ascii_lowercase();
        [
            "token",
            "secret",
            "password",
            "session",
            "signature",
            "credential",
            "auth",
            "api_key",
            "apikey",
            "ticket",
        ]
        .iter()
        .any(|s| key.contains(s))
            || matches!(
                key.as_str(),
                "state" | "key" | "sig" | "code" | "samlresponse" | "samlrequest" | "assertion"
            )
    }) {
        return None;
    }
    if url.path_segments()?.any(|v| {
        matches!(
            v.to_ascii_lowercase().as_str(),
            "oauth"
                | "oauth2"
                | "auth"
                | "login"
                | "signin"
                | "sso"
                | "callback"
                | "reset-password"
        )
    }) {
        return None;
    }
    Some(url.to_string())
}
impl History {
    pub fn remember(&mut self, value: &str, title: &str) {
        let Some(url) = address(value) else { return };
        self.remove(&url);
        let title = if title.trim().is_empty() || title.contains("://") {
            host(&url)
        } else {
            title.chars().take(140).collect()
        };
        self.rows.insert(0, Visit { title, url });
        self.rows.truncate(300);
    }
    pub fn title(&mut self, value: &str, title: &str) {
        if !title.is_empty()
            && !title.contains("://")
            && let Some(url) = address(value)
            && let Some(row) = self.rows.iter_mut().find(|r| r.url == url)
        {
            row.title = title.chars().take(140).collect()
        }
    }
    pub fn remove(&mut self, value: &str) {
        self.rows.retain(|v| v.url != value)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protects_transient_links_and_collapses_sections() {
        let mut h = History::default();
        for s in [
            "file:///D:/a",
            "data:text/plain,x",
            "https://user:secret@a.com",
            "https://a.org/oauth2/callback",
            "https://a.org/?access_token=test",
            "https://a.org/?CODe=secret",
            "https://a.org/?s%69g=1",
        ] {
            h.remember(s, "ignored")
        }
        assert!(h.rows.is_empty());
        h.remember("https://example.org/chapter#contents", "Docs");
        h.remember("https://example.org/chapter#overview", "Docs");
        h.remember("https://example.org/search?q=rust", "Search");
        h.title("https://example.org/chapter#rust", "Chapter one");
        assert_eq!(h.rows.len(), 2);
        assert_eq!(h.rows[0].title, "Search");
        assert_eq!(h.rows[1].title, "Chapter one");
        assert_eq!(h.rows[1].url, "https://example.org/chapter");
        h.remove("https://example.org/chapter");
        h.title("https://example.org/chapter", "Late event");
        assert_eq!(h.rows.len(), 1);
    }
    #[test]
    fn history_is_bounded_and_recent_first() {
        let mut h = History::default();
        for i in 0..350 {
            h.remember(&format!("https://example.org/{i}"), "")
        }
        assert_eq!(h.rows.len(), 300);
        assert_eq!(h.rows.last().unwrap().url, "https://example.org/50");
        h.remember("https://example.org/50", "Again");
        assert_eq!(h.rows[0].title, "Again");
        assert_eq!(h.rows.len(), 300);
    }
}
