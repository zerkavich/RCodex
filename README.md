<p align="center">
  <img src="docs/images/logo.png" width="124" height="124" alt="Codex Rust with the ChatGPT knot inside a copper gear">
</p>

<h1 align="center">Codex Rust</h1>

<p align="center">A native Windows desktop for coding with your local Codex CLI.</p>

<p align="center">
  <a href="https://github.com/zackmsa777-a11y/codex-rust/actions/workflows/windows.yml"><img alt="Windows checks" src="https://github.com/zackmsa777-a11y/codex-rust/actions/workflows/windows.yml/badge.svg"></a>
  <a href="https://github.com/zackmsa777-a11y/codex-rust/releases/latest"><img alt="Latest version" src="https://img.shields.io/github/v/release/zackmsa777-a11y/codex-rust?color=DF5927&amp;label=Windows%20x64"></a>
</p>

<p align="center">
  <a href="https://github.com/zackmsa777-a11y/codex-rust/releases/latest">Download</a> ·
  <a href="docs/USER_GUIDE.md">User guide</a> ·
  <a href="#memory-use">RAM</a> ·
  <a href="#tests">Tests</a> ·
  <a href="AGENTS.md">Agent guide</a>
</p>

![Split view showing a sample conversation, command output and an embedded GitHub tab](docs/images/workspace.png)

Rust and GPUI draw the window, conversations, composer, tabs, and panels. The [Codex app server](https://github.com/openai/codex/tree/main/codex-rs/app-server) provides the agent, account, models, and thread history. Browser tabs use Microsoft Edge WebView2.

**Independent community project.** OpenAI and the Rust Project do not maintain this client. Screenshots use sample conversations. The desktop UI is a separate implementation and private-service features can differ.

## Get started

1. On Windows x64, install [Codex CLI](https://github.com/openai/codex) and sign in. Install the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) if it is missing.
2. Download the Windows ZIP from [Releases](https://github.com/zackmsa777-a11y/codex-rust/releases/latest). Extract it to `D:\CodexRust`. This version expects a writable D drive for app data, new projects, and build files.
3. Open `Codex Rust.exe`. Press **Ctrl+O** to choose a folder, **Ctrl+K** to find a thread or action, or **Ctrl+,** to open settings.

The release is unsigned. Compare the downloaded file’s SHA-256 with the release checksums using `Get-FileHash`. Existing CLI credentials and history stay with the CLI. Sending a message or running a review can use account allowance and change files. Check permissions before you send.

## Workspace

- **Chat** — edit prompts into a branch, review plans, queue work, attach files, and answer approval requests.
- **Code** — open files, preview Markdown, search the terminal, and review staged and unstaged Git changes.
- **Browser** — open tabs beside the conversation, find text, annotate a page, or add a selection to your draft.
- **Desktop** — switch projects, resize panels, restore window positions, choose fonts, and use reduced motion.

| Git review | Terminal search |
| --- | --- |
| ![Side-by-side diff](docs/images/review.png) | ![Find text in the embedded terminal](docs/images/terminal.png) |

The separate **desktop tour** ZIP was recorded with version 0.1.0, before the new icon. It includes a 43-second recording, 35 sample screenshots, and interactive layout and motion viewers. Extract it under `D:\CodexRust` and open `Screenshots\index.html` locally.

## Memory use

The v0.2.0 Windows x64 release was sampled 30 times at one-second intervals with the signed-in window idle, no active turn and no WebView2 process. Values are **MiB**. [Raw samples and method](docs/checks/README.md#memory)

| Scope | Median working set | Working set range | Median private bytes |
| --- | ---: | ---: | ---: |
| Desktop alone | **62.59** | 62.14–62.82 | 35.74 |
| Desktop with descendants, including the CLI | **140.87** | 140.41–141.09 | 71.52 |

The second row includes the first. A sum of working sets can count shared pages more than once. Private bytes measure committed memory. Browser tabs, terminals, and active agent work can change these numbers.

Measure a running release from PowerShell. With multiple copies open, pass `-ProcessId` to select one. The JSON records memory, timing and process counts without saving chat text, account details, window titles or process arguments.

```powershell
Set-Location D:\CodexRust
.\measure-ram.ps1 -Samples 30 -IntervalMs 1000 -OutputPath .\work\memory.json
```

## Build from source

Use PowerShell 7, Git, the stable Rust MSVC toolchain, the Windows SDK and Visual Studio C++ Build Tools. Start with an empty destination. The build uses the locked dependency graph and stores its Cargo cache in `D:\cargo-home`.

```powershell
git clone https://github.com/zackmsa777-a11y/codex-rust.git D:\CodexRust
Set-Location D:\CodexRust
.\build.ps1
.\check.ps1
```

`check.ps1` checks the installed CLI and reads connection status without submitting a prompt. For a development executable use `.\build.ps1 -Development`. See the [user guide](docs/USER_GUIDE.md) for keyboard controls and storage locations.

## Tests

| Local checks on Windows x64, v0.2.0 | Result |
| --- | --- |
| [Rust tests and isolated Codex CLI](docs/checks/unit.txt) | 170 unit tests and 1 CLI integration test passed |
| [Compact window](docs/checks/ui-520.json) | 434 checks passed at 520 logical pixels |
| [Wide window](docs/checks/ui-1300.json) | 434 checks passed at 1300 logical pixels |
| Rustfmt and Clippy | Passed with warnings treated as errors in Clippy |

[Verification notes](docs/checks/README.md) include the reruns and scope of the earlier motion and layout comparisons. [Windows CI](https://github.com/zackmsa777-a11y/codex-rust/actions/workflows/windows.yml) checks formatting, lint, unit tests and compilation.

```powershell
.\test.ps1 -SkipServer
.\test.ps1
.\verify-ui.ps1 -Width 1300
.\verify-ui.ps1 -SkipBuild -Width 520
```

The CLI test uses an isolated profile and a loopback responder. The interface checks need an interactive desktop. [Reconstruction notes](RECONSTRUCTION.md) describe the separate position and motion tests, their optional dependencies and what the measurements cover.

## Project files

| Path | Purpose |
| --- | --- |
| [app/src](app/src) | Native client, transport, session state, browser and workspace |
| [app/assets](app/assets) | [Full SVG](app/assets/codex-rust.svg), [compact SVG](app/assets/codex-rust-small.svg) and [Windows ICO](app/assets/codex-rust.ico) |
| [app/tests](app/tests) | Motion reference samples and independent replay checks |
| [docs/checks](docs/checks) | Verification records and measurement data |
| [AGENTS.md](AGENTS.md) | Development and validation instructions |
| [Third-party notices](THIRD_PARTY_NOTICES.md) | Dependencies, upstream licenses and attribution |

The copper gear surrounds the [OpenAI mark from Bootstrap Icons](https://icons.getbootstrap.com/icons/openai/) ([MIT](licenses/bootstrap-icons.txt)). See it in the [About window](docs/images/about.png).

The original desktop application, account files and privately captured reference images are excluded. The independent sources have no additional project-wide license grant. Third-party components retain their respective licenses.
