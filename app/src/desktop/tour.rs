//! Development-only visual checks. No real thread, external input injection or network prompt.
use super::*;
use crate::model::Role;
use std::io::Write;
use std::{fs, time::Instant};

/// Opt-in positional samples on the scenario clock, with no screen or input data.
/// Only a synthetic tour can start this log.
pub(super) struct FrameLog {
    clock: Instant,
    out: std::io::BufWriter<fs::File>,
}
impl FrameLog {
    pub fn sample(&mut self, at: Instant, left: f32, right: f32, menu: f32, composer: f32) {
        let ms = at.saturating_duration_since(self.clock).as_secs_f64() * 1000.;
        let _ = writeln!(
            self.out,
            "{ms:.3},{left:.3},{right:.3},{menu:.4},{composer:.4}"
        );
    }
}
impl Desktop {
    pub(super) fn fixture_workers(&mut self) {
        use crate::model::agents::{Status, Worker};
        let items = &mut self.session.workers;
        items.loading = false;
        items.agents=[
            ("gestures","Gestures","Review keyboard focus when the right panel opens or closes.",Status::Working,""),
            ("integration","Integration","Run the integration tests in the temporary project.",Status::Waiting,""),
            ("layout","Layout","Review the chat split view at 125% display scaling.",Status::Done,"The chat header and the browser toolbar line up. The **composer** keeps its bottom margin when the pane is resized."),
            ("timing","Motion","Measure sidebar and composer transitions.",Status::Done,"The sidebar finishes in 300 ms. Reduced motion switches immediately.")
        ].into_iter().map(|(id,name,task,status,answer)|Worker{id:id.into(),name:name.into(),task:task.into(),status,answer:answer.into(),model:"gpt-5.4".into(),effort:"medium".into(),..Default::default()}).collect()
    }
    pub(super) fn start_tour(&mut self, w: &mut Win, cx: &mut Cx) {
        if std::env::args().any(|a| a == "--qa-check") {
            self.verify_runtime(w, cx);
            return;
        }
        if std::env::args().any(|a| a == "--qa-session-confirm")
            && let Some(k) = self.session.request_key()
        {
            self.show_session_scope(&k, true)
        }
        if std::env::args().any(|a| a == "--qa-temporary") {
            self.temporary_chat(w, cx)
        }
        if std::env::args().any(|a| a == "--qa-side" || a == "--qa-side-answer") {
            self.show_side_chat(false, w, cx);
            if std::env::args().any(|a| a == "--qa-side-answer")
                && let Some(c) = self
                    .session
                    .chats
                    .values_mut()
                    .find(|c| c.draft_id == self.side.slot)
            {
                c.push(Message::new(
                    "side-q",
                    Role::User,
                    "What draws the tabs and chat?",
                ));
                c.push(Message::new("side-a",Role::Agent,"The Rust app draws the tabs, sidebar, and conversation with **GPUI**.\n\nWebView2 renders the site inside a browser tab. You can close it and keep the conversation open."));
            }
        }
        if std::env::args().any(|a| a == "--qa-new") {
            self.new_chat(String::new(), w, cx)
        }
        if std::env::args().any(|a| a == "--qa-project") {
            self.new_chat(r"D:\CodexRust\app".to_string(), w, cx)
        }
        if std::env::args().any(|a| a == "--qa-mark") {
            self.home.hover(true, false);
            self.home.spin(false)
        }
        if std::env::args().any(|a| a == "--qa-long") {
            let text="When the editor contains a long draft, keep the send controls visible, even at the minimum window height.\n".repeat(12);
            self.session.chat_mut().draft.text = text;
            self.session.chat_mut().draft_version += 1;
            self.sync_editor(w, cx);
        }
        if std::env::args().any(|a| a == "--qa-voice") {
            self.dictation.recording = Some(crate::voice::Recording::fixture())
        }
        for (flag, page) in [
            ("--qa-skills", settings::Page::Skills),
            ("--qa-plugins", settings::Page::Plugins),
            ("--qa-mcp", settings::Page::Mcp),
        ] {
            if !std::env::args().any(|a| a == flag) {
                continue;
            }
            self.show_modal(Modal::Settings, w, cx);
            self.select_page(page, cx);
            self.session.example_inventory();
            if std::env::args().any(|a| a == "--qa-detail") {
                let pick = match page {
                    settings::Page::Mcp => {
                        integrations::Selection::Server("documentation".into(), String::new())
                    }
                    settings::Page::Plugins => {
                        integrations::Selection::Plugin("plugin://sample@local".into())
                    }
                    _ => integrations::Selection::Skill(
                        self.session
                            .extensions
                            .skills
                            .iter()
                            .find(|s| s.name == "layout-check")
                            .unwrap()
                            .path
                            .clone(),
                    ),
                };
                self.inspect(pick, w, cx)
            }
        }
        if std::env::args().any(|a| a == "--qa-notifications") {
            self.show_modal(Modal::Settings, w, cx);
            self.select_page(settings::Page::Notifications, cx)
        }
        if std::env::args().any(|a| a == "--qa-results" || a == "--qa-sources") {
            self.example_web();
            if std::env::args().any(|a| a == "--qa-sources") {
                self.show_modal(Modal::Sources, w, cx)
            }
        }
        if std::env::args().any(|a| a == "--qa-revise" || a == "--qa-fold") {
            self.example_revision(std::env::args().any(|a| a == "--qa-fold"), w, cx)
        }
        if std::env::args().any(|a| a == "--qa-async") {
            self.example_questions(w, cx)
        }
        if std::env::args().any(|a| a == "--qa-speed") {
            self.click_xy = (720., 675.);
            self.popup(Menu::Speed)
        }
        if std::env::args().any(|a| a == "--qa-history") {
            for (url, title) in [
                ("https://github.com/openai/codex", "OpenAI Codex"),
                ("https://docs.rs/gpui/latest/gpui/", "GPUI · Rust"),
                (
                    "https://doc.rust-lang.org/book/",
                    "The Rust Programming Language",
                ),
            ] {
                self.history.remember(url, title)
            }
            self.show_modal(Modal::History, w, cx)
        }
        if std::env::args().any(|a| a == "--qa-downloads") {
            use browser::downloads::{Event, State};
            self.browser.add();
            let tab = self.browser.current().unwrap().id;
            for (i, name) in ["reference.png", "design-notes.md", "workspace.zip"]
                .into_iter()
                .enumerate()
            {
                let token = 100 + i as u64;
                self.download_event(
                    Event::Offer {
                        tab,
                        token,
                        site: "example.org".into(),
                        name: name.into(),
                        total: Some(3840000),
                    },
                    w,
                    cx,
                );
                if i != 2 {
                    self.download_event(
                        Event::Status(
                            token,
                            if i == 0 {
                                State::Canceled
                            } else {
                                State::Running
                            },
                        ),
                        w,
                        cx,
                    );
                    self.download_event(Event::Progress(token, 1360000), w, cx);
                }
            }
            self.show_modal(Modal::Downloads, w, cx)
        }
        if std::env::args().any(|a| a == "--qa-gallery") {
            use base64::Engine;
            let data = std::fs::read(r"D:\CodexRust\work\compare20.png")
                .unwrap_or_else(|_| picture::tiny_png());
            let data = base64::engine::general_purpose::STANDARD.encode(data);
            if let Some(pic) = picture::Picture::inline(&data, true) {
                self.show_gallery(vec![pic.clone(), pic], 0, w, cx)
            }
        }
        if std::env::args().any(|a| a == "--qa-prediction") {
            self.session.prefs.predictions = true;
            let c = self.session.chat_mut();
            c.turn = None;
            c.started = None;
            c.suggestion.example()
        }
        if std::env::args().any(|a| a == "--qa-terminal-find") {
            self.demo_terminal(w, cx)
        }
        if std::env::args().any(|a| a == "--qa-fonts") {
            self.show_modal(Modal::Settings, w, cx);
            self.select_page(settings::Page::Appearance, cx);
            self.pick_font(fonts::Face::Code, w, cx);
        }
        if std::env::args().any(|a| a == "--qa-project-editor") {
            self.session.projects.available = true;
            self.create_project(w, cx);
            self.add_sources(
                vec![
                    PathBuf::from(r"D:\Projects\Desktop"),
                    PathBuf::from(r"D:\Projects\Documentation"),
                ],
                w,
                cx,
            )
        }
        if std::env::args().any(|a| a == "--qa-alert") {
            self.example_alert(w, cx)
        }
        if std::env::args().any(|a| a == "--qa-usage") {
            self.show_modal(Modal::Settings, w, cx);
            self.select_page(settings::Page::Usage, cx)
        }
        if std::env::args().any(|a| a == "--qa-activity") {
            self.session.threads[2].waiting = true;
            self.session.prefs.pinned = vec!["example-3".into(), "example-4".into()];
            self.session.event(serde_json::json!({"method":"thread/readState/changed","params":{"threadId":"example-5","readState":{"revision":"r1","firstUnread":{"turnId":"t1"}}}}));
            self.toggle_priority_view()
        }
        if std::env::args().any(|a| a == "--qa-meter") {
            self.click_xy = (360., 771.);
            self.popup(Menu::Limits)
        }
        if std::env::args().any(|a| a == "--qa-location") {
            self.new_chat(String::new(), w, cx);
            self.click_xy = (
                f32::from(w.viewport_size().width) * 0.77,
                f32::from(w.viewport_size().height) * 0.68,
            );
            self.popup(Menu::Location)
        }
        if std::env::args().any(|a| a == "--qa-outputs") {
            self.example_outputs();
        }
        if std::env::args().any(|a| a == "--qa-search") {
            self.show_modal(Modal::Search, w, cx)
        }
        if std::env::args().any(|a| a == "--qa-drafts") {
            self.new_chat(String::new(), w, cx);
            self.session.chat_mut().draft.text = "Verify the keyboard shortcuts on Windows.".into();
            self.new_chat(r"D:\CodexRust\app".to_owned(), w, cx);
            self.session.chat_mut().draft.text =
                "Check the Rust animation curves and summarize the results.".into();
            self.new_chat(String::new(), w, cx);
            self.show_modal(Modal::Drafts, w, cx)
        }
        if std::env::args().any(|a| a == "--qa-newtab") {
            for (name, url) in [
                ("Codex", "https://github.com/openai/codex"),
                ("Rust", "https://www.rust-lang.org"),
                ("Documentation", "https://developers.openai.com/codex/"),
            ] {
                let _ = self.saved.library.save(self.saved.library.entry(name, url));
            }
            self.add_tab(w, cx)
        }
        if std::env::args().any(|a| a == "--qa-bookmark") {
            self.edit_bookmark(
                self.saved
                    .library
                    .entry("Codex", "https://github.com/openai/codex"),
                w,
                cx,
            )
        }
        if std::env::args().any(|a| a == "--qa-actions") {
            self.open_search(palette::Scope::Actions, w, cx)
        }
        if std::env::args().any(|a| a == "--qa-about") {
            self.show_modal(Modal::About, w, cx);
        }
        if std::env::args().any(|a| a == "--qa-settings" || a == "--qa-appearance") {
            self.show_modal(Modal::Settings, w, cx);
            if std::env::args().any(|a| a == "--qa-appearance") {
                self.select_page(settings::Page::Appearance, cx)
            }
        }
        if std::env::args().any(|a| a == "--qa-full") {
            // Bounds are still zero before the first window paint.
            self.web_zoom = self.panel.is_some()
        }
        if std::env::args().any(|a| a == "--qa-shortcuts" || a == "--qa-remap") {
            self.open_keys(w, cx);
            if std::env::args().any(|a| a == "--qa-remap") {
                self.edit_key(0, w, cx);
                let down = KeyDownEvent {
                    keystroke: Keystroke::parse("ctrl-alt-k").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                };
                self.capture_binding(&down, w, cx);
            }
        }
        if std::env::args().any(|a| a == "--qa-drawer") {
            self.motion.drawer_open = true
        }
        if std::env::args().any(|a| a == "--qa-light") {
            self.session.prefs.light = true;
            Theme::change(ThemeMode::Light, Some(w), cx)
        }
        if std::env::args().any(|a| a == "--qa-slash") {
            self.editor.update(cx, |s, c| {
                s.set_value("/", w, c);
                s.set_selected_range(1..1, c)
            });
            self.session.chat_mut().draft.text = "/".into();
            self.update_completions(w, cx)
        }
        if std::env::args().any(|a| a == "--qa-markdown") {
            self.session.chat_mut().info.cwd = r"D:\CodexRust".to_owned();
            self.open_panel(Panel::Files, w, cx);
            self.web_zoom = true;
            if std::env::args().any(|a| a == "--qa-split") {
                self.session.prefs.markdown_view = workspace::preview::Mode::Split
            }
            self.open_files(Some(PathBuf::from(r"D:\CodexRust\README.md")), w, cx)
        }
        if std::env::args().any(|a| a == "--qa-code") {
            self.session.chat_mut().messages.push(Message::new("qa-agent",Role::Agent,"Here is a small example.\n\n```rust\nfn main() {\n    println!(\"Hello, desktop!\");\n}\n```\n\nYou can copy it with the button in the corner."));
            self.session.chat_mut().messages.push(Message::new(
                "qa-user",
                Role::User,
                "Choose [@Capture](plugin://capture@local) and show me the result.",
            ));
        }
        if std::env::args().any(|a| a == "--qa-goal") {
            let chat = self.session.chat_mut();
            chat.goal = Some(Goal {
                objective: "Review the workspace and summarize the changes.".into(),
                status: "paused".into(),
                tokens: 1240,
                seconds: 101,
                budget: None,
            });
            self.show_modal(Modal::Goal, w, cx);
            self.session.chat_mut().goal_pending = false
        }
        if std::env::args().any(|a| a == "--qa-branches" || a == "--qa-create-branch") {
            let tmp = PathBuf::from(r"D:\CodexRust\work").join(workspace::git::qa_name());
            std::fs::create_dir(&tmp).unwrap();
            workspace::git::qa_repository(&tmp, true).unwrap();
            self.new_chat(tmp.to_string_lossy().to_string(), w, cx);
            if std::env::args().any(|a| a == "--qa-branches") {
                self.branch_picker(w, cx)
            } else {
                self.branch_create(w, cx)
            }
        }
        if std::env::args().any(|a| a == "--qa-commit") {
            let tmp = PathBuf::from(r"D:\CodexRust\work").join(workspace::git::qa_name());
            std::fs::create_dir(&tmp).unwrap();
            workspace::git::qa_repository(&tmp, true).unwrap();
            self.session.chat_mut().info.cwd = tmp.to_string_lossy().to_string();
            self.open_panel(Panel::Review, w, cx);
            self.git_dialog(w, cx);
            self.git.message.update(cx, |s, c| {
                s.set_value("Update the sidebar transition timing", w, c)
            });
        }
        if std::env::args().any(|a| a == "--qa-agents") {
            self.open_panel(Panel::Agents, w, cx);
            self.fixture_workers();
            if std::env::args().any(|a| a == "--qa-detail") {
                self.session.workers.selected = "layout".to_string()
            }
        }
        if std::env::args().any(|a| a == "--qa-edits") {
            let chat = self.session.chat_mut();
            chat.turn = None;
            chat.started = None;
            chat.info.cwd = r"D:\CodexRust\app".to_owned();
            chat.messages.clear();
            chat.push(Message::new(
                "edits/q",
                Role::User,
                "Make the panel animation a little smoother and include a test.",
            ));
            chat.push(Message::new("edits/explain",Role::Agent,"I’ll tune the easing and check the resulting positions at the typical desktop refresh rates."));
            let item=Message::parse(&serde_json::json!({"type":"fileChange","status":"completed","id":"edits/item","changes":[
                {"path":"src/motion.rs","kind":{"type":"update"},"diff":"@@ -25,4 +25,5 @@\n fn position(t: f32) -> f32 {\n-    let p = t * t;\n+    let step = t.clamp(0., 1.);\n+    let p = snappy(step);\n     p\n }\n"},
                {"path":"tests/motion.rs","kind":{"type":"add"},"diff":"#[test]\nfn panel_reaches_target() {\n    assert_eq!(position(1.), 1.);\n}\n"},
                {"path":"src/legacy.rs","kind":{"type":"delete"},"diff":"fn position(t: f32) -> f32 {\n    t * t\n}\n"}
            ]})).unwrap();
            chat.push(item);
            chat.push(Message::new("edits/a",Role::Agent,"The panel now uses the same easing as the composer. I added a test that checks the final position."));
            self.session.prefs.compact_tools = false;
            if std::env::args().any(|a| a == "--qa-select-edit") {
                self.inspect_edit("edits/item", None, w, cx)
            }
        }
        if std::env::args().any(|a| a == "--qa-review") {
            self.tour_review(w, cx)
        }
        if std::env::args().any(|a| a == "--qa-comment") {
            let _ = self.review_view(790., cx);
            self.start_comment(0, 3, false, w, cx);
            self.queue_field.update(cx, |s, c| {
                s.set_value("Could we keep the easing consistent across panels?", w, c)
            })
        }
        if std::env::args().any(|a| a == "--qa-split") {
            self.session.prefs.diff_mode = workspace::diff_layout::Mode::Split;
            self.web_zoom = true;
        }
        if std::env::args().any(|a| a == "--qa-chat-find" || a == "--qa-diff-find") {
            let diff = std::env::args().any(|a| a == "--qa-diff-find");
            self.open_finder(diff, w, cx);
            let term = if diff { "eased" } else { "Rust" };
            self.finder.input.update(cx, |s, c| s.set_value(term, w, c));
            self.finder_changed(term.to_owned(), w, cx);
        }
        if std::env::args().any(|a| a == "--qa-proposal" || a == "--qa-implement") {
            let chat = self.session.chat_mut();
            chat.turn = None;
            chat.started = None;
            chat.access = Access::Workspace;
            chat.planning = Some(true);
            chat.messages.push(Message::new("q12/plan",Role::Plan,"### Match the desktop layout\n\n1. Measure the split view and sidebar.\n2. Check the native spring animation at each refresh rate.\n3. Verify keyboard navigation in a narrow window."));
            self.chat_scroll.scroll_to_bottom();
            if std::env::args().any(|a| a == "--qa-implement") {
                self.show_plan("q12/plan".to_string(), w, cx)
            }
        }
        if std::env::args().any(|a| a == "--qa-plan") {
            self.toggle_planning(w, cx)
        }
        if std::env::args().any(|a| a == "--qa-files" || a == "--qa-source") {
            self.session.chat_mut().info.cwd = r"D:\CodexRust\app".into();
            self.open_panel(Panel::Files, w, cx);
            if std::env::args().any(|a| a == "--qa-source") {
                self.open_files(
                    Some(PathBuf::from(r"D:\CodexRust\app\src\motion.rs")),
                    w,
                    cx,
                )
            }
        }
        if std::env::args().any(|a| a == "--qa-keys") {
            cx.spawn_in(w,async move|weak,ctx|{
                let path=format!(r"D:\CodexRust\work\qa-{}-keys.jsonl",std::process::id());
                let mut log=fs::File::create(path).unwrap();
                for key in ["/","p","l","a","n","enter","shift-tab","/","m","o","d","enter","down","enter","escape","ctrl-k","down","escape","ctrl-,","escape","ctrl-b","ctrl-b","ctrl-shift-b","ctrl-w","ctrl-i","x","ctrl-n","alt-left","finish"]{
                    ctx.background_executor().timer(Duration::from_millis(170)).await;
                    let _=weak.update_in(ctx,|this,w,cx|{
                        let _=writeln!(log,"{}",serde_json::json!({"before":key,"draft":this.chat().draft.text,
                            "cursor":this.editor.read(cx).cursor(),"chat":this.session.active,"menu":format!("{:?}",this.menu),"modal":format!("{:?}",this.modal),
                            "panel":format!("{:?}",this.panel),"plan":this.chat().planning,"sidebar_hidden":this.prefs().sidebar_hidden,"drawer":this.motion.drawer_open,"index":this.selected_index,
                            "editorFocused":this.editor.focus_handle(cx).is_focused(w),"busy":this.chat().busy()}));
                        if key!="finish"{w.defer(cx,move |w,cx|{
                            if let Ok(k)=Keystroke::parse(key){let _=w.dispatch_keystroke(k,cx);}
                        })}
                    });
                }
            }).detach()
        }
        if std::env::args().any(|a| a == "--qa-annotate") {
            if self.browser.current().is_none() {
                self.open_url(&runtime_checks::local_pages().unwrap(), w, cx)
            }
            cx.spawn_in(w, async move |weak, ctx| {
                for _ in 0..160 {
                    ctx.background_executor()
                        .timer(Duration::from_millis(100))
                        .await;
                    if weak
                        .update_in(ctx, |t, w, cx| {
                            if t.browser
                                .current()
                                .is_some_and(|v| v.visible && !v.loading && v.error.is_none())
                            {
                                t.toggle_annotation(w, cx);
                                true
                            } else {
                                false
                            }
                        })
                        .unwrap_or(true)
                    {
                        break;
                    }
                }
                for _ in 0..80 {
                    ctx.background_executor()
                        .timer(Duration::from_millis(100))
                        .await;
                    if weak
                        .update_in(ctx, |t, w, cx| {
                            if !t.current_annotation() {
                                return false;
                            }
                            let r = browser::markup::Region::between(
                                (0.14, 0.16),
                                (0.14, 0.16),
                                (640., 680.),
                            );
                            t.edit_comment(None, r, w, cx);
                            t.comment.update(cx, |s, c| {
                                s.set_value("Where does the desktop client connect?", w, c)
                            });
                            t.save_comment(w, cx);
                            if !std::env::args().any(|a| a == "--qa-one-comment") {
                                t.edit_comment(
                                    None,
                                    browser::markup::Region::between(
                                        (0.23, 0.32),
                                        (0.78, 0.424),
                                        (640., 680.),
                                    ),
                                    w,
                                    cx,
                                );
                                t.comment.update(cx, |s, c| {
                                    s.set_value("Find the corresponding Rust module.", w, c)
                                })
                            }
                            true
                        })
                        .unwrap_or(true)
                    {
                        break;
                    }
                }
            })
            .detach()
        }
        if std::env::args().any(|a| a == "--qa-web-menu" || a == "--qa-page-find") {
            cx.spawn_in(w, async move |weak, cx| {
                for _ in 0..100 {
                    cx.background_executor()
                        .timer(Duration::from_millis(225))
                        .await;
                    let finish = weak
                        .update_in(cx, |t, w, cx| {
                            if let Some(tab) = t.browser.current()
                                && tab.visible
                                && !tab.loading
                                && !tab.title.is_empty()
                            {
                                if std::env::args().any(|a| a == "--qa-page-find") {
                                    t.open_page_find(w, cx);
                                    t.find_page
                                        .input
                                        .update(cx, |s, c| s.set_value("Codex", w, c));
                                    t.run_find("Codex".to_owned(), w, cx);
                                    return true;
                                }
                                let link = t.saved.library.entry(&tab.title, &tab.url);
                                t.edit_bookmark(link, w, cx);
                                cx.notify();
                                return true;
                            }
                            false
                        })
                        .unwrap_or(true);
                    if finish {
                        break;
                    }
                }
            })
            .detach()
        }
        if !std::env::args().any(|a| a == "--qa-tour") {
            return;
        }
        if std::env::args().any(|a| a == "--qa-timing") && self.panel.is_none() {
            self.open_panel(Panel::Browser, w, cx);
        }
        self.play_tour(w, cx)
    }
    fn play_tour(&self, w: &mut Win, cx: &mut Cx) {
        cx.spawn_in(w, async move |weak, ctx| {
            let prefix = format!(r"D:\CodexRust\work\qa-{}", std::process::id());
            let Ok(mut journal) = fs::File::create(format!("{prefix}.jsonl")) else {
                return;
            };
            let autonomous = std::env::args().any(|a| a == "--qa-timing");
            let start_file = format!("{prefix}.go");
            // Ignore stale triggers left by prior runs with the same Windows PID.
            let _ = fs::write(format!("{prefix}.stage"), "ready");
            let waiting = Instant::now();
            while !autonomous
                && !fs::metadata(&start_file)
                    .and_then(|m| m.modified())
                    .is_ok_and(|at| at.elapsed().is_ok_and(|age| age.as_secs() < 30))
            {
                if waiting.elapsed().as_secs() > 600 {
                    return;
                }
                ctx.background_executor()
                    .timer(Duration::from_millis(55))
                    .await;
            }
            if autonomous {
                ctx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
            }
            let clock = Instant::now();
            if (autonomous || std::env::args().any(|a| a == "--qa-log-frames"))
                && let Ok(file) = fs::File::create(format!("{prefix}-frames.csv"))
            {
                let mut out = std::io::BufWriter::new(file);
                let _ = writeln!(
                    out,
                    "elapsed_ms,sidebar_width,panel_width,menu_opacity,composer_offset"
                );
                let _ = weak.update(ctx, |view, _| {
                    view.motion.frames = Some(FrameLog { clock, out });
                });
            }
            let scenes = [
                ("chat", 1950),
                ("close", 1050),
                ("collapse", 890),
                ("expand", 820),
                ("hide", 910),
                ("show", 960),
                ("search", 1780),
                ("back", 530),
                ("settings", 1700),
                ("usage", 2050),
                ("back", 520),
                ("models", 1510),
                ("back", 550),
                ("new", 870),
                ("spin", 1550),
                ("compose", 1350),
                ("submit", 1200),
                ("stream", 1510),
                ("return", 880),
                ("browser", 1350),
                ("new-tab", 1420),
                ("tab-back", 710),
                ("close", 780),
                ("review", 1240),
                ("full", 1860),
                ("files", 4100),
                ("close", 900),
                ("light", 1750),
                ("dark", 1350),
                ("browser", 1650),
            ];
            for (index, (stage, ms)) in scenes.iter().enumerate() {
                let Ok(bounds) = weak.update_in(ctx, |t, w, cx| {
                    t.advance_tour(stage, w, cx);
                    cx.notify();
                    t.last_bounds
                }) else {
                    return;
                };
                let entry = serde_json::json!({
                    "event":"fixture_state","stage":stage,"index":index,"logical_viewport":bounds,
                    "clock":"ms since fixture start","elapsed_ms":clock.elapsed().as_millis()
                });
                let _ = writeln!(journal, "{entry}");
                let _ = fs::write(format!("{prefix}.stage"), stage);
                if *stage == "stream" && !autonomous {
                    for piece in [
                        "the conversation, ",
                        "and the browser ",
                        "are all visible. ",
                        "The sidebar ",
                        "collapses ",
                        "so you can give ",
                        "the editor ",
                        "more room.",
                    ] {
                        ctx.background_executor()
                            .timer(Duration::from_millis(115))
                            .await;
                        let _ = weak.update(ctx, |t, cx| {
                            t.session.chat_mut().delta("response", Role::Agent, piece);
                            t.chat_scroll.scroll_to_bottom();
                            cx.notify()
                        });
                    }
                }
                // The automatic run shortens the pauses between gestures.
                // Every transition uses the same normal clock as an interactive window.
                let pause = if autonomous {
                    match *stage {
                        "browser" | "close" | "review" | "full" => 620,
                        "show" | "hide" | "submit" | "models" => 510,
                        "files" => 710,
                        _ => 290,
                    }
                } else {
                    *ms
                };
                ctx.background_executor()
                    .timer(Duration::from_millis(pause))
                    .await;
            }
            let _ = weak.update(ctx, |view, _| {
                if let Some(mut log) = view.motion.frames.take() {
                    let _ = log.out.flush();
                }
            });
            let _ = fs::write(format!("{prefix}.stage"), "done");
            if autonomous {
                let _ = weak.update_in(ctx, |view, window, _| {
                    view.force_close = true;
                    window.remove_window();
                });
            }
        })
        .detach();
    }
    fn advance_tour(&mut self, stage: &str, w: &mut Win, cx: &mut Cx) {
        match stage {
            "chat" => {
                self.session.chat_mut().started = Some(Instant::now());
                self.chat_scroll.scroll_to_bottom()
            }
            "hide" | "show" => self.toggle_sidebar(),
            "collapse" | "expand" => {
                let dir = String::from(r"D:\Projects\Desktop");
                self.motion
                    .disclosure(&dir, !self.prefs().collapsed.contains(&dir));
                if !self.session.prefs.collapsed.remove(&dir) {
                    self.session.prefs.collapsed.insert(dir);
                }
            }
            "search" => self.show_modal(Modal::Search, w, cx),
            "settings" => {
                self.show_modal(Modal::Settings, w, cx);
                self.select_page(settings::Page::Appearance, cx)
            }
            "usage" => self.select_page(settings::Page::Usage, cx),
            "models" => {
                self.click_xy = (self.last_bounds.0 * 0.68, self.last_bounds.1 - 35.);
                self.popup(Menu::Models)
            }
            "back" => self.dismiss(w, cx),
            "new" => self.new_chat(r"D:\CodexRust".into(), w, cx),
            "spin" => {
                self.home.hover(true, false);
                self.home.spin(false)
            }
            "compose" => self.editor.update(cx, |s, c| {
                s.set_value("Check the Rust client's window layout.", w, c)
            }),
            "submit" => {
                self.send(w, cx);
                let chat = self.session.chat_mut();
                if let Some(d) = chat.sending.take() {
                    chat.messages
                        .push(Message::new("demo-user", Role::User, d.text))
                }
                chat.turn = Some("demo".into());
            }
            "stream" => self
                .session
                .chat_mut()
                .delta("response", Role::Agent, "The sidebar, "),
            "return" => self.navigate(true, w, cx),
            "browser" => self.open_panel(Panel::Browser, w, cx),
            "new-tab" => self.add_tab(w, cx),
            "tab-back" => self.close_tab(self.browser.active, w, cx),
            "close" => self.close_panel(w, cx),
            "review" => self.tour_review(w, cx),
            "full" => {
                self.session.prefs.diff_mode = workspace::diff_layout::Mode::Split;
                self.full_view(w, cx)
            }
            "files" => {
                self.session.chat_mut().info.cwd = r"D:\CodexRust".to_string();
                self.session.prefs.markdown_view = workspace::preview::Mode::Split;
                self.open_panel(Panel::Files, w, cx);
                self.open_files(Some(PathBuf::from(r"D:\CodexRust\README.md")), w, cx)
            }
            "light" | "dark" => {
                self.session.prefs.light = stage == "light";
                self.session.prefs.system_theme = false;
                self.apply_theme(w, cx)
            }
            _ => {}
        }
    }
    fn tour_review(&mut self, w: &mut Win, cx: &mut Cx) {
        let chat = self.session.chat_mut();
        chat.turn = None;
        chat.started = None;
        chat.info.cwd = r"D:\CodexRust\app".to_owned();
        chat.diff="diff --git a/src/motion.rs b/src/motion.rs\n--- a/src/motion.rs\n+++ b/src/motion.rs\n@@ -53,7 +53,9 @@ pub fn sidebar(progress: f32) -> f32 {\n     let t = progress.clamp(0., 1.);\n-    t * t\n+    let eased = snappy(t);\n+    eased.clamp(0., 1.)\n }\n \n pub fn duration() -> Duration {\n-    Duration::from_millis(200)\n+    Duration::from_millis(300)\n }\ndiff --git a/src/desktop/chrome.rs b/src/desktop/chrome.rs\n--- a/src/desktop/chrome.rs\n+++ b/src/desktop/chrome.rs\n@@ -112,4 +112,6 @@ fn project_title() {\n     let icon = folder();\n+    let label = project.label();\n+    row.child(label);\n }\ndiff --git a/src/browser.rs b/src/browser.rs\n--- a/src/browser.rs\n+++ b/src/browser.rs\n@@ -203,3 +203,4 @@ fn update_tab() {\n     state.refresh();\n+    state.show_active();\n }".to_owned();
        self.open_panel(Panel::Review, w, cx)
    }
}
