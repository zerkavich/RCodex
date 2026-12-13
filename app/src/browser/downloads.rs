//! All WebView2 objects remain on the tab's COM thread. The GUI only receives
//! an opaque transfer ID, a hostname, a file name, status and progress.
use super::*;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fs,
    path::Path,
    rc::Rc,
    sync::atomic::AtomicU64,
    time::{Duration, Instant},
};
use webview2_com::{
    BytesReceivedChangedEventHandler, DownloadStartingEventHandler,
    Microsoft::Web::WebView2::Win32::*, StateChangedEventHandler, take_pwstr,
};
use windows::{
    Win32::Storage::FileSystem::MoveFileW,
    core::{HSTRING, Interface, PWSTR},
};
use wry::WebViewExtWindows as _;
static NEXT: AtomicU64 = AtomicU64::new(1);

pub fn folder() -> PathBuf {
    #[cfg(debug_assertions)]
    if std::env::args().any(|a| a == "--qa") {
        static RUN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let id = RUN.get_or_init(|| uuid::Uuid::new_v4().simple().to_string());
        return PathBuf::from(r"D:\CodexRust\work").join(format!("downloads-{id}"));
    }
    PathBuf::from(r"D:\CodexRust\Downloads")
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Pending,
    Running,
    Paused,
    Saved(PathBuf),
    Canceled,
    Failed(String),
}
impl State {
    pub fn active(&self) -> bool {
        matches!(self, Self::Pending | Self::Running | Self::Paused)
    }
}
#[derive(Clone, Debug)]
pub enum Event {
    Offer {
        tab: u64,
        token: u64,
        site: String,
        name: String,
        total: Option<u64>,
    },
    Progress(u64, u64),
    Status(u64, State),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Save,
    Pause,
    Resume,
    Cancel,
}

