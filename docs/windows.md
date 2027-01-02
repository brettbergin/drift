# Drift for Windows

This unsigned x64 preview runs the shared Rust engine in a native
Win32 editor. Download either package and its matching `.sha256` file
from the [latest release](https://github.com/brettbergin/drift/releases/latest).
Windows packages are available starting with v0.1.112.

To verify a download, open PowerShell in the download folder and run
the following with the actual filename. Check that it returns `True`
before opening the file.

```powershell
$file = 'Drift-<version>-windows-x64-setup.exe'
(Get-FileHash -Algorithm SHA256 $file).Hash -eq (Get-Content "$file.sha256" -Raw).Split(' ')[0]
```

* Run the optional setup EXE to install Drift Preview for your account.
  It adds a Start menu shortcut and an Installed apps entry. Close Drift
  and uninstall the previous preview before installing a new build.
  Settings, drafts, history, credentials and installed features remain
  on your PC when you remove the application.
* Extract the whole portable ZIP to a trusted folder. Run
  `Drift\drift.exe`. Keep the helpers, packs and grammars next to it.

Neither option changes file associations or PATH. The preview does not
install automatic updates. Download each new version from the releases page.

## Chat and agents

Open a Git checkout with Ctrl+Shift+O. The assistant needs Git for
Windows on PATH and a readable HEAD commit. Ctrl+Shift+I opens Ask,
Ctrl+Alt+I attaches the selection and Ctrl+Shift+A opens Agent for a
project. Use the Assistant menu to switch workflows.

The assistant docks in the editor. In a narrow pane, choose **Context**
for the model, files and project settings. **Width** cycles through
three sizes. When there is too little room for both panes, use **Back
to Editor** to return to the document. The session remembers your
preferred width.

* Choose Local and enter the port of an OpenAI-compatible server at
  127.0.0.1. Use Load Models or type the model name. Drift uses the
  system curl.exe for this transport and for hosted HTTP requests.
* For OpenAI or Anthropic, choose Save API Key and the provider. The
  helper reads the password through a pipe and uses the current user's
  Windows Credential Manager. The generic credential names start with
  `io.github.brettbergin.drift.chat/`. Remove a saved credential in
  Credential Manager.
* Choose GitHub Copilot and **Sign in with GitHub**. The packaged SDK
  opens your browser and loads available models after authorization.
  No separate CLI or SDK installation is required.

In Ask, Enter sends, Shift+Enter adds a line, and Ctrl+Enter previews.
Choose **Preview** to see a short sharing summary. **View request**
opens the complete outgoing prompt locally. Choose **Summary** to
return to the approval.
[Project context](chat.md#project-context) is on by default. Review new
automatic excerpts before sending them to a hosted provider. Turn it off
to ask without project excerpts.
Suggest searches committed filenames using the prompt. Select a
match and choose Add File, attach a selected range from an open tab,
or add the active file. Opt into committed source to share entire
files. **View file** shows the local copy separately during review.
While text arrives use Latest to scroll
to the end. Completed replies use Markdown and syntax highlighting. Stop cancels a request. Hide lets the current exchange
continue while you edit. Reopen the assistant to resume a review.
Changing the active project closes its assistant. Ask and Project Agent
keep separate drafts. Stopping a task puts its goal back in the composer.
New Chat cancels a pending review or reply and creates a local session.
Drift remembers the provider and local port across windows. Changing
the active service clears drafts, attachments and approvals in open
assistants. A disk write already being applied finishes first.

Save chat opts into local history. History can search this project's
saved conversations, reopen one, archive or restore it, and delete
eligible archived chats. Local history uses a private SQLite database
in `%LOCALAPPDATA%\Drift\chats`. Sharing history search results with a
model is a separate choice for each question. Automatic context is limited to the last
six consecutive plain Ask turns for this project, provider, port and
model, up to 24 KiB. Start a new chat for a clean context.

| Mode | How to use it |
| --- | --- |
| Plan | Build a local plan for the listed files. Edit and approve it before previewing a follow-up in Ask, Edit or Agent for Open Files. |
| Edit and Agent for Open Files | Open the files, attach them and enable committed source. Review the proposed changes. Select a change by file and line. Accept or reject individual hunks or entire files. Check the proposal, then apply to the open tabs. Save or undo in the editor. |
| Project Agent | Set a project-relative scope and choose Read, Edit or Manage. Review each sharing request, inspect the changes and approve any check or optional Make invocation. Only approve a disk write after reviewing the affected paths. |
| Undo Agent Task | Review the proposed restoration from the task journal. Changes made since the task may prevent restoration. |
| Rules | Explore local rule candidates or request a recommendation. Simulate a choice before deciding what to do with it. |

Only run project code you trust. The agent offers build, test and lint
Makefile targets, using an installed `make.exe` or `mingw32-make.exe`.
The separate Run Project Task command shows the directory and command
before starting it via the system command interpreter. The task runs
with your permissions. Use Show Task Output to switch consoles.
Stop Project Task ends the selected Windows job and its subprocesses.
Drift keeps up to 16 task consoles per window and reuses the oldest
finished console when it needs space. For a command waiting for input,
choose its console and use Send Line to Current Task, then Close
Current Task Input for end of file. Press Ctrl+Shift+J to send multiple
lines, one at a time. In that field, Ctrl+D sends any remaining line
and closes input, Ctrl+C asks before stopping the job and Escape returns
to the editor. Input is plain text.

## Editor and projects

The command palette searches the menus, feature commands and panels. Open several folders by passing
their paths to `drift.exe` or using Add Folder to Window. The file
finder, symbol search, folder search, replacement previews and undo
span open folders. Git, Flow and the assistant follow the active project.
Drag files onto the window to open them. The File menu can create,
duplicate and move items. Move File to Recycle Bin requires a saved,
unchanged file in the project. Review any Windows shell warnings
before confirming. In Explorer, Ctrl+click adds or removes one item
and Shift+click selects a range. The File menu can open the files,
copy their paths, recycle the selection or move a single file or folder.
Drag selected items onto a folder in the same project to move them.
Review the paths before confirming. A name collision prevents the batch
from starting. A later failure can leave a partially moved batch.
Recycling a folder includes its contents. Drag tabs along the tab bar
to reorder them, or use Move Tab Left and Move Tab Right.

| Keys | Action |
| --- | --- |
| Ctrl+Shift+P, Ctrl+R | Command palette, recent files and folders |
| Ctrl+O, Ctrl+Shift+O | Open file, open folder |
| Ctrl+P, Ctrl+T, Ctrl+G | Go to file, workspace symbol, line or line and column |
| Ctrl+Shift+L, Alt+Left or Right | Document outline, navigation history |
| Ctrl+F, F3, Shift+F3 | Find, next match, previous match |
| Ctrl+F3, Alt+L, Ctrl+H | Find selection, restrict find to selection, replace all in document |
| Ctrl+Shift+F, Ctrl+Shift+H | Find in folders, preview replacements |
| Ctrl+D, Alt+click | Select next occurrence, add cursor |
| Ctrl+Alt+Up or Down | Add cursor above or below |
| Ctrl+K, Ctrl+/, Ctrl+Shift+] | Highlight selection, toggle line comments, toggle fold |
| Ctrl+Tab, Ctrl+Shift+Tab | Next or previous tab |
| Ctrl+\, Ctrl+Alt+\, F6, Shift+F6 | Split right, split down, switch panes, zoom pane |
| Ctrl+Shift+V, Alt+Z | Markdown preview, soft wrap |
| Ctrl+B, Ctrl+Shift+E, F5 | Toggle sidebar, file explorer, refresh folders |
| Ctrl+Shift+G, Alt+F5 | Git changes, next change from the index |
| F12, Shift+F12, Ctrl+F1 | Definition, references, hover |
| Ctrl+Space, Ctrl+Shift+Space, Ctrl+. | Completion, signature help, code actions |
| F2, Shift+Alt+F, F8 | Rename symbol, format document, next problem |
| Ctrl+Shift+B | Run a project task |
| Ctrl+Shift+T, Ctrl+Shift+R | Trace possible paths, check architecture rules |
| Alt+F8, Shift+Alt+F8 | Next or previous step in a possible path |
| Ctrl+S, Ctrl+Shift+S, Ctrl+W | Save, save as, close tab |
| Ctrl+comma, Ctrl+Alt+K | Settings, keyboard shortcuts |

Choose Show Language Servers for installed tools and missing programs.
Only start a server for a trusted project. Installed executables take
priority. With Get Missing Language Servers enabled, a confirmed language
command can install a missing server under %LOCALAPPDATA%\Drift\servers.
Setup runs in the background. The command resumes only if the file,
project, caret and revision still match. Stopping servers cancels that
resumption. Setup already started can finish in the background.

For Python, JavaScript, TypeScript, TSX, HTML, CSS and JSON, Drift uses
system curl and tar, checks the Node ZIP against a pinned SHA-256 and
runs npm ci with the embedded lockfile and install scripts disabled.
Go needs go.exe and Ruby needs ruby.exe from Ruby 3 or newer. These
installs use the package and version named in the language pack.
Other servers may need a native executable on PATH. Markdown
preview reads unsaved text up to 1,048,576 UTF-16 units and never runs
embedded HTML.

The Git and Repository menus include working and staged diffs, partial
staging, commits, history, blame, branches, stashes, tags, worktrees,
submodules, conflicts and remote operations. Review the matching diff
before acting on hunks or individual lines. Right-click a file in
Changes to review or stage it. In a matching patch for a clean open
buffer, right-click a hunk or changed line to stage or unstage it.
Alt+Up returns from a patch to its commit or from a commit to History.

Right-click in the editor, on a tab or in the sidebar for
[context actions](keys.md#context-menus-and-command-search).
Ctrl+F6 focuses sidebar rows. Move with the arrows, use Enter to open
a row and Shift+F10 for its menu. Escape returns to the editor.

The Flow menu includes project rules, possible call paths, changed
paths, path reviews, call relationships, capability explanations,
commit check and seal status, and Markdown and SARIF export. Wait for
the analysis to finish and click a path step before reviewing it.
Choose Show Possible Calls for an interactive graph. Click a function
to open its definition or a curve for the call site. Use the arrows,
wheel or Shift+wheel to pan and Escape to return to the editor.
Press Ctrl+Shift+Alt+C for Flow Console. Type to filter each list.

* In Sources & Sinks, add, edit, override, disable or remove a rule.
  Define marks by file and zero-based line. Try against project checks
  symbols or a query for one language. Escape returns to matches in the
  sidebar without changing the project.
* In Rules, edit path requirements and call restrictions. In Capabilities,
  define project capabilities, package claims, effects, functions and
  dismissals. Use Require this capability to restrict it to files, globs
  or file::function entries. Separate multiple entries with commas.
* Look sets scan limits, test inclusion, language server lookups, ignore
  patterns, package imports and handling of unread or unsupported files.
  Review Enable policy version 1 before opting an existing policy into
  inheritance. Versioned rules support secure paths checked by value
  and capability scopes, roots, delegates, separate reviewers and
  approval counts. Existing seals are preserved during editing.
* Run Find the Ways, wait for the scan and choose Adopt a Way.
  Review the selected places, proposed TOML and existing violations.
  Adoption grants no exceptions. After Check Architecture Rules, use
  Review Rule Exceptions to record a reason and reviewer or revoke an
  existing exception. Reviews also lists past path decisions.

Review each change before writing. Save open policy files first. Reload
the console from disk if another editor has changed the configuration.
Signing is a separate action.

Install Commit Check and Remove Commit Check use Git's default shared
hooks folder. Installing can block commits and pushes for all worktrees,
including when the portable folder moves. Review the path before
confirming. Review and Sign Project Rules uses the configured SSH key
and requires OpenSSH with signing support. Inspect the changes before
approving. The first seal also writes `.drift/owners`. Commit these
files with the changes they cover. `drift-check.exe` also runs
independently of the editor.

## Panes and preferences

The View menu splits the active pane left, right, up or down. Split
again inside any pane, up to 32 panes per window. A split starts with
another view of the same document. Edits are shared. Carets, folds,
scrolling and tab order belong to each pane. Use Show Another Tab on
Right or Show Another Tab Below to put a different file beside it.

Drag a divider to resize its two sides. Drag a tab between groups or
use Move Tab to Pane. Ctrl+Tab cycles inside a group. F6 visits the next
pane and Shift+F6 toggles zoom. Close Pane and Keep Tabs moves tabs to
a neighbor. Merge All Panes returns to one group. Closing a repeated
view leaves the other views and their unsaved changes open.

A normal exit saves folders, saved paths, the nested layout, tab groups,
carets, folds and vertical scroll positions in
`%LOCALAPPDATA%\Drift\session.json`. Launch without arguments to restore.
The primary window can keep unsaved untitled documents as separate
private drafts up to 16 MiB each. Save named files before closing.
Use `drift.exe --new-window` for a separate window or
`drift.exe --wait FILE` from a program that waits for its child process
to exit. These windows leave the main session intact.

Ctrl+comma opens Settings. Filter by category or name, choose a value
and press Enter, or use Restore default. Open windows pick up settings
and shortcuts stored in `%LOCALAPPDATA%\Drift\drift.sqlite`. The light
and dark theme choices follow Windows. Place custom themes under
`%LOCALAPPDATA%\Drift\themes`. Window opacity applies to the whole
window with a 25 percent minimum. Inactive panes and divider color have
separate controls. Flow preferences set grouping and automatic rechecks
after saving a previously analyzed project. Ctrl+Alt+K edits shortcuts.

Export Windows Preferences and Import Windows Preferences transfer
appearance, wrap, Git and language server enablement, Flow display
settings and shortcuts as JSON. Import validates the whole batch
before merging. History, credentials, local services, feature settings
and recovery choices stay on the PC.

Use Toggle Crash Recovery in Settings to keep local copies of
unsaved text under `%LOCALAPPDATA%\Drift\recovery`. This is off by
default. Drift updates the copies every 15 seconds and removes them
on normal exit. The limits per window are 16 MiB per document, 128
documents and 32 MiB of encoded text in total. After an interruption,
the next primary window opens the copies in untitled tabs. You can
also use Recover Unsaved Documents. Save As lets you decide where to
keep them without overwriting newer edits.

## Local tools and features

Local control and features is on by default. Each window listens on
its own local Windows named pipe. It requires a token and rejects
remote clients. Discovery records in `%LOCALAPPDATA%\Drift\control`
contain private tokens. The CLI checks the server process and handles
authentication. Keep these records private. Use PowerShell 7 with
output redirected to a pipeline for the graphical executable.

    .\drift.exe ctl app.windows | Out-String
    .\drift.exe ctl --window 1234 app.commands | Out-String
    .\drift.exe ctl --window 1234 app.run '{"command":"pane.down"}' | Out-String

Replace 1234 with a window number from the first command. When multiple
windows are running, target one for all commands except app.windows.
Use absolute Windows paths with app.open. Use commands.describe for
the supported subset of the JSON protocol in docs/extending.md.
Local tools can read documents, open files, make in-memory edits and
register features. The control interface excludes direct saves, shell
commands, Git writes and assistant approvals.

A trusted launcher can use `drift.exe --control-stdio [paths...]`
with both streams redirected to pipes. It gets one private JSON lines
connection. This mode skips session restore, named pipe discovery and
automatic feature startup. A request such as
`{"id":1,"cmd":"app.windows"}` receives a reply with the same id.

### Installing a feature

Only install programs you trust. Features run as your Windows user.
Manifest permissions restrict editor requests. They provide no OS
sandbox. Leaving out permissions allows every supported request.

1. Inspect the example under `examples\todo`. It needs a trusted
   Python 3 installation with python.exe on PATH. The sample stays
   inactive until installed. To make a new template in a checkout,
   run `make feature NAME=todo` and set its interpreter to python.exe.
2. Copy the folder to `%LOCALAPPDATA%\Drift\features\todo` with
   feature.toml and todo.py directly inside. An absolute
   DRIFT_FEATURES_DIR overrides the features folder. Each ordinary
   window launches one copy per installed feature, with DRIFT_SOCKET
   and DRIFT_TOKEN. The run array must name an EXE or interpreter,
   optionally using a relative path such as ./tool.exe inside the folder.
3. Use Ctrl+Shift+P or Code > Feature Commands and Panels. Choose a
   command, open a list, tree or table, or fill in and submit a form.
   Features can receive editor events, mark lines and show status text.
   Bind a command in Keyboard Shortcuts.
4. Filter Settings by the feature id to change its declared values.
   Lists use JSON. Restore default falls back to the override under
   `[features.todo]` in `%LOCALAPPDATA%\Drift\features.toml`, then to
   the manifest. Open windows deliver changes to connected features.
5. Use Installed Features to inspect permissions and open manifests.
   Restart Features reloads programs. Removing the folder stops a
   feature. Toggle Installed Features stops automatic startup while
   leaving local control available. Disable Local control and features
   in Settings to turn off both.

## Desktop parity checklist

| Area | Available in this preview | Remaining work or validation |
| --- | --- | --- |
| Chat and agents | Shared helper, streaming, plan, edit, project and tab agents, history, rollback | Verify hosted accounts, Copilot sign-in, local storage permissions and cancellation on a Windows desktop |
| Workspace | Multiple roots, Explorer moves, recent items, tabs, search, replacement and undo | Verify drag-and-drop and Recycle Bin behavior on Windows |
| Editor | DirectWrite, highlighting, multi-cursor edits, folds, nested tab groups, Markdown and crash recovery | Verify mixed-DPI monitors, IME and accessibility on Windows |
| Language tools and tasks | Managed and installed servers, navigation, changes, diagnostics and interactive task input | Verify live installation and task interruption on Windows |
| Git and Flow | Repository operations, reviewed line actions, interactive graphs, versioned rule editing, adoption, exceptions, reports, hooks and seal approval | Verify installed hooks and signing prompts with Windows Git and OpenSSH |
| Preferences and integration | Live settings, shortcuts, multi-window control, supervised features, panels and forms | Verify named pipe permissions and third-party integrations on a Windows desktop |
| Distribution | Portable ZIP, per-user x64 setup, SHA-256, notices and native tests | Release signing and automatic updates |

## Building from a checkout

Use the pinned Rust toolchain, Git, Zig (tested with 0.17.1), Python
3.11 or newer, shellcheck and host C build tools on macOS or Linux.
The initial build downloads pinned grammar sources.

    rustup target add x86_64-pc-windows-gnu
    make windows-lint windows-test windows-port-test
    make windows-test-kit

For an optional installer, use NSIS 3 with the amd64-unicode target
and run `make windows-installer`. Use `make windows-setup` to package
an existing portable ZIP. Artifacts and SHA-256 files are in dist.
The separate tests ZIP includes the same release, a test executable and smoke.ps1. Extract it
and run ./smoke.ps1 in PowerShell 7 to verify the build locally. The Windows workflow transfers
the ZIP and build/drift-tests.exe to a Windows runner. On Windows, use
PowerShell 7, Git for Windows and system curl.exe to test the same files.

    ./windows/smoke.ps1 -Bundle (Get-Item dist/Drift-*-windows-x64.zip).FullName -Tests build/drift-tests.exe

The suite extracts a temporary copy, drives the native window through
nested splits, an edit and a save. It checks multi-window discovery,
feature commands, settings and restart. It loads models, previews and sends from the assistant,
and tests both agent workflows against a loopback-only model
fixture in a disposable Git checkout. No hosted account is needed.
