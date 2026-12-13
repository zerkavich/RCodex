//! WebView2's native in-page search and audio controls. Event callbacks retain
//! only the tab ID, request counter, and a typed channel to GPUI.
use super::*;
use webview2_com::{
    FindActiveMatchIndexChangedEventHandler, FindMatchCountChangedEventHandler,
    FindStartCompletedHandler, IsDocumentPlayingAudioChangedEventHandler,
    IsMutedChangedEventHandler, Microsoft::Web::WebView2::Win32::*,
};
use windows::core::{HSTRING, Interface};
use wry::WebViewExtWindows as _;

fn counts(view: &ICoreWebView2Find, id: u64, generation: u64, tx: &Sender<WebEvent>) {
    let mut count = 0;
    let mut index = -1;
    unsafe {
        if view.MatchCount(&mut count).is_err() || view.ActiveMatchIndex(&mut index).is_err() {
            return;
        }
    }
    // WebView2 reports 1 for the first match and -1 for no active match.
    let _ = tx.try_send(WebEvent::Matches(
        id,
        generation,
        Ok((index.max(0) as usize, count.max(0) as usize)),
    ));
}
pub(super) struct Search {
    view: ICoreWebView2Find,
    active: Option<i64>,
    total: Option<i64>,
}
impl Drop for Search {
    fn drop(&mut self) {
        unsafe {
            if let Some(token) = self.active.take() {
                let _ = self.view.remove_ActiveMatchIndexChanged(token);
            }
            if let Some(token) = self.total.take() {
                let _ = self.view.remove_MatchCountChanged(token);
            }
            let _ = self.view.Stop();
        }
    }
}
impl Search {
    pub fn new(
        web: &wry::WebView,
        id: u64,
        generation: u64,
        term: String,
        case: bool,
        events: Sender<WebEvent>,
    ) -> windows::core::Result<Self> {
        unsafe {
            let view = web.webview().cast::<ICoreWebView2_28>()?.Find()?;
            let options = web
                .environment()
                .cast::<ICoreWebView2Environment15>()?
                .CreateFindOptions()?;
            options.SetFindTerm(&HSTRING::from(term))?;
            options.SetIsCaseSensitive(case)?;
            options.SetShouldHighlightAllMatches(true)?;
            options.SetShouldMatchWord(false)?;
            options.SetSuppressDefaultFindDialog(true)?;
            let mut search = Self {
                view,
                active: None,
                total: None,
            };
            let changes = events.clone();
            let active =
                FindActiveMatchIndexChangedEventHandler::create(Box::new(move |source, _| {
                    if let Some(find) = source {
                        counts(&find, id, generation, &changes)
                    }
                    Ok(())
                }));
            let totals = events.clone();
            let total = FindMatchCountChangedEventHandler::create(Box::new(move |source, _| {
                if let Some(find) = source {
                    counts(&find, id, generation, &totals)
                }
                Ok(())
            }));
            let mut token = 0;
            search
                .view
                .add_ActiveMatchIndexChanged(&active, &mut token)?;
            search.active = Some(token);
            search.view.add_MatchCountChanged(&total, &mut token)?;
            search.total = Some(token);
            let query = search.view.clone();
            let done = FindStartCompletedHandler::create(Box::new(move |result| {
                if result.is_ok() {
                    counts(&query, id, generation, &events)
                } else {
                    let _ = events.try_send(WebEvent::Matches(id, generation, Err(())));
                }
                Ok(())
            }));
            search.view.Start(&options, &done)?;
            Ok(search)
        }
    }
    pub fn step(&self, previous: bool) {
        unsafe {
            let _ = if previous {
                self.view.FindPrevious()
            } else {
                self.view.FindNext()
            };
        }
    }
}
fn sound(web: &ICoreWebView2, id: u64, events: &Sender<WebEvent>) {
    unsafe {
        if let Ok(view) = web.cast::<ICoreWebView2_8>() {
            let mut muted = windows::core::BOOL::default();
            let mut playing = muted;
            if view.IsMuted(&mut muted).is_ok() && view.IsDocumentPlayingAudio(&mut playing).is_ok()
            {
                let _ = events.try_send(WebEvent::Audio(id, muted.as_bool(), playing.as_bool()));
            }
        }
    }
}
pub(super) struct Audio {
    view: ICoreWebView2_8,
    muted: Option<i64>,
    playing: Option<i64>,
}
impl Audio {
    pub fn listen(web: &wry::WebView, id: u64, events: Sender<WebEvent>) -> Option<Self> {
        unsafe {
            let view = web.webview().cast::<ICoreWebView2_8>().ok()?;
            let changes = events.clone();
            let on_mute = IsMutedChangedEventHandler::create(Box::new(move |v, _| {
                if let Some(web) = v {
                    sound(&web, id, &changes)
                }
                Ok(())
            }));
            let on_play =
                IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |v, _| {
                    if let Some(web) = v {
                        sound(&web, id, &events)
                    }
                    Ok(())
                }));
            let mut token = 0;
            let muted = view
                .add_IsMutedChanged(&on_mute, &mut token)
                .ok()
                .map(|_| token);
            let playing = view
                .add_IsDocumentPlayingAudioChanged(&on_play, &mut token)
                .ok()
                .map(|_| token);
            Some(Self {
                view,
                muted,
                playing,
            })
        }
    }
    pub fn set(&self, muted: bool, web: &wry::WebView, id: u64, events: &Sender<WebEvent>) -> bool {
        if unsafe { self.view.SetIsMuted(muted) }.is_err() {
            return false;
        }
        sound(&web.webview(), id, events);
        true
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        unsafe {
            if let Some(token) = self.muted {
                let _ = self.view.remove_IsMutedChanged(token);
            }
            if let Some(token) = self.playing {
                let _ = self.view.remove_IsDocumentPlayingAudioChanged(token);
            }
        }
    }
}
impl Page {
    pub fn begin_find(&self, request: u64, term: String, case: bool) {
        self.command(Op::Search(request, term, case))
    }
    pub fn end_find(&self) {
        self.command(Op::StopSearch)
    }
    pub fn next_result(&self, previous: bool) {
        self.command(Op::Step(previous))
    }
    pub fn mute(&self, value: bool) {
        self.command(Op::Mute(value))
    }
}
