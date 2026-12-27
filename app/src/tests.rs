use crate::{
    browser,
    model::*,
    session::{ProjectEdit, ProjectResult, Session},
    transport::{Client, DEFAULT_PROJECT},
    workspace,
};
use serde_json::{Value, json};
use std::sync::mpsc;
use std::{fs, path::Path};
const TEST_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

fn test_session() -> (Session, mpsc::Receiver<Value>) {
    // A clean checkout has never run the desktop startup code.
    fs::create_dir_all(DEFAULT_PROJECT).expect("create the working directory for the test session");
    let (client, rx) = Client::test_channel();
    let mut state = Session::with_client(client, Settings::default());
    state.ready = true;
    state.signed_in = true;
    state.chat_mut().info.cwd = DEFAULT_PROJECT.into();
    (state, rx)
}
fn notify(s: &mut Session, method: &str, p: Value) {
    s.event(json!({"method":method,"params":p}))
}
fn response(s: &mut Session, req: &Value, result: Value) {
    s.event(json!({"id":req["id"],"result":result}))
}
fn server_event(s: &mut Session, id: u64, method: &str, p: Value) {
    s.event(json!({"id":id,"method":method,"params":p}))
}
fn open(s: &mut Session, rx: &mpsc::Receiver<Value>, key: &str) {
    s.threads.push(Thread {
        id: key.into(),
        title: "Example".into(),
        cwd: DEFAULT_PROJECT.into(),
        ..Default::default()
    });
    s.switch(key.into(), true);
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(req["method"], "thread/turns/list");
    response(s, &req, json!({"data":[]}));
}
#[test]
fn switch_displayed_chat_while_archived_history_is_loading() {
    let (mut session, rx) = test_session();
    session.archived.push(Thread {
        id: "archive".into(),
        archived: true,
        ..Thread::default()
    });
    session.switch("archive".into(), true);
    let archived_request = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(archived_request["method"], "thread/turns/list");
    assert_eq!(archived_request["params"]["threadId"], "archive");
    assert!(session.chat().info.archived && session.chat().loading);

    session.search.push(Thread {
        id: "hit".into(),
        title: "Search hit".into(),
        ..Thread::default()
    });
    let displayed = session.search.pop().unwrap();
    session.switch_thread(displayed);
    let hit_request = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(hit_request["params"]["threadId"], "hit");
    assert_eq!(session.active, "hit");

    response(&mut session, &archived_request, json!({"data":[]}));
    assert_eq!(session.active, "hit");
    assert!(session.chat().loading);
    assert!(session.chats["archive"].loaded);
    response(&mut session, &hit_request, json!({"data":[]}));
    assert_eq!(session.chat().info.title, "Search hit");
    assert!(session.chat().loaded);
}

#[test]
fn find_user_pasted_blocks_uses_visible_fragment_ordinals() {
    let (mut session, _) = test_session();
    session.ready = false;
    session.chat_mut().push(Message::new("pasted", Role::User,
        "needle before\n\nPasted text (pasted-text-needle.txt):\nneedle body\n\nReferenced local file: D:\\needle.txt\n\nneedle after"));
    session.find_in_chat("needle".into());
    let hits = &session.found.hits;
    assert_eq!(hits.len(), 3);
    assert_eq!(hits.iter().map(|hit| hit.ordinal).collect::<Vec<_>>(), vec![0, 1, 2]);
    assert!(hits[1].excerpt.contains("after"));
    assert!(hits[2].excerpt.contains("body"));
}

#[test]
fn history_load_invalidates_an_older_rollout_generation() {
    let (mut session, rx) = test_session();
    session.threads.push(Thread { id: "history-generation".into(), ..Thread::default() });
    session.switch("history-generation".into(), true);
    let request = rx.recv_timeout(TEST_WAIT).unwrap();
    let first = session.chat().history_generation;
    session.event(json!({"id":request["id"], "error":{"message":"unavailable"}}));
    assert!(!session.chat().loading);
    session.history(false);
    assert!(session.chat().loading);
    assert!(session.chat().history_generation > first);
}

