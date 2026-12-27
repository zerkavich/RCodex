//! Only remote pages use WebView2. All buttons, tabs and address entry are rendered by GPUI.
pub mod downloads;
mod find;
mod groups;
pub mod history;
pub mod library;
pub mod markup;
mod native;
mod selection;
mod tabs;
use crate::transport::DATA;
use async_channel::Sender;
use gpui::Window;
use raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
pub use selection::{Intent, Pending, excerpt};
use std::path::PathBuf;
use std::{
    num::NonZeroIsize,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
};
use url::Url;
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::*,
};
use wry::{
    NewWindowResponse, Rect, WebContext, WebViewBuilder,
    dpi::{LogicalPosition, LogicalSize},
};

#[derive(Debug)]
pub enum WebEvent {
    DocumentLink(PathBuf, String),
    Download(downloads::Event),
    LocalLink(String, String),
    Title(u64, String),
    Location(u64, String, bool),
    New(String),
    PreviewUrl(String),
    Popup(u64, String),
    Failed(u64, String),
    Audio(u64, bool, bool),
    AudioFailed(u64),
    Matches(u64, u64, Result<(usize, usize), ()>),
    SpaceReleased(u64),
    History(u64, bool, bool),
    Shortcut(u64, BrowserKey),
    Favicon(u64, String, Vec<u8>),
    PageImage(u64, String, Result<Vec<u8>, String>),
    PageText(u64, String),
    Selection(u64, String, String),
    Source(u64, String),
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum BrowserKey {
    History,
    Downloads,
    FullView,
    CycleLayout,
    HidePanel,
    Find,
    New,
    Reopen,
    Close,
    CloseOthers,
    Location,
    Next,
    Previous,
    FocusChat,
    Bookmark,
    Bookmarks,
    Annotate,
    SelectTab(usize),
    Palette,
}
fn shortcut(code: u32, ctrl: bool, shift: bool, alt: bool) -> Option<BrowserKey> {
    if !ctrl {
        return (code == 0x4c && alt && !shift).then_some(BrowserKey::FocusChat);
    }
    if alt {
        return match (code, shift) {
            (0x57, false) => Some(BrowserKey::CloseOthers),
            (0x42, false) => Some(BrowserKey::HidePanel),
            _ => None,
        };
    }
    match (code, shift) {
        (0x48, false) => Some(BrowserKey::History),
        (0x4a, false) => Some(BrowserKey::Downloads),
        (0x46, true) => Some(BrowserKey::FullView),
        (0x42, true) => Some(BrowserKey::CycleLayout),
        (0x73, false) => Some(BrowserKey::Close),
        (0x46, false) => Some(BrowserKey::Find),
        (0x44, false) => Some(BrowserKey::Bookmark),
        (0x4f, true) => Some(BrowserKey::Bookmarks),
        (0xbe, true) => Some(BrowserKey::Annotate),
        (0x4b, false) => Some(BrowserKey::Palette),
        (0x31..=0x39, false) => Some(BrowserKey::SelectTab((code - 0x31) as usize)),
        (0xdb, true) | (0x21, false) => Some(BrowserKey::Previous),
        (0xdd, true) | (0x22, false) => Some(BrowserKey::Next),
        (0x54, false) => Some(BrowserKey::New),
        (0x54, true) => Some(BrowserKey::Reopen),
        (0x57, false) => Some(BrowserKey::Close),
        (0x4c, false) => Some(BrowserKey::Location),
        (0x09, false) => Some(BrowserKey::Next),
        (0x09, true) => Some(BrowserKey::Previous),
        (0x49, false) => Some(BrowserKey::FocusChat),
        _ => None,
    }
}
pub struct Tab {
    pub id: u64,
    pub title: String,
    pub alias: String,
    pub muted: bool,
    pub playing: bool,
    pub url: String,
    pub view: Option<Page>,
    pub error: Option<String>,
    pub favicon: Option<Arc<gpui::Image>>,
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub visible: bool,
    pub layout: [i32; 4],
    pub zoom: f64,
}
impl Tab {
    pub fn label(&self) -> String {
        if !self.alias.is_empty() {
            return self.alias.clone();
        }
        if self.title.is_empty() {
            host(&self.url)
        } else {
            self.title.clone()
        }
    }
    pub fn hide(&mut self) {
        if self.visible {
            if let Some(w) = &self.view {
                w.command(Op::Visible(false));
            }
            self.visible = false
        }
    }
}
pub struct Browser {
    groups: groups::Groups,
    backdrop: Option<tabs::Backdrop>,
    pub pending: Option<Pending>,
    pub closed: Vec<String>,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub events: Sender<WebEvent>,
    next: u64,
}
pub fn host(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default()
}
pub fn allowed(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| {
        matches!(u.scheme(), "http" | "https")
            && u.host_str().is_some()
            && u.username().is_empty()
            && u.password().is_none()
    })
}
pub fn resolve(input: &str) -> Option<String> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    let lower = input.to_lowercase();
    let address = if lower.starts_with("http://") || lower.starts_with("https://") {
        input.to_owned()
    } else if lower.contains("://")
        || [
            "javascript:",
            "data:",
            "file:",
            "about:",
            "vbscript:",
            "mailto:",
        ]
        .iter()
        .any(|s| lower.starts_with(s))
    {
        return None;
    } else if !input.contains(char::is_whitespace)
        && (lower == "localhost"
            || lower.starts_with("localhost:")
            || lower.starts_with("127.")
            || lower.starts_with("[::1]"))
    {
        format!("http://{input}")
    } else if input.contains('.') && !input.contains(char::is_whitespace) {
        format!("https://{input}")
    } else {
        let mut url = Url::parse("https://www.google.com/search").ok()?;
        url.query_pairs_mut().append_pair("q", input);
        url.to_string()
    };
    allowed(&address).then_some(address)
}
fn rect(a: [i32; 4]) -> Rect {
    Rect {
        position: LogicalPosition::new(a[0], a[1]).into(),
        size: LogicalSize::new(a[2].max(1) as u32, a[3].max(1) as u32).into(),
    }
}
impl Browser {
    pub fn new(tx: Sender<WebEvent>) -> Self {
        Self {
            groups: Default::default(),
            backdrop: None,
            pending: None,
            closed: vec![],
            tabs: vec![],
            active: 0,
            events: tx,
            next: 1,
        }
    }
    pub fn current(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }
    pub fn view(&self) -> Option<&Page> {
        self.current()?.view.as_ref()
    }
    pub fn hide(&mut self) {
        self.cancel();
        for tab in &mut self.tabs {
            tab.hide()
        }
    }
    pub fn select(&mut self, i: usize) {
        if i < self.tabs.len() {
            self.hide();
            self.active = i
        }
    }
    pub fn close(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        if i == self.active {
            self.cancel()
        }
        let tab = self.tabs.remove(i);
        if allowed(&tab.url) {
            self.closed.push(tab.url);
            if self.closed.len() > 20 {
                self.closed.remove(0);
            }
        }
        if i < self.active {
            self.active -= 1
        }
        self.active = self.active.min(self.tabs.len().saturating_sub(1))
    }
    pub fn close_others(&mut self, keep: usize) {
        if keep >= self.tabs.len() {
            return;
        }
        self.select(keep);
        for i in (0..self.tabs.len()).rev() {
            if i != keep {
                self.close(i)
            }
        }
    }
    pub fn add(&mut self) {
        self.hide();
        self.tabs.push(Tab {
            id: self.next,
            alias: String::new(),
            muted: false,
            playing: false,
            title: "New tab".into(),
            url: String::new(),
            view: None,
            error: None,
            favicon: None,
            loading: false,
            can_back: false,
            can_forward: false,
            visible: false,
            layout: [0; 4],
            zoom: 1.,
        });
        self.active = self.tabs.len() - 1;
        self.next += 1;
    }
    pub fn navigate(&mut self, input: &str) {
        self.cancel();
        let Some(url) = resolve(input) else {
            if let Some(t) = self.tabs.get_mut(self.active) {
                t.error = Some("Enter an HTTP or HTTPS address.".into())
            }
            return;
        };
        if self.tabs.is_empty() {
            self.add()
        }
        let tab = &mut self.tabs[self.active];
        tab.error = None;
        tab.loading = true;
        tab.favicon = None;
        tab.title = host(&url);
        tab.url = url.clone();
        if let Some(w) = &tab.view {
            w.command(Op::Go(url))
        }
    }
    pub fn scale(&mut self, delta: f64) {
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.zoom = if delta == 0. {
                1.
            } else {
                (t.zoom + delta).clamp(0.5, 2.5)
            };
            if let Some(w) = &t.view {
                w.command(Op::Zoom(t.zoom));
            }
        }
    }
    pub fn sync(&mut self, bounds: Option<[i32; 4]>, window: &mut Window) {
        let Some(area) = bounds else {
            self.hide();
            return;
        };
        if area[2] <= 0 || area[3] <= 0 {
            self.hide();
            return;
        }
        let handle = HasWindowHandle::window_handle(window)
            .ok()
            .and_then(|w| match w.as_raw() {
                RawWindowHandle::Win32(win) => Some(win.hwnd),
                _ => None,
            });
        for (index, tab) in self.tabs.iter_mut().enumerate() {
            if tab.url.is_empty() || tab.error.is_some() {
                tab.hide();
                continue;
            }
            if tab.view.is_none() && (index == self.active || tab.loading) {
                let Some(hwnd) = handle else {
                    tab.error = Some("The browser requires a Windows desktop window.".into());
                    tab.loading = false;
                    continue;
                };
                tab.view = Some(Page::start(
                    hwnd,
                    tab.id,
                    tab.url.clone(),
                    area,
                    self.events.clone(),
                ));
                tab.layout = area;
                if let Some(page) = &tab.view {
                    if tab.muted {
                        page.mute(true)
                    }
                    if tab.zoom != 1. {
                        page.command(Op::Zoom(tab.zoom))
                    }
                }
            }
            if index != self.active {
                tab.hide();
                continue;
            }
            if let Some(web) = &tab.view {
                if tab.layout != area {
                    web.command(Op::Bounds(area));
                    tab.layout = area
                }
                if !tab.visible {
                    web.command(Op::Visible(true));
                    tab.visible = true
                }
            }
        }
    }
}

