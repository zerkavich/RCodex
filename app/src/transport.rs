//! One local JSONL connection. No TCP listener or account data is needed in this client.
use anyhow::{Context, Result, bail};
use async_channel::{Receiver, Sender};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};
use windows::Win32::{
    Foundation::HANDLE,
    System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    },
};

mod discovery;
mod profiles;
mod proxy;
pub mod remote;
mod routing;
pub use discovery::find_codex;
pub use profiles::{Profile, codex_home};
pub use proxy::proxy_json;
pub use remote::RemoteTarget;
use routing::Hub;

use std::sync::atomic::{AtomicBool, Ordering};

static REMOTE_TARGET: Mutex<Option<String>> = Mutex::new(None);
static ALLOW_LOCAL_REPL_DAILY: AtomicBool = AtomicBool::new(false);

pub fn set_allow_local_repl_in_daily(allow: bool) {
    ALLOW_LOCAL_REPL_DAILY.store(allow, Ordering::Relaxed);
}

pub fn allow_local_repl_in_daily() -> bool {
    ALLOW_LOCAL_REPL_DAILY.load(Ordering::Relaxed)
}

pub fn set_remote_target(spec: String) {
    if let Ok(mut g) = REMOTE_TARGET.lock() {
        *g = if spec.trim().is_empty() { None } else { Some(spec) };
    }
}

pub fn current_remote_target() -> RemoteTarget {
    if let Ok(g) = REMOTE_TARGET.lock()
        && let Some(spec) = g.as_deref()
    {
        return RemoteTarget::parse_spec(spec);
    }
    env::var("RCODEX_REMOTE_TARGET")
        .ok()
        .map(|s| RemoteTarget::parse_spec(&s))
        .unwrap_or(RemoteTarget::Local)
}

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
fn contain(child: &Child) -> Result<OwnedHandle> {
    unsafe {
        let job = CreateJobObjectW(None, None)?;
        let owned = OwnedHandle::from_raw_handle(job.0);
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of_val(&info) as u32,
        )?;
        AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()))?;
        Ok(owned)
    }
}

