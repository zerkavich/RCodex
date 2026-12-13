//! Isolated layout test. Built only in the development profile. Does not open the user's account.
use crate::{
    model::*,
    session::Session,
    transport::{Client, DEFAULT_PROJECT},
};
use async_channel::Receiver;
use serde_json::Value;

/// Test windows never need to cover the user's work. Place just the newly
/// constructed QA window behind other apps before painting its first frame.
pub fn place_behind(window: &gpui::Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SetWindowPos,
        },
    };
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::Win32(win) = handle.as_raw()
    {
        // SAFETY: the borrowed raw handle belongs to this live GPUI test window.
        unsafe {
            let _ = SetWindowPos(
                HWND(win.hwnd.get() as *mut _),
                Some(HWND_BOTTOM),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER,
            );
        }
    }
}

pub fn fixture() -> (Session, Receiver<Value>) {
    let (client, _out) = Client::test_channel();
    let (_, rx) = async_channel::unbounded();
    let mut s = Session::with_client(
        client,
        Settings {
            account_name: "Local preview".into(),
            ..Settings::default()
        },
    );
    s.usage.fixture();
    s.ready = true;
    s.first_page = true;
    s.account_loaded = true;
    let mut threads = vec![];
    for (index, title) in [
        "Check Codex Rust rewrite",
        "Update the theme",
        "Review project changes",
        "Add keyboard shortcuts",
        "Improve loading time",
        "Test the new layout",
        "Review the documentation",
        "Open the project folder",
        "Check the build output",
        "Fix sidebar alignment",
        "Explore available tools",
        "Review a conversation",
        "List the changed files",
        "Explain the architecture",
        "Check the desktop UI",
        "Update the toolbar",
        "Inspect the latest release",
        "Generate a report",
        "Review dependencies",
        "Create a demo project",
    ]
    .iter()
    .enumerate()
    {
        threads.push(Thread {
            id: format!("example-{index}"),
            updated: chrono::Utc::now().timestamp() - (index as i64).pow(3) * 90,
            title: (*title).into(),
            cwd: match index {
                1..=5 => r"D:\Projects\Desktop",
                6..=9 => r"D:\Projects\Research",
                10..=12 => r"D:\Projects\Documentation",
                _ => DEFAULT_PROJECT,
            }
            .into(),
            model: "gpt-6.3-astra".into(),
            effort: "persistent".into(),
            ..Thread::default()
        })
    }
    let mut chat = Chat::new(threads[0].clone());
    chat.loaded = true;
    chat.usage = (86920, 258000);
    chat.messages = vec![
        Message::new("0", Role::User, "Can we build this with Rust?"),
        Message::new(
            "1",
            Role::Agent,
            "We can use the local app server for conversations, tools, and model selection.\n\n### Desktop components\n\n- Rust and GPUI\n- Windows WebView2 for pages\n- A terminal backed by ConPTY",
        ),
        Message::new(
            "2",
            Role::User,
            "Open the repository and check the current Rust client. Keep the files on D.",
        ),
        Message::new("3", Role::Tool, "Ran cargo build --locked"),
        Message::new(
            "4",
            Role::Agent,
            "The project lives on **D:**. I’ll check the browser panel and the workspace controls in the same window.",
        ),
        Message::new("5", Role::Tool, "Read Cargo.toml"),
        Message::new(
            "6",
            Role::Agent,
            "The interface uses the native app server. You can switch between projects in the sidebar and open a new tab on the right.",
        ),
        Message::new("7", Role::Tool, "Ran cargo test --offline"),
    ];
    if std::env::args().any(|a| a == "--qa-commands" || a == "--qa-tour") {
        chat.messages.pop();
        for (i,(command,out)) in [
            (r"$env:TEMP='D:\CodexRust\build\tmp'; cargo build --locked --offline; cargo test --locked --offline","   Compiling desktop v0.1.0\n   Compiling dependencies\n    Checking the desktop shell\n    Linking the native executable\n    Finished dev profile\n    Running motion checks\n    Running layout checks\n    Running session tests\n    Checking the browser controls\n    Compiling the Windows desktop client and preparing the test workspace\n    Done"),
            ("cargo test --locked --offline","All checks passed"),
            ("git diff --stat"," src/main.rs | 30 +++++++--")
        ].iter().enumerate(){
            chat.push(Message::parse(&serde_json::json!({"id":format!("qa-{i}"),"type":"commandExecution","command":command,
                "aggregatedOutput":out,"status":"completed","exitCode":0})).unwrap())
        }
        chat.messages.push(Message::new(
            "ask",
            Role::User,
            "Use [@Capture](plugin://capture@local) to check the full desktop layout.",
        ));
        chat.expanded
            .extend(["commands/qa-0".into(), "qa-0".into()]);
    }
    s.prefs.model = "gpt-6.3-astra".into();
    s.prefs.effort = "persistent".into();
    s.models = vec![Model {
        tiers: speed::Tier::advertised(
            &serde_json::json!({"serviceTiers":[{"id":"priority","name":"Fast","description":"1.5x speed, increased usage"}]}),
        ),
        default_tier: "default".into(),
        id: "gpt-6.3-astra".into(),
        label: "GPT-6.3 Astra".into(),
        is_default: true,
        efforts: vec!["medium".into(), "high".into(), "persistent".into()],
        default_effort: "medium".into(),
    }];
    chat.turn = Some("example-turn".into());
    chat.started = Some(std::time::Instant::now());
    chat.access = Access::Full;
    if std::env::args().any(|a| a == "--qa-queue") {
        for (i, text) in [
            "Run the layout checks at 125% scaling.",
            "Show the resulting screenshots.",
        ]
        .into_iter()
        .enumerate()
        {
            chat.queue.rows.push(Queued {
                id: i.to_string(),
                client_id: i.to_string(),
                input: serde_json::json!([{"type":"text","text":text,"text_elements":[]}]),
            })
        }
        chat.draft.text = "Include narrow windows too.".into()
    }
    s.active = chat.info.id.clone();
    s.chats.insert(s.active.clone(), chat);
    s.threads = threads;
    if std::env::args().any(|a| a == "--qa-form") {
        s.event(serde_json::json!({"id":11,"method":"mcpServer/elicitation/request","params":{
            "threadId":"example-0","serverName":"Project tools","message":"Which checks should run before the next build?","mode":"form",
            "requestedSchema":{"type":"object","required":["tests"],"properties":{"tests":{"type":"array","title":"Checks","items":{"anyOf":[
                {"const":"test","title":"Run the Rust test suite"},{"const":"motion","title":"Verify motion at 60 and 120 Hz"},{"const":"layout","title":"Check narrow layouts"}]},"minItems":1}}}
        }}))
    }
    if std::env::args().any(|a| a == "--qa-question") {
        s.event(serde_json::json!({"id":12,"method":"item/tool/requestUserInput","params":{
            "threadId":"example-0","itemId":"qa","questions":[
                {"id":"layout","header":"Layout","question":"How should the browser open?","options":[
                    {"label":"Beside the chat","description":"Keep the conversation and page visible together."},
                    {"label":"Full width","description":"Give the browser the entire workspace."}]},
                {"id":"notes","header":"Preferences","question":"Any other changes?"}]
        }}))
    }
    if std::env::args().any(|a| a == "--qa-permission" || a == "--qa-network" || a == "--qa-grant")
    {
        s.chat_mut().access = Access::Workspace;
        let mut args = serde_json::json!({"threadId":"example-0","itemId":"qa","cwd":r"D:\CodexRust\app",
            "command":"cargo test --locked --offline","reason":"Run the Rust test suite to verify the layout changes.",
            "availableDecisions":["accept","acceptForSession","decline","cancel"]});
        if std::env::args().any(|a| a == "--qa-network") {
            args["networkApprovalContext"] =
                serde_json::json!({"protocol":"https","host":"github.com"});
            args["reason"] = serde_json::json!("Check the public repository for recent updates.");
        }
        let method = if std::env::args().any(|a| a == "--qa-grant") {
            args["permissions"] =
                serde_json::json!({"fileSystem":{"read":[r"D:\CodexRust\app\tests"]}});
            args["reason"] = serde_json::json!("Check the timing data against the saved samples.");
            "item/permissions/requestApproval"
        } else {
            "item/commandExecution/requestApproval"
        };
        s.event(serde_json::json!({"id":13,"method":method,"params":args}))
    }
    (s, rx)
}
