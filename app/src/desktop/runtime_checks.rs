//! Development-only checks on the real GPUI window. No desktop-wide input
//! simulation, OS clipboard, account, or remote web service participates.
use super::*;
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    thread,
    time::Instant,
};

// Chromium can preconnect and send headers in several reads. Do not
// turn an idle connection or the first bytes of a split request into a page.
fn fixture_headers(input: &mut impl Read) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while buf.len() < 16384 {
        let n = input.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            return Some(buf);
        }
    }
    None
}
pub(super) fn local_pages() -> std::io::Result<String> {
    let server = TcpListener::bind("127.0.0.1:0")?;
    let addr = server.local_addr()?;
    server.set_nonblocking(true)?;
    thread::spawn(move || {
        let start = Instant::now();
        while start.elapsed().as_secs() < 150 {
            match server.accept() {
                Ok((mut client, _)) => {
                    thread::spawn(move || {
                        let _ = client.set_read_timeout(Some(Duration::from_secs(8)));
                        let Some(b) = fixture_headers(&mut client) else {
                            return;
                        };
                        if b.starts_with(b"GET /download ") {
                            let payload = "local download test";
                            let _ = write!(
                                client,
                                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"example.txt\"\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                                payload.len()
                            );
                            return;
                        }
                        let text = if b.starts_with(b"GET /second ") {
                            "Second test page"
                        } else {
                            "First test page"
                        };
                        let payload = format!(
                            "<!doctype html><title>{text}</title><p id='qa-pick'>{text}</p><p>Test a search</p>"
                        );
                        let _ = write!(
                            client,
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                            payload.len()
                        );
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(20))
                }
                Err(_) => break,
            }
        }
    });
    Ok(format!("http://{addr}"))
}
// Deliver test events directly to this window's GPUI event loop.
fn move_pointer(position: Point<Pixels>, w: &mut Win, cx: &mut App) {
    w.defer(cx, move |w, cx| {
        w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: None,
            modifiers: Default::default(),
        }), cx);
    });
}
fn gesture(start: (f32, f32), end: (f32, f32), w: &mut Win, cx: &mut App) {
    w.defer(cx, move |w, cx| {
        let (a, b) = (point(px(start.0), px(start.1)), point(px(end.0), px(end.1)));
        let button = MouseButton::Left;
        let modifiers = Modifiers::default();
        w.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: a,
                pressed_button: None,
                modifiers,
            }),
            cx,
        );
        w.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button,
                position: a,
                modifiers,
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        if a != b {
            w.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: a + (b - a) * 0.35,
                    pressed_button: Some(button),
                    modifiers,
                }),
                cx,
            );
            w.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: b,
                    pressed_button: Some(button),
                    modifiers,
                }),
                cx,
            );
        }
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button,
                position: b,
                modifiers,
                click_count: 1,
            }),
            cx,
        );
    })
}
fn simulate(key: &'static str, w: &mut Win, cx: &mut App) {
    w.defer(cx, move |w, cx| {
        let _ = w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
    })
}
impl Desktop {
    pub(super) fn verify_runtime(&mut self, w: &mut Win, cx: &mut Cx) {
        let stamp = std::process::id();
        let work = PathBuf::from(r"D:\CodexRust\work");
        let result = work.join(format!("qa-{stamp}-check.json"));
        let folder = work.join(workspace::git::qa_name());
        fs::create_dir(&folder).unwrap();
        let file = folder.join("sample.rs");
        let external = tempfile::Builder::new().suffix(".json").tempfile_in(&work).unwrap().into_temp_path();
        fs::write(&external, "{\n  \"outside\": true\n}").unwrap();
        fs::write(&file, "fn main() {}\r\n// مرحبا\r\n").unwrap();
        workspace::git::qa_repository(&folder, false).unwrap();
        let base = local_pages().unwrap();
        self.new_chat(folder.to_string_lossy().into_owned(), w, cx);
        let home = self.session.active.clone();
        cx.spawn_in(w,async move |weak,ctx|{
            let mut finished=Vec::<String>::new();
            let mut retained_tab=None;
            let start=Instant::now();
            let steps=[
                "hud hover","hud above","hud leave","hud closed","hud pin","hud pinned","hud unpinned",
                "open view keyboard","megabuild keyboard","language english","language russian",
                "open reasoning","reasoning first","reasoning drag","reasoning last","reasoning models","choose reasoning model","reasoning return",
                "external link","external read only","blocked device link","close external link",
                "enter mode","multiline paste","plain line","third line","always modified","plain replacement","plain typed","default enter","clear text","local mode","choose local","keep here","local only","type slash","type p","type l","choose plan","plan activated","plan off",
                "open search","search down","one result down","search closed","action scope","switch scope","file scope","search files","leave palette","open models","models visible","settings shortcut","settings","font page","open font search","find code font","filter code font","font search n","apply code font","code size","reset size","reset font","font saved","notification settings","check notifications","close settings","test alert","alert dismiss","open second alert","alert read","keyboard page","remap","key conflict","try allowed","save shortcut change","check reassignment","test remap","verify remap","disabled default","return sidebar","restore default","open skills","focus skill search","filter skills","view skill","prepare skill","confirm pending","still enabled","draft prompt","skill attached","inspect plugin","plugin escape","mcp server","mcp tool focus","mcp filter","mcp matched","mcp back","integrations closed","view workers","worker detail","copy response","worker draft","worker exit","worker overview","reset workers",
                "project setup","project create","project name","project duplicate","project promote","project detach","project scratch","project scratch guard","project close","suggest followup","dismiss followup","new suggestion","accept draft","draft only","open images","next image","image larger","image zoom","image reset","return images","choose file","editor loaded","file find","file find visible","file find closed","type in editor","unsaved change","save shortcut","saved bytes",
                "another change","try to close","discard dialog","discard changes",
                "file kept on disk","output files","output menu","output select","output open","output attach","output ready","output saved","output done","local link","line selected","line dialog","jump value","go","first line","review shortcut","stage sample","find diff","diff term","diff f","diff n","diff hit","diff closed","stage verified","unstage verified","commit dialog","include file","review commit","confirm commit","commit succeeded","checkout list","create branch","invalid branch","fix branch","make branch","verify checkout","filter branch","select checkout","switch branch","back on main","select base","branch filter","pick main","comparison result","diff mode menu","choose unified","switch split","confirm split","split active","filter changes","go to file","annotate line","feedback","submit note","note in draft","new entry","create directory","create empty file","start editing file","new text","view source","preview choice","rendered file","preview without save","save bytes","back to editing","live markdown","preview find","source search","close source search","after source search","copy edited","duplicate file protected","save elsewhere","copy loaded","cycle files","cycle reversed","root folder","tree down","tree open","tree visible","tree close","tree collapsed","file filter","last file","file filter enter","opened filtered","file card","card review","undo preview","undo cancelled","undo check","undo complete","reapply preview","reapply complete","terminal","terminal output","test terminal input","terminal result","select shell output","terminal selection","selection cleared","terminal query","terminal find","terminal hit","return to shell","second shell","separate shell","previous terminal","original output","other project","return to project","close first terminal","end terminal",
                "open browser","first title","second title","go back","back result","find on page","find field","find e","find s","find t","results shown","second match","first match","case sensitive","clear find","history key","history filter","matched page","dismiss history","mute page","unmute page","audio restored","rename tab","apply rename","renamed","separate chat tabs","other tab set","back to browser","restored browser","create bookmark","validate bookmark","menu background","save bookmark","bookmark persisted","toggle bookmark bar","check bookmark bar","close bookmark bar","switch tab","second address","drag tab","moved tab","new adjacent","adjacent verified","duplicate tab","duplicate loaded","restore second","reopen setup","closed URL","restored URL","close restored",
                "picker","element preview","insert excerpt","clear excerpt","capture page","captured bytes","open annotation","annotation layer","click layer","point comment","type comment","save comment","drag selection","comment rectangle","saved rectangle","confirm discard","dismiss discard","add annotations","marked draft","reset annotation","try download","decline download","decline verified","try again","save download","file arrived","downloads closed","clear browsing list","list cleared","cancel inactive request","empty tab",
                "address focus","new tab hint","new tab cancel","close tab","browser retained","tabs hidden","workspace full","layout split","layout hidden","layout restored","return to chat","waveform","cancel dictation","voice canceled",
                "type draft","new chat","previous chat","draft restored",
                "save local draft","simulate restart","open drafts","restore saved","restored saved contents","remove saved draft","confirm removal","removed",
                "reduce motion","reduced hidden","reduced shown","live fixture","new window","separate editor","close child","child gone","new chat window","mirror history","close mirror","focus parent","add scroll content","scroll arrow","arrow moved","thumb up","page down","thumb bottom","restore scroll content","find chat","chat term","chat u","chat s","chat t","chat hits","next chat hit","previous chat hit","chat find closed","create temporary","type temporary","temporary close","temporary confirm","temporary gone","parent input","side shortcut","side draft","side isolated","new side chat","side previous","add answer","draft includes reply","close side","discard side","return parent","inline editor","edit keystroke","edit field only","keep original","ask while running","choose suggestion","next question","free text reply","response stays separate","dismiss new reply","return to first","skip first","reply gone","ask question","second option","first option","number option","hold choice","accept choice","free answer","answer focus","answer typed","question gone","no implicit approval","scope preview","scope back","scope safe","decline request","composer back","activity unread","activity sections","mark read confirmation","cancel mark","read choice","confirm read","leave activity","activity cleared","pin layout","move pin","pin moved","move project","project moved","move recent","recent moved","reset groups","reveal chat","revealed","close drawer","follow-up draft","queue shortcut","queue pending","finish"
            ];
            let mut error=None;
            'stages:for stage in steps{
                let since=Instant::now();
                loop{
                    ctx.background_executor().timer(Duration::from_millis(111)).await;
                    let wait=weak.update_in(ctx,|t,w,cx|->Result<bool,String>{
                        macro_rules! require{($condition:expr)=>{if !($condition){return Err(stringify!($condition).to_owned())}}}
                        macro_rules! until{($condition:expr)=>{if !($condition){return Ok(true)}}}
                        macro_rules! key{($name:expr)=>{simulate($name,w,cx)}}
                        match stage{
                            "hud hover"=>{
                                let (anchor, _, _) = t.hud.test_state();
                                let Some(anchor) = anchor else { return Ok(true) };
                                move_pointer(anchor.center(), w, cx);
                            }
                            "hud above"=>{
                                let (anchor, opened, pinned) = t.hud.test_state();
                                require!(opened&&!pinned);
                                let pos = anchor.unwrap().center() - point(px(0.), px(25.));
                                move_pointer(pos, w, cx);
                            }
                            "hud leave"=>{
                                require!(t.hud.test_state().1);
                                move_pointer(point(px(1.), px(1.)), w, cx);
                            }
                            "hud closed"=>{until!(!t.hud.test_state().1)}
                            "hud pin"=>key!("ctrl-i"),
                            "hud pinned"=>{require!(t.hud.test_state().2);key!("ctrl-i")}
                            "hud unpinned"=>{require!(!t.hud.test_state().1)}
                            "open view keyboard"=>key!("alt-v"),
                            "megabuild keyboard"=>{
                                require!(t.menu==Some(Menu::View));
                                for _ in 0..5 {
                                    require!(t.menu_key(&Keystroke::parse("down").unwrap(),w,cx));
                                }
                                key!("enter");
                            }
                            "language english"=>{
                                require!(t.menu.is_none()&&t.prefs().ui_language==UiLanguage::En);
                                require!(tr("Закреплённые")=="Pinned");
                                t.choose_language(UiLanguage::Ru,w,cx);
                            }
                            "language russian"=>{require!(tr("Pinned")=="Закреплённые")}
                            "open reasoning"=>{
                                let Some(bounds)=t.reasoning_picker.button.get() else {return Ok(true)};
                                let center=(bounds.center().x.into(), bounds.center().y.into());
                                gesture(center,center,w,cx);
                            }
                            "reasoning first"=>{
                                require!(t.menu==Some(Menu::Reasoning));
                                until!(t.reasoning_picker.track.get().is_some());
                                key!("home")
                            }
                            "reasoning drag"=>{
                                let model=t.session.model().ok_or("Missing fixture model")?;
                                require!(model.efforts.first()==Some(&t.chat().info.effort));
                                let bounds=t.reasoning_picker.track.get().unwrap();
                                let y=bounds.center().y.into();
                                gesture(((bounds.left()+px(18.)).into(),y),((bounds.right()-px(18.)).into(),y),w,cx);
                            }
                            "reasoning last"=>{
                                let model=t.session.model().ok_or("Missing fixture model")?;
                                require!(model.efforts.last()==Some(&t.chat().info.effort));
                                key!("left")
                            }
                            "reasoning models"=>{
                                require!(t.chat().info.effort=="high");
                                key!("enter")
                            }
                            "choose reasoning model"=>{require!(t.menu==Some(Menu::ReasoningModels));key!("enter")}
                            "reasoning return"=>{require!(t.menu==Some(Menu::Reasoning));key!("escape")}
                            "external link"=>{
                                require!(t.menu.is_none());
                                t.follow_chat_link(&format!("{}#L2",external.display()),w,cx)
                            }
                            "external read only"=>{
                                until!(t.files.selected_text(cx).as_deref()==Some("  \"outside\": true"));
                                require!(!t.files.ready_for_edit());
                            }
                            "blocked device link"=>{
                                t.follow_chat_link(r"\\?\D:\file.json",w,cx);
                                require!(t.session.banner.as_deref()==Some("Could not open the local file for preview."));
                                t.session.banner=None;
                            }
                            "close external link"=>t.close_panel(w,cx),
                            "enter mode"=>{until!(t.editor.focus_handle(cx).is_focused(w));t.cycle_enter(cx)}
                            "multiline paste"=>{require!(t.prefs().ctrl_multiline);t.insert_text("one\ntwo".into(),w,cx)}
                            "plain line"=>{require!(t.chat().draft.text=="one\ntwo"&&t.queue_shortcut()=="Ctrl+Shift+Enter");key!("enter")}
                            "third line"=>{require!(t.chat().draft.text=="one\ntwo\n"&&!t.chat().busy());t.cycle_enter(cx)}
                            "always modified"=>{require!(!t.prefs().send_enter);key!("ctrl-a")}
                            "plain replacement"=>key!("s"),
                            "plain typed"=>{require!(t.chat().draft.text=="s");key!("enter")}
                            "default enter"=>{require!(t.chat().draft.text.contains('\n')&&!t.chat().busy());t.cycle_enter(cx);key!("ctrl-a")}
                            "clear text"=>key!("backspace"),
                            "local mode"=>{until!(t.chat().draft.empty());t.popup(Menu::Location)}
                            "choose local"=>{require!(t.menu==Some(Menu::Location));key!("down")}
                            "keep here"=>key!("enter"),
                            "local only"=>{require!(t.menu.is_none()&&t.session.active==home&&t.chat().draft.empty()&&t.chat().access==Access::Workspace&&t.panel.is_none());require!(effort_label("xhigh")=="Очень высокое"&&effort_label("low")=="Лёгкое")}
                            "type slash"=>{until!(t.editor.focus_handle(cx).is_focused(w));key!("/")}
                            "type p"=>{require!(t.chat().draft.text=="/");key!("p")}
                            "type l"=>key!("l"),
                            "choose plan"=>{require!(t.chat().draft.text=="/pl");key!("enter")}
                            "plan activated"=>{require!(t.chat().planning==Some(true)&&t.chat().draft.empty()&&!t.chat().busy());key!("shift-tab")}
                            "plan off"=>require!(t.chat().planning==Some(false)),
                            "open search"=>key!("ctrl-k"),
                            "search down"=>{require!(t.modal==Some(Modal::Search));key!("down")}
                            "one result down"=>{require!(t.selected_index==1);key!("escape")}
                            "search closed"=>{require!(t.modal.is_none());key!("ctrl-shift-p")}
                            "action scope"=>{require!(t.modal==Some(Modal::Search)&&t.scope==palette::Scope::Actions);key!("tab")}
                            "switch scope"=>{require!(t.scope==palette::Scope::Files);key!("shift-tab")}
                            "file scope"=>{require!(t.scope==palette::Scope::Actions);key!("ctrl-p")}
                            "search files"=>{require!(t.scope==palette::Scope::Files);key!("escape")}
                            "leave palette"=>require!(t.modal.is_none()),
                            "open models"=>key!("ctrl-shift-m"),
                            "models visible"=>{require!(t.menu==Some(Menu::Models));key!("escape")}
                            "settings shortcut"=>{require!(t.menu.is_none());key!("ctrl-,")}
                            "settings"=>{require!(t.modal==Some(Modal::Settings));t.select_page(settings::Page::Appearance,cx)}
                            "font page"=>t.select_page(settings::Page::Appearance,cx),
                            "open font search"=>t.pick_font(fonts::Face::Code,w,cx),
                            "find code font"=>{until!(t.fonts.input.focus_handle(cx).is_focused(w));require!(t.fonts.results.iter().any(|name|name=="Consolas"));key!("c")}
                            "filter code font"=>{require!(t.fonts.input.read(cx).value().as_str()=="c");key!("o")}
                            "font search n"=>{require!(t.fonts.input.read(cx).value().as_str()=="co");key!("n")}
                            "apply code font"=>{require!(t.fonts.input.read(cx).value().as_str()=="con"&&t.fonts.results.first().is_some_and(|name|name=="Consolas"));key!("enter")}
                            "code size"=>{require!(t.fonts.face.is_none()&&t.prefs().fonts.code=="Consolas");t.resize_code(1,w,cx)}
                            "reset size"=>{require!(t.prefs().fonts.size==14&&t.code_width(cx)>6.);t.resize_code(0,w,cx);t.pick_font(fonts::Face::Code,w,cx)}
                            "reset font"=>{until!(t.fonts.input.focus_handle(cx).is_focused(w));t.fonts.selected=0;key!("enter")}
                            "font saved"=>{require!(t.fonts.face.is_none()&&t.prefs().fonts.code.is_empty()&&t.prefs().fonts.size==13&&t.code_width(cx)==7.)}
                            "notification settings"=>{require!(t.settings_page==settings::Page::Appearance);t.select_page(settings::Page::Notifications,cx)}
                            "check notifications"=>{require!(t.settings_page==settings::Page::Notifications&&!t.prefs().alerts.sound);t.select_page(settings::Page::Appearance,cx)}
                            "test alert"=>{t.example_alert(w,cx);require!(t.alert_view(380.,cx).is_some())}
                            "alert dismiss"=>{let id=t.check_alert().ok_or("missing notice")?;t.open_notice(id,false,w,cx);require!(t.check_alert().is_none());t.example_alert(w,cx);t.open_notice(id,true,w,cx)}
                            "open second alert"=>{let id=t.check_alert().ok_or("stale click dismissed a new notification")?;t.new_chat(String::new(),w,cx);t.open_notice(id,true,w,cx)}
                            "alert read"=>{require!(t.session.active==home&&t.check_alert().is_none()&&t.chat().requests.is_empty());t.session.chat_mut().last_finished=None}
                            "close settings"=>{require!(t.settings_page==settings::Page::Appearance);key!("escape")}
                            "keyboard page"=>key!("ctrl-/"),
                            "remap"=>{require!(t.modal==Some(Modal::Settings)&&t.settings_page==settings::Page::Keys);let i=crate::keymap::ACTIONS.iter().position(|k|k.key=="ctrl-b").unwrap();t.edit_key(i,w,cx)}
                            "key conflict"=>key!("ctrl-p"),
                            "try allowed"=>{require!(t.key_editor.failed());key!("ctrl-alt-k")}
                            "save shortcut change"=>{require!(!t.key_editor.failed());key!("enter")}
                            "check reassignment"=>{require!(t.hint("Ctrl+B")=="Ctrl+Alt+K");key!("escape")}
                            "test remap"=>{require!(t.modal.is_none()&&!t.prefs().sidebar_hidden);key!("ctrl-alt-k")}
                            "verify remap"=>{if t.last_bounds.0<730.{require!(t.motion.drawer_open)}else{require!(t.prefs().sidebar_hidden)}key!("ctrl-b")}
                            "disabled default"=>{if t.last_bounds.0<730.{require!(t.motion.drawer_open)}else{require!(t.prefs().sidebar_hidden)}}
                            "return sidebar"=>key!("ctrl-alt-k"),
                            "restore default"=>{require!(!t.prefs().sidebar_hidden&&!t.motion.drawer_open);t.session.prefs.shortcuts.clear()}
                            "open skills"=>key!("ctrl-,"),
                            "focus skill search"=>{require!(t.modal==Some(Modal::Settings));t.select_page(settings::Page::Skills,cx);t.session.example_inventory();key!("ctrl-f")}
                            "filter skills"=>{until!(t.inspector.inputs[0].focus_handle(cx).is_focused(w));key!("y")}
                            "view skill"=>{
                                until!(t.inspector.inputs[0].read(cx).value().as_str()=="y");
                                let path=t.session.skills.iter().find(|v|v.name=="layout-check").unwrap().path.clone();
                                t.inspect(integrations::Selection::Skill(path),w,cx)
                            }
                            "prepare skill"=>{let Some(integrations::Selection::Skill(path))=t.inspector.selection.clone()else{return Err("Skill preview".into())};t.prepare_change(&path,false)}
                            "confirm pending"=>{require!(t.inspector.waiting()&&t.session.extensions.changing.is_none());key!("escape")}
                            "still enabled"=>require!(t.inspector.selection.is_some()&&!t.inspector.waiting()&&t.session.extensions.changing.is_none()),
                            "draft prompt"=>{let skill=t.session.extensions.skills.iter().find(|v|v.name=="layout-check").unwrap().clone();t.mention(&skill.name,&skill.path,&skill.prompt,w,cx)}
                            "skill attached"=>{
                                require!(t.modal.is_none()&&t.chat().draft.skills.iter().any(|v|v.0=="layout-check")&&t.chat().draft.text.contains("Compare the current window"));
                                t.session.chat_mut().draft=Default::default();t.session.chat_mut().draft_version+=1;t.sync_editor(w,cx);key!("ctrl-,")
                            }
                            "inspect plugin"=>{
                                t.select_page(settings::Page::Plugins,cx);t.session.example_inventory();
                                t.inspect(integrations::Selection::Plugin("plugin://sample@local".into()),w,cx)
                            }
                            "plugin escape"=>{require!(t.session.extensions.plugins[0].loaded&&t.inspector.selection.is_some());key!("escape")}
                            "mcp server"=>{
                                require!(t.inspector.selection.is_none()&&t.modal==Some(Modal::Settings));
                                t.select_page(settings::Page::Mcp,cx);t.session.example_inventory();
                                t.inspect(integrations::Selection::Server("documentation".into(),String::new()),w,cx)
                            }
                            "mcp tool focus"=>key!("ctrl-f"),
                            "mcp filter"=>{until!(t.inspector.inputs[3].focus_handle(cx).is_focused(w));key!("o")}
                            "mcp matched"=>{until!(t.inspector.inputs[3].read(cx).value().as_str()=="o");key!("escape")}
                            "mcp back"=>{require!(t.modal==Some(Modal::Settings)&&t.inspector.selection.is_none());key!("escape")}
                            "integrations closed"=>{require!(t.modal.is_none());t.session.skills.clear();t.session.plugins.clear();t.session.extensions=Default::default()}
                            "view workers"=>{t.open_panel(Panel::Agents,w,cx);t.fixture_workers()}
                            "worker detail"=>{require!(t.session.workers.agents.len()==4&&t.panel==Some(Panel::Agents));t.session.workers.selected="layout".into()}
                            "copy response"=>{require!(t.session.workers.current().unwrap().name=="Layout");t.add_worker_response("layout",None,w,cx)}
                            "worker draft"=>{
                                require!(t.chat().draft.text.contains("composer")&&t.session.workers.current().unwrap().name=="Layout");
                                if t.panel.is_none(){t.panel=Some(Panel::Agents)}
                            }
                            "worker exit"=>key!("escape"),
                            "worker overview"=>require!(t.panel==Some(Panel::Agents)&&t.session.workers.current().is_none()),
                            "reset workers"=>{t.session.workers.reset();t.close_panel(w,cx);t.session.chat_mut().draft=Draft::default();t.session.chat_mut().draft_version+=1;t.sync_editor(w,cx)}
                            "project setup"=>{t.session.projects.available=true;t.create_project(w,cx)}
                            "project create"=>{until!(t.query.focus_handle(cx).is_focused(w));require!(t.modal==Some(Modal::ProjectEditor));t.add_sources(vec![folder.clone(),work.clone()],w,cx)}
                            "project name"=>{require!(t.query.read(cx).value().as_str()==folder.file_name().unwrap().to_string_lossy());t.add_sources(vec![folder.clone()],w,cx)}
                            "project duplicate"=>{require!(t.project_editor.draft.roots.len()==2);t.project_editor.draft.promote(1)}
                            "project promote"=>{require!(t.project_editor.draft.roots[0]==work.to_string_lossy());t.project_editor.draft.remove(0)}
                            "project detach"=>{require!(t.project_editor.draft.roots.len()==1);t.project_editor.draft.remove(0);t.project_editor.scratch=true;t.query.update(cx,|q,c|q.set_value("..\\bad",w,c))}
                            "project scratch"=>key!("enter"),
                            "project scratch guard"=>{require!(t.modal==Some(Modal::ProjectEditor)&&t.project_editor.draft.roots.is_empty()&&!t.session.projects.writing());key!("escape")}
                            "project close"=>{require!(t.modal.is_none());t.session.projects.available=false}
                            "suggest followup"=>{t.session.prefs.predictions=true;t.session.chat_mut().suggestion.example();t.focus_editor(w,cx)}
                            "dismiss followup"=>{until!(t.editor.focus_handle(cx).is_focused(w));require!(t.session.suggestion().is_some());key!("escape")}
                            "new suggestion"=>{require!(t.session.suggestion().is_none()&&t.chat().draft.empty());t.session.chat_mut().suggestion.example()}
                            "accept draft"=>{require!(t.session.suggestion().is_some());key!("tab")}
                            "draft only"=>{require!(!t.chat().busy()&&t.chat().draft.text.starts_with("Run the tests")&&t.session.suggestion().is_none());t.session.prefs.predictions=false;t.session.chat_mut().draft=Draft::default();t.session.chat_mut().draft_version+=1;t.sync_editor(w,cx)}
                            "open images"=>{
                                use base64::Engine;
                                let data=base64::engine::general_purpose::STANDARD.encode(picture::tiny_png());
                                let pic=picture::Picture::inline(&data,true).unwrap();
                                t.show_gallery(vec![pic.clone(),pic],0,w,cx)
                            }
                            "next image"=>key!("right"),
                            "image larger"=>{require!(t.gallery.index()==1);key!("=")}
                            "image zoom"=>{require!(t.gallery.zoom==1);key!("left")}
                            "image reset"=>{require!(t.gallery.zoom==0&&t.gallery.index()==0);key!("escape")}
                            "return images"=>require!(t.modal.is_none()&&t.chat().draft.empty()),
                            "choose file"=>{t.open_panel(Panel::Files,w,cx);t.open_files(Some(file.clone()),w,cx)}
                            "editor loaded"=>{until!(t.files.ready_for_edit());t.start_editing(w,cx)}
                            "file find"=>{until!(t.files.focused(w,cx));key!("ctrl-f")}
                            "file find visible"=>{until!(t.files.searching(cx));key!("escape")}
                            "file find closed"=>{until!(!t.files.searching(cx));require!(t.panel==Some(Panel::Files));t.start_editing(w,cx)}
                            "type in editor"=>{until!(t.files.focused(w,cx));key!("x")}
                            "unsaved change"=>until!(t.files.dirty()),
                            "save shortcut"=>key!("ctrl-s"),
                            "saved bytes"=>{
                                until!(!t.files.saving()&&!t.files.dirty());
                                require!(fs::read_to_string(&file).unwrap_or_default()=="xfn main() {}\r\n// مرحبا\r\n")
                            }
                            "another change"=>key!("y"),
                            "try to close"=>{until!(t.files.dirty());key!("ctrl-w")}
                            "discard dialog"=>require!(t.modal==Some(Modal::DiscardFile)),
                            "discard changes"=>t.commit_dialog(w,cx),
                            "file kept on disk"=>{
                                require!(!t.files.dirty()&&fs::read_to_string(&file).unwrap_or_default().starts_with("xfn"));t.close_panel(w,cx)
                            }
                            "output files"=>{
                                let answer=Message::parse(&serde_json::json!({"type":"agentMessage","phase":"final_answer","id":"sample-output","text":"Open the [sample](sample.rs) or [line two](sample.rs#L2)."})).unwrap();
                                require!(t.outputs(&answer,7,310.,cx).is_some());
                                t.session.chat_mut().turn=Some("qa-output".into());
                                t.session.chat_mut().push(answer);
                                require!(t.chat().sources().iter().any(|s|s.target=="sample.rs"));
                                t.output_menu("sample.rs")
                            }
                            "output menu"=>{require!(t.menu==Some(Menu::Output));key!("down")}
                            "output select"=>key!("enter"),
                            "output open"=>{
                                until!(t.menu.is_none()&&t.panel==Some(Panel::Files)&&t.files.display_path()==file);
                                t.close_panel(w,cx);t.output_action("sample.rs",resources::Action::Attach,w,cx)
                            }
                            "output attach"=>{
                                until!(t.chat().draft.files.len()==1);
                                require!(t.chat().draft.files[0]==file.to_string_lossy());
                                t.session.chat_mut().draft.files.clear();
                                t.output_menu("sample.rs")
                            }
                            "output ready"=>{require!(t.menu==Some(Menu::Output));key!("up")}
                            "output saved"=>key!("enter"),
                            "output done"=>{
                                let path=browser::downloads::folder().join("sample.rs");
                                until!(t.menu.is_none()&&fs::read(&path).ok()==fs::read(&file).ok()&&path.is_file());
                                fs::remove_file(path).map_err(|e|e.to_string())?;
                                let chat=t.session.chat_mut();chat.turn=None;chat.messages.retain(|m|m.id!="sample-output");
                                require!(t.find_output("sample.rs").is_none()&&t.chat().draft.empty());
                                t.focus_editor(w,cx)
                            }
                            "local link"=>t.follow_local("sample.rs#L2",w,cx),
                            "line selected"=>{until!(t.files.selected_text(cx).as_deref()==Some("// مرحبا"));key!("ctrl-l")}
                            "line dialog"=>{require!(t.modal==Some(Modal::GoLine));key!("1")}
                            "jump value"=>{require!(t.query.read(cx).value().as_str()=="1");key!("enter")}
                            "go"=>until!(t.modal.is_none()),
                            "first line"=>{require!(t.files.selected_text(cx).as_deref()==Some("xfn main() {}"));t.close_panel(w,cx)}
                            "review shortcut"=>key!("ctrl-shift-g"),
                            "find diff"=>{until!(t.panel==Some(Panel::Review)&&!t.git.busy&&!t.review.loading);require!(t.review.snapshot.all.raw.contains("xfn"));key!("ctrl-f")}
                            "diff term"=>{until!(t.finder.place==Some(find_chat::Where::Diff)&&t.finder.input.focus_handle(cx).is_focused(w));key!("x")}
                            "diff f"=>key!("f"),
                            "diff n"=>key!("n"),
                            "diff hit"=>{until!(t.review.search_progress()=="1 / 1");key!("escape")}
                            "diff closed"=>require!(t.finder.place.is_none()),
                            "stage sample"=>{
                                until!(t.panel==Some(Panel::Review)&&!t.review.loading);
                                require!(t.review.snapshot.working.files.iter().any(|f|f.path=="sample.rs"));
                                t.update_stage("sample.rs",false,w,cx)
                            }
                            "stage verified"=>{
                                until!(!t.git.busy&&!t.review.loading);
                                require!(t.review.snapshot.staged.files.len()==1&&t.review.snapshot.working.files.is_empty());
                                t.update_stage("sample.rs",true,w,cx)
                            }
                            "unstage verified"=>{
                                until!(!t.git.busy&&!t.review.loading);
                                require!(t.review.snapshot.staged.files.is_empty()&&t.review.snapshot.working.files.len()==1);
                                t.git_dialog(w,cx)
                            }
                            "commit dialog"=>{
                                until!(t.git.plan.is_some());
                                require!(t.modal==Some(Modal::Commit)&&t.git.plan.as_ref().is_some_and(|p|p.selected(false).count()==0&&p.to.is_none()&&p.branch=="main"));
                                t.prepare_git(workspace::git::Action::Commit,w,cx);require!(t.git.confirming.is_none());
                            }
                            "include file"=>{t.git.include=true;t.prepare_git(workspace::git::Action::Commit,w,cx)}
                            "review commit"=>{
                                require!(t.git.confirming==Some(workspace::git::Action::Commit)&&t.git.message.read(cx).value().as_str()=="Add sample.rs");
                                require!(!t.git.busy&&!folder.join(".git/refs/heads/main").exists())
                            }
                            "confirm commit"=>{t.submit_git(w,cx);require!(t.git.busy)}
                            "commit succeeded"=>{
                                until!(!t.git.busy&&!t.review.loading);
                                require!(t.modal.is_none()&&folder.join(".git/refs/heads/main").is_file()&&t.review.snapshot.all.files.is_empty());
                            }
                            "checkout list"=>t.branch_picker(w,cx),
                            "create branch"=>{
                                until!(!t.branches.listing&&t.query.focus_handle(cx).is_focused(w));
                                require!(t.modal==Some(Modal::LocalBranches)&&t.branches.view.as_ref().is_some_and(|v|v.files==0&&v.branch=="main"));
                                key!("enter")
                            }
                            "invalid branch"=>{
                                until!(t.modal==Some(Modal::CreateBranch)&&t.query.focus_handle(cx).is_focused(w));
                                t.query.update(cx,|q,c|q.set_value("main",w,c));t.commit_dialog(w,cx)
                            }
                            "fix branch"=>{
                                require!(t.modal==Some(Modal::CreateBranch)&&!t.git.busy);
                                t.query.update(cx,|q,c|q.set_value("feature/layout",w,c))
                            }
                            "make branch"=>{key!("enter")}
                            "verify checkout"=>{
                                until!(!t.git.busy&&!t.review.loading&&t.modal.is_none());
                                require!(t.chat().info.branch=="feature/layout"&&folder.join(".git/refs/heads/feature/layout").is_file());
                                t.branch_picker(w,cx)
                            }
                            "filter branch"=>{
                                until!(!t.branches.listing&&t.query.focus_handle(cx).is_focused(w));
                                require!(t.branches.view.as_ref().is_some_and(|v|v.branch=="feature/layout"));
                                key!("m")
                            }
                            "select checkout"=>{until!(t.query.read(cx).value()=="m");key!("enter")}
                            "switch branch"=>{
                                until!(t.modal==Some(Modal::SwitchBranch));
                                require!(!t.git.busy&&t.branches.picked.as_ref().is_some_and(|v|v.name()=="main"));t.apply_checkout(w,cx)
                            }
                            "back on main"=>{
                                until!(!t.git.busy&&!t.review.loading&&t.modal.is_none());
                                require!(t.chat().info.branch=="main"&&t.review.snapshot.all.files.is_empty())
                            }
                            "select base"=>{
                                workspace::git::qa_feature_branch(&folder).map_err(|e|e.to_string())?;
                                t.choose_base(w,cx)
                            }
                            "branch filter"=>{until!(!t.review.branches.listing);require!(t.modal==Some(Modal::BaseBranch)&&t.review.branches.items.iter().any(|v|v.name=="main"));key!("m")}
                            "pick main"=>{require!(t.query.read(cx).value()=="m");key!("enter")}
                            "comparison result"=>{
                                until!(t.modal.is_none()&&!t.review.branches.busy);
                                require!(t.review.branches.patch.files.len()==1&&t.review.branches.label=="main → HEAD");
                                require!(t.review.branches.patch.raw.contains("ready"));
                                t.popup(Menu::DiffDisplay)
                            }
                            "diff mode menu"=>key!("down"),
                            "choose unified"=>key!("down"),
                            "switch split"=>key!("down"),
                            "confirm split"=>key!("enter"),
                            "split active"=>{
                                require!(t.prefs().diff_mode==workspace::diff_layout::Mode::Split);
                                t.session.prefs.diff_mode=Default::default();t.show_modal(Modal::ChangedFiles,w,cx)
                            }
                            "filter changes"=>{until!(t.query.focus_handle(cx).is_focused(w));key!("s")}
                            "go to file"=>{until!(t.query.read(cx).value().as_str()=="s");key!("enter")}
                            "annotate line"=>{
                                until!(t.modal.is_none());
                                let source=t.review.branches.patch.files[0].lines.iter().position(|v|v.text.contains("ready")&&v.right.is_some()).unwrap();
                                t.session.chat_mut().draft.text="Earlier".to_string();t.session.chat_mut().draft_version+=1;
                                t.sync_editor(w,cx);t.start_comment(0,source,false,w,cx)
                            }
                            "feedback"=>{until!(t.queue_field.focus_handle(cx).is_focused(w));key!("y")}
                            "submit note"=>{until!(t.queue_field.read(cx).value().as_str()=="y");key!("ctrl-enter")}
                            "note in draft"=>{
                                until!(t.modal.is_none());
                                let note=&t.chat().draft.text;
                                require!(note.starts_with("Earlier\n\nReview comment on sample.rs:")&&note.contains("ready")&&note.ends_with("\ny"));
                                t.session.chat_mut().draft.text.clear();t.session.chat_mut().draft_version+=1;t.sync_editor(w,cx);
                                if t.panel.is_some(){t.close_panel(w,cx)}
                            }
                            "new entry"=>{t.open_panel(Panel::Files,w,cx);t.open_files(None,w,cx)}
                            "create directory"=>{
                                until!(t.files.directory_visible());
                                t.prepare_file(Modal::NewFolder,None,w,cx);
                                t.query.update(cx,|s,c|s.set_value("samples",w,c));key!("enter")
                            }
                            "create empty file"=>{
                                until!(t.modal.is_none()&&t.files.directory_visible()&&t.files.dir==folder.join("samples"));
                                t.prepare_file(Modal::NewFile,None,w,cx);
                                t.query.update(cx,|s,c|s.set_value("unique.md",w,c));key!("enter")
                            }
                            "start editing file"=>{until!(t.modal.is_none()&&t.files.focused(w,cx));key!("z")}
                            "new text"=>{until!(t.files.dirty());require!(t.files.mode()==Some(workspace::preview::Mode::Source));t.popup(Menu::FileMode)}
                            "view source"=>key!("down"),
                            "preview choice"=>key!("down"),
                            "rendered file"=>key!("enter"),
                            "preview without save"=>{
                                until!(t.menu.is_none()&&t.files.mode()==Some(workspace::preview::Mode::Preview));
                                require!(t.files.unsaved_preview()&&!t.files.focused(w,cx)&&fs::read(folder.join("samples/unique.md")).unwrap().is_empty());key!("ctrl-s")
                            }
                            "save bytes"=>{
                                until!(!t.files.saving()&&!t.files.dirty());require!(fs::read(folder.join("samples/unique.md")).unwrap_or_default()==b"z");t.set_file_mode(workspace::preview::Mode::Split,w,cx)
                            }
                            "back to editing"=>{until!(t.files.focused(w,cx));key!("y")}
                            "live markdown"=>{
                                until!(t.files.dirty());require!(t.files.unsaved_preview()&&t.files.mode()==Some(workspace::preview::Mode::Split));t.set_file_mode(workspace::preview::Mode::Preview,w,cx)
                            }
                            "preview find"=>key!("ctrl-f"),
                            "source search"=>until!(t.files.searching(cx)&&t.files.mode()==Some(workspace::preview::Mode::Source)),
                            "close source search"=>key!("escape"),
                            "after source search"=>until!(!t.files.searching(cx)&&t.files.dirty()),
                            "copy edited"=>{
                                until!(t.files.dirty());
                                t.prepare_file(Modal::CopyFile,None,w,cx);
                                t.query.update(cx,|s,c|s.set_value("unique.md",w,c));key!("enter")
                            }
                            "duplicate file protected"=>{
                                until!(!t.files.saving());require!(t.modal==Some(Modal::CopyFile));
                                require!(fs::read(folder.join("samples/unique.md")).unwrap()==b"z")
                            }
                            "save elsewhere"=>{t.query.update(cx,|s,c|s.set_value("next.md",w,c));key!("enter")}
                            "copy loaded"=>{
                                until!(t.modal.is_none()&&t.files.display_path()==folder.join("samples/next.md")&&t.files.has_text());
                                require!(t.files.dirty()&&fs::read(folder.join("samples/next.md")).unwrap()==b"zy");key!("ctrl-shift-tab")
                            }
                            "cycle files"=>{require!(t.files.display_path()==folder.join("samples/unique.md"));key!("ctrl-tab")}
                            "cycle reversed"=>{require!(t.files.display_path()==folder.join("samples/next.md"));t.open_files(None,w,cx)}
                            "root folder"=>until!(t.files.directory_visible()&&t.files.dir==folder),
                            "tree down"=>key!("down"),
                            "tree open"=>key!("right"),
                            "tree visible"=>until!(t.files.row_names().contains(&"unique.md")),
                            "tree close"=>key!("left"),
                            "tree collapsed"=>{require!(!t.files.row_names().contains(&"unique.md"));key!("ctrl-f")}
                            "file filter"=>{until!(t.file_filter.focus_handle(cx).is_focused(w));key!("u")}
                            "last file"=>key!("n"),
                            "file filter enter"=>{until!(t.files.row_names()==["unique.md"]);key!("enter")}
                            "opened filtered"=>{
                                until!(t.files.display_path()==folder.join("samples/unique.md")&&t.files.has_text());
                                t.close_file(None,w,cx);require!(t.modal==Some(Modal::DiscardFile));t.commit_dialog(w,cx);
                                require!(!t.files.dirty()&&fs::read(folder.join("samples/unique.md")).unwrap()==b"z");t.close_panel(w,cx)
                            }
                            "file card"=>{
                                fs::write(folder.join("actions.txt"),"a new file\n").map_err(|e|e.to_string())?;
                                let item=Message::parse(&serde_json::json!({"type":"fileChange","id":"edit-file","status":"completed","changes":[{"path":"actions.txt","kind":{"type":"add"},"diff":"a new file\n"}]})).unwrap();
                                t.session.chat_mut().push(item);t.inspect_edit("edit-file",Some(0),w,cx)
                            }
                            "card review"=>{until!(t.panel==Some(Panel::Review)&&!t.review.loading);t.check_edit("edit-file",true,w,cx)}
                            "undo preview"=>{until!(t.changes.ready());require!(t.modal==Some(Modal::Patch)&&folder.join("actions.txt").is_file());key!("escape")}
                            "undo cancelled"=>{require!(t.modal.is_none()&&folder.join("actions.txt").is_file());t.check_edit("edit-file",true,w,cx)}
                            "undo check"=>{until!(t.changes.ready());t.apply_edit(w,cx)}
                            "undo complete"=>{until!(!t.git.busy);require!(t.modal.is_none()&&!folder.join("actions.txt").exists());t.check_edit("edit-file",false,w,cx)}
                            "reapply preview"=>{until!(t.changes.ready());require!(!t.changes.undo());t.apply_edit(w,cx)}
                            "reapply complete"=>{
                                until!(!t.git.busy);require!(fs::read(folder.join("actions.txt")).unwrap_or_default()==b"a new file\n");t.session.chat_mut().messages.retain(|m|m.id!="edit-file");t.close_panel(w,cx)
                            }
                            "terminal"=>{t.open_panel(Panel::Terminal,w,cx);require!(t.terminal.is_some())}
                            "terminal output"=>{
                                let Some(term)=t.terminal.as_ref() else{return Err("Terminal failed to open".into())};
                                if term.closed{return Err("PowerShell exited".into())}
                                until!(term.parser.screen().contents().contains("PS ")||term.parser.screen().contents().contains("interactive-"));
                                require!(term.cwd==folder.to_string_lossy()&&!term.closed)
                            }
                            "test terminal input"=>t.terminal.as_mut().unwrap().push(b"Write-Output (6 * 7)\r"),
                            "terminal result"=>until!(t.terminal.as_ref().is_some_and(|term|term.parser.screen().contents().lines().any(|v|v.trim()=="42"))),
                            "select shell output"=>{
                                let term=t.terminal.as_ref().unwrap();let screen=term.parser.screen();
                                let Some(r)=screen.rows(0,screen.size().1).position(|row|row.trim()=="42")else{return Ok(true)};
                                let Some(a)=t.term_tools.position(r as u16,0)else{return Ok(true)};
                                let b=t.term_tools.position(r as u16,2).unwrap();gesture(a,b,w,cx)
                            }
                            "terminal selection"=>{
                                let term=t.terminal.as_mut().unwrap();require!(term.grid.selection(term.parser.screen_mut()).as_deref()==Some("42"));key!("escape")
                            }
                            "selection cleared"=>{require!(!t.terminal.as_ref().unwrap().grid.has_selection());key!("ctrl-f")}
                            "terminal query"=>{until!(t.terminal_searching()&&t.term_tools.input.focus_handle(cx).is_focused(w));key!("4")}
                            "terminal find"=>key!("2"),
                            "terminal hit"=>{until!(t.terminal.as_ref().unwrap().grid.status()=="1/1");key!("escape")}
                            "return to shell"=>require!(!t.terminal_searching()&&t.term_focus.is_focused(w)),
                            "second shell"=>t.start_terminal(w,cx),
                            "separate shell"=>{
                                let term=t.terminal.as_ref().unwrap();
                                until!(term.parser.screen().contents().contains("PS "));
                                require!(!term.parser.screen().contents().lines().any(|v|v.trim()=="42"));
                            }
                            "previous terminal"=>key!("ctrl-pageup"),
                            "original output"=>require!(t.terminal.as_ref().is_some_and(|term|term.parser.screen().contents().lines().any(|v|v.trim()=="42"))),
                            "other project"=>{t.terminal.show(DEFAULT_PROJECT);require!(!t.terminal.is_some()&&t.terminal.any_live())}
                            "return to project"=>{t.terminal.show(&t.cwd());require!(t.terminal.is_some())}
                            "close first terminal"=>{t.end_current_terminal(w,cx);require!(t.terminal.is_some())}
                            "end terminal"=>{t.end_current_terminal(w,cx);require!(!t.terminal.any_live())}
                            "open browser"=>t.open_url(&format!("{base}/first"),w,cx),
                            "first title"=>{
                                until!(t.browser.current().is_some_and(|v|v.visible&&v.title=="First test page"&&!v.loading));
                                t.browser.navigate(&format!("{base}/second"))
                            }
                            "second title"=>until!(t.browser.current().is_some_and(|v|v.title=="Second test page"&&v.can_back&&!v.loading)),
                            "go back"=>t.browser.view().unwrap().go_back(),
                            "back result"=>until!(t.browser.current().is_some_and(|v|v.title=="First test page"&&v.can_forward&&!v.loading)),
                            "find on page"=>key!("ctrl-f"),
                            "find field"=>{
                                until!(t.find_page.tab.is_some()&&t.find_page.input.focus_handle(cx).is_focused(w));
                                key!("t")
                            }
                            "find e"=>{require!(t.find_page.input.read(cx).value().as_str()=="t");key!("e")}
                            "find s"=>key!("s"),
                            "find t"=>key!("t"),
                            "results shown"=>{
                                until!(t.find_page.matches==Some(Ok((1,2))));
                                require!(t.browser.current().is_some_and(|v|v.layout[1]==170));key!("enter")
                            }
                            "second match"=>{until!(t.find_page.matches==Some(Ok((2,2))));key!("shift-enter")}
                            "first match"=>{until!(t.find_page.matches==Some(Ok((1,2))));t.toggle_find_case(w,cx)}
                            "case sensitive"=>{until!(t.find_page.matches==Some(Ok((1,1))));key!("escape")}
                            "clear find"=>until!(t.find_page.tab.is_none()&&t.browser.current().is_some_and(|v|v.layout[1]==131)),
                            "history key"=>{require!(t.history.rows.len()==2&&t.history.rows[0].url.ends_with("/first"));key!("ctrl-h")}
                            "history filter"=>{require!(t.modal==Some(Modal::History));key!("c")}
                            "matched page"=>{
                                until!(t.query.read(cx).value().as_str()=="c");
                                require!(t.visible_links(cx)==[format!("{base}/second")]);key!("escape")
                            }
                            "dismiss history"=>require!(t.modal.is_none()&&t.browser.current().unwrap().url.ends_with("/first")),
                            "mute page"=>t.toggle_tab_mute(t.browser.current().unwrap().id),
                            "unmute page"=>{until!(t.browser.current().unwrap().muted);t.toggle_tab_mute(t.browser.current().unwrap().id)}
                            "audio restored"=>until!(!t.browser.current().unwrap().muted),
                            "rename tab"=>{t.target=t.browser.current().unwrap().id.to_string();t.show_modal(Modal::RenameTab,w,cx)}
                            "apply rename"=>{t.query.update(cx,|s,c|s.set_value("My test page",w,c));key!("enter")}
                            "renamed"=>require!(t.modal.is_none()&&t.browser.current().unwrap().label()=="My test page"),
                            "separate chat tabs"=>key!("ctrl-n"),
                            "other tab set"=>{require!(t.session.active!=home&&t.browser.tabs.is_empty()&&t.browser.closed.is_empty());t.add_tab(w,cx)}
                            "back to browser"=>{require!(t.browser.tabs.len()==1&&t.browser.current().unwrap().url.is_empty());key!("alt-left")}
                            "restored browser"=>{
                                require!(t.session.active==home&&t.browser.current().is_some_and(|tab|tab.label()=="My test page"&&tab.can_forward));
                                if t.panel!=Some(Panel::Browser){t.open_panel(Panel::Browser,w,cx)}
                                until!(t.browser.current().unwrap().visible)
                            }
                            "create bookmark"=>key!("ctrl-d"),
                            "validate bookmark"=>{
                                require!(t.modal==Some(Modal::EditBookmark)&&t.saved.url.read(cx).value().as_str()==format!("{base}/first"));
                                t.query.update(cx,|s,c|s.set_value("Local page",w,c))
                            }
                            "menu background"=>{until!(t.browser.backdrop().is_some());require!(t.chat().draft.empty())}
                            "save bookmark"=>t.finish_bookmark(false,w,cx),
                            "bookmark persisted"=>{
                                require!(t.modal.is_none()&&t.saved.library.items.len()==1&&t.saved.library.items[0].name=="Local page");
                                require!(!t.bookmarks_shown())
                            }
                            "toggle bookmark bar"=>t.session.prefs.bookmarks_bar=browser::library::Bar::Always,
                            "check bookmark bar"=>{until!(t.browser.current().is_some_and(|v|v.visible&&v.layout[1]==160));require!(t.bookmarks_shown())}
                            "close bookmark bar"=>t.session.prefs.bookmarks_bar=browser::library::Bar::NewTab,
                            "switch tab"=>{until!(t.browser.current().is_some_and(|v|v.visible&&v.layout[1]==131));key!("ctrl-t")}
                            "second address"=>{require!(t.browser.tabs.len()==2);t.open_url(&format!("{base}/second"),w,cx)}
                            "drag tab"=>{
                                until!(t.browser.current().is_some_and(|v|v.visible&&v.title=="Second test page"&&!v.loading));
                                let a=t.web_tabs.bounds_for_item(0).unwrap().center()+t.web_tabs.offset();
                                let b=t.web_tabs.bounds_for_item(1).unwrap().center()+t.web_tabs.offset();
                                gesture((a.x.into(),a.y.into()),(b.x.into(),b.y.into()),w,cx)
                            }
                            "moved tab"=>{
                                require!(t.browser.active==0&&t.browser.tabs[0].title=="Second test page");
                                let a=t.browser.tabs[0].id;let b=t.browser.tabs[1].id;
                                require!(t.browser.move_tab(a,b));require!(t.browser.active==1)
                            }
                            "new adjacent"=>{t.target=t.browser.tabs[0].id.to_string();t.tab_to_right(false,w,cx)}
                            "adjacent verified"=>{require!(t.browser.active==1&&t.browser.tabs.len()==3&&t.browser.tabs[1].url.is_empty());t.close_tab(1,w,cx)}
                            "duplicate tab"=>{t.target=t.browser.tabs[0].id.to_string();t.tab_to_right(true,w,cx)}
                            "duplicate loaded"=>{
                                until!(t.browser.current().is_some_and(|v|v.visible&&!v.loading&&v.title=="First test page"));
                                require!(t.browser.tabs.len()==3&&t.browser.active==1&&t.browser.tabs[1].id!=t.browser.tabs[0].id);t.close_tab(1,w,cx)
                            }
                            "restore second"=>require!(t.browser.active==1&&t.browser.tabs.len()==2),
                            "reopen setup"=>{until!(t.browser.current().is_some_and(|v|v.visible&&v.title=="Second test page"&&!v.loading));t.close_tab(1,w,cx)}
                            "closed URL"=>{require!(t.browser.tabs.len()==1);key!("ctrl-shift-t")}
                            "restored URL"=>until!(t.browser.tabs.len()==2&&t.browser.current().is_some_and(|v|v.title=="Second test page"&&!v.loading)),
                            "close restored"=>t.close_tab(1,w,cx),
                            "picker"=>{until!(t.browser.current().is_some_and(|v|v.visible&&v.title=="First test page"&&!v.loading));t.begin_web_tool(browser::Intent::Element,w,cx)}
                            "element preview"=>{
                                until!(t.modal==Some(Modal::BrowserExcerpt));
                                require!(t.chat().draft.empty()&&t.excerpt.contains("First test page")&&t.excerpt.contains("Selected <p>"));
                                t.commit_dialog(w,cx)
                            }
                            "insert excerpt"=>require!(t.chat().draft.text.contains("First test page")&&t.modal.is_none()),
                            "clear excerpt"=>{t.session.chat_mut().draft.text.clear();t.session.chat_mut().draft_version+=1;t.sync_editor(w,cx)}
                            "capture page"=>{if t.panel.is_none(){t.open_panel(Panel::Browser,w,cx)}until!(t.browser.current().is_some_and(|v|v.visible));t.begin_web_tool(browser::Intent::Screenshot,w,cx)}
                            "captured bytes"=>{
                                until!(t.chat().draft.files.len()==1);
                                let path=PathBuf::from(&t.chat().draft.files[0]);
                                require!(path.parent()==Some(Path::new(DATA).join("attachments").as_path()));
                                require!(path.file_name().unwrap().to_string_lossy().starts_with("Pasted-"));
                                let bytes=fs::read(&path).unwrap();
                                require!(bytes.starts_with(b"\x89PNG\r\n\x1a\n")&&bytes.len()>1024);
                                t.session.chat_mut().draft.files.clear();
                                fs::remove_file(path).unwrap();
                            }
                            "open annotation"=>{
                                if t.panel.is_none(){t.open_panel(Panel::Browser,w,cx)}
                                until!(t.browser.current().is_some_and(|v|v.visible&&v.layout[0]+v.layout[2]>=t.last_bounds.0 as i32-2));
                                t.toggle_annotation(w,cx)
                            }
                            "annotation layer"=>{
                                until!(t.current_annotation()&&t.browser.current().is_some_and(|v|!v.visible));
                                require!(t.chat().draft.empty());
                            }
                            "click layer"=>{
                                let p=(t.last_bounds.0-135.,220.);
                                gesture(p,p,w,cx)
                            }
                            "point comment"=>{require!(t.annotation.as_ref().is_some_and(|s|s.edit.is_some_and(|e|e.1.point())));key!("x")}
                            "type comment"=>{require!(t.comment.read(cx).value().as_str()=="x");key!("enter")}
                            "save comment"=>require!(t.annotation.as_ref().is_some_and(|s|s.notes.len()==1&&s.notes[0].text=="x"&&s.edit.is_none())&&t.chat().draft.empty()),
                            "drag selection"=>gesture((t.last_bounds.0-89.,387.),(t.last_bounds.0-244.,295.),w,cx),
                            "comment rectangle"=>{
                                require!(t.annotation.as_ref().is_some_and(|s|s.edit.is_some_and(|e|!e.1.point())));
                                t.comment.update(cx,|s,c|s.set_value("Align this area",w,c));t.save_comment(w,cx)
                            }
                            "saved rectangle"=>{require!(t.annotation.as_ref().is_some_and(|s|s.notes.len()==2));key!("escape")}
                            "confirm discard"=>{require!(t.current_annotation()&&t.chat().draft.empty());key!("escape")}
                            "dismiss discard"=>require!(t.current_annotation()&&t.chat().draft.empty()),
                            "add annotations"=>{t.session.chat_mut().draft.text="Keep this intro".into();t.add_annotations(w,cx)}
                            "marked draft"=>{
                                until!(t.annotation.is_none()&&t.chat().draft.files.len()==1);
                                require!(t.chat().draft.text.starts_with("Keep this intro\n\nComments on http://127.0.0.1")&&t.chat().draft.text.contains("1. at (")&&t.chat().draft.text.contains("2. from (")&&t.chat().draft.text.contains("Align this area"));
                                let path=PathBuf::from(&t.chat().draft.files[0]);
                                require!(path.parent()==Some(Path::new(DATA).join("attachments").as_path()));
                                require!(path.file_name().unwrap().to_string_lossy().starts_with("Pasted-"));
                                let img=image::open(&path).unwrap().into_rgba8();
                                require!(img.pixels().any(|p|p.0==[36,105,233,255]));
                                fs::remove_file(path).unwrap()
                            }
                            "reset annotation"=>{t.session.chat_mut().draft=Default::default();t.session.chat_mut().draft_version+=1;t.sync_editor(w,cx)}
                            "try download"=>{
                                if t.panel.is_none(){t.open_panel(Panel::Browser,w,cx)}
                                until!(t.browser.current().is_some_and(|v|v.visible&&v.view.is_some()));
                                t.browser.view().unwrap().test_transfer(&base)
                            }
                            "decline download"=>{
                                until!(t.modal==Some(Modal::Downloads)&&t.downloads.pending());
                                let job=&t.downloads.rows[0];require!(job.name=="example.txt"&&job.site=="127.0.0.1");
                                t.transfer(job.token,browser::downloads::Choice::Cancel)
                            }
                            "decline verified"=>{until!(t.downloads.rows[0].state==browser::downloads::State::Canceled);key!("escape")}
                            "try again"=>{
                                until!(t.modal.is_none()&&t.browser.current().is_some_and(|v|v.visible));t.browser.view().unwrap().test_transfer(&base)
                            }
                            "save download"=>{
                                until!(t.modal==Some(Modal::Downloads)&&t.downloads.pending());
                                t.transfer(t.downloads.rows[0].token,browser::downloads::Choice::Save)
                            }
                            "file arrived"=>match &t.downloads.rows[0].state{
                                browser::downloads::State::Saved(file)=>{
                                    require!(file.starts_with(browser::downloads::folder())&&fs::read(file).unwrap()==b"local download test");key!("escape")
                                }
                                browser::downloads::State::Failed(e)=>return Err(e.clone()),
                                _=>return Ok(true)
                            }
                            "downloads closed"=>{
                                require!(t.modal.is_none());t.downloads.clear();require!(t.downloads.rows.is_empty());
                                require!(fs::read_dir(browser::downloads::folder()).unwrap().flatten().filter(|v|v.path().is_file()).count()==1);
                                t.show_modal(Modal::ClearHistory,w,cx)
                            }
                            "clear browsing list"=>{require!(!t.history.rows.is_empty());t.commit_dialog(w,cx)}
                            "list cleared"=>require!(t.history.rows.is_empty()&&t.modal.is_none()),
                            "cancel inactive request"=>{
                                if t.panel.is_none(){t.open_panel(Panel::Browser,w,cx)}
                                until!(t.browser.current().is_some_and(|v|v.visible));
                                retained_tab=t.browser.current().map(|v|v.id);
                                let _=t.browser.begin(home.clone(),browser::Intent::Element);t.add_tab(w,cx);
                                require!(t.browser.pending.is_none())
                            }
                            "empty tab"=>require!(t.chat().draft.empty()&&t.modal.is_none()),
                            "address focus"=>require!(t.browser.tabs.len()==2&&t.address.focus_handle(cx).is_focused(w)),
                            "new tab hint"=>{require!(t.bookmarks_shown());key!("down")}
                            "new tab cancel"=>{require!(t.launcher.index==Some(0));key!("escape")}
                            "close tab"=>key!("ctrl-w"),
                            "browser retained"=>{
                                // The shortcut is deferred and WebView2 posts titles separately.
                                until!(t.browser.tabs.len()==1);
                                require!(t.browser.current().is_some_and(|v|Some(v.id)==retained_tab));
                                until!(t.browser.current().is_some_and(|v|v.title=="First test page"));
                                key!("ctrl-shift-b")
                            }
                            "tabs hidden"=>{require!(t.panel.is_none()&&t.hidden_panel==Some(Panel::Browser));key!("ctrl-shift-f")}
                            "workspace full"=>{require!(t.panel==Some(Panel::Browser)&&(t.web_zoom||t.last_bounds.0<700.));key!("ctrl-shift-b")}
                            "layout split"=>{
                                if t.last_bounds.0>=700.{require!(t.panel==Some(Panel::Browser)&&!t.web_zoom);key!("ctrl-shift-b")}
                                else{require!(t.panel.is_none())}
                            }
                            "layout hidden"=>{require!(t.panel.is_none());key!("ctrl-alt-b")}
                            "layout restored"=>{
                                until!(t.panel==Some(Panel::Browser)&&t.browser.current().is_some_and(|tab|tab.visible&&tab.title=="First test page"));
                                key!("ctrl-f4")
                            }
                            "return to chat"=>require!(t.panel.is_none()&&t.editor.focus_handle(cx).is_focused(w)),
                            "waveform"=>{t.dictation.recording=Some(crate::voice::Recording::fixture());w.focus(&t.focus,cx)}
                            "cancel dictation"=>{require!(t.dictation.recording.as_ref().is_some_and(|r|r.view(48).bars.iter().any(|x|*x>0.2)));key!("escape")}
                            "voice canceled"=>require!(!t.dictation.active()&&t.chat().draft.empty()&&t.editor.focus_handle(cx).is_focused(w)),
                            "type draft"=>key!("z"),
                            "new chat"=>{require!(t.chat().draft.text=="z");key!("ctrl-n")}
                            "previous chat"=>{require!(t.session.active!=home&&t.chat().draft.empty());key!("alt-left")}
                            "draft restored"=>require!(t.session.active==home&&t.chat().draft.text=="z"&&t.editor.read(cx).cursor()==1),
                            "save local draft"=>{
                                t.shelf=crate::recovery::Shelf::fixture(&folder);
                                require!(t.checkpoint());require!(t.shelf.entries.len()==1&&t.shelf.error.is_none())
                            }
                            "simulate restart"=>{
                                t.new_chat(String::new(),w,cx);
                                t.session.chats.remove(&home);t.session.back.retain(|id|id!=&home);
                                t.shelf=crate::recovery::Shelf::fixture(&folder);
                                require!(t.draft_count()==1&&t.chat().draft.empty())
                            }
                            "open drafts"=>t.show_modal(Modal::Drafts,w,cx),
                            "restore saved"=>{require!(t.modal==Some(Modal::Drafts));key!("enter")}
                            "restored saved contents"=>{require!(t.modal.is_none()&&t.editor.read(cx).value().as_str()=="z"&&t.chat().info.cwd==folder.to_string_lossy());require!(!t.chat().busy())}
                            "remove saved draft"=>{t.target=t.chat().draft_id.clone();t.show_modal(Modal::DeleteDraft,w,cx)}
                            "confirm removal"=>t.commit_dialog(w,cx),
                            "removed"=>{require!(t.shelf.entries.is_empty()&&t.chat().draft.empty()&&t.editor.read(cx).value().is_empty());t.shelf=Default::default()}
                            "reduce motion"=>{t.session.prefs.reduce_motion=true;t.session.prefs.sidebar_hidden=true;}
                            "reduced hidden"=>{require!(t.motion.reduced);t.session.prefs.sidebar_hidden=false}
                            "reduced shown"=>require!(t.motion.reduced&&!t.session.prefs.sidebar_hidden),
                            "live fixture"=>{t.switch("example-0".to_owned(),w,cx);t.focus_editor(w,cx)}
                            "new window"=>{require!(t.test_child.is_none());t.launch_window(None,w,cx)}
                            "separate editor"=>{
                                until!(t.test_child.is_some());
                                let (handle,view)=t.test_child.clone().unwrap();
                                require!(handle.window_id()!=w.window_handle().window_id());
                                let changed=handle.update(cx,|_,other,cx|{
                                    view.update(cx,|child,cx|{
                                        if !child.session.is_new()||!child.session.client.multiple(){return false}
                                        child.insert_text("Only in the new window".into(),other,cx);
                                        child.chat().draft.text=="Only in the new window"&&child.session.client.draft("sample",true)
                                    }).unwrap_or(false)
                                }).unwrap_or(false);
                                require!(changed&&!t.session.client.draft("sample",false)&&t.chat().draft.empty())
                            }
                            "close child"|"close mirror"=>{
                                let (handle,_)=t.test_child.take().ok_or("Window closed early")?;
                                handle.update(cx,|_,other,_|other.remove_window()).map_err(|e|e.to_string())?
                            }
                            "child gone"=>{until!(!t.session.client.multiple());require!(t.session.client.draft("sample",false))}
                            "new chat window"=>{t.launch_window(Some(t.session.active.clone()),w,cx)}
                            "mirror history"=>{
                                until!(t.test_child.is_some());
                                let (handle,view)=t.test_child.clone().unwrap();
                                let same=handle.update(cx,|_,_,cx|view.update(cx,|c,_|{
                                    c.session.active==t.session.active&&c.chat().messages.len()==t.chat().messages.len()
                                        &&c.chat().draft_id!=t.chat().draft_id&&c.chat().access==Access::Workspace
                                }).unwrap_or(false)).unwrap_or(false);require!(same)
                            }
                            "focus parent"=>{until!(!t.session.client.multiple());t.focus_editor(w,cx)}
                            "add scroll content"=>{
                                for i in 0..22{t.session.chat_mut().push(Message::new(&format!("rail-{i}"),crate::model::Role::Info,"Scrollbar measurement line"))}
                                t.session.chat_mut().auto_scroll=true;t.chat_scroll.scroll_to_bottom()
                            }
                            "scroll arrow"=>{
                                until!(t.chat_scroll.max_offset().y>px(120.)&&t.at_end());
                                let b=t.chat_scroll.bounds();let spot=(f32::from(b.right())-5.,f32::from(b.top())+5.);
                                gesture(spot,spot,w,cx)
                            }
                            "arrow moved"=>{
                                require!(!t.chat().auto_scroll&&t.chat_scroll.max_offset().y+t.chat_scroll.offset().y>=px(26.));
                                t.chat_scroll.scroll_to_bottom()
                            }
                            "thumb up"=>{
                                until!(t.at_end());
                                let b=t.chat_scroll.bounds();let x=f32::from(b.right())-5.;let y=t.last_bounds.1-17.;
                                gesture((x,y),(x,f32::from(b.top())+13.),w,cx)
                            }
                            "page down"=>{
                                require!(t.chat_scroll.offset().y>=px(-2.)&&!t.chat().auto_scroll);
                                let b=t.chat_scroll.bounds();let spot=(f32::from(b.right())-5.,t.last_bounds.1-40.);
                                gesture(spot,spot,w,cx)
                            }
                            "thumb bottom"=>{
                                require!(t.chat_scroll.offset().y<px(-10.));
                                let b=t.chat_scroll.bounds();let x=f32::from(b.right())-5.;
                                let start=scroll::thumb_test(&t.chat_scroll,t.last_bounds.1);
                                gesture((x,start),(x,t.last_bounds.1-2.),w,cx)
                            }
                            "restore scroll content"=>{
                                require!(t.chat().auto_scroll&&t.at_end());
                                t.session.chat_mut().messages.retain(|m|!m.id.starts_with("rail-"));t.chat_scroll.scroll_to_bottom()
                            }
                            "find chat"=>key!("ctrl-f"),
                            "chat term"=>{until!(t.finder.place==Some(find_chat::Where::Chat)&&t.finder.input.focus_handle(cx).is_focused(w));key!("r")}
                            "chat u"=>key!("u"),
                            "chat s"=>key!("s"),
                            "chat t"=>key!("t"),
                            "chat hits"=>{until!(t.session.found.hits.len()==3);require!(t.session.found.selected==2);key!("enter")}
                            "next chat hit"=>{require!(t.session.found.selected==0);key!("shift-enter")}
                            "previous chat hit"=>{require!(t.session.found.selected==2);key!("escape")}
                            "chat find closed"=>{require!(t.session.found.hits.is_empty()&&t.finder.place.is_none()&&t.chat().turn.is_some());t.focus_editor(w,cx)}
                            "create temporary"=>key!("ctrl-shift-n"),
                            "type temporary"=>{require!(t.chat().temporary==Some(Temporary::Scratch));key!("x")}
                            "temporary close"=>{until!(t.chat().draft.text=="x");require!(t.local_drafts().iter().all(|v|v.id!=t.chat().draft_id));key!("ctrl-w")}
                            "temporary confirm"=>{require!(t.modal==Some(Modal::CloseTemporary));t.commit_dialog(w,cx)}
                            "temporary gone"=>{require!(t.session.active=="example-0"&&t.chat().temporary.is_none());t.focus_editor(w,cx)}
                            "parent input"=>key!("p"),
                            "side shortcut"=>{until!(t.chat().draft.text=="p");key!("ctrl-alt-s")}
                            "side draft"=>{until!(t.side.input.focus_handle(cx).is_focused(w));key!("q")}
                            "side isolated"=>{until!(t.side_thread().is_some_and(|(_,chat)|chat.draft.text=="q"));require!(t.chat().draft.text=="p");t.show_side_chat(true,w,cx)}
                            "new side chat"=>{require!(t.side_thread().is_some_and(|(_,chat)|chat.draft.empty()));t.request_temp_close(&t.side.slot.clone(),w,cx)}
                            "side previous"=>{
                                until!(t.side.input.read(cx).value().as_str()=="q");
                                let key=t.side_thread().unwrap().0.to_owned();let a=t.session.chats.get_mut(&key).unwrap();
                                a.push(Message::new("side-id",crate::model::Role::Agent,"Sample reply"));
                            }
                            "add answer"=>t.add_side_answer(&t.side.slot.clone(),"side-id",w,cx),
                            "draft includes reply"=>{require!(t.chat().draft.text=="p\n\nSample reply"&&t.chat().sending.is_none());t.show_side_chat(false,w,cx)}
                            "close side"=>{require!(t.side_thread().is_some());t.request_temp_close(&t.side.slot.clone(),w,cx)}
                            "discard side"=>{require!(t.modal==Some(Modal::CloseTemporary));t.commit_dialog(w,cx)}
                            "return parent"=>{
                                require!(t.panel.is_none()&&t.chat().draft.text=="p\n\nSample reply"&&t.session.chats.values().all(|c|c.temporary.is_none()));
                                t.session.chat_mut().draft.text.clear();t.session.chat_mut().draft_version+=1;t.sync_editor(w,cx);t.focus_editor(w,cx)
                            }
                            "inline editor"=>{
                                t.session.chat_mut().draft.text="Not sent".into();t.session.chat_mut().draft_version+=1;
                                t.sync_editor(w,cx);t.example_revision(false,w,cx)
                            }
                            "edit keystroke"=>{until!(t.revision.visible()&&t.revision.input.focus_handle(cx).is_focused(w));key!("y")}
                            "edit field only"=>{
                                until!(t.revision.input.read(cx).value().ends_with(".y"));
                                require!(t.editor.read(cx).value()=="Not sent"&&t.chat().draft.text=="Not sent"&&!t.chat().busy());key!("escape")
                            }
                            "keep original"=>{
                                until!(!t.revision.visible()&&t.editor.focus_handle(cx).is_focused(w));
                                require!(t.chat().draft.text=="Not sent"&&t.chat().messages.last().is_some_and(|m|m.text.ends_with("layouts.")));
                                let chat=t.session.chat_mut();chat.messages.pop();chat.turn=Some("example-turn".into());chat.started=Some(std::time::Instant::now());chat.access=Access::Full
                            }
                            "ask while running"=>{
                                t.session.chat_mut().draft.text="unfinished".into();t.session.chat_mut().draft_version+=1;
                                t.sync_editor(w,cx);t.example_questions(w,cx)
                            }
                            "choose suggestion"=>{
                                until!(t.reply_key().is_some());require!(t.chat().reply_batch().is_empty()&&t.editor.read(cx).value()=="unfinished");
                                t.use_first_suggestion(w,cx)
                            }
                            "next question"=>{
                                until!(t.response.input.focus_handle(cx).is_focused(w)&&t.response.input.read(cx).value()=="Chat and browser side by side");
                                require!(t.chat().reply_batch().len()==1&&t.chat().sending.is_none());key!("ctrl-enter")
                            }
                            "free text reply"=>{
                                until!(t.chat().active_prompt().is_some_and(|q|q.options.is_empty())&&t.response.input.read(cx).value().is_empty());key!("z")
                            }
                            "response stays separate"=>{
                                until!(t.chat().reply_batch().len()==2);
                                require!(t.chat().reply_batch()[1].answer=="z"&&t.chat().draft.text=="unfinished"&&t.chat().sending.is_none());
                                key!("escape")
                            }
                            "dismiss new reply"=>{require!(t.editor.focus_handle(cx).is_focused(w));t.skip_suggestion(w,cx)}
                            "return to first"=>require!(t.response.input.read(cx).value()=="Chat and browser side by side"),
                            "skip first"=>t.skip_suggestion(w,cx),
                            "reply gone"=>{
                                require!(t.reply_key().is_none()&&t.chat().sending.is_none()&&t.chat().reply_batch().is_empty());
                                t.session.chat_mut().draft.text.clear();t.session.chat_mut().draft_version+=1;t.sync_editor(w,cx);t.focus_editor(w,cx)
                            }
                            "ask question"=>{
                                t.session.event(serde_json::json!({"id":122,"method":"item/tool/requestUserInput","params":{
                                    "threadId":"example-0","questions":[{"id":"a","question":"Where?","options":[{"label":"Here"},{"label":"There"}]},{"id":"b","question":"Any notes?"}]
                                }}));
                                t.sync_editor(w,cx)
                            }
                            "second option"=>{require!(t.focus.is_focused(w)&&t.prompt.option==Some(0));key!("down")}
                            "first option"=>{require!(t.prompt.option==Some(1));key!("up")}
                            "number option"=>{require!(t.prompt.option==Some(0));key!("2")}
                            "hold choice"=>{require!(t.prompt.option==Some(1));w.defer(cx,|w,cx|{
                                let _=w.dispatch_event(PlatformInput::KeyDown(KeyDownEvent{
                                    keystroke:Keystroke::parse("enter").unwrap(),is_held:true,prefer_character_input:false,
                                }),cx);
                            })}
                            "accept choice"=>{require!(t.prompt.option==Some(1)&&t.chat().requests.front().is_some_and(|q|q.index==0));key!("enter")}
                            "free answer"=>{require!(t.chat().requests.front().is_some_and(|q|q.index==1&&q.answers["a"]["answers"][0]=="There"));key!("tab")}
                            "answer focus"=>{until!(t.answer.focus_handle(cx).is_focused(w));key!("m")}
                            "answer typed"=>{until!(t.answer.read(cx).value()=="m");key!("enter")}
                            "question gone"=>{
                                require!(t.chat().requests.is_empty()&&t.editor.focus_handle(cx).is_focused(w)&&t.chat().draft.empty());
                                t.session.event(serde_json::json!({"id":123,"method":"item/commandExecution/requestApproval","params":{
                                    "threadId":"example-0","command":"echo fixture","availableDecisions":["accept","acceptForSession","decline"]
                                }}));t.sync_editor(w,cx)
                            }
                            "no implicit approval"=>{require!(t.focus.is_focused(w));key!("enter")}
                            "scope preview"=>{require!(t.session.request_key().is_some());t.show_session_scope(&t.session.request_key().unwrap(),true)}
                            "scope back"=>key!("escape"),
                            "scope safe"=>{require!(t.session.request_key().is_some()&&!t.chat().cancel_requested);t.approve_session(&t.session.request_key().unwrap(),w,cx)}
                            "decline request"=>{require!(t.session.request_key().is_some());t.respond(&t.session.request_key().unwrap(),false,None,w,cx)}
                            "composer back"=>require!(t.session.request_key().is_none()&&t.editor.focus_handle(cx).is_focused(w)),
                            "activity unread"=>{
                                t.session.event(serde_json::json!({"method":"thread/readState/changed","params":{"threadId":"example-2","readState":{"revision":"r1","firstUnread":{"turnId":"t1"}}}}));
                                key!("ctrl-alt-u")
                            }
                            "activity sections"=>{require!(t.attention.active&&t.attention.held.contains("example-2"));key!("shift-escape")}
                            "mark read confirmation"=>{require!(t.menu==Some(Menu::MarkRead));key!("escape")}
                            "cancel mark"=>{require!(t.menu.is_none()&&t.session.unread("example-2"));key!("shift-escape")}
                            "read choice"=>{require!(t.menu==Some(Menu::MarkRead));key!("down")}
                            "confirm read"=>key!("enter"),
                            "leave activity"=>{
                                require!(t.menu.is_none()&&t.attention.confirmation.len()==0);
                                t.session.event(serde_json::json!({"method":"thread/readState/changed","params":{"threadId":"example-2","readState":{"revision":"r2","firstUnread":null}}}));
                                require!(t.attention.held.contains("example-2")&&!t.session.unread("example-2"));
                                key!("ctrl-alt-u")
                            }
                            "activity cleared"=>{require!(!t.attention.active&&t.attention.held.is_empty());t.motion.drawer_open=false;t.focus_editor(w,cx)}
                            "pin layout"=>{
                                if t.last_bounds.0<730.{t.motion.drawer_open=true}
                                t.session.prefs.pinned=vec!["example-3".into(),"example-4".into()];
                                t.session.prefs.projects=vec![r"D:\Projects\Desktop".into(),r"D:\Projects\Research".into()];
                                t.session.prefs.collapsed=t.project_paths().into_iter().collect();
                                t.side_scroll=ScrollHandle::new();t.reveal=Default::default();
                            }
                            "move pin"|"move project"|"move recent"=>{
                                let a=if stage=="move project"{4}else{1};
                                let at=|i|t.side_scroll.bounds_for_item(i).map(|b|(f32::from(b.left())+85.,f32::from(b.center().y)));
                                let (Some(start),Some(end))=(at(a),at(a+1))else{return Ok(true)};
                                gesture(start,end,w,cx)
                            }
                            "pin moved"=>require!(t.prefs().pinned==["example-4","example-3"]),
                            "project moved"=>{
                                require!(t.project_paths()[0]==r"D:\Projects\Research");
                                t.session.prefs.show_projects=false;t.session.prefs.pinned.clear();t.side_scroll=ScrollHandle::new();
                            }
                            "recent moved"=>{require!(t.prefs().order.manual&&t.prefs().order.chats.get(1).is_some_and(|s|s=="example-0"))}
                            "reset groups"=>{
                                t.session.prefs.order=Default::default();t.session.prefs.show_projects=true;
                                t.session.prefs.projects.clear();t.session.prefs.collapsed.clear();t.session.prefs.newest_first=false;t.side_scroll=ScrollHandle::new();
                            }
                            "reveal chat"=>{require!(t.session.active=="example-0"&&t.side_scroll.max_offset().y>px(0.));t.prepare_reveal();require!(t.reveal.pending())}
                            "revealed"=>{
                                until!(!t.reveal.pending());
                                let view=&t.side_scroll;
                                let bottom=view.bounds_for_item(view.children_count().saturating_sub(1)).unwrap().bottom()+view.offset().y;
                                // Fractional layout and rounded Windows scroll offsets can differ by two logical pixels.
                                if bottom>view.bounds().bottom()+px(2.){
                                    return Err(format!("Chat bottom {bottom:?} fell below {:?} at {:?} of {:?}",view.bounds().bottom(),view.offset(),view.max_offset()))
                                }
                                t.session.prefs.newest_first=true
                            }
                            "close drawer"=>{t.motion.drawer_open=false;t.focus_editor(w,cx)}
                            "follow-up draft"=>{require!(t.chat().turn.is_some());key!("k")}
                            "queue shortcut"=>{require!(t.chat().draft.text=="k");key!("ctrl-enter")}
                            "queue pending"=>require!(t.chat().queue.pending&&t.chat().queue.incoming.as_ref().is_some_and(|d|d.text=="k")&&t.chat().draft.empty()&&t.chat().sending.is_none()),
                            _=>{}
                        }
                        cx.notify();Ok(false)
                    });
                    match wait{
                        Ok(Ok(false))=>{finished.push(stage.to_owned());break}
                        Ok(Ok(true)) if since.elapsed().as_secs()<if stage=="first title"{25}else{12}=>continue,
                        Ok(Err(detail))=>error=Some(format!("{stage} failed. Condition {detail}")),
                        _=>error=Some(format!("{stage} timed out. Last page search {:?}.",weak.read_with(ctx,|t,cx|(t.panel,t.finder.place,t.finder.input.read(cx).value().to_string(),t.review.search_progress(),t.session.found.hits.len(),t.find_page.tab,t.find_page.matches,t.find_page.query,t.browser.current().map(|b|(b.title.clone(),b.visible,b.loading,b.error.clone(),b.layout)),t.modal,t.branches.problem.clone())).ok())),
                    }
                    break 'stages
                }
            }
            let report=serde_json::json!({"ok":error.is_none(),"elapsedMs":start.elapsed().as_millis(),"checked":finished.len(),"stages":finished,"failed":error});
            let _=fs::write(&result,serde_json::to_vec_pretty(&report).unwrap());
            let _=weak.update_in(ctx,|t,w,cx|{if let Some((handle,_))=t.test_child.take(){let _=handle.update(cx,|_,other,_|other.remove_window());}t.force_close=true;w.remove_window()});
        }).detach()
    }
}

#[cfg(test)]
mod server_tests {
    use super::fixture_headers;
    use std::io::Read;
    #[test]
    fn handles_split_http_request_and_ignores_preconnects() {
        assert!(fixture_headers(&mut &b""[..]).is_none());
        let mut parts = &b"GET /se"[..];
        let mut request = (&mut parts).chain(&b"cond HTTP/1.1\r\nHost: localhost\r\n\r\n"[..]);
        assert!(
            fixture_headers(&mut request)
                .unwrap()
                .starts_with(b"GET /second ")
        );
        assert!(fixture_headers(&mut std::io::repeat(b'a')).is_none());
    }
}
