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
    unread: Vec<Alert>,
    timer: u64,
    armed: bool,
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
    fn dismiss_completion(&mut self, slot: &str) {
        let is_completion = |alert: &Alert| alert.kind == Kind::Complete && alert.slot == slot;
        let front_removed = self.notices.front().is_some_and(is_completion);
        self.notices.retain(|alert| !is_completion(alert));
        if front_removed {
            self.pause();
        }
    }
    fn pause(&mut self) {
        self.timer = self.timer.wrapping_add(1);
        self.armed = false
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
            .retain(|e| session.chats.values().any(|c| e.valid(c)));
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
        fn MessageBeep(u_type: u32) -> i32;
    }

    pub(super) fn hwnd_of(w: &impl HasWindowHandle) -> Option<isize> {
        match w.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(win) => Some(win.hwnd.get()),
            _ => None,
        }
    }

    pub(super) fn is_minimized(w: &impl HasWindowHandle) -> bool {
        hwnd_of(w).is_some_and(|hwnd| unsafe { IsIconic(hwnd) != 0 })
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
    pub(super) fn is_minimized(_: &impl raw_window_handle::HasWindowHandle) -> bool {
        false
    }
    pub(super) fn flash(_: &impl raw_window_handle::HasWindowHandle, _: bool) {}
    pub(super) fn beep() {}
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
    pub(super) fn collect_notifications(&mut self, w: &mut Win, cx: &mut Cx) {
        self.alerts.sync(&self.session);
        let foreground = w.is_window_active() && !win_flash::is_minimized(w);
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
                    "Codex Rust".to_owned()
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
                            .unwrap_or_else(|| "Ход завершён.".to_owned());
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
        self.arm_notifications(w, cx);
        self.sync_taskbar_and_tray(w, cx)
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
            TrayCommand::OpenChat(key) => {
                self.alerts.taskbar.restore_window(hwnd);
                self.motion.drawer_open = false;
                if self.session.active != key {
                    self.switch(key, w, cx);
                } else {
                    self.dismiss_active_completion(w, cx);
                    self.sync_editor(w, cx);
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
    pub(super) fn sync_taskbar_and_tray(&mut self, w: &mut Win, cx: &mut Cx) {
        if alerts_suppressed() {
            return;
        }
        let Some(hwnd) = win_flash::hwnd_of(w) else {
            return;
        };
        let foreground = w.is_window_active() && !win_flash::is_minimized(w);
        if foreground {
            self.alerts.mark_read(&self.session.chat().draft_id);
            self.alerts.failed_badge = false;
            self.alerts.completed_badge = false;
        }
        let menu_state = self.tray_menu_state();
        let state = self.taskbar_state(foreground, self.alerts.unread.len());
        let tray_enabled = self.prefs().minimize_to_tray;
        self.alerts.taskbar.set_menu_state(menu_state);
        self.alerts.taskbar.sync(hwnd, state, tray_enabled);
        for cmd in self.alerts.taskbar.drain_commands() {
            self.handle_tray_command(cmd, w, cx);
        }
    }
    pub(super) fn dismiss_active_completion(&mut self, w: &mut Win, cx: &mut Cx) {
        self.alerts.dismiss_completion(&self.session.chat().draft_id);
        if !alerts_suppressed() {
            self.alerts.taskbar.dismiss_completion(&self.session.active);
        }
        self.arm_notifications(w, cx);
        cx.notify();
    }

    pub(super) fn arm_notifications(&mut self, w: &mut Win, cx: &mut Cx) {
        let foreground = w.is_window_active() && !win_flash::is_minimized(w);
        let completion = self.alerts.notices.front().is_some_and(|n| n.kind == Kind::Complete);
        if foreground {
            if self.alerts.flashing && !alerts_suppressed() {
                win_flash::flash(w, false);
                self.alerts.flashing = false;
            }
            self.alerts.failed_badge = false;
            self.alerts.completed_badge = false;
        } else if !completion {
            if self.alerts.armed {
                self.alerts.pause()
            }
            return;
        }
        if self.alerts.armed || self.alerts.notices.is_empty() {
            return;
        }
        self.alerts.armed = true;
        let stamp = self.alerts.timer;
        let generation = self.session_generation;
        let account = self.session.account_epoch;
        cx.spawn_in(w, async move |weak, ctx| {
            ctx.background_executor()
                .timer(Duration::from_secs(6))
                .await;
            let _ = weak.update_in(ctx, |t, w, cx| {
                if stamp == t.alerts.timer
                    && generation == t.session_generation
                    && account == t.session.account_epoch
                {
                    t.alerts.pause();
                    if completion || (w.is_window_active() && t.modal.is_none() && t.menu.is_none())
                    {
                        t.alerts.notices.pop_front();
                    }
                    t.arm_notifications(w, cx);
                    cx.notify()
                }
            });
        })
        .detach();
        cx.notify()
    }
    pub(super) fn open_notice(&mut self, stamp: u64, open: bool, w: &mut Win, cx: &mut Cx) {
        if stamp != self.alerts.timer {
            return;
        }
        let Some(event) = self.alerts.notices.pop_front() else {
            return;
        };
        self.alerts.pause();
        if open && let Some((key, _)) = self.session.chats.iter().find(|(_, c)| event.valid(c)) {
            let key = key.clone();
            if self.panel.is_some() && (self.web_zoom || self.last_bounds.0 < 700.) {
                self.close_panel(w, cx)
            }
            self.motion.drawer_open = false;
            if self.session.active != key {
                self.switch(key, w, cx);
            } else {
                self.dismiss_active_completion(w, cx);
                self.sync_editor(w, cx);
            }
        }
        self.arm_notifications(w, cx);
        cx.notify()
    }
    pub(super) fn alert_view(&self, width: f32, cx: &mut Cx) -> Option<Div> {
        let event = self.alerts.notices.front()?;
        let chat = self.session.chats.values().find(|c| event.valid(c))?;
        let c = self.colors();
        let stamp = self.alerts.timer;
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
            t.open_notice(stamp, true, w, cx)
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
                    label(event.kind.label())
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
                    t.open_notice(stamp, false, w, cx)
                })
                .size(px(22.)),
            );
        Some(
            row()
                .absolute()
                .top(px(92.))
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
            .child(category("Notifications", c))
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
        out = out.child(category("Sound", c));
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
                        "Choose…"
                    } else {
                        "Choose custom sound…"
                    },
                    false,
                    c,
                    cx,
                    |t, w, cx| t.choose_sound(w, cx),
                ));
            out = out.child(record(name, "Local WAV file up to 4 MB", c).child(controls));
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
    fn viewing_chat_dismisses_only_its_completion_and_invalidates_its_timer() {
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
        inbox.dismiss_completion("request");
        assert_eq!(inbox.timer, timer);
        inbox.dismiss_completion("here");
        assert_ne!(inbox.timer, timer);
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
