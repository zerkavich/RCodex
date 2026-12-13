# Working on Codex Rust

Codex Rust is an independent Windows x64 client. GPUI draws the desktop. The installed Codex CLI supplies the app server. WebView2 is limited to browser content.

## Set up the checkout

Use PowerShell 7 on Windows with Rust MSVC, the Windows SDK, Visual Studio C++ Build Tools, Git and WebView2. The current runtime expects `D:\CodexRust`. Use that path for UI and CLI tests. Build and test in the project’s existing directory when it is present. Put temporary files under `work`.

Run commands from the repository root unless the block enters `app`. Dot-sourcing `dev.ps1` enters `app` and points Cargo and temporary files to D for the current process. Build once with network access before requesting offline mode.

```powershell
.\build.ps1 -Development
.\test.ps1 -SkipServer
```

## Change the right layer

| Work | Files |
| --- | --- |
| Window startup, monitor placement, CLI diagnostics | `app/src/main.rs`, `placement.rs`, `startup.rs` |
| JSON transport, routing and lifecycle | `app/src/transport.rs` and `app/src/transport/` |
| Thread state, approvals, models and queues | `app/src/model.rs`, `app/src/session.rs` and their submodules |
| Native layout, rendering, shortcuts and controls | `app/src/desktop.rs` and `app/src/desktop/` |
| Browser tabs, downloads and embedded pages | `app/src/browser.rs` and `app/src/browser/` |
| Editor, Git and terminal | `app/src/workspace.rs` and `app/src/workspace/` |
| Timings, welcome motion, measurement fixtures | `app/src/motion.rs`, `app/src/home_motion.rs` and `app/tests/replay/` |
| Branding | `app/assets/codex-rust*.svg`, `app/build.rs` and `app/src/desktop/dialogs.rs` |

The two vendored GPUI crates have Windows and toolchain compatibility changes. Review [the notes](RECONSTRUCTION.md) before changing them. Keep Cargo.lock and third-party notices consistent. Run `.\notices.ps1` after dependency changes.

## Verify a change

```powershell
Push-Location
try {
    . .\dev.ps1
    rustfmt --edition 2024 --check src/main.rs build.rs tests/replay/positions.rs
    cargo clippy --locked --offline --all-targets -- -D warnings
} finally { Pop-Location }
.\test.ps1
.\verify-ui.ps1 -Width 1300
.\verify-ui.ps1 -SkipBuild -Width 520
```

- The CLI integration test needs the native Codex CLI. Use `test.ps1` so it gets a fresh `CODEX_HOME` and a loopback responder. Running the ignored test directly in an existing account profile can damage its configuration.
- UI checks need an interactive Windows desktop. Keep the sample window unminimized. QA scenarios and sample data compile behind `debug_assertions`. Leave any real client sessions open.
- For layout or motion changes, follow [RECONSTRUCTION.md](RECONSTRUCTION.md). Keep the independent reference data fixed when testing a regression. Check reduced motion, compact layouts and restored window placement.
- For branding changes, edit the vector masters and rebuild. Copy `desktop.ico` and `logo.png` from the matching Cargo build script’s `out` folder to `app/assets/codex-rust.ico` and `docs/images/logo.png`. Verify the small icon and About view. Keep Cargo and Windows resource versions in sync.
- Measure the release with `.\measure-ram.ps1`. Identify the scenario, number of samples and process scope. Keep private bytes separate from resident memory.
- `.\check.ps1` uses the real signed-in CLI. It reads account and conversation information without submitting a prompt. Use a test profile for changes that send turns, alter approvals, delete data, push Git changes or edit shared settings.

## Publish carefully

Never check in user preferences, account tokens, drafts, WebView profiles, recordings of real conversations, private screenshots, absolute user-profile paths or local project contents. The repository ignores `data`, `work`, `Projects`, build output and the local gallery. Only use reviewed synthetic captures in public docs. Inspect `git diff --cached` before publishing.

`.\package-source.ps1` creates a source archive from an explicit list and verifies each file. Update its list when adding source assets or documentation. Publish release executables and demo media as GitHub release assets. Never distribute the separately installed CLI or desktop archives with this client.
