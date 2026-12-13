use super::*;
// This frame is only for compositing GPUI menus over the native child HWND.
// It stays in memory until the overlay closes and has no attachment pathway.
pub(super) struct Backdrop {
    id: u64,
    token: String,
    url: String,
    started: std::time::Instant,
    finished: bool,
    image: Option<Arc<gpui::Image>>,
}
impl Browser {
    pub fn move_tab(&mut self, source: u64, destination: u64) -> bool {
        let Some(from) = self.tabs.iter().position(|tab| tab.id == source) else {
            return false;
        };
        let Some(to) = self.tabs.iter().position(|tab| tab.id == destination) else {
            return false;
        };
        if from == to {
            return false;
        }
        let active = self.tabs[self.active].id;
        let moved = self.tabs.remove(from);
        self.tabs.insert(to, moved);
        self.active = self
            .tabs
            .iter()
            .position(|t| t.id == active)
            .unwrap_or_default();
        true
    }
    pub fn close_after(&mut self, keep: usize) {
        if keep >= self.tabs.len() {
            return;
        }
        for i in (keep + 1..self.tabs.len()).rev() {
            self.close(i)
        }
    }
    pub fn update_backdrop(&mut self, needed: bool) {
        if !needed {
            self.backdrop = None;
            return;
        }
        let Some(tab) = self.current() else {
            self.backdrop = None;
            return;
        };
        if self
            .backdrop
            .as_ref()
            .is_some_and(|b| b.id == tab.id && b.url == tab.url)
        {
            return;
        }
        if !tab.visible || tab.view.is_none() || !allowed(&tab.url) {
            self.backdrop = None;
            return;
        }
        let token = uuid::Uuid::new_v4().simple().to_string();
        let frame = Backdrop {
            id: tab.id,
            token: token.clone(),
            url: tab.url.clone(),
            started: std::time::Instant::now(),
            finished: false,
            image: None,
        };
        if let Some(view) = tab.view.as_ref() {
            view.command(Op::Capture(token))
        }
        self.backdrop = Some(frame)
    }
    pub fn is_backdrop(&self, id: u64, token: &str) -> bool {
        self.backdrop
            .as_ref()
            .is_some_and(|b| b.id == id && b.token == token)
    }
    pub fn compositing(&self) -> bool {
        self.backdrop
            .as_ref()
            .is_some_and(|b| !b.finished && b.started.elapsed().as_millis() < 140)
    }
    pub fn set_backdrop(&mut self, id: u64, token: &str, result: Result<Vec<u8>, String>) {
        if let Some(b) = &mut self.backdrop
            && b.id == id
            && b.token == token
        {
            b.finished = true;
            let Ok(data) = result else { return };
            if markup::dimensions(&data).is_none() {
                return;
            }
            b.image = Some(Arc::new(gpui::Image::from_bytes(
                gpui::ImageFormat::Png,
                data,
            )))
        }
    }
    pub fn backdrop(&self) -> Option<Arc<gpui::Image>> {
        self.backdrop.as_ref()?.image.clone()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tab_moves_keep_active_view_and_closed_tabs_are_recoverable() {
        let mut b = Browser::new(async_channel::unbounded().0);
        for i in 1..=4 {
            b.add();
            b.navigate(&format!("https://example.org/{i}"))
        }
        b.select(1);
        assert!(b.move_tab(1, 3));
        assert_eq!(b.active, 0);
        assert_eq!(b.current().unwrap().id, 2);
        assert!(b.move_tab(2, 4));
        assert_eq!(b.active, 3);
        assert_eq!(b.current().unwrap().id, 2);
        assert!(!b.move_tab(20, 40));
        b.close_after(1);
        assert_eq!(b.active, 1);
        assert_eq!(b.tabs.len(), 2);
        assert_eq!(b.closed.pop().unwrap(), "https://example.org/4");
        assert_eq!(b.closed.pop().unwrap(), "https://example.org/2")
    }
}