#[test]
fn start_stream_steer_and_interrupt() {
    let (mut s, rx) = test_session();
    s.chat_mut().info.model = "example".into();
    s.chat_mut().info.effort = "persistent".into();
    s.chat_mut().draft.text = "first".into();
    s.submit();
    let start = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(start["method"], "thread/start");
    assert_eq!(start["params"]["sandbox"], "workspace-write");
    assert_eq!(start["params"]["approvalPolicy"], "on-request");
    response(
        &mut s,
        &start,
        json!({"thread":{"id":"t","cwd":DEFAULT_PROJECT}}),
    );
    assert_eq!(s.active, "t");
    let turn = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(turn["method"], "turn/start");
    assert_eq!(turn["params"]["input"][0]["text"], "first");
    assert!(turn["params"].get("serviceTierForTurn").is_none());
    assert_eq!(turn["params"]["effort"], "persistent");
    assert_eq!(turn["params"]["sandboxPolicy"]["type"], "workspaceWrite");
    response(&mut s, &turn, json!({"turn":{"id":"1"}}));
    notify(
        &mut s,
        "turn/started",
        json!({"threadId":"t","turn":{"id":"1"}}),
    );
    for delta in ["hello", " world"] {
        notify(
            &mut s,
            "item/agentMessage/delta",
            json!({"threadId":"t","itemId":"msg","delta":delta}),
        )
    }
    assert_eq!(s.chat().messages[0].text, "hello world");
    notify(
        &mut s,
        "item/completed",
        json!({"threadId":"t","item":{"id":"msg","type":"agentMessage","text":"hello world."}}),
    );
    assert_eq!(s.chat().messages.len(), 1);
    assert_eq!(s.chat().messages[0].text, "hello world.");
    s.chat_mut().draft.text = "next".into();
    s.submit();
    let steer = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(steer["method"], "turn/steer");
    assert_eq!(steer["params"]["expectedTurnId"], "1");
    response(&mut s, &steer, json!({}));
    s.stop("t".into());
    let stop = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(stop["method"], "turn/interrupt");
    assert_eq!(stop["params"]["turnId"], "1");
    notify(
        &mut s,
        "turn/completed",
        json!({"threadId":"t","turn":{"id":"1","status":"interrupted"}}),
    );
    assert!(!s.chat().busy());
    assert!(!s.chat().cancel_requested);
}
#[test]
fn read_never_resumes_until_send() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "existing");
    assert!(rx.try_recv().is_err());
    s.chat_mut().access = Access::ReadOnly;
    s.chat_mut().draft.text = "test".into();
    s.submit();
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(req["method"], "thread/resume");
    assert_eq!(req["params"]["sandbox"], "read-only");
    response(&mut s, &req, json!({}));
    let turn = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(turn["params"]["sandboxPolicy"]["type"], "readOnly");
    assert_ne!(turn["params"]["approvalPolicy"], "never");
}
#[test]
fn failed_turn_restores_text_and_files() {
    let (mut s, rx) = test_session();
    s.chat_mut().draft = Draft {
        text: "before".into(),
        files: vec![r"D:\demo\file.png".into()],
        ..Default::default()
    };
    s.submit();
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    s.chat_mut().draft.text = "after".into();
    s.event(json!({"id":req["id"],"error":{"message":"unable to start"}}));
    assert_eq!(s.chat().draft.text, "before\nafter");
    assert_eq!(s.chat().draft.files.len(), 1);
    assert!(!s.chat().busy());
}
#[test]
fn approval_and_question_round_trip() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "t");
    server_event(
        &mut s,
        80,
        "item/commandExecution/requestApproval",
        json!({"threadId":"t","command":"echo ok"}),
    );
    assert!(rx.try_recv().is_err());
    s.answer(false, String::new());
    assert_eq!(
        rx.recv_timeout(TEST_WAIT).unwrap(),
        json!({"id":80,"result":{"decision":"decline"}})
    );
    server_event(
        &mut s,
        81,
        "item/permissions/requestApproval",
        json!({"threadId":"t","permissions":{"network":{"enabled":true}}}),
    );
    s.answer(false, String::new());
    assert_eq!(
        rx.recv_timeout(TEST_WAIT).unwrap()["result"],
        json!({"permissions":{},"scope":"turn"})
    );
    server_event(
        &mut s,
        82,
        "item/tool/requestUserInput",
        json!({"threadId":"t","questions":[{"id":"a"},{"id":"b"}]}),
    );
    s.answer(true, "one".into());
    assert!(rx.try_recv().is_err());
    s.answer(true, "two".into());
    let answers = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(answers["result"]["answers"]["a"]["answers"][0], "one");
    assert_eq!(answers["result"]["answers"]["b"]["answers"][0], "two");
}
#[test]
fn switching_threads_keeps_streams_separate() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "left");
    open(&mut s, &rx, "right");
    notify(
        &mut s,
        "turn/started",
        json!({"threadId":"left","turn":{"id":"run"}}),
    );
    for (k, text) in [("left", "L"), ("right", "R"), ("left", "2")] {
        notify(
            &mut s,
            "item/agentMessage/delta",
            json!({"threadId":k,"itemId":"same","delta":text}),
        )
    }
    assert_eq!(s.chat().messages[0].text, "R");
    notify(
        &mut s,
        "turn/completed",
        json!({"threadId":"left","turn":{"id":"run","status":"completed"}}),
    );
    assert!(s.chats["left"].unread);
    s.navigate(true);
    assert!(!s.chat().unread);
    assert_eq!(s.chat().messages[0].text, "L2");
    s.navigate(false);
    assert_eq!(s.active, "right");
}
#[test]
fn cancel_before_new_thread_does_not_submit() {
    let (mut s, rx) = test_session();
    s.chat_mut().draft.text = "work".into();
    s.submit();
    s.stop(s.active.clone());
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    response(&mut s, &req, json!({"thread":{"id":"k"}}));
    assert!(rx.try_recv().is_err());
    assert_eq!(s.chat().draft.text, "work");
}
#[test]
fn old_search_results_cannot_override_newer_search() {
    let (mut s, rx) = test_session();
    s.search_for("one".into());
    s.search_for("two".into());
    let first = rx.recv_timeout(TEST_WAIT).unwrap();
    let last = rx.recv_timeout(TEST_WAIT).unwrap();
    response(&mut s, &last, json!({"data":[{"id":"2","name":"two"}]}));
    response(&mut s, &first, json!({"data":[{"id":"1","name":"one"}]}));
    assert_eq!(s.search[0].title, "two");
}
#[test]
fn paginated_history_is_chronological() {
    let mut chat = Chat::default();
    let turn = |id: &str| json!({"items":[{"id":id,"type":"agentMessage","text":id}]});
    chat.merge_older(&json!({"data":[turn("c"),turn("b")],"nextCursor":"older"}));
    chat.merge_older(&json!({"data":[turn("b"),turn("a")]}));
    assert_eq!(
        chat.messages
            .iter()
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>(),
        vec!["a", "b", "c"]
    );
    assert!(chat.older.is_none());
}
#[test]
fn attachments_are_typed() {
    let d = Draft {
        text: "Look".into(),
        files: vec!["photo.PNG".into(), "record.wav".into(), "main.rs".into()],
        skills: vec![("check".into(), "SKILL.md".into())],
    };
    let data = d.input();
    assert_eq!(data[1]["type"], "localImage");
    assert_eq!(data[2]["type"], "localAudio");
    assert_eq!(data[3]["type"], "skill");
    assert!(data[0]["text"].as_str().unwrap().contains("main.rs"));
}
#[test]
fn browser_restricts_schemes() {
    for address in [
        "javascript:alert(1)",
        "file:///D:/local",
        "http://a:b@host",
        "data:text/html,hello",
        "vbscript:go",
    ] {
        assert_eq!(browser::resolve(address), None, "{address}")
    }
    assert_eq!(
        browser::resolve("example.com").as_deref(),
        Some("https://example.com")
    );
    assert_eq!(
        browser::resolve("localhost:3000").as_deref(),
        Some("http://localhost:3000")
    );
    assert!(browser::resolve("two words").unwrap().contains("two+words"));
}
#[test]
fn windows_icon_has_all_resolutions_and_transparency() {
    let file = include_bytes!(concat!(env!("OUT_DIR"), "/desktop.ico"));
    assert_eq!(
        file.as_slice(),
        include_bytes!("../assets/codex-rust.ico").as_slice()
    );
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    assert_eq!(&file[..6], &[0, 0, 1, 0, sizes.len() as u8, 0]);
    let mut next = 6 + sizes.len() * 16;
    for (i, n) in sizes.into_iter().enumerate() {
        let offset = 6 + i * 16;
        let entry = &file[offset..offset + 16];
        assert_eq!(&entry[..8], &[n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        let count = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        assert_eq!(
            u32::from_le_bytes(entry[12..].try_into().unwrap()) as usize,
            next
        );
        let image = image::load_from_memory(&file[next..next + count])
            .unwrap()
            .into_rgba8();
        assert_eq!(image.dimensions(), (n, n));
        assert_eq!(image.get_pixel(0, 0)[3], 0);
        assert_eq!(image.get_pixel(n / 2, n / 2)[3], 0);
        assert!(
            image
                .pixels()
                .any(|p| p[0] > 230 && p[1] > 170 && p[2] > 195 && p[2] > p[1] && p[3] > 230)
        );
        next += count;
    }
    assert_eq!(next, file.len());
}

#[test]
fn about_mark_uses_the_full_size_transparent_asset() {
    let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/logo.png"));
    let logo = image::load_from_memory(bytes).unwrap().into_rgba8();
    assert_eq!(logo.dimensions(), (256, 256));
    assert_eq!(logo.get_pixel(0, 0)[3], 0);
    assert!(
        logo.pixels()
            .any(|p| p[0] > 235 && p[1] > 170 && p[2] > 195 && p[3] == 255)
    );
}

#[test]
fn referenced_local_files_parse_cleanly_without_blank_text() {
    let (txt, files) =
        crate::model::parse_referenced_files("Referenced local file: C:\\Users\\U S E R\\Downloads\\Лекция 15.pdf");
    assert!(txt.is_empty());
    assert_eq!(files, vec![r"C:\Users\U S E R\Downloads\Лекция 15.pdf"]);

    let (txt2, files2) = crate::model::parse_referenced_files(
        "\n\nReferenced local file: D:\\a.pdf\n\nReferenced local file: D:\\b.docx",
    );
    assert!(txt2.is_empty());
    assert_eq!(files2, vec![r"D:\a.pdf", r"D:\b.docx"]);

    let (txt3, files3) =
        crate::model::parse_referenced_files("Check this\n\nReferenced local file: D:\\notes.md");
    assert_eq!(txt3, "Check this");
    assert_eq!(files3, vec![r"D:\notes.md"]);

    let draft = crate::model::Draft {
        text: String::new(),
        files: vec![r"C:\Docs\report.pdf".into()],
        skills: vec![],
    };
    let input = draft.input();
    let raw = input[0]["text"].as_str().unwrap();
    assert!(raw.starts_with("Referenced local file: "));

    assert_eq!(
        crate::model::display_thread_title(
            r"Referenced local file: C:\Users\U S E R\Downloads\Лекция 15.pdf"
        ),
        "Лекция 15.pdf"
    );
    assert_eq!(
        crate::model::display_thread_title(
            "Referenced local file: D:\\a.pdf\n\nReferenced local file: D:\\b.docx"
        ),
        "a.pdf (+1)"
    );
    assert_eq!(
        crate::model::display_thread_title("Check this\n\nReferenced local file: D:\\notes.md"),
        "Check this"
    );
    assert_eq!(crate::model::display_thread_title("Plain title"), "Plain title");
}

#[test]
fn paths_stay_within_project() {
    let root = Path::new(r"D:\CodexRust\app\src");
    assert!(workspace::document::open(root, &root.join("model.rs")).is_ok());
    assert!(workspace::document::open(root, &root.join(r"..\Cargo.toml")).is_err());
    assert!(workspace::browse(root, &root.join("..")).is_err());
    assert!(projectless(r"D:\CodexRust\Projects\2026-12-12\chat-abc"));
    assert!(!projectless(r"D:\src\project"));
}
#[test]
fn config_response_can_follow_models() {
    let (client, rx) = Client::test_channel();
    let mut session = Session::with_client(client, Settings::default());
    session.event(json!({"id":1,"result":{}}));
    let reqs: Vec<_> = rx.try_iter().collect();
    let model = reqs.iter().find(|v| v["method"] == "model/list").unwrap();
    let config = reqs.iter().find(|v| v["method"] == "config/read").unwrap();
    response(
        &mut session,
        model,
        json!({"data":[{"model":"x","isDefault":true,"defaultReasoningEffort":"low","supportedReasoningEfforts":[{"reasoningEffort":"low"},{"reasoningEffort":"high"}]}]}),
    );
    response(
        &mut session,
        config,
        json!({"config":{"model":"x","model_reasoning_effort":"high"}}),
    );
    assert_eq!(session.chat().info.effort, "high");
}
#[test]
fn terminal_parser_consumes_ansi() {
    let mut parser = vt100::Parser::new(20, 80, 50);
    parser.process(b"\x1b[32mOK\x1b[0m\r\nHello");
    assert_eq!(parser.screen().contents(), "OK\nHello");
    assert_eq!(
        workspace::ansi(parser.screen().cell(0, 0).unwrap().fgcolor()),
        0x85d38c
    )
}

#[test]
#[ignore = "Requires a fresh isolated CODEX_HOME from test.ps1"]
fn cli_loopback() {
    use std::{
        env,
        io::{BufRead, BufReader, Read, Write},
        net::{TcpListener, TcpStream},
        thread,
        time::{Duration, Instant},
    };
    let home = env::var("CODEX_HOME").unwrap();
    let canonical = Path::new(&home).canonicalize().unwrap();
    assert_eq!(
        canonical.parent().unwrap(),
        Path::new(r"D:\CodexRust\work").canonicalize().unwrap()
    );
    assert!(
        canonical
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("integration-")
    );
    assert_eq!(fs::read_dir(&home).unwrap().count(), 0);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let cfg = format!(
        r#"model = "gpt-5.4"
model_provider = "local_fixture"
approval_policy = "on-request"
sandbox_mode = "read-only"
[model_providers.local_fixture]
name = "Local integration tests"
base_url = "http://127.0.0.1:{port}/v1"
wire_api = "responses"
requires_openai_auth = false
supports_websockets = false
request_max_retries = 0
stream_max_retries = 0
[analytics]
enabled = false
"#
    );
    fs::write(Path::new(&home).join("config.toml"), cfg).unwrap();
    let fixture = Path::new(&home).join("skills").join("local-ui-check");
    fs::create_dir_all(&fixture).unwrap();
    let skill_path = fixture.join("SKILL.md");
    fs::write(&skill_path,"---\nname: local-ui-check\ndescription: Fixture for the desktop settings controls.\n---\n\nLocal fixture only.\n").unwrap();
    fn serve(mut socket: TcpStream) {
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(socket.try_clone().unwrap());
        let mut path = String::new();
        reader.read_line(&mut path).unwrap();
        let mut size = 0;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap() == 0 || line.trim().is_empty() {
                break;
            }
            if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                size = value.trim().parse::<usize>().unwrap()
            }
        }
        let mut buf = vec![0; size];
        reader.read_exact(&mut buf).unwrap();
        if !path.starts_with("POST /v1/responses ") {
            let _ = write!(
                socket,
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            return;
        }
        let _ = write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n"
        );
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        if COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 2 {
            // Hold the third turn open so queue edits race with a real streaming request.
            thread::sleep(Duration::from_millis(1950));
        }
        let item = json!({"type":"message","id":"msg_local","role":"assistant","status":"completed","content":[{"type":"output_text","text":"Local reply OK","annotations":[]}]});
        let events = [
            json!({"type":"response.created","response":{"id":"resp_local","status":"in_progress"}}),
            json!({"type":"response.output_item.added","output_index":0,"item":{"type":"message","id":"msg_local","role":"assistant","status":"in_progress","content":[]}}),
            json!({"type":"response.content_part.added","output_index":0,"item_id":"msg_local","content_index":0,"part":{"type":"output_text","text":"","annotations":[]}}),
            json!({"type":"response.output_text.delta","output_index":0,"item_id":"msg_local","content_index":0,"delta":"Local reply "}),
            json!({"type":"response.output_text.delta","output_index":0,"item_id":"msg_local","content_index":0,"delta":"OK"}),
            json!({"type":"response.output_item.done","output_index":0,"item":item}),
            json!({"type":"response.completed","response":{"id":"resp_local","status":"completed","output":[item],"usage":{"input_tokens":10,"output_tokens":3,"total_tokens":13}}}),
        ];
        for ev in events {
            let _ = write!(
                socket,
                "event: {}\ndata: {}\n\n",
                ev["type"].as_str().unwrap(),
                ev
            );
            let _ = socket.flush();
            thread::sleep(Duration::from_millis(30));
        }
    }
    thread::spawn(move || {
        for socket in listener.incoming().flatten() {
            thread::spawn(move || serve(socket));
        }
    });
    let (client, rx) = Client::launch();
    let mut session = Session::with_client(client, Settings::default());
    let mut streamed = false;
    let mut phase = 0;
    let mut section_id = String::new();
    let mut project_id = String::new();
    let mut original = String::new();
    let mut branch = String::new();
    let mut side = String::new();
    let mut parent = String::new();
    let mut scratch = String::new();
    let until = Instant::now() + Duration::from_secs(30);
    let cwd = canonical.join("test-project");
    fs::create_dir(&cwd).unwrap();
    while Instant::now() < until {
        if let Ok(e) = rx.try_recv() {
            if e["method"] == "item/agentMessage/delta" {
                streamed = true
            }
            if e["method"] == "item/completed" {
                println!(
                    "item {} {} {} {}",
                    phase,
                    e["params"]["turnId"],
                    e["params"]["item"]["type"],
                    e["params"]["item"]["id"]
                )
            }
            if e["method"] == "turn/completed" {
                println!("turn status {}", e["params"]["turn"]["status"])
            }
            if e.get("error").is_some() {
                println!("server error {}", e["error"]["message"])
            }
            session.event(e);
        } else {
            thread::sleep(Duration::from_millis(10))
        }
        assert!(!session.offline, "server closed {:?}", session.banner);
        if let Some(err) = &session.chat().notice {
            panic!("turn error {err}")
        }
        if phase == 0
            && session.first_page
            && !session.models.is_empty()
            && session.projects.available
        {
            assert_eq!(session.threads.len(), 0);
            session.chat_mut().info.cwd = cwd.to_string_lossy().trim_start_matches(r"\\?\").into();
            session.chat_mut().info.model = "gpt-5.4".into();
            session.chat_mut().info.effort = "low".into();
            session.chat_mut().access = Access::ReadOnly;
            session.chat_mut().speed.selected = Some("default".to_string());
            session.chat_mut().draft.text = "Local offline test".into();
            session.submit();
            phase = 1;
        }
        if phase == 1
            && !session.chat().busy()
            && session
                .chat()
                .messages
                .iter()
                .any(|m| m.text == "Local reply OK")
        {
            assert!(streamed, "reply was not streamed");
            assert!(
                session
                    .chat()
                    .messages
                    .iter()
                    .any(|m| m.role == Role::User && m.text == "Local offline test")
            );
            assert_eq!(
                session
                    .chat()
                    .messages
                    .iter()
                    .filter(|m| m.role == Role::Agent)
                    .count(),
                1
            );
            session.chat_mut().messages.clear();
            session.chat_mut().loaded = false;
            session.history(false);
            phase = 2;
        }
        if phase == 2 && session.chat().loaded {
            assert!(
                session
                    .chat()
                    .messages
                    .iter()
                    .any(|m| m.text == "Local reply OK")
            );
            session.chat_mut().resumed = false;
            session.chat_mut().planning = Some(true);
            session.chat_mut().draft.text = "Continue the test".into();
            session.submit();
            phase = 3
        }
        if phase == 3
            && !session.chat().busy()
            && session
                .chat()
                .messages
                .iter()
                .any(|m| m.text == "Continue the test")
        {
            assert_eq!(
                session
                    .chat()
                    .messages
                    .iter()
                    .filter(|m| m.role == Role::Agent)
                    .count(),
                2
            );
            session.find_in_chat("LOCAL REPLY".into());
            phase = 300;
        }
        if phase == 300 && !session.found.pending {
            assert!(
                !session.found.local_only,
                "The CLI did not return saved matches"
            );
            assert_eq!(session.found.hits.len(), 2, "{:?}", session.found.hits);
            assert!(session.found.hits.iter().all(|h| h.cursor.is_some()));
            assert!(
                session.found.hits.iter().all(|h| session
                    .chat()
                    .messages
                    .iter()
                    .any(|m| m.id == h.id)),
                "{:?}",
                session.found.hits
            );
            session.found.selected = 1;
            let remove = session.found.hits[0].id.clone();
            session.chat_mut().messages.retain(|m| m.id != remove);
            session.move_find(true);
            phase = 301;
        }
        if phase == 301 && !session.found.loading_turn {
            assert!(
                session.found.earlier.is_some(),
                "No turn at the returned cursor"
            );
            let item = session
                .found
                .earlier
                .as_ref()
                .unwrap()
                .iter()
                .find(|m| m.id == session.found.hits[0].id)
                .unwrap()
                .clone();
            session.chat_mut().messages.insert(1, item);
            session.stop_find();
            println!("Full conversation search and direct turn cursor passed");
            session.save_section(None, "A temporary section", Some(session.active.clone()));
            phase = 4;
        }
        if phase == 4 && session.chat().info.section == "A temporary section" {
            section_id = session.chat().info.section_id.clone();
            assert!(!section_id.is_empty());
            session.save_section(Some(section_id.clone()), "Renamed temporary section", None);
            phase = 5;
        }
        if phase == 5 && session.chat().info.section == "Renamed temporary section" {
            session.move_thread(session.active.clone(), None);
            phase = 6;
        }
        if phase == 6 && session.chat().info.section_id.is_empty() {
            session.delete_section(section_id.clone());
            phase = 7;
        }
        if phase == 7
            && !session
                .catalog
                .sections
                .iter()
                .any(|section| section.id == section_id)
        {
            assert_eq!(
                session
                    .chat()
                    .messages
                    .iter()
                    .filter(|m| m.role == Role::Agent)
                    .count(),
                2
            );
            println!("Thread sections passed create, move, rename, detach and remove");
            fs::write(cwd.join("example_search_file.txt"), "fixture").unwrap();
            session.match_files(&session.chat().info.cwd.clone(), "example_search");
            phase = 8;
        }
        if phase == 8 && !session.matches.loading {
            assert!(
                session
                    .matches
                    .files
                    .iter()
                    .any(|(path, _)| path == "example_search_file.txt"),
                "{:?}",
                session.matches
            );
            println!("Plan mode and fuzzy file search passed");
            session.get_goal();
            phase = 9;
        }
        if phase == 9 && !session.chat().goal_pending {
            assert!(
                session.chat().goal_error.is_none(),
                "{:?}",
                session.chat().goal_error
            );
            session.set_goal(Some("Only test the local controls"), "paused");
            phase = 10;
        }
        if phase == 10 && !session.chat().goal_pending {
            assert_eq!(
                session.chat().goal.as_ref().map(|g| g.status.as_str()),
                Some("paused")
            );
            session.clear_goal();
            phase = 11;
        }
        if phase == 11 && !session.chat().goal_pending {
            assert!(session.chat().goal.is_none(), "{:?}", session.chat().goal);
            println!("Thread goal passed read, set paused and clear");
            session.search_for("Continue the test".into());
            phase = 12;
        }
        if phase == 12 && !session.searching {
            assert!(
                session.search.iter().any(|t| t.id == session.active),
                "No text match: {:?}, {:?}",
                session.search,
                session.banner
            );
            println!("Full text search returned the conversation");
            let path = session.chat().info.cwd.clone();
            let mut draft = ProjectEdit::default();
            draft.add(path).unwrap();
            session.edit_project(&draft, "Test project", false).unwrap();
            phase = 13;
        }
        if phase == 13 && !session.projects.writing() {
            assert!(matches!(
                session.projects.take_result().unwrap().1.unwrap(),
                ProjectResult::Created(_)
            ));
            let p = session.projects.by_path(&session.chat().info.cwd).unwrap();
            assert_eq!(p.name, "Test project");
            project_id = p.id.clone();
            let draft = ProjectEdit::existing(p);
            session
                .edit_project(&draft, "Named project", false)
                .unwrap();
            phase = 14;
        }
        if phase == 14 && !session.projects.writing() {
            assert!(matches!(
                session.projects.take_result().unwrap().1.unwrap(),
                ProjectResult::Updated
            ));
            assert_eq!(
                session
                    .projects
                    .by_path(&session.chat().info.cwd)
                    .unwrap()
                    .name,
                "Named project"
            );
            session.set_project(&session.active.clone(), &project_id);
            phase = 15;
        }
        if phase == 15 && session.chat().info.project_id == project_id {
            assert_eq!(
                session.projects.root(&session.chat().info),
                session.chat().info.cwd
            );
            session.set_project(&session.active.clone(), "");
            phase = 16;
        }
        if phase == 16 && session.chat().info.project_id.is_empty() {
            let second = canonical.join("more-sources");
            fs::create_dir(&second).unwrap();
            let mut draft =
                ProjectEdit::existing(session.projects.by_path(&session.chat().info.cwd).unwrap());
            draft
                .add(second.to_string_lossy().trim_start_matches(r"\\?\").into())
                .unwrap();
            draft.promote(1);
            session
                .edit_project(&draft, "Multiple sources", false)
                .unwrap();
            phase = 160;
        }
        if phase == 160 && !session.projects.writing() {
            assert!(matches!(
                session.projects.take_result().unwrap().1.unwrap(),
                ProjectResult::Updated
            ));
            let p = session.projects.by_path(&session.chat().info.cwd).unwrap();
            assert_eq!(p.name, "Multiple sources");
            assert_eq!(p.roots.len(), 2);
            assert_eq!(file_name(&p.roots[0]), "more-sources");
            let mut draft = ProjectEdit::existing(p);
            draft.remove(0);
            session.edit_project(&draft, "One source", false).unwrap();
            phase = 161;
        }
        if phase == 161 && !session.projects.writing() {
            assert!(matches!(
                session.projects.take_result().unwrap().1.unwrap(),
                ProjectResult::Updated
            ));
            let p = session.projects.by_path(&session.chat().info.cwd).unwrap();
            assert_eq!(p.roots.len(), 1);
            assert_eq!(p.id, project_id);
            let draft = ProjectEdit::existing(p);
            session.edit_project(&draft, "", true).unwrap();
            phase = 162;
        }
        if phase == 162 && !session.projects.writing() {
            assert!(matches!(
                session.projects.take_result().unwrap().1.unwrap(),
                ProjectResult::Removed
            ));
            assert!(session.projects.by_path(&session.chat().info.cwd).is_none());
            assert!(
                cwd.join("example_search_file.txt").exists()
                    && canonical.join("more-sources").is_dir()
            );
            println!(
                "Projects passed create, rename, assign, clear, add and reorder folders, detach and remove without deleting files"
            );
            session.index(false, false);
            phase = 17;
        }
        if phase == 17 && !session.listing {
            let r = session
                .projects
                .receipts
                .get(&session.active)
                .expect("Expected a local read receipt")
                .clone();
            session.mark_unread(&session.active.clone(), &r.revision, !r.unread);
            phase = if r.unread { 19 } else { 18 };
        }
        if phase == 18 && session.unread(&session.active) {
            let rev = session.projects.receipts[&session.active].revision.clone();
            session.mark_unread(&session.active.clone(), &rev, false);
            phase = 19;
        }
        if phase == 19 && !session.unread(&session.active) {
            println!("Read receipt changed through the actual server");
            session.load_queue(&session.active.clone());
            phase = 20;
        }
        if phase == 20 && session.chat().queue.loaded {
            assert!(session.chat().queue.rows.is_empty());
            session.chat_mut().draft.text = "Hold for queue changes".into();
            session.submit();
            phase = 200;
        }
        if phase == 200 && session.chat().turn.is_some() && session.chat().sending.is_none() {
            session.chat_mut().draft.text = "First queued".into();
            session.enqueue();
            phase = 21;
        }
        if phase == 21 && !session.chat().queue.pending && session.chat().queue.rows.len() == 1 {
            assert_eq!(session.chat().queue.rows[0].text(), "First queued");
            session.chat_mut().draft.text = "Second queued".into();
            session.enqueue();
            phase = 22;
        }
        if phase == 22 && !session.chat().queue.pending && session.chat().queue.rows.len() == 2 {
            let row = session.chat().queue.rows[1].clone();
            session.edit_queued(&row, "An edited follow-up");
            phase = 23;
        }
        if phase == 23
            && !session.chat().queue.pending
            && session.chat().queue.rows[1].text() == "An edited follow-up"
        {
            let row = session.chat().queue.rows[1].clone();
            session.reorder_queued(&row, -1);
            phase = 24;
        }
        if phase == 24
            && !session.chat().queue.pending
            && session.chat().queue.rows[0].text() == "An edited follow-up"
        {
            let row = session.chat().queue.rows[1].clone();
            session.remove_queued(&row);
            phase = 25;
        }
        if phase == 25 && !session.chat().queue.pending && session.chat().queue.rows.len() == 1 {
            assert_eq!(session.chat().queue.rows[0].text(), "An edited follow-up");
            phase = 26;
        }
        if phase == 26
            && !session.chat().busy()
            && !session.chat().queue.pending
            && session.chat().queue.rows.is_empty()
            && session
                .chat()
                .messages
                .iter()
                .any(|v| v.text == "An edited follow-up")
        {
            assert_eq!(
                session
                    .chat()
                    .messages
                    .iter()
                    .filter(|m| m.role == Role::Agent)
                    .count(),
                4
            );
            println!(
                "Queue passed add, list, edit, reorder, delete and exactly one automatic follow-up"
            );
            session.chat_mut().draft.text = "Draft goes here".into();
            session.request_review(
                ReviewKind::Instructions
                    .params("Review this fixture")
                    .unwrap(),
            );
            phase = 27;
        }
        if phase == 27 && !session.chat().busy() {
            assert_eq!(session.chat().draft.text, "Draft goes here");
            assert!(
                session
                    .chat()
                    .messages
                    .iter()
                    .any(|m| m.text.contains("Review") || m.role == Role::Info)
            );
            println!("Inline code review completed without losing the draft");
            let first = session
                .chat()
                .messages
                .iter()
                .find(|m| m.role == Role::Agent)
                .unwrap()
                .id
                .clone();
            original = session.active.clone();
            session.branch(Some(&first));
            phase = 28;
        }
        if phase == 28 && session.active != original && session.chat().loaded {
            assert_eq!(
                session
                    .chat()
                    .messages
                    .iter()
                    .filter(|m| m.role == Role::Agent)
                    .count(),
                1
            );
            assert!(
                session
                    .chat()
                    .messages
                    .iter()
                    .any(|m| m.text == "Local offline test")
            );
            assert!(
                !session
                    .chat()
                    .messages
                    .iter()
                    .any(|m| m.text == "Continue the test")
            );
            assert_eq!(session.chats[&original].draft.text, "Draft goes here");
            assert_eq!(session.chat().access, Access::ReadOnly);
            println!("Branch included exactly the first turn and retained source draft");
            branch = session.active.clone();
            let plan = "1. Read the test project.\n2. Confirm.";
            session
                .chat_mut()
                .push(Message::new("test/plan", Role::Plan, plan));
            assert!(session.implement_plan("test/plan", plan, plan, true));
            phase = 29;
        }
        if phase == 29 && !session.chat().busy() && !session.is_new() && session.active != branch {
            assert!(
                session
                    .chat()
                    .messages
                    .iter()
                    .any(|m| m.text == "Local reply OK")
            );
            assert_eq!(session.chat().planning, Some(false));
            assert_eq!(session.chat().access, Access::ReadOnly);
            println!("Approved plan initialized a new thread, then the local response streamed");
            session.request_transcript(false);
            phase = 30;
        }
        if phase == 30
            && let Some((save, md)) = session.take_transcript()
        {
            assert!(
                !save
                    && md.contains("**You**")
                    && md.contains("**Codex**")
                    && md.contains("Local reply OK")
            );
            println!("Full Markdown transcript read from the local server");
            session.switch(branch.clone(), true);
            parent = session.active.clone();
            session.chat_mut().draft.text = "Keep my original draft".into();
            side = session.side_chat(false).unwrap();
            let key = session.temporary_slot(&side).unwrap().0.to_owned();
            session.chats.get_mut(&key).unwrap().draft.text = "Side question fixture".into();
            session.submit_side(&side);
            phase = 31
        }
        if phase == 31
            && let Some((key, chat)) = session.temporary_slot(&side)
            && !chat.busy()
        {
            assert!(!key.starts_with('@'), "{:?}", chat.notice);
            assert_eq!(chat.access, Access::ReadOnly);
            assert!(
                chat.messages.iter().any(|m| m.text == "Local reply OK"),
                "{:?}",
                chat.notice
            );
            assert_eq!(session.active, parent);
            assert_eq!(session.chat().draft.text, "Keep my original draft");
            assert!(!session.threads.iter().any(|t| t.id == key));
            assert!(session.release_temporary(&side));
            println!("Temporary side chat forked, streamed in isolation and closed");
            session.new_temporary();
            session.chat_mut().info.cwd = cwd.to_string_lossy().trim_start_matches(r"\\?\").into();
            session.chat_mut().info.model = "gpt-5.4".into();
            session.chat_mut().info.effort = "low".into();
            session.chat_mut().access = Access::ReadOnly;
            session.chat_mut().draft.text = "Scratch fixture".into();
            session.submit();
            phase = 32;
        }
        if phase == 32 && !session.chat().busy() && !session.is_new() {
            assert!(
                session
                    .chat()
                    .messages
                    .iter()
                    .any(|m| m.text == "Local reply OK")
            );
            scratch = session.active.clone();
            session.index(false, false);
            phase = 33
        }
        if phase == 33 && !session.listing {
            assert!(!session.threads.iter().any(|t| t.id == scratch));
            let slot = session.chat().draft_id.clone();
            assert!(session.release_temporary(&slot));
            assert_eq!(session.active, parent);
            assert!(!session.chats.contains_key(&scratch));
            println!("Temporary conversation omitted from saved history and closed");
            session.read_skills(true);
            phase = 34;
        }
        if phase == 34 && !session.catalog.loading_skills {
            let entry = session
                .extensions
                .skills
                .iter()
                .find(|s| s.name == "local-ui-check")
                .expect("Local test skill");
            assert!(entry.enabled);
            assert_eq!(
                Path::new(&entry.path).canonicalize().unwrap(),
                skill_path.canonicalize().unwrap()
            );
            session.change_skill(skill_path.to_str().unwrap(), false);
            assert!(session.extensions.changing.is_some());
            phase = 35
        }
        if phase == 35 && session.extensions.changing.is_none() && !session.catalog.loading_skills {
            assert!(
                session.extensions.skill_error.is_none(),
                "{:?}",
                session.extensions.skill_error
            );
            assert!(!session.skills.iter().any(|s| s.name == "local-ui-check"));
            session.change_skill(skill_path.to_str().unwrap(), true);
            assert!(session.extensions.changing.is_some());
            phase = 36
        }
        if phase == 36 && session.extensions.changing.is_none() && !session.catalog.loading_skills {
            assert!(session.skills.iter().any(|s| s.name == "local-ui-check"));
            println!("Skill disabled and enabled in isolated home");
            session.server_status();
            phase = 37;
        }
        if phase == 37 && !session.extensions.reading {
            assert_eq!(session.extensions.server_error, None);
            session.reload_servers();
            phase = 38
        }
        if phase == 38 && !session.extensions.reading && !session.extensions.reloading {
            assert_eq!(session.extensions.server_error, None);
            println!("MCP server status listed, configuration reloaded and list refreshed");
            session.load_agents();
            phase = 39;
        }
        if phase == 39 && !session.workers.loading {
            assert_eq!(session.workers.error, None);
            assert!(session.workers.agents.is_empty());
            println!("Descendant inventory requested without resuming or starting any workers");
            session.switch(original.clone(), true);
            let msg = session
                .chat()
                .messages
                .iter()
                .find(|m| m.text == "Continue the test")
                .unwrap()
                .clone();
            let slot = session.chat().draft_id.clone();
            assert!(session.send_edit(
                &slot,
                &msg.id,
                &msg.text,
                "Continue with the revised prompt"
            ));
            phase = 41;
        }
        if phase == 41
            && session.active != original
            && session.chat().loaded
            && !session.chat().busy()
        {
            assert_eq!(session.chat().access, Access::ReadOnly);
            assert_eq!(session.chats[&original].draft.text, "Draft goes here");
            assert!(
                session
                    .chat()
                    .messages
                    .iter()
                    .any(|m| m.text == "Continue with the revised prompt"),
                "Edit was held as a draft. {:?}",
                session.chat().notice
            );
            assert!(
                session
                    .chat()
                    .messages
                    .iter()
                    .any(|m| m.text == "Local offline test")
            );
            assert!(
                !session
                    .chat()
                    .messages
                    .iter()
                    .any(|m| m.text == "Continue the test")
            );
            println!(
                "Inline edit kept source and draft, copied earlier context, and sent only in the new branch"
            );
            session.switch(parent.clone(), true);
            session.locate(&original, false);
            phase = 40;
        }
        if phase == 40
            && let Some(found) = session.take_selection(false)
        {
            assert_eq!(found, original);
            assert_eq!(session.active, parent);
            println!("Saved chat resolved by account and ID without opening a live turn");
            let (mut second, feed) = session.sibling();
            let mut stage = 0;
            let timeout = Instant::now() + Duration::from_secs(10);
            let initial = session
                .chat()
                .messages
                .iter()
                .filter(|m| m.role == Role::Agent)
                .count();
            assert!(session.client.multiple() && second.client.multiple());
            while Instant::now() < timeout {
                while let Ok(event) = feed.try_recv() {
                    second.event(event)
                }
                while let Ok(event) = rx.try_recv() {
                    session.event(event)
                }
                assert!(
                    !second.offline && second.chat().notice.is_none(),
                    "{:?} {:?}",
                    second.banner,
                    second.chat().notice
                );
                if stage == 0
                    && second.first_page
                    && second.account_loaded
                    && !second.models.is_empty()
                {
                    assert!(second.threads.iter().any(|r| r.id == parent));
                    second.switch(parent.clone(), true);
                    stage = 1
                }
                if stage == 1 && second.chat().loaded {
                    assert!(
                        second.chat().draft.empty()
                            && second.chat().draft_id != session.chat().draft_id
                    );
                    second.chat_mut().access = Access::ReadOnly;
                    second.chat_mut().info.model = "gpt-5.4".into();
                    second.chat_mut().draft.text = "Test from the other window".into();
                    second.submit();
                    assert!(!session.client.writable(&parent));
                    session.submit();
                    assert_eq!(session.chat().draft.text, "Keep my original draft");
                    stage = 2
                }
                if stage == 2
                    && !session.chat().busy()
                    && !second.chat().busy()
                    && session
                        .chat()
                        .messages
                        .iter()
                        .filter(|m| m.role == Role::Agent)
                        .count()
                        > initial
                {
                    assert!(
                        second
                            .chat()
                            .messages
                            .iter()
                            .any(|m| m.text == "Test from the other window")
                    );
                    assert!(
                        session
                            .chat()
                            .messages
                            .iter()
                            .any(|m| m.text == "Test from the other window")
                    );
                    assert_eq!(session.chat().draft.text, "Keep my original draft");
                    assert!(session.client.writable(&parent));
                    drop(session);
                    drop(rx);
                    assert!(!second.client.multiple());
                    second.index(false, false);
                    while second.listing && Instant::now() < timeout {
                        if let Ok(e) = feed.try_recv() {
                            second.event(e)
                        } else {
                            thread::sleep(Duration::from_millis(12))
                        }
                    }
                    assert!(!second.offline && !second.listing);
                    println!(
                        "Two live subscribers, private drafts, shared streaming, owner checks and first-window close passed"
                    );
                    return;
                }
                thread::sleep(Duration::from_millis(12));
            }
            panic!(
                "Second window did not finish at stage {stage} {:?} {:?}",
                second.banner,
                second.chat().notice
            )
        }
    }
    panic!(
        "Timed out in phase {phase} · server {:?}, models {}, messages {}",
        session.banner,
        session.models.len(),
        session.chat().messages.len()
    )
}

#[test]
fn followup_error_after_completion_restores_draft() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "t");
    notify(
        &mut s,
        "turn/started",
        json!({"threadId":"t","turn":{"id":"a"}}),
    );
    s.chat_mut().draft.text = "follow up".to_string();
    s.submit();
    let steer = rx.recv_timeout(TEST_WAIT).unwrap();
    notify(
        &mut s,
        "turn/completed",
        json!({"threadId":"t","turn":{"id":"a","status":"completed"}}),
    );
    assert!(s.chat().sending.is_some());
    s.event(json!({"id":steer["id"],"error":{"message":"Turn already closed"}}));
    assert_eq!(s.chat().draft.text, "follow up");
    assert!(!s.chat().busy());
}
#[test]
fn frozen_turn_options_and_late_turn_start() {
    let (mut s, rx) = test_session();
    s.chat_mut().draft.text = "original".into();
    s.chat_mut().access = Access::ReadOnly;
    s.chat_mut().info.model = "first".into();
    s.chat_mut().info.effort = "high".into();
    s.submit();
    let start = rx.recv_timeout(TEST_WAIT).unwrap();
    s.chat_mut().access = Access::Full;
    s.chat_mut().info.model = "second".into();
    s.chat_mut().info.effort = "medium".into();
    response(&mut s, &start, json!({"thread":{"id":"t"}}));
    let turn = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(turn["params"]["sandboxPolicy"]["type"], "readOnly");
    assert_eq!(turn["params"]["approvalPolicy"], "on-request");
    assert_eq!(turn["params"]["model"], "first");
    assert_eq!(turn["params"]["effort"], "high");
    notify(
        &mut s,
        "turn/started",
        json!({"threadId":"t","turn":{"id":"old"}}),
    );
    notify(
        &mut s,
        "turn/completed",
        json!({"threadId":"t","turn":{"id":"old","status":"completed"}}),
    );
    response(&mut s, &turn, json!({"turn":{"id":"old"}}));
    assert!(!s.chat().busy());
}
#[test]
fn stale_answer_cannot_approve_a_different_request() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "t");
    server_event(
        &mut s,
        2,
        "item/tool/requestUserInput",
        json!({"threadId":"t","questions":[{"id":"q"},{"id":"two"}]}),
    );
    let first = s.request_key().unwrap();
    assert!(s.respond_if_current(&first, true, "yes".into()));
    assert!(!s.respond_if_current(&first, true, "no".into()));
    let second = s.request_key().unwrap();
    notify(
        &mut s,
        "serverRequest/resolved",
        json!({"threadId":"t","requestId":2}),
    );
    server_event(
        &mut s,
        3,
        "item/commandExecution/requestApproval",
        json!({"threadId":"t","command":"test"}),
    );
    assert!(!s.respond_if_current(&second, true, "answer".into()));
    assert!(!s.respond_if_current(&("other".into(), json!(3), 0), true, String::new()));
    assert!(rx.try_recv().is_err());
    assert_eq!(s.chat().requests.len(), 1);
}
#[test]
fn grouped_commands_keep_indices_and_exit_codes() {
    let cmd = |id, n| {
        Message::parse(&json!({"type":"commandExecution","id":id,"command":"cargo test","exitCode":n,"aggregatedOutput":"line"})).unwrap()
    };
    let messages = [
        cmd("1", 0),
        cmd("2", 1),
        Message::new("3", Role::Agent, "Hello"),
        cmd("4", 0),
    ];
    assert_eq!(timeline_runs(&messages, 0, true), vec![0..2, 2..3, 3..4]);
    assert_eq!(timeline_runs(&messages, 0, false), vec![2..3]);
    assert!(messages[1].failed);
    assert_eq!(messages[1].detail, "line");
    assert_eq!(messages[0].exit_code, Some(0));
    assert!(!messages[0].failed);
}
#[test]
fn new_account_drops_previous_thread_state_and_pending_calls() {
    let (mut s, rx) = test_session();
    let id = |mail: &str| json!({"account":{"type":"chatgpt","email":mail}});
    notify(&mut s, "account/updated", json!({}));
    let request = rx.recv_timeout(TEST_WAIT).unwrap();
    let index = rx.recv_timeout(TEST_WAIT).unwrap();
    response(&mut s, &request, id("a@example.invalid"));
    open(&mut s, &rx, "secret");
    server_event(
        &mut s,
        5,
        "item/commandExecution/requestApproval",
        json!({"threadId":"secret"}),
    );
    s.chat_mut().draft.text = "unsent".into();
    notify(&mut s, "account/updated", json!({}));
    let fresh = rx.recv_timeout(TEST_WAIT).unwrap();
    response(&mut s, &fresh, id("b@example.invalid"));
    response(&mut s, &index, json!({"data":[{"id":"secret"}]}));
    assert!(s.is_new());
    assert_eq!(s.chats.len(), 1);
    assert!(s.threads.is_empty());
    assert!(s.back.is_empty());
    assert!(s.chat().draft.empty());
    assert!(s.chat().requests.is_empty());
}
#[test]
fn delete_prunes_cached_chat_and_navigation() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "chat");
    open(&mut s, &rx, "keep");
    notify(&mut s, "thread/deleted", json!({"threadId":"chat"}));
    assert!(!s.back.iter().any(|id| id == "chat"));
    assert!(!s.chats.contains_key("chat"));
    notify(&mut s, "thread/deleted", json!({"threadId":"keep"}));
    assert!(s.is_new());
    assert!(s.chat().draft.empty());
}

