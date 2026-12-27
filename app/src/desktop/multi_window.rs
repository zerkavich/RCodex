//! A new GPUI window has independent UI state, one subscription to the same
//! server, and a separate draft for every open conversation.
use super::*;
use gpui_component::{Root, TitleBar};

fn offset(parent: Bounds<Pixels>, area: Bounds<Pixels>) -> Bounds<Pixels> {
    let extent = size(
        parent.size.width.max(px(520.)).min(area.size.width),
        parent.size.height.max(px(420.)).min(area.size.height),
    );
    fn place(x: Pixels, minimum: Pixels, room: Pixels) -> Pixels {
        let shifted = x + px(28.);
        if shifted > minimum + room {
            minimum + (room * 0.19)
        } else {
            shifted.max(minimum)
        }
    }
    Bounds::new(
        point(
            place(
                parent.origin.x,
                area.origin.x,
                area.size.width - extent.width,
            ),
            place(
                parent.origin.y,
                area.origin.y,
                area.size.height - extent.height,
            ),
        ),
        extent,
    )
}
impl Desktop {
    pub(super) fn peer_preferences(&mut self, w: &mut Win, cx: &mut Cx) {
        if !self.session.settings_changed() {
            return;
        }
        self.refresh_language(w, cx);
        for editor in [&self.editor, &self.side.input] {
            let submit = self.prefs().enter_submits(&editor.read(cx).value());
            editor.update(cx, |s, c| s.set_submit_on_enter(submit, c));
        }
        if !self.prefs().remember_tabs {
            self.browser.pause_storage()
        } else if let Some(scope) = self.session.recovery_scope()
            && let Err(e) = self.browser.connect_tabs(scope, &self.session.active)
        {
            self.session.banner = Some(e.to_string())
        }
        self.apply_theme(w, cx);
        cx.notify()
    }
    pub(super) fn peer_focus(&mut self, w: &mut Win, cx: &mut Cx) {
        if !w.is_window_active() || cfg!(debug_assertions) && std::env::args().any(|a| a == "--qa")
        {
            return;
        }
        self.peer_preferences(w, cx);
        if self.modal != Some(Modal::EditBookmark) {
            self.saved.library = crate::browser::library::Library::open()
        }
        self.shelf
            .refresh(|id| self.session.chats.values().any(|chat| chat.draft_id == id));
        cx.notify()
    }
    pub(super) fn launch_window(&mut self, chat: Option<String>, w: &mut Win, cx: &mut Cx) {
        if !self.session.ready || self.session.offline {
            self.session.banner =
                Some("Wait for the connection before opening another window.".into());
            return;
        }
        let preview = cfg!(debug_assertions) && std::env::args().any(|s| s == "--qa");
        if let Some(id) = &chat
            && (id.starts_with('@')
                || !preview && !crate::startup::valid(id)
                || self
                    .session
                    .chats
                    .get(id)
                    .is_some_and(|v| v.info.archived || v.temporary.is_some()))
        {
            self.session.banner = Some("Choose a saved conversation first.".into());
            return;
        }
        self.peer_preferences(w, cx);
        self.checkpoint();
        self.clear_modal();
        self.menu = None;
        let display = w.display(cx);
        let current = w.window_bounds().get_bounds();
        let bounds = if let Some(display) = &display {
            offset(
                current,
                Bounds::new(display.bounds().origin, display.visible_bounds().size),
            )
        } else {
            current
        };
        let (app_id, title) = crate::app_identity(preview);
        let options = WindowOptions {
            focus: !preview,
            display_id: display.as_ref().map(|d| d.id()),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(520.), px(420.))),
            window_background: if super::mica_supported() {
                WindowBackgroundAppearance::MicaBackdrop
            } else {
                WindowBackgroundAppearance::Opaque
            },
            app_id: Some(app_id.to_owned()),
            ..TitleBar::window_options()
        };
        let pair = self.session.sibling();
        #[cfg(debug_assertions)]
        let pair = if preview {
            let (mut child, rx) = pair;
            child.account_loaded = true;
            child.first_page = true;
            child.threads = self.session.threads.clone();
            if let Some(id) = chat.as_ref()
                && let Some(parent) = self.session.chats.get(id)
            {
                let mut copy = Chat::new(parent.info.clone());
                copy.messages = parent.messages.clone();
                copy.loaded = true;
                child.chats.insert(id.clone(), copy);
                child.switch(id.clone(), true)
            }
            (child, rx)
        } else {
            pair
        };
        #[cfg(debug_assertions)]
        let opener = cx.weak_entity();
        let future = cx.open_window(options, move |window, cx| {
            #[cfg(debug_assertions)]
            if preview && std::env::args().any(|a| a == "--qa-background") {
                crate::qa::place_behind(window);
            }
            window.set_window_title(title);
            let entity = cx.new(|cx| Self::from_session(window, cx, pair, Some(chat)));
            #[cfg(debug_assertions)]
            if preview {
                let target = (window.window_handle(), entity.downgrade());
                let _ = opener.update(cx, |t, cx| {
                    t.test_child = Some(target);
                    cx.notify()
                });
            }
            cx.new(|cx| {
                let mut root = Root::new(entity, window, cx);
                if super::mica_supported() {
                    root = root.bg(gpui::transparent_black());
                }
                root
            })
        });
        cx.spawn_in(w, async move |weak, ctx| {
            if let Err(err) = future.await {
                let _ = weak.update_in(ctx, |t, _, cx| {
                    t.session.banner = Some(format!("{} {err}", tr("Couldn’t open a new window.")));
                    cx.notify()
                });
            }
        })
        .detach();
    }
    pub(super) fn stop_owned_turns(&mut self) {
        if !self.session.client.multiple() {
            return;
        }
        let owned = self
            .session
            .chats
            .iter()
            .filter_map(|(key, c)| {
                (c.busy() && self.session.client.controls(key)).then_some(key.clone())
            })
            .collect::<Vec<_>>();
        for key in owned {
            self.session.stop(key)
        }
    }
    pub(super) fn active_work(&self) -> bool {
        self.session
            .chats
            .iter()
            .any(|(key, c)| c.busy() && self.session.client.controls(key))
    }
}

#[cfg(test)]
mod tests {
    use super::{Bounds, offset, point, px, size};
    #[test]
    fn cascade_stays_on_the_current_monitor() {
        let screen = Bounds::new(point(px(-1700.), px(-120.)), size(px(1700.), px(920.)));
        let parent = Bounds::new(point(px(-1200.), px(10.)), size(px(1200.), px(803.)));
        let child = offset(parent, screen);
        assert!(child.origin != parent.origin);
        assert!(
            child.origin.x >= screen.origin.x
                && child.origin.y >= screen.origin.y
                && child.right() <= screen.right()
                && child.bottom() <= screen.bottom()
        );
        assert_eq!(offset(screen, screen), screen)
    }
}
