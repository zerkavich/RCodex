use crate::{
    browser::{self, Browser, WebEvent},
    i18n::{UiLanguage, tr},
    model::*,
    session::Session,
    transport::{DATA, DEFAULT_PROJECT},
    workspace::{self, Entry, Review, Terminal},
};
use async_channel::Receiver;
use gpui::{prelude::*, *};
use gpui_component::{
    Theme, ThemeMode,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    text::TextView,
    tooltip::Tooltip,
};
use serde_json::Value;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::Duration,
};

mod activity;
mod avatar;
mod agents;
mod animation;
mod annotations;
mod approvals;
mod appshot;
mod async_questions;
mod attention;
mod bookmarks;
mod branch_ui;
mod changes;
mod chrome;
mod completions;
mod conversation;
mod dialogs;
mod dictation;
mod downloads;
mod drafts;
mod export;
mod files;
mod find_chat;
mod find_page;
mod global_search;
mod fonts;
mod forms;
mod gallery;
mod git_ui;
mod goals;
mod integrations;
mod layout_controls;
mod media;
mod megabuild;
mod profile_picker;
mod menus;
mod multi_window;
mod new_tab;
mod notifications;
mod ordering;
mod palette;
mod panels;
mod parity_ui;
mod plan;
mod prediction;
mod project_editor;
mod prompts;
mod reasoning_picker;
mod queue;
mod resources;
mod review;
mod sketch;
mod revise;
#[cfg(debug_assertions)]
mod runtime_checks;
mod scroll;
mod settings;
mod shortcuts;
mod side_chat;
mod sources;
mod worktree_ui;
mod startup;
mod style;
pub(crate) mod taskbar;
mod terminal_tools;
mod terminals;
#[cfg(debug_assertions)]
mod tour;
mod typography;
mod usage;
mod web_tools;
mod welcome;
mod working;
use style::*;

#[derive(PartialEq, Eq, Copy, Clone, Debug)]
enum Panel {
    Summary,
    Sources,
    Browser,
    Files,
    Review,
    Terminal,
    Side,
    Agents,
}
#[derive(PartialEq, Eq, Copy, Clone, Debug)]
enum Menu {
    Message,
    Location,
    Output,
    Attachment,
    Terminal,
    FileMode,
    DiffDisplay,
    FileTools,
    FileEntry,
    File,
    Edit,
    View,
    Help,
    Product,
    Sort,
    Activity,
    MarkRead,
    Account,
    Project,
    Thread,
    Title,
    HeaderActions,
    Add,
    Access,
    ComposerAccess,
    ConfirmFull,
    Models,
    Reasoning,
    ReasoningModels,
    Speed,
    Effort,
    Panels,
    Web,
    Usage,
    Limits,
    Share,
    Working,
    MoveToSection,
    MoveToProject,
    Queued,
    Tab,
    ReviewTarget,
}
#[derive(PartialEq, Eq, Copy, Clone, Debug)]
enum Modal {
    LocalBranches,
    CreateBranch,
    SwitchBranch,
    Sources,
    History,
    ClearHistory,
    Downloads,
    Patch,
    DiffComment,
    ChangedFiles,
    BaseBranch,
    NewFile,
    NewFolder,
    CopyFile,
    RenameTab,
    Commit,
    Bookmarks,
    EditBookmark,
    Drafts,
    DeleteDraft,
    GoLine,
    Implement,
    Search,
    GlobalSearch,
    Archived,
    Settings,
    Skills,
    Plugins,
    Rename,
    Profile,
    About,
    Project,
    Close,
    CloseTemporary,
    Image,
    SectionNew,
    SectionRename,
    SectionDelete,
    ProjectEditor,
    Goal,
    EditGoal,
    ClearGoal,
    EditQueued,
    BrowserExcerpt,
    StartReview,
    DiscardFile,
    RevertFile,
    WorktreeMerge,
    WorktreeRemove,
    MessageDetails,
    Sketch,
}
#[derive(PartialEq, Eq, Copy, Clone, Debug)]
enum WorkspaceTab {
    Browser(u64),
    Panel(Panel),
}
#[derive(PartialEq, Eq, Copy, Clone, Debug)]
enum Drag {
    Sidebar,
    Right,
}
type Cx<'a> = Context<'a, Desktop>;
type Win = Window;
type Tile = Stateful<Div>;

/// True on Windows 11 22H2+ (build 22621+), where `DWMWA_SYSTEMBACKDROP_TYPE`
/// supports the `Mica` backdrop used by official Codex Desktop.
pub fn mica_supported() -> bool {
    #[cfg(windows)]
    {
        static SUPPORTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *SUPPORTED.get_or_init(|| {
            #[repr(C)]
            struct OsVersionInfoW {
                size: u32,
                major: u32,
                minor: u32,
                build: u32,
                platform_id: u32,
                csd_version: [u16; 128],
            }
            #[link(name = "ntdll")]
            unsafe extern "system" {
                fn RtlGetVersion(info: *mut OsVersionInfoW) -> i32;
            }
            let mut info = OsVersionInfoW {
                size: std::mem::size_of::<OsVersionInfoW>() as u32,
                major: 0,
                minor: 0,
                build: 0,
                platform_id: 0,
                csd_version: [0; 128],
            };
            // SAFETY: `info.size` is set to the struct byte size as required by RtlGetVersion.
            let status = unsafe { RtlGetVersion(&mut info) };
            status == 0 && info.major >= 10 && info.build >= 22621
        })
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[derive(Clone, Copy, Debug)]
struct EarlierAnchor {
    prev_max: Pixels,
    settle_frames: u8,
    scheduled: bool,
}

/// Maximize `window` synchronously onto the monitor work area (`rcWork`), after
/// `sync_dwm_window` has already installed `mica_frame_subclass` so `WM_GETMINMAXINFO`
/// constrains the maximized frame strictly above the Windows taskbar.
pub fn maximize_window(window: &Win) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindow(hwnd: isize, cmd_show: i32) -> i32;
        }
        const SW_MAXIMIZE: i32 = 3;
        if let Ok(handle) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::Win32(win32) = handle.as_raw()
        {
            // SAFETY: `hwnd` is a valid top-level HWND owned by `window`.
            unsafe {
                let _ = ShowWindow(win32.hwnd.get(), SW_MAXIMIZE);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
}

/// Clamp maximized bounds to the monitor work area (`rcWork` + invisible resize
/// frame) so stripping `WS_SYSMENU` never allows a maximized window to extend
/// underneath the Windows taskbar.
#[cfg(windows)]
unsafe extern "system" fn mica_frame_subclass(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
    id: usize,
    _ref_data: usize,
) -> isize {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[repr(C)]
    struct MinMaxInfo {
        pt_reserved: Point,
        pt_max_size: Point,
        pt_max_position: Point,
        pt_min_track_size: Point,
        pt_max_track_size: Point,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        fn MonitorFromWindow(hwnd: isize, flags: u32) -> isize;
        fn GetMonitorInfoW(hmonitor: isize, info: *mut MonitorInfo) -> i32;
        fn GetDpiForWindow(hwnd: isize) -> u32;
        fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
    }
    #[link(name = "comctl32")]
    unsafe extern "system" {
        fn DefSubclassProc(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn RemoveWindowSubclass(
            hwnd: isize,
            pfn_subclass: unsafe extern "system" fn(
                isize,
                u32,
                usize,
                isize,
                usize,
                usize,
            ) -> isize,
            id_subclass: usize,
        ) -> i32;
    }
    const WM_GETMINMAXINFO: u32 = 0x0024;
    const WM_NCDESTROY: u32 = 0x0082;
    const GWL_STYLE: i32 = -16;
    const WS_THICKFRAME: isize = 0x0004_0000;
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const SM_CXSIZEFRAME: i32 = 32;
    const SM_CYSIZEFRAME: i32 = 33;
    const SM_CXPADDEDBORDER: i32 = 92;

    if msg == WM_NCDESTROY {
        // SAFETY: Unregistering our own subclass proc during HWND teardown.
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, mica_frame_subclass, id);
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }
    }
    // SAFETY: Forwarding to the underlying GPUI window proc first preserves ptMinTrackSize.
    let res = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    if msg == WM_GETMINMAXINFO && lparam != 0 {
        // SAFETY: `lparam` points to a valid `MINMAXINFO` for `WM_GETMINMAXINFO`.
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            if (style & WS_THICKFRAME) != 0 {
                let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                if monitor != 0 {
                    let mut mi = MonitorInfo {
                        cb_size: std::mem::size_of::<MonitorInfo>() as u32,
                        rc_monitor: Rect {
                            left: 0,
                            top: 0,
                            right: 0,
                            bottom: 0,
                        },
                        rc_work: Rect {
                            left: 0,
                            top: 0,
                            right: 0,
                            bottom: 0,
                        },
                        dw_flags: 0,
                    };
                    if GetMonitorInfoW(monitor, &raw mut mi) != 0 {
                        let dpi = GetDpiForWindow(hwnd);
                        let pad = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                        let bx = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + pad;
                        let by = GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + pad;
                        let mmi = &mut *(lparam as *mut MinMaxInfo);
                        mmi.pt_max_position.x = (mi.rc_work.left - mi.rc_monitor.left) - bx;
                        mmi.pt_max_position.y = (mi.rc_work.top - mi.rc_monitor.top) - by;
                        mmi.pt_max_size.x = (mi.rc_work.right - mi.rc_work.left) + bx * 2;
                        mmi.pt_max_size.y = (mi.rc_work.bottom - mi.rc_work.top) + by * 2;
                    }
                }
            }
        }
    }
    res
}