#[test]
fn collaboration_mode_is_frozen_and_can_be_cleared() {
    let (mut s, rx) = test_session();
    s.chat_mut().planning = Some(true);
    s.chat_mut().info.model = "local".into();
    s.chat_mut().info.effort = "medium".into();
    s.chat_mut().draft.text = "Investigate".into();
    s.submit();
    s.chat_mut().planning = Some(false);
    let start = rx.recv_timeout(TEST_WAIT).unwrap();
    response(&mut s, &start, json!({"thread":{"id":"thread"}}));
    let plan = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(
        plan["params"]["collaborationMode"],
        json!({"mode":"plan","settings":{"model":"local","reasoning_effort":"medium","developer_instructions":null}})
    );
    response(&mut s, &plan, json!({"turn":{"id":"first"}}));
    notify(
        &mut s,
        "turn/completed",
        json!({"threadId":"thread","turn":{"id":"first","status":"completed"}}),
    );
    s.chat_mut().draft.text = "Implement".into();
    s.submit();
    assert_eq!(
        rx.recv_timeout(TEST_WAIT).unwrap()["params"]["collaborationMode"]["mode"],
        "default"
    );
}
#[test]
fn stale_goal_result_cannot_undo_a_notification() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "t");
    s.get_goal();
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    notify(
        &mut s,
        "thread/goal/updated",
        json!({"threadId":"t","goal":{"objective":"New","status":"paused","tokensUsed":25,"timeUsedSeconds":4,"tokenBudget":500}}),
    );
    response(&mut s, &req, json!({"goal":null}));
    let goal = s.chat().goal.as_ref().unwrap();
    assert_eq!(
        (&goal.objective[..], goal.tokens, goal.seconds, goal.budget),
        ("New", 25, 4, Some(500))
    );
    s.set_goal(None, "active");
    let write = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(write["params"]["origin"], "user");
    response(
        &mut s,
        &write,
        json!({"goal":{"objective":"New","status":"active"}}),
    );
    s.clear_goal();
    let clear = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(clear["method"], "thread/goal/clear");
    response(&mut s, &clear, json!({"cleared":true}));
    assert!(s.chat().goal.is_none());
}
#[test]
fn file_matches_reject_outside_paths_and_late_results() {
    let (mut s, rx) = test_session();
    s.match_files(DEFAULT_PROJECT, "old");
    let a = rx.recv_timeout(TEST_WAIT).unwrap();
    s.match_files(DEFAULT_PROJECT, "now");
    let b = rx.recv_timeout(TEST_WAIT).unwrap();
    response(
        &mut s,
        &b,
        json!({"files":[{"path":"src/file.rs"},{"path":"../escape.rs"},{"path":"C:\\outside"},{"path":"folder","match_type":"directory"}]}),
    );
    response(&mut s, &a, json!({"files":[{"path":"older"}]}));
    assert_eq!(s.matches.files.len(), 1);
    assert_eq!(s.matches.files[0].0, "src/file.rs");
}
#[test]
fn text_search_keeps_the_server_snippet_and_falls_back_on_older_versions() {
    let (mut s, rx) = test_session();
    s.search_for("needle".into());
    let q = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(q["method"], "thread/search");
    assert_eq!(q["params"]["currentAccountOnly"], true);
    response(
        &mut s,
        &q,
        json!({"data":[{"thread":{"name":"A title","id":"id"},"snippet":"a needle in the text"}]}),
    );
    assert_eq!(s.search[0].snippet, "a needle in the text");
    s.search_for("another".into());
    let q = rx.recv_timeout(TEST_WAIT).unwrap();
    s.event(json!({"id":q["id"],"error":{"message":"unknown method"}}));
    let fallback = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(fallback["method"], "thread/list");
    response(
        &mut s,
        &fallback,
        json!({"data":[{"name":"another","id":"id-2"}]}),
    );
    assert_eq!(s.search[0].id, "id-2");
}