fn safe_name(path: &str) -> String {
    let raw = Path::new(path)
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .trim();
    if raw.encode_utf16().count() > 160
        || raw
            .chars()
            .any(|c| matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        || crate::workspace::document::new_name(raw).is_err()
    {
        "download.bin".into()
    } else {
        raw.into()
    }
}
fn origin(uri: &str) -> String {
    let plain = uri.strip_prefix("blob:").unwrap_or(uri);
    if allowed(plain) {
        host(plain)
    } else {
        "This page".into()
    }
}
fn staging(parent: &Path, name: &str) -> std::io::Result<PathBuf> {
    fs::create_dir_all(parent)?;
    let dir = parent.join(format!(".partial-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&dir)?;
    Ok(dir.join(name))
}
// The download is complete. MoveFileW fails if the target already exists.
// Keeping the move on the same volume preserves the file's Windows metadata.
fn publish(path: &Path) -> Result<PathBuf, String> {
    let temp = path.parent().ok_or("Download folder missing")?;
    let root = temp.parent().ok_or("Download location missing")?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("Missing file name")?;
    let suffix = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    if !temp
        .file_name()
        .is_some_and(|v| v.to_string_lossy().starts_with(".partial-"))
        || !path.is_file()
    {
        return Err("The browser did not supply the expected file.".into());
    }
    for i in 0..1000 {
        let destination = if i == 0 {
            root.join(path.file_name().unwrap())
        } else {
            root.join(format!("{stem} ({i}){suffix}"))
        };
        if destination.exists() {
            continue;
        }
        let moved =
            unsafe { MoveFileW(&HSTRING::from(path), &HSTRING::from(destination.as_path())) };
        match moved {
            Ok(()) => {
                let _ = fs::remove_dir(temp);
                return Ok(destination);
            }
            Err(_) if destination.exists() => continue,
            Err(_) => break,
        }
    }
    // A complete file remains accessible here even if a filesystem monitor
    // temporarily prevented the move.
    Ok(path.to_owned())
}

struct Offer {
    args: ICoreWebView2DownloadStartingEventArgs,
    wait: ICoreWebView2Deferral,
}
impl Offer {
    fn finish(self, accept: bool) {
        unsafe {
            if !accept {
                let _ = self.args.SetCancel(true);
            }
            let _ = self.wait.Complete();
        }
    }
}
struct Transfer {
    token: u64,
    events: Sender<WebEvent>,
    name: String,
    op: ICoreWebView2DownloadOperation,
    offer: Option<Offer>,
    end: Rc<Cell<bool>>,
    progress: Option<i64>,
    state: Option<i64>,
}
impl Transfer {
    fn send(&self, status: State) {
        let _ = self
            .events
            .try_send(WebEvent::Download(Event::Status(self.token, status)));
    }
    fn cancel(&mut self, status: State) {
        if self.end.replace(true) {
            return;
        }
        if let Some(offer) = self.offer.take() {
            offer.finish(false)
        } else {
            unsafe {
                let _ = self.op.Cancel();
            }
        }
        self.send(status)
    }
    fn start(&mut self) -> anyhow::Result<()> {
        let Some(offer) = &self.offer else {
            return Ok(());
        };
        let target = staging(&folder(), &self.name)?;
        let id = self.token;
        let finished = self.end.clone();
        let messages = self.events.clone();
        let progress = self.events.clone();
        let stamp = Cell::new(None::<Instant>);
        unsafe {
            offer
                .args
                .SetResultFilePath(&HSTRING::from(target.as_path()))?;
            let mut key = 0;
            self.op.add_BytesReceivedChanged(
                &BytesReceivedChangedEventHandler::create(Box::new(move |op, _| {
                    if stamp
                        .get()
                        .is_some_and(|s| s.elapsed() < Duration::from_millis(120))
                    {
                        return Ok(());
                    }
                    let mut bytes = 0;
                    if let Some(op) = op
                        && op.BytesReceived(&mut bytes).is_ok()
                    {
                        stamp.set(Some(Instant::now()));
                        let _ = progress
                            .try_send(WebEvent::Download(Event::Progress(id, bytes.max(0) as u64)));
                    }
                    Ok(())
                })),
                &mut key,
            )?;
            self.progress = Some(key);
            self.op.add_StateChanged(
                &StateChangedEventHandler::create(Box::new(move |op, _| {
                    let Some(op) = op else { return Ok(()) };
                    let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                    op.State(&mut state)?;
                    if state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS || finished.replace(true) {
                        return Ok(());
                    }
                    let outcome = if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                        let mut actual = PWSTR::null();
                        if op.ResultFilePath(&mut actual).is_ok() && take_pwstr(actual) == target {
                            publish(&target)
                                .map(State::Saved)
                                .unwrap_or_else(State::Failed)
                        } else {
                            State::Failed("The browser chose an unexpected download path.".into())
                        }
                    } else {
                        State::Failed("The download was interrupted.".into())
                    };
                    let _ = messages.try_send(WebEvent::Download(Event::Status(id, outcome)));
                    Ok(())
                })),
                &mut key,
            )?;
            self.state = Some(key);
            offer.args.SetCancel(false)?;
        }
        self.send(State::Running);
        if let Some(offer) = self.offer.take() {
            offer.finish(true)
        }
        Ok(())
    }
    fn choose(&mut self, action: Choice) {
        if self.end.get() {
            return;
        }
        match action {
            Choice::Cancel => self.cancel(State::Canceled),
            Choice::Save => {
                if let Err(e) = self.start() {
                    self.cancel(State::Failed(e.to_string()))
                }
            }
            Choice::Pause if self.offer.is_none() => {
                if unsafe { self.op.Pause() }.is_ok() {
                    self.send(State::Paused)
                }
            }
            Choice::Resume if self.offer.is_none() && unsafe { self.op.Resume() }.is_ok() => {
                self.send(State::Running)
            }
            _ => {}
        }
    }
}
impl Drop for Transfer {
    fn drop(&mut self) {
        unsafe {
            if let Some(key) = self.progress.take() {
                let _ = self.op.remove_BytesReceivedChanged(key);
            }
            if let Some(key) = self.state.take() {
                let _ = self.op.remove_StateChanged(key);
            }
        }
        self.cancel(State::Canceled)
    }
}

type Jobs = Rc<RefCell<HashMap<u64, Transfer>>>;
pub(super) struct Watch {
    web: ICoreWebView2_4,
    key: i64,
    jobs: Jobs,
}
impl Watch {
    pub fn listen(
        web: &wry::WebView,
        tab: u64,
        events: Sender<WebEvent>,
    ) -> windows::core::Result<Self> {
        let view = web.webview().cast::<ICoreWebView2_4>()?;
        // Keep the engine's default on the chosen drive too. Actual transfers
        // always receive a unique staging path below after explicit approval.
        if fs::create_dir_all(folder()).is_ok()
            && let Ok(v) = view.cast::<ICoreWebView2_13>()
        {
            unsafe {
                if let Ok(profile) = v.Profile() {
                    let _ =
                        profile.SetDefaultDownloadFolderPath(&HSTRING::from(folder().as_path()));
                }
            }
        }
        let jobs = Jobs::default();
        let entries = jobs.clone();
        let mut key = 0;
        unsafe {
            view.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    args.SetCancel(true)?;
                    args.SetHandled(true)?;
                    let Some(mut tasks) = entries.try_borrow_mut().ok().filter(|q| q.len() < 4)
                    else {
                        args.SetCancel(true)?;
                        return Ok(());
                    };
                    let op = args.DownloadOperation()?;
                    let mut path = PWSTR::null();
                    args.ResultFilePath(&mut path)?;
                    let name = safe_name(&take_pwstr(path));
                    let mut uri = PWSTR::null();
                    op.Uri(&mut uri)?;
                    let site = origin(&take_pwstr(uri));
                    let mut total = -1i64;
                    let _ = op.TotalBytesToReceive(&mut total);
                    let total = u64::try_from(total).ok();
                    let token = NEXT.fetch_add(1, Ordering::Relaxed);
                    let wait = args.GetDeferral()?;
                    let mut transfer = Transfer {
                        token,
                        events: events.clone(),
                        op,
                        name: name.clone(),
                        offer: Some(Offer { args, wait }),
                        end: Default::default(),
                        progress: None,
                        state: None,
                    };
                    if events
                        .try_send(WebEvent::Download(Event::Offer {
                            tab,
                            token,
                            site,
                            name,
                            total,
                        }))
                        .is_ok()
                    {
                        tasks.insert(token, transfer);
                    } else {
                        transfer.cancel(State::Canceled)
                    }
                    Ok(())
                })),
                &mut key,
            )?;
        }
        Ok(Self {
            web: view,
            key,
            jobs,
        })
    }
    pub fn choose(&self, id: u64, action: Choice) {
        // Avoid holding the RefCell borrow across COM callbacks.
        let selected = self.jobs.borrow_mut().remove(&id);
        if let Some(mut job) = selected {
            job.choose(action);
            if !job.end.get() {
                self.jobs.borrow_mut().insert(id, job);
            }
        }
    }
    pub fn prune(&self) {
        self.jobs.borrow_mut().retain(|_, v| !v.end.get())
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = self.web.remove_DownloadStarting(self.key);
        }
        self.jobs.borrow_mut().clear()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_cannot_escape_the_download_directory_or_hide_a_suffix() {
        assert_eq!(safe_name(r"C:\Users\Me\Downloads\report.pdf"), "report.pdf");
        assert_eq!(safe_name(r"..\other\file.txt"), "file.txt");
        for bad in [
            "CON.png",
            "name:stream.txt",
            "abc\u{202e}txt.exe",
            "bad.",
            "..",
        ] {
            assert_eq!(safe_name(bad), "download.bin")
        }
        assert_eq!(
            origin("https://example.org/secret?token=abc"),
            "example.org"
        );
        assert_eq!(
            origin("blob:https://download.example/123"),
            "download.example"
        );
    }
    #[test]
    fn downloaded_files_preserve_the_first_and_the_next_copy() {
        let temp = tempfile::tempdir().unwrap();
        for i in 0..3 {
            let target = staging(temp.path(), "report.txt").unwrap();
            fs::write(&target, vec![i]).unwrap();
            let output = publish(&target).unwrap();
            let name = if i == 0 {
                "report.txt".into()
            } else {
                format!("report ({i}).txt")
            };
            assert_eq!(output, temp.path().join(name));
            assert_eq!(fs::read(output).unwrap(), vec![i]);
            assert!(!target.exists())
        }
        assert_eq!(fs::read(temp.path().join("report.txt")).unwrap(), vec![0]);
    }
}
