# Codex Rust for Windows

An independent Windows desktop client for the [Codex app server](https://developers.openai.com/codex/app-server/). Rust and GPUI draw the window, sidebar, conversation, composer, dialogs, tabs, and panels. WebView2 renders pages you choose to open. The separately installed Codex CLI runs the agent.

## Open the app

Double-click **D:\CodexRust\Codex Rust.exe**. You can also press Win+R and enter `"D:\CodexRust\Codex Rust.exe"`.

1. Wait for the account and thread list to load. If necessary, select **Sign in** and finish the CLI login in your browser.
2. Use **Ctrl+O** to choose a project or start a new chat. Without a project, the first send creates a separate folder for that chat under a dated directory in `D:\CodexRust\Projects`.
3. Use **Ctrl+K** to find a conversation or action. Choose **View → Browser** to open a webpage beside the conversation. **Ctrl+Shift+B** cycles the workspace layout. Drag either divider to resize the panels. Double-click a divider to reset its width.
4. Choose a model, reasoning effort, and permissions in the composer. New chats start with the default workspace policy unless you select a more restrictive default. Full access requires explicit selection.
5. Use **Ctrl+,** for Settings. The app keeps its own preferences. The account label and Dot shortcut text can be changed locally.

The app shares the CLI’s account and thread history. Sending a message, continuing a thread, choosing a server action, or using the terminal can change real files and use the account’s allowance. Opening a chat loads its history. Submitting a prompt, asking for review, implementing a plan, steering, and queueing work all use the Codex server. The server can start your queued follow-ups when a running turn finishes.

### Watch the desktop tour

Open **D:\CodexRust\Screenshots\index.html** in your Windows browser for the 43-second recording, chapter links, 35 images, and two interactive viewers. Choose **Layout measurements** to compare 18 selected screen regions at 125% scaling. Choose **Motion replay** to scrub a transition or play it at reduced speed. Use the arrow keys to move between images and Esc to return to the gallery. All media loads from D. This gallery uses the real Rust UI with sample conversations and is separate from the source archive. The app does not require the gallery to run.

## Everyday controls

| Action | Control |
| --- | --- |
| New chat, open project, toggle sidebar | Ctrl+N, Ctrl+O, Ctrl+B |
| Temporary chat, side chat | Ctrl+Shift+N, Ctrl+Alt+S |
| Activity view, next chat needing attention | Ctrl+Alt+U, Ctrl+Alt+A |
| Pin, rename, mark unread | Ctrl+Alt+P, Ctrl+Alt+R, Ctrl+Shift+U |
| Edit shortcuts | Ctrl+/ |
| Back, forward, refresh | Alt+Left, Alt+Right, Ctrl+R |
| Search, search actions, search files | Ctrl+K, Ctrl+Shift+P, Ctrl+P |
| Focus composer, select model | Ctrl+I, Ctrl+Shift+M |
| Switch Plan mode, show commands | Shift+Tab, / |
| Mention a file or app, mention a skill | @, $ |
| Send or steer, line break, queue a follow-up | Enter, Shift+Enter, Ctrl+Enter with default settings |
| Attach images and files, dictate into the draft | Ctrl+U, Ctrl+Shift+D |
| Cycle layout, toggle the workspace, full view | Ctrl+Shift+B, Ctrl+Alt+B, Ctrl+Shift+F |
| Open browser, new tab, focus address | View → Browser, Ctrl+T, Ctrl+L |
| Find in the focused page, chat, diff, terminal or editor | Ctrl+F |
| Cycle tabs, reopen a closed tab | Ctrl+Tab, Ctrl+Shift+T |
| Bookmark, manage bookmarks | Ctrl+D, Ctrl+Shift+O in the browser |
| Window history, downloads | Ctrl+H in the browser, Ctrl+J with page focus |
| Annotate a page | Ctrl+Shift+period, click or drag, then Add to chat |
| Open files, save a text file, go to line | Ctrl+Shift+E, Ctrl+S, Ctrl+L in the editor |
| Review Git changes, open terminal | Ctrl+Shift+G, Ctrl+J |
| New terminal, cycle terminals | Ctrl+Shift+backtick, Ctrl+Page Up or Ctrl+Page Down |
| View subagents, view MCP servers | /agents, /mcp |
| Close active tab or panel | Ctrl+W or Ctrl+F4 |
| Close a popup or request interruption | Esc |

## Windows and projects

- A saved window outside the available desktop reopens in the center. To start centered on the primary display once, press Win+R and enter `"D:\CodexRust\Codex Rust.exe" --center-window`. This leaves the preference for remembering placement unchanged.
- Open **File → New Window** or choose **Open in new window** from a chat menu. Windows opened together share one app-server process. Use the window where you started a turn to answer approvals, steer or interrupt it. Each window has its own active chat, panels and terminal sessions.
- **File → New Project…** creates a project when the server supports local projects. Choose a fresh folder or existing directories. In **Edit project** you can add folders and change which one is primary. Removing a project removes its registration and keeps the files on disk.
- In **Settings → General** choose a folder for chats outside projects, set the start screen to **New chat** or **Last item**, and choose whether documents open in full view. A last item has to be a saved, unarchived chat available to the current account. A launch argument such as `--thread <thread-id>` requests a specific saved chat.
- **Settings → Appearance** lets you search installed fonts for the interface, content and code. The code picker limits its list to fixed-width faces. The notifications page controls completion, approval and question alerts, title visibility, taskbar flashes and optional sounds. Sounds start off. You can select a local WAV file up to 4 MB.

## Conversations and tools

- In a new chat, **Local** shows the execution location. **On your computer** uses the installed CLI. **In the cloud** opens ChatGPT in a browser tab. Choose **Work in → Cloud** there if available. The client leaves the draft, files and permissions in the local chat. This is a manual handoff to [Codex Cloud](https://learn.chatgpt.com/docs/cloud).
- Click a project or a chat in the sidebar. Drag projects, pinned items or conversations within a group to reorder them. The order belongs to this client. Activity view groups unread items and work that needs your attention.
- Type `/` for actions, `@` for files or connected tools and `$` for skills. When Codex requests a decision, check the command, file, URL or permission before allowing it. Session-wide grants require a second confirmation when available. Unsupported checks may require the installed desktop app.
- Use **Plan mode** to get a proposal. Review and edit the proposed plan, then choose the current chat or a new one. You can also branch from an earlier message. Use **Ctrl+F** to search saved conversation text, including older turns.
- Hover over a completed text prompt and choose the pencil to edit it. **Send** or **Ctrl+Enter** starts a new chat before that turn and sends the revision there. The original thread and composer stay intact. Read-only access carries over. Full access resets to the workspace default. If the branch or its history cannot be verified, review the draft before sending. Press Esc or Cancel to discard a change. Long messages have **Show more** and **Show less** controls.
- When a question appears above the composer, choose an option or type an answer. **Next** moves to another question, **Skip** leaves one unanswered and **Send** submits your answers. Ctrl+Enter activates the same next step. Replies can steer an active task or start a new turn after it finishes. Your ordinary draft and attachments stay separate.
- **View → Sources** lists links and file references from the loaded part of this conversation. Open a source, reveal the message it came from, or expand a tool result for more detail. Load older messages to include earlier sources.
- Open **Speed** in the model menu or search for **Change speed** with Ctrl+K. Faster tiers appear where the CLI advertises them. Fast and Ultrafast can consume more of the account allowance. A speed choice applies to new turns in this chat and leaves the shared CLI configuration alone.
- In **Settings → General** choose when Enter sends a prompt, whether to queue by default, and where `/review` replies appear. **Detached** starts a separate read-only chat. **Show predictions** is off by default. Enabling it can use account allowance for suggested follow-ups. Press Tab to put a suggestion into your draft or Esc to dismiss it.
- **Temporary chat** and **Side chat** ask the app server for ephemeral threads. The first side message uses read-only permissions and begins from the parent’s context. These chats don’t participate in local draft or tab restoration. Existing project files, manually saved attachments and ordinary browser site data can persist after closing them.
- **View → Subagents** reads activity reported for this conversation and retrieves available child history. **Add to chat** copies a result into the parent draft. It leaves the worker alone.
- **Settings → Skills** lists enabled and disabled skills for the active folder. Click a skill to see its source, show local instructions, or add a prompt to a draft. Enabling or disabling a skill updates the shared CLI settings after confirmation. **Apps and plugins** shows connected apps and enabled plugins with their available capabilities. **MCP servers** shows the tools advertised by each server. **Reload** requests a configuration reload after confirmation.
- The keyboard page covers reassignable workspace shortcuts. Controls inside editors, terminal sessions and browser pages also have their own local shortcuts. Window placement can be turned off in **Settings → General**.

The share menu copies a link or thread ID and exports a complete Markdown transcript. For saved chats, **Open in installed app** hands a [local thread link](https://learn.chatgpt.com/docs/reference/commands) to Windows. The outgoing link contains only the thread ID. The destination needs the right account and access to the same thread. Finish an active turn in its original window before continuing in another client. Markdown includes user messages, Codex answers, and plans. Attachment bytes, command output, reasoning, and unsent drafts stay out of it. Use **Save as Markdown…** for a new file. The default folder is `D:\CodexRust\Exports`.

## Browser, images and terminal

- Type a URL, search term or local file name in a new tab. Use the arrow keys to select a result. The menu on a page has controls for bookmarks, the current window’s history and downloads. History keeps up to 300 recent pages in memory. It omits temporary chats, URL fragments and common sign-in links. Clearing this list leaves WebView2 site data and open tabs in place.
- Review the origin, name and size of a download before choosing **Save**. Keep its tab open until it finishes. Saved files use `D:\CodexRust\Downloads`. Duplicate names get a numeric suffix. **Clear list** leaves the files on disk. The browser never launches a downloaded file automatically.
- Click a supported image in a message to inspect it. Use the arrow keys to switch images, + or − to zoom, 0 to fit, Ctrl+C to copy or Ctrl+S to save a new copy. **Attach image** adds it to a draft. The viewer can handle local files and supported image data returned directly by the server. It cannot retrieve a private image from a service ID alone.
- Drag to select text in a terminal. Double-click a word or triple-click a line. Ctrl+C copies a selection and sends an interrupt if nothing is selected. Ctrl+Shift+C can copy the visible screen. Shift+Page Up or Page Down scrolls by a page. Ctrl+Shift+Home and Ctrl+Shift+End jump to the two ends of the scrollback. In Find, Enter and Shift+Enter move between matches. Esc returns focus to the terminal.

## Files and editing

Completed replies can show cards for linked files in the project. **Open** previews supported text and images. **Show in folder** locates a binary document, video or archive in File Explorer. The small arrow opens actions for copying the path, attaching the file to the current draft and downloading a separate copy. **Download a copy** uses the saved version on disk and adds a numeric suffix if that name already exists in `D:\CodexRust\Downloads`. It leaves unsaved editor changes alone.

Only recognized, whole-file Markdown links are eligible for a card. An inline code example, source line reference, remote URL or target outside the project stays inline. The file may have moved since the answer was written. A link alone does not prove that a file exists or that it is safe to open.

In the Files panel, select a Markdown file and use **Preview**, **View source** or **Side by side**. The preview shows the current editor text, including unsaved changes. **Copy Markdown** copies the source. Relative links resolve within the project. Linked local images are subject to the file viewer’s size and format limits. Remote images do not load automatically. Click an open image file to use the larger viewer.

Use the pencil to begin editing. **Ctrl+F** and **Ctrl+L** switch from a rendered Markdown preview to the source for searching and line jumps. **Ctrl+S** saves an edited document after a check for changes on disk. Files with mixed line endings, invalid UTF-8, read-only attributes or incomplete previews are read-only. Text previews are limited to 1 MB. The file menu can create files and folders and save a copy without overwriting an existing file.

## File changes and Git

In a new chat with a Git project, click the branch name below the composer. **View → Switch branch** also opens the picker in a saved project. Search local branches, select one and confirm **Switch branch**. To create a new one, choose **Create and checkout new branch…** or run **Create branch** from Ctrl+K.

Checkout requires a clean working tree and an existing commit. Save editor changes and finish any running work in that project first. The picker can open **Commit changes…** to review uncommitted files. Return to the picker after committing. Checkout updates the actual local files used by other windows and programs. It does not fetch, push, force a checkout, discard edits, or automatically stash files. A branch in use in another worktree is unavailable.

**Review** can show all changes, staged or unstaged changes, the latest turn, or the edit selected in a chat message. **Branch** compares committed work against the common ancestor of HEAD and the selected local or remote-tracking branch. It does not fetch a remote or switch branches. Use the file count to jump to a path. The display menu controls wrapping, generated files and unified or split layout. Mark a file viewed to collapse it. A changed patch brings it back.

Hover over a line number and click **+** or right-click a change. Use the arrows to expand the range within that side of the diff. **Add to chat** or **Ctrl+Enter** appends the selected text and comment to the draft. It never submits feedback to GitHub.

**Undo** and **Reapply** under a message check the original edit against the working tree. Verify file paths and any removals in the confirmation screen. Actions can modify, create or remove files. They preserve chat history and the Git index. A file changed while the dialog is open requires a fresh check. The client refuses partial or renamed edits, links and unsupported file types. Review those manually. The Undo label tracks this session. Use **Check reapply** if reopening after an earlier undo.

In the project diff, plus and minus affect the Git index for the selected file. **Commit or push** opens a review step. A blank message gets a local filename-based suggestion you can edit. **Include unstaged changes** also includes untracked files listed for the repository. Inspect that selection, especially in a project subfolder. Commit runs your configured Git hooks and signing rules. If an action fails, check the current branch and staged files before retrying. An unsuccessful push can leave a completed local commit.

## Storage

| Location | Contents |
| --- | --- |
| `D:\CodexRust\app` | Rust source, Cargo manifest and lockfile, build script, tests, two patched GPUI crates |
| `D:\CodexRust\build` | Debug and optimized builds, compiler output, build temp files |
| `D:\cargo-home` | Cargo cache used by the scripts |
| `D:\CodexRust\data` | Local preferences, WebView2 profile, saved bookmarks, optional session records, attachment files, temporary files and diagnostics |
| `D:\CodexRust\Downloads` and `D:\CodexRust\Exports` | Browser downloads and the default location for transcript and image exports |
| `D:\CodexRust\Projects` | New workspaces created without a selected project |
| `D:\CodexRust\work` | Development tools, isolated test projects, QA profiles and intermediate verification reports |
| `D:\CodexRust\Screenshots` | Demonstration captures with sample conversations |
| Existing CLI home | CLI sign-in, configuration, and server history. This remains where the installed CLI keeps it. |

The optional last-chat record saves just the thread ID. Like the local chat recovery store, it uses Windows user protection and a separate namespace per signed-in account. Files attached to a draft keep their original paths. **Settings → Storage** manages drafts. Manually saved bookmarks belong to the Windows user. **Settings → Browser → Remember tabs after restart** is off by default. When on, it saves tab URLs, titles, zoom, and mute state for existing chats in an encrypted file. Restored pages load on demand. It does not save page contents or form entries. The WebView2 site profile is separate from this tab list and shared within this Windows user’s copy of Codex Rust.

Dictation starts only from the microphone control or shortcut. It uses the selected Windows input and the local Windows speech recognizer, for up to five minutes per recording. Review the result before sending. If your installed recognition language is unavailable, you can discard the recording or attach the audio explicitly. Screenshots and annotated web pages are also added as drafts. Saved image and audio attachments are ordinary local files.

Existing projects you choose, Windows services, Git, the CLI, and other installed software can still use their own configured locations. There is no change to Windows environment variables outside the running process and no relocation of the original app.

## Rebuild

The supported project location is `D:\CodexRust`. The build was tested on Windows x64 with the MSVC Rust toolchain 1.99.1, Windows SDK, Git for Windows, Microsoft Edge WebView2 Runtime and the installed Codex CLI. The scripts use a process-local Cargo home and target directories on D. If your installed CLI is outside the normal npm or PATH locations, set `CODEX_RUST_CLI` in the launching process to the absolute path of the native `codex.exe`.

```powershell
Set-Location D:\CodexRust
.\build.ps1 -Offline
.\check.ps1
```

For a fresh Cargo cache, run `.\build.ps1` once with internet access. Close a running release before replacing its executable. `.\build.ps1 -Development` builds an independent debug executable. The normal build compares hashes before replacing the previous release and retains a backup under `build`.

## Verify

```powershell
Set-Location D:\CodexRust
.\test.ps1
.\verify-ui.ps1
.\verify-ui.ps1 -SkipBuild -Width 520
.\check.ps1
```

- The unit tests include local Git repositories, Markdown paging, app-server messages, files, bookmarks, input controls and motion. The Git tests cover branch creation, checkout, and protection of local changes and ignored files.
- The CLI integration test also exercises temporary threads, verified prompt edits, queue operations, scoped searches, project and section changes, read receipts, reviews, plans, skills and server discovery. It starts the installed app server with an isolated `CODEX_HOME` and a local test responder. It exercises real transport without sending prompts to the hosted model. Use `-SkipServer` to run only unit tests.
- The UI test launches the debug window with synthetic data. It also checks a second window, search and selection, and a download from a local test server. It drives GPUI, a local WebView2 page, an isolated Git repository, and a ConPTY shell. The test opens its own on-screen **Codex Rust · QA** window behind your work and closes it at the end. Keep it unminimized while the checks run.
- `.\test.ps1 -CheckInstalledMotion -CheckSpeech` also requires the known desktop animation assets and a compatible Windows speech engine. Speech testing uses synthesized audio in memory.
- `.\check.ps1` asks the release to verify its real CLI connection without submitting a prompt. It reports counts and connection status in `data\diagnostics.json`.
- `.\verify-layout.ps1 -Optimized` checks real layout samples with the optional Motion reference dependency. It uses a synthetic conversation and a blank browser tab. Run it with a wide desktop and motion enabled. The first run can need several minutes to compile. `.\verify-layout.ps1 -Optimized -SkipBuild` reruns the last optimized test executable. Add `-Visible` for an on-screen preview in front of other windows. The QA window has a separate taskbar identity.
- `.\verify-motion.ps1` replays the independent motion comparison. See [Reconstruction notes](../RECONSTRUCTION.md) for the optional developer dependencies and what this proves.

## Scope

This is a local, independently implemented client. It does not contain OpenAI’s original desktop source, signing identity, or a copy of the Electron application. The QA fixture is compiled only with debug assertions enabled. The deployed app uses live CLI responses.

Features tied to the installed app or private services can differ. Dot opens the installed application and the ChatGPT shortcut uses its web interface. Native GPUI text rendering, file editing, Git operations, browser behavior, dictation and transitions have implementation differences. Service availability depends on your account and CLI build. An unsupported approval or verification flow may require the official client. See [reconstruction notes](../RECONSTRUCTION.md) and [dependency notices](../THIRD_PARTY_NOTICES.md).