#[test]
fn project_list_preserves_order_and_ignores_old_responses() {
    let (mut s, rx) = test_session();
    s.projects();
    let old = rx.recv_timeout(TEST_WAIT).unwrap();
    s.projects();
    let first = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(first["params"]["sortKey"], "position");
    response(
        &mut s,
        &first,
        json!({"nextCursor":"more","data":[{"name":"A","id":"1","roots":[{"path":r"\\?\D:\First"},{"path":r"D:\Second"}]}]}),
    );
    let next = rx.recv_timeout(TEST_WAIT).unwrap();
    assert!(s.projects.items.is_empty());
    response(
        &mut s,
        &next,
        json!({"data":[{"name":"B","id":"2","roots":[{"path":r"D:\Third"}]}]}),
    );
    response(&mut s, &old, json!({"data":[]}));
    assert_eq!(s.projects.items.len(), 2);
    assert_eq!(s.projects.label("D:/first/"), "A");
    assert_eq!(s.projects.label(r"d:\second"), "A");
    let t = Thread::parse(&json!({"cwd":r"D:\Second","projectId":"2"}));
    assert_eq!(s.projects.root(&t), r"D:\Third");
    let x = Thread::parse(&json!({"cwd":r"D:\Second"}));
    assert_eq!(s.projects.root(&x), r"D:\First");
}

#[test]
fn read_receipt_never_retries_stale_revision() {
    let (mut s, rx) = test_session();
    s.index(false, false);
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    response(
        &mut s,
        &req,
        json!({"data":[{"id":"a","cwd":DEFAULT_PROJECT}],"readStates":{"a":{"revision":"v1","firstUnread":null}}}),
    );
    s.switch("a".into(), true);
    let history = rx.recv_timeout(TEST_WAIT).unwrap();
    response(&mut s, &history, json!({"data":[]}));
    assert!(rx.try_recv().is_err());
    s.mark_unread("a", "v1", true);
    let update = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(
        update["params"],
        json!({"threadId":"a","expectedRevision":"v1","operation":{"type":"unread"}})
    );
    notify(
        &mut s,
        "thread/readState/changed",
        json!({"threadId":"a","readState":{"revision":"v3","firstUnread":null}}),
    );
    response(
        &mut s,
        &update,
        json!({"readState":{"revision":"v2","firstUnread":{"turnId":"x"}}}),
    );
    assert!(!s.unread("a"));
    s.mark_unread("a", "v1", true);
    assert!(rx.try_recv().is_err());
    assert!(s.banner.is_some());
    notify(
        &mut s,
        "thread/status/changed",
        json!({"threadId":"a","status":{"type":"active","activeFlags":["waitingOnApproval"]}}),
    );
    assert!(s.threads[0].active && s.threads[0].waiting);
    notify(
        &mut s,
        "thread/status/changed",
        json!({"threadId":"a","status":{"type":"idle"}}),
    );
    assert!(!s.threads[0].active && !s.threads[0].waiting);
}

#[test]
fn queue_refresh_is_read_only_and_handles_late_responses() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "q");
    let row =
        json!({"clientUserMessageId":"client","id":"item","input":[{"type":"text","text":"wait"}]});
    s.load_queue("q");
    let first = rx.recv_timeout(TEST_WAIT).unwrap();
    notify(&mut s, "thread/queue/changed", json!({"threadId":"q"}));
    let recent = rx.recv_timeout(TEST_WAIT).unwrap();
    response(&mut s, &recent, json!({"data":[row]}));
    response(&mut s, &first, json!({"data":[]}));
    assert_eq!(s.chat().queue.rows[0].text(), "wait");
    assert!(
        rx.try_recv().is_err(),
        "merely reading a chat must not run queued work"
    );
    let stale = s.chat().queue.rows[0].clone();
    notify(&mut s, "thread/queue/changed", json!({"threadId":"q"}));
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    response(
        &mut s,
        &req,
        json!({"data":[{"clientUserMessageId":"client","id":"item","input":[{"type":"text","text":"edit"}]}]}),
    );
    s.remove_queued(&stale);
    assert!(rx.try_recv().is_err());
    assert_eq!(s.chat().queue.rows[0].text(), "edit");
}

#[test]
fn queue_rejection_restores_draft_with_new_input() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "q");
    s.chat_mut().turn = Some("work".into());
    s.chat_mut().draft.text = "test".into();
    s.chat_mut().draft.files.push("input.png".into());
    s.enqueue();
    let add = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(add["method"], "thread/queue/add");
    assert!(s.chat().draft.empty());
    s.chat_mut().draft.text = "another thought".into();
    s.event(json!({"id":add["id"],"error":{"code":-1,"message":"Queue disabled"}}));
    assert_eq!(s.chat().draft.text, "test\nanother thought");
    assert_eq!(s.chat().draft.files, vec!["input.png"]);
    assert!(s.chat().busy());
    assert!(!s.chat().queue.pending);
    s.enqueue();
    let _ = rx.recv_timeout(TEST_WAIT).unwrap();
    let _ = rx.recv_timeout(TEST_WAIT).unwrap();
    notify(&mut s, "local/disconnected", json!({"message":"lost"}));
    assert_eq!(s.chat().draft.text, "test\nanother thought");
    assert_eq!(s.chat().draft.files, vec!["input.png"]);
}

#[test]
fn editing_queue_preserves_non_text_items() {
    let photo = json!({"type":"localImage","path":"example.png","detail":"high"});
    let q=Queued::parse(&json!({"id":"q","clientUserMessageId":"u","input":[photo,{"type":"text","text":"hello","text_elements":[]}]})).unwrap();
    let input = q.with_text("edited\nline").unwrap();
    assert_eq!(input[0], photo);
    assert_eq!(input[1]["text"], "edited\nline");
    let q=Queued::parse(&json!({"id":"q","clientUserMessageId":"u","input":[{"type":"text","text":"pasted","text_elements":[{"placeholder":"x"}]}]})).unwrap();
    assert!(!q.editable());
    assert!(q.with_text("no").is_none());
}

#[test]
fn request_review_uses_the_existing_chat_and_leaves_draft_untouched() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "q");
    s.chat_mut().draft.text = "Draft for later".into();
    assert!(ReviewKind::Base.params("-a").is_none());
    assert!(ReviewKind::Commit.params("not-a-sha").is_none());
    assert!(ReviewKind::Instructions.params("").is_none());
    let params = ReviewKind::Base.params("main").unwrap();
    s.request_review(params);
    let resume = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(resume["method"], "thread/resume");
    assert!(s.chat().busy());
    response(&mut s, &resume, json!({}));
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(req["method"], "review/start");
    assert_eq!(
        req["params"],
        json!({"threadId":"q","delivery":"inline","target":{"type":"baseBranch","branch":"main"}})
    );
    response(
        &mut s,
        &req,
        json!({"reviewThreadId":"q","turn":{"id":"t"}}),
    );
    assert!(s.chat().busy());
    assert!(s.chat().pending_review.is_none());
    notify(
        &mut s,
        "turn/started",
        json!({"threadId":"q","turn":{"id":"review-worker"}}),
    );
    assert_eq!(s.chat().turn.as_deref(), Some("t"));
    notify(
        &mut s,
        "turn/completed",
        json!({"threadId":"q","turn":{"id":"t","status":"completed"}}),
    );
    assert_eq!(s.chat().draft.text, "Draft for later");
    assert!(!s.chat().busy());
    s.request_review(ReviewKind::Working.params("").unwrap());
    let next = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(next["method"], "review/start");
    s.event(json!({"id":next["id"],"error":{"message":"Review unavailable"}}));
    assert!(!s.chat().busy());
    assert_eq!(s.chat().draft.text, "Draft for later")
}

#[test]
fn tool_forms_validate_values_and_require_final_confirmation() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "q");
    server_event(
        &mut s,
        771,
        "mcpServer/elicitation/request",
        json!({"threadId":"q","serverName":"Demo","mode":"form","message":"Choose","requestedSchema":{
            "type":"object","required":["a","b","c"],"properties":{
                "a":{"type":"number","minimum":0,"maximum":15},
                "b":{"type":"array","items":{"anyOf":[{"title":"First","const":"one"},{"title":"Second","const":"two"}]},"minItems":1},
                "c":{"type":"boolean"},"d":{"type":"string"}
            }
        }}),
    );
    let first = s.request_key().unwrap();
    s.answer(true, String::new());
    assert!(rx.try_recv().is_err());
    s.form_step(&first, FormAction::Next("16".into()));
    assert_eq!(s.request_key().unwrap(), first);
    s.form_step(&first, FormAction::Next("3.5".into()));
    let second = s.request_key().unwrap();
    assert_ne!(second, first);
    s.form_step(&first, FormAction::Toggle(0));
    s.form_step(&second, FormAction::Next("".into()));
    assert_eq!(s.request_key().unwrap(), second);
    s.form_step(&second, FormAction::Toggle(1));
    s.form_step(&second, FormAction::Next("".into()));
    let third = s.request_key().unwrap();
    s.form_step(&third, FormAction::Toggle(1));
    s.form_step(&third, FormAction::Next("".into()));
    let fourth = s.request_key().unwrap();
    s.form_step(&fourth, FormAction::Skip);
    assert!(rx.try_recv().is_err());
    let review = s.request_key().unwrap();
    s.form_step(&review, FormAction::Back);
    s.form_step(&fourth, FormAction::Skip);
    s.respond_if_current(&review, true, String::new());
    let result = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(result["result"]["action"], "accept");
    assert_eq!(
        result["result"]["content"],
        json!({"a":3.5,"b":["two"],"c":false})
    )
}

