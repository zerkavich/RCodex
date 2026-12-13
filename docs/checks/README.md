# Verification for 0.2.0

## Memory

[All 30 samples](ram-window.json) were collected on Windows x64 on 13 December 2026 with the optimized desktop running. The window was centered, the local Codex CLI was signed in, and no prompt was submitted. The sampler saw three processes in the tree, including one named `codex` and no WebView2 processes. This single run does not characterize peak use, browser tabs or long sessions.

| Windows counter in MiB | Minimum | Median | Maximum |
| --- | ---: | ---: | ---: |
| Desktop working set | 62.14 | 62.59 | 62.82 |
| Desktop private bytes | 35.06 | 35.74 | 35.78 |
| Tree working set | 140.41 | 140.87 | 141.09 |
| Tree private bytes | 70.83 | 71.52 | 71.55 |

[measure-ram.ps1](../../measure-ram.ps1) samples `WorkingSet64` and `PrivateMemorySize64`. It follows parent process IDs and checks process start times. The process tree includes the desktop itself. Working sets include resident shared pages, which may occur in multiple processes. Private bytes measure committed private memory and may include nonresident pages. Do not add these counters together.

To reproduce the measurement, launch the release, allow it to settle, and run the command below with one copy open. Choose a fresh filename for each run. To collect a separate browser sample, open a page in the client, let it settle, and add `-Scenario browser`. This argument labels the readings and does not open a tab.

```powershell
.\measure-ram.ps1 -Scenario window -Samples 30 -IntervalMs 1000 -OutputPath .\work\idle.json
```

## Local tests

- [170 unit tests](unit.txt) passed. The separate CLI test passed using a fresh profile and a loopback responder. The local run enabled the installed motion check and in-memory speech recognition with synthesized input.
- The app passed Rustfmt and Clippy with warnings denied. The icon check decodes ten embedded sizes from 16 to 256 pixels and verifies that the checked-in ICO matches the build. The release executable also contained all ten frames and the 512-pixel [About image](../images/logo.png).
- [520-pixel window](ui-520.json) and [1300-pixel window](ui-1300.json) each completed the same 434 steps. The interactive checks use the debug client with sample chats, a temporary Git repository, a PowerShell terminal and a local browser fixture.
- An earlier wide run failed at tab restoration. The check now waits for the deferred close and page title and verifies the original tab ID. A compact run timed out selecting terminal output. An isolated rerun passed without a code change. The cause of that timeout is unresolved.

Run from the project root after building dependencies. The optional motion and speech switches require the matching desktop resources and a Windows speech recognizer. For a portable unit pass use `.\test.ps1 -SkipServer`.

```powershell
.\test.ps1 -CheckInstalledMotion -CheckSpeech
.\verify-ui.ps1 -Width 1300
.\verify-ui.ps1 -SkipBuild -Width 520
```

## Earlier visual comparisons

The desktop tour was captured with version 0.1.0 before the gear icon was added. Its sample content is synthetic. These are historical, selected comparisons.

- [Layout](regions.json) matched the expected bounds in 18 selected regions at 125% scaling.
- [Replay](motion.md) passed 32 comparisons across eight rates and four scales.
- [Native transitions](layout.json) passed nine checks over 797 native layouts. See [layout samples](layouts.csv) and [tour events](tour-events.jsonl).
- [Window placement](window.json) records minimize, restore and maximize behavior.

[Reconstruction notes](../../RECONSTRUCTION.md) describe the measurements and limits. These checks cannot establish pixel equivalence across all views or parity with private services.