#[derive(Default)]
struct ServerJob {
    stopped: bool,
    handle: Option<OwnedHandle>,
    worker: Option<thread::JoinHandle<()>>,
}
pub struct Client {
    out: Option<mpsc::Sender<Value>>,
    hub: Hub,
    window: u64,
    fixture: bool,
    profile: Profile,
    job: Arc<Mutex<ServerJob>>,
}
impl Drop for Client {
    fn drop(&mut self) {
        let pending = self.hub.leave(self.window);
        if let Some(out) = self.out.take() {
            for error in pending {
                let _ = out.send(error);
            }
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
                window,
                hub,
                fixture: true,
                profile: Profile::Work,
                job: Default::default(),
            },
            rx,
        )
    }
    #[cfg(test)]
    pub fn launch() -> (Self, Receiver<Value>) {
        Self::start(Profile::Work, None, false)
    }
    pub fn launch_profile(profile: Profile) -> (Self, Receiver<Value>) {
        Self::start(profile, None, true)
    }
    pub fn replace(&mut self, profile: Profile) -> (Self, Receiver<Value>) {
        let mut job = self.job.lock().unwrap_or_else(|err| err.into_inner());
        job.stopped = true;
        job.handle.take();
        let previous = job.worker.take();
        drop(job);
        self.out.take();
        Self::start(profile, previous, true)
    }
    fn start(
        profile: Profile,
        previous: Option<thread::JoinHandle<()>>,
        use_proxy: bool,
    ) -> (Self, Receiver<Value>) {
        let (tx, rx) = mpsc::channel();
        let hub = Hub::default();
        let (window, feed) = hub.join();
        let inbound = hub.clone();
        let job = Arc::new(Mutex::new(ServerJob::default()));
        let guard = job.clone();
        let launch_profile = profile.clone();
        let worker = thread::spawn(move || {
            if let Some(previous) = previous {
                let _ = previous.join();
            }
            let reason = match run(rx, &inbound, &guard, launch_profile, use_proxy) {
                Ok(()) => "Disconnected from Codex.".to_string(),
                Err(e) => format!("{e:#}"),
            };
            guard
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .handle
                .take();
            inbound.deliver(json!({"method":"local/disconnected","params":{"message":reason}}));
        });
        job.lock().unwrap_or_else(|err| err.into_inner()).worker = Some(worker);
        let mut client = Self {
            out: Some(tx),
            window,
            hub,
            fixture: false,
            profile,
            job,
        };
        client.request("initialize",json!({
            "capabilities":{"experimentalApi":true,"requiredHumanApproval":true},
            "clientInfo":{"name":"rcodex_desktop","title":"RCodex","version":env!("CARGO_PKG_VERSION")}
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
                fixture: self.fixture,
                profile: self.profile.clone(),
                job: self.job.clone(),
            },
            rx,
        )
    }
    pub fn is_fixture(&self) -> bool {
        self.fixture
    }
    pub fn profile(&self) -> Profile {
        self.profile.clone()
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
    pub fn request(&mut self, method: &str, mut params: Value) -> u64 {
        enforce_profile(&self.profile, method, &mut params);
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
fn enforce_profile(profile: &Profile, method: &str, params: &mut Value) {
    let Some((model, effort)) = profile.locked_model() else {
        return;
    };
    match method {
        "thread/start" | "thread/resume" | "thread/fork" => params["model"] = json!(model),
        "turn/start" => {
            params["model"] = json!(model);
            params["effort"] = json!(effort);
            if let Some(settings) = params.pointer_mut("/collaborationMode/settings") {
                settings["model"] = json!(model);
                settings["reasoning_effort"] = json!(effort);
            }
        }
        _ => {}
    }
}
fn run(
    rx: mpsc::Receiver<Value>,
    inbound: &Hub,
    job: &Mutex<ServerJob>,
    profile: Profile,
    use_proxy: bool,
) -> Result<()> {
    let remote = current_remote_target();
    let (mut command, proxy) = if let Some(remote_cmd) = remote.command_for() {
        (remote_cmd, None)
    } else {
        let exe = find_codex()?;
        let config = profiles::LaunchConfig::load_with_opts(profile, allow_local_repl_in_daily())?;
        let proxy = config
            .provider_target
            .as_ref()
            .filter(|_| use_proxy)
            .and_then(|(provider, path)| {
                proxy::live_base_url(path).map(|base_url| (provider.clone(), base_url))
            });
        let mut command = hidden(&exe);
        config.configure(&mut command);
        if let Some((provider, base_url)) = &proxy {
            command.args([
                "-c",
                &format!("model_providers.{provider}.base_url={base_url:?}"),
            ]);
        }
        command
            .args(["app-server", "--listen", "stdio://"])
            .current_dir(DEFAULT_PROJECT);
        (command, proxy)
    };
    if job.lock().unwrap_or_else(|err| err.into_inner()).stopped {
        return Ok(());
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("Starting Codex app server ({})", remote.label()))?;
    let handle = match contain(&child) {
        Ok(handle) => handle,
        Err(err) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err.context("Protecting the Codex app-server process tree"));
        }
    };
    let mut state = job.lock().unwrap_or_else(|err| err.into_inner());
    if state.stopped {
        drop(state);
        drop(handle);
        let _ = child.wait();
        return Ok(());
    }
    state.handle = Some(handle);
    drop(state);
    inbound.deliver(json!({
        "method": "local/proxyConnected",
        "params": {
            "connected": proxy.is_some(),
            "provider": proxy.as_ref().map(|(name, _)| name.as_str()).unwrap_or("")
        }
    }));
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
    // Ordinary window closure gives Codex time to flush its local state.
    for _ in 0..10 {
        if child.try_wait()?.is_some() || job.lock().unwrap_or_else(|err| err.into_inner()).stopped
        {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    job.lock()
        .unwrap_or_else(|err| err.into_inner())
        .handle
        .take();
    let _ = child.wait();
    Ok(())
}

#[cfg(test)]
#[test]
fn broke_profile_enforces_model_at_the_jsonl_boundary() {
    let mut params = json!({
        "model":"saved","effort":"high",
        "collaborationMode":{"mode":"plan","settings":{"model":"saved","reasoning_effort":"high"}}
    });
    let original = params.clone();
    enforce_profile(&Profile::Work, "turn/start", &mut params);
    assert_eq!(params, original);
    enforce_profile(&Profile::Broke, "turn/start", &mut params);
    assert_eq!(params["model"], "gpt-6.1-terra");
    assert_eq!(params["effort"], "medium");
    assert_eq!(
        params["collaborationMode"]["settings"]["model"],
        "gpt-6.1-terra"
    );
    assert_eq!(
        params["collaborationMode"]["settings"]["reasoning_effort"],
        "medium"
    );
}