#[test]
fn device_verification_and_unavailable_actions_are_not_silently_approved() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "q");
    server_event(
        &mut s,
        10,
        "mcpServer/elicitation/request",
        json!({"threadId":"q","serverName":"Demo","mode":"openai/userVerification","challenge":"fixture"}),
    );
    s.answer(true, String::new());
    assert!(rx.try_recv().is_err());
    s.answer(false, String::new());
    assert_eq!(
        rx.recv_timeout(TEST_WAIT).unwrap()["result"]["action"],
        "decline"
    );
    server_event(
        &mut s,
        11,
        "item/commandExecution/requestApproval",
        json!({"threadId":"q","availableDecisions":["cancel"]}),
    );
    s.answer(true, String::new());
    assert!(rx.try_recv().is_err());
    s.answer(false, String::new());
    assert_eq!(
        rx.recv_timeout(TEST_WAIT).unwrap()["result"]["decision"],
        "cancel"
    );
    server_event(
        &mut s,
        12,
        "mcpServer/elicitation/request",
        json!({"threadId":"q","mode":"url","url":"javascript:void(0)"}),
    );
    assert!(s.chat().requests[0].mcp_url().is_none());
    s.answer(true, String::new());
    assert!(rx.try_recv().is_err())
}

#[test]
fn search_pages_stay_with_latest_query_and_merge_each_id_once() {
    let (mut s, rx) = test_session();
    s.search_for("rust".into());
    let first = rx.recv_timeout(TEST_WAIT).unwrap();
    s.search_for("other".into());
    let _ = rx.recv_timeout(TEST_WAIT).unwrap();
    s.search_for("rust".into());
    let newest = rx.recv_timeout(TEST_WAIT).unwrap();
    let current = json!({"data":[{"thread":{"id":"a","name":"one"}}],"nextCursor":"page-2"});
    response(&mut s, &newest, current);
    response(
        &mut s,
        &first,
        json!({"data":[{"thread":{"id":"b","name":"wrong"}}]}),
    );
    assert_eq!(s.search[0].id, "a");
    s.load_more_search();
    let next = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(next["params"]["cursor"], "page-2");
    s.load_more_search();
    assert!(rx.try_recv().is_err());
    response(
        &mut s,
        &next,
        json!({"data":[{"thread":{"id":"a","name":"dupe"}},{"thread":{"id":"b","name":"more"}}]}),
    );
    assert_eq!(s.search.len(), 2);
    assert_eq!(s.search[1].title, "more");
    assert!(s.search_more.is_none());
}

#[test]
fn branching_from_user_prompt_starts_before_turn_without_losing_focus_or_auto_running() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "source");
    s.chat_mut().access = Access::Full;
    s.chat_mut()
        .messages
        .push(Message::new("first/p", Role::User, "Retain me for editing"));
    s.branch(Some("first/p"));
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(req["params"]["beforeTurnId"], "first");
    assert!(req["params"].get("lastTurnId").is_none());
    assert_eq!(req["params"]["sandbox"], "workspace-write");
    assert_eq!(req["params"]["deferGoalContinuation"], true);
    s.new_chat(String::new());
    let focus = s.active.clone();
    response(
        &mut s,
        &req,
        json!({"thread":{"id":"branch","cwd":DEFAULT_PROJECT}}),
    );
    assert_eq!(s.active, focus);
    assert_eq!(s.chats["branch"].draft.text, "Retain me for editing");
    assert!(rx.try_recv().is_err());
}
#[test]
fn plan_approval_checks_exact_revision_and_cancel_restores_original() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "t");
    const PLAN: &str = "1. Read the project";
    {
        let c = s.chat_mut();
        c.info.model = "local".into();
        c.messages.push(Message::new("t/pl", Role::Plan, PLAN));
        c.draft.text = "unsent".into();
        c.access = Access::ReadOnly;
    }
    assert!(!s.implement_plan("t/pl", "old", PLAN, true));
    assert!(rx.try_recv().is_err());
    assert!(s.implement_plan("t/pl", PLAN, "Edited plan", true));
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(req["params"]["sandbox"], "read-only");
    response(
        &mut s,
        &req,
        json!({"thread":{"id":"approval","cwd":DEFAULT_PROJECT}}),
    );
    let prepare = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(prepare["method"], "thread/prepareApprovedPlan");
    assert_eq!(prepare["params"]["markdown"], "Edited plan");
    s.stop("approval".into());
    response(&mut s, &prepare, json!({"prompt":"Should not run"}));
    assert!(rx.try_recv().is_err());
    assert_eq!(s.chat().draft.text, "Edited plan");
    assert!(!s.chat().busy());
    assert_eq!(s.chats["t"].draft.text, "unsent");
}
#[test]
fn same_thread_plan_keeps_current_draft_and_access() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "t");
    let c = s.chat_mut();
    c.resumed = true;
    c.access = Access::ReadOnly;
    c.planning = Some(true);
    c.info.model = "test".into();
    c.messages.push(Message::new("p", Role::Plan, "one"));
    c.draft.text = "unsent".into();
    assert!(s.implement_plan("p", "one", "two", false));
    let request = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(request["method"], "turn/start");
    assert_eq!(request["params"]["collaborationMode"]["mode"], "default");
    assert_eq!(request["params"]["sandboxPolicy"]["type"], "readOnly");
    assert!(
        request["params"]["input"][0]["text"]
            .as_str()
            .unwrap()
            .contains("two")
    );
    assert_eq!(s.chat().draft.text, "unsent");
}

#[test]
fn refreshing_reconciles_latest_turns_without_losing_drafts_or_older_pages() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "current");
    let turn = |id: &str, text: &str| json!({"id":id,"items":[{"id":"message","type":"agentMessage","text":text}]});
    s.chat_mut().merge_older(
        &json!({"data":[turn("b","old answer"),turn("a","earlier")],"nextCursor":"more"}),
    );
    s.chat_mut().draft.text = "unsubmitted".into();
    s.refresh(true);
    let index = rx.recv_timeout(TEST_WAIT).unwrap();
    let latest = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(index["method"], "thread/list");
    assert_eq!(latest["method"], "thread/turns/list");
    assert_eq!(latest["params"]["threadId"], "current");
    response(
        &mut s,
        &latest,
        json!({"data":[turn("c","new answer"),turn("b","updated answer")],"nextCursor":"partial"}),
    );
    response(
        &mut s,
        &index,
        json!({"data":[{"id":"current","name":"New title","updatedAt":123}]}),
    );
    assert_eq!(
        s.chat()
            .messages
            .iter()
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>(),
        ["earlier", "updated answer", "new answer"]
    );
    assert_eq!(s.chat().older.as_deref(), Some("more"));
    assert_eq!(s.chat().draft.text, "unsubmitted");
    assert_eq!(s.chat().info.title, "New title");
    s.refresh(false);
    let _ = rx.recv_timeout(TEST_WAIT).unwrap();
    let late = rx.recv_timeout(TEST_WAIT).unwrap();
    notify(
        &mut s,
        "item/agentMessage/delta",
        json!({"threadId":"current","turnId":"d","itemId":"message","delta":"live"}),
    );
    response(&mut s, &late, json!({"data":[turn("b","late snapshot")]}));
    assert_eq!(s.chat().messages.last().unwrap().text, "live");
    assert_eq!(s.chat().messages.len(), 4);
    s.chat_mut().turn = Some("d".into());
    s.refresh(true);
    assert!(rx.try_recv().is_err());
}
#[test]
fn archive_and_sidebar_requests_keep_their_own_revision_and_pagination() {
    let (mut s, rx) = test_session();
    s.index(false, false);
    let one = rx.recv_timeout(TEST_WAIT).unwrap();
    s.index(false, false);
    let two = rx.recv_timeout(TEST_WAIT).unwrap();
    s.index(true, false);
    let archived = rx.recv_timeout(TEST_WAIT).unwrap();
    response(
        &mut s,
        &two,
        json!({"data":[{"id":"visible","name":"Current"}],"nextCursor":"a"}),
    );
    response(
        &mut s,
        &one,
        json!({"data":[{"id":"stale","name":"Stale"}]}),
    );
    assert!(s.listing);
    assert_eq!(s.threads[0].id, "visible");
    response(
        &mut s,
        &archived,
        json!({"data":[{"id":"archived","name":"Past"}]}),
    );
    assert!(!s.listing && s.archived[0].archived);
    s.index(false, true);
    let next = rx.recv_timeout(TEST_WAIT).unwrap();
    response(
        &mut s,
        &next,
        json!({"data":(0..105).map(|n|json!({"id":format!("n{n}")})).collect::<Vec<_>>(),"nextCursor":"b"}),
    );
    s.refresh(false);
    let request = rx.recv_timeout(TEST_WAIT).unwrap();
    response(
        &mut s,
        &request,
        json!({"data":[{"id":"new","name":"Now","updatedAt":99},{"id":"visible","name":"Earlier"}],"nextCursor":"a"}),
    );
    assert_eq!(s.threads.len(), 107);
    assert_eq!(s.more.as_deref(), Some("b"));
    assert_eq!(s.threads[0].id, "new");
}

#[test]
fn markdown_fetches_all_pages_in_order_without_changing_chat() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "a");
    s.chat_mut().draft.text = "private draft".into();
    s.chat_mut().older = Some("still-here".into());
    s.request_transcript(true);
    let first = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(first["params"]["threadId"], "a");
    assert_eq!(first["params"]["sortDirection"], "desc");
    assert!(first["params"]["cursor"].is_null());
    let middle = json!({"id":"b","items":[
        {"id":"1","type":"userMessage","content":[{"type":"text","text":"مرحبا"},{"type":"localImage","path":"D:\\private\\test.png"}]},
        {"type":"commandExecution","command":"unshared log"},
        {"id":"2","type":"agentMessage","text":"Second response"}]});
    response(
        &mut s,
        &first,
        json!({"data":[{"id":"c","items":[{"type":"plan","text":"A plan"}]},middle],"nextCursor":"c1"}),
    );
    assert!(s.take_transcript().is_none());
    let older = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(older["params"]["cursor"], "c1");
    response(
        &mut s,
        &older,
        json!({"data":[middle,{"id":"a","items":[{"type":"reasoning","summary":["private"]},{"id":"2","type":"agentMessage","text":"First response"}]}]}),
    );
    assert_eq!(s.take_transcript(),Some((true,"**Codex**\n\nFirst response\n\n**You**\n\nمرحبا\n▧ test.png\n\n**Codex**\n\nSecond response\n\n**Plan**\n\nA plan\n".to_owned())));
    assert!(!s.reading_transcript() && s.chat().messages.is_empty());
    assert_eq!(s.chat().draft.text, "private draft");
    assert_eq!(s.chat().older.as_deref(), Some("still-here"));
}
#[test]
fn stale_failed_and_looping_exports_cannot_write_to_clipboard() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "a");
    s.request_transcript(false);
    let late = rx.recv_timeout(TEST_WAIT).unwrap();
    s.request_transcript(true);
    let another = rx.recv_timeout(TEST_WAIT).unwrap();
    let entry = json!({"data":[{"id":"aa","items":[{"type":"agentMessage","text":"An answer"}]}]});
    response(&mut s, &late, entry.clone());
    assert!(s.take_transcript().is_none() && s.reading_transcript());
    s.new_chat(String::new());
    s.switch("a".into(), true);
    response(&mut s, &another, entry);
    assert!(s.take_transcript().is_none() && !s.reading_transcript());
    s.request_transcript(false);
    for _ in 0..2 {
        response(
            &mut s,
            &rx.recv_timeout(TEST_WAIT).unwrap(),
            json!({"data":[],"nextCursor":"same"}),
        )
    }
    assert!(s.take_transcript().is_none() && !s.reading_transcript() && s.banner.is_some());
    s.banner = None;
    s.request_transcript(false);
    response(
        &mut s,
        &rx.recv_timeout(TEST_WAIT).unwrap(),
        json!({"data":[{"id":"truncated"}]}),
    );
    assert!(s.take_transcript().is_none() && !s.reading_transcript() && s.banner.is_some());
}

#[test]
fn command_output_survives_oversized_initial_records_and_many_deltas() {
    let item = json!({"type":"commandExecution","id":"cmd","command":"test","aggregatedOutput":"⭐".repeat(70000)+"end"});
    let mut chat = Chat::new(Thread::default());
    chat.push(Message::parse(&item).unwrap());
    assert!(chat.messages[0].detail.ends_with("⭐end"));
    for _ in 0..6500 {
        chat.delta("cmd", Role::Tool, "中🪶abcdefghijk")
    }
    chat.delta("cmd", Role::Tool, "\nFinal result!");
    let msg = &chat.messages[0];
    assert!(msg.detail.starts_with("[… earlier output omitted …]"));
    assert!(msg.detail.ends_with("🪶abcdefghijk\nFinal result!"));
    assert!(msg.detail.len() <= 96 * 1024);
    assert!(msg.output_revision > 6500);
}
#[test]
fn stale_model_or_effort_is_reconciled_for_this_draft_and_the_next() {
    for swap in [false, true] {
        let (mut session, rx) = test_session();
        session.prefs.model = "retired".into();
        session.prefs.effort = "impossible".into();
        session.new_chat(DEFAULT_PROJECT.into());
        session.event(json!({"id":1,"result":{}}));
        let calls: Vec<_> = rx.try_iter().collect();
        let config = calls.iter().find(|r| r["method"] == "config/read").unwrap();
        let models = calls.iter().find(|r| r["method"] == "model/list").unwrap();
        let list = json!({"data":[{"model":"fresh","isDefault":true,"defaultReasoningEffort":"low",
                "supportedReasoningEfforts":[{"reasoningEffort":"low"}]}]});
        if swap {
            response(&mut session, models, list.clone())
        }
        response(&mut session, config, json!({"config":{}}));
        if !swap {
            response(&mut session, models, list)
        }
        assert_eq!(session.chat().info.model, "fresh");
        assert_eq!(session.chat().info.effort, "low");
        session.new_chat(DEFAULT_PROJECT.into());
        assert_eq!(session.chat().info.model, "fresh");
        session.chat_mut().draft.text = "hello".into();
        session.submit();
        let sent = rx.recv_timeout(TEST_WAIT).unwrap();
        assert_eq!(sent["params"]["model"], "fresh");
    }
}