// WebView2 initialization pumps a nested message loop. Running it during GPUI layout
// re-enters the borrowed application. Keep the COM controller on its own STA instead.
struct Parent(NonZeroIsize);
impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        if !unsafe { IsWindow(Some(HWND(self.0.get() as _))).as_bool() } {
            return Err(HandleError::Unavailable);
        }
        let raw = Win32WindowHandle::new(self.0);
        // This is the native GPUI host window, not a pointer into GPUI state.
        // Windows owns the HWND and tears down its child windows with their parent.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(raw)) })
    }
}
enum Op {
    Download(u64, downloads::Choice),
    Search(u64, String, bool),
    StopSearch,
    Step(bool),
    Mute(bool),
    Bounds([i32; 4]),
    Visible(bool),
    Go(String),
    Zoom(f64),
    Reload,
    Back,
    Forward,
    FocusParent,
    Close,
    Select(String),
    Deselect(String),
    SelectionResult(String),
    Capture(String),
    ReadText,
}
pub struct Page {
    tx: mpsc::Sender<Op>,
    thread: Arc<AtomicU32>,
}
impl Drop for Page {
    fn drop(&mut self) {
        self.command(Op::Close)
    }
}
impl Page {
    pub fn download(&self, id: u64, choice: downloads::Choice) {
        self.command(Op::Download(id, choice))
    }
    #[cfg(debug_assertions)]
    pub fn test_transfer(&self, base: &str) {
        if base.starts_with("http://127.0.0.1:") {
            self.command(Op::Go(format!("{base}/download")))
        }
    }
    pub fn focus_parent(&self) {
        self.command(Op::FocusParent)
    }
    pub fn go_back(&self) {
        self.command(Op::Back)
    }
    pub fn go_forward(&self) {
        self.command(Op::Forward)
    }
    pub fn reload(&self) {
        self.command(Op::Reload)
    }
    pub fn read_text(&self) {
        self.command(Op::ReadText)
    }
    fn command(&self, op: Op) {
        if self.tx.send(op).is_ok() {
            let id = self.thread.load(Ordering::Acquire);
            if id != 0 {
                unsafe {
                    let _ = PostThreadMessageW(id, WM_APP + 44, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
    fn start(
        hwnd: NonZeroIsize,
        id: u64,
        url: String,
        area: [i32; 4],
        events: Sender<WebEvent>,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let thread = Arc::new(AtomicU32::new(0));
        let tid = thread.clone();
        std::thread::spawn(move || {
            let home = PathBuf::from(DATA).join("browser");
            #[cfg(debug_assertions)]
            let home = if std::env::args().any(|a| a == "--qa") {
                PathBuf::from(r"D:\CodexRust\work").join(
                    if std::env::args().any(|a| a == "--qa-check") {
                        "qa-browser-test"
                    } else {
                        "qa-browser-preview"
                    },
                )
            } else {
                home
            };
            let mut ctx = WebContext::new(Some(home));
            let titles = events.clone();
            let changed = events.clone();
            let newtab = events.clone();
            let parent = Parent(hwnd);
            let web = WebViewBuilder::new_with_web_context(&mut ctx)
                .with_bounds(rect(area))
                .with_visible(false)
                .with_focused(false)
                .with_background_color((255, 255, 255, 255))
                .with_navigation_handler(|url| allowed(&url) || url == "about:blank")
                .with_document_title_changed_handler(move |title| {
                    let _ = titles.try_send(WebEvent::Title(id, title));
                })
                .with_on_page_load_handler(move |event, url| {
                    let _ = changed.try_send(WebEvent::Location(
                        id,
                        url,
                        matches!(event, wry::PageLoadEvent::Started),
                    ));
                })
                .with_new_window_req_handler(move |url, _| {
                    if allowed(&url) {
                        let _ = newtab.try_send(WebEvent::Popup(id, url));
                    }
                    NewWindowResponse::Deny
                })
                .build_as_child(&parent);
            let web = match web {
                Ok(view) => view,
                Err(e) => {
                    let _ = events.try_send(WebEvent::Failed(id, format!("WebView2: {e}")));
                    return;
                }
            };
            let downloads = match downloads::Watch::listen(&web, id, events.clone()) {
                Ok(watch) => watch,
                Err(e) => {
                    let _ = events.try_send(WebEvent::Failed(
                        id,
                        format!("Couldn’t initialize the download dialog. {e}"),
                    ));
                    return;
                }
            };
            let handlers = install_browser_handlers(&web, id, events.clone());
            let mut search: Option<find::Search> = None;
            let sound = find::Audio::listen(&web, id, events.clone());
            let favicon = native::listen_icon(&web, id, events.clone());
            if let Err(err) = web.load_url(&url) {
                let _ = events.try_send(WebEvent::Failed(id, err.to_string()));
                return;
            }
            tid.store(unsafe { GetCurrentThreadId() }, Ordering::Release);
            'pump: loop {
                downloads.prune();
                while let Ok(op) = rx.try_recv() {
                    let result = match op {
                        Op::Download(id, action) => {
                            downloads.choose(id, action);
                            Ok(())
                        }
                        Op::Search(generation, term, case) => {
                            drop(search.take());
                            match find::Search::new(
                                &web,
                                id,
                                generation,
                                term,
                                case,
                                events.clone(),
                            ) {
                                Ok(active) => search = Some(active),
                                Err(_) => {
                                    let _ =
                                        events.try_send(WebEvent::Matches(id, generation, Err(())));
                                }
                            }
                            Ok(())
                        }
                        Op::StopSearch => {
                            drop(search.take());
                            Ok(())
                        }
                        Op::Step(previous) => {
                            if let Some(search) = &search {
                                search.step(previous)
                            }
                            Ok(())
                        }
                        Op::Mute(muted) => {
                            if !sound
                                .as_ref()
                                .is_some_and(|a| a.set(muted, &web, id, &events))
                            {
                                let _ = events.try_send(WebEvent::AudioFailed(id));
                            }
                            Ok(())
                        }
                        Op::Bounds(b) => web.set_bounds(rect(b)),
                        Op::Visible(show) => web.set_visible(show),
                        Op::Go(url) => web.load_url(&url),
                        Op::Zoom(z) => web.zoom(z),
                        Op::Select(token) => {
                            let script = selection::selector(&token);
                            #[cfg(debug_assertions)]
                            let script = if std::env::args().any(|a| a == "--qa-check")
                                && web.url().is_ok_and(|u| host(&u) == "127.0.0.1")
                            {
                                selection::exercise_local_fixture(&script)
                            } else {
                                script
                            };
                            web.evaluate_script(&script)
                        }
                        Op::Deselect(token) => {
                            web.evaluate_script(&selection::cancel_selection(&token))
                        }
                        Op::SelectionResult(token) => {
                            let tx = events.clone();
                            web.evaluate_script_with_callback(
                                &selection::selection_status(&token),
                                move |data| {
                                    if data != "null" {
                                        let _ = tx.try_send(WebEvent::Selection(
                                            id,
                                            token.clone(),
                                            data,
                                        ));
                                    }
                                },
                            )
                        }
                        Op::Capture(token) => {
                            if let Err(e) = native::capture(&web, id, token.clone(), events.clone())
                            {
                                let _ = events.try_send(WebEvent::PageImage(
                                    id,
                                    token,
                                    Err(e.to_string()),
                                ));
                            }
                            Ok(())
                        }
                        Op::ReadText => {
                            let tx = events.clone();
                            web.evaluate_script_with_callback(
                                "(function(){try{return (document.body&&document.body.innerText||'').slice(0,16000)}catch(e){return ''}})()",
                                move |data| {
                                    let _ = tx.try_send(WebEvent::PageText(id, data));
                                },
                            )
                        }
                        Op::Reload => web.reload(),
                        Op::FocusParent => web.focus_parent(),
                        Op::Back => web.go_back(),
                        Op::Forward => web.go_forward(),
                        Op::Close => break 'pump,
                    };
                    let _ = result;
                }
                let mut msg = MSG::default();
                unsafe {
                    if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                        break;
                    }
                    if !msg.hwnd.is_invalid() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            drop(search);
            drop(sound);
            drop(downloads);
            tid.store(0, Ordering::Release);
            use wry::WebViewExtWindows as _;
            if let Some(token) = favicon {
                native::stop_icon(&web, token)
            }
            unsafe {
                if let Some(token) = handlers.0 {
                    let _ = web.controller().remove_AcceleratorKeyPressed(token);
                }
                if let Some(token) = handlers.1 {
                    let _ = web.webview().remove_HistoryChanged(token);
                }
            }
        });
        Self { tx, thread }
    }
}

// Only accelerators delivered by this tab's WebView2 controller are handled.
// Ordinary typed characters and page contents stay in the web view.
fn install_browser_handlers(
    web: &wry::WebView,
    id: u64,
    events: Sender<WebEvent>,
) -> (Option<i64>, Option<i64>) {
    use webview2_com::{
        AcceleratorKeyPressedEventHandler, HistoryChangedEventHandler,
        Microsoft::Web::WebView2::Win32::*,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
    use wry::WebViewExtWindows as _;
    let mut token = 0;
    let keys = events.clone();
    unsafe {
        let accelerator = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, arg| {
            if let Some(event) = arg {
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                event.KeyEventKind(&mut kind)?;
                let mut code = 0;
                event.VirtualKey(&mut code)?;
                if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP && code == 0x20 {
                    let _ = keys.try_send(WebEvent::SpaceReleased(id));
                }
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN {
                    return Ok(());
                }
                if let Some(key) = shortcut(
                    code,
                    GetKeyState(VK_CONTROL.0 as i32) < 0,
                    GetKeyState(VK_SHIFT.0 as i32) < 0,
                    GetKeyState(VK_MENU.0 as i32) < 0,
                ) {
                    let mut physical = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                    event.PhysicalKeyStatus(&mut physical)?;
                    event.SetHandled(true)?;
                    if !physical.WasKeyDown.as_bool() {
                        let _ = keys.try_send(WebEvent::Shortcut(id, key));
                    }
                }
            }
            Ok(())
        }));
        let first = web
            .controller()
            .add_AcceleratorKeyPressed(&accelerator, &mut token)
            .ok()
            .map(|_| token);
        let history = HistoryChangedEventHandler::create(Box::new(move |source, _| {
            if let Some(view) = source {
                let mut back = windows::core::BOOL::default();
                let mut forward = windows::core::BOOL::default();
                view.CanGoBack(&mut back)?;
                view.CanGoForward(&mut forward)?;
                let mut ptr = windows::core::PWSTR::null();
                if view.Source(&mut ptr).is_ok() {
                    let url = webview2_com::take_pwstr(ptr);
                    if allowed(&url) {
                        let _ = events.try_send(WebEvent::Source(id, url));
                    }
                }
                let _ = events.try_send(WebEvent::History(id, back.as_bool(), forward.as_bool()));
            }
            Ok(())
        }));
        let second = web
            .webview()
            .add_HistoryChanged(&history, &mut token)
            .ok()
            .map(|_| token);
        (first, second)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_app_accelerators_leave_the_page() {
        assert_eq!(
            shortcut(0x4c, true, false, false),
            Some(BrowserKey::Location)
        );
        assert_eq!(shortcut(0x57, true, false, false), Some(BrowserKey::Close));
        assert_eq!(shortcut(0x54, true, true, false), Some(BrowserKey::Reopen));
        assert_eq!(shortcut(0x43, true, false, false), None);
        assert_eq!(
            shortcut(0x46, true, true, false),
            Some(BrowserKey::FullView)
        );
        assert_eq!(
            shortcut(0x42, true, true, false),
            Some(BrowserKey::CycleLayout)
        );
        assert_eq!(
            shortcut(0x4c, false, false, true),
            Some(BrowserKey::FocusChat)
        );
        for code in 0..256 {
            assert_eq!(shortcut(code, false, false, false), None)
        }
    }
}
