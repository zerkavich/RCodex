//! User-controlled, local notifications. Events carry no copied message text.
use super::*;
use crate::{
    desktop::taskbar::{self, TaskbarState, TrayCommand},
    model::alerts::{Alert, Kind},
};
use std::{collections::VecDeque, io::Read, time::Instant};

#[derive(Default)]
pub(super) struct Inbox {
    notices: VecDeque<Alert>,
    pending_replies: VecDeque<(String, String)>,
    unread: Vec<Alert>,
    timer: u64,
    armed: bool,
    motion: animation::ToastMotion,
    foreground_chat: Option<String>,
    flashing: bool,
    failed_badge: bool,
    completed_badge: bool,
    taskbar: taskbar::Controller,
    last_signal: Option<Instant>,
    warning: Option<String>,
}
impl Inbox {
    fn record_unread(&mut self, event: &Alert, viewed: bool) {
        if !viewed
            && !event.kind.request()
            && !self
                .unread
                .iter()
                .any(|e| e.slot == event.slot && e.token == event.token)
        {
            self.unread.push(event.clone());
        }
    }
    fn mark_read(&mut self, slot: &str) {
        self.unread.retain(|e| e.slot != slot);
    }
    fn finish_timer(&mut self, stamp: u64, can_dismiss: bool) {
        if stamp != self.timer {
            return;
        }
        self.pause();
        if can_dismiss {
            self.notices.pop_front();
        }
    }
    fn pause(&mut self) {
        self.timer = self.timer.wrapping_add(1);
        self.armed = false;
        self.motion = Default::default();
    }
    fn push(&mut self, event: Alert) {
        self.pause();
        self.notices.retain(|n| event.slot != n.slot);
        self.notices.push_front(event);
        self.notices.truncate(10)
    }
    fn sync(&mut self, session: &Session) {
        self.unread.retain(|e| {
            session
                .chats
                .values()
                .any(|c| c.draft_id == e.slot && !c.info.archived && c.temporary.is_none())
        });
        let front = self.notices.front().cloned();
        self.notices
            .retain(|e| session.chats.values().any(|c| e.belongs_to(c)));
        if self.notices.front() != front.as_ref() {
            self.pause()
        }
    }
}

fn check_wave(path: &Path) -> Result<(), &'static str> {
    use std::path::{Component, Prefix};
    let valid_path = matches!(path.components().next(),Some(Component::Prefix(p))if matches!(p.kind(),Prefix::Disk(_)));
    if !valid_path
        || !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("wav"))
    {
        return Err("Choose a local WAV file.");
    }
    let mut file = std::fs::File::open(path).map_err(|_| "The selected sound is unavailable.")?;
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 4 * 1024 * 1024)
    {
        return Err("Choose a WAV file under 4 MB.");
    }
    let mut prefix = [0u8; 12];
    if file.read_exact(&mut prefix).is_err() || &prefix[..4] != b"RIFF" || &prefix[8..] != b"WAVE" {
        return Err("Choose a valid WAV sound.");
    }
    Ok(())
}

#[cfg(windows)]
mod win_flash {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    const FLASHW_STOP: u32 = 0;
    const FLASHW_ALL: u32 = 0x0000_0003;
    const FLASHW_TIMERNOFG: u32 = 0x0000_000C;
    const MB_ICONASTERISK: u32 = 0x0000_0040;

    #[repr(C)]
    struct FlashWInfo {
        cb_size: u32,
        hwnd: isize,
        dw_flags: u32,
        u_count: u32,
        dw_timeout: u32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn FlashWindowEx(pfwi: *const FlashWInfo) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn GetForegroundWindow() -> isize;
        fn MessageBeep(u_type: u32) -> i32;
    }

    pub(super) fn hwnd_of(w: &impl HasWindowHandle) -> Option<isize> {
        match w.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(win) => Some(win.hwnd.get()),
            _ => None,
        }
    }

    pub(super) fn is_visible_and_focused(w: &impl HasWindowHandle) -> bool {
        hwnd_of(w).is_some_and(|hwnd| unsafe {
            IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 && GetForegroundWindow() == hwnd
        })
    }

    pub(super) fn flash(w: &impl HasWindowHandle, active: bool) {
        let Some(hwnd) = hwnd_of(w) else {
            return;
        };
        let info = FlashWInfo {
            cb_size: std::mem::size_of::<FlashWInfo>() as u32,
            hwnd,
            dw_flags: if active {
                FLASHW_ALL | FLASHW_TIMERNOFG
            } else {
                FLASHW_STOP
            },
            u_count: 0,
            dw_timeout: 0,
        };
        unsafe {
            let _ = FlashWindowEx(&info);
        }
    }

    pub(super) fn beep() {
        unsafe {
            let _ = MessageBeep(MB_ICONASTERISK);
        }
    }
}