#[test]
fn unconfirmed_temporary_thread_never_receives_the_draft() {
    let (mut s, rx) = test_session();
    s.new_temporary();
    s.chat_mut().info.cwd = DEFAULT_PROJECT.into();
    s.chat_mut().draft.text = "Do not persist this".into();
    s.submit();
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(req["method"], "thread/start");
    assert_eq!(req["params"]["ephemeral"], true);
    response(
        &mut s,
        &req,
        json!({"thread":{"id":"wrong","ephemeral":false}}),
    );
    assert_eq!(
        rx.recv_timeout(TEST_WAIT).unwrap()["method"],
        "thread/unsubscribe"
    );
    assert!(rx.try_recv().is_err());
    assert!(s.is_new());
    assert_eq!(s.chat().draft.text, "Do not persist this");
    assert!(s.chat().notice.is_some());
    assert!(s.threads.is_empty());
}
#[test]
fn side_question_does_not_copy_access_or_switch_the_parent_or_resume_after_disconnect() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "parent");
    s.chat_mut().access = Access::Full;
    s.chat_mut().draft.text = "unsent parent".into();
    let slot = s.side_chat(false).unwrap();
    let (temp, c) = s.temporary_slot(&slot).unwrap();
    assert_eq!(c.access, Access::ReadOnly);
    let temp = temp.to_owned();
    s.chats.get_mut(&temp).unwrap().draft.text = "side question".into();
    s.submit_side(&slot);
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(req["method"], "thread/fork");
    assert_eq!(req["params"]["threadId"], "parent");
    assert_eq!(req["params"]["ephemeral"], true);
    assert_eq!(req["params"]["sandbox"], "read-only");
    assert!(req["params"].get("deferGoalContinuation").is_none());
    assert!(!s.release_temporary(&slot));
    response(
        &mut s,
        &req,
        json!({"thread":{"id":"ephemeral","ephemeral":true,"path":null}}),
    );
    let send = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(send["params"]["threadId"], "ephemeral");
    assert_eq!(send["params"]["input"][0]["text"], "side question");
    assert_eq!(send["params"]["sandboxPolicy"]["type"], "readOnly");
    response(&mut s, &send, json!({"turn":{"id":"turn"}}));
    assert_eq!(s.active, "parent");
    assert_eq!(s.chat().draft.text, "unsent parent");
    assert_eq!(s.threads.len(), 1);
    notify(&mut s, "local/disconnected", json!({"message":"offline"}));
    s.ready = true;
    s.chats.get_mut("ephemeral").unwrap().draft.text = "try again".into();
    s.submit_side(&slot);
    assert!(rx.try_recv().is_err());
    assert_eq!(s.chats["ephemeral"].draft.text, "try again");
    assert!(
        s.chats["ephemeral"]
            .notice
            .as_deref()
            .unwrap()
            .contains("expired")
    );
    assert!(s.release_temporary(&slot));
    assert!(!s.chats.contains_key("ephemeral"));
}
#[test]
fn paged_occurrences_and_out_of_order_cursor_responses_do_not_replace_live_history() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "active");
    let page = |turn: &str, next: Option<&str>| {
        json!({"data":[{"itemId":"msg","turnId":turn,"snippet":"red fox",
        "snippetMatchRange":{"start":4,"end":7},"turnCursor":format!("at-{turn}")}],"nextCursor":next})
    };
    s.chat_mut().older = Some("previous".into());
    s.chat_mut()
        .push(Message::new("now", Role::User, "not a match"));
    s.find_in_chat("earlier".into());
    let outdated = rx.recv_timeout(TEST_WAIT).unwrap();
    s.find_in_chat("fox".into());
    let first = rx.recv_timeout(TEST_WAIT).unwrap();
    response(&mut s, &outdated, page("old", None));
    assert!(s.found.hits.is_empty());
    response(&mut s, &first, page("one", Some("next")));
    let one = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(one["params"]["cursor"], "at-one");
    s.move_find(false);
    let next = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(next["params"]["cursor"], "next");
    response(&mut s, &next, page("two", None));
    let two = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(s.found.active().unwrap().id, "two/msg");
    let turn = |id: &str| json!({"data":[{"id":id,"items":[{"type":"agentMessage","text":"red fox","id":"msg"}]}]});
    response(&mut s, &two, turn("two"));
    response(&mut s, &one, turn("one"));
    assert_eq!(s.found.earlier.as_ref().unwrap()[0].id, "two/msg");
    assert_eq!(s.chat().messages[0].id, "now");
    assert_eq!(s.chat().older.as_deref(), Some("previous"));
    s.move_find(true);
    let late = rx.recv_timeout(TEST_WAIT).unwrap();
    s.stop_find();
    response(&mut s, &late, turn("one"));
    assert!(s.found.hits.is_empty() && s.found.earlier.is_none());
}

#[test]
fn session_decisions_require_current_request_and_are_never_sent_for_managed_checks() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "t");
    let states = json!(["accept", "acceptForSession", "decline", "cancel"]);
    server_event(
        &mut s,
        1,
        "item/commandExecution/requestApproval",
        json!({"threadId":"t","kind":"humanCommand","command":"cargo check","availableDecisions":states}),
    );
    let first = s.request_key().unwrap();
    assert!(!s.grant_session(&first));
    assert!(rx.try_recv().is_err());
    assert!(s.respond_if_current(&first, true, String::new()));
    assert_eq!(
        rx.recv_timeout(TEST_WAIT).unwrap(),
        json!({"id":1,"result":{"decision":"accept"}})
    );
    server_event(
        &mut s,
        2,
        "item/commandExecution/requestApproval",
        json!({"threadId":"t","kind":"command","availableDecisions":states,"networkApprovalContext":{"protocol":"https","host":"example.org"}}),
    );
    let next = s.request_key().unwrap();
    assert!(!s.grant_session(&first));
    assert!(rx.try_recv().is_err());
    let item = s.chat().requests.front().unwrap().approval(s.chat());
    assert!(item.title.contains("example.org") && item.code.is_none());
    assert_eq!(item.details[0].1, "https://example.org");
    assert!(s.grant_session(&next));
    assert_eq!(
        rx.recv_timeout(TEST_WAIT).unwrap(),
        json!({"id":2,"result":{"decision":"acceptForSession"}})
    );
    assert!(!s.grant_session(&next));
    server_event(
        &mut s,
        3,
        "item/commandExecution/requestApproval",
        json!({"threadId":"t","kind":"writeStdin","command":"y","availableDecisions":["accept","cancel"]}),
    );
    assert_eq!(
        s.chat().requests.front().unwrap().approval(s.chat()).kind,
        "Ввод в терминал"
    );
    assert_eq!(
        s.chat().requests.front().unwrap().negative_label(),
        "Отменить ход"
    );
    assert!(!s.grant_session(&s.request_key().unwrap()));
    s.answer(false, String::new());
    assert_eq!(
        rx.recv_timeout(TEST_WAIT).unwrap()["result"]["decision"],
        "cancel"
    );
}
#[test]
fn permission_card_names_each_grant_and_uses_only_the_requested_scope() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "t");
    let perms = json!({"network":{"enabled":true},"fileSystem":{"entries":[{"access":"read","path":{"type":"path","path":DEFAULT_PROJECT}}]}});
    for session in [false, true] {
        server_event(
            &mut s,
            10,
            "item/permissions/requestApproval",
            json!({"threadId":"t","permissions":perms,"cwd":DEFAULT_PROJECT}),
        );
        let info = s.chat().requests.front().unwrap().approval(s.chat());
        assert!(
            info.details
                .contains(&("Чтение".into(), DEFAULT_PROJECT.into()))
        );
        assert!(
            info.details
                .contains(&("Доступ к сети".into(), "Запрошен".into()))
        );
        if session {
            assert!(s.grant_session(&s.request_key().unwrap()))
        } else {
            s.answer(true, String::new())
        }
        let result = rx.recv_timeout(TEST_WAIT).unwrap();
        assert_eq!(result["result"]["permissions"], perms);
        assert_eq!(
            result["result"]["scope"],
            if session { "session" } else { "turn" }
        );
    }
    server_event(
        &mut s,
        11,
        "item/fileChange/requestApproval",
        json!({"threadId":"t","grantRoot":DEFAULT_PROJECT}),
    );
    let q = s.chat().requests.front().unwrap();
    assert_eq!(q.one_time_label(), "Выдать запрошенный доступ");
    assert!(q.session_scope().is_none());
}
#[test]
fn previous_question_prevents_sending_superseded_responses_or_redisplaying_secret_answers() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "t");
    server_event(
        &mut s,
        14,
        "item/tool/requestUserInput",
        json!({"threadId":"t","questions":[{"id":"name"},{"id":"one-time","isSecret":true},{"id":"comment"}]}),
    );
    s.answer(true, "before".into());
    s.answer(true, "private fixture".into());
    s.previous_question(&s.request_key().unwrap());
    assert_eq!(s.chat().requests.front().unwrap().previous_answer(), "");
    s.previous_question(&s.request_key().unwrap());
    assert_eq!(
        s.chat().requests.front().unwrap().previous_answer(),
        "before"
    );
    assert!(rx.try_recv().is_err());
    s.answer(true, "after".into());
    s.answer(false, String::new());
    assert_eq!(
        rx.recv_timeout(TEST_WAIT).unwrap()["result"]["answers"],
        json!({"name":{"answers":["after"]}})
    );
}

#[test]
fn clear_activity_marks_only_the_conversations_seen_at_confirmation() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "first");
    open(&mut s, &rx, "second");
    open(&mut s, &rx, "last");
    let unread = |s: &mut Session, id: &str, revision: &str| {
        notify(
            s,
            "thread/readState/changed",
            json!({"threadId":id,"readState":{"revision":revision,"firstUnread":{"turnId":"reply"}}}),
        )
    };
    unread(&mut s, "first", "v1");
    unread(&mut s, "second", "v2");
    let captured = s.unread_snapshot();
    assert_eq!(captured.len(), 2);
    assert!(s.priority(&s.threads[0]));
    assert!(!s.priority(&s.threads[2]));
    unread(&mut s, "first", "v3");
    unread(&mut s, "last", "v4");
    assert_eq!(s.clear_unreads(captured), 1);
    let request = rx.try_recv().unwrap();
    assert_eq!(request["method"], "thread/readState/update");
    assert_eq!(
        request["params"],
        json!({"threadId":"second","expectedRevision":"v2","operation":{"type":"read"}})
    );
    assert!(rx.try_recv().is_err());
    response(
        &mut s,
        &request,
        json!({"readState":{"revision":"v5","firstUnread":null}}),
    );
    assert!(s.unread("first") && !s.unread("second") && s.unread("last"));
    let stale = s.unread_snapshot();
    s.account_epoch += 1;
    assert_eq!(s.clear_unreads(stale), 0);
    assert!(rx.try_recv().is_err());
}

#[test]
fn local_activity_does_not_hide_a_later_turn() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "t");
    s.chat_mut().unread = true;
    let snapshot = s.unread_snapshot();
    s.chat_mut().timeline_revision += 1;
    assert_eq!(s.clear_unreads(snapshot), 0);
    assert!(s.unread("t"));
    assert_eq!(s.clear_unreads(s.unread_snapshot()), 1);
    assert!(!s.unread("t"));
    assert!(rx.try_recv().is_err());
}

#[test]
fn skill_inventory_follows_folders_and_rejects_stale_selections() {
    let (mut session, rx) = test_session();
    session.skills();
    let old = rx.recv_timeout(TEST_WAIT).unwrap();
    let skill = |path: &str| {
        json!({"data":[{"skills":[{"name":"example","description":"locally installed","scope":"user","path":path,"enabled":true},
        {"name":"disabled","scope":"repo","path":r"D:\disabled\SKILL.md","enabled":false}]}]})
    };
    session.chat_mut().info.cwd = r"D:\Next".into();
    session.skills();
    let new = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(new["params"]["cwds"][0], r"D:\Next");
    let path = r"D:\Next\example\SKILL.md";
    response(&mut session, &new, skill(path));
    response(&mut session, &old, skill(r"C:\previous\SKILL.md"));
    assert_eq!(session.extensions.skills.len(), 2);
    assert_eq!(session.skills.len(), 1);
    assert_eq!(session.skills[0].path, path);
    session.change_skill(r"C:\previous\SKILL.md", false);
    session.change_skill(path, true);
    assert!(rx.try_recv().is_err());
    session.change_skill(path, false);
    let write = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(write["method"], "skills/config/write");
    assert_eq!(write["params"]["path"], path);
    session.change_skill(path, false);
    assert!(rx.try_recv().is_err());
    response(&mut session, &write, json!({"effectiveEnabled":true}));
    assert!(session.extensions.skill_error.is_some());
    let read = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(read["params"]["forceReload"], true);
    response(&mut session, &read, skill(path));
    assert!(session.extensions.skill_error.is_some() && session.extensions.changing.is_none());
    session.chat_mut().info.cwd = r"D:\Moved".into();
    session.change_skill(path, false);
    assert!(rx.try_recv().is_err())
}
#[test]
fn server_inventory_guards_pagination_and_reloads_only_on_request() {
    let (mut session, rx) = test_session();
    session.server_status();
    let stale = rx.recv_timeout(TEST_WAIT).unwrap();
    session.server_status();
    let first = rx.recv_timeout(TEST_WAIT).unwrap();
    let sample = json!({"data":[{"name":"alpha","httpUrl":"hidden","authStatus":"oAuth","runtimeStatus":"connected",
        "resources":[{"uri":"hidden"}],"tools":{"open_file":{"inputSchema":{},"description":"Open a file"}}}],"nextCursor":"next"});
    response(&mut session, &stale, sample.clone());
    assert!(
        session.extensions.servers.is_empty()
            && session.extensions.reading
            && rx.try_recv().is_err()
    );
    response(&mut session, &first, sample.clone());
    let page = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(page["params"]["cursor"], "next");
    response(&mut session, &page, sample);
    assert!(!session.extensions.reading && session.extensions.server_error.is_some());
    assert_eq!(session.extensions.servers.len(), 1);
    let data = &session.extensions.servers[0];
    assert_eq!(
        (&data.name, &data.runtime, &data.auth),
        (
            &"alpha".to_string(),
            &"Connected".to_string(),
            &"OAuth".to_string()
        )
    );
    assert_eq!(data.tools[0].0, "open_file");
    assert_eq!(data.resources, 1);
    assert!(rx.try_recv().is_err());
    session.reload_servers();
    let reload = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(reload["method"], "config/mcpServer/reload");
    response(&mut session, &reload, json!({}));
    let read = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(read["method"], "mcpServerStatus/list");
    response(&mut session, &read, json!({"data":[]}));
    assert!(
        session.extensions.servers.is_empty()
            && session.extensions.server_error.is_none()
            && !session.extensions.reading
    );
}
#[test]
fn plugin_details_follow_the_selected_marketplace() {
    let (mut session, rx) = test_session();
    session.plugins();
    let all = rx.recv_timeout(TEST_WAIT).unwrap();
    let _ = rx.recv_timeout(TEST_WAIT).unwrap();
    response(
        &mut session,
        &all,
        json!({"marketplaces":[{"name":"local","path":r"D:\Sample\market.json","plugins":[{"installed":true,"enabled":true,"name":"first"}]},
        {"name":"remote","plugins":[{"installed":true,"enabled":true,"name":"second","interface":{"defaultPrompt":["Hello"]}}]}]}),
    );
    session.inspect_plugin("plugin://first@local");
    let a = rx.recv_timeout(TEST_WAIT).unwrap();
    session.inspect_plugin("plugin://second@remote");
    let b = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(a["params"]["marketplacePath"], r"D:\Sample\market.json");
    assert!(a["params"].get("remoteMarketplaceName").is_none());
    assert_eq!(b["params"]["remoteMarketplaceName"], "remote");
    assert!(b["params"].get("marketplacePath").is_none());
    response(&mut session, &a, json!({"plugin":{"description":"Old"}}));
    assert!(!session.extensions.plugins[0].loaded);
    response(
        &mut session,
        &b,
        json!({"plugin":{"description":"Current","mcpServers":["example"],"skills":[{"name":"explain"}]}}),
    );
    let p = &session.extensions.plugins[1];
    assert!(p.loaded);
    assert_eq!(p.description, "Current");
    assert_eq!(p.skills, ["explain"]);
    assert_eq!(p.servers, ["example"]);
    assert_eq!(p.starters, ["Hello"])
}