/// Sync Windows DWM immersive dark mode, frameless caption suppression, and
/// full-client Mica frame extension so Windows 11 DWM Mica paints seamlessly
/// from `y = 0` behind the entire DirectComposition surface without the native
/// accent-colored caption bar or duplicate native min/max/close glyphs.
#[cfg(windows)]
pub(super) fn sync_dwm_window(window: &Win, dark: bool, mica: bool) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    #[repr(C)]
    struct Margins {
        left: i32,
        right: i32,
        top: i32,
        bottom: i32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, index: i32, new_long: isize) -> isize;
        fn IsZoomed(hwnd: isize) -> i32;
        fn MonitorFromWindow(hwnd: isize, flags: u32) -> isize;
        fn GetMonitorInfoW(hmonitor: isize, info: *mut MonitorInfo) -> i32;
        fn GetDpiForWindow(hwnd: isize) -> u32;
        fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
        fn SetWindowPos(
            hwnd: isize,
            insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
    }
    #[link(name = "comctl32")]
    unsafe extern "system" {
        fn SetWindowSubclass(
            hwnd: isize,
            pfn_subclass: unsafe extern "system" fn(
                isize,
                u32,
                usize,
                isize,
                usize,
                usize,
            ) -> isize,
            id_subclass: usize,
            dw_ref_data: usize,
        ) -> i32;
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            attribute: u32,
            value: *const std::ffi::c_void,
            value_size: u32,
        ) -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const Margins) -> i32;
    }
    const MICA_SUBCLASS_ID: usize = 0xC0DE_5123;
    const GWL_STYLE: i32 = -16;
    const WS_SYSMENU: isize = 0x0008_0000;
    const WS_CAPTION: isize = 0x00C0_0000;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_CAPTION_COLOR: u32 = 35;
    const DWMWCP_ROUND: u32 = 2;
    const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
    const DWMWA_COLOR_DEFAULT: u32 = 0xFFFF_FFFF;
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::Win32(win32) = handle.as_raw()
    {
        let hwnd = win32.hwnd.get();
        let enabled: i32 = i32::from(dark);
        let corner: u32 = DWMWCP_ROUND;
        let caption_color: u32 = if mica {
            DWMWA_COLOR_NONE
        } else {
            DWMWA_COLOR_DEFAULT
        };
        let margins = if mica {
            Margins {
                left: -1,
                right: -1,
                top: -1,
                bottom: -1,
            }
        } else {
            Margins {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
            }
        };
        // SAFETY: `hwnd` is a valid HWND owned by `window`, and all ABI types match Win32.
        unsafe {
            // Strip WS_SYSMENU / WS_CAPTION while keeping WS_THICKFRAME | WS_MINIMIZEBOX |
            // WS_MAXIMIZEBOX so DWM never paints native caption buttons behind our custom
            // translucent titlebar, and clamp maximized WM_GETMINMAXINFO to `rcWork` so the
            // maximized window never slides underneath the Windows taskbar.
            if mica {
                let _ = SetWindowSubclass(hwnd, mica_frame_subclass, MICA_SUBCLASS_ID, 0);
                let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                let stripped = style & !(WS_SYSMENU | WS_CAPTION);
                if stripped != style {
                    let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, stripped);
                    let _ = SetWindowPos(
                        hwnd,
                        0,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                    );
                }
                if IsZoomed(hwnd) != 0 {
                    let monitor = MonitorFromWindow(hwnd, 2);
                    if monitor != 0 {
                        let mut mi = MonitorInfo {
                            cb_size: std::mem::size_of::<MonitorInfo>() as u32,
                            rc_monitor: Rect {
                                left: 0,
                                top: 0,
                                right: 0,
                                bottom: 0,
                            },
                            rc_work: Rect {
                                left: 0,
                                top: 0,
                                right: 0,
                                bottom: 0,
                            },
                            dw_flags: 0,
                        };
                        if GetMonitorInfoW(monitor, &raw mut mi) != 0 {
                            let dpi = GetDpiForWindow(hwnd);
                            let pad = GetSystemMetricsForDpi(92, dpi);
                            let bx = GetSystemMetricsForDpi(32, dpi) + pad;
                            let by = GetSystemMetricsForDpi(33, dpi) + pad;
                            let _ = SetWindowPos(
                                hwnd,
                                0,
                                mi.rc_work.left - bx,
                                mi.rc_work.top - by,
                                (mi.rc_work.right - mi.rc_work.left) + bx * 2,
                                (mi.rc_work.bottom - mi.rc_work.top) + by * 2,
                                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                            );
                        }
                    }
                }
            }
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const enabled).cast(),
                std::mem::size_of::<i32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corner).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR,
                (&raw const caption_color).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmExtendFrameIntoClientArea(hwnd, &raw const margins);
        }
    }
}

