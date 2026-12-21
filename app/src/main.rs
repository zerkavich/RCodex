#![windows_subsystem = "windows"]
mod assets;
mod browser;
mod desktop;
mod home_motion;
use codex_rust::hud;
mod i18n;
mod keymap;
mod model;
mod motion;
mod placement;
#[cfg(debug_assertions)]
mod qa;
mod recovery;
mod session;
mod startup;
#[cfg(test)]
mod tests;
mod transport;
mod voice;
mod workspace;

use gpui::{App, AppContext, Bounds, Styled, TaskExt, WindowBounds, WindowOptions, px, size};
use gpui_component::{Root, Theme, ThemeMode, TitleBar};
use std::{env, fs, time::Instant};
use transport::Profile;

fn app_identity(preview: bool) -> (&'static str, &'static str) {
    if cfg!(debug_assertions) && preview {
        ("CodexRust.Preview", "Codex Rust · QA")
    } else {
        ("CodexRust.Desktop", "Codex Rust")
    }
}

fn main() {
    let profile = match megabuild_profile(env::args().skip(1)) {
        Ok(profile) => profile,
        Err(err) => {
            startup_error(&err.to_string());
            return;
        }
    };
    if let Err(err) = transport::setup_dirs() {
        startup_error(&err.to_string());
        return;
    }
    // The executable may be double-clicked with a system temp directory on C.
    // SAFETY: this runs before creating any background threads or initializing GPUI.
    unsafe {
        for name in ["TMP", "TEMP", "TMPDIR"] {
            env::set_var(name, format!(r"{}\tmp", transport::DATA));
        }
    }
    std::panic::set_hook(Box::new(|p| {
        let msg = format!("{}\n{}", chrono::Local::now(), p);
        let _ = fs::write(format!(r"{}\last-error.txt", transport::DATA), &msg);
    }));
    if env::args().any(|a| a == "--diagnose") {
        std::process::exit(if diagnose(profile) { 0 } else { 1 });
    }
    gpui_platform::application()
        .with_assets(assets::Icons)
        .run(move |cx: &mut App| {
            let preview = cfg!(debug_assertions) && env::args().any(|v| v == "--qa");
            let (app_id, title) = app_identity(preview);
            cx.set_app_identity(app_id, title);
            gpui_component::init(cx);
            gpui_base::set_reduce_motion_preference(gpui_base::ReduceMotionPreference::Allow, cx);
            cx.set_text_rendering_mode(gpui::TextRenderingMode::Grayscale);
            gpui_base::LayoutDirection::Ltr.set_global(cx);
            let prefs = model::Settings::load();
            Theme::change(
                if prefs.light {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                },
                None,
                cx,
            );
            let mut width = 1424.;
            let mut height = 848.;
            if let Some(display) = cx.primary_display() {
                let usable = display.visible_bounds();
                width = f32::min(width, f32::from(usable.size.width) - 42.);
                height = f32::min(height, f32::from(usable.size.height) - 16.);
            }
            #[cfg(debug_assertions)]
            if env::args().any(|a| a == "--qa") {
                if let Some(n) = env::args()
                    .skip_while(|a| a != "--width")
                    .nth(1)
                    .and_then(|x| x.parse::<f32>().ok())
                {
                    width = n.clamp(520., width.max(520.))
                }
                if let Some(n) = env::args()
                    .skip_while(|a| a != "--height")
                    .nth(1)
                    .and_then(|x| x.parse::<f32>().ok())
                {
                    height = n.clamp(420., height.max(420.))
                }
            }
            let bounds =
                Bounds::centered(None, size(px(width.max(520.)), px(height.max(420.))), cx);
            #[cfg(debug_assertions)]
            let bounds = if preview && env::args().any(|a| a == "--qa-match") {
                let mut matched =
                    Bounds::centered_at(bounds.center(), size(bounds.size.width, px(833.6)));
                if let Some(display) = cx.primary_display() {
                    matched.origin.y = matched.origin.y.max(display.visible_bounds().origin.y);
                }
                matched
            } else {
                bounds
            };
            let restored = prefs
                .placement
                .as_ref()
                .filter(|_| {
                    !preview
                        && prefs.remember_window
                        && !env::args().any(|a| a == "--center-window")
                })
                .and_then(|v| v.restore(cx));
            let default_bounds = if preview {
                WindowBounds::Windowed(bounds)
            } else {
                WindowBounds::Maximized(bounds)
            };
            let (initial, display_id) = restored.unwrap_or((default_bounds, None));
            let start_maximized = !preview && matches!(initial, WindowBounds::Maximized(_));
            let open_bounds = if start_maximized {
                WindowBounds::Windowed(initial.get_bounds())
            } else {
                initial
            };
            let options = WindowOptions {
                focus: !preview,
                #[cfg(debug_assertions)]
                inactive_frame_interval: if preview
                    && env::args().any(|a| a == "--qa-tour")
                    && !env::args().any(|a| a == "--qa-throttle")
                {
                    // Measure the foreground animation without stealing keyboard focus.
                    None
                } else {
                    WindowOptions::default().inactive_frame_interval
                },
                window_bounds: Some(open_bounds),
                display_id,
                window_min_size: Some(size(px(520.), px(420.))),
                window_background: if desktop::mica_supported() {
                    gpui::WindowBackgroundAppearance::MicaBackdrop
                } else {
                    gpui::WindowBackgroundAppearance::Opaque
                },
                app_id: Some(app_id.to_owned()),
                ..TitleBar::window_options()
            };
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit()
                }
            })
            .detach();
            cx.open_window(options, move |window, cx| {
                #[cfg(debug_assertions)]
                if preview && env::args().any(|a| a == "--qa-background") {
                    qa::place_behind(window);
                }
                window.set_window_title(title);
                let view = cx.new(|cx| desktop::Desktop::new(window, cx, profile.clone()));
                if start_maximized {
                    desktop::maximize_window(window);
                }
                cx.new(|cx| {
                    let mut root = Root::new(view, window, cx);
                    if desktop::mica_supported() {
                        root = root.bg(gpui::transparent_black());
                    }
                    root
                })
            })
            .detach_and_log_err(cx);
            if !preview {
                cx.activate(true);
            }
        });
}
fn megabuild_profile(args: impl IntoIterator<Item = String>) -> anyhow::Result<Profile> {
    let mut args = args.into_iter();
    let mut selected = None;
    while let Some(arg) = args.next() {
        let value = if arg == "--megabuild-profile" {
            args.next()
                .ok_or_else(|| anyhow::anyhow!("Missing connection profile name."))?
        } else if let Some(value) = arg.strip_prefix("--megabuild-profile=") {
            value.into()
        } else {
            continue;
        };
        if selected.replace(Profile::parse(&value)?).is_some() {
            anyhow::bail!("Specify only one connection profile.");
        }
    }
    Ok(selected.unwrap_or_default())
}
fn startup_error(err: &str) {
    use windows::{
        Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
        core::{HSTRING, w},
    };
    unsafe {
        let _ = MessageBoxW(
            None,
            &HSTRING::from(err),
            w!("Codex Rust"),
            MB_OK | MB_ICONERROR,
        );
    }
}
// Exercise the same client as the GUI without sending a prompt or modifying any thread.
fn diagnose(profile: Profile) -> bool {
    let (mut session, rx) = session::Session::new(profile);
    let start = Instant::now();
    let mut requested = false;
    loop {
        while let Ok(event) = rx.try_recv() {
            session.event(event)
        }
        if session.first_page && !session.threads.is_empty() && !requested {
            session.switch(session.threads[0].id.clone(), true);
            requested = true;
        }
        if session.offline
            || start.elapsed().as_secs() >= 40
            || (session.ready
                && session.account_loaded
                && session.first_page
                && !session.models.is_empty()
                && session.chat().loaded)
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    let pass = session.ready
        && session.account_loaded
        && session.first_page
        && !session.models.is_empty()
        && session.chat().loaded;
    let diag = serde_json::json!({"ok":pass,"appServer":session.ready,"signedIn":session.signed_in,
        "accountChecked":session.account_loaded,"projects":session.projects.items.len(),"readStates":session.projects.receipts.len(),"sections":session.catalog.sections.len(),"models":session.models.len(),"recentThreads":session.threads.len(),"historyLoaded":requested&&session.chat().loaded,
        "elapsedMs":start.elapsed().as_millis()});
    let _ = fs::write(
        format!(r"{}\diagnostics.json", transport::DATA),
        serde_json::to_string_pretty(&diag).unwrap(),
    );
    pass
}

#[cfg(test)]
#[test]
fn parses_megabuild_profile() {
    let parse = |args: &[&str]| megabuild_profile(args.iter().map(|s| s.to_string()));
    assert_eq!(parse(&["--diagnose"]).unwrap(), Profile::Daily);
    assert_eq!(
        parse(&["--megabuild-profile", "broke"]).unwrap(),
        Profile::Broke
    );
    assert_eq!(parse(&["--megabuild-profile=work"]).unwrap(), Profile::Work);
    assert!(parse(&["--megabuild-profile"]).is_err());
    assert!(parse(&["--megabuild-profile", "other"]).is_err());
    assert!(parse(&["--megabuild-profile=daily", "--megabuild-profile=work"]).is_err());
}