#[test]
fn file_snapshot_patch_update_and_history_remain_separate_from_live_diff() {
    let (mut state, rx) = test_session();
    open(&mut state, &rx, "chosen");
    let item = json!({"type":"fileChange","id":"file-1","status":"inProgress","changes":[]});
    let begun = json!({"threadId":"chosen","turnId":"t1","item":item});
    notify(&mut state, "item/started", begun);
    let changes = json!([{"path":"src/lib.rs","kind":{"type":"update"},"diff":"@@ -8,2 +8,2 @@\n hello\n-old\n+new\n"},
        {"path":"src/old.rs","kind":{"type":"delete"},"diff":"removed\n"}]);
    let data = json!({"threadId":"chosen","turnId":"t1","itemId":"file-1","changes":changes});
    notify(&mut state, "item/fileChange/patchUpdated", data.clone());
    let original = state
        .chat()
        .messages
        .last()
        .unwrap()
        .edits
        .as_ref()
        .unwrap();
    assert_eq!(original.files.len(), 2);
    assert_eq!(original.removed, 2);
    let finished =
        json!({"type":"fileChange","id":"file-1","status":"completed","changes":changes});
    notify(
        &mut state,
        "item/completed",
        json!({"threadId":"chosen","turnId":"t1","item":finished}),
    );
    notify(
        &mut state,
        "item/fileChange/patchUpdated",
        json!({"changes":[],"threadId":"chosen","turnId":"t1","itemId":"file-1"}),
    );
    notify(
        &mut state,
        "turn/diff/updated",
        json!({"threadId":"chosen","turnId":"t2","diff":"Latest turn"}),
    );
    assert_eq!(state.chat().messages.len(), 1);
    let row = &state.chat().messages[0];
    assert!(!row.running && row.text == "Edited 2 files");
    let patch = workspace::review::Patch::for_message(DEFAULT_PROJECT, row.edits.as_ref().unwrap());
    assert_eq!(patch.files.len(), 2);
    assert_eq!(patch.files[1].flag, "Deleted");
    assert_eq!(patch.files[0].lines.last().unwrap().right, Some(9));
    assert_eq!((patch.added, patch.removed), (1, 2));
    assert_eq!(state.chat().diff, "Latest turn");
    let mut earlier = Chat::default();
    earlier.merge_older(&json!({"data":[{"id":"t1","items":[finished]}]}));
    assert_eq!(earlier.messages[0].edits.as_ref().unwrap().files.len(), 2)
}

#[test]
fn agent_history_is_read_only_and_never_leaks_between_workers() {
    let (mut session, rx) = test_session();
    open(&mut session, &rx, "parent");
    session.chat_mut().draft.text = "Private draft".into();
    let started = json!({"threadId":"parent","turnId":"1","item":{"type":"collabAgentToolCall","tool":"spawnAgent","id":"item","status":"completed","prompt":"Check the layout","receiverThreadIds":["x","y"],"agentsStates":{"x":{"status":"running"},"y":{"status":"completed","message":"Finished"}}}});
    notify(&mut session, "item/completed", started);
    assert_eq!(session.chat().messages.last().unwrap().workers.len(), 2);
    session.load_agents();
    let list = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(list["method"], "thread/list");
    assert_eq!(list["params"]["ancestorThreadId"], "parent");
    notify(
        &mut session,
        "thread/status/changed",
        json!({"threadId":"x","status":{"type":"active","activeFlags":["waitingOnApproval"]}}),
    );
    response(
        &mut session,
        &list,
        json!({"data":[
        {"id":"x","agentNickname":"Layout","status":{"type":"idle"}},
        {"id":"y","agentRole":"Agent","status":{"type":"notLoaded"}}]}),
    );
    assert_eq!(session.workers.agents.len(), 2);
    assert_eq!(session.workers.agents[0].name, "Layout");
    assert_eq!(
        session.workers.agents[0].status,
        crate::model::agents::Status::Waiting
    );
    assert_eq!(session.workers.agents[1].answer, "Finished");
    session.inspect_agent("missing");
    assert!(rx.try_recv().is_err());
    session.inspect_agent("x");
    let x = rx.recv_timeout(TEST_WAIT).unwrap();
    session.inspect_agent("y");
    let y = rx.recv_timeout(TEST_WAIT).unwrap();
    for call in [&x, &y] {
        assert_eq!(call["method"], "thread/turns/list");
        assert_eq!(call["params"]["itemsView"], "full")
    }
    let result = |v: &str| json!({"data":[{"id":"turn","items":[{"type":"agentMessage","id":"msg","text":v}]}],"nextCursor":"more"});
    response(&mut session, &x, result("stale"));
    assert!(session.workers.timeline.messages.is_empty());
    response(&mut session, &y, result("selected"));
    assert_eq!(session.workers.timeline.messages[0].text, "selected");
    session.agent_history(true);
    let older = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(older["params"]["cursor"], "more");
    response(&mut session, &older, result("repeat"));
    assert!(session.workers.timeline.older.is_none());
    notify(
        &mut session,
        "item/agentMessage/delta",
        json!({"threadId":"y","turnId":"next","itemId":"stream","delta":"More"}),
    );
    assert_eq!(session.workers.timeline.messages.len(), 2);
    assert_eq!(session.active, "parent");
    assert_eq!(session.chat().messages.len(), 1);
    assert_eq!(session.chat().draft.text, "Private draft");
    assert!(rx.try_recv().is_err());
}
#[test]
fn subagent_activities_parse_all_states_and_do_not_claim_a_role_for_a_user() {
    let event = |kind: &str| {
        Message::parse(&json!({"type":"subAgentActivity","id":"one","agentPath":"/root/layout","agentThreadId":"thread","kind":kind})).unwrap()
    };
    assert!(event("started").workers[0].status.active());
    assert_eq!(
        event("interrupted").workers[0].status.label(),
        "Interrupted"
    );
    assert_eq!(event("completed").text, "Finished Layout");
    assert_eq!(event("completed").worker_action, Some("{} finished"));
    let interaction = event("interacted");
    assert!(crate::model::is_worker_message(&interaction));
    assert!(interaction.workers[0].status_unconfirmed);
    let sent = Message::parse(&json!({
        "type": "collabAgentToolCall", "id": "two", "tool": "send_input",
        "status": "completed", "receiverThreadIds": ["thread"],
        "agentsStates": {"thread": {"status": "completed"}}
    }))
    .unwrap();
    assert!(crate::model::is_worker_message(&sent));
    assert!(sent.workers[0].status_unconfirmed);
    assert_eq!(event("started").role, Role::Tool);
}

#[test]
fn completed_close_does_not_reuse_the_pre_close_status_and_partial_wait_preserves_peers() {
    use crate::model::agents::Status;
    let (mut session, rx) = test_session();
    open(&mut session, &rx, "parent");
    session.load_agents();
    let list = rx.recv_timeout(TEST_WAIT).unwrap();
    response(&mut session, &list, json!({"data":[]}));
    let deliver = |session: &mut Session, item| {
        notify(
            session,
            "item/completed",
            json!({"threadId":"parent","turnId":"parent-turn","item":item}),
        )
    };
    deliver(
        &mut session,
        json!({"type":"collabAgentToolCall","tool":"spawnAgent",
        "id":"spawn","status":"completed","receiverThreadIds":["a","b"]}),
    );
    deliver(
        &mut session,
        json!({"type":"collabAgentToolCall","tool":"wait",
        "id":"wait","status":"completed","receiverThreadIds":["a","b"],
        "agentsStates":{"a":{"status":"completed"}}}),
    );
    assert_eq!(session.workers.agents[0].status, Status::Done);
    assert_eq!(session.workers.agents[1].status, Status::Working);
    deliver(
        &mut session,
        json!({"type":"collabAgentToolCall","tool":"closeAgent",
        "id":"close","status":"completed","receiverThreadIds":["b"],
        "agentsStates":{"b":{"status":"running"}}}),
    );
    notify(
        &mut session,
        "thread/status/changed",
        json!({"threadId":"b","status":{"type":"idle"}}),
    );
    assert_eq!(session.workers.agents[1].status, Status::Closed);
}

#[test]
fn a_late_child_completion_does_not_finish_its_newer_turn() {
    use crate::model::agents::Status;
    let (mut session, rx) = test_session();
    open(&mut session, &rx, "parent");
    session.load_agents();
    let request = rx.recv_timeout(TEST_WAIT).unwrap();
    response(
        &mut session,
        &request,
        json!({"data":[{"id":"child","status":{"type":"idle"}}]}),
    );
    notify(
        &mut session,
        "turn/started",
        json!({"threadId":"child","turn":{"id":"new","status":"inProgress"}}),
    );
    notify(
        &mut session,
        "turn/completed",
        json!({"threadId":"child","turn":{"id":"old","status":"completed"}}),
    );
    assert_eq!(session.workers.agents[0].status, Status::Working);
    notify(
        &mut session,
        "turn/completed",
        json!({"threadId":"child","turn":{"id":"new","status":"completed"}}),
    );
    assert_eq!(session.workers.agents[0].status, Status::Done);
}

#[test]
fn timeline_keeps_mixed_work_and_image_groups_between_assistant_messages() {
    let parse = |value| Message::parse(&value).unwrap();
    let images = |id: &str| parse(json!({"id":id,"type":"imageView","path":"D:/local/screen.png"}));
    let messages = [
        parse(json!({"id":"t/1","type":"commandExecution","command":"echo test"})),
        Message::new("t/2", Role::Reasoning, "Find the change"),
        parse(json!({"id":"t/3","type":"fileChange","changes":[]})),
        Message::new("t/4", Role::Agent, "Check the result."),
        images("t/5"),
        images("t/6"),
        Message::new("t/7", Role::Agent, "Completed."),
    ];
    assert_eq!(
        timeline_runs(&messages, 0, true),
        vec![0..3, 3..4, 4..6, 6..7]
    );
    assert_eq!(timeline_runs(&messages, 0, false), vec![3..4, 4..6, 6..7]);
}

#[test]
fn notifications_track_live_requests_and_match_the_current_turn() {
    use crate::model::alerts::Kind;
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "t");
    notify(
        &mut s,
        "turn/started",
        json!({"threadId":"t","turn":{"id":"first","status":"inProgress"}}),
    );
    for _ in 0..2 {
        server_event(
            &mut s,
            5,
            "item/commandExecution/requestApproval",
            json!({"threadId":"t","command":"echo fixture"}),
        );
    }
    assert_eq!(s.chat().requests.len(), 1);
    let approval = s.alerts.pop().unwrap();
    assert_eq!(approval.kind, Kind::Approval);
    assert!(approval.valid(s.chat()) && s.alerts.pop().is_none() && rx.try_recv().is_err());
    notify(
        &mut s,
        "serverRequest/resolved",
        json!({"threadId":"t","requestId":5}),
    );
    assert!(!approval.valid(s.chat()));
    server_event(
        &mut s,
        7,
        "item/tool/requestUserInput",
        json!({"threadId":"t","questions":[{"id":"one"}]}),
    );
    let question = s.alerts.pop().unwrap();
    assert!(question.valid(s.chat()) && question.kind == Kind::Question && rx.try_recv().is_err());
    notify(
        &mut s,
        "turn/completed",
        json!({"threadId":"t","turn":{"id":"unrelated","status":"completed"}}),
    );
    assert!(s.alerts.pop().is_none() && question.valid(s.chat()));
    for _ in 0..2 {
        notify(
            &mut s,
            "turn/completed",
            json!({"threadId":"t","turn":{"id":"first","status":"completed"}}),
        )
    }
    let done = s.alerts.pop().unwrap();
    assert!(
        done.kind == Kind::Complete
            && done.valid(s.chat())
            && !question.valid(s.chat())
            && s.alerts.pop().is_none()
    );
    notify(
        &mut s,
        "turn/started",
        json!({"threadId":"t","turn":{"id":"next","status":"inProgress"}}),
    );
    assert!(!done.valid(s.chat()));
    notify(
        &mut s,
        "turn/completed",
        json!({"threadId":"t","turn":{"id":"next","status":"interrupted"}}),
    );
    assert!(s.alerts.pop().is_none() && rx.try_recv().is_err());
    notify(
        &mut s,
        "turn/completed",
        json!({"threadId":"t","turn":{"id":"error","status":"failed"}}),
    );
    assert_eq!(s.alerts.pop().unwrap().kind, Kind::Failed)
}

#[test]
fn lookup_checks_the_account_id_and_previous_navigation() {
    let (mut s, rx) = test_session();
    s.account_loaded = true;
    let a = uuid::Uuid::new_v4().to_string();
    let b = uuid::Uuid::new_v4().to_string();
    s.locate("@1234", false);
    assert!(rx.try_recv().is_err());
    s.locate(&a, true);
    let read = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(read["method"], "thread/list");
    assert_eq!(read["params"]["includedThreadIds"], json!([a]));
    assert_eq!(read["params"]["currentAccountOnly"], true);
    assert_eq!(read["params"]["archived"], false);
    response(&mut s, &read, json!({"data":[{"id":b}]}));
    assert!(s.take_selection(true).is_none());
    s.locate(&a, true);
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    response(&mut s, &req, json!({"data":[{"id":a}]}));
    assert!(s.take_selection(false).is_none() && s.threads.is_empty());
    s.locate(&a, false);
    let old = rx.recv_timeout(TEST_WAIT).unwrap();
    s.locate(&b, false);
    let current = rx.recv_timeout(TEST_WAIT).unwrap();
    response(
        &mut s,
        &current,
        json!({"data":[{"id":b,"name":"correct"}]}),
    );
    response(&mut s, &old, json!({"data":[{"id":a,"name":"old"}]}));
    assert_eq!(s.take_selection(false), Some(b.clone()));
    assert_eq!(s.threads[0].title, "correct");
    s.locate(&a, false);
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    s.new_chat(String::new());
    response(&mut s, &req, json!({"data":[{"id":a}]}));
    assert!(s.take_selection(true).is_none());
    s.locate(&a, false);
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    response(&mut s, &req, json!({"data":[{"id":a,"ephemeral":true}]}));
    assert!(s.take_selection(true).is_none() && s.is_new() && rx.try_recv().is_err());
}
#[test]
fn enter_preferences_cycle_between_single_multiline_and_always_modified() {
    let mut settings = Settings::default();
    assert!(settings.enter_submits("two\nlines"));
    settings.cycle_enter();
    assert!(settings.enter_submits("one") && !settings.enter_submits("one\n"));
    settings.cycle_enter();
    assert!(!settings.enter_submits("one") && !settings.enter_submits(""));
    settings.cycle_enter();
    assert!(settings.enter_submits("a\nb") && settings.enter_submits("a"));
}

#[test]
fn changing_a_window_dimension_preserves_other_window_preferences() {
    let mut parent = Settings::default();
    let original = json!(parent);
    let mut child = parent.clone();
    child.light = true;
    child.alerts.permissions = false;
    child.cycle_enter();
    parent.sidebar = 361.;
    parent.placement = None;
    let merged = parent.changes(&original, child).unwrap();
    assert_eq!(merged.sidebar, 361.);
    assert!(merged.light && !merged.alerts.permissions && merged.ctrl_multiline)
}

