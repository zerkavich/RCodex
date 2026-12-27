//! Voice input is scoped to one editor. Local dictation never presses Send.
use super::*;
use crate::voice::{Clip, Recording};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
pub(super) struct Dictation {
    pub(super) recording: Option<Recording>,
    pub(super) clip: Option<Clip>,
    pub(super) error: Option<String>,
    stop: Option<Arc<AtomicBool>>,
    generation: u64,
}
impl Drop for Dictation {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.store(true, Ordering::Relaxed)
        }
    }
}
impl Dictation {
    pub(super) fn active(&self) -> bool {
        self.recording.is_some()
            || self.clip.is_some()
            || self.error.is_some()
            || self.stop.is_some()
    }
    pub(super) fn cancel(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.store(true, Ordering::Relaxed)
        }
        self.generation += 1;
        self.clip = None;
        self.recording = None;
        self.error = None
    }
    pub(super) fn pause(&mut self) {
        if let Some(rec) = self.recording.take() {
            match rec.finish() {
                Ok(clip) => self.clip = Some(clip),
                Err(e) => self.error = Some(e.to_string()),
            }
        }
    }
}
impl Desktop {
    pub(super) fn end_dictation(&mut self, w: &mut Win, cx: &mut Cx) {
        self.dictation.cancel();
        self.focus_editor(w, cx);
        cx.notify()
    }
    pub(super) fn dictate(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.dictation.stop.is_some() {
            return;
        }
        if self.dictation.recording.is_some() || self.dictation.clip.is_some() {
            self.transcribe(w, cx);
            return;
        }
        self.return_from_web(w, cx);
        self.complete.close();
        self.menu = None;
        self.dictation.cancel();
        let capture = match Recording::start() {
            Ok(rec) => rec,
            Err(e) => {
                self.dictation.error = Some(e.to_string());
                cx.notify();
                return;
            }
        };
        self.dictation.recording = Some(capture);
        let generation = self.dictation.generation;
        w.focus(&self.focus, cx);
        cx.notify();
        cx.spawn_in(w, async move |weak, ctx| {
            loop {
                ctx.background_executor()
                    .timer(Duration::from_millis(65))
                    .await;
                if !weak
                    .update_in(ctx, |t, w, cx| {
                        if generation != t.dictation.generation {
                            return false;
                        }
                        let Some(v) = t.dictation.recording.as_ref() else {
                            return false;
                        };
                        let current = v.view(0);
                        cx.notify();
                        if let Some(msg) = current.error {
                            t.dictation.recording = None;
                            t.dictation.error = Some(msg);
                            return false;
                        }
                        if current.end {
                            t.transcribe(w, cx);
                            return false;
                        }
                        if t.modal.is_some()
                            || t.panel.is_some() && (t.web_zoom || t.last_bounds.0 < 700.)
                        {
                            t.dictation.pause();
                            return false;
                        }
                        true
                    })
                    .unwrap_or(false)
                {
                    break;
                }
            }
        })
        .detach()
    }
    pub(super) fn voice_key(&mut self, k: &Keystroke, w: &mut Win, cx: &mut Cx) -> bool {
        if self.modal.is_some() || self.menu.is_some() || !self.dictation.active() {
            return false;
        }
        match k.key.as_str() {
            "escape" => self.end_dictation(w, cx),
            "enter"
                if !k.modifiers.shift
                    && (self.focus.is_focused(w) || self.editor.focus_handle(cx).is_focused(w)) =>
            {
                self.transcribe(w, cx)
            }
            "d" if k.modifiers.control && k.modifiers.shift => self.dictate(w, cx),
            _ => return false,
        }
        true
    }
    fn transcribe(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.dictation.stop.is_some() {
            return;
        }
        self.dictation.pause();
        cx.notify();
        let Some(clip) = self.dictation.clip.clone() else {
            return;
        };
        self.dictation.generation += 1;
        let generation = self.dictation.generation;
        let chat = self.session.active.clone();
        let stop = Arc::new(AtomicBool::new(false));
        self.dictation.stop = Some(stop.clone());
        self.dictation.error = None;
        // Keep COM and audio processing on a short-lived local worker.
        let (tx, rx) = async_channel::bounded(1);
        if let Err(e) = std::thread::Builder::new()
            .name("local dictation".into())
            .spawn(move || {
                let result = clip.recognize(stop).map_err(|e| e.to_string());
                let _ = tx.try_send(result);
            })
        {
            self.dictation.stop = None;
            self.dictation.error = Some(e.to_string());
            return;
        }
        cx.spawn_in(w, async move |weak, ctx| {
            let result = rx
                .recv()
                .await
                .unwrap_or_else(|_| Err("The transcription service stopped.".into()));
            let _ = weak.update_in(ctx, |t, w, cx| {
                if generation != t.dictation.generation || chat != t.session.active {
                    return;
                }
                t.dictation.stop = None;
                match result {
                    Ok(text) => {
                        t.dictation.cancel();
                        let chat = t.session.chat_mut();
                        if !chat.draft.text.is_empty()
                            && !chat.draft.text.ends_with(char::is_whitespace)
                        {
                            chat.draft.text.push(' ')
                        }
                        chat.draft.text.push_str(&text);
                        chat.draft_version += 1;
                        t.sync_editor(w, cx);
                        if t.modal.is_none() && t.menu.is_none() {
                            t.focus_editor(w, cx)
                        }
                    }
                    Err(e) => t.dictation.error = Some(e),
                }
                cx.notify()
            });
        })
        .detach()
    }
    fn attach_clip(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.dictation.stop.is_some() {
            return;
        }
        self.dictation.pause();
        cx.notify();
        let Some(clip) = &self.dictation.clip else {
            return;
        };
        match clip.attach() {
            Ok(path) => {
                self.attach(&[path]);
                self.end_dictation(w, cx)
            }
            Err(e) => self.dictation.error = Some(e.to_string()),
        }
    }
    pub(super) fn voice_controls(&self, width: f32, cx: &mut Cx) -> Div {
        let c = self.colors();
        let state = &self.dictation;
        let mut root = col().w_full().flex_shrink_0().gap(px(4.));
        if let Some(msg) = &state.error {
            root = root.child(
                div()
                    .w_full()
                    .px(px(4.))
                    .text_size(px(12.5))
                    .line_height(px(17.))
                    .text_color(rgb(c.bad))
                    .child(msg.clone()),
            )
        }
        let mut controls = row()
            .w_full()
            .h(px(32.))
            .gap(px(6.))
            .text_size(px(13.))
            .flex_shrink_0()
            .child(
                button(
                    "voice-discard",
                    "x",
                    "Cancel dictation  Esc",
                    c,
                    cx,
                    Self::end_dictation,
                )
                .rounded_full(),
            );
        if let Some(capture) = &state.recording {
            let count = (((width - 190.).max(44.) / 4.) as usize).min(220);
            let snapshot = capture.view(count);
            if snapshot.ready {
                let duration = snapshot.length as usize;
                let mut wave = row()
                    .flex_1()
                    .h(px(25.))
                    .gap(px(2.))
                    .min_w_0()
                    .overflow_hidden()
                    .justify_end();
                let pad = count.saturating_sub(snapshot.bars.len());
                for i in 0..count {
                    let sample = if i < pad || self.motion.reduced {
                        0.
                    } else {
                        snapshot.bars[i - pad]
                    };
                    wave = wave.child(
                        div()
                            .w(px(2.))
                            .h(px(2. + sample * 20.))
                            .flex_shrink_0()
                            .bg(rgb(if i < pad { c.muted } else { c.fg }))
                            .rounded_full(),
                    )
                }
                controls = controls
                    .child(div().size(px(6.)).rounded_full().bg(rgb(0xef5d53)))
                    .child(
                        label(format!("{}:{:02}", duration / 60, duration % 60))
                            .text_color(rgb(c.subtle)),
                    )
                    .child(wave)
            } else {
                controls = controls
                    .child(self.spinner(3000, c.muted))
                    .child(label(tr("Starting dictation…")).flex_1())
            }
        } else if state.stop.is_some() {
            controls = controls
                .child(self.spinner(3001, c.subtle))
                .child(label(tr("Transcribing…")).flex_1().text_color(rgb(c.subtle)))
        } else if state.clip.is_some() {
            controls = controls.child(label(tr("Voice clip")).flex_1().text_color(rgb(c.muted)))
        } else {
            controls = controls.child(space())
        }
        if state.stop.is_none() {
            if state.recording.is_some() || state.clip.is_some() {
                controls = controls
                    .child(
                        button(
                            "attach-voice",
                            "paperclip",
                            "Attach audio instead",
                            c,
                            cx,
                            Self::attach_clip,
                        )
                        .rounded_full(),
                    )
                    .child(
                        tile("transcribe", cx, Self::transcribe)
                            .justify_center()
                            .size(px(29.))
                            .rounded_full()
                            .bg(rgb(c.fg))
                            .hover(|s| s.opacity(0.86))
                            .child(icon(
                                if state.error.is_some() {
                                    "refresh-cw"
                                } else {
                                    "check"
                                },
                                16.,
                                c.bg,
                            ))
                            .tooltip_show_delay(std::time::Duration::from_millis(200))
.tooltip(move |w, cx| fast_tooltip(tr("Transcribe to draft  Enter"), None, c, c.bg == 0xffffff, w, cx)),
                    )
            } else {
                controls = controls
                    .child(pill("retry-audio", tr("Retry"), true, c, cx, Self::dictate).h(px(28.)))
            }
        }
        root.child(controls)
    }
}
