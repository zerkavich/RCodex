//! One local JSONL connection. No TCP listener or account data is needed in this client.
use anyhow::{Context, Result, bail};
use async_channel::{Receiver, Sender};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    },
};

mod routing;
use routing::Hub;

const HIDDEN: u32 = 0x08000000;

pub const DATA: &str = r"D:\CodexRust\data";
pub const DEFAULT_PROJECT: &str = r"D:\CodexRust\Projects";
pub fn setup_dirs() -> Result<()> {
    for p in [
        DATA,
        DEFAULT_PROJECT,
        &format!(r"{DATA}\tmp"),
        &format!(r"{DATA}\browser"),
    ] {
        fs::create_dir_all(p).with_context(|| format!("Can't create {p}"))?;
    }
    Ok(())
}
fn bundled(path: &Path) -> Option<PathBuf> {
    [r"node_modules\@openai\codex\node_modules\@openai\codex-win32-x64\vendor\x86_64-pc-windows-msvc\bin\codex.exe",
     r"node_modules\@openai\codex\vendor\x86_64-pc-windows-msvc\bin\codex.exe",
     r"node_modules\@openai\codex\node_modules\@openai\codex-win32-x64\vendor\x86_64-pc-windows-msvc\codex\codex.exe",
     "codex.exe"].iter().map(|file|path.join(file)).find(|p|p.is_file())
}
pub fn find_codex() -> Result<PathBuf> {
    if let Some(path) = env::var_os("CODEX_RUST_CLI").map(PathBuf::from) {
        if path.is_absolute() && path.is_file() {
            return Ok(path);
        }
        bail!("CODEX_RUST_CLI must point to a valid codex.exe")
    }
    if let Some(p) = env::var_os("APPDATA").and_then(|dir| bundled(&Path::new(&dir).join("npm"))) {
        return Ok(p);
    }
    if let Some(path) = env::var_os("PATH")
        && let Some(p) = env::split_paths(&path)
            .filter(|p| p.is_absolute())
            .find_map(|p| bundled(&p))
    {
        return Ok(p);
    }
    bail!(
        "Cannot locate codex.exe. Install the Codex CLI or set CODEX_RUST_CLI to its absolute path and reconnect."
    )
}
pub fn hidden(cmd: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(cmd);
    c.creation_flags(HIDDEN)
        .env("TMP", format!(r"{DATA}\tmp"))
        .env("TEMP", format!(r"{DATA}\tmp"))
        .env("TMPDIR", format!(r"{DATA}\tmp"));
    c
}
// The owner thread drops its job handle on exit, including during forced app termination.
// Windows kills any helper processes that would have outlived the app-server.
struct Job(HANDLE);
impl Job {
    fn new(child: &Child) -> Option<Self> {
        unsafe {
            let j = Self(CreateJobObjectW(None, None).ok()?);
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                j.0,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of_val(&info) as u32,
            )
            .ok()?;
            AssignProcessToJobObject(j.0, HANDLE(child.as_raw_handle())).ok()?;
            Some(j)
        }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
pub struct Client {
    out: Option<mpsc::Sender<Value>>,
    worker: Option<thread::JoinHandle<()>>,
    hub: Hub,
    window: u64,
    fixture: bool,
}
impl Drop for Client {
    fn drop(&mut self) {
        let pending = self.hub.leave(self.window);
        if let Some(out) = self.out.take() {
            for error in pending {
                let _ = out.send(error);
            }
        }
        if let Some(worker) = self.worker.take() {
            // Never wait on a GUI thread for an unresponsive server.
            thread::spawn(move || {
                let _ = worker.join();
            });
        }
    }
}
impl Client {
    #[cfg(any(test, debug_assertions))]
    pub fn test_channel() -> (Self, mpsc::Receiver<Value>) {
        let (tx, rx) = mpsc::channel();
        let hub = Hub::default();
        let (window, _) = hub.join();
        hub.request(window, "initialize", &Value::Null);
        (
            Self {
                out: Some(tx),
                worker: None,
                window,
                hub,
                fixture: true,
            },
            rx,
        )
    }
    pub fn launch() -> (Self, Receiver<Value>) {
        let (tx, rx) = mpsc::channel();
        let hub = Hub::default();
        let (window, feed) = hub.join();
        let inbound = hub.clone();
        let worker = thread::spawn(move || {
            let reason = match run(rx, &inbound) {
                Ok(()) => "Disconnected from Codex.".to_string(),
                Err(e) => format!("{e:#}"),
            };
            inbound.deliver(json!({"method":"local/disconnected","params":{"message":reason}}));
        });
        let mut client = Self {
            out: Some(tx),
            worker: Some(worker),
            window,
            hub,
            fixture: false,
        };
        client.request("initialize",json!({
            "capabilities":{"experimentalApi":true,"requiredHumanApproval":true},
            "clientInfo":{"name":"codex_rust_desktop","title":"Codex Rust","version":env!("CARGO_PKG_VERSION")}
        }));
        (client, feed)
    }
    pub fn subscribe(&self) -> (Self, Receiver<Value>) {
        let (window, rx) = self.hub.join();
        (
            Self {
                window,
                hub: self.hub.clone(),
                out: self.out.clone(),
                worker: None,
                fixture: self.fixture,
            },
            rx,
        )
    }
    pub fn settings_revision(&self, changed: bool) -> u64 {
        self.hub.version(changed)
    }
    pub fn running(&self, key: &str) -> Option<(String, std::time::Instant)> {
        self.hub.running(key)
    }
    pub fn multiple(&self) -> bool {
        self.hub.multiple()
    }
    pub fn controls(&self, key: &str) -> bool {
        self.hub.controls(self.window, key)
    }
    pub fn writable(&self, key: &str) -> bool {
        self.hub.can_write(self.window, key)
    }
    pub fn draft(&self, id: &str, claim: bool) -> bool {
        self.hub.claim(self.window, id, claim)
    }
    pub fn release_idle(&self, keep: impl Fn(&str) -> bool) {
        self.hub.idle(self.window, keep)
    }
    pub fn request(&mut self, method: &str, params: Value) -> u64 {
        let id = self.hub.request(self.window, method, &params);
        self.send(json!({"id":id,"method":method,"params":params}));
        id
    }
    pub fn send(&self, value: Value) {
        if value.get("method").is_none()
            && let Some(id) = value.get("id")
            && !self.fixture
            && !self.hub.can_answer(self.window, id)
        {
            return;
        }
        if let Some(out) = &self.out {
            let _ = out.send(value);
        }
    }
}
fn run(rx: mpsc::Receiver<Value>, inbound: &Hub) -> Result<()> {
    let exe = find_codex()?;
    let mut child = hidden(&exe)
        .args(["app-server", "--listen", "stdio://"])
        .current_dir(DEFAULT_PROJECT)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Starting the local Codex app server")?;
    let _job = Job::new(&child);
    let mut writer = child.stdin.take().context("No stdio writer")?;
    let source = child.stdout.take().context("No stdio reader")?;
    let tx = inbound.clone();
    let reader = thread::spawn(move || {
        let mut source = BufReader::new(source);
        let mut line = String::new();
        loop {
            line.clear();
            match source.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if let Ok(value) = serde_json::from_str::<Value>(&line) {
                        tx.deliver(value);
                    }
                }
            }
        }
    });
    loop {
        match rx.recv_timeout(Duration::from_millis(300)) {
            Ok(v) => {
                if serde_json::to_writer(&mut writer, &v).is_err()
                    || writer.write_all(b"\n").is_err()
                    || writer.flush().is_err()
                {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if reader.is_finished() || child.try_wait()?.is_some() {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    drop(writer);
    for _ in 0..10 {
        if child.try_wait()?.is_some() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    Ok(())
}