#[cfg(not(windows))]
mod win_flash {
    pub(super) fn hwnd_of(_: &impl raw_window_handle::HasWindowHandle) -> Option<isize> {
        None
    }
    pub(super) fn is_visible_and_focused(_: &impl raw_window_handle::HasWindowHandle) -> bool {
        true
    }
    pub(super) fn flash(_: &impl raw_window_handle::HasWindowHandle, _: bool) {}
    pub(super) fn beep() {}
}

fn notification_foreground(w: &Win) -> bool {
    w.is_window_active() && win_flash::is_visible_and_focused(w)
}

fn alerts_suppressed() -> bool {
    cfg!(test) || (cfg!(debug_assertions) && std::env::args().any(|a| a == "--qa"))
}

fn cached_sound() -> std::io::Result<std::path::PathBuf> {
    let path = Path::new(crate::transport::DATA)
        .join("notifications")
        .join("codex-notification.wav");
    const WAV: &[u8] = include_bytes!("../../assets/codex-notification.wav");
    std::fs::create_dir_all(path.parent().unwrap())?;
    if std::fs::read(&path).ok().as_deref() != Some(WAV) {
        std::fs::write(&path, WAV)?;
    }
    Ok(path)
}

fn play(file: &str) -> Result<(), &'static str> {
    use windows::{
        Win32::Media::Audio::{
            PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT, SND_NOSTOP, SND_SYSTEM,
        },
        core::HSTRING,
    };
    #[cfg(debug_assertions)]
    if std::env::args().any(|a| a == "--qa") {
        return Ok(());
    }
    let cached;
    let sound = if file.is_empty() {
        cached = cached_sound().map_err(|_| "The notification sound is unavailable.")?;
        cached
            .to_str()
            .ok_or("The notification sound path is invalid.")?
    } else {
        check_wave(Path::new(file))?;
        file
    };
    // PlaySound copies the name when opening a file or a registered system alias.
    let ok = unsafe {
        PlaySoundW(
            &HSTRING::from(sound),
            None,
            SND_ASYNC | SND_SYSTEM | SND_NODEFAULT | SND_NOSTOP | SND_FILENAME,
        )
    }
    .as_bool();
    if ok {
        Ok(())
    } else {
        Err("Windows couldn’t play this sound.")
    }
}

