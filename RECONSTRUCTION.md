# Reconstruction notes

## Reference and boundaries

The reference was the Windows desktop package `OpenAI.Codex_26.1209.2770.0_x64__2p2nqsd0c76g0` in the Codex view. Capture provided window screenshots of that installation and of the independent Rust app. The desktop conversation itself is private. The demonstration files use synthetic test chat data.

The public [Codex repository](https://github.com/openai/codex) includes the Rust CLI and the [app-server interface](https://developers.openai.com/codex/app-server/). The npm `codex.js` entry is a launcher. [Issue 62220](https://github.com/openai/codex/issues/62220) discusses the idea of a Rust and GPUI desktop. It is a proposal. These public materials do not establish a shipped or scheduled Rust rewrite of the official Windows desktop.

The Rust implementation was written independently from measurements of the installed UI, its local presentation resources, public interfaces, and test fixtures. The installed application was left intact. The source package contains no copy of either desktop archive, no recovered first-party source tree, and no account files. It cannot reproduce private services, guarantee frame equality, or imply OpenAI endorsement.

## What was measured

Capture provided a 1780 × 1042 physical pixel view at 125% scale. The debug-only matching fixture forces the same dimensions. Normal startup respects the available screen area. The comparison used the same panel arrangement, a two-line prompt, expanded tool activity, and two browser tabs. The page scroll position, conversation strings, identity, and status progress differ.

| Feature | Reference in physical pixels | Matched Rust fixture |
| --- | --- | --- |
| Left boundary of conversation | x 506 | x 506 |
| Browser divider | x 968 | x 968 |
| Conversation header rule | y 102 | y 102 |
| First row of webpage viewport | y 164 | y 164 |
| Expanded command card | x 570–934, y 198–504 | x 570–934, y 198–504 |
| User bubble | x 659–934, y 629–709 | x 659–934, y 629–709 |
| Working indicator | y 849–890 | y 849–890 |
| Composer outer edge | y 901–1022 | y 901–1022 |

The current 125% sample also matches the four bounding edges in 16 smaller screen regions. Those regions cover seven composer controls, the command result, and eight items on the tab strip. The comparison uses the same thresholds in both images. It also checks the expanded card and two-line user message, for 18 boxes in total. The numeric masks are in `app/tests/replay/bounds.json`.

These are individual landmarks from the calibration pass. A one-pixel offset at a landmark does not measure the similarity of the whole screenshot. DirectWrite shaping, OS scaling, the runtime browser, text content, and actions under the mouse can change the visible result. Published preview images show the Rust app only.

Static REA analysis examined selected JavaScript chunks in the installed webview archive. It read the data without running the desktop scripts. The archive contained 14,927 entries and the shell archive contained 719. Source maps were absent. The SHA-256 digest of the examined webview archive was `6dbc1c26cdf43ab72d04519807f1935386ab509bdded4fa2f56b72831ccd03ee`.

| REA scope | Files parsed | AST nodes visited |
| --- | ---: | ---: |
| Window and application UI | 5 | 820,883 |
| Activity | 5 | 407,684 |
| Welcome screen | 5 | 173,514 |
| Commands | 5 | 224,824 |
| Usage and Working indicators | 4 | 303,494 |
| Git | 2 | 44,490 |
| Workspace and file navigation | 4 | 113,223 |
| Diff display | 3 | 118,329 |
| Chat file changes | 1 | 197,454 |
| Subagents | 3 | 166,654 |
| Local projects | 2 | 31,715 |
| Follow-up predictions | 2 | 60,768 |
| File preview and view selection | 3 | 213,093 |
| Model speed selection | 3 | 182,045 |
| Asynchronous questions | 3 | 231,957 |
| Conversation sources | 3 | 215,305 |
| Inline user message editing | 1 | 41,532 |
| Long message preview | 1 | 6,666 |
| Local branch switcher and creation | 2 | 104,637 |
| File output cards and actions | 4 | 114,081 |
| Run location and reasoning labels | 2 | 74,588 |

These scopes overlap. The parser reported no syntax failures within the successful scopes. The large layout chunk exceeded the bounded analysis run. Layout timing and geometry also used targeted static string, CSS, and screenshot measurements. The bundled module format limited semantic recovery.

### Reply attachments and execution location

The native output card group follows the measured expansion rule. Four or fewer cards are visible at once. With five or more, only three show until the user expands the group. A bounded Markdown parser collects whole-file links in final or legacy replies. The UI builds rows without reading those paths. A selected action checks the project boundary and Windows link attributes. This client provides local previews and File Explorer for other supported formats. It does not replicate hosted file editors.

The location menu shows the local CLI as the active choice and can open the ChatGPT site for a separate [cloud task](https://learn.chatgpt.com/docs/cloud). No local prompt or path goes into that URL. The Share menu uses the documented [local chat deep link](https://learn.chatgpt.com/docs/reference/commands) only for a saved, unarchived thread.

### File-change and session semantics

The local CLI’s generated schema is the reference for the installed version. The [public item builders](https://github.com/openai/codex/blob/main/codex-rs/app-server-protocol/src/protocol/item_builders.rs) distinguish complete added/deleted content from unified modifications. Chat edits keep their message identity and individual line numbers. Review can display one of those patches independently of the current checkout. Confirmed Undo or Reapply uses [Git apply](https://git-scm.com/docs/git-apply) after validating names, hunk counts, the reported file set and current file contents. Branch review uses [Git merge-base](https://git-scm.com/docs/git-merge-base).

Inline edits use `thread/fork` with `beforeTurnId` and deferred goal continuation. The client checks parent identity, working directory, original message, access settings, and the fork's latest turn before submitting the revision. A normal branch stays a draft. The editor covers the initial plain text message in a completed turn. It does not reconstruct attached media or mid-turn steering.

The local branch picker uses `git for-each-ref` and two reads of the working state. It checks for a stale branch tip, existing worktrees, Git operations, uncommitted changes, and dirty editor buffers before submitting `git switch`. Checkout disables guessing, recursive submodule updates and overwriting ignored files. The current workspace is shared with other tools, so this check cannot lock out concurrent external edits.

The client checks temporary thread creation results before submitting their first turn. Side chats use an ephemeral fork. The Subagents panel only queries existing descendants. Server capabilities and account-visible history can change between CLI builds.

## Motion

| Behavior | Reference parameter | Rust location |
| --- | --- | --- |
| Sidebar | 300 ms spring, 0.1 bounce | `app/src/motion.rs` |
| Right panel | 350 ms spring, 0.1 bounce | `app/src/desktop/animation.rs` |
| First-send composer | 200 ms sampled CSS curve | `app/src/motion.rs` |
| Menus and dialogs | 150 ms and 200 ms entrance | `app/src/desktop/animation.rs` |
| Answer reveal | 700 ms | `app/src/desktop/conversation.rs` |
| Welcome click | 550 ms, 0.15 bounce, full rotation, 1.18 peak scale target | `app/src/desktop/welcome.rs` |
| Working trace | 2 s loop with a highlighted 22% arc | `app/src/desktop/working.rs` |
| Thinking | Two seconds, 48 steps, half-width gradient, 40% and 60% plateau | `app/src/desktop/activity.rs` |
| Usage rings | 400 ms fill, 280 ms drain | `app/src/desktop/usage.rs` |
| Context meter | 120 ms ease-out | `app/src/desktop/animation.rs` |

The release draws the welcome icon through a bounded Rust vector renderer. It can use two SHA-256-verified animation data records from an installed, matching Windows package. Only structured animation data is interpreted. The package lookup and archive index use strict size and digest checks. A different installation may use the independent fallback icon. Both Windows reduced motion and the app preference are honored.

The unit suite checks 719 samples across eight curves at an absolute tolerance below 0.00001. An independent [rust-anything](https://github.com/erkamyaman/rust-anything) record/replay comparison uses the public [Motion spring](https://motion.dev/docs/spring) functions and sampled timing stops as the reference. The Rust replay runner imports the same module the GUI uses. It compares the rounded physical positions of the left panel, right panel, composer, and a point on the spinning mark for 1.1 seconds per case. The 32 cases combine 30, 60, 75, 90, 120, 144, 165, and 240 Hz with 100%, 125%, 150%, and 200% display scaling. All 32 matched. This test covers computed positions. It does not measure display frame pacing or execute the original app.

### Native layout and recording checks

The application uses the normal GPUI frame request for each moving track. With late compositor callbacks, GPUI sometimes supplied only three layout positions over a 150 ms entrance. A single cancellable 15 ms timer now invalidates the focused window if another layout has not already run. A new layout discards the prior timer. The extra request ends with the transition and is disabled for hidden windows and reduced motion. The implementation does not change the system clock resolution. The instrumented scenario can measure foreground timing without taking keyboard focus. This override exists solely in development builds.

Use `.\verify-layout.ps1 -Optimized` after the optional setup below. The test starts an isolated window with a blank browser tab, plays a shortened scenario and closes the window. Its event and frame logs share a monotonic clock. The verifier checks the first frame, intermediate positions and the end of nine transitions against Motion springs, Bézier evaluation and the measured composer stops. Each needs at least four distinct positions. The error limit is 0.05 logical pixels for panel and sidebar widths and 0.0002 for menu opacity and composer progress. A slow, hidden or minimized window can fail this sampling requirement. Use `-Visible` to keep the test window above background windows, or `-SkipBuild` with `-Optimized` to reuse the test executable from the last optimized check.

The local gallery records the same layout code during a full 30-stage scenario. Its 797 pre-presentation samples include nine passing transitions. The largest width error was 0.00394 logical pixels. The largest normalized error was 0.00005. The movie has 2,574 encoded frames and 422 observed frames from Windows Capture across 42.9 seconds. These counts describe separate stages of rendering and capture. The movie shows fewer intermediate positions than the layout log, especially around the short menu fade. The offline diagram can be scrubbed to inspect those missing positions. Chapter times were adjusted to the first observable change in the movie.

The optional commands below reuse the gallery files, which are separate from the source archive. `layout.cjs` needs the pinned Motion package. `measure.cjs` uses Node and FFmpeg to decode the single sample PNG and compares it with saved numeric reference boxes. It accepts an alternate PNG path to check a later capture with the same size and content. `viewer.cjs --reference-only` needs only the bundled curve samples and Node.

```powershell
Set-Location D:\CodexRust
node app\tests\replay\measure.cjs --gallery
node app\tests\replay\layout.cjs Screenshots\Checks\tour-events.jsonl Screenshots\Checks\layouts.csv | Set-Content -Encoding utf8 Screenshots\Checks\layout.json
node app\tests\replay\viewer.cjs
```

### Window recovery

Restoration uses the display ID and local coordinates within its work area. A missing display or a completely displaced saved rectangle triggers recentering. A partially displaced window is clamped to the visible work area. The option `--center-window` skips saved placement on launch. The development preview uses its own Windows app identity, and the test runner can place its own window behind the desktop without moving it to a nonexistent monitor.

### Optional replay setup on a fresh machine

The installed working copy already contains these tools on D. For a fresh source checkout, Node and a Rust toolchain are needed for the optional comparison. The native release has no Node dependency for UI rendering.

```powershell
Set-Location D:\CodexRust
. .\dev.ps1
Set-Location D:\CodexRust
New-Item -ItemType Directory -Force -Path .\work\timing | Out-Null
npm.cmd install --prefix .\work\timing --cache .\build\npm-cache --ignore-scripts --no-fund --no-audit motion-dom@15.0.2
git clone https://github.com/erkamyaman/rust-anything .\work\rust-anything
git -C .\work\rust-anything checkout --detach 6fcce322d10a33461f5cdc4f2199e12344555f72
cargo build --manifest-path .\work\rust-anything\Cargo.toml --locked --target-dir .\build\ra --bin rust-anything
.\verify-motion.ps1
```

The test input and expected samples are already in the archive. Regenerate samples with `node .\app\tests\record.cjs` only when deliberately updating the reference. Keep the original samples when checking for a regression.

## Directory guide

| Path under app | Responsibility |
| --- | --- |
| `src/main.rs`, `src/transport.rs`, `src/transport/routing.rs` | Window routing, startup, local app-server process, JSON transport, diagnostics |
| `src/model.rs`, `src/session.rs` and their submodules | Conversation state, paging, live notifications, permissions, typed forms, projects, queues, plans, search, usage |
| `src/desktop` | Native screens, keyboard and pointer handling, motion, panels, settings, development-only scenarios |
| `src/browser.rs` and `src/browser` | WebView2 child windows, history, active page tools, local bookmarks and optional tab restoration |
| `src/workspace.rs` and `src/workspace` | Local editing, links, terminal, Git snapshots and explicit actions |
| `src/voice.rs` and `src/voice` | WASAPI recording, resampling, local Windows speech recognition |
| `src/recovery.rs`, `src/startup.rs` | Windows Data Protection API storage for chat drafts and optional last-chat restoration |
| `src/tests.rs`, `tests` | Loopback server, protocol scenarios, timing samples, replay drivers |
| `vendor/gpui-pre`, `vendor/gpui-pre-macros` | GPUI 0.3.16 compatibility patches for Rust 1.99.1 |

The vendored GPUI code retains its Apache license and original notices. A scope guard in the app lease path uses `scopeguard::guard`. A macro helper uses `strip_prefix` with an unchanged-line fallback to match stable compiler behavior. The key interceptor and its observers pass through the repeat flag from the original keystroke. This lets the client ignore a held Enter or Esc in prompts. The Windows glyph atlas in `gpui-pre/src/window.rs` also has an opt-in grayscale contrast adjustment. It changes partial coverage on non-color text, with the setting included in the glyph cache key. The app selects the amount for the current theme. This improves apparent weight at the tested scale, while Chromium and DirectWrite still differ in shaping and antialiasing. The main app uses ordinary Rust Cargo dependencies. The packaged executable is an unsigned local build.