#[test]
fn registered_project_changes_check_identity_before_mutation() {
    let (mut s, rx) = test_session();
    s.projects();
    let req = rx.recv_timeout(TEST_WAIT).unwrap();
    let original = json!({"name":"Sources","id":"q","roots":[{"path":r"D:\Code"}]});
    response(
        &mut s,
        &req,
        json!({"data":[original,{"name":"Tools","id":"other","roots":[{"path":r"\\?\UNC\files\tools"}]}]}),
    );
    assert_eq!(s.projects.label(r"\\files\tools"), "Tools");
    let mut draft = ProjectEdit::existing(&s.projects.items[0]);
    assert!(draft.add("d:/code/".into()).is_err());
    assert!(draft.add("relative".into()).is_err());
    draft.add(r"\\files\tools".into()).unwrap();
    assert!(s.edit_project(&draft, "Example", false).is_err());
    draft.remove(1);
    draft.add(r"D:\Docs".into()).unwrap();
    draft.promote(1);
    assert_eq!(draft.roots[0], r"D:\Docs");
    assert!(rx.try_recv().is_err());
    let id = s.edit_project(&draft, "Other", false).unwrap();
    assert!(s.edit_project(&draft, "Again", false).is_err());
    let check = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(check["method"], "project/read");
    response(
        &mut s,
        &check,
        json!({"project":{"id":"q","name":"Outside change","roots":[{"path":r"D:\Code"}]}}),
    );
    let result = s.projects.take_result().unwrap();
    assert_eq!(result.0, id);
    assert!(result.1.is_err());
    let reload = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(reload["method"], "project/list");
    assert!(rx.try_recv().is_err());
    response(&mut s, &reload, json!({"data":[original]}));
    let _ = s.edit_project(&draft, "", true).unwrap();
    let check = rx.recv_timeout(TEST_WAIT).unwrap();
    response(&mut s, &check, json!({"project":original}));
    let delete = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(delete["method"], "project/delete");
    assert_eq!(delete["params"], json!({"projectId":"q"}));
    response(&mut s, &delete, json!({}));
    assert!(s.projects.items.is_empty());
    assert!(matches!(
        s.projects.take_result().unwrap().1,
        Ok(ProjectResult::Removed)
    ));
}

#[test]
fn separate_review_starts_read_only_and_never_consumes_the_source_draft() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "parent");
    s.prefs.detached_review = true;
    s.chat_mut().draft.text = "My draft".into();
    s.chat_mut().access = Access::Full;
    s.request_review(ReviewKind::Working.params("").unwrap());
    assert_ne!(s.active, "parent");
    assert_eq!(s.chats["parent"].draft.text, "My draft");
    assert!(!s.chats["parent"].busy());
    let first = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(first["method"], "thread/start");
    assert_eq!(first["params"]["sandbox"], "read-only");
    response(
        &mut s,
        &first,
        json!({"thread":{"id":"review","cwd":DEFAULT_PROJECT}}),
    );
    let review = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(review["method"], "review/start");
    assert_eq!(review["params"]["threadId"], "review");
    assert_eq!(review["params"]["delivery"], "inline");
    assert_eq!(s.active, "review");
}

#[test]
fn next_prompt_needs_opt_in_and_matching_finished_turn() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "a");
    s.chat_mut().resumed = true;
    let finish = |session: &mut Session, id: &str| {
        notify(
            session,
            "turn/started",
            json!({"threadId":"a","turn":{"id":id}}),
        );
        notify(
            session,
            "turn/completed",
            json!({"threadId":"a","turn":{"id":id,"status":"completed"}}),
        );
    };
    let answer = |session: &mut Session, id: &str| {
        notify(
            session,
            "thread/prediction/updated",
            json!({"threadId":"a","sourceTurnId":id,"result":{"type":"completed","text":"Run the tests"}}),
        )
    };
    finish(&mut s, "one");
    assert!(rx.try_recv().is_err());
    s.prefs.predictions = true;
    finish(&mut s, "two");
    let req = rx.try_recv().unwrap();
    assert_eq!(req["method"], "thread/prediction/request");
    assert_eq!(req["params"], json!({"threadId":"a","sourceTurnId":"two"}));
    response(&mut s, &req, json!({}));
    answer(&mut s, "one");
    assert!(s.suggestion().is_none());
    answer(&mut s, "two");
    assert_eq!(s.suggestion(), Some("Run the tests"));
    assert!(s.chat().draft.empty() && rx.try_recv().is_err());
    finish(&mut s, "three");
    let _ = rx.try_recv().unwrap();
    s.chat_mut().draft.text = "My own".into();
    answer(&mut s, "three");
    assert!(s.suggestion().is_none());
    s.chat_mut().draft.text.clear();
    assert!(s.suggestion().is_none());
    s.chat_mut().temporary = Some(Temporary::Scratch);
    finish(&mut s, "private");
    assert!(rx.try_recv().is_err())
}

#[test]
fn speed_follows_explicit_selection_on_new_turns_only() {
    let (mut s, rx) = test_session();
    let high = json!({"model":"hi","isDefault":true,"supportedReasoningEfforts":[{"reasoningEffort":"low"},{"reasoningEffort":"high"}],
        "defaultReasoningEffort":"low","serviceTiers":[{"id":"priority","name":"Fast"},{"id":"ultrafast","name":"Ultrafast"}]});
    s.models = vec![Model::parse(&high), Model::parse(&json!({"model":"basic"}))];
    s.choose_model("hi".into());
    s.change_effort(true);
    assert_eq!(s.chat().info.effort, "high");
    assert_eq!(s.speed_label(), "Standard");
    assert!(!s.set_speed(Some("invalid")));
    assert!(s.set_speed(Some("priority")));
    s.chat_mut().draft.text = "submit".to_string();
    s.submit();
    let create = rx.recv_timeout(TEST_WAIT).unwrap();
    assert!(create["params"].get("serviceTier").is_none());
    assert!(s.set_speed(Some("ultrafast")));
    response(
        &mut s,
        &create,
        json!({"thread":{"id":"test-speed"},"serviceTier":"default"}),
    );
    let turn = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(turn["params"]["serviceTierForTurn"], "priority");
    assert!(turn["params"].get("serviceTier").is_none());
    assert_eq!(s.speed_label(), "Ultrafast");
    response(&mut s, &turn, json!({"turn":{"id":"t"}}));
    s.chat_mut().draft.text = "steer".into();
    s.submit();
    let steer = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(steer["method"], "turn/steer");
    assert!(steer["params"].get("serviceTierForTurn").is_none());
    s.choose_model("basic".into());
    assert_eq!(s.chat().speed.selected.as_deref(), Some("default"));
    s.choose_model("hi".into());
    assert!(s.set_speed(None));
    notify(
        &mut s,
        "thread/settings/updated",
        json!({"threadId":"test-speed","threadSettings":{"serviceTier":"priority"}}),
    );
    assert_eq!(s.speed_label(), "Fast");
    s.new_chat(String::new());
    assert_eq!(s.speed_label(), "Standard");
    assert!(s.chat().speed.selected.is_none());
}

#[test]
fn asynchronous_questions_send_a_batch_without_leaking_or_overwriting_drafts() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "t");
    let chat = s.chat_mut();
    chat.resumed = true;
    chat.turn = Some("run".into());
    chat.draft.text = "independent draft".into();
    chat.draft.files.push("README.md".into());
    let kept = chat.draft.clone();
    let slot = chat.draft_id.clone();
    let ask = json!({"threadId":"t","turnId":"run","item":{"id":"tool1","type":"agentMessage","delivery":"async","text":"",
        "questions":[{"title":"Project name?"},{"title":"Preferred theme?","options":["Light","Dark"]}]}});
    notify(&mut s, "item/started", ask.clone());
    notify(&mut s, "item/completed", ask);
    let (first, second) = {
        let prompts = s.chat().prompts();
        assert_eq!(prompts.len(), 2);
        (prompts[0].clone(), prompts[1].clone())
    };
    assert_eq!(s.chat().active_prompt(), Some(&first));
    assert!(s.chat().reply_batch().is_empty());
    assert_eq!(s.alerts.pop().unwrap().kind, alerts::Kind::Question);
    assert!(s.alerts.pop().is_none());
    let turn = Some("run".to_owned());
    s.chat_mut()
        .answers
        .drafts
        .insert(first.id.clone(), " Preview ".into());
    s.chat_mut()
        .answers
        .drafts
        .insert(second.id.clone(), "Dark".into());
    assert!(!s.send_answers(&slot, &second, &turn));
    assert!(!s.send_answers("other", &first, &turn));
    assert!(!s.send_answers(&slot, &first, &None));
    assert!(rx.try_recv().is_err());
    assert!(s.send_answers(&slot, &first, &turn));
    assert_eq!(s.chat().draft, kept);
    assert!(!s.send_answers(&slot, &first, &turn));
    let steer = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(steer["method"], "turn/steer");
    assert_eq!(steer["params"]["expectedTurnId"], "run");
    let payload = &steer["params"]["input"];
    assert_eq!(payload.as_array().unwrap().len(), 1);
    let text = payload[0]["text"].as_str().unwrap();
    assert!(!text.contains("independent draft"));
    assert!(!text.contains("README"));
    let batch = replies::Reply::read(text).unwrap();
    assert_eq!(batch.len(), 2);
    assert_eq!(batch[0].answer, "Preview");
    assert_eq!(batch[1].answer, "Dark");
    assert_eq!(
        batch[0].question_item_id,
        r#"["request_user_input_async","tool1",0]"#
    );
    notify(
        &mut s,
        "turn/completed",
        json!({"threadId":"t","turn":{"id":"run","status":"completed"}}),
    );
    s.event(json!({"id":steer["id"],"error":{"message":"Turn closed"}}));
    assert_eq!(s.chat().draft, kept);
    assert_eq!(s.chat().active_prompt(), Some(&first));
    assert_eq!(s.chat().reply_batch(), batch);
    assert!(!s.send_answers(&slot, &first, &turn));
    assert!(rx.try_recv().is_err());
    assert!(s.send_answers(&slot, &first, &None));
    let follow = rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(follow["method"], "turn/start");
    response(&mut s, &follow, json!({"turn":{"id":"new"}}));
    assert!(s.chat().active_prompt().is_none());
    assert_eq!(s.chat().answer_of(&second.id), Some("Dark"));
    assert_eq!(s.chat().draft, kept);
    s.chat_mut().answers.selected = Some(second.id.clone());
    s.chat_mut()
        .answers
        .drafts
        .insert(second.id.clone(), "Light".into());
    assert_eq!(s.chat().reply_batch().len(), 1);
    notify(
        &mut s,
        "item/completed",
        json!({"threadId":"t","turnId":"new","item":{"type":"userMessage","id":"new-work","content":[{"type":"text","text":"next task"}]}}),
    );
    assert!(s.chat().active_prompt().is_none());
    assert!(s.chat().reply_batch().is_empty());
}

fn text_prompt(turn: &str, item: &str, text: &str) -> Message {
    let mut m=Message::parse(&json!({"type":"userMessage","id":item,"content":[{"type":"text","text":text,"text_elements":[]}]})).unwrap();
    m.id = item_key(turn, item);
    m
}
#[test]
fn edit_blocks_steers_non_text_and_stale_requests() {
    let (mut s, rx) = test_session();
    open(&mut s, &rx, "source");
    let first = text_prompt("a", "u", "hello");
    let steer = text_prompt("a", "steer", "extra");
    s.chat_mut().push(first.clone());
    s.chat_mut().push(steer.clone());
    let slot = s.chat().draft_id.clone();
    assert!(s.editable_message(&first) && !s.editable_message(&steer));
    for content in [
        json!([{"type":"text","text":"look"},{"type":"image","url":"data:invalid"}]),
        json!([{"type":"text","text":"@person","text_elements":[{"byteRange":{}}]}]),
        json!([{"type":"text","text":"file\n\nReferenced local file: D:\\project\\notes.md"}]),
        json!([{"type":"mention","name":"x","path":"app://x"}]),
    ] {
        let mut m =
            Message::parse(&json!({"id":"p","type":"userMessage","content":content})).unwrap();
        m.id = "old/p".into();
        assert!(!m.plain_user);
    }
    assert!(!s.send_edit(&slot, "a/steer", "extra", "change"));
    assert!(!s.send_edit(&slot, "a/u", "wrong", "change"));
    assert!(!s.send_edit("wrong", "a/u", "hello", "change"));
    assert!(!s.send_edit(&slot, "a/u", "hello", " hello "));
    assert!(!s.send_edit(&slot, "a/u", "hello", " "));
    s.chat_mut().turn = Some("busy".into());
    assert!(!s.send_edit(&slot, "a/u", "hello", "change"));
    assert!(rx.try_recv().is_err())
}
#[test]
fn edit_sends_once_after_verifying_history_or_keeps_a_draft() {
    for case in [
        "normal",
        "switch",
        "reject",
        "foreign",
        "version",
        "access",
        "history",
        "switch_back",
        "model",
    ] {
        let (mut s, rx) = test_session();
        open(&mut s, &rx, "source");
        s.chat_mut().push(text_prompt("a", "u", "hello"));
        s.chat_mut().draft.text = "Keep".into();
        s.chat_mut().access = Access::Full;
        let slot = s.chat().draft_id.clone();
        assert!(s.send_edit(&slot, "a/u", "hello", "replacement"));
        assert!(!s.send_edit(&slot, "a/u", "hello", "other"));
        let req = rx.recv_timeout(TEST_WAIT).unwrap();
        assert_eq!(req["method"], "thread/fork");
        assert_eq!(req["params"]["beforeTurnId"], "a");
        assert_eq!(req["params"]["sandbox"], "workspace-write");
        assert_eq!(req["params"]["deferGoalContinuation"], true);
        if case == "switch" {
            s.new_chat(String::new())
        }
        if case == "reject" {
            s.event(json!({"id":req["id"],"error":{"message":"cannot branch"}}));
            assert_eq!(s.chat().draft.text, "Keep");
            assert!(!s.pending_branch());
            assert!(rx.try_recv().is_err());
            continue;
        }
        let from = if case == "foreign" {
            "another"
        } else {
            "source"
        };
        response(
            &mut s,
            &req,
            json!({"thread":{"id":"branch","cwd":DEFAULT_PROJECT,"forkedFromId":from}}),
        );
        assert_eq!(s.chats["source"].draft.text, "Keep");
        assert_eq!(s.chats["source"].messages[0].text, "hello");
        assert_eq!(s.chats["branch"].draft.text, "replacement");
        assert_eq!(s.chats["branch"].access, Access::Workspace);
        if case == "switch" {
            assert_ne!(s.active, "branch");
            assert!(rx.try_recv().is_err());
            continue;
        }
        let req = rx.recv_timeout(TEST_WAIT).unwrap();
        assert_eq!(req["method"], "thread/turns/list");
        if case == "switch_back" {
            s.switch("source".into(), true)
        }
        if case == "version" {
            s.chat_mut().draft_version += 1;
            s.chat_mut().draft.text = "updated by hand".into()
        }
        if case == "access" {
            s.chat_mut().access = Access::Full
        }
        if case == "model" {
            s.chat_mut().info.model = "changed".into()
        }
        let result = if case == "history" {
            json!({"data":[{"id":"a","status":"completed"}]})
        } else {
            json!({"data":[]})
        };
        response(&mut s, &req, result.clone());
        response(&mut s, &req, result);
        if case == "normal" {
            let turn = rx.recv_timeout(TEST_WAIT).unwrap();
            assert_eq!(turn["method"], "turn/start");
            assert_eq!(turn["params"]["threadId"], "branch");
            assert_eq!(turn["params"]["input"][0]["text"], "replacement");
            assert_eq!(turn["params"]["sandboxPolicy"]["type"], "workspaceWrite");
        } else {
            assert!(
                !s.chats["branch"].busy() && !s.chats["branch"].draft.empty(),
                "{case}"
            );
        }
        assert!(rx.try_recv().is_err(), "{case}")
    }
}