impl Desktop {
    pub(super) fn collect_notifications(&mut self, w: &Win) {
        self.alerts.sync(&self.session);
        let foreground = notification_foreground(w);
        let mut added = false;
        let mut should_flash = false;

        while let Some(event) = self.session.alerts.pop() {
            let Some((key, chat)) = self.session.chats.iter().find(|(_, c)| event.belongs_to(c))
            else {
                continue;
            };
            if chat.temporary.is_none() && !chat.info.archived {
                self.alerts
                    .record_unread(&event, foreground && key == &self.session.active);
            }
            if !event.kind.enabled(&self.prefs().alerts, foreground) {
                continue;
            }
            if event.kind.request()
                && foreground
                && key == &self.session.active
                && self.modal.is_none()
                && self.menu.is_none()
                && !(self.panel.is_some() && (self.web_zoom || self.last_bounds.0 < 700.))
            {
                continue;
            }
            if event.kind == Kind::Failed && !foreground {
                self.alerts.failed_badge = true;
            }
            if event.kind == Kind::Complete && !foreground {
                self.alerts.completed_badge = true;
            }
            if matches!(event.kind, Kind::Failed | Kind::Approval | Kind::Question) {
                should_flash = true;
            }
            if !foreground {
                let raw_title = if !chat.info.title.trim().is_empty() && chat.temporary.is_none() {
                    chat.info.title.trim().to_owned()
                } else {
                    "RCodex".to_owned()
                };
                let (body, state) = match event.kind {
                    Kind::Complete => {
                        let summary = chat
                            .messages
                            .iter()
                            .rev()
                            .find(|m| {
                                m.role == crate::model::Role::Agent
                                    && m.turn_id() == event.token.as_str()
                                    && !m.text.trim().is_empty()
                            })
                            .map(|m| {
                                let clean: String = m
                                    .text
                                    .lines()
                                    .map(str::trim)
                                    .filter(|l| !l.is_empty())
                                    .collect::<Vec<_>>()
                                    .join(" ");
                                clean.chars().take(160).collect::<String>()
                            })
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| tr(event.kind.label()).to_owned());
                        (summary, TaskbarState::Completed)
                    }
                    Kind::Failed => {
                        let msg = chat
                            .notice
                            .as_deref()
                            .unwrap_or("Произошла ошибка при выполнении хода.")
                            .chars()
                            .take(160)
                            .collect();
                        (msg, TaskbarState::Failed)
                    }
                    Kind::Approval => (
                        "Требуется подтверждение действия.".to_owned(),
                        TaskbarState::NeedsAttention,
                    ),
                    Kind::Question => (
                        "Агент задал вопрос — требуется ответ.".to_owned(),
                        TaskbarState::NeedsAttention,
                    ),
                };
                if !alerts_suppressed() {
                    self.alerts
                        .taskbar
                        .show_toast(&raw_title, &body, Some(key.clone()), state);
                }
            }
            self.alerts.push(event);
            added = true
        }
        if added
            && self
                .alerts
                .last_signal
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(2))
        {
            self.alerts.last_signal = Some(Instant::now());
            let (taskbar, sound, sound_file) = {
                let prefs = &self.prefs().alerts;
                (prefs.taskbar, prefs.sound, prefs.sound_file.clone())
            };
            if taskbar && should_flash && !foreground && !alerts_suppressed() {
                win_flash::flash(w, true);
                self.alerts.flashing = true;
            }
            if sound {
                let err = play(&sound_file).err();
                if err.is_some() && !alerts_suppressed() {
                    win_flash::beep();
                }
                self.alerts.warning = err.map(str::to_owned);
            }
        }
    }
    fn taskbar_state(&self, foreground: bool, unread_count: usize) -> TaskbarState {
        let needs_attention = self.session.chats.values().any(|c| !c.requests.is_empty())
            || self.alerts.notices.iter().any(|n| n.kind.request());
        if needs_attention {
            return TaskbarState::NeedsAttention;
        }
        if self.alerts.failed_badge
            || (!foreground && self.alerts.notices.iter().any(|n| n.kind == Kind::Failed))
        {
            return TaskbarState::Failed;
        }
        if unread_count > 0 {
            return TaskbarState::Unread(unread_count.min(10) as u8);
        }
        if self.session.chats.values().any(Chat::busy) {
            return TaskbarState::Working;
        }
        if !foreground && self.alerts.completed_badge {
            return TaskbarState::Completed;
        }
        TaskbarState::Idle
    }
    pub(super) fn hide_window_to_tray(&mut self, w: &Win, cx: &App) {
        self.remember_selection();
        if self.prefs().remember_window
            && let Some(captured) = crate::placement::Placement::capture(w, cx)
        {
            self.session.prefs.placement = Some(captured);
            self.session.save();
        }
        if let Some(hwnd) = win_flash::hwnd_of(w) {
            self.alerts.taskbar.hide_to_tray(hwnd);
            self.alerts.foreground_chat = None;
            self.alerts.pause();
            self.toast_motion.shown = None;
        }
    }
    fn unread_items(&self) -> Vec<taskbar::TrayChatItem> {
        let project_label = |cwd: &str| -> String {
            Path::new(cwd)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_owned()
        };
        let mut unread = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for event in &self.alerts.unread {
            if let Some((key, chat)) = self
                .session
                .chats
                .iter()
                .find(|(_, c)| c.draft_id == event.slot)
                && chat.temporary.is_none()
                && !chat.info.archived
                && seen.insert(key.clone())
            {
                unread.push(taskbar::TrayChatItem {
                    key: key.clone(),
                    title: chat.info.title.clone(),
                    subtitle: project_label(&chat.info.cwd),
                });
            }
        }
        unread
    }
    fn tray_menu_state(&self) -> taskbar::TrayMenuState {
        let project_label = |cwd: &str| -> String {
            Path::new(cwd)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_owned()
        };
        let unread = self.unread_items();
        let seen_unread: std::collections::HashSet<String> =
            unread.iter().map(|i| i.key.clone()).collect();
        let mut recent = Vec::new();
        let mut sorted: Vec<_> = self
            .session
            .threads
            .iter()
            .filter(|t| !t.archived && !seen_unread.contains(&t.id))
            .collect();
        sorted.sort_by_key(|t| std::cmp::Reverse(t.updated));
        for t in sorted {
            recent.push(taskbar::TrayChatItem {
                key: t.id.clone(),
                title: t.title.clone(),
                subtitle: project_label(&t.cwd),
            });
        }
        taskbar::TrayMenuState { unread, recent }
    }
    pub(super) fn handle_tray_command(&mut self, cmd: TrayCommand, w: &mut Win, cx: &mut Cx) {
        if alerts_suppressed() {
            return;
        }
        let Some(hwnd) = win_flash::hwnd_of(w) else {
            return;
        };
        match cmd {
            TrayCommand::Open => {
                self.alerts.taskbar.restore_window(hwnd);
                cx.notify();
            }
            TrayCommand::Activate(folder) => {
                self.alerts.taskbar.restore_window(hwnd);
                self.motion.drawer_open = false;
                if let Some(dir) = folder.filter(|p| Path::new(p).is_dir()) {
                    self.new_chat(dir, w, cx);
                } else {
                    self.focus_editor(w, cx);
                }
                cx.activate(true);
                cx.notify();
            }
            TrayCommand::ToggleHotkey => {
                if self.alerts.taskbar.is_window_focused(hwnd) {
                    if self.prefs().minimize_to_tray {
                        self.hide_window_to_tray(w, cx);
                    } else {
                        w.minimize_window();
                    }
                } else {
                    self.alerts.taskbar.restore_window(hwnd);
                    self.focus_editor(w, cx);
                    cx.activate(true);
                }
                cx.notify();
            }
            TrayCommand::OpenChat(key) => {
                self.alerts.taskbar.restore_window(hwnd);
                self.motion.drawer_open = false;
                if self.session.active != key {
                    self.switch(key, w, cx);
                } else {
                    self.arm_notifications(w, cx);
                    self.sync_editor(w, cx);
                }
                cx.notify();
            }
            TrayCommand::Reply(key, text) => {
                self.handle_tray_command(TrayCommand::OpenChat(key.clone()), w, cx);
                if self.session.active == key {
                    self.alerts.pending_replies.push_back((key, text));
                    self.dispatch_toast_reply(w, cx);
                } else {
                    self.session.banner = Some("Не удалось открыть чат для ответа на уведомление.".into());
                }
                cx.notify();
            }
            TrayCommand::NewChat => {
                self.alerts.taskbar.restore_window(hwnd);
                self.new_chat(String::new(), w, cx);
                cx.notify();
            }
            TrayCommand::Exit => {
                if self.git.busy {
                    self.alerts.taskbar.restore_window(hwnd);
                    self.session.banner = Some("Wait for Git to finish before closing.".into());
                    cx.notify();
                } else if self.files.saving() {
                    self.alerts.taskbar.restore_window(hwnd);
                    self.session.banner =
                        Some("A file is being saved. Wait for it to finish before closing.".into());
                    cx.notify();
                } else {
                    self.alerts.taskbar.remove_tray();
                    self.force_close = true;
                    self.save_before_close(w, cx);
                    w.remove_window();
                }
            }
        }
    }

    pub(super) fn dispatch_toast_reply(&mut self, w: &mut Win, cx: &mut Cx) {
        let Some((key, _)) = self.alerts.pending_replies.front() else {
            return;
        };
        if !self.session.ready || self.dictation.active() {
            return;
        }
        let Some(chat) = self.session.chats.get(key) else {
            self.alerts.pending_replies.pop_front();
            self.session.banner = Some("Не удалось открыть чат для ответа на уведомление.".into());
            cx.notify();
            return;
        };
        if chat.loading || chat.sending.is_some() || chat.queue.pending || chat.queue.dispatching {
            return;
        }
        let key = key.clone();
        if self.session.active != key {
            self.switch(key.clone(), w, cx);
        }
        if self.session.active != key || self.chat().loading {
            return;
        }
        let (_, text) = self.alerts.pending_replies.pop_front().unwrap();
        self.send_toast_reply(text, w, cx);
    }
    pub(super) fn sync_taskbar_and_tray(&mut self, w: &mut Win, cx: &mut Cx) {
        if alerts_suppressed() {
            return;
        }
        let Some(hwnd) = win_flash::hwnd_of(w) else {
            return;
        };
        let foreground = notification_foreground(w);
        if foreground {
            self.alerts.mark_read(&self.session.chat().draft_id);
            self.alerts.failed_badge = false;
            self.alerts.completed_badge = false;
        }
        let menu_state = self.tray_menu_state();
        let state = self.taskbar_state(foreground, self.alerts.unread.len());
        let tray_enabled = self.prefs().minimize_to_tray;
        let hotkey_enabled = self.prefs().hotkey_enabled;
        let hotkey = self.prefs().hotkey.clone();
        let launch_opts = taskbar::take_launch_options();
        let start_minimized = launch_opts.as_ref().is_some_and(|(m, _)| *m);
        let launch_folder = launch_opts.and_then(|(_, f)| f);
        self.alerts.taskbar.set_menu_state(menu_state);
        self.alerts
            .taskbar
            .sync(hwnd, state, tray_enabled || start_minimized);
        self.alerts.taskbar.sync_hotkey(hotkey_enabled, &hotkey);
        if start_minimized {
            self.alerts.taskbar.hide_to_tray(hwnd);
            self.alerts.foreground_chat = None;
            self.alerts.pause();
        }
        if let Some(dir) = launch_folder.filter(|p| Path::new(p).is_dir()) {
            self.new_chat(dir, w, cx);
        }
        for cmd in self.alerts.taskbar.drain_commands() {
            self.handle_tray_command(cmd, w, cx);
        }
    }
    fn notification_surface_open(&self) -> bool {
        self.modal.is_none() && self.menu.is_none() && !self.motion.drawer_open
    }

    pub(super) fn arm_notifications(&mut self, w: &mut Win, cx: &mut Cx) {
        let foreground = notification_foreground(w);
        let surface_open = foreground && self.notification_surface_open();
        self.update_success_toast(surface_open && self.alerts.notices.is_empty(), cx);
        if foreground {
            if self.alerts.foreground_chat.as_deref() != Some(self.session.active.as_str()) {
                self.alerts.foreground_chat = Some(self.session.active.clone());
                if !alerts_suppressed() {
                    self.alerts.taskbar.dismiss_completion(&self.session.active);
                }
                self.sync_taskbar_and_tray(w, cx);
            }
            if self.alerts.flashing && !alerts_suppressed() {
                win_flash::flash(w, false);
                self.alerts.flashing = false;
            }
            self.alerts.failed_badge = false;
            self.alerts.completed_badge = false;
        } else {
            self.alerts.foreground_chat = None;
        }
        if !surface_open {
            if self.alerts.armed {
                self.alerts.pause()
            }
            return;
        }
        if self.alerts.armed || self.alerts.notices.is_empty() {
            return;
        }
        self.alerts.armed = true;
        self.alerts.motion.shown = Some(Instant::now());
        let stamp = self.alerts.timer;
        let generation = self.session_generation;
        let account = self.session.account_epoch;
        cx.spawn_in(w, async move |weak, ctx| {
            ctx.background_executor()
                .timer(Duration::from_secs(3))
                .await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                if stamp == t.alerts.timer
                    && generation == t.session_generation
                    && account == t.session.account_epoch
                {
                    if notification_foreground(w) && t.notification_surface_open() {
                        t.close_notice(stamp, false, w, cx);
                    } else {
                        t.alerts.finish_timer(stamp, false);
                        t.arm_notifications(w, cx);
                    }
                }
            });
        })
        .detach();
        cx.notify()
    }
    pub(super) fn notice_moving(&self, now: Instant) -> bool {
        self.alerts.motion.moving(now)
    }

    fn close_notice(&mut self, stamp: u64, open: bool, w: &mut Win, cx: &mut Cx) {
        if stamp != self.alerts.timer || self.alerts.motion.closing() {
            return;
        }
        if self.prefs().reduce_motion {
            self.open_notice(stamp, open, w, cx);
            return;
        }
        self.alerts.motion.close(Instant::now(), false);
        let scope = (self.session_generation, self.session.account_epoch);
        cx.notify();
        cx.spawn_in(w, async move |weak, ctx| {
            ctx.background_executor()
                .timer(animation::ToastMotion::DURATION)
                .await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                if scope == (t.session_generation, t.session.account_epoch) {
                    t.open_notice(stamp, open, w, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn open_notice(&mut self, stamp: u64, open: bool, w: &mut Win, cx: &mut Cx) {
        if stamp != self.alerts.timer {
            return;
        }
        let Some(event) = self.alerts.notices.pop_front() else {
            return;
        };
        self.alerts.pause();
        if open && let Some((key, _)) = self.session.chats.iter().find(|(_, c)| event.belongs_to(c)) {
            let key = key.clone();
            if self.panel.is_some() && (self.web_zoom || self.last_bounds.0 < 700.) {
                self.close_panel(w, cx)
            }
            self.motion.drawer_open = false;
            if self.session.active != key {
                self.switch(key, w, cx);
            } else {
                self.sync_editor(w, cx);
            }
        }
        self.arm_notifications(w, cx);
        cx.notify()
    }
    pub(super) fn alert_view(&self, width: f32, cx: &mut Cx) -> Option<Div> {
        let event = self.alerts.notices.front()?;
        let chat = self.session.chats.values().find(|c| event.belongs_to(c))?;
        let c = self.colors();
        let stamp = self.alerts.timer;
        let p = self.alerts.motion.progress(Instant::now(), self.motion.reduced);
        let (glyph, accent) = match event.kind {
            Kind::Complete => ("circle-check", c.good),
            Kind::Failed => ("circle-alert", c.bad),
            Kind::Approval => ("shield", c.purple),
            Kind::Question => ("circle-question-mark", c.subtle),
        };
        let show_title =
            self.prefs().alerts.titles && !chat.info.title.is_empty() && chat.temporary.is_none();
        let title = if show_title {
            chat.info.title.clone()
        } else {
            "Open chat".to_string()
        };
        let count = self.alerts.notices.len().saturating_sub(1);
        let open = tile("open-alert", cx, move |t, w, cx| {
            t.close_notice(stamp, true, w, cx)
        })
        .flex_1()
        .min_w_0()
        .gap(px(10.))
        .h_full()
        .px(px(10.))
        .rounded(px(11.))
        .hover(move |s| s.bg(rgb(c.hover)))
        .child(icon(glyph, 17., accent))
        .child(
            col()
                .flex_1()
                .gap(px(1.))
                .child(
                    label(tr(event.kind.label()))
                        .line_height(px(18.))
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(
                    label(title)
                        .line_height(px(17.))
                        .text_size(px(12.))
                        .text_color(rgb(c.muted)),
                ),
        )
        .when(count > 0, |s| {
            s.child(
                label(format!("+{count}"))
                    .text_color(rgb(c.muted))
                    .text_size(px(12.)),
            )
        });
        let note = row()
            .id("alert")
            .occlude()
            .w(px((width - 18.).min(348.)))
            .h(px(60.))
            .p(px(4.))
            .pr(px(10.))
            .gap(px(4.))
            .rounded(px(16.))
            .bg(rgb(c.pop))
            .border_1()
            .border_color(rgb(c.border))
            .shadow_md()
            .child(open)
            .child(
                button("dismiss-alert", "x", "Dismiss", c, cx, move |t, w, cx| {
                    t.close_notice(stamp, false, w, cx)
                })
                .size(px(22.)),
            );
        Some(
            row()
                .absolute()
                .top(px(92. - 10. * (1. - p)))
                .opacity(p)
                .w(px(width))
                .justify_center()
                .child(note),
        )
    }
    fn choose_sound(&mut self, w: &mut Win, cx: &mut Cx) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose notification sound".into()),
        });
        cx.spawn_in(w, async move |weak, ctx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(file) = paths.first()
            {
                let _ = weak.update_in(ctx, |t, _, cx| {
                    let result = check_wave(file);
                    t.alerts.warning = result.err().map(str::to_owned);
                    if result.is_ok() {
                        t.session.prefs.alerts.sound_file = file.to_string_lossy().into_owned();
                        t.session.save()
                    }
                    cx.notify()
                });
            }
        })
        .detach();
    }
    pub(super) fn notifications_view(&self, width: f32, c: Colors, cx: &mut Cx) -> Div {
        use settings::{category, record, toggle};
        let p = &self.prefs().alerts;
        let mut out = col()
            .flex_shrink_0()
            .w_full()
            .child(category(tr("Notifications"), c))
            .child(
                record(
                    tr("Turn completion notifications"),
                    "Show a notification when Codex finishes a turn.",
                    c,
                )
                .child(pill(
                    "notify-complete",
                    p.completion.label(),
                    false,
                    c,
                    cx,
                    |t, _, _| {
                        t.session.prefs.alerts.completion = t.prefs().alerts.completion.next();
                        t.session.save()
                    },
                )),
            );
        macro_rules! switch {
            ($id:literal,$title:literal,$detail:literal,$field:ident) => {{
                out = out.child(record(tr($title), $detail, c).child(toggle(
                    $id,
                    p.$field,
                    c,
                    cx,
                    |t, _, _| {
                        t.session.prefs.alerts.$field = !t.prefs().alerts.$field;
                        t.session.save()
                    },
                )))
            }};
        }
        switch!(
            "notify-approval",
            "Enable permission notifications",
            "Show alerts when a thread needs your approval.",
            permissions
        );
        switch!(
            "notify-question",
            "Enable question notifications",
            "Show alerts when a thread asks a question.",
            questions
        );
        switch!(
            "notify-taskbar",
            "Flash the taskbar",
            "Get your attention when the window is in the background.",
            taskbar
        );
        switch!(
            "notify-titles",
            "Show chat titles",
            "Include the chat name in the in-app notification.",
            titles
        );
        out = out.child(category("Системный трей", c)).child(
            record(
                "Сворачивать в трей",
                "Прятать окно в область уведомлений вместо закрытия или сворачивания на панель задач.",
                c,
            )
            .child(toggle(
                "minimize-to-tray",
                self.prefs().minimize_to_tray,
                c,
                cx,
                |t, _, _| {
                    t.session.prefs.minimize_to_tray = !t.prefs().minimize_to_tray;
                    t.session.save()
                },
            )),
        );
        let hotkey_label = self.prefs().hotkey.clone();
        out = out.child(
            record(
                "Глобальный хоткей вызова",
                "Показывает или скрывает RCodex поверх всех окон с фокусом в поле ввода.",
                c,
            )
            .child(pill(
                "global-hotkey-preset",
                &hotkey_label,
                self.prefs().hotkey_enabled,
                c,
                cx,
                |t, w, cx| {
                    let next = taskbar::next_hotkey_preset(&t.prefs().hotkey);
                    t.session.prefs.hotkey = next.to_owned();
                    t.session.save();
                    t.sync_taskbar_and_tray(w, cx);
                    cx.notify();
                },
            ))
            .child(toggle(
                "global-hotkey-enabled",
                self.prefs().hotkey_enabled,
                c,
                cx,
                |t, w, cx| {
                    t.session.prefs.hotkey_enabled = !t.prefs().hotkey_enabled;
                    t.session.save();
                    t.sync_taskbar_and_tray(w, cx);
                    cx.notify();
                },
            )),
        );
        let autostart_on = taskbar::is_autostart_enabled();
        let explorer_on = taskbar::is_explorer_menu_enabled();
        out = out
            .child(
                record(
                    "Автозапуск с Windows (в трей)",
                    "Запускать RCodex с флагом --minimized при входе в систему (HKCU).",
                    c,
                )
                .child(toggle(
                    "autostart-enabled",
                    autostart_on,
                    c,
                    cx,
                    |t, _, cx| {
                        let next = !taskbar::is_autostart_enabled();
                        if let Err(err) = taskbar::set_autostart_enabled(next) {
                            t.session.banner = Some(err);
                        }
                        cx.notify();
                    },
                )),
            )
            .child(
                record(
                    "Пункт «Открыть в RCodex» в Проводнике",
                    "Добавить команду в контекстное меню папок и фона Проводника (HKCU).",
                    c,
                )
                .child(toggle(
                    "explorer-menu-enabled",
                    explorer_on,
                    c,
                    cx,
                    |t, _, cx| {
                        let next = !taskbar::is_explorer_menu_enabled();
                        if let Err(err) = taskbar::set_explorer_menu_enabled(next) {
                            t.session.banner = Some(err);
                        }
                        cx.notify();
                    },
                )),
            );
        out = out.child(category(tr("Sound"), c));
        switch!(
            "notify-sound",
            "Notification sound",
            "Sound for task completion, permission requests, and questions.",
            sound
        );
        if p.sound {
            let name = Path::new(&p.sound_file)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Default");
            let controls = row()
                .gap(px(5.))
                .flex_shrink_0()
                .child(button(
                    "sound-test",
                    "play",
                    "Preview sound",
                    c,
                    cx,
                    |t, _, _| {
                        t.alerts.warning =
                            play(&t.prefs().alerts.sound_file).err().map(str::to_owned)
                    },
                ))
                .when(!p.sound_file.is_empty(), |s| {
                    s.child(button(
                        "sound-reset",
                        "rotate-ccw",
                        "Use default sound",
                        c,
                        cx,
                        |t, _, _| {
                            t.alerts.warning = None;
                            t.session.prefs.alerts.sound_file.clear();
                            t.session.save()
                        },
                    ))
                })
                .child(pill(
                    "sound-choose",
                    if width < 500. {
                        tr("Choose…")
                    } else {
                        tr("Choose custom sound…")
                    },
                    false,
                    c,
                    cx,
                    |t, w, cx| t.choose_sound(w, cx),
                ));
            out = out.child(record(name, tr("Local WAV file up to 4 MB"), c).child(controls));
            if let Some(err) = &self.alerts.warning {
                out = out.child(
                    div()
                        .text_size(px(13.))
                        .mt(px(8.))
                        .text_color(rgb(c.bad))
                        .child(err.clone()),
                )
            }
        }
        out
    }
    #[cfg(debug_assertions)]
    pub(super) fn example_alert(&mut self, w: &mut Win, cx: &mut Cx) {
        let slot = self.chat().draft_id.clone();
        self.session.chat_mut().last_finished = Some("qa".into());
        self.session.chat_mut().turn = None;
        self.session.chat_mut().started = None;
        self.alerts.push(Alert {
            slot,
            kind: Kind::Complete,
            token: "qa".into(),
        });
        self.arm_notifications(w, cx);
        self.sync_taskbar_and_tray(w, cx)
    }
    #[cfg(debug_assertions)]
    pub(super) fn check_alert(&self) -> Option<u64> {
        self.alerts.notices.front().map(|_| self.alerts.timer)
    }
}

#[cfg(test)]
mod tests {
    use super::{Inbox, Path, check_wave};
    use crate::model::alerts::{Alert, Events, Kind, Preferences};

    #[test]
    fn notifications_keep_live_turns_until_chat_is_viewed() {
        let mut inbox = Inbox::default();
        let event = |slot: &str, turn: &str, kind| Alert {
            slot: slot.into(),
            token: turn.into(),
            kind,
        };
        let first = event("live", "one", Kind::Complete);
        inbox.record_unread(&first, true);
        assert!(inbox.unread.is_empty());
        inbox.record_unread(&first, false);
        inbox.record_unread(&first, false);
        inbox.record_unread(&event("live", "two", Kind::Complete), false);
        inbox.record_unread(&event("other", "three", Kind::Failed), false);
        inbox.record_unread(&event("live", "request", Kind::Approval), false);
        assert_eq!(inbox.unread.len(), 3);
        inbox.mark_read("live");
        assert_eq!(inbox.unread.len(), 1);
        inbox.mark_read("other");
        assert!(inbox.unread.is_empty());
    }

    #[test]
    fn notification_timeout_preserves_background_notice_and_ignores_stale_timer() {
        let mut inbox = Inbox::default();
        for (slot, kind) in [
            ("other", Kind::Complete),
            ("request", Kind::Approval),
            ("here", Kind::Complete),
        ] {
            inbox.push(Alert {
                slot: slot.into(),
                kind,
                token: "turn".into(),
            });
        }
        inbox.armed = true;
        let timer = inbox.timer;
        inbox.finish_timer(timer, false);
        assert!(!inbox.armed);
        assert_eq!(inbox.notices.front().unwrap().slot, "here");
        inbox.armed = true;
        inbox.finish_timer(timer, true);
        assert!(inbox.armed);
        assert_eq!(inbox.notices.front().unwrap().slot, "here");
        inbox.finish_timer(inbox.timer, true);
        assert!(!inbox.armed);
        let remaining = inbox.notices.iter().map(|n| n.slot.as_str()).collect::<Vec<_>>();
        assert_eq!(remaining, ["request", "other"]);
    }

    #[test]
    fn notifications_preserve_batched_completions_and_all_background_kinds() {
        let mut events = Events::default();
        let chat = crate::model::Chat {
            draft_id: "live".into(),
            ..Default::default()
        };
        for i in 0..30 {
            events.add(&chat, Kind::Complete, i.into());
        }
        for i in 0..30 {
            let e = events.pop().unwrap();
            assert_eq!(e.token, serde_json::json!(i));
            assert!(e.belongs_to(&chat));
        }
        assert!(events.pop().is_none());
        for kind in [Kind::Complete, Kind::Failed, Kind::Approval, Kind::Question] {
            assert!(kind.enabled(&Preferences::default(), false));
        }
        let wav = include_bytes!("../../assets/codex-notification.wav");
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
    }

    #[test]
    fn notification_sound_requires_local_wave() {
        assert!(check_wave(Path::new(r"\\server\share\example.wav")).is_err());
        assert!(check_wave(Path::new("relative.wav")).is_err());
        assert!(check_wave(Path::new(r"C:\file.mp3")).is_err());
        let file = std::env::temp_dir().join(format!("chime-{}.wav", std::process::id()));
        std::fs::write(&file, b"this is a different file").unwrap();
        assert!(check_wave(&file).is_err());
        std::fs::write(&file, b"RIFF\x0b\0\0\0WAVEdata").unwrap();
        assert!(check_wave(&file).is_ok());
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn minimize_to_tray_defaults_true_and_round_trips() {
        let defaults = crate::model::Settings::default();
        assert!(defaults.minimize_to_tray);

        let missing: crate::model::Settings = serde_json::from_str("{}").unwrap();
        assert!(missing.minimize_to_tray);

        let mut custom = defaults;
        custom.minimize_to_tray = false;
        let json = serde_json::to_string(&custom).unwrap();
        let restored: crate::model::Settings = serde_json::from_str(&json).unwrap();
        assert!(!restored.minimize_to_tray);
    }
}