pub struct Desktop {
    #[cfg(debug_assertions)]
    test_child: Option<(AnyWindowHandle, WeakEntity<Self>)>,
    session: Session,
    start: startup::Start,
    alerts: notifications::Inbox,
    toast: Option<export::Toast>,
    toast_motion: animation::ToastMotion,
    meter: usage::Meter,
    hud: megabuild::Hud,
    profile_picker: profile_picker::Picker,
    reasoning_picker: reasoning_picker::Picker,
    share_menu_anchor: Option<menus::ShareAnchor>,
    composer_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    composer_footer_height: std::rc::Rc<std::cell::Cell<f32>>,
    composer_add_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    composer_access_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    composer_goal_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    composer_plan_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    file_drag_at: Option<std::time::Instant>,
    editor_placeholder: &'static str,
    motion: animation::Motion,
    home: welcome::Mark,
    scope: palette::Scope,
    proposal: plan::Proposal,
    shelf: crate::recovery::Shelf,
    complete: completions::Completions,
    response: async_questions::Field,
    revision: revise::Revision,
    editor: Entity<TextareaState>,
    queue_field: Entity<TextareaState>,
    query: Entity<InputState>,
    file_filter: Entity<InputState>,
    address: Entity<InputState>,
    answer: Entity<InputState>,
    focus: FocusHandle,
    term_focus: FocusHandle,
    session_generation: u64,
    search_generation: u64,
    pending_editor: (String, u64),
    last_q: Option<RequestKey>,
    focused_request: Option<RequestKey>,
    changes: changes::Actions,
    inspector: integrations::Inspector,
    key_editor: shortcuts::Editor,
    settings_page: settings::Page,
    avatar_loading: bool,
    avatar_error: Option<&'static str>,
    settings_scroll: ScrollHandle,
    draft_files_scroll: ScrollHandle,
    menu_keys: menus::MenuKeys,
    menu: Option<Menu>,
    menu_xy: (f32, f32),
    target: String,
    details_source: conversation::ChatSource,
    modal: Option<Modal>,
    panel: Option<Panel>,
    hidden_panel: Option<Panel>,
    workspace_tabs: Vec<WorkspaceTab>,
    active_workspace_tab: usize,
    drag: Option<Drag>,
    right_drag: Option<animation::RightDrag>,
    saved: bookmarks::SavedPages,
    launcher: new_tab::Launcher,
    launch_scroll: ScrollHandle,
    annotation: Option<annotations::Overlay>,
    comment: Entity<TextareaState>,
    prompt: approvals::Prompt,
    side: side_chat::SidePane,
    shell_scroll: activity::ShellScroll,
    diff_scroll: changes::DiffScroll,
    tabs_error: Option<String>,
    finder: find_chat::Finder,
    find_page: find_page::FindPage,
    global_search: global_search::State,
    git: git_ui::GitState,
    worktree: worktree_ui::WorktreeState,
    branches: branch_ui::Picker,
    browser: Browser,
    web_tabs: ScrollHandle,
    excerpt: String,
    terminal: terminals::Terminals,
    review: review::ReviewPane,
    review_kind: ReviewKind,
    history: browser::history::History,
    downloads: downloads::Downloads,
    gallery: gallery::Gallery,
    term_tools: terminal_tools::Tools,
    fonts: fonts::Picker,
    files: files::FilePane,
    project_editor: project_editor::Editor,
    reveal: ordering::Reveal,
    attention: attention::Attention,
    chat_scroll: ScrollHandle,
    side_scroll: ScrollHandle,
    agent_scroll: ScrollHandle,
    results_scroll: ScrollHandle,
    prev_view: (f32, f32),
    width_anchor: Option<(usize, Pixels)>,
    earlier_anchor: Option<EarlierAnchor>,
    earlier_debounce: Option<Task<()>>,
    web_zoom: bool,
    wide_projects: bool,
    world_names: chrome::WorldNames,
    repeated_titles: HashSet<String>,
    expanded: HashSet<String>,
    timestamp: u64,
    click_xy: (f32, f32),
    last_bounds: (f32, f32),
    last_scale: f32,
    visible_messages: usize,
    selected_index: usize,
    login_waiting: bool,
    force_close: bool,
    dictation: dictation::Dictation,
    appshot: Option<appshot::AppshotTarget>,
    attached_appshots: std::collections::HashMap<String, (String, Option<std::sync::Arc<RenderImage>>)>,
    sketch: sketch::SketchPad,
    parity_ui: parity_ui::ParityUi,
}
impl Desktop {
    pub fn new(window: &mut Win, cx: &mut Cx, profile: crate::transport::Profile) -> Self {
        #[cfg(debug_assertions)]
        let (session, rx) = if std::env::args().any(|a| a == "--qa") {
            crate::qa::fixture()
        } else {
            Session::new(profile)
        };
        #[cfg(not(debug_assertions))]
        let (session, rx) = Session::new(profile);
        Self::from_session(window, cx, (session, rx), None)
    }
    fn from_session(
        window: &mut Win,
        cx: &mut Cx,
        (session, rx): (Session, Receiver<Value>),
        opening: Option<Option<String>>,
    ) -> Self {
        let secondary = opening.is_some();
        crate::i18n::set(session.prefs.ui_language);
        let send_enter = session.prefs.send_enter;
        let editor = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(tr("Поручите что угодно"))
                .auto_grow(1, 9)
                .submit_on_enter(send_enter)
        });
        let response = async_questions::Field::new(window, cx);
        let queue_field = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 9)
                .submit_on_enter(false)
        });
        let address = cx.new(|cx| {
            let mut input = InputState::new(window, cx).placeholder(tr("Search or enter URL"));
            input.set_text_align(TextAlign::Center, cx);
            input
        });
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Поиск по чатам")));
        let answer = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Введите ответ")));
        let (tx, web_rx) = async_channel::unbounded();
        let hud_pricing = session.prefs.hud_pricing.clone();
        let hud_model = session.prefs.model.clone();
        let hud_pinned = session.prefs.hud_pinned;
        let hud_pos = session.prefs.hud_pos;
        let mut this = Self {
            #[cfg(debug_assertions)]
            test_child: None,
            start: startup::Start::new(&session, opening),
            prompt: Default::default(),
            side: side_chat::SidePane::new(window, cx, send_enter),
            shell_scroll: Default::default(),
            diff_scroll: Default::default(),
            tabs_error: None,
            finder: find_chat::Finder::new(window, cx),
            find_page: find_page::FindPage::new(window, cx),
            global_search: Default::default(),
            git: git_ui::GitState::new(window, cx),
            branches: Default::default(),
            session,
            alerts: Default::default(),
            toast: None,
            toast_motion: Default::default(),
            meter: Default::default(),
            hud: megabuild::Hud::new(
                window,
                cx,
                &hud_pricing,
                &hud_model,
                hud_pinned,
                hud_pos,
            ),
            profile_picker: profile_picker::Picker::new(window, cx),
            reasoning_picker: Default::default(),
            share_menu_anchor: None,
            composer_bounds: Default::default(),
            composer_footer_height: std::rc::Rc::new(std::cell::Cell::new(118.)),
            composer_add_bounds: Default::default(),
            composer_access_bounds: Default::default(),
            composer_goal_bounds: Default::default(),
            composer_plan_bounds: Default::default(),
            file_drag_at: None,
            editor_placeholder: tr("Поручите что угодно"),
            motion: Default::default(),
            home: Default::default(),
            scope: Default::default(),
            proposal: Default::default(),
            shelf: Default::default(),
            complete: Default::default(),
            response,
            revision: revise::Revision::new(window, cx),
            editor,
            queue_field,
            query,
            address,
            answer,
            file_filter: cx.new(|c| InputState::new(window, c).placeholder(tr("Filter files…"))),
            focus: cx.focus_handle(),
            term_focus: cx.focus_handle(),
            session_generation: 0,
            search_generation: 0,
            pending_editor: Default::default(),
            last_q: None,
            focused_request: None,
            changes: Default::default(),
            inspector: integrations::Inspector::new(window, cx),
            key_editor: shortcuts::Editor::new(window, cx),
            settings_page: Default::default(),
            avatar_loading: false,
            avatar_error: None,
            settings_scroll: ScrollHandle::new(),
            draft_files_scroll: ScrollHandle::new(),
            menu_keys: Default::default(),
            menu: None,
            menu_xy: (0., 0.),
            target: String::new(),
            details_source: conversation::ChatSource::Main,
            modal: None,
            panel: None,
            hidden_panel: None,
            workspace_tabs: Vec::new(),
            active_workspace_tab: 0,
            drag: None,
            right_drag: None,
            saved: bookmarks::SavedPages::new(window, cx),
            launcher: Default::default(),
            launch_scroll: ScrollHandle::new(),
            annotation: None,
            comment: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .placeholder("Add a comment…")
                    .auto_grow(1, 5)
                    .submit_on_enter(true)
            }),
            browser: Browser::new(tx),
            web_tabs: ScrollHandle::new(),
            excerpt: String::new(),
            terminal: Default::default(),
            review: Default::default(),
            worktree: Default::default(),
            review_kind: Default::default(),
            history: Default::default(),
            downloads: Default::default(),
            gallery: Default::default(),
            term_tools: terminal_tools::Tools::new(window, cx),
            fonts: fonts::Picker::new(window, cx),
            appshot: None,
            attached_appshots: Default::default(),
            sketch: Default::default(),
            parity_ui: parity_ui::ParityUi::new(window, cx),
            files: Default::default(),
            project_editor: Default::default(),
            reveal: Default::default(),
            attention: Default::default(),
            chat_scroll: ScrollHandle::new(),
            side_scroll: ScrollHandle::new(),
            agent_scroll: ScrollHandle::new(),
            results_scroll: ScrollHandle::new(),
            prev_view: (0., 0.),
            width_anchor: None,
            earlier_anchor: None,
            earlier_debounce: None,
            web_zoom: false,
            wide_projects: false,
            world_names: Default::default(),
            repeated_titles: Default::default(),
            expanded: HashSet::new(),
            timestamp: 0,
            click_xy: (0., 0.),
            last_bounds: (0., 0.),
            last_scale: 1.,
            visible_messages: 80,
            selected_index: 0,
            login_waiting: false,
            force_close: false,
            dictation: Default::default(),
        };
        this.browser.identify(&this.session.chat().draft_id);
        this.apply_theme(window, cx);
        cx.observe_window_appearance(window, |t, w, cx| {
            if t.prefs().system_theme {
                t.apply_theme(w, cx)
            }
        })
        .detach();
        let mut last_sync = std::time::Instant::now();
        cx.observe_window_activation(window, move |t, w, cx| {
            t.arm_notifications(w, cx);
            t.peer_focus(w, cx);
            if w.is_window_active()
                && t.session.ready
                && t.prefs().focus_refresh
                && last_sync.elapsed() > Duration::from_secs(15)
            {
                #[cfg(debug_assertions)]
                if std::env::args().any(|v| v == "--qa") {
                    return;
                }
                last_sync = std::time::Instant::now();
                t.session.refresh(false);
                cx.notify()
            }
        })
        .detach();
        this.listen(rx, window, cx);
        this.bind(web_rx, window, cx);
        this.bind_replies(window, cx);
        this.bind_revision(window, cx);
        for handle in [this.editor.focus_handle(cx), this.side.input.focus_handle(cx)] {
            cx.on_focus_in(&handle, window, |_, _, cx| cx.notify()).detach();
            cx.on_focus_out(&handle, window, |_, _, _, cx| cx.notify()).detach();
        }
        this.sync_editor(window, cx);
        this.focus_editor(window, cx);
        if !this.session.is_new() {
            this.chat_scroll.scroll_to_bottom()
        }
        if !secondary {
            for pair in std::env::args()
                .collect::<Vec<_>>()
                .windows(2)
                .filter(|p| p[0] == "--browser")
            {
                if browser::allowed(&pair[1]) {
                    this.open_url(&pair[1], window, cx)
                }
            }
            #[cfg(debug_assertions)]
            if std::env::args().any(|a| a == "--qa") {
                this.start_tour(window, cx)
            }
        }
        this
    }
    fn listen(&mut self, rx: Receiver<Value>, window: &mut Win, cx: &mut Cx) {
        self.session_generation += 1;
        let generation = self.session_generation;
        cx.spawn_in(window, async move |weak, ctx| {
            while let Ok(first) = rx.recv().await {
                let mut batch = vec![first];
                while batch.len() < 256 {
                    if let Ok(v) = rx.try_recv() {
                        batch.push(v)
                    } else {
                        break;
                    }
                }
                if !weak
                    .update_in(ctx, |this, window, cx| {
                        if this.session_generation != generation {
                            return false;
                        }
                        let old = this.session.active.clone();
                        let identity = this.session.account_epoch;
                        let had_account = this.session.account_loaded;
                        let count = this.session.chat().messages.len();
                        let was_loading = this.session.chat().loading;
                        let at_end = this.at_end();
                        if this.chat().loading
                            && let Some(anchor) = &mut this.earlier_anchor
                        {
                            anchor.prev_max = this.chat_scroll.max_offset().y;
                        }
                        for v in batch {
                            this.session.event(v)
                        }
                        if this.session.take_retry_scheduled() {
                            cx.spawn_in(window, async move |weak, ctx| {
                                ctx.background_executor()
                                    .timer(crate::model::alerts::AUTO_RETRY_DELAY
                                        + Duration::from_millis(60))
                                    .await;
                                let _ = weak.update_in(ctx, |t, w, cx| {
                                    if t.session.poll_auto_retries() {
                                        t.sync_editor(w, cx);
                                        cx.notify();
                                    }
                                });
                            })
                            .detach();
                        }
                        if (!had_account || this.session.account_epoch != identity)
                            && this.session.account_loaded
                            && this.session.signed_in
                        {
                            this.session.limits()
                        }
                        if this.session.account_epoch != identity {
                            this.project_editor = Default::default();
                            this.clear_modal();
                            this.menu = None;
                            this.start.cancel();
                            this.alerts = Default::default();
                            this.toast = None;
                            this.toast_motion = Default::default();
                            this.changes = Default::default();
                            this.inspector.clear();
                            for input in &this.inspector.inputs {
                                input.update(cx, |s, c| s.set_value("", window, c))
                            }
                            this.shelf = Default::default();
                            this.target.clear();
                            this.global_search.reset();
                            this.global_search.rollout_generation += 1;
                            this.global_search.rollouts.clear();
                            this.expanded.clear();
                            this.attention = Default::default();
                            this.side_scroll = ScrollHandle::new();
                            this.motion = Default::default();
                            this.meter = Default::default();
                            this.terminal.clear();
                            this.term_tools.owner = None;
                            this.term_tools
                                .input
                                .update(cx, |q, c| q.set_value("", window, c));
                            if let Some(message) = this.files.reset_account(cx) {
                                this.session.banner = Some(message)
                            }
                            this.shell_scroll = Default::default();
                            this.diff_scroll = Default::default();
                            this.review = Default::default();
                            this.git.dir_reset(window, cx);
                            this.branches = Default::default();
                            this.panel = None;
                            this.workspace_tabs.clear();
                            this.active_workspace_tab = 0;
                            this.browser.clear_account();
                            this.downloads = Default::default();
                            this.history = Default::default();
                            this.tabs_error = None;
                            this.last_q = None;
                            this.focused_request = None;
                            this.query.update(cx, |s, c| s.set_value("", window, c));
                            this.answer.update(cx, |s, c| s.set_value("", window, c));
                        }
                        this.collect_archive_toast(cx);
                        // Native delivery follows transport events even when the window cannot draw.
                        this.collect_notifications(window);
                        if !this.shelf.connected()
                            && this.shelf.connect(this.session.recovery_scope())
                        {
                            if this.prefs().remember_tabs
                                && let Some(id) = this.session.recovery_scope()
                                && let Err(e) = this.browser.connect_tabs(id, &this.session.active)
                            {
                                this.tabs_error = Some(e.to_string());
                                this.session.banner = this.tabs_error.clone()
                            }
                            if let Some(issue) = &this.shelf.warning {
                                this.session.banner = Some(issue.clone())
                            }
                        }
                        this.check_selection();
                        if !this.start.is_pending()
                            && !this.session.selection.is_pending()
                            && this.shelf.connected()
                        {
                            this.recover_active();
                        }
                        this.attention.capture(&this.session);
                        if let Some(url) = this.session.open_url.take()
                            && url.starts_with("https://")
                        {
                            cx.open_url(&url)
                        }
                        if let Some((save, md)) = this.session.take_transcript() {
                            this.deliver_transcript(save, md, window, cx)
                        }
                        if this.session.active != old {
                            this.changed_thread(window, cx)
                        } else {
                            this.sync_editor(window, cx);
                            this.update_side(window, cx)
                        }
                        if was_loading && this.session.active == old {
                            this.open_rollout_fallback(window, cx);
                        }
                        this.project_events(window, cx);
                        this.arm_notifications(window, cx);
                        this.sync_taskbar_and_tray(window, cx);
                        if this.timestamp % 1800 == 0 {
                            this.tick_automations(cx);
                        }
                        this.drain_browser_actions(window, cx);
                        let chat = this.session.chat();
                        if (at_end || count == 0)
                            && chat.auto_scroll
                            && !this.motion.chat_wheel.is_active()
                        {
                            this.chat_scroll.scroll_to_bottom()
                        }
                        if this.session.signed_in {
                            this.login_waiting = false
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false)
                {
                    break;
                }
                ctx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
            }
        })
        .detach();
    }
    fn bind(&mut self, web_rx: Receiver<WebEvent>, window: &mut Win, cx: &mut Cx) {
        // Handle list navigation before the toolkit dispatches multiline indentation
        // and cursor actions. Leave IME composition and ordinary editing untouched.
        let weak = cx.weak_entity();
        let source = window.window_handle().window_id();
        cx.intercept_keystrokes(move |e, w, cx| {
            if w.window_handle().window_id() != source || !Self::early_key(&e.keystroke) {
                return;
            }
            let _ = weak.update(cx, |t, cx| {
                if t.revision.input.read(cx).is_composing()
                    || t.response.input.read(cx).is_composing()
                    || t.term_tools.input.read(cx).is_composing()
                    || t.fonts.input.read(cx).is_composing()
                    || t.queue_field.read(cx).is_composing()
                    || t.file_filter.read(cx).is_composing()
                    || t.side.input.read(cx).is_composing()
                    || t.finder.input.read(cx).is_composing()
                    || t.address.read(cx).is_composing()
                    || t.editor.read(cx).is_composing()
                    || t.query.read(cx).is_composing()
                    || t.comment.read(cx).is_composing()
                    || t.answer.read(cx).is_composing()
                {
                    return;
                }
                let down = KeyDownEvent {
                    keystroke: e.keystroke.clone(),
                    is_held: e.is_held,
                    prefer_character_input: e.input_preference == InputPreference::CharacterInput,
                };
                t.handle_key(&down, w, cx)
            });
        })
        .detach();
        cx.subscribe_in(
            &self.editor,
            window,
            |this, editor, event: &InputEvent, w, cx| match event {
                InputEvent::Change => {
                    let value = editor.read(cx).value().to_string();
                    if this.prefs().ctrl_multiline {
                        let enter = this.prefs().enter_submits(&value);
                        editor.update(cx, |s, c| s.set_submit_on_enter(enter, c))
                    }
                    if !value.is_empty() {
                        this.session.chat_mut().suggestion.dismiss()
                    }
                    this.session.chat_mut().draft.text = value;
                    this.update_completions(w, cx);
                    if this.chat().auto_scroll && !this.motion.chat_wheel.is_active() {
                        this.chat_scroll.scroll_to_bottom()
                    }
                    cx.notify()
                }
                InputEvent::PressEnter { secondary, shift }
                    if this.modal.is_none()
                        && this.menu.is_none()
                        && (*secondary
                            || (!shift && this.prefs().enter_submits(&this.chat().draft.text))) =>
                {
                    this.send(w, cx)
                }
                _ => {}
            },
        )
        .detach();
        cx.subscribe_in(
            &self.side.input,
            window,
            |t, editor, event: &InputEvent, w, cx| {
                if t.panel != Some(Panel::Side) {
                    return;
                }
                match event {
                    InputEvent::Change => {
                        let text = editor.read(cx).value().to_string();
                        if t.prefs().ctrl_multiline {
                            let enter = t.prefs().enter_submits(&text);
                            editor.update(cx, |s, c| s.set_submit_on_enter(enter, c))
                        }
                        t.side_input(text);
                        cx.notify()
                    }
                    InputEvent::PressEnter { secondary, shift }
                        if *secondary
                            || (!shift && t.prefs().enter_submits(&editor.read(cx).value())) =>
                    {
                        t.send_side(w, cx)
                    }
                    _ => {}
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &self.comment,
            window,
            |this, _, event: &InputEvent, w, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { shift: false, .. }
                    if this.current_annotation() && this.modal.is_none() && this.menu.is_none() =>
                {
                    this.save_comment(w, cx)
                }
                _ => {}
            },
        )
        .detach();
        for input in &self.inspector.inputs {
            cx.subscribe_in(input, window, |t, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    t.settings_scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify()
                }
            })
            .detach();
        }
        cx.subscribe_in(
            &self.term_tools.input,
            window,
            |t, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    t.search_terminal(cx)
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &self.fonts.input,
            window,
            |t, field, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let v = field.read(cx).value().to_string();
                    t.fonts.filter(&v, cx);
                    cx.notify()
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &self.key_editor.input,
            window,
            |t, field, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    t.key_editor.filter(field.read(cx).value().to_string());
                    t.settings_scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify()
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &self.finder.input,
            window,
            |this, field, event: &InputEvent, w, cx| {
                if matches!(event, InputEvent::Change) {
                    this.finder_changed(field.read(cx).value().to_string(), w, cx)
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &self.find_page.input,
            window,
            |this, field, event: &InputEvent, w, cx| {
                if matches!(event, InputEvent::Change) {
                    this.run_find(field.read(cx).value().to_string(), w, cx)
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &self.file_filter,
            window,
            |this, input, event: &InputEvent, w, cx| {
                if matches!(event, InputEvent::Change) && this.files.directory_visible() {
                    this.filter_files(&input.read(cx).value(), w, cx)
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &self.address,
            window,
            |this, field, event: &InputEvent, w, cx| match event {
                InputEvent::Change => this.address_changed(&field.read(cx).value(), w, cx),
                InputEvent::PressEnter { .. } => {
                    if this.modal.is_some()
                        || this.menu.is_some()
                        || this.panel != Some(Panel::Browser)
                    {
                        return;
                    }
                    let url = field.read(cx).value().to_string();
                    this.browser.navigate(&url);
                    w.focus(&this.focus, cx);
                    this.sync_url(w, cx);
                    cx.notify()
                }
                InputEvent::Focus => {
                    let url = this
                        .browser
                        .current()
                        .map(|t| t.url.clone())
                        .unwrap_or_default();
                    if !url.is_empty() {
                        field.update(cx, |s, c| {
                            s.set_value(url, w, c);
                            s.select_all(w, c)
                        });
                    }
                }
                InputEvent::Blur => this.sync_url(w, cx),
            },
        )
        .detach();
        cx.subscribe_in(
            &self.answer,
            window,
            |this, _, event: &InputEvent, w, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::Focus => this.focused_request = this.session.request_key(),
                InputEvent::Blur => this.focused_request = None,
                InputEvent::PressEnter { .. } if this.modal.is_none() && this.menu.is_none() => {
                    if let Some(expected) = this.focused_request.clone() {
                        if this
                            .chat()
                            .requests
                            .front()
                            .is_some_and(|r| r.method == "item/tool/requestUserInput")
                        {
                            this.submit_question(&expected, w, cx)
                        } else if this
                            .chat()
                            .requests
                            .front()
                            .is_some_and(|r| r.form.is_some())
                        {
                            let value = this.answer.read(cx).value().to_string();
                            this.form_step(&expected, FormAction::Next(value), w, cx)
                        }
                    }
                }
                _ => {}
            },
        )
        .detach();
        cx.subscribe_in(
            &self.query,
            window,
            |this, query, event: &InputEvent, w, cx| match event {
                InputEvent::Change => {
                    this.selected_index = 0;
                    this.results_scroll.set_offset(point(px(0.), px(0.)));
                    if this.modal == Some(Modal::Search) {
                        let term = query.read(cx).value().to_string();
                        if matches!(this.scope, palette::Scope::All | palette::Scope::Text) {
                            this.schedule_global_search(term.clone(), w, cx);
                        }
                        this.search_generation += 1;
                        let generation = this.search_generation;
                        cx.spawn_in(w, async move |weak, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(230))
                                .await;
                            let _ = weak.update(cx, |this, cx| {
                                if this.search_generation == generation
                                    && this.modal == Some(Modal::Search)
                                {
                                    this.query_palette(term.trim().to_owned());
                                    cx.notify();
                                }
                            });
                        })
                        .detach()
                    } else if this.modal == Some(Modal::GlobalSearch) {
                        let term = query.read(cx).value().to_string();
                        this.schedule_global_search(term, w, cx);
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.commit_dialog(w, cx),
                _ => {}
            },
        )
        .detach();
        cx.spawn_in(window, async move |weak, ctx| {
            while let Ok(evt) = web_rx.recv().await {
                if weak
                    .update_in(ctx, |this, w, cx| {
                        match evt {
                            WebEvent::Download(event) => this.download_event(event, w, cx),
                            WebEvent::Matches(id, request, value) => {
                                this.find_page.receive(id, request, value)
                            }
                            WebEvent::Audio(id, muted, playing) => {
                                if let Some(tab) = this.browser.live_tab(id) {
                                    tab.muted = muted;
                                    tab.playing = playing
                                }
                            }
                            WebEvent::AudioFailed(id) => {
                                if this.browser.tabs.iter().any(|t| t.id == id) {
                                    this.session.banner =
                                        Some("Unable to change the audio for this tab.".into())
                                }
                            }
                            WebEvent::Title(id, title) => this.page_title(id, &title),
                            WebEvent::Location(id, url, loading) => {
                                if browser::allowed(&url) {
                                    this.page_location(id, url, Some(loading));
                                }
                            }
                            WebEvent::Source(id, url) => this.page_location(id, url, None),
                            WebEvent::Favicon(id, url, bytes) => {
                                if let Some(t) = this
                                    .browser
                                    .live_tab(id)
                                    .filter(|t| browser::host(&t.url) == browser::host(&url))
                                {
                                    t.favicon = Some(std::sync::Arc::new(gpui::Image::from_bytes(
                                        ImageFormat::Png,
                                        bytes,
                                    )))
                                }
                            }
                            WebEvent::PageImage(id, token, result) => {
                                if this.browser.is_backdrop(id, &token) {
                                    this.browser.set_backdrop(id, &token, result)
                                } else {
                                    this.accept_page_image(id, &token, result, w, cx)
                                }
                            }
                            WebEvent::PageText(_id, raw) => {
                                let decoded = serde_json::from_str::<String>(&raw).unwrap_or(raw);
                                this.session.parity.active_browser_text = decoded;
                            }
                            WebEvent::Selection(id, token, data) => {
                                this.accept_web_element(id, &token, &data, w, cx)
                            }
                            WebEvent::History(id, back, forward) => {
                                if let Some(t) = this.browser.live_tab(id) {
                                    t.can_back = back;
                                    t.can_forward = forward
                                }
                            }
                            WebEvent::SpaceReleased(id) => {
                                if this.browser.current().is_some_and(|v| v.id == id) {
                                    this.resume_annotation(w, cx)
                                }
                            }
                            WebEvent::Shortcut(id, key) => {
                                if this.panel == Some(Panel::Browser)
                                    && this.modal.is_none()
                                    && this.menu.is_none()
                                    && this
                                        .browser
                                        .current()
                                        .is_some_and(|tab| tab.id == id && tab.visible)
                                {
                                    if let Some(page) = this.browser.view() {
                                        page.focus_parent()
                                    }
                                    this.browser_shortcut(key, w, cx)
                                }
                            }
                            WebEvent::DocumentLink(path, href) => {
                                this.follow_document_link(path, &href, w, cx)
                            }
                            WebEvent::LocalLink(source, href) => {
                                if this.session.active == source && this.modal.is_none() {
                                    this.follow_chat_link(&href, w, cx)
                                }
                            }
                            WebEvent::New(url) => {
                                if this.prefs().internal_links {
                                    this.open_url(&url, w, cx)
                                } else if browser::allowed(&url) {
                                    cx.open_url(&url)
                                }
                            }
                            WebEvent::PreviewUrl(url) => {
                                this.open_preview_url(&url, w, cx)
                            }
                            WebEvent::Popup(id, url) => {
                                if this
                                    .browser
                                    .current()
                                    .is_some_and(|t| t.id == id && t.visible)
                                {
                                    this.open_url(&url, w, cx)
                                }
                            }
                            WebEvent::Failed(id, error) => {
                                if let Some(t) = this.browser.live_tab(id) {
                                    t.error = Some(error);
                                    t.view = None;
                                    t.visible = false;
                                    t.loading = false
                                }
                            }
                        }
                        this.sync_url(w, cx);
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn_in(window, async move |weak, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if weak
                    .update_in(cx, |this, w, cx| {
                        this.peer_preferences(w, cx);
                        this.dispatch_toast_reply(w, cx);
                        this.arm_notifications(w, cx);
                        this.timestamp += 1;
                        if this.checkpoint()
                            || (this.prefs().show_context || this.hud.open())
                                && this.timestamp % 4 == 0
                            || this.dictation.recording.is_some()
                            || this.session.chats.values().any(Chat::busy)
                            || this.session.prefs.show_times && this.timestamp % 60 == 0
                        {
                            cx.notify()
                        }
                        this.apply_pending_global_find(w, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let (tray_tx, tray_rx) = async_channel::unbounded();
        taskbar::set_tray_sender(tray_tx);
        cx.spawn_in(window, async move |weak, cx| {
            let _ = weak.update_in(cx, |this, w, cx| {
                this.sync_taskbar_and_tray(w, cx);
            });
            while let Ok(cmd) = tray_rx.recv().await {
                if weak
                    .update_in(cx, |this, w, cx| {
                        this.handle_tray_command(cmd, w, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |w, cx| {
            weak.update(cx, |this, cx| {
                if taskbar::should_hide_to_tray_on_close(
                    this.force_close,
                    this.prefs().minimize_to_tray,
                ) {
                    this.hide_window_to_tray(w, cx);
                    cx.notify();
                    return false;
                }
                if this.git.busy {
                    this.session.banner = Some("Wait for Git to finish before closing.".into());
                    cx.notify();
                    return false;
                }
                if this.files.saving() {
                    this.session.banner =
                        Some("A file is being saved. Wait for it to finish before closing.".into());
                    cx.notify();
                    return false;
                }
                if !this.force_close && this.needs_confirmation() {
                    this.show_modal(Modal::Close, w, cx);
                    false
                } else {
                    this.save_before_close(w, cx);
                    true
                }
            })
            .unwrap_or(true)
        });
    }
    fn chat(&self) -> &Chat {
        self.session.chat()
    }
    fn prefs(&self) -> &Settings {
        &self.session.prefs
    }
    fn colors(&self) -> Colors {
        Colors::new(self.prefs().light)
    }
    fn at_end(&self) -> bool {
        f32::from(self.chat_scroll.max_offset().y + self.chat_scroll.offset().y) < 45.
    }
    pub(super) fn sync_placeholder(&mut self, w: &mut Win, cx: &mut Cx) {
        let placeholder = if !self.chat().draft.skills.is_empty() {
            ""
        } else if self.session.is_new() && !self.chat().busy() {
            tr("Поручите что угодно")
        } else {
            tr("Работайте с Codex")
        };
        if placeholder != self.editor_placeholder {
            self.editor_placeholder = placeholder;
            self.editor.update(cx, |s, c| {
                s.set_placeholder(placeholder, w, c);
            });
        }
    }
    fn sync_editor(&mut self, w: &mut Win, cx: &mut Cx) {
        let placeholder = if !self.chat().draft.skills.is_empty() {
            ""
        } else if self.session.is_new() && !self.chat().busy() {
            tr("Поручите что угодно")
        } else {
            tr("Работайте с Codex")
        };
        let key = (self.session.active.clone(), self.chat().draft_version);
        if key != self.pending_editor {
            self.pending_editor = key;
            self.editor_placeholder = placeholder;
            let text = self.chat().draft.text.clone();
            let submit = self.prefs().enter_submits(&text);
            self.editor.update(cx, |s, c| {
                let end = text.len();
                s.set_placeholder(placeholder, w, c);
                s.set_submit_on_enter(submit, c);
                s.set_value(text, w, c);
                s.set_selected_range(end..end, c)
            })
        } else {
            self.sync_placeholder(w, cx);
        }
        self.update_revision(w, cx);
        self.update_reply(w, cx);
        let q = self.session.request_key();
        if q != self.last_q {
            let returning = self.last_q.is_some() && q.is_none();
            let prompt_focus =
                self.answer.focus_handle(cx).is_focused(w) || self.focus.is_focused(w);
            self.last_q = q;
            self.focused_request = None;
            self.prompt = Default::default();
            if self.last_q.is_some() {
                self.prompt.opened = Some(std::time::Instant::now())
            }
            if self.answer.focus_handle(cx).is_focused(w)
                || self.last_q.is_some() && self.editor.focus_handle(cx).is_focused(w)
            {
                w.focus(&self.focus, cx)
            }
            let secret = self
                .chat()
                .requests
                .front()
                .is_some_and(|q| q.item()["isSecret"] == true);
            let mut initial = self
                .chat()
                .requests
                .front()
                .map(|q| {
                    q.form
                        .as_ref()
                        .map(|f| f.initial_text(q.index))
                        .unwrap_or_else(|| q.previous_answer())
                })
                .unwrap_or_default();
            if let Some(question) = self.session.chat().requests.front()
                && question.method == "item/tool/requestUserInput"
                && !secret
            {
                let options = crate::model::list(question.item(), "options");
                self.prompt.option = options.iter().position(|v| s(v, "label") == initial);
                if self.prompt.option.is_some() {
                    initial.clear()
                } else if initial.is_empty() && !options.is_empty() {
                    self.prompt.option = Some(0)
                }
            }
            self.answer.update(cx, |s, c| {
                s.set_masked(secret, w, c);
                s.set_value(initial, w, c)
            });
            if returning && prompt_focus && self.modal.is_none() && self.menu.is_none() {
                self.focus_editor(w, cx)
            }
        }
    }
    fn sync_url(&self, w: &mut Win, cx: &mut Cx) {
        if self.address.focus_handle(cx).is_focused(w) {
            return;
        }
        let url = self
            .browser
            .current()
            .map(|t| browser::host(&t.url))
            .unwrap_or_default();
        if self.address.read(cx).value().as_str() != url {
            self.address.update(cx, |s, c| s.set_value(url, w, c))
        }
    }
    fn insert_text(&mut self, text: String, w: &mut Win, cx: &mut Cx) {
        self.session.chat_mut().suggestion.dismiss();
        self.editor.update(cx, |s, c| {
            s.replace(text, w, c);
            s.focus(w, c)
        });
        self.session.chat_mut().draft.text = self.editor.read(cx).value().to_string();
        self.complete.close();
        cx.notify()
    }
    fn focus_editor(&self, w: &mut Win, cx: &mut Cx) {
        // A full-width panel removes the composer from GPUI's focus tree.
        // Leave shortcuts attached to the window until the chat is visible.
        if !self.chat().requests.is_empty()
            || self.panel.is_some() && (self.web_zoom || self.last_bounds.0 < 700.)
        {
            w.focus(&self.focus, cx)
        } else {
            self.editor.update(cx, |s, c| s.focus(w, c))
        }
    }
    fn changed_thread(&mut self, w: &mut Win, cx: &mut Cx) {
        self.arm_notifications(w, cx);
        self.start.cancel();
        self.hidden_panel = None;
        self.review.forget_edit();
        self.session.workers.reset();
        if self.panel == Some(Panel::Agents) {
            self.session.load_agents()
        }
        self.prepare_reveal();
        self.clear_side(w, cx);
        self.clear_finder();
        self.dictation.cancel();
        self.browser.cancel();
        self.annotation = None;
        self.excerpt.clear();
        self.complete.close();
        self.recover_active();
        if let Some(visible) = self.browser.switch_chat(
            &self.session.chat().draft_id,
            &self.session.active,
            self.panel == Some(Panel::Browser),
        ) {
            self.web_tabs = ScrollHandle::new();
            self.launcher = Default::default();
            self.launch_scroll = ScrollHandle::new();
            if self.panel == Some(Panel::Browser) {
                self.panel = None
            }
            if visible && self.last_bounds.0 >= 700. {
                self.panel = Some(Panel::Browser)
            }
            self.sync_workspace_tabs();
            self.reveal_tab(w, cx)
        }
        if self.session.stored() && !self.chat().busy() {
            self.session.get_goal()
        }
        if self.session.stored() && !self.chat().info.archived {
            self.session.load_queue(&self.session.active.clone())
        }
        self.motion.drawer_open = false;
        self.visible_messages = self.chat().visible_messages.max(80);
        self.sync_editor(w, cx);
        self.menu = None;
        self.clear_modal();
        self.web_zoom = false;
        if self.last_bounds.0 < 700. {
            self.panel = None;
            self.browser.hide()
        }
        self.chat_scroll = ScrollHandle::new();
        self.agent_scroll = ScrollHandle::new();
        self.motion.chat_wheel.cancel();
        self.earlier_anchor = None;
        self.earlier_debounce = None;
        self.profile_picker.close_menu();
        self.width_anchor = None;
        self.prev_view = (0., 0.);
        if self.chat().auto_scroll {
            self.chat_scroll.scroll_to_bottom()
        } else {
            self.chat_scroll
                .set_offset(point(px(0.), px(self.chat().scroll_y)))
        }
        self.terminal.show(&self.cwd());
        if self.panel == Some(Panel::Review) {
            self.refresh_review(w, cx)
        }
        if self.panel == Some(Panel::Files) {
            self.show_files(w, cx)
        }
        self.focus_editor(w, cx);
        self.sync_url(w, cx);
        self.remember_selection();
        cx.notify()
    }
    fn maintain_position(&mut self, mid: f32, height: f32, w: &mut Win, cx: &mut Cx) {
        if !self.chat().auto_scroll {
            self.visible_messages = self.visible_messages.max(self.chat().visible_messages)
        }
        if !self.chat().loading && self.earlier_anchor.is_some() {
            let chat_visible = self.chat().visible_messages;
            self.visible_messages = self.visible_messages.max(chat_visible);
            // Compensate top-prepended height inside the same GPUI prepaint pass (zero 1-frame flash).
            self.chat_scroll.preserve_bottom_distance();
            if let Some(anchor) = &mut self.earlier_anchor
                && !anchor.scheduled
            {
                anchor.scheduled = true;
                let handle = self.chat_scroll.clone();
                let entity = cx.weak_entity();
                w.on_next_frame(move |_, cx| {
                    let new_max = handle.max_offset().y;
                    let absorbed = handle.take_preserved_growth();
                    let _ = entity.update(cx, |this, cx| {
                        let Some(mut anchor) = this.earlier_anchor else {
                            return;
                        };
                        if absorbed > px(0.5) {
                            this.motion
                                .chat_wheel
                                .shift(-f32::from(absorbed), f32::from(new_max));
                        }
                        anchor.prev_max = new_max;
                        anchor.scheduled = false;
                        anchor.settle_frames = anchor.settle_frames.saturating_sub(1);
                        this.earlier_anchor = (anchor.settle_frames > 0).then_some(anchor);
                        cx.notify();
                    });
                });
            }
        }
        let changed =
            (self.prev_view.0 - mid).abs() > 0.05 || (self.prev_view.1 - height).abs() > 0.05;
        let was_visible = self.prev_view.0 > 1.;
        self.prev_view = (mid, height);
        if changed && mid > 1. && self.chat().auto_scroll && !self.motion.chat_wheel.is_active() {
            self.chat_scroll.scroll_to_bottom()
        }
        if changed
            && mid > 1.
            && was_visible
            && !self.chat().auto_scroll
            && self.chat_scroll.children_count() > 0
        {
            self.motion.chat_wheel.cancel();
            let (index, delta) = *self
                .width_anchor
                .get_or_insert_with(|| self.chat_scroll.logical_scroll_top());
            let handle = self.chat_scroll.clone();
            let entity = cx.weak_entity();
            w.on_next_frame(move |_, cx| {
                if let Some(item) = handle.bounds_for_item(index) {
                    handle.set_offset(point(
                        px(0.),
                        (delta + handle.bounds().top() - item.top())
                            .clamp(-handle.max_offset().y, px(0.)),
                    ));
                    let _ = entity.update(cx, |_, cx| cx.notify());
                }
            })
        } else {
            self.width_anchor = None
        }
    }
    fn queue_earlier(&mut self, cx: &mut Cx) {
        let near_top = self.chat_scroll.offset().y >= px(-320.)
            || self
                .motion
                .chat_wheel
                .target_y()
                .is_some_and(|target| target >= -320.);
        if !self.session.ready
            || self.chat().loading
            || self.chat().history_error.is_some()
            || self.earlier_anchor.is_some()
            || self.earlier_debounce.is_some()
            || (self.chat().older.is_none() && self.chat().messages.len() <= self.visible_messages)
            || !near_top
        {
            return;
        }
        self.earlier_debounce = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(50))
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.earlier_debounce = None;
                let still_near_top = this.chat_scroll.offset().y >= px(-320.)
                    || this
                        .motion
                        .chat_wheel
                        .target_y()
                        .is_some_and(|target| target >= -320.);
                if still_near_top
                    && this.earlier_anchor.is_none()
                    && !this.chat().loading
                    && this.chat().history_error.is_none()
                {
                    let start = this
                        .chat()
                        .messages
                        .len()
                        .saturating_sub(this.visible_messages);
                    if start > 0 || this.chat().older.is_some() {
                        this.load_earlier(start);
                        cx.notify();
                    }
                }
            });
        }));
    }
    fn load_earlier(&mut self, start: usize) {
        self.earlier_anchor = Some(EarlierAnchor {
            prev_max: self.chat_scroll.max_offset().y,
            settle_frames: 3,
            scheduled: false,
        });
        let _ = self.chat_scroll.take_preserved_growth();
        self.chat_scroll.preserve_bottom_distance();
        self.session.chat_mut().auto_scroll = false;
        if start > 0 {
            self.visible_messages += 60;
            self.session.chat_mut().visible_messages = self.visible_messages
        } else {
            self.session.chat_mut().visible_messages = self.visible_messages;
            self.session.history(true)
        }
    }
    fn prev_scroll(&mut self) {
        let offset = f32::from(self.chat_scroll.offset().y);
        self.session.chat_mut().scroll_y = offset;
        self.session.chat_mut().visible_messages = self.visible_messages;
    }
    fn flush_current_draft(&mut self, cx: &App) {
        let text = self.editor.read(cx).value().to_string();
        if self.session.chat().draft.text != text {
            self.session.chat_mut().draft.text = text;
        }
        self.checkpoint();
    }
    fn new_chat(&mut self, dir: String, w: &mut Win, cx: &mut Cx) {
        self.flush_current_draft(cx);
        self.prev_scroll();
        self.home = Default::default();
        self.session.new_chat(dir);
        self.changed_thread(w, cx)
    }
    fn switch(&mut self, key: String, w: &mut Win, cx: &mut Cx) {
        self.switch_chat(key, None, w, cx);
    }
    fn switch_displayed(&mut self, thread: Thread, w: &mut Win, cx: &mut Cx) {
        self.switch_chat(thread.id.clone(), Some(thread), w, cx);
    }
    fn switch_chat(&mut self, key: String, displayed: Option<Thread>, w: &mut Win, cx: &mut Cx) {
        let old = self.session.active.clone();
        if old != key {
            self.flush_current_draft(cx);
            self.prev_scroll();
        }
        if let Some(thread) = displayed {
            self.session.switch_thread(thread);
        } else {
            self.session.switch(key, true);
        }
        if old != self.session.active {
            self.changed_thread(w, cx);
        } else {
            self.arm_notifications(w, cx);
        }
        self.open_rollout_fallback(w, cx);
    }
    fn navigate(&mut self, back: bool, w: &mut Win, cx: &mut Cx) {
        self.flush_current_draft(cx);
        self.prev_scroll();
        self.session.navigate(back);
        self.changed_thread(w, cx);
        self.open_rollout_fallback(w, cx);
    }
    fn send(&mut self, w: &mut Win, cx: &mut Cx) {
        self.send_action(self.prefs().queue_default, w, cx)
    }
    fn send_toast_reply(&mut self, text: String, w: &mut Win, cx: &mut Cx) {
        self.flush_current_draft(cx);
        let saved = std::mem::replace(
            &mut self.session.chat_mut().draft,
            Draft { text, ..Default::default() },
        );
        self.complete.close();
        if self.prefs().queue_default && self.chat().turn.is_some() && self.session.stored() {
            self.session.enqueue();
        } else {
            self.session.submit();
        }
        // A notification reply is independent of the draft already in the composer.
        if !saved.empty() {
            self.session.chat_mut().restore_draft(saved);
        } else {
            self.session.chat_mut().draft_version += 1;
        }
        self.checkpoint();
        self.sync_editor(w, cx);
        self.chat_scroll.scroll_to_bottom();
        self.focus_editor(w, cx);
        cx.notify();
    }
    fn send_action(&mut self, queue: bool, w: &mut Win, cx: &mut Cx) {
        if self.dictation.active() {
            return;
        }
        self.session.chat_mut().draft.text = self.editor.read(cx).value().to_string();
        let raw_text = self.chat().draft.text.trim().to_owned();
        let cmd = raw_text.to_lowercase();
        if self.chat().draft.files.is_empty() && self.chat().draft.skills.is_empty() {
            let source = self.session.active.clone();
            if cmd.starts_with('/') && self.run_command(&cmd, w, cx) {
                if let Some(old) = self.session.chats.get_mut(&source) {
                    old.draft.text.clear();
                    old.draft_version += 1
                }
                self.sync_editor(w, cx);
                cx.notify();
                return;
            }
            if raw_text.starts_with('/') {
                if let Some((expanded, keep_in_composer)) = self.expand_slash_prompt(&raw_text) {
                    if let Some(old) = self.session.chats.get_mut(&source) {
                        old.draft.text = expanded;
                        old.draft_version += 1;
                    }
                    self.sync_editor(w, cx);
                    if keep_in_composer {
                        self.complete.close();
                        self.focus_editor(w, cx);
                        cx.notify();
                        return;
                    }
                }
            }
        }
        self.complete.close();
        let was_new = self.session.is_new();
        if queue && self.chat().turn.is_some() && self.session.stored() {
            self.session.enqueue()
        } else {
            self.session.submit();
            if was_new && self.chat().busy() {
                self.motion.on_first_send()
            }
        }
        self.checkpoint();
        self.sync_editor(w, cx);
        self.chat_scroll.scroll_to_bottom();
        self.focus_editor(w, cx);
        cx.notify()
    }
    fn respond(
        &mut self,
        expected: &RequestKey,
        yes: bool,
        answer: Option<String>,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        let answer = answer.unwrap_or_else(|| self.answer.read(cx).value().to_string());
        if yes
            && answer.trim().is_empty()
            && self
                .chat()
                .requests
                .front()
                .is_some_and(|q| q.method == "item/tool/requestUserInput")
        {
            return;
        }
        if self.session.respond_if_current(expected, yes, answer) {
            self.sync_editor(w, cx);
            cx.notify()
        }
    }
    fn reconnect(&mut self, w: &mut Win, cx: &mut Cx) {
        if self.session.client.multiple() && self.session.ready {
            self.session.refresh(true);
            self.session.banner = Some(
                "Окна используют одно подключение. Закройте остальные окна, чтобы переподключиться.".into(),
            );
            cx.notify();
            return;
        }
        self.alerts = Default::default();
        let rx = self.session.reconnect();
        self.listen(rx, w, cx);
        cx.notify()
    }
    fn attach(&mut self, paths: &[PathBuf]) {
        for p in paths {
            let file = p.to_string_lossy().to_string();
            let draft = &mut self.session.chat_mut().draft;
            if !draft.files.contains(&file) && p.exists() {
                draft.files.push(file)
            }
        }
    }
    fn picker(&mut self, directory: bool, w: &mut Win, cx: &mut Cx) {
        self.menu = None;
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: !directory,
            directories: directory,
            multiple: !directory,
            prompt: Some(if directory { "Open project" } else { "Attach" }.into()),
        });
        cx.spawn_in(w, async move |weak, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let _ = weak.update_in(cx, |this, w, cx| {
                    if directory {
                        if let Some(p) = paths.first() {
                            this.choose_project(p.to_string_lossy().into_owned(), w, cx)
                        }
                    } else {
                        this.attach(&paths);
                        this.focus_editor(w, cx);
                        cx.notify()
                    }
                });
            }
        })
        .detach();
    }
    fn choose_project(&mut self, path: String, w: &mut Win, cx: &mut Cx) {
        let prefs = &mut self.session.prefs;
        prefs.projects.retain(|p| p != &path);
        prefs.projects.insert(0, path.clone());
        prefs.hidden.remove(&path);
        self.session.save();
        if self.session.is_new() && !self.chat().busy() {
            self.session.chat_mut().info.cwd = path;
            self.changed_thread(w, cx)
        } else {
            self.new_chat(path, w, cx)
        }
    }
    fn clear_modal(&mut self) {
        if self.modal == Some(Modal::Image) {
            self.gallery = Default::default()
        }
        if self.modal == Some(Modal::Patch) {
            self.changes.dismiss()
        }
        if self.modal == Some(Modal::DiffComment) {
            self.review.discard_note()
        }
        if self.modal == Some(Modal::EditQueued) {
            self.session.chat_mut().queue.editing = None
        }
        if self.modal == Some(Modal::Implement) {
            self.proposal = Default::default()
        }
        self.inspector.clear();
        self.fonts.face = None;
        self.key_editor.clear();
        self.modal = None;
        self.focused_request = None;
        self.search_generation += 1
    }
    fn popup(&mut self, menu: Menu) {
        self.clear_modal();
        self.complete.close();
        self.menu_keys = Default::default();
        self.menu_xy = self.click_xy;
        self.menu = if self.menu == Some(menu) {
            None
        } else {
            Some(menu)
        }
    }
    fn open_url(&mut self, url: &str, w: &mut Win, cx: &mut Cx) {
        if !browser::allowed(url) {
            return;
        }
        if self.modal.is_some() {
            return;
        }
        self.prefer_full_view(Panel::Browser);
        self.motion.drawer_open = false;
        self.menu = None;
        self.panel = Some(Panel::Browser);
        if self.browser.current().is_none_or(|t| !t.url.is_empty()) {
            self.browser.add()
        }
        self.browser.navigate(url);
        self.sync_workspace_tabs();
        self.reveal_tab(w, cx);
        w.focus(&self.focus, cx);
        self.sync_url(w, cx);
        cx.notify()
    }
    fn browser_shortcut(&mut self, key: browser::BrowserKey, w: &mut Win, cx: &mut Cx) {
        use browser::BrowserKey::*;
        match key {
            History => self.show_modal(Modal::History, w, cx),
            Downloads => self.show_modal(Modal::Downloads, w, cx),
            FullView => self.full_view(w, cx),
            CycleLayout => self.step_layout(w, cx),
            HidePanel => self.toggle_workspace(w, cx),
            Find => self.open_page_find(w, cx),
            New => self.add_tab(w, cx),
            Palette => self.open_search(palette::Scope::All, w, cx),
            Bookmark => self.bookmark_current(w, cx),
            Bookmarks => self.show_modal(Modal::Bookmarks, w, cx),
            Annotate => self.toggle_annotation(w, cx),
            CloseOthers => {
                self.browser.close_others(self.browser.active);
                self.sync_workspace_tabs();
                self.reveal_tab(w, cx);
                self.sync_url(w, cx)
            }
            SelectTab(i) => {
                self.sync_workspace_tabs();
                let len = self.workspace_tabs.len();
                if len > 0 && (i < len || i == 8) {
                    let target = if i == 8 { len - 1 } else { i };
                    self.select_workspace_tab(target, w, cx);
                }
            }
            Reopen => self.reopen_tab(w, cx),
            Close => self.close_workspace_tab(self.active_workspace_tab, w, cx),
            Location => self.address.update(cx, |s, c| {
                s.focus(w, c);
                s.select_all(w, c)
            }),
            Next | Previous => {
                self.sync_workspace_tabs();
                let count = self.workspace_tabs.len();
                if count > 1 {
                    let off = if key == Next { 1 } else { count - 1 };
                    let next = (self.active_workspace_tab + off) % count;
                    self.select_workspace_tab(next, w, cx);
                }
            }
            FocusChat => {
                if self.last_bounds.0 < 700. {
                    self.close_panel(w, cx)
                } else {
                    self.web_zoom = false;
                    self.focus_editor(w, cx)
                }
            }
        }
    }
    fn sync_workspace_tabs(&mut self) {
        self.workspace_tabs.retain(|tab| match tab {
            WorkspaceTab::Browser(id) => self.browser.tabs.iter().any(|t| t.id == *id),
            WorkspaceTab::Panel(Panel::Browser) => false,
            WorkspaceTab::Panel(_) => true,
        });
        for bt in &self.browser.tabs {
            let entry = WorkspaceTab::Browser(bt.id);
            if !self.workspace_tabs.contains(&entry) {
                self.workspace_tabs.push(entry);
            }
        }
        if let Some(panel) = self.panel {
            if panel == Panel::Browser {
                if let Some(id) = self.browser.current().map(|t| t.id)
                    && let Some(pos) = self
                        .workspace_tabs
                        .iter()
                        .position(|t| *t == WorkspaceTab::Browser(id))
                {
                    self.active_workspace_tab = pos;
                }
            } else {
                let entry = WorkspaceTab::Panel(panel);
                if let Some(pos) = self.workspace_tabs.iter().position(|t| *t == entry) {
                    self.active_workspace_tab = pos;
                } else {
                    self.workspace_tabs.push(entry);
                    self.active_workspace_tab = self.workspace_tabs.len() - 1;
                }
            }
        }
        if !self.workspace_tabs.is_empty() {
            self.active_workspace_tab = self
                .active_workspace_tab
                .min(self.workspace_tabs.len() - 1);
        } else {
            self.active_workspace_tab = 0;
        }
    }
    fn select_workspace_tab(&mut self, index: usize, w: &mut Win, cx: &mut Cx) {
        self.sync_workspace_tabs();
        let Some(tab) = self.workspace_tabs.get(index).copied() else {
            return;
        };
        self.active_workspace_tab = index;
        match tab {
            WorkspaceTab::Browser(id) => {
                if let Some(bi) = self.browser.tabs.iter().position(|t| t.id == id) {
                    self.browser.select(bi);
                    self.prefer_full_view(Panel::Browser);
                    self.motion.drawer_open = false;
                    self.menu = None;
                    self.clear_modal();
                    self.panel = Some(Panel::Browser);
                    self.reveal_tab(w, cx);
                    w.focus(&self.focus, cx);
                    self.sync_url(w, cx);
                    cx.notify();
                }
            }
            WorkspaceTab::Panel(panel) => {
                self.open_panel(panel, w, cx);
                self.reveal_tab(w, cx);
            }
        }
    }
    fn close_workspace_tab(&mut self, index: usize, w: &mut Win, cx: &mut Cx) {
        self.sync_workspace_tabs();
        if index >= self.workspace_tabs.len() {
            return;
        }
        let removed = self.workspace_tabs.remove(index);
        match removed {
            WorkspaceTab::Browser(id) => {
                if let Some(bi) = self.browser.tabs.iter().position(|t| t.id == id) {
                    self.browser.close(bi);
                }
                if self.address.focus_handle(cx).is_focused(w) {
                    w.focus(&self.focus, cx);
                }
            }
            WorkspaceTab::Panel(p) => {
                if self.panel == Some(p) {
                    self.panel = None;
                }
                if self.hidden_panel == Some(p) {
                    self.hidden_panel = None;
                }
            }
        }
        if self.workspace_tabs.is_empty() {
            self.active_workspace_tab = 0;
            self.close_panel(w, cx);
            return;
        }
        if index < self.active_workspace_tab {
            self.active_workspace_tab -= 1;
            self.sync_url(w, cx);
            cx.notify();
        } else if index == self.active_workspace_tab {
            let next = index.min(self.workspace_tabs.len() - 1);
            self.select_workspace_tab(next, w, cx);
        } else {
            cx.notify();
        }
    }
    fn move_workspace_tab(
        &mut self,
        from_tab: WorkspaceTab,
        to_tab: WorkspaceTab,
    ) -> bool {
        self.sync_workspace_tabs();
        let (Some(from), Some(to)) = (
            self.workspace_tabs.iter().position(|t| *t == from_tab),
            self.workspace_tabs.iter().position(|t| *t == to_tab),
        ) else {
            return false;
        };
        if from == to {
            return false;
        }
        let active = self.workspace_tabs.get(self.active_workspace_tab).copied();
        let moved = self.workspace_tabs.remove(from);
        self.workspace_tabs.insert(to, moved);
        if let Some(active) = active
            && let Some(pos) = self.workspace_tabs.iter().position(|t| *t == active)
        {
            self.active_workspace_tab = pos;
        }
        if let (WorkspaceTab::Browser(a), WorkspaceTab::Browser(b)) = (from_tab, to_tab) {
            let _ = self.browser.move_tab(a, b);
        }
        true
    }
    fn replace_blank_tab_with_panel(
        &mut self,
        panel: Panel,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        self.sync_workspace_tabs();
        if self.panel == Some(Panel::Browser)
            && let Some(WorkspaceTab::Browser(id)) =
                self.workspace_tabs.get(self.active_workspace_tab).copied()
            && self
                .browser
                .tabs
                .iter()
                .find(|t| t.id == id)
                .is_some_and(|t| t.url.is_empty())
        {
            if let Some(bi) = self.browser.tabs.iter().position(|t| t.id == id) {
                self.browser.close(bi);
            }
            let target = WorkspaceTab::Panel(panel);
            if let Some(existing) = self.workspace_tabs.iter().position(|t| *t == target) {
                let blank_pos = self.active_workspace_tab;
                self.workspace_tabs.remove(blank_pos);
                self.active_workspace_tab = if blank_pos < existing {
                    existing - 1
                } else {
                    existing
                };
            } else {
                self.workspace_tabs[self.active_workspace_tab] = target;
            }
        }
        self.open_panel(panel, w, cx);
        self.reveal_tab(w, cx);
    }
    fn show_message_details(
        &mut self,
        src: conversation::ChatSource,
        id: String,
        w: &mut Win,
        cx: &mut Cx,
    ) {
        self.details_source = src;
        self.target = id;
        self.show_modal(Modal::MessageDetails, w, cx);
    }
    fn add_tab(&mut self, w: &mut Win, cx: &mut Cx) {
        self.prefer_full_view(Panel::Browser);
        self.launcher = Default::default();
        self.launch_scroll = ScrollHandle::new();
        self.motion.drawer_open = false;
        self.panel = Some(Panel::Browser);
        self.browser.add();
        self.sync_workspace_tabs();
        self.reveal_tab(w, cx);
        self.sync_url(w, cx);
        self.address.update(cx, |s, c| {
            s.set_placeholder(tr("Search files or enter a URL"), w, c);
            s.set_value("", w, c);
            s.focus(w, c)
        });
        cx.notify()
    }
    fn close_tab(&mut self, i: usize, w: &mut Win, cx: &mut Cx) {
        self.sync_workspace_tabs();
        if let Some(id) = self.browser.tabs.get(i).map(|t| t.id)
            && let Some(wi) = self
                .workspace_tabs
                .iter()
                .position(|t| *t == WorkspaceTab::Browser(id))
        {
            self.close_workspace_tab(wi, w, cx);
            return;
        }
        self.browser.close(i);
        self.sync_workspace_tabs();
        self.reveal_tab(w, cx);
        if self.address.focus_handle(cx).is_focused(w) {
            w.focus(&self.focus, cx)
        }
        if self.workspace_tabs.is_empty() {
            self.close_panel(w, cx)
        } else {
            self.sync_url(w, cx)
        }
        cx.notify()
    }
    fn close_panel(&mut self, w: &mut Win, cx: &mut Cx) {
        if let Some(old) = self.panel.take() {
            self.hidden_panel = Some(old)
        }
        self.right_drag = None;
        self.web_zoom = false;
        self.focus_editor(w, cx);
        cx.notify()
    }
    fn prefer_full_view(&mut self, panel: Panel) {
        if self.panel.is_none() || !matches!(panel, Panel::Browser | Panel::Files | Panel::Review) {
            self.web_zoom = self.last_bounds.0 >= 700.
                && self.prefs().full_default
                && matches!(panel, Panel::Browser | Panel::Files | Panel::Review)
        }
    }
    fn open_panel(&mut self, panel: Panel, w: &mut Win, cx: &mut Cx) {
        self.session.prefs.right = self
            .session
            .prefs
            .right
            .clamp(animation::RIGHT_RESTORE_MIN, animation::RIGHT_MAX);
        self.right_drag = None;
        self.motion.panel_collapse_from = None;
        self.prefer_full_view(panel);
        self.motion.drawer_open = false;
        self.menu = None;
        self.clear_modal();
        self.panel = Some(panel);
        self.sync_workspace_tabs();
        // When a compact pane replaces the whole chat, keep a focus target
        // in the drawn tree until the pane moves focus to an editor or tab.
        if self.web_zoom || self.last_bounds.0 < 700. {
            w.focus(&self.focus, cx)
        }
        match panel {
            Panel::Browser => {
                if self.browser.tabs.is_empty() {
                    self.add_tab(w, cx)
                } else {
                    self.sync_url(w, cx)
                }
            }
            Panel::Terminal => {
                self.terminal.show(&self.cwd());
                if !self.terminal.is_some() {
                    self.start_terminal(w, cx)
                } else {
                    self.reveal_terminal(w, cx)
                }
            }
            Panel::Review => self.refresh_review(w, cx),
            Panel::Summary => {
                self.session.load_agents();
                self.session.server_status();
            }
            Panel::Sources => self.session.server_status(),
            Panel::Agents => self.session.load_agents(),
            Panel::Side => self.show_side_chat(false, w, cx),
            Panel::Files => self.show_files(w, cx),
        }
        cx.notify()
    }
}
