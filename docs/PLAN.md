# drift build plan

Status (2026-12-01): M0 is done. M1 is most of the way: drift opens,
edits, and saves real files, looks like your Ghostty, and passes its
typing and scrolling limits. What M1 still owes is listed under M1 in
section 9. M2 is built and updates itself against a local feed; it has
never met a real release, because nothing has been published. M3 is
built: seventeen languages are colored from packs, and the editor
comments, indents, selects, matches brackets, folds, and lists
symbols by what the language says. M4 is built: a window opens on a
folder, with its tree, tabs, a file finder, the project it is, and its
tasks; what it owes is under M4 in section 9. M5 is built: find in a
document, a search of the folder that lists as it finds, replace across
files that shows what it would do and asks, and pins; what it owes is
under M5. That is the daily-driver threshold, except for what M1 to M5
still owe. M6 is built and measured, and has not been looked at: the
space-bar preview shows a file in its language inside its budget and
hands it to Quick Edit, by what its log says; nobody has yet seen it
in the panel. What it owes is under M6. M7 is built, with one clause
of its exit unmet: an index of names answers at once, and a window
starts the language servers its folder's packs name, shows what they
find wrong, and asks them where a name is defined and used, who calls
it, what it is, and what could be typed, and makes their renames,
fixes, and formatting. It has run against clangd and sourcekit-lsp,
which this Mac has. The Python and TypeScript servers the exit names
are not installed, and drift does not fetch servers, so that clause
has not run. What it owes is under M7. M8 is built to its exit: the
engine does what section 7.8 lists by running git (`git.*`), each
thing checked against git itself doing the same in a twin repository.
A window shows where the checkout is and what has changed, marks the
lines of a file that are not as the index has them, and stages,
discards, and commits: by file, or the one change the caret is in. Its
Git menu switches, makes, and deletes branches, stashes and brings
back, fetches, pulls, and pushes, lists the log, a file's history, and
the reflog, says who last changed a line, settles a conflict by taking
a side, and lists, makes, removes, locks, and forgets worktrees. A
view of a file's changes and a drawn graph are owed, with the rest
under M8. M9 is built to its exit: the engine finds the ways by calls
from sources to sinks (`flow.*`, section 7.7), and the test its exit
names passes on it; a window lists what was found, walks a path step
by step with the editor following, marks the path's lines, draws the
graph, and writes the paths out. Edges are resolved by name only, and
the rest of what it owes is under M9. M10 is built to its exit: a
running drift listens on a socket that is the user's alone, a program
that connects can run any command drift has and add commands and
panels of its own, `drift ctl` does the first from a terminal, and
`make feature` starts a program that does the second
([extending.md](extending.md)). A feature is a program outside drift,
not the crate inside it that section 6 first drew; what it owes is
under M10. Since 2026-12-01 the code is on GitHub: `main` of
brettbergin/drift, which is private. Nothing has been released. Spike
reports are in [spikes/](spikes/).

## 1. Summary

drift is a native macOS IDE: a Rust engine linked into a Swift/AppKit
shell. We write the editor, the UI, the LSP client, the git layer, the
search and index code, the source-to-sink analysis, and the updater
ourselves. The only borrowed pieces are narrow libraries (tree-sitter, a
regex engine) and external programs you already run (git, language
servers).

The build is eleven milestones. Each one ends with something you can use:

| #   | Milestone                         | Size | Needs   |
|-----|-----------------------------------|------|---------|
| M0  | Skeleton and three spikes         | M    | -       |
| M1  | Editor core and the rice          | XL   | M0      |
| M2  | Releases and the Update button    | M    | M1      |
| M3  | Syntax color for any language     | L    | M1      |
| M4  | Open a folder, snap to project    | L    | M3      |
| M5  | Global search                     | M    | M4      |
| M6  | Quick Look and Quick Edit         | M    | M3      |
| M7  | Navigation: LSP and symbol index  | XL   | M4      |
| M8  | Git and worktrees                 | XL   | M4      |
| M9  | Flow: source to sink              | XL   | M7      |
| M10 | Open the extension API            | M    | M5      |

M1 to M5 is the daily-driver threshold. After M5, M6/M7/M8 do not depend
on each other and can be built in parallel in separate worktrees.

Three things could have changed the plan, so M0 tested them first. All
three came out workable on this Mac:

1. **Quick Look** ([report](spikes/quick-look.md)). A self-signed
   extension draws the space-bar preview in Finder for every source type
   it names; macOS keeps plain text and HTML. The preview cannot open the
   app or take key presses, so the hand-off design changed (section 7.9).
2. **The render loop** ([report](spikes/render.md)). CoreText is fast
   enough: about 1 ms a frame against an 8.3 ms budget, on a 1 GB file
   too. No Metal renderer in M1.
3. **Unsigned distribution** ([report](spikes/update.md)). A self-signed
   build updates itself, refuses bad archives, and rolls back a release
   that will not start. Its Quick Look extension follows the update.

None of this has been tried on another Mac or over a real download.

## 2. Decisions

Settled with you:

| Topic     | Decision                                                       |
|-----------|----------------------------------------------------------------|
| Name      | drift. Repo brettbergin/drift, bundle id com.brettbergin.drift, launcher `drift` |
| Platform  | macOS only                                                     |
| Stack     | Rust engine + Swift/AppKit shell                               |
| Rice      | drift's own themes and look, set in its Settings window (the Ghostty config was the source up to 0.1.18); glass and spring motion |
| Left out  | ghostgrid's auto-balanced pane grid; a built-in terminal       |

Assumed (you did not object when I listed them; say so to change any):

| Topic          | Assumption                                                |
|----------------|-----------------------------------------------------------|
| Source to sink | Call-path tracing first; SARIF import and value-level taint later |
| Extensions     | In-repo feature folders now; same API over a socket later  |
| Updates        | GitHub Releases, self-signed (no Apple Developer ID)       |
| Editing        | Standard macOS keys; every action is a command, so a vim layer can be added |
| Languages      | Python and TypeScript first (most of ~/code), then Swift, Go, Rust |
| Hardware       | Apple Silicon only, macOS 14 or later (ghostgrid's floor)  |

Not in the first version: debugger, AI features, remote/SSH editing,
notebooks, right-to-left text, a plugin marketplace, Windows or Linux.

## 3. What you asked for, and where it lands

| You asked for                                  | How drift does it                                        | Where |
|------------------------------------------------|----------------------------------------------------------|-------|
| Fast, quickly referencing data in files        | Rust engine, rope with cheap snapshots, mmap, on-disk indexes, budgets in section 8 | M0, M1, M4, M5 |
| Open a folder and it knows the project         | Detectors build a project profile; LSPs, tasks, and ignores follow from it | M4 |
| Space bar in Finder gives a quick edit window  | Quick Look preview extension that hands off to a Quick Edit window | M0, M6 |
| Global search: easy, responsive, highlightable | Streaming parallel search, matches highlighted in results and editors, pinned highlights | M5 |
| Color syntax agnostic of language              | tree-sitter language packs plus a generic fallback highlighter | M3 |
| Navigate source; LSP and tree-sitter; source to sink | Symbol index (instant) refined by LSP (precise); Flow view on top | M7, M9 |
| Git: see the checkout, manage repo and worktrees | Own porcelain layer over the git CLI; graph, staging, worktree manager | M8 |
| Update button that self-updates                | Own updater: check, download, verify signature, swap, relaunch, roll back | M0, M2 |
| No existing framework; extensible, quick to add to | Dependency policy (section 5); every feature is one folder (section 6) | M1, M10 |
| Rice'd like ghostgrid                          | Reads your Ghostty config; glass; ghostgrid's spring curves | M1 |

## 4. Architecture

```
+---------------------- Drift.app (one process) -----------------------+
|                                                                      |
|  Swift shell (AppKit)                                                |
|    windows, editor view (CoreText), palettes, panels, rice           |
|    text input (NSTextInputClient), menus, updater UI                 |
|                         |                    ^                       |
|        sync calls       |                    |   events (async)      |
|        edit, viewport   v                    |   diagnostics, hits   |
|  ------------------- C ABI: libdrift.a (the seam) ------------------ |
|                                                                      |
|  Rust engine                                                         |
|    kernel: buffers, commands, event bus, jobs, settings              |
|    features: syntax, workspace, index, search, lsp, git, flow        |
|                                                                      |
+-----------+---------------------+--------------------+---------------+
            |                     |                    |
      language servers           git             tree-sitter grammars
      (child processes)     (child process)      (signed dylibs in app)

Other hosts of the same engine:
  DriftQuickLook.appex   sandboxed Quick Look preview (highlight only)
  drift (CLI)            open files, and run engine commands headless
  drift-updater          swaps the app bundle and relaunches
```

Rules that hold the design together:

- **The engine is in-process.** Typing is a synchronous call into Rust
  and back in the same frame. A separate engine process with async
  messages makes editing latency unpredictable, so we do not do that.
- **The seam is narrow.** Two hot-path calls are plain C structs with
  borrowed memory (apply an edit; fetch text and style runs for visible
  lines). Everything else is one `send(command)` call and one event
  callback carrying serialized messages.
- **The two sides of the seam are checked against each other.** Commands
  are defined in Rust. The Swift mirror is written by hand for now, and
  `EngineSessionTests` runs every command it knows through the real
  engine and compares the two command lists in both directions, so
  `make check` fails if either side changes alone. A generator replaces
  the hand-written mirror when the protocol is large enough to earn one.
- **A document is seen through views.** Each pane showing a document
  is a view with cursors of its own. A command says which view it acts
  through, and an edit made through one carries the cursors of the
  others, so they stay on the same text. A caller that never splits
  names only the document and gets its first view.
- **Background work reads snapshots.** The rope is persistent, so a
  snapshot is a pointer copy. Parsing, search, indexing, LSP sync, and
  flow analysis run on worker threads against snapshots and never block
  typing.
- **Everything is a command.** Menus, keys, the palette, the CLI, and
  tests all invoke the same named commands (`git.stage_hunk`,
  `flow.find_paths`). That is also what makes the IDE scriptable.
- **No async runtime.** Threads and channels. Each language server gets a
  reader and a writer thread.

## 5. Dependency policy

"No framework" means nothing we depend on gets to decide the architecture.

| We write                                         | We borrow (narrow, replaceable)        | Never                         |
|--------------------------------------------------|----------------------------------------|-------------------------------|
| UI shell and every view                          | tree-sitter runtime and grammars       | Electron, Tauri, any webview  |
| Text storage (rope), undo, selections            | regex + memchr                         | GPUI, egui, Qt                |
| Text layout, rendering, input                    | gitignore matching (`ignore` crate)    | Monaco, CodeMirror, Scintilla |
| LSP client (transport, lifecycle, sync)          | LSP type definitions (`lsp-types`): allowed, not taken; see 7.6 | NSTextView as the editor      |
| Git layer (drives the git CLI)                   | serde (JSON, TOML)                     | Sparkle                       |
| Search, fuzzy match, indexes                     | Apple CryptoKit (signature checks)     | libgit2 as the git engine     |
| Cursor movement, word and line rules             | Unicode grapheme tables (`unicode-segmentation`): the rules that keep a cursor out of the middle of an emoji are data, not design |  |
| Project detection, flow analysis                 |                                        | tower-lsp or any LSP framework |
| Updater, extension API, Ghostty config reader    |                                        | An async runtime              |
| Flow's rules as a window changes them (`flow.config_edit`) | `toml_edit`, the TOML family's own reader that writes a file back as it was written: a folder's `.drift/flow.toml` is a person's too, and its comments, order, and spacing must survive an edit from the Flow Console |  |
| Native Windows shell and text layout | Microsoft Rust bindings (`windows` and `windows-numerics`) for Win32, Direct2D and DirectWrite, for typed handles and COM lifetimes in the Windows shell only | |
| Optional Windows installer | NSIS 3 with an amd64 Unicode stub packages the portable ZIP as a per-user install with a Start menu entry and uninstaller. It is a build tool only. | |
| Windows language server setup | The existing sha2 crate checks the pinned Node ZIP. System curl and tar fetch and unpack it. | |
| Optional native chat, context review and stream decoding | GitHub's optional Node Copilot SDK for subscription access, system curl for direct HTTPS APIs, Keychain or Secret Service for credentials. These keep credentials and provider dependencies outside the gate. | |
| The Linux updater's checks                       | On Linux only: an HTTPS client (`ureq`, blocking, rustls with the system's certificates), SHA-256 (`sha2`), and the system's `gpgv` for signatures: what URLSession and CryptoKit are on the Mac, which Linux has no one platform library for |  |
| The seal over a folder's assertions (`drift gate seal`, docs/gate.md) | The installed `ssh-keygen` (`-Y sign`, `-Y verify`), run as a program as git is: no key and no crypto of drift's own. `toml_edit`, already here, reads `.drift/accepted.toml` before `drift gate accept` adds to it. SHA-256, which only says which file changed, is a few lines in drift-gate held to the standard's examples: no crate |  |
| What Flow finds in files, kept between runs (`flow.store`) | SQLite (`rusqlite`, built in with `bundled`, so the Mac and Linux builds carry the same SQLite): a cache many processes (the app, the gate's hooks) read and write at once, which a file per entry or a format of our own would have to reinvent locking for | |
| Saved Ask sessions and local project search | The existing bundled SQLite in a separate private database for atomic updates and deletion across windows. Chat text stays out of settings and exports. | |
| What a person has set, and what drift comes with (`config.open`) | SQLite (`rusqlite`, built in with `bundled`, so the Mac and Linux builds carry the same SQLite): one database the engine seeds and both shells read, in place of a TOML reader, a writer that keeps comments, and a file watcher in each shell; several windows and `drift ctl` change it at once, which files of our own would need locking for | |
| Which picture a name gets in the folder tree     | The pictures themselves and their table of names (Material Icon Theme, MIT; `docs/icons.md`): a mark is recognized because it is the one everybody uses, so drawing our own would defeat it | Another editor's own icons    |

AppKit, CoreText, and Metal are the platform, not a framework choice.
On Linux, GTK 4, Pango, and libadwaita (through the gtk4-rs bindings:
`gtk4`, `libadwaita`) are the platform in the same sense: windows,
menus, input methods, and text shaping. The editor there is still a
view of ours drawn with Pango, never `GtkTextView` or GtkSourceView
(docs/linux.md).
Adding a dependency outside the middle column needs a line in this table
and a reason.

## 6. Repository layout and the extension model

```
drift/
  Makefile                 build, run, test, check, app, release, feature
  Package.swift            Swift targets (root, like ghostgrid)
  engine/
    Cargo.toml             Rust workspace
    crates/
      drift-rope           text storage; byte, UTF-16, and line metrics
      drift-buffer         buffers, edits, undo, selections, snapshots
      drift-kernel         commands, event bus, jobs, settings, Feature trait
      drift-ffi            the C ABI and protocol types (builds libdrift.a)
      drift-cli            the headless `drift` binary
    xtask/                 codegen (Swift protocol mirror), benches, release
  features/                one folder per feature, built-ins included
    syntax/  workspace/  search/  lsp/  git/  flow/  quicklook/  update/
      feature.toml         id, commands, default keys, settings, panels
      engine/              Rust crate (always)
      ui/                  Swift module (only if generic panels do not fit)
      tests/
  packs/                   language packs: data, no code
    python/  typescript/  swift/  ...
      language.toml        globs, comment tokens, LSP command, project markers,
                           macOS type identifiers (for Quick Look)
      queries/             highlights, locals, injections, tags (.scm)
      flow.toml            source and sink catalog
  Sources/
    CDrift                 module map over the generated header + libdrift.a
    DriftCore              AppKit-free Swift: engine wrapper, view models,
                           Ghostty config reader, theme, updater logic
    DriftUI                AppKit: windows, editor view, palettes, panels
    Drift                  the app executable
    DriftQuickLook         the Quick Look extension executable
    drift-updater          bundle swap helper
  Tests/
  Resources/               Info.plist, entitlements
  Scripts/                 bundle.sh, release.sh, make-icon.swift
  .berg-runner/ci.yaml
  docs/                    this plan, spike reports, extending.md
```

Adding a feature is the main thing this layout is built for:

- `make feature NAME=todo` scaffolds `features/todo/` with a crate, a
  manifest, a test, and registration. Built-in features use the same
  mechanism; there is no private API they get and you do not.
- A feature registers **contributions**: commands, keybindings, settings,
  panels, palette sources, editor decorations (gutter marks, highlights,
  inline text, overlays), status items, background jobs, file handlers.
- The engine can describe a panel as data using generic kinds: list,
  tree, table, text, diff, graph, form. The shell renders those natively.
  A feature written only in Rust therefore ships a working UI with no
  Swift. Custom Swift is for views the generic kinds cannot express.
- A language is a pack, not a feature: grammar, queries, one TOML file.
  Adding a language needs no Rust and no Swift.
- Commands and events are serializable from day one, so M10 can expose
  the same API over a Unix socket to external processes and agents
  without redesign.

As built (M10), a feature is the last of these and not the first: a
program outside the repository that connects to a running drift's
socket, as [extending.md](extending.md) says. There is no `features/`
folder of crates, no `feature.toml` that drift reads, no `Feature`
trait, and no `drift-cli` or `xtask`: the built-ins are crates under
`engine/crates` and modules of the kernel, and they register their
commands in the kernel's own table. What held is the bullet above:
every engine command is a name and JSON, so the socket carries all of
them with no code for any one. `make feature NAME=todo` makes a
Python program that adds a command and a panel, in `features/todo`
where it is run or wherever `DIR` says, and drift starts the ones in
its features folder. Of the contributions listed, a feature has
commands (and keys for them, from `keys.toml`) and panels; of the
panel kinds, list and text.

## 7. Feature designs

### 7.1 Editor core (M1)

- **Storage:** our own B-tree rope tracking bytes, UTF-16 units, and
  lines, because AppKit and LSP count in UTF-16 and tree-sitter counts in
  bytes. Files open through mmap; the line index builds lazily.
- **Editing:** multi-cursor, undo tree, atomic save, encoding and line
  ending detection, external-change detection.
- **View:** custom NSView. CoreText shapes each visible line (ligatures,
  font fallback, emoji); lines are cached by revision. Spike 2 measured
  this at about 1 ms a frame, so M1 uses CoreText. A renderer protocol
  still sits between layout and drawing, in case a slower Mac or a larger
  display needs Metal later.
- **Input:** full NSTextInputClient (IME, dead keys, marked text). This is
  where custom editors usually fail, so it is in M1, not later.
- **Shell:** splits and tabs, command palette, keymap file, session
  restore, `drift <path>` and `drift --wait <file>` (so git can use drift
  as its editor).
- **Splits:** a window divides into panes by hand, each split in two at
  a ratio you can drag; nothing rebalances by itself. The keys are the
  ones Ghostty uses for splits: Cmd+D and Cmd+Shift+D split right and
  down, Cmd+Option+arrows move between panes, Cmd+Control+arrows move a
  divider, Cmd+Control+= equalizes, Cmd+Shift+Return zooms a pane, and
  Cmd+W closes the pane (the window, when it is the last). That takes
  Cmd+D and Cmd+Option+Up/Down from the cursor commands, which have
  Xcode's keys instead: Cmd+Option+E selects the next occurrence and
  Control+Shift+Up/Down add a cursor above or below.
- **Soft wrap:** a switch on each window (View > Soft Wrap,
  Control+Shift+Cmd+L as in Xcode), which a new window starts with as
  `editor.soft_wrap` in config.toml says. A line too long for its pane goes on
  over more rows, broken between words where it can be, with the rows
  after the first under the line's own indentation. The file is not
  changed. Rows are the shell's business: only it can measure text, so
  CoreText breaks each line for the pane's width and the engine never
  hears of rows. The caret moves by them all the same: the shell reads
  every cursor (`cursor.list`), works out where each lands, and sets
  them (`cursor.set_all`); it deletes to the ends of a row by telling
  the engine where each caret's deletion stops (`edit.delete_to`).
  Nothing measures the rows of a whole file, so a wrapped pane's place
  is a line and a number of rows into it, and its scroll position is
  counted in lines: the same number means the same line at any width,
  wrapped or not. The scroll bar is the one thing that needs the whole
  file, and for it the engine estimates: `drift_row_estimate` counts
  each line's rows from its length, in one pass over the text, and the
  thumb is placed by that. A line of thirty rows moves it thirty times
  as far as a line of one. The estimate is made again a moment after
  the text or the width changes, not on each key press, and a file over
  16 MB has none: its thumb goes by lines.

### 7.2 Rice (M1)

- **Theme source:** drift's own settings, the `appearance` table of
  config.toml: a theme for dark mode and one for light, the font, its
  size and line height, padding, opacity, and the cursor. drift comes
  with eleven themes and reads more from `~/.config/drift/themes`.
  Without a line of it: JetBrainsMono NF 14, Drift Dark, padding 12/10,
  opacity 0.92, bar cursor. Saving restyles drift at once. (Up to
  0.1.18 all of this was read from the Ghostty config; drift no longer
  reads it.)
- **Settings window:** drift > Settings... (Cmd+,) and File >
  Settings.... A side of kinds (General, Editor, Appearance, Syntax
  Colors, Keys, Git, AI, Languages, Extensions, Updates, Project,
  Flow) and the settings of the chosen one beside it. Changes are a draft
  (`SettingsDraft`) until Apply, which writes them into the TOML files
  in place (`TOMLEdit`), keeping comments and every other line; the
  folder watcher then applies them as it does a hand edit. What the
  window shows is `SettingsCatalog`, and a test holds it to
  `Settings.all`. Project writes the open folder's
  `.drift/servers.toml` and `.drift/flow.toml`. Architecture Rules
  shows that folder's `[[mark]]` and `[[require]]` entries a row each,
  to change, add, and take out, with how many paths break each as a
  window's check last found; they are changed as text
  (`ArchRuleEdit`), an entry known by what it says, so what was
  written by hand is kept.
- **Syntax colors:** tree-sitter capture names map onto the theme's 16
  colors plus foreground/background through one role table. Overrides go
  in `~/.config/drift/theme.toml`.
- **Chrome:** frosted glass behind the window (as ghostgrid), slim
  headers, ghostgrid's accent roles (focus, success, failure, bell,
  flash) taken from the theme, falling back to its Catppuccin values.
- **Motion:** ghostgrid's curves and durations (Springy 0.46 s, Smooth
  0.3 s, Off) for panels, palettes, and splits; flash on land; a slow
  motion env var for tuning. A native cursor trail comes later.
- **Splits:** a pane without the keyboard fades as far as
  `appearance.unfocused_pane_opacity` says, and the line between panes
  is `appearance.divider_color` (a faint line in the text color when
  unset).
- **Config:** `~/.config/drift/` (config.toml, keys.toml, theme.toml).
  keys.toml and config.toml exist; see [keys.md](keys.md) and
  [config.md](config.md).

### 7.3 Syntax (M3)

- tree-sitter parses incrementally off the main thread; highlighting
  queries only the visible byte range; injections handle embedded
  languages (SQL in Python strings, code blocks in Markdown).
- Language detection: extension, file name, shebang, modeline, content.
- **Agnostic means two things.** A language is added as data (a pack).
  And a file with no pack still gets color from a generic highlighter
  (strings, numbers, comments, brackets), so nothing opens as plain gray.
- Grammars ship as signed dylibs inside the app and load on first use.
- Also from the syntax tree: indentation, comment toggle, bracket match,
  folding, expand-selection by node, outline.
- As built: the code is `engine/crates/drift-syntax` (not a folder
  under `features/`, which does not exist yet), the packs are `packs/`,
  and [packs.md](packs.md) and [theme.md](theme.md) say how to write a
  pack and how to recolor a role. A grammar is not a dependency of the
  engine: a pack pins a commit, `make grammars` fetches and builds it,
  and the app carries the result. A file under 256 KB is parsed as it
  is typed in; a larger one on a thread of its own, drawn from the tree
  before it until the new one lands.

### 7.4 Workspace and project detection (M4)

- Opening a folder runs detectors (declared in packs, plus code for the
  hard cases) over marker files: pyproject.toml, package.json, go.mod,
  Cargo.toml, Package.swift, Makefile, Dockerfile, workspace files for
  monorepos.
- The result is a **project profile**: languages by share, package
  manager, interpreter or toolchain (.venv, uv, node version), build/test
  and run tasks (Makefile targets, package scripts), language servers to
  start, formatter and linter config, framework (FastAPI, Flask, Django,
  Express, Next), sub-projects.
- **Snapping** is everything that reads the profile: the right servers
  start, tasks appear in the palette, indexing honors ignores, the header
  shows what the project is, the flow catalogs for the detected framework
  load.
- File tree, fuzzy file finder (our matcher), FSEvents watcher, recents.
- As built: the engine's half is `engine/crates/drift-workspace` (the
  tree a folder at a time, the list of files gathered on a thread, the
  matcher, the detectors); the kernel's `workspace.*` commands wrap it,
  and `Workspace`, `ProjectProfile`, `FileTree`, `RecentItems`, and
  `TaskRun` in DriftCore are what the window is built from. The
  detectors of kinds whose files need reading (Python, Node, Rust, Go,
  Swift, Make, Docker) are code; a pack declares any other kind as
  `[[project]]` (the C pack declares CMake), and docs/packs.md says how.

### 7.5 Global search (M5)

- Tier 1: parallel walk over the workspace honoring ignores, literal and
  regex matching over mmap'd files, results streamed as found, every
  keystroke cancels the previous search.
- Tier 2, only if measurements require it: a persistent trigram index
  kept current by the watcher, used to pick candidate files.
- **Highlightable:** matches are highlighted in the result rows, in the
  live preview, and in open editors. You can pin a term so it stays
  highlighted everywhere in its own color; several pins at once is the
  audit workflow (follow three identifiers through a codebase).
- Filters (case, word, regex, globs, file types), replace across files
  with a preview, results fully keyboard driven.

As built: tier 1 only. Section 8 has the numbers, which leave tier 2
with nothing to do: a gigabyte is searched whole in a tenth of a
second, so there is no index to keep current. The files are read, not
mapped: a file is only looked at once per search, and what is open and
unsaved is searched as it is in the editor. What is being looked for
(slot 0) is kept by scope: each window looks as a scope of its own,
and its panes draw only that scope's (`drift_viewport_for`). The pins
are eight more (slots 1 to 8), everyone's. Each is a kind of mark a
viewport's lines carry, so every pane draws them from the same place.
A match runs across lines only when the pattern says where a line
ends: a line break in the text, or `\n` in a regular expression.

### 7.6 Navigation and LSP (M7)

- **Symbol index:** tree-sitter tag queries give definitions and
  references by name for every pack. It answers instantly and works with
  no language server.
- **LSP client:** ours. Diagnostics, hover, definition, references,
  implementations, call hierarchy, rename, completion, signature help,
  code actions, formatting, semantic tokens over the tree-sitter colors.
- The two are merged: the index answers first, LSP refines.
- Servers are declared in packs and found on PATH or in the project
  (.venv/bin, node_modules/.bin). A missing server shows its install
  command; drift does not download servers on its own. Today this Mac
  has sourcekit-lsp and clangd only; Python and TypeScript servers need
  installing.
- Jump list (back/forward), peek, breadcrumbs, go to symbol.

As built so far, the half that needs no server:

- The index is in the kernel (`symbols.*`). Each file a pack can read
  is parsed with the pack's grammar and asked what it defines, as a
  document's outline is, on threads of its own; a file that has not
  changed since it was last asked is not asked again; one over 2 MB is
  asked after the rest, and one over 16 MB not at all; and what is open
  and unsaved answers for its own file. Answers come from the last
  pass that finished, so a name is found a moment late and never half
  found.
- It knows names, not meanings. Two things called the same are two
  definitions of one name, so Go to Definition goes to the only
  definition, or to the one in the file being read, and puts up a list
  when several are no likelier than each other (`DefinitionChoice`).
  That guess is what a server will replace.
- References are a search, not an index: Find References is Find in
  Files for the whole name, capitals and all, in the search panel. It
  finds the name in a comment as readily as in a call. The plan said
  tag queries would give references; they give calls only, which is
  less than the search finds and no more exact.
- Back and Forward (`JumpList`) work as a browser's do. A place is
  where the caret was, and stays on its text: while its document is
  open it is a mark in the engine (`mark.*`), one of the buffer's
  tracked ranges, carried through typing, undoing, and edits made from
  outside. A place in a file that is not open is the line and column
  its text was last at.
- Peek Definition (`PeekView`) shows where the name at the caret is
  defined, found as Go to Definition finds it, in up to twelve lines
  laid over the lines under the caret's line. What it shows is a view
  of its own on a document the window has open, so what is typed there
  shows, or a copy of a file it has not, which opens no tab. The
  keyboard stays in the file: Return goes to what is shown, as a jump,
  and Escape, or leaving the line, puts it away.
- The breadcrumbs (`Breadcrumbs`) are a bar between the tabs and the
  panes: the folders down to the file in front, the file, and the
  things in it the caret is inside, from the outline, which says
  where each thing starts and ends. A heading's section ends at the
  next heading as high. Clicking a thing goes to it; clicking a
  folder or the file lists what is beside it.

As built, the engine's half of the client:

- It is `engine/crates/drift-lsp` (how messages travel, one server's
  life, and reading answers) and the kernel's `lsp.*` commands (which
  server serves which document, and what the editor is told). No
  `lsp-types`: section 5 allows it, and the shapes drift reads are few
  enough to write down (`read.rs`) without taking on a crate that
  describes the whole protocol.
- **Nothing waits on a server.** A request answers at once with a
  number, and its answer is an event, taken in when events are asked
  for (`lsp.poll`). Three threads to a server, beside the one that
  types: one reads, one writes, one keeps the last of what it
  complains of. Only `lsp.wait` waits, and it is for tests.
- **A server is told what changed**, each time events are asked for
  and before anything is asked of it: only the stretch that changed,
  if it says it can take that (`textDocumentSync` change 2), and the
  whole text if not. What changed is found by setting the text the
  server has beside the text as it is (`drift-lsp`'s `sync`), so it
  does not matter what made the edits. What is said before a server
  has answered its introduction is held, and sent in order once it
  has.
- **A server that dies is started again**, a little later each time,
  and shown again what it had been shown. One that dies too often in
  a short while is left dead and said once to have failed; one drift
  lets go of stays gone.
- **A server is named by its pack** (`[lsp]`, `docs/packs.md`), looked
  for in the project and then on the search path the shell gives, and
  started once for a folder however many documents it serves. One that
  is missing is named with its install command, or got by drift if
  its pack says how (`provide`), at a pinned version, into drift's own
  folder (`ServerSupply`, decided 2026-12-06 so that drift serves the
  usual languages as it comes).
- **What a server finds wrong stays on its text.** It is kept as
  ranges the buffer carries through every edit, as folds are, so a
  mark does not sit on the wrong word while the server thinks. What a
  server says of text that has since changed is not believed.
- **What a server says each name is** (semantic tokens) is kept the
  same way and painted over the grammar's colors. It is asked for
  again after each change, one asking at a time.
- **An edit may make, rename, and delete files**, and servers are
  told so (`resourceOperations`). Each is done in its place among the
  changes to text, as the server ordered them. What would be lost for
  good, a file deleted or one put over another, is asked about first,
  in the engine: `lsp.apply` does nothing without `"confirmed": true`
  and answers with the question. A document open on a file that is
  renamed, or in a folder that is, goes with it, text and unsaved
  changes and all, and its server is told one document closed and
  another opened.
- **A dead server's pipe cannot kill drift.** Writing to a pipe with no
  reader raises SIGPIPE, which ends a program that has not said
  otherwise; the app is Swift and had not. It is said of each server's
  pipe (`F_SETNOSIGPIPE`), and a test that puts the signal back to its
  default dies without it.
- The scripted server (`drift_lsp::fake`, run as `drift-fake-lsp`)
  answers what its script says, says what its script says to say, and
  writes down everything it is sent. The exit's "every supported
  request round trips" is `engine/crates/drift-kernel/tests/lsp.rs`
  against it.

As built, the editor's half:

- **A window shows a server the files of its folder.** A file opened
  inside the folder a window is on is shown to its language's server
  (`LanguageServers` in DriftCore, `EditorWindowController+Servers`).
  A file opened on its own gets none, and neither does a Quick Edit
  window: a server is started for a project, and a lone file's folder
  may be anything.
- **Servers are looked for where the shell would look.** An app
  started from Finder is given a search path with none of the user's
  tools on it, so drift asks the login shell for its own, once, off the
  main thread (`ShellPath`), tells the engine, and only then lets
  windows start servers. `languages.servers = false` starts none.
- **The index answers when the server does not.** Go to Definition
  asks the server and waits 0.6 seconds; if it says nothing, refuses,
  or has not answered by then, the index answers as it did before
  there was a server. Find References asks the server, and with
  nothing from it is the search for the whole name. Implementations,
  type definitions, and callers have no such second answer: with no
  server those commands are dimmed.
- **What is wrong is drawn under its text**, a wavy line for an error
  or a warning and dots for the rest, counted in the status line,
  stepped through, and listed for the whole folder.
- **A hover, a signature, and the completions are small windows by the
  caret.** A hover's Markdown is shown as plain text with its marks
  taken off (`HoverText`); drift has nothing that renders Markdown.
  Completions narrow in the editor as more is typed (what starts with
  it, then what holds its letters in order), and the server is asked
  again only when it said it held some back (`CompletionList`).
- **An edit that reaches a file that is not open asks first.** It is
  written to disk, where no window's undo reaches.
- **Answers are read through `JSONValue`**, whose objects are coded as
  dictionaries so that the session's snake-case key handling leaves a
  server's own keys alone.

### 7.7 Flow: source to sink (M9)

- **Graph:** functions and call sites as nodes and edges. An edge is
  resolved by LSP call hierarchy when a server supports it, otherwise by
  name from the symbol index. Every edge carries its confidence.
- **Catalogs:** each pack's `flow.toml` names sources (request
  parameters, environment, files, argv) and sinks (SQL execution, command
  execution, eval, file paths, outbound requests, template rendering) as
  tree-sitter queries and symbol patterns, per framework. Per-project
  overrides live in `.drift/flow.toml`. You can also mark any symbol as a
  source or sink from the editor.
- **Path search:** bounded search for the shortest few call paths from
  sources to sinks; each hop is a call site with file and line.
- **Flow view:** a stepper (source at the top, sink at the bottom, a code
  excerpt per hop, arrow keys walk the path and the editor follows), a
  graph canvas, and gutter marks in the editor. Paths export as Markdown
  and as SARIF code flows for reports.
- **Later, same viewer:** import CodeQL and Semgrep SARIF flows; then
  value tracking inside each function to drop hops the data cannot
  actually take, with a sanitizer catalog.
- This is reachability, not proof. The UI says how each hop was resolved.

As built so far, the engine's half ([flow.md](flow.md) is how to use
it):

- It is `engine/crates/drift-flow` and the kernel's `flow.*` commands.
  A look through a folder runs on a thread of its own and is asked how
  it is getting on (`flow.poll`), as a search is.
- **A catalog is a pack's `flow.toml`**: what a function and a call
  are in the language, as tree-sitter queries, and its sources and
  sinks, each found by a query, by names of things whose calls are its
  places (`*.execute`), or both. Python, JavaScript, Go, Rust, and
  Bash have one;
  TypeScript and TSX inherit JavaScript's, and languages that share a
  catalog are a family, whose functions call each other.
- **A folder's own rules are `.drift/flow.toml`**, read over the
  packs' each time: rules added, rules switched off by name, and names
  marked as sources or sinks (`flow.mark`).
- **Data moves three ways**: down a call to the function called, back
  up a call to the caller, and from a function to one written inside
  it. Nothing is followed inside a function, but order is kept to:
  what is written wholly before the data is there is not reached. A
  path goes back up before it goes down, never after, and by default
  once.
- **An edge is resolved by a language server, by import, or by
  name.** A call a server answered for (`flow.start` with `calls`, from
  `lsp.call_hierarchy`) reaches only what it named, trusted 0.95. A
  name a file imports, from a file in the folder, reaches only the
  function of that name there, trusted 0.9; one imported from outside
  the folder reaches nothing. Python and JavaScript catalogs say what
  an import is (`imports` in `flow.toml`). Every other edge is
  resolved by name, from the functions the catalogs' own queries
  find, not from the symbol index: a function of the name
  in the calling file is the one meant, and failing that each one
  there is, the hop saying "one of 3". More than four of a name and
  the call is not followed. Each hop carries how it was resolved and a
  trust from 0 to 1; a path's is its hops' multiplied.
- **What a look finds in a file is kept** for the look after it, by
  the file's text, and files are read several at a time: a look with
  nothing changed parses nothing. What a file's tree says is kept
  apart from the rules (`drift_flow::Scanned`), so a rule changed by
  its names is judged over it with nothing parsed. It is kept beyond
  the run as well, in a SQLite store under the user's caches
  (`flow.store`, `drift_flow::Lasting`, kernel `flow_store.rs`), known
  by text and never by place, shared by the apps, every folder, a look
  at a commit, and `drift check`. A script with no ending to its name
  is read by its first line.
- **The search is bounded**: eight hops, the three shortest paths from
  one source to one sink, five hundred paths, two hundred thousand
  steps. A look that stops at a bound says so.
- **Paths are written out** as a report in Markdown, and as SARIF
  2.1.0: a result for each path at its sink, the path as its code
  flow, a rule for each kind of sink. A test holds the SARIF to the
  standard's own schema.
- **`drift-syntax` runs a query that is not one of a pack's four**
  (`Language::pattern`, `Syntax::find`): what a catalog's queries are
  run by.

As built, in the editor (a Flow menu; `docs/keys.md` has each command):

- **Find Flows looks through the folder** and lists what it finds
  down the side, in the tree's place (`FlowPanelView`). The look runs
  in the engine; the window asks ten times a second how it is getting
  on, says so, and says what was found once, when it is done. A
  problem with the rules is said before the count. A folder that has
  been looked through is looked through again by itself a second
  after a file under it last changed or was saved (`FlowRefresh`).
- **The list is the stepper.** A path is a row: what it is called,
  and under that how long it is and how far to trust it. One path at
  a time is open, with its steps under it, source at the top and sink
  at the bottom: each says what it is and where, how it was worked
  out, and its line of code. The model has no AppKit in it
  (`FlowList`), and keeps the selection on its path when a look is
  made again.
- **Walking a path moves the editor, not the keyboard.** Next Step
  and Previous Step (F9, Shift+F9), and the arrows in the list, show
  each step's file with the caret on the step; Return on a step goes
  there for good.
- **The open path's lines are marked in the margin**: a dot in the
  color of what the step is, in whichever pane shows the file.
- **The graph is a window of its own** (`FlowCanvasView`, of the
  model `FlowGraph`): a box for each function a path goes through,
  the functions that hold a source along the top and each of the rest
  as far down as the shortest way to it. A layer is in the order of
  what reaches it, so that lines cross as little as may be. A call is
  a line, what is handed back a dashed one, a function written inside
  another a dotted one. Choosing a box goes to its function.
- **What was found is written out into a document**, in no file yet:
  a report in Markdown, or SARIF. Saving it is the person's to do,
  where they want it.
- **Mark as a Source and Mark as a Sink** take the name at the caret,
  write the folder's `.drift/flow.toml`, and look again if a look has
  been made. What Flow Looks For lists the rules in force.
- **When Did This Path Come In?** finds the commit that brought the
  path the list is on into the folder (`flow.origin`): the folder is
  read as commits back along the first parents have it, halving them,
  and the path is there if one of its shape is, the same rules and
  function names whatever the files. The commit, who made it, and the
  day are said in the status line, and the commit is shown. It is by
  calls, as the paths are ([flow.md](flow.md)).

As built, architecture rules ([flow.md](flow.md), "Architecture
rules"):

- **A folder says what it requires of its paths** in its
  `.drift/flow.toml`: `[[mark]]` says what places are for (a check of
  a login, an escape), found as sources and sinks are, and
  `[[require]]` that every path from some sources to some sinks
  passes a mark, or that there is none.
- **What breaks one is looked for as it is** (`drift_flow::check`):
  the search that finds paths, not taking a way out of a function
  that is written after a mark there begins. So a way that skips the
  check is found however many shorter ones pass it.
- **The engine checks off to one side** (`arch.start`, `arch.poll`,
  on the files a look kept), and marks what is broken at each path's
  sink in what is open, on a layer of its own: a warning's underline,
  and a problem by `drift` beside the language server's.
- **A window checks as it is typed in**, half a second after the
  typing stops, and on a save or a change to the folder
  (`EditorWindowController+Architecture`); a folder that requires
  nothing is not checked. Check Architecture Rules lists what is
  broken, and Mark as a Check... marks the name at the caret.
- **Later, the same check as a gate:** an agent's edit, sent over the
  socket, is checked before it is taken, and refused or flagged with
  the rule it would break. `arch.*` already answers a program outside
  drift; what is to come is the check of text that is not yet in a
  document, and the refusal.

### 7.8 Git and worktrees (M8)

- **Engine:** the git CLI, driven by our own layer (`status
  --porcelain=v2`, `cat-file --batch`, `worktree list --porcelain`,
  `apply --cached` for hunks). Hooks, signing, credentials, and config
  then behave exactly as in your terminal.
- **See the checkout:** status tree, gutter diff against the index, diff
  view with syntax color and intra-line changes, commit graph, blame,
  file history, reflog.
- **Manage the repo:** stage and unstage by hunk or line, commit and
  amend, branches, stash, fetch/pull/push, conflict view.
- **Worktrees:** one view of every worktree of the repo with branch,
  dirty state, ahead/behind, and last commit; create (new branch from a
  base, or an existing branch), open in a new window, remove, prune,
  lock. One window per worktree.
- **Guard rails:** destructive actions confirm first and say what is
  lost; push never uses raw `--force`, only `--force-with-lease`.

As built so far, the engine's half:

- It is `engine/crates/drift-git` (running git, and reading what it
  prints) and the kernel's `git.*` commands. git is found on the search
  path, or where `git.configure` says, and is never bundled.
- **Only what git prints for programs is read**: `status
  --porcelain=v2 -z`, `worktree list --porcelain -z`, `blame
  --porcelain`, `for-each-ref` and `log` told what to print, and
  `diff` as a patch. What git says to people is passed on as it is and
  never parsed. Every run is told there is no terminal to ask at and
  no editor to wait for.
- **Nothing waits on git.** A `git.*` command answers at once with a
  number; git runs on a thread of its own and what it said is an event
  (`git.poll`). What is asked of one repository is done in the order
  asked, one thing at a time; what goes to a remote has a line of its
  own. After anything that may have changed a repository, whoever
  listens is told so.
- **What cannot be undone is asked about first, by the engine.** A
  command that would lose work that is in no commit does nothing
  without `"confirmed": true`: it answers with a question that says
  what would be lost. Discarding changes, dropping a stash, taking one
  side of a conflict whole, and overwriting a remote's branch always
  ask. Deleting a branch asks if it has commits nothing else points
  at, and says how many. Removing a worktree asks if files in it have
  changes, and says how many. So a shell cannot forget to ask.
- **A push that overwrites is `--force-with-lease`**, and there is no
  way to ask for a bare force: a test runs a git that writes down what
  it is told and looks. The lease is as fresh as the last fetch. drift
  never fetches by itself; if it ever does, `--force-if-includes` has
  to come with that.
- **A hunk is staged with git's own patch for it** (`diff`, then
  `apply --cached`), and some lines of a hunk with that patch rewritten
  so that the lines not chosen are left as they are. Not `cat-file
  --batch`, which the plan named: a file's text is asked for with one
  `cat-file` at a time.
- **drift has a comparison of its own** (`changed`, `within`) for text
  that is in an editor and in no file: the fewest lines that differ
  (Myers' method), until there are more than a thousand, when
  everything from the first difference to the last is one change.
- **An open file is kept compared with the index** (`git.track`). The
  engine holds the index's text of the file and compares the document
  with it each time the text changes, on a thread of its own, with a
  copy of the text that is a pointer and not the text. What it found
  is on each line the shell is handed to draw (the ABI is 8), and is
  of the text as it was a moment ago: `git.lines` says whether that is
  the text as it is now. Comparing starts when events are asked for
  (`git.poll`), which also says whether any is still going on.
- **A changed line says what changed inside it.** In each run of a
  hunk's changes, the lines gone and the lines come are paired by how
  alike they are, and `within` marks the words of each pair that differ, in
  bytes of the line's text (`within` on each line `git.diff` gives).
  A line left over has no partner and nothing marked, nor has a pair
  with nothing in common: the whole line is the change.
- **A commit is shown** (`git.show`): itself, its whole message, and
  the files it changed against its first parent, by path; and
  `git.diff` with a commit gives what it did to one file, a rename
  followed when the old name is given. A name git would read as an
  option is refused before git is asked.
- **The graph** gives each commit a column. A line goes straight down
  to a commit's first parent, another parent takes the line already
  waiting for it or a free column, and lines waiting for the same
  commit meet at it.
- **A fetch, a pull, or a push says how far it has got and can be
  called off.** git is run with `--progress` and the lines of its
  meter (`Receiving objects:  45% (9/20)`) are the one thing it writes
  for people that is read; everything else it says is passed on.
  They are `progress` events in `git.poll`, at most one a phase every
  100 ms and always the last of each, before the answer. `git.cancel`
  calls off a request that is running or waiting its turn: git runs in
  a process group of its own, is asked to stop, and after two seconds
  told, so it leaves no lock behind, and the answer is `cancelled`.
- **A conflict is settled a block at a time** (`git.conflicts`,
  `git.resolve_region`): the blocks git marked in the file, with our
  side, the base when the style shows it, and theirs, read as bytes at
  the marker size the file's attributes give. Taking ours, theirs,
  both, or the base rewrites that block and nothing else, and the
  file is staged when no block is left. Taking one side asks first;
  taking both does not, since no line is lost. Each block has a key,
  made from its bytes and the line it starts on, and
  `git.resolve_region` is given it with the block's number: if the file
  has changed so that the number names another block, or the block is
  not what it was, nothing is done or asked and the answer says to
  read the conflicts again. A block that is not
  closed or is out of order is no block.
- **Tags** (`git.tags`, `git.tag_create`, `git.tag_delete`,
  `git.tag_push`): a tag is annotated when it has a message, deleting
  one asks first and names its commit, and a tag is pushed alone to
  the remote the branch follows, else `origin`.
- **Submodules** (`git.submodules`, `git.submodule_update`): each with
  its URL, the commit recorded, the one checked out, and whether it is
  not set up, up to date, moved, or changed; status says which entries
  are submodules and how. Updating one that moved or has changes asks
  first, and goes on the line to the remote, since it may clone.
  drift never changes what a person allows git to clone from.

As built so far, in the editor:

- `Git` (DriftCore) is the commands as the shell uses them, one for a
  session: asking gives back a number and calls a handler when the
  answer comes, and a timer takes answers in only while something
  asked is unanswered. A command that may have to be asked about
  answers `.ask` with the engine's question, having done nothing.
- **A window asks how its repository stands** when it is put on a
  folder, when something in the folder changes, when it comes to the
  front, and when it is told the repository was changed through this
  engine. One asking at a time: wanted again meanwhile, it is asked
  once more when the answer comes.
- **Where the checkout is** is at the end of the status line: the
  branch, how far it is ahead and behind, and how much has changed.
- **The changes panel** (`ChangesPanelView`) goes where the tree is:
  a line for a commit's message, where the checkout is, and the files
  in conflict, then staged, then not, by path. Its list is a model
  with no AppKit in it (`ChangesList`), whose selection stays on its
  file when the file moves from one part to another.
- **What git refuses is said in one line** (`Git.Failure.said`): the
  line git marks `fatal:` or `error:`, or failing that the last thing
  it said, never its advice.
- **Discarding asks in an alert** whose first button, the one Return
  presses, is Cancel.
- **Changed lines are marked in the margin**: a bar beside a new or a
  changed line, down every row it takes, and a short stroke across the
  top of a line that lines are gone from above. A window has each file
  it opens compared, and again whenever git says how the repository
  stands, since the index may have moved. It tells git when a file's
  text changes, and not when only the caret moves.
- **The change at the caret is the run of lines marked there**, not
  git's hunk, which joins changes that are near each other.
  `FileDiff.change(at:)` finds the run's lines in the hunk, and they
  are staged or discarded by line. git works on the file on disk, so
  a file with unsaved text is saved first, once that has been asked
  (Git.Question, put as the engine's are); declined, nothing is done.
  So is a whole file open with unsaved text that is staged or
  discarded.
- **Files git writes are read again** if they are open and have
  nothing unsaved in them; one with unsaved text is left as it is.
- **A command that has choices lists them.** Switch Branch, Delete
  Branch, the three that bring back or drop a stash, Show Log, Show
  File History, and Show Reflog ask git and put what it answers up as
  a list in the palette; choosing a row does it. With nothing to
  choose from, a line says so and no list is put up. New Branch asks
  for a name the way Rename Symbol does.
- **What was done is said in the status line** ("Switched to topic"),
  and what git refused in git's words. Whatever asks first in the
  engine is put to the person in the alert that discarding uses.
- **Push sends a branch to the one it follows.** A branch that follows
  none is pushed to one of its name on the remote and follows that. A
  branch that follows one of another name is git's to refuse, and it
  does. Push, Overwriting is a command of its own, and asks first.
- **Blame is of the text in the window**, saved or not: of one line,
  the line the caret is on, said in the status line; or of the whole
  file, in a window of its own (Blame File), each line beside who last
  changed it. The lines one commit last changed that are next to each
  other are a run, named at its top with the commit, who made it, and
  the day, and its first line under that (`BlameSheet`).
- **A file's changes are shown in a window beside the editor's**
  (Show File Changes, or the right arrow in the list of changes): what
  is staged, then what is not, a hunk at a time, each line with its
  numbers on both sides and what changed inside it drawn stronger
  (`DiffSheet`). A hunk is staged, unstaged, or discarded from there,
  by its buttons or the keyboard; a file git does not know is staged
  or discarded whole. What it shows is read again whenever the
  repository changes, and the selection stays near where it was.
- **The log is drawn** (Show History): every branch, a row to a
  commit, with the graph's lines beside it, one color to a column
  (`GraphRow.strokes`). Choosing a commit shows its whole message and
  its files under the log, and a file opens in the diff view as what
  the commit did. Choosing a commit from Show Log or Show File History
  shows it there too; a file's history is shown without the graph,
  whose lines would wait for commits that are left out.
- **When a commit was made is said as a day**, `2026-01-02`, where the
  person is (`Git.day`).
- **A side of a conflict can be taken only while a file is in
  conflict**: the two commands are off otherwise.
- **Worktrees are lists too.** Show Worktrees lists every worktree,
  the repository's own folder first and the rest by name: what is
  checked out in each, how much has changed there, how far it is ahead
  and behind, whether it is locked or its folder is gone, and its last
  commit. Choosing one asks the app to open its folder, and the app
  has one window to a folder, so there is one window to a worktree.
- **A new worktree goes beside the repository's own folder**, in a
  folder named for both (`drift-fix-it` beside `drift`): New Worktree
  asks for a branch, makes it where the window's checkout is, or
  checks it out if there is one already, and opens it. Whatever the
  branch is called, the folder is one folder and beside the
  repository (`Git.worktreePlace`). Each answer has a second row that
  chooses: where a new branch starts (any branch, here or on a
  remote), then whether the folder goes there or somewhere chosen in
  a panel.
- **A window on a worktree that is removed closes**, when it sees its
  folder change, or comes to the front: one window to
  a worktree, and its worktree is gone. A window on the main checkout
  would be a second window on that folder, so it is not moved there.
  One with unsaved text stays, says its folder is gone, and closes
  once that text is saved elsewhere.
- **Remove, Lock, and Unlock Worktree list what they can act on**: not
  the repository's own folder, and not, for removing, the window's
  own. Lock asks why, and nothing need be said. Prune Worktrees
  forgets those whose folders are gone.
- **A command that asks for words** (New Branch, Rename Branch, the
  stash commands, New Worktree, Lock Worktree) puts up one row saying
  what would be done with what is typed (`askForWords`).
- **A window watches the repository's own files** (`HEAD`, the index,
  refs) where its folder does not hold them: on a folder inside a
  repository, or on a worktree, whose are elsewhere
  (`Git.repositoryFolders`, from `.git` and `commondir`).
- **git can be turned off** (`git.enabled`): every window forgets what
  it showed of its repository and asks git nothing, and the engine
  lets go of each open file's index text (`git.untrack`).
- **A function's history is shown a version at a time** (Show
  Function History, `git.history`): the function the caret is in, as
  each commit that changed it left it, in a window beside the editor
  with a slider across its top, the oldest at its left
  (`FunctionHistory`, `FunctionHistoryPane`). git follows the lines
  (`log -L`) through a file's new names; where a commit wrote them all
  at once and took the same lines out of another file, or from
  elsewhere in the same one, the history goes on from there, and the
  version says where it was moved from. That one step is a guess: the
  first line the same and at least half the rest. Text in no commit is
  the newest version. Each version is colored as the editor colors the
  language of the file it was in then, parsed as a text of its own
  (`FunctionHistory.color`), in the look's colors and font.
- **A row of a list is one line** (`PaletteRow`). A title too long for
  its row is cut at its end with a mark; with something said beside
  it, the title has what it needs up to six tenths of the row.
- **The status line is fitted to its room** (`StatusLine`). When it is
  too long, what was just said is cut at its end, and where the caret
  and the checkout are stay. Before this the field cut the line's
  start, which is where a message says what it is about.

### 7.9 Quick Look and Quick Edit (M6)

Revised after spike 1 ([report](spikes/quick-look.md)).

- A Quick Look preview extension draws the space-bar preview with the
  same highlighter and renderer as the editor. It works self-signed.
- macOS does not support editing inside the preview: the extension is
  sandboxed with read-only access to the file. So the preview hands off
  to **Quick Edit**, a small glass window on the same file. Cmd+S saves,
  Esc closes, Cmd+Return opens the file's project in the full IDE.
- **Hand-off.** The sandbox will not let the preview open the app. The
  Edit button posts a notification instead, and a running drift had its
  window up 6 to 10 ms later. So drift needs to be running: either a
  small always-on agent (a login item) or the user starts drift first.
- **Keyboard.** The preview does not receive key presses; Finder keeps
  them. The keyboard route is Finder's own Open: single files opened from
  Finder land in Quick Edit, so with drift as the default app for a type,
  the panel's "Open with" does the hand-off. Not yet verified.
- **Types.** macOS matches the extension's type list exactly, so the list
  is generated from the language packs, which also declare types macOS
  lacks (`.rs`, `.go`). macOS keeps plain text and HTML for itself.
- **Two choices to make.** `.ts` is typed as video by macOS; drift can
  claim it, and then also gets real `.ts` videos. Files with no extension
  (Dockerfile, Makefile) can be claimed only by claiming every untyped
  file, text or binary.
- **Dev builds leave the extension out.** macOS registers an app's
  extension as soon as the app runs. Until M6 only `make register` builds
  and registers it.
- If Quick Edit without a click or a second key matters more than staying
  inside what macOS sanctions, the fallback is still an opt-in mode where
  drift takes Space in Finder directly (needs Accessibility permission).

As built (M6), and what was decided on the way:

- **The preview is the editor's view, read-only** (`FilePreviewView`
  in DriftUI, inside the extension): the same engine, packs, and
  renderer, so it scrolls, selects, copies, and folds. It reads the
  first 4 MB of a file and says when there is more, and shows nothing
  of a file that is not text.
- **The extension carries its own packs and grammars.** Its sandbox
  lets it read its own bundle and not the app it is inside: from in
  there the app's Resources can be seen and not read (tried). So
  `Scripts/bundle.sh` copies them into the extension, 13 MB of them.
- **The engine is handed the text, not the file.** The extension
  reads the one file its sandbox allows and tells the engine what
  file the text is like, for its language (`doc.new` with `like`).
- **Types come from the packs** (`[types]` in a `language.toml`): the
  list Quick Look goes by, the types the app declares because macOS
  lacks them, and what the app opens are all built into the bundle
  from them. The two choices above are made the careful way and are
  yours to change in a pack: `.ts` is not claimed, and files with no
  type are not claimed.
- **No agent.** The preview asks whether drift is running (a
  notification, answered by one) and shows its Edit button only if
  it is. When it is not, the way in is the panel's own Open With,
  which starts drift: the installed app says which files it opens,
  as an alternate, so it is offered there and is nobody's default
  until they choose it.
- **A file opened from Finder lands in Quick Edit**, unless a window
  is on its folder, in which case it is a tab there. `drift file` is
  still a tab of the window in front: the launcher sends
  `drift://open`, which is how the app tells the two apart.
- **Quick Edit is an editor window made small**, kept out of the
  session. Escape closes it, asking first about changes; Open in Full
  Window (Cmd+Return) makes it a window of the IDE on the file's
  project, with what was typed still there.
- **Which builds carry it.** `make app`, `make debug`, and `make
  check` build without the extension and without the list of what
  the app opens, so running them changes nothing on this Mac. `make
  install` and `make release` build with both; `make register` does
  for a debug build, and `make unregister` undoes it.
- **The hand-off is still a notification**, which any local process
  can send and hear: one can ask drift to open a file that exists,
  and one can see the path of a file being handed over. A private
  channel needs a service macOS knows by name, which is the agent
  this milestone decided against. Not done.

### 7.10 Updates (M2)

How to cut a release is in [releasing.md](releasing.md).

- `make release` builds, signs the bundle, zips it, signs the zip with an
  Ed25519 key you hold (Keychain, never the repo), and writes the
  manifest that announces it, all into `dist/`. `make publish` puts it
  on GitHub Releases, and asks first. `make release-key` makes the key,
  once.
- The app asks for the latest release on launch and then as often as
  `updates.interval_minutes` says (hourly without it)
  (`updates.check` in config.toml turns that off). When there is a
  newer version the status line of every window says **New version
  <version> available**; pressing it installs it and relaunches.
  drift > Check for Updates asks at once, and shows the release notes
  and Install and Relaunch.
- Install: download, verify the Ed25519 signature against the public key
  the app carries, unpack beside the app, verify the bundle's code
  signature and that it is drift at the version the feed said, then
  `drift-updater` waits for exit, swaps the bundle, relaunches, and the
  session comes back. If the new version fails to start, it puts the
  old one back.
- The feed is `github:brettbergin/drift`: GitHub's API for the latest
  release, whose assets are the zip and `drift.json`. That is the way
  that also works for a private repo, with a token in the Keychain. The
  token goes to `api.github.com` only and is dropped when GitHub sends
  a download on to its storage; an update never leaves https.
- The feed and the public key are stamped into a release build's
  Info.plist by `Scripts/bundle.sh`, under the bundle's signature, as
  Sparkle does it. (The plan said "compiled in". This is as hard to
  change in an installed app, and it lets the update tests build an
  app that trusts a key of their own without a test-only code path.)
  A debug build carries neither and never updates, and neither does a
  release built before there is a key.
- The swap cannot be interrupted halfway: the two bundles change places
  in one step (`renamex_np` with `RENAME_SWAP`), so the installed path
  always holds a whole app, the old one or the new. What a crash or a
  quit that was called off can leave is a scratch folder beside the
  app; drift removes those at launch once they are ten minutes old.
- Spike 3 ([report](spikes/update.md)) proved the flow. Its seven round
  trips are now `make check-update`, run against release builds that
  update the way the button does.

## 8. Performance budgets

Targets on this Mac (Apple Silicon). M0 measures what is achievable; from
M1 on they are benchmarks that fail `make check` when they regress.

| Operation                                        | Target             |
|--------------------------------------------------|--------------------|
| Launch to a usable window                        | 150 ms             |
| Keystroke to pixels                              | 8 ms (one 120 Hz frame) |
| Scrolling a 100k-line file                       | no dropped frames  |
| Open a 1 GB file, first paint                    | 1 s                |
| Reparse and recolor after an edit                | 2 ms typical       |
| Fuzzy file finder over 500k paths, per keystroke | 16 ms              |
| Global literal search, first results             | 50 ms              |
| Global search over a 1 GB checkout, complete     | 1 s                |
| Quick Look preview, file up to 1 MB              | 100 ms             |
| First page of the log, 100k commits              | 1 s                |
| Git status refresh                               | never blocks typing |

What has been measured, on an M5 Max at 120 Hz. M0's figures came from a
throwaway spike; M1's are the real editor, through the full input path
(`make bench`). There is no highlighting yet, so these are floors.

| Operation                             | M0 spike      | M1 editor              |
|---------------------------------------|---------------|------------------------|
| Launch to a usable window             | about 110 ms  | not re-measured        |
| Keystroke to drawn, p99               | 1.6 ms        | 1.8 ms                 |
| Scrolling, draw time per frame, p99   | 1.3 ms        | 1.0 ms                 |
| Jump anywhere, draw time, p99         | 9.0 ms        | 7.1 ms                 |
| Open a 5 MB file                      | -             | 5.5 ms                 |
| Open a 1 GB file, first frame         | 55 ms         | 610 ms                 |
| Quick Look hand-off to a window       | 6 to 10 ms    | not re-measured        |

The 1 GB figure got worse on purpose: the spike mapped the file and drew
from the mapping; the editor reads it into the rope, which is what makes
it editable. It was 930 ms at first, with nothing to spare under the 1 s
budget. It is 610 ms since the load stopped copying the text a second
time and looking at every byte for line endings; what is left is mostly
building the rope (about 350 ms), a million small pieces of it.

`make bench` runs twice, the second time with soft wrap on in a window
narrow enough that most lines of its file take two rows or more, and
holds both runs to the same limits. Wrapped, in its first two runs, at
p99: keystroke to drawn 1.5 and 1.6 ms, scrolling 0.4 and 1.2 ms a
frame, a jump anywhere 2.0 and 2.1 ms.

`make bench` also holds the file finder to its limit, over 500,000
made-up paths shaped like a large checkout's: a key takes 4 to 5 ms at
the median and 6 to 7 ms at worst, against 16. It reads each path once
and splits the list across threads; one thread and a table for each
path took 36 and 129 ms.

And the search of a folder to its two limits, over a made-up checkout
of 16,000 files and 1.05 GB that the first run writes under
`build/bench/search`: the first results come in 4 to 5 ms, against 50,
and all of it is searched in about 90 ms, against a second. That is
with the files in the system's cache, which after the first search of
a folder they are; a cold disk is not measured.

And the index of what a folder defines to four limits, over a made-up
checkout of 20,000 source files in six languages, 85 MB and 960,000
definitions, that the first run writes under `build/bench/symbols`:
the whole folder is read, from nothing, in 1.1 to 1.4 s, against 6;
read again with nothing changed in about 240 ms, against 1.5 s; a
name's definitions are found in 4 to 6 ms, against 100; and a key in
Go to Symbol in Folder takes 170 to 190 ms at the median, against 750.
That last is slow: every name is put in order again at each key. With
the machine busy (a load of 44) the median key took 295 ms and the
worst 635.

And the space-bar preview to its limit, on the first megabyte of the
same source file: read, its view made, and its first frame drawn. In
the app, which is where `make bench` can run it, the first preview in
a process takes 37 ms, with a grammar and its queries to load, and
each one after about 10 ms, against 100. In the extension itself, in
its sandbox, a debug build: 72 ms for the first file a fresh process
was shown (Rust, 2.6 KB), 26 and 30 ms for the next two languages, and
50 ms for the megabyte of Python in a fresh process. Those four are
single runs, read from the extension's own lines in the system log.

## 9. Milestones

Each milestone is delivered as small pull requests. Exit criteria are
behaviors, written as tests before the code (section 10).

**M0 - Skeleton and three spikes.** Done 2026-11-29; see section 1 and
[spikes/](spikes/). What it set out to do:
Install Rust. Cargo workspace, Package.swift, Makefile, bundle script,
AGENTS.md, CI file. Then:
1. *Quick Look spike:* an extension assembled by script and signed
   ad hoc; a table of which file types preview (py, rs, go, ts, tsx,
   json, yaml, toml, md, txt, sh, swift, Dockerfile, no extension);
   whether the extension can hand off to the app, and how fast.
2. *Render spike:* Rust-fed CoreText view scrolling a 100k-line source
   file and a 1 GB log; keystroke-to-pixel timing; CoreText or Metal.
3. *Update spike:* version 0.0.1 replaces itself with 0.0.2 from a local
   release feed, with signature check and rollback.
Exit: `make run` opens a glass window showing text from Rust; three
reports with numbers in `docs/spikes/`; this plan updated with results.

**M1 - Editor core and the rice.** Section 7.1 and 7.2. In progress.

Done, each with tests written first:
- `drift-rope`, `drift-buffer` (cursors, every editing command, undo
  tree, files in UTF-8/UTF-16/Latin-1 with either line ending, atomic
  save), `drift-kernel` (documents, named commands, viewport), the C ABI
  (at version 3 since long lines came in slices).
- The editor view: CoreText drawing, carets and selections, input
  methods through NSTextInputClient, the standard key bindings, the
  mouse, following the caret.
- Windows: open, save, save as, revert, unsaved-changes and
  changed-on-disk prompts, a status line, a command palette built from
  the menus, go to line.
- The look from the Ghostty config: font, size, line height, padding,
  opacity, both color schemes, selection colors; glass; the palette
  springs in.
- Session restore, the `drift` launcher, `make install`.
- The spike code is gone and its benchmark is a `make check` gate on the
  real editor.
- Splits: per-view cursors in the engine (`view.open`, `view.close`,
  `view.state`), a pane layout you split, close, resize, equalize, and
  zoom, focus by direction, panes that follow each other's edits, the
  fade and divider from the Ghostty config, and splits in the saved
  session.

- `drift --wait file`, so git can use drift as its editor
  (`git config --global core.editor "drift --wait"`). The launcher runs
  a helper in the app, `drift-wait`, which asks the app to open the file
  (`drift://wait?path=...&token=...`) and returns when the app announces
  that the window has closed. A window opened this way is not part of
  the saved session, and a drift started only for it leaves the saved
  session as it was.

- A scroll bar in each pane, and the cursor in Ghostty's `cursor-style`
  (bar, block, underline, hollow block).
- The Ghostty config is read again the moment it is saved: drift
  watches the folders of every file the config was read from.

- The keymap. Every menu item is a command with a name
  (`pane.split_right`), the menus are built from that list, and
  `~/.config/drift/keys.toml` gives any command any key; saving the
  file rebinds at once. [keys.md](keys.md) lists the commands. The file
  is read by drift's own reader for the part of TOML it uses.

- Soft wrap (section 7.1): rows in each pane for its own width, clicks
  and selections on them, Up, Down, Page Up, Page Down, and the start
  and end of a line by row for every cursor, scrolling through them,
  and the window's switch in the saved session. For it the engine
  gained `cursor.list` and `cursor.set_all`. Add Cursor Above and
  Below, deleting to the start or end of a line (`edit.delete_to`), and
  the scroll bar's thumb (`drift_row_estimate`) go by rows too. The
  estimate counts a wide character as one column and does not keep
  words whole, so the thumb is close, not exact; its two ends are
  exact.

- `~/.config/drift/config.toml`, drift's own settings, read the way
  the keys file is and applied the moment it is saved.
  [config.md](config.md) lists them, and a test holds that list to the
  code. The first is `editor.soft_wrap`: whether a window you open
  wraps. Changing it switches the windows that are open too; a window's
  own switch still changes that window alone, and a window from the
  saved session comes back as it was.

- A document that was never saved comes back with the session. Its
  text is kept in a draft beside the session file
  (`~/Library/Application Support/drift/drafts/`), written when the
  text changes and at most twice a second, so quitting does not ask
  about it and a crash costs half a second of typing at most. It comes
  back unsaved, in its window as it was. Closing such a window still
  asks, and so does quitting with unsaved changes to a file: those are
  not kept this way. The draft goes when the document is saved to a
  file or its window is closed. For this the engine's `doc.new` takes
  text, which counts as unsaved and is not a change undo takes back.
  What does not come back is the undo history. The whole text is
  written each time, through the command channel, which is right for
  notes and would be slow for an untitled document of many megabytes.

- Long lines, whole. A line over 16 KB used to be cut there when
  drawn: the rest of a minified file or a long log record could not be
  seen or clicked in. Shaping megabytes to draw a screen of them is
  still not something to do each frame, so such a line is not handed
  over with the viewport: the shell asks for it in slices
  (`drift_line_slice`), a screen's worth at a time, and lays them on a
  grid of the font's character width. Nothing measures the megabytes
  before a slice; where it goes is its column times that width. In a
  wrapped pane the line's rows are an even number of columns each, cut
  wherever the column falls, not at words. Text that is wider than its
  cells (ideographs, a fallback font) is narrowed to fit them, so that
  slices never run into each other and a click still finds the
  character drawn there. Lines up to 16 KB are drawn as they always
  were. Measured on a single line of 50 MB: opened in 24 ms, a key
  typed at column 26,000,000 drawn in 2.5 ms at p99 (1.7 ms wrapped),
  and its hundreds of thousands of wrapped rows scrolled through at
  0.7 ms a frame.

- The system log. M0 found that nothing drift logged could be read
  back, and left the cause open. The lines do arrive; they were written
  in ways that hide them. The log shows `<private>` in place of any
  text it was not told is public, so a search for the text finds
  nothing; it shows info lines only when asked and does not keep debug
  lines; and the app's process is `Drift`, not `drift`. Now drift
  reports through one place, `DriftLog`: each start, and what goes
  wrong (a mistake in `keys.toml`, `config.toml` or the Ghostty config,
  a session that could not be saved, a command the engine refused), to
  the system log under the subsystem `com.brettbergin.drift` and to
  standard error as before. `make logs` reads it, and a test writes a
  line and reads it back. Every line is public, so nothing from a
  document goes in one. Not checked: a line from inside the Quick Look
  extension, which has nothing to report yet and would have to be
  registered on this Mac to try.

Still owed before M1 is finished:
- **An input method tried for real.** Composition is tested by making
  the calls an input method makes, not by typing with one, and that is
  still so. The system only composes for the app in front, from real
  keys: sent to a drift in the background, Option+E then E arrives
  already composed (a key with no text, then an "e" with an acute to
  insert), and in a test process a made-up Option+E marks nothing. So
  it takes the screen, or you. In a running drift: press Option+E then
  E (an accent should show underlined, then become the letter); hold E
  and pick an accent; press Control+Cmd+Space and pick an emoji; and
  type with a Japanese or Chinese input method if you use one (this
  Mac has none enabled). One thing was put right meanwhile: an input
  method that asks where its text is drawn is told where that text
  starts, not where the caret has got to, which is where it hangs its
  candidates.
- **Large files:** what is left of opening one behind its window (see
  Done, below). A session that comes back with a large file puts its
  caret and scroll back before the file is read, so a place past the
  first lines (the first 256 KB) is lost: it should wait for the whole
  text. A file with CR LF endings, a byte order mark, or bytes that are
  not UTF-8 is still read in one piece, so its bar stays empty until it
  is done, and it is in memory twice while it is decoded. A load that
  fails leaves the first lines, read-only, and says why in the status
  line once; nothing offers to try again but Reload. Until the file is
  read, search in the file, the outline, git's marks, and a language
  server see only the first lines. And none of this has been looked at
  in the running app: the tests drive the window, not the screen.

Done since, each with tests written first (the window's tests could
only fail to build before there was anything to call; the engine's
failed as tests):
- **A large file's window is up before the file is read.** `doc.open`
  on a file of 32 MB or more (`LOAD_BEHIND_BYTES`; size is the only
  thing that decides) answers at once with the file's first lines in a
  document that cannot be changed or saved (`loading` in its info), and
  the rest is read on a thread of its own (`file::Loading`).
  `doc.loading` says how far that has got and is the one place the
  whole text is taken in, so the text never changes under the shell
  unasked; every view's cursors stay where they were, and closing the
  document calls the load off. The window asks every 50 ms, draws a
  2-point bar along the top of each pane on the file and says "Loading
  name 43%" in the status line, takes no typing, deleting, pasting, or
  undoing meanwhile (the engine refuses too, and refuses a save, which
  would write the first lines over the file), and stays scrolled where
  it was when the text arrives. A smaller file opens whole, as before.
  No new C ABI: it is a command, `doc.loading`, which the shell's list
  has. The reading itself: a plain UTF-8 file (no byte order mark, no
  carriage returns) goes straight into the rope on up to eight threads,
  a megabyte at a time, checked as it is built, and is in memory once;
  `make bench` holds 1 GB to 600 ms (`drift-buffer --example
  load-budget`). On this Mac, with the file in the system's cache and the machine
  busy: a 1 GB load takes 71 to 79 ms (limit 600); a 667 MB file's
  `doc.open` answers in 1.2 ms with 2,596 lines where reading it first
  takes 36 ms, and the whole 6.49 million lines are in at 68 ms.

Exit: you can edit real files all day in drift: open, type (including
IME), multi-cursor, undo, save, splits, palette, session restore, and it
looks like your Ghostty. Budgets for launch, typing, and scrolling pass.

**M2 - Releases and the Update button.** Section 7.10. Built; the exit
is met against a local feed and waits on a real release.
Exit: a tagged release appears as an Update button in the running app
and installs itself; a deliberately broken release rolls back. Every
later milestone reaches you through this button.

Done, each with tests written first: the feed (a manifest's address or
a GitHub repository), the client for both, the rule for redirects, the
daily schedule and its record, the model behind the button, staging,
the cleanup of what an unfinished update leaves, the notice a window
shows, the button, `updates.check`, and Check for Updates. The spike's
command-line flags and its code are gone.

Done since, with tests written first: **how much of the download has
come**. The transport says how many bytes have come of how many, the
model takes that in the order it was said and tells the window once a
percent, and the button counts it ("Installing 0.2.0... 42%") over a
bar two points thick, as wide as its words, that is as full. A
download whose length the server did not give has no percent, and a
bar with a piece going from end to end (still, in the middle, when
the Mac is set to reduce motion). The tests answer from a table and
from a file; nothing in them is downloaded or installed.

Still owed, and all of it is yours to do or to say:
- **A release key** (`make release-key`) and **a first release**
  (`make release`, `make publish`). Until then no build made the
  usual way asks for updates. The button has been pressed for real
  once, in a test build looking at a feed that is a file: it showed
  the notes, installed 0.0.2 over 0.0.1, and drift came back as 0.0.2
  with its window.
- **A token on each Mac that updates.** The repository is on GitHub
  and private (2026-12-01, question 2 in section 12), so drift reads
  its releases with a token you put in the keychain
  ([releasing.md](releasing.md)). That has only met a scripted server.
- **Not tried:** a download over https, GitHub's own answers, a token,
  Gatekeeper's quarantine on a downloaded build, another Mac.
- **Not built:** skipping a version. The sheet the button opens while
  an update installs says only that it is installing: the bar and the
  percent are on the button.
- **Not looked at in the running app:** the bar. Its place, size, and
  fill are held by tests; that it reads well under the button's words
  has not been seen.

**M3 - Syntax.** Section 7.3, with packs for Python, TypeScript, TSX,
JavaScript, JSON, YAML, TOML, Markdown, Bash, Swift, Rust, Go, HTML, CSS,
Dockerfile, C, Make. Built; the exit is met.
Exit: every pack has a highlight snapshot test; an unknown file type
still gets generic color; adding a pack touches only `packs/`.

Done, each with tests written first:
- Packs: the seventeen languages above, each a folder of data held to a
  sample by a list of what a person would say its pieces are and by a
  snapshot of every color. Languages inside languages (a code block in
  Markdown, a script in HTML) are colored in place.
- Detection by file name, extension, `#!` line, modeline, and first
  line; View > Set Language... overrides it for a document.
- Colors from the Ghostty theme, twenty roles, any of them changed in
  `~/.config/drift/theme.toml` ([theme.md](theme.md)). Text no pack
  knows gets strings, numbers, comments, and brackets.
- Parsing that does not hold up typing (section 7.3).
- Toggle Comment, a Return that indents after what opens a block,
  Expand and Shrink Selection by what the tree sees.
- The outline, from each pack's tags query: Go > Go to Symbol...
  (Cmd+Shift+O) lists what the file defines and goes to it.
- Bracket matching: the pair by the caret is picked out, and Go to
  Matching Bracket (Cmd+Shift+\) jumps between them. A viewport's
  lines carry marks for this (ABI 5), which search will use too.
- Folding, done after M5: View > Fold (Cmd+Option+[) puts away what
  the caret is in, under the line it starts on, and Unfold
  (Cmd+Option+]) brings it back; Fold All and Unfold All; a mark in
  the margin, shown while the pointer is there and always for a line
  with something folded under it, and dots after such a line, both of
  which take clicks. A fold belongs to a pane, follows its text
  through every edit and undo, is stepped over by the cursors, and is
  opened by a caret that lands inside it (a find, a click, Go to
  Line). The engine keeps folds by view and its viewport leaves the
  folded lines out, each line saying which it is (ABI 6); the view
  places, draws, and scrolls by rows of the lines in view.
- What folds is not what this plan first said. A node that starts on
  a line and ends on a later one is as often a list of siblings as a
  thing with a heading (Python's block, YAML's mapping start where
  their first child does), and no rule about the tree tells the two
  apart for every grammar. So any text folds by indentation: a line
  folds what is indented under it, and a closing brace on a line of
  its own stays in view. Where indentation says nothing, a pack names
  what folds in `queries/folds.scm`: a Markdown section, a TOML table.
- Folds in the session: each pane's, and each tab's that no pane
  shows, are kept as the lines they were under and folded again when
  the window comes back. A line past the end of the file, or one that
  no longer starts anything, is passed over.
- Fold on what is folded already folds what is around it, so that
  pressing it again and again folds further and further out; on what
  nothing is around, it does nothing.
- `locals` queries are read: a use of a name declared in a scope it
  is in is colored as the declaration is, so a parameter's uses are
  the parameter's color whatever the name looks like (`MAX_SIZE` as a
  parameter is not a constant), and the same name outside is not.
  Python, JavaScript, TypeScript, TSX, and Rust have one; Python's and
  Rust's are drift's own, their grammars having none. Only what is in
  some scope, within 16 KB above what is on screen, is looked at.
- A parameter has a role of its own, the twentieth: what a pack
  captures as `variable.parameter` and what a language server calls a
  `parameter` are it (one a server says is not to be changed is still
  a constant). It is a variable's color, slanted: in the font's italic
  if it has one, and otherwise in the font leaned over, each character
  as wide as it was. `theme.toml` gives it a color of its own under
  `[syntax]`, and says which roles slant under `[italic]`. The packs'
  snapshots changed where a parameter is declared or used, and
  nowhere else; each was read.
- Code in a hover or in a completion's notes is slanted as the editor
  slants it: whatever role the theme slants, a parameter unless
  `[italic]` says otherwise, is in the same slant of the panel's code
  font, and still its color.

Still owed:
- **Folds are kept only as the outermost ones.** Folds inside a fold
  are not in the session, so unfolding one that came back shows what
  is in it unfolded. A file read again from disk keeps its folds in
  the engine, each under the line it was folded under if that line is
  still there (the nearest, of several the same); a fold whose first
  line is gone or was blank is not folded again.
- **Not tried:** a grammar that needs a C++ scanner (none of the
  seventeen does), and the grammars on Linux, where CI builds them.

**M4 - Workspace and project detection.** Section 7.4. Built; the exit
is met.
Exit: for a fixture repo of each kind (uv Python, npm TypeScript, Swift
package, Go module, Cargo workspace, mixed monorepo) the profile matches
the expected one, and the palette offers that project's tasks.

Done, each with tests written first unless its commit says otherwise:
- Tabs, which M1 owed: a window has a tab for each document open in
  it, each pane shows one of them, and two panes can show two. A pane
  keeps its place in every document it has shown. Close closes the
  pane when the window is split and the tab otherwise; New Tab, Close
  Tab, Show Next and Previous Tab. A file opened from Finder or `drift
  file` is a tab of the window in front, or of the window whose folder
  it is in.
- A window on a folder (`drift folder`, or Open): the folder's tree
  down the side, read a folder at a time, with what git ignores drawn
  fainter; Sidebar (Cmd+B) puts it away. The tree follows the tab that
  is showing and the keys move through it. A change on disk shows by
  itself (FSEvents).
- Go to File (Cmd+P): every file git would not leave out, found by
  typing some of its path. Section 8 has its numbers.
- The project profile, from six kinds of fixture: the title bar says
  what the folder is ("proj - Python (uv, FastAPI), Make"), and
  Project > Run Task (Cmd+Shift+B) lists what its projects can run. A
  task runs through your login shell in its project's folder, and
  what it prints goes in a tab of its own, which is not a document:
  it is not asked about, kept, or restored.
- Open Recent (Control+R), and the session: a window comes back on
  its folder with its tabs, the tab each pane showed, and every
  document that was never saved.
- A tab that no pane shows comes back with its caret, its scroll, and
  its folds where they were, when it is next shown.
- The side's edge drags, to make it wider or narrower (120 to 600
  points at the usual size, and bigger with the text as the usual
  width is), and the session keeps which folders were open in the
  tree and how wide it was dragged to. A folder that has gone since
  is left closed, and a width from outside is brought within bounds.
  Each panel that takes the tree's place (search, changes, flows, a
  feature's) drags the same way and keeps a width of its own, in the
  session as `panelWidths`. The edge draws a thin line while the
  pointer is on it or it is being dragged, so there is something to
  aim at, and a press on it never moves the window.
- Dragging tabs. A tab dragged along its bar goes in the gap it is
  let go at (`TabOrder` does the counting). Let go of over another
  drift window's tab bar, where its bar would be while it has one tab,
  or its title bar, it moves there: the same document, with its
  unsaved text, its cursors and scroll, and a task still running in
  it. A window left with no tab closes, as Close Tab on the last one
  does, asking nothing.
- A tab to a window of its own. Let go of anywhere else (the
  desktop, the text of a window, its own included) a dragged tab
  becomes a window: as big as the one it left, with its title bar
  under the pointer, moved in as far as it takes to be on the screen
  it was let go on (`tornOffFrame`). Move Tab to New Window
  (`tab.to_new_window`) does the same for the tab that is showing,
  and puts the window where a new one goes. The window is on the same
  folder, and the tab is the same document: its unsaved text, its
  undo, its cursors and scroll, a task still running in it. It is a
  window like any other, made by the app through `newWindow`, so the
  session keeps it. A window's only tab taken out is the window
  moved, and the command is off while there is one tab.
- Typing to a task. While a task runs, what is typed in its tab shows
  at the end, after what it printed, and Return sends the line to its
  input; Control-C interrupts it and Control-D ends its input
  (docs/keys.md). Its colors are shown: the SGR escapes it prints
  (the sixteen colors, the 256, true color, bold, underline) are read
  by `TerminalText` and drawn in the theme's own palette, and a task
  is told a terminal that has colors (`TERM=xterm-256color`,
  `CLICOLOR_FORCE`, `FORCE_COLOR`) rather than `NO_COLOR`.
- Tasks start at once. The login shell's environment is asked for
  once, when Run Task is first shown, and kept (`ShellEnvironment`);
  a task then runs in it through your shell as a plain `-c`. From
  start to first output of `echo hi` through zsh, median of 15: 25 ms
  through a login shell and 3 ms now with this machine's own startup
  files; 513 ms and 3 ms with a `.zprofile` that takes half a second.
- A task ends when it does. Stop Task sends the task's group SIGTERM
  and, two seconds later, SIGKILL to whatever in it is left (a program
  that ignores SIGTERM, or one started just as it was sent), and it
  reaches what the shell started after the shell itself has gone. A
  task has ended once its shell and its group are gone, though
  something outside the group (a process drift started in the moment
  before the task's pipes were marked close-on-exec) still holds its
  output. The window tests that wait on a task give up only once their
  time is up and the main thread has come back to them 200 times since:
  tests that spin the run loop hold the main thread for a minute and
  more in a whole run, and a task's end was found waiting in the main
  queue behind a test that had given up.
- The text has a right-click menu (`EditorMenu`): drift's commands that
  act at the place clicked, each the menu bar's command on the menu
  bar's key, offered only while the window says it can be done there.
- The tree does things to files. A right click on a row offers New
  File, New Folder, Rename..., and Move to Trash, and below the rows
  the first two for the folder itself; with the keyboard in the tree
  F2 renames and Cmd+Delete moves to the Trash, and Return still
  opens ([keys.md](keys.md)). The four are commands as well
  (`tree.*`), with no keys of their own, acting on the tree's
  selection, which is the file being looked at. A new file or folder
  is made as `untitled` and its name asked in a field over its row;
  named, a file opens. A row dragged onto a folder moves into it (onto
  a file, into that file's folder; below the rows, into the folder
  itself), a file dragged in from Finder is copied in, and a row
  dragged out of drift is offered as a copy only, so that a file never
  leaves its folder by being dropped somewhere.
- What that may not do is `TreeFiles`'s to say (DriftCore), for paths
  from the folder's root: a name is something, with no slash, and not
  `.` or `..`; nothing is made, moved, or renamed outside the folder,
  not through a link in it that leads out either; a folder does not
  go into itself; and nothing that is there is written over. That last
  is a question: asked, and answered yes, what was in the way goes to
  the Trash first. Move to Trash asks first and goes through the
  Trash; nothing is removed any other way. A file open with changes
  not saved is never replaced: the window says to save or close it.
- A document follows its file. The shell moves the file and tells
  the engine (`doc.moved`, a file or a folder): every document open on
  it, or in it, is the same document at the new path, with its unsaved
  text, its undo history, and its cursors; nothing is read or
  written. It is another document to its language server (closed as
  one, opened as the other) and another language if its new name says
  so, and its tab says the new name in every window that has it. A
  trashed file's tab closes unless it has changes not saved, in which
  case it stays, with its text; the window stays, on an empty
  document if that was all it had.
- Several rows in the tree. A Cmd-click adds a row to what is
  selected or takes it out, and a Shift-click, or Shift and an arrow,
  selects every row from where the selection started to there
  (`FileTree`); a plain click, or an arrow alone, is one row again.
  Move to Trash (the menu, the command, Cmd+Delete) takes all of them
  after one question, and a drag that starts on one of them carries
  them all. What is in a folder that is selected too goes with its
  folder, once. Several dropped where files of their names are is one
  question for them all (`askToReplaceAll`); one is asked about as it
  was. Rename and New File stay with one row, the one selected last,
  and the menu on several rows has no Rename.
- Duplicate and Reveal in Finder, in the tree's menu and as commands
  (`tree.duplicate`, `tree.reveal`). Duplicate copies a file, or a
  folder with everything in it, beside itself as `name copy.ext`,
  then `name copy 2.ext` (`TreeFiles.duplicate`): a name that is free,
  so nothing is written over. The copy is of the file on disk, is
  selected in the tree, and is not opened. Reveal in Finder shows what
  is selected, or the folder itself with nothing selected, through a
  closure the window is given (`TreeFileActions.reveal`), so that a
  test never opens Finder.
- Open Folder and Close Folder (`file.open_folder`,
  `file.close_folder`; no default keys). Open Folder asks for a folder
  and puts this window on it: a folder another window is on brings
  that window forward instead, and a window on a folder closes that
  one first. The folder goes into Open Recent. Close Folder lets the
  window go of its folder and keeps it open with its tabs and what is
  not saved: the tree and every panel in its place go, the title no
  longer names it, and what closing the window lets go of goes too
  (the watcher, the search, git and its views, what flow found, the
  profile, the servers' news; `letGoOfFolder`). A git answer still
  on its way for the old folder is not taken. With a task running it
  asks first, and stops the tasks only if told to. The session keeps
  the window with no folder, or with the new one and its tree from
  then on. A window on no folder then shows its files to their
  servers, as one that never had a folder does. Not tried by hand.
- Several folders in a window, phase 1 of `docs/workspaces.md`: Add
  Folder to Window and Remove Folder from Window (`file.add_folder`,
  `file.remove_folder`; no default keys). A window holds an ordered
  list of folders; what worked on its one folder (search, Go to File,
  tasks, git, flows, the subtitle) works on the folder in front, that
  of the file in front or else the first, and follows it when a file
  of another comes in front. Adding a folder the window has, or one
  inside one it has, shows and selects it in the tree; a folder that
  holds one of the window's is refused with a message (decided: not
  replaced, which would close folders unasked). With two or more the
  tree has a top row for each, in the order added, its parent's name
  in grey where two names clash; top rows open and close, drag to
  reorder, and offer Remove Folder from Window in place of Rename,
  Duplicate, and Move to Trash. With one, the tree is as before. The
  tree's file actions work in the folder of their row (a file dragged
  from one folder of the window into another is copied). Each folder
  has its own watcher and engine workspace. Remove asks first only
  about a task running in that folder; the last folder goes as Close
  Folder; Open Folder with several asks first; Close Folder closes
  all. The session writes `folders` for a window with several and
  still writes `folder` and `treeOpen` as the first's; a folder gone
  is dropped when it comes back, and top rows come back open.
  `drift --add <folder>` adds through the new shell command
  `app.add_folder`. Not tried by hand.
- Several folders in a window, phase 2 of `docs/workspaces.md`: the
  lists cover every folder. `workspace.find`, `search.start` and
  `symbols.find` take `workspaces`, a list of open folders, in place
  of `workspace`; files and symbols are ranked together and each says
  the folder it is of; a search across folders is one search per
  folder under one number, and `search.poll` and `search.stale` say
  how each folder stands (`after` may be a list, one for each). Asked
  of one folder, each answers as before. In a window of two or more,
  Go to File and Go to Symbol in Folder rank every folder's files and
  names together, each row with its folder's name (and its parent's
  where two clash, as in the tree); Find in Files searches all of
  them, its results under a row for each folder, then its files;
  Replace All asks once and replaces in each folder, and Undo Replace
  puts back each folder's replace; Find References with no server is
  that search; Run Task lists every folder's tasks, each "in" its
  folder, runs each there, and names its tab with the folder. A
  window of one folder is as before. Not tried by hand.
- Several folders in a window, phase 3 of `docs/workspaces.md`: git
  and flows. In a window of several, git is asked how every folder
  stands, not only the one in front (one asking at a time for each).
  The changes panel has a section for each repository the folders are
  in (folders of one repository share it, a folder in none has none),
  headed by the repository's name and its branch and counts, then
  its staged and unstaged files. Decided: one message field, which
  commits to the repository chosen in the panel, by its row or by a
  click on its heading (at first the folder in front's); the line
  over the list says "Commits go to ...". Staging, unstaging, and
  discarding from the list act on the row's repository; from the
  editor, and every other Git menu command, on the repository of the
  file in front. The status line's branch is that repository's, shown
  the moment its file comes in front from what git last said. The
  tree marks every folder. Find Flows looks in the folder of the file
  in front, the panel says "In <folder>:" with several, and what it
  found stays that folder's: its marks are only in that folder's
  files (a file of another folder at the same path is not marked),
  its steps open that folder's files, it is looked again in that
  folder when it changes, and it goes when that folder is taken out.
  Rules changed in another folder do not make it look again. Not
  tried by hand. Left: Show File Changes, Take Our or Their Side, and
  the diff view work on rows of the file in front's repository only;
  on a row of another they say so (open the file first).

Still owed:
- **A pack's kind of project is marker files and fixed tasks.** It
  cannot read a manifest for a name, frameworks, or tools; those kinds
  stay in Rust.
- **No undo in the tree.** A rename, a move, or a Duplicate is not
  undone (the Trash's Put Back undoes a trashing). Go > Back passes
  over a place in a file renamed since, and Open Recent forgets a file
  that was renamed. Several rows cannot be picked by dragging across
  them, and a Cmd-click does not start a drag.
- **The tree's menu and its drags were not tried by hand.** The
  running app could not be sent a right click or a drag (nothing here
  has permission to send it input), so the menu was never seen open,
  and no row was dragged with a mouse, to a folder, from Finder, or
  out to it. Tests bring the menu up by asking the tree for it and
  hand a drop its paths. Seen in the app, through the commands: the
  name field over its row for Rename File... and for New File in
  Folder, the new file on disk, and the question before the Trash.
  Selecting several rows, Duplicate, and Reveal in Finder were not
  looked at in the app at all: only tests have run them, with clicks
  and keys handed to the tree and Finder stood in for.
- **A tab taken out to a window of its own was not tried by hand.**
  No tab was dragged off a bar with a mouse, and the app was not
  looked at for it: tests send the bar the press, the drags, and the
  release, and ask the window where it would put one let go at a
  point. Nothing is drawn of the window to be while the tab is still
  held, and the new window does not take the old one's split, its
  side's width, or which folders its tree had open.
- **A task is not a terminal.** It is typed to a line at a time, with
  no terminal of its own (a program that asks whether it has one is
  told no, and one that draws a screen cannot); a background color is
  read but not drawn; and the login shell's environment is the one it
  had when first asked, until drift starts again, so a change to your
  startup files reaches tasks only then.
- **Language servers and flow catalogs** for the detected project are
  M7 and M9. The profile names frameworks and tools; nothing starts
  from it yet.
- **Not tried:** a folder with hundreds of thousands of real files in
  the app (the finder is measured on made-up paths, and the gathering
  only in tests), and a build writing thousands of files into a folder
  that is open.

**M5 - Global search.** Section 7.5. Built; the exit is met: `make
bench` holds the search to both its limits on a 1 GB fixture, a pin is
drawn in every document the engine has open, and Replace All lists
what each match would become and asks before it writes.

Done, each with tests written first:
- The search itself, in the engine (`drift-workspace`): streamed in
  the order of the folder's files, on several threads, a new one
  calling the last off. Case, whole words, regular expressions, globs
  to keep to or leave out. What git ignores and what is not text are
  left out; open, unsaved text is searched as it is.
- Find in a document (Cmd+F): a bar under the panes. Typing selects
  the first match from the caret and picks all of them out; Return,
  Cmd+G, and Cmd+Shift+G step and go round; the bar says which of how
  many. Find and Replace (Cmd+Option+F) adds a row that replaces one
  match or all of them, all in one step to undo. Use Selection for
  Find (Cmd+E) and Find Next work with the bar away.
- Find in Files (Cmd+Shift+F): a panel where the folder's tree was;
  Show Files (Cmd+Shift+E) brings the tree back. Results list as they
  are found, a row for each file and each match, with the match
  picked out. The arrows go through them and each is shown in the
  editor with the keyboard staying in the list; a file only looked at
  gives way to the next, and Return, a second click, or typing in it
  makes it stay.
- Replace across files: with something in the replace field every
  result shows what it would become, struck through beside its
  replacement. Replace All says how many results in how many files,
  asks, writes each file in one step, and says what happened. A file
  open with unsaved changes is left alone and named; one open and
  unchanged is read again. A symbolic link to a file is written
  through, as a save does: the file it names changes, the link stays a
  link, and a file listed under several names is written once.
- Pins (Cmd+Shift+H): what is selected, or from the find bar or the
  search panel what that is looking for, stays picked out in every
  file in a color of its own, eight at once. Each has a chip in the
  status line; clicking it lets go of the pin.
- Pins outlive the app: the session keeps them, and they come back in
  the slots they had. It keeps which of the tree, the search panel,
  and the changes a window on a folder showed down its side, too, and
  what its search panel was asking for (the three fields and the
  options): that is looked for again when the window comes back, once
  the folder's files have been gathered, or when the panel is next
  shown if it was away.
- Each window its own: what a window's find bar or search panel looks
  for is picked out in that window's panes and no other's. In a
  window the two keep their own; the one used last is picked out
  (stepping through the bar's matches is using it), and putting it
  away brings back the other's.
- Find in Selection (Cmd+Option+L, or the switch on the find bar):
  the bar finds, replaces, and picks out only in what was selected
  when it was turned on, which follows the edits. With nothing
  selected it stays off. What it keeps to is shaded, in every pane on
  the document: the engine marks it (a kind of mark of its own, under
  the others) for as long as it is kept. It is about one document, so
  it is turned off, and the shade goes, when another document is shown
  in the pane with the keyboard or the bar is put away; the bar then
  looks through all of whatever is showing.
- Across lines: a pattern that says where a line ends, a line break
  pasted into the field (or typed with Option-Return), or `\n` in a
  regular expression, matches across lines: in the find bar, on
  screen, and in the search of a folder and its replace, within `make
  bench`'s limits. A result across lines is listed on its first line
  and shown selected whole. `\s` and the like keep to one line.
- Undo for a replace across files, in the engine: `search.replace`
  answers with an `undo`, and `search.undo` puts each file it wrote
  back as it was, once. A file changed since (on disk, or gone) is
  left alone and named, as is one open with unsaved changes; one open
  and unchanged is read again. The last eight replaces of a folder are
  kept, in memory, while the engine runs.
- Out-of-date results, in the engine: `search.stale` names the files a
  search found matches in whose text is not what it searched any more:
  changed on disk, gone, or (open and unsaved) changed in the editor.
  Apart from them (`unmatched_changed`), it names the files the search
  found nothing in that have changed since: by length and time written
  on disk, gone, or changed in the editor. It keeps eight bytes a file
  searched to tell, and does not look for the pattern again.
- Undo Replace in Files: after Replace All the panel has an Undo
  Replace button under its summary, and the Edit menu the same command,
  for the window's last replace. It says what was put back, and names
  what was left: changed since, open with unsaved changes, or not
  writable.
- Left out of a replace: Delete on a result, or a click with Option,
  leaves it out of Replace All, and on a file's row the whole file;
  again takes it back in. What is left out is struck out, the file's
  row says how many of its results are still in ("2 of 3"), and the
  summary and the question count only what would change. It stays left
  out while what to replace with is typed, and until something else is
  looked for. The engine takes it as `leave_out`: whole files, and
  matches by where the search said they start.
- Out of date: when the window comes to the front, and after a save,
  the panel asks which of the listed files have changed, and whether
  any file with no match has. If any has it says "Results may be out
  of date" with Search Again beside it, and the changed files' rows
  are drawn fainter.
- A history of searches: the up arrow in the find bar's field, or the
  search panel's, steps back through what was looked for before, and
  the down arrow comes forward again to what was being typed (in the
  panel it then goes into the list, as it did). The find bars share
  one history and the search panels another, fifty of each, across
  windows; the session keeps both. Something is remembered once it has
  been stepped to, replaced, gone into, or left in the bar when that
  was put away, not at every letter.

Still owed:
- **The undo of a replace across files is gone when the app quits**,
  and only a window's last replace has one in the menu, though the
  engine keeps eight for a folder.
- **A match is left out by where it was.** If its file changes between
  the search and the replace so that the match starts somewhere else,
  it is replaced with the rest; "Results may be out of date" is the
  warning there is. A list that stopped at its limit can leave out only
  what it lists.
- **What Find in Selection keeps to is shaded only where there is
  text**: an empty line inside it, and the space past a line's end,
  are not; and a line too long to draw in one piece gets no shade, as
  it gets no marks.
- **A match across lines has edges.** On screen it is marked only if
  it starts less than 64 KB above what is shown. A folder's files are
  searched as they are on disk, but a line's end in the pattern (`\n`,
  or a line break pasted in) matches `\r\n` too; a replacement with a
  line break in it puts in `\n` whatever the file has.
- **Results that go stale are noticed late.** The panel asks when the
  window comes to the front and after a save, not while a listed file
  is being typed in. A file the search found nothing in that has
  changed is counted too (`unmatched_changed`), though it may still
  not match: the engine does not look for the pattern again.
- **The find bar searches a document of any size** for a pattern on
  one line: past 4 MB it looks through windows of whole lines, about
  4 MB each, on up to eight threads, without copying the text out
  whole (a 1.1 GB log: 110 to 150 ms a find on a 4-core Linux machine
  in the cloud, not yet timed on this Mac). A pattern that may run
  across lines (it has `\n` in it) is looked for past 4 MB in
  overlapping windows of 8 MB, one after another on one thread (0.6
  to 0.9 s a find in that log, there); a match of it longer than 4 MB
  may be found shorter than it is. Only a regular expression with
  `\A` or `\z` still copies the text out whole, so over 64 MB it is
  still refused as too large, and the find bar says so.
- **Not tried:** a real checkout of a gigabyte in the app (the search
  is measured on a made-up one, by itself), a cold disk, and a list
  of twenty thousand results, which is where a search stops.

**M6 - Quick Look and Quick Edit.** Section 7.9, built on spike 1.
Built. The exit is met as far as it could be checked without looking:
see "Not seen" below.
Exit: space bar on a supported file in Finder shows a highlighted
preview within budget; Edit opens Quick Edit on that file; save writes
the file.

Done, each with tests written first unless its commit says otherwise;
section 7.9 says how each is built:
- What macOS calls each language's files, from the packs, built into
  the bundle's three lists.
- The preview: a file in its language, read-only, with a note when it
  is only the start of the file or is not text.
- Quick Edit: the small window, Escape, Save, Open in Full Window.
- Where a file opens by who asked for it, and the launcher's own
  request.
- The preview's budget in `make bench`.
- The spike's code is gone: its extension, its probe, its scripts.
- Open in Full Window looks for a window already on the file's folder
  (any window of the IDE whose folder holds the file, as a file from
  Finder does): the file becomes a tab of that window, with what was
  typed and not saved, and the Quick Edit window closes. With no such
  window it becomes the project's window itself, as before.

Checked with a debug build registered on this Mac and unregistered
after (`qlmanage -p`, which is macOS's own Quick Look, with the app
running): the extension loads signed ad hoc, shows a Rust, a Python,
and a Markdown file each in its language and a megabyte inside the
budget, and hears drift answer, all by its own lines in the system
log; a quick-edit request sent as the Edit button sends it opened the
file in a Quick Edit window, where typing and Save changed the file
on disk and Open in Full Window made it a full window; a file opened
as Finder opens one landed in Quick Edit, and one opened by the
launcher became a tab.

Still owed:
- **Not seen.** Permission to look at the preview's panel was asked
  for and not answered, so nobody has seen the preview: its colors,
  its layout, whether the Edit button looks like one. Its log says it
  drew a file in Rust; that it looks right is not known. For the same
  reason the Edit button was never clicked: the request it sends was
  sent by a script instead. And Finder's own space bar was not
  pressed: `qlmanage` was.
- **The preview has drift's standard look**, not your Ghostty theme:
  the sandbox cannot read your config.
- **drift has to be running for the Edit button.** Otherwise it is
  Open With, which was not tried: drift was never made the default
  app for a type on this Mac.
- **A preview asked for in the same second its app starts failed
  once**: macOS was still taking the app in and killed the plug-in.
  The next preview was fine.
- **`.ts` files and files with no extension are not previewed**, by
  the choices in section 7.9, which are yours to change.
- **A second copy of the packs and grammars** rides in the
  extension: 13 MB.
- **The hand-off is open to every local process** (section 7.9).

**M7 - Navigation.** Section 7.6.
Exit: against a scripted fake server, every supported request round
trips; against real Python and TypeScript servers, go to definition,
references, and call hierarchy work in fixture projects; with no server
the symbol index still answers.

Built to its exit. The second clause, the real Python and TypeScript
servers, was met on 2026-12-04 with both installed into a folder of
their own for the run (below). Built first: the symbol index, and the
commands that go by it alone (`go.definition`, F12 or a click with Command held;
`go.references`, Shift+F12; `go.symbol_in_folder`, Cmd+Opt+O;
`go.back` and `go.forward`, Ctrl+- and Ctrl+Shift+-). Each window's
jump list is kept in the session, so Back goes where it went before
drift quit. The last clause
of the exit is met: with no server the index answers. Looked at in the
running app on a folder of a Python, a Rust, and a TypeScript file:
the list of the folder's symbols narrowed as typed, Go to Definition
opened the one file that defines a name with the caret on it, Back
returned, and Find References listed five places in four files.

Built, in the engine: the language server client (section 7.6). Every
request the plan lists round trips against the scripted server:
diagnostics, hover, definition, type definition, implementations,
references, call hierarchy both ways, rename, completion, signature
help, code actions and their commands, formatting, and semantic
tokens; and so do the things a server asks of its client. Against the
real servers this Mac has: clangd went to a definition, listed four
uses, named both callers of a function, said what a name is, renamed a
function in four places, and reported an undeclared name at its line
and column; sourcekit-lsp went to a definition. pyright and
typescript-language-server, each installed for the run, did what
clangd did: went to a definition, listed four uses, named the caller
of a function, said what a name is, offered a name after three of its
letters, renamed a function in four places, and reported an
undeclared name at its line and column.

Built, in the editor (section 7.6): a window on a folder starts the
servers its files' packs name. What one finds wrong is underlined,
counted in the status line, stepped through (F8, Shift+F8), and listed
(Cmd+Shift+M). Go to Definition, Go to Implementation (Cmd+F12), Go to
Type Definition, Find References, and Show Callers (Ctrl+Shift+H) and
Callees ask the server. Hover (Cmd+Shift+I, or the pointer at rest),
signature help, and completions (as a name is typed, or Ctrl+Space)
come up by the caret. Rename Symbol (F2), Quick Fix (Cmd+.), and Format
Document (Ctrl+Shift+F) make the server's edits, and Restart Language
Servers starts them again. With no server, or a slow or silent one, Go
to Definition and Find References answer as they did before.

Looked at in the running app against clangd, on a C file in a folder:
an undeclared name was underlined in red and the status line said
`1 error`; hover said what a function is; F12 went to its definition;
typing three letters of a name brought up a list, Return took `helper`
from it, and clangd's next findings (`2 errors, 1 warning`) showed at
once. Looking found four faults no test had: the hover went away when
another app came forward, a pointer at rest put away a hover asked for
by key, a hover showed its Markdown marks, and the selected completion
could not be read. Each now has a test that fails without its fix;
the first checks what AppKit is told, since a test cannot leave its
app.
Rename, quick fix, formatting,
callers, the problems list, and semantic colors have not been looked
at in the running app; tests drive them against the scripted server.

Built, in the editor: the breadcrumbs (section 7.6), with tests
written first. The outline now says where all of each thing starts
and ends, and whether a parse is still owed. A bar under the tabs
says where the caret is: the folders from the window's folder, the
file, and the things the caret is inside. It follows the caret and
the tab in front, asks for the outline again a moment after typing
stops, gives way at its start when narrow, and grows with the text.
Clicking a thing goes to its name, and Back comes back; clicking a
folder or the file lists what is in its folder. A document that is no
file has no bar, nor does a Quick Edit window. Looked at in the
running app, on drift's own folder with a Swift file open: the bar
read `Sources > DriftUI > Editor > BreadcrumbBarView.swift >
BreadcrumbBarView > crumbFrames`, and after seven presses of Cmd+= it
was taller with bigger words, and the folders had given way to a mark
at its start.

Done since, each with tests written first:
- **Only what changed is sent**, to a server that says it can take
  that; one that does not is sent the whole text, as before. A change
  is told as the stretch of the server's text it replaces, counted in
  the encoding agreed with the server, and never starts or ends inside
  a character or a `\r\n`. Edits at several places at once are told
  as one stretch, from the first to the last. A text holding a `\r`
  on its own, which ends a line for a server and not for the editor,
  is sent whole until it has none. A test applies what is sent, the
  way the protocol says, to random text edited at random in every
  encoding, and another does the same end to end against the scripted
  server with undos and two cursors.
- **A server's own trigger characters are read.** Completions are
  asked for after the keys its `completionProvider` lists, and
  signature help after those its `signatureHelpProvider` lists, and
  after its `retriggerCharacters` while one is shown. A server that
  lists none for either keeps the keys drift used before: `.`, and
  `(` and `,`.
- **A server that dies is started again**, under the same number,
  after 0.2 s, then 0.4 s, then 0.8 s, and shown again every document
  it had been shown, as each is now. A fourth death within a minute
  leaves it dead, and that is said once in the status line, as a
  death was before. A server drift lets go of (`lsp.stop`, closing its
  folder, Restart Language Servers) is not started again.

Done since as well, each with tests written first unless its commit
says otherwise:
- **A file opened on its own, and a Quick Edit window's, has a
  server.** The engine roots it at the nearest folder above the file
  that is a project of a kind the profile reads, or holds a
  repository, short of the home folder; or at the file's own folder.
- **A hover's Markdown is drawn**, and so is a completion's: bold,
  italics, a heading, code in a line and fenced blocks in the
  editor's font, a block colored as its fence's language where a pack
  is that language or answers to its name (the `names` the engine
  lists for each pack, in any case: clangd's `cpp` is colored by the
  C++ pack), and links to web pages, which open in the browser when
  clicked.
- **The selected completion's documentation is shown beside the
  list.** Where the list left it out and the server can say more, it
  is asked (`lsp.resolve_completion`, `completionItem/resolve`) when
  that one is selected, once.
- **Show Language Servers...** (Project menu) lists every server that
  has been started, with how it is doing (starting, running, stopped,
  starting again after a crash, or crashed for good, and why) and the
  folder it serves, and every one a
  language needs that is missing, with how to get it. Choosing a
  server starts that one again.

Done since, each with tests written first (the marks' tests and
their code were written together, and a change that breaks them was
then seen to fail them):
- **Peek Definition** (Go menu, `go.peek_definition`, no key of its
  own): section 7.6 says what it is.
- **A place Back goes to follows edits.** Lines added or taken out
  above it move it with its text; so do edits made while another tab
  is in front. The jump list a session keeps holds where each place's
  text was when it was saved.
- **An edit that makes, renames, or deletes a file is made.** Rename
  Symbol and Quick Fix ask before one that deletes a file or puts one
  over another, in the engine's words, and before nothing else that
  they did not ask about already. A tab whose file is renamed keeps
  its document, under the new name, and Back goes there. Of several
  windows that hear a server ask for such an edit, one asks.
- **Go to Symbol in Folder and Go to File fill by themselves** while
  the folder is being read: the list asks again every fifth of a
  second, for what is typed, and keeps the selection on its row.
- **`make bench` holds the symbol index to limits** (section 8).
- **A definition asked for before the folder has been read is waited
  for.** Go to Definition and Peek Definition say "Reading the
  folder..." and go, or show, once the names have been gathered,
  unless the caret has moved by then; only then is a name said to
  have no definition. Before, the first asking in a new window said
  "No definition" of a name the folder does define.

Peek was looked at in the running app, on a folder of its own, asked
for by `drift ctl`: under the line with `Widget(total)`, a bar saying
`Widget   src/widget.py:4` and "Return goes there   Esc closes", and
under it `widget.py` from `class Widget:` on, colored, numbered, the
name selected, between two rules. The first look found four faults,
each since held by a test: the bar's words were cut short with room
to spare; a strip of the line before the definition showed at the
top, and of a line at the bottom; what had been said before ("No
definition of Widget") stayed in the status line; and that first
asking found nothing, as above. Return and Escape were pressed only
in tests, not by hand.

Done since as well, each with tests written first unless it says
otherwise:
- **Columns are counted the way a server chose.** drift offers UTF-16,
  then UTF-8, then UTF-32. A server that takes UTF-16 is spoken to as
  before, and nothing is counted again. For one that chose bytes or
  characters, every place sent to it (a caret, a selection, a function
  handed back to a call hierarchy) is counted its way, and every place
  it answers with is counted the editor's way before anything reads
  it: a hover's stretch, definitions and uses and links, what is
  wrong and what that points to, the changes of a rename, a format, a
  quick fix and an edit the server asks for, a completion's stretch
  and its other changes, callers and the places they call from, and
  the tokens that color names. A place is counted against the text of
  the file it is in: an open document's, or the file's on disk, read
  once for an answer. What is the server's own (what is wrong, handed
  back when a fix is asked for; a completion handed back to be
  resolved; a command's arguments) goes back as it came. Something
  asked before the server has said how it counts is kept and sent once
  it has; a real clangd found that, when it was first sent a place
  counted the wrong way. A test counts every place on random lines of
  one-, two-, three-, and four-byte letters all three ways and back,
  and another does the same through every shape of answer; a third
  starts clangd counting in bytes and gets the same places as when it
  counts in UTF-16. `lsp.status` says how each server counts.
- **A server has settings.** `[servers.<name>]` in config.toml holds
  how to start it (`command`, in place of its pack's) and its own
  settings (`settings`), laid over what its pack keeps for it
  (`settings` under a server in `language.toml`), and a folder's
  `.drift/servers.toml` lays settings over those, a setting at a time.
  All of it is the server's options when it starts. A server is told all of
  them when it starts and when they change, and answered with the part
  it asks for. Saving config.toml tells the servers at once, and
  starts one again that is now to be started another way; saving a
  folder's file in drift tells that folder's. A folder's file cannot
  say how a server is started: it is ignored there, and said to have
  been. [config.md](config.md) says how to write them.
- **Text with no grammar is colored by its server.** What a server
  says the names are goes over the colors any text gets, as it goes
  over a grammar's.
- **A server's Markdown is read a block at a time.** A paragraph
  written over several lines is one line, which the panel wraps, unless
  a line ends in two spaces or a backslash; a list's items are a line
  each behind a bullet or their number, set in under their words where
  they wrap and further for a list inside a list; a table is set in
  columns in the editor's font, each to the side its column says, with
  its heading bold.
- **Show Language Servers follows the servers** while it is up: one
  that starts, dies, or is started again says so in the list, with what
  was typed still narrowing it and what was selected still selected.
- **sourcekit-lsp is asked for uses and callers**, in a package built
  first so that its index is there.

Looked at in the running app, with pyright and clangd: a Python file
opened on its own was served by pyright rooted at its project's
folder; its hover showed the signature as colored Python, prose in
the system's font, `0` as code, and a link underlined; completing
`os.pa` showed `pardir: str` beside the list, which pyright gave only
when asked; and Show Language Servers listed pyright and clangd
running, each at its project.

Still owed by the client:
- **Python and TypeScript run only where their servers are
  installed.** They ran on 2026-12-04, on this Mac, against pyright
  1.1.414 and typescript-language-server 6.1.0 with TypeScript 6.0.3,
  installed into a folder outside the repository rather than globally:

  ```sh
  npm install --prefix ~/lsp-servers pyright typescript-language-server typescript@6
  make grammars
  PATH=~/lsp-servers/node_modules/.bin:$PATH \
    cargo test --manifest-path engine/Cargo.toml -p drift-kernel --test lsp_real
  ```

  All of `tests/lsp_real.rs` passed: definition, references, and
  incoming calls, as the exit asks, and hover, completion, rename, and
  diagnostics, for each. TypeScript 7, which `npm install typescript`
  now gives, has no `tsserver.js`, and typescript-language-server
  will not start beside it, so the packs' install command names
  TypeScript 6. Without the servers on the search path, as in `make
  check`, the tests say they were skipped and pass; nothing runs them
  on a schedule, so a server's next release is not tried until someone
  does this again.
- **sourcekit-lsp's index is only what a build wrote.** Its uses and
  callers are tested in a package built before the server starts
  (`swift build`, given five minutes; skipped, saying so, where it
  cannot be made). Nothing builds a package for you: in one that was
  never built, sourcekit-lsp answers from whatever it indexes by
  itself, which is not tried.
- **A signature's parameter is found by UTF-16 offsets** whatever was
  agreed, as the protocol words it. The label is one line of code,
  and a server that counted those offsets in bytes would have the
  wrong stretch picked out where the label holds wide letters.
- **A place is counted against the text as it is when the answer
  comes**, not as it was when the question was sent. For a server that
  counts as the editor does this changes nothing; for one that does
  not, an answer about a line edited meanwhile can be a letter or two
  off until it is asked again.
- **A server that asks of its own accord for an edit that deletes or
  overwrites is told no**, since nothing waits on a server and a
  person has to be asked. The window then asks, and makes the edit if
  the answer is yes; the server never hears that it was made. A
  document open on a file an edit deletes stays open, on a file that
  is gone. Renaming a folder over one that is there fails, whatever
  the edit says, unless the one there is empty. No real server has
  been seen to send any of this; the scripted one does.
- **A server's settings cannot be seen or changed in drift**, only in
  its pack and the two files; a mistake in a folder's file is said in
  the status line and not with its line; a server is not told of a
  folder's file changed outside drift until its own settings file is
  read again; and no pack that ships keeps any settings yet.

Still owed by the editor's use of servers:
- **A file a window on a folder opens from outside it gets no
  server**: a system header a definition led to would start one of its
  own over a folder that is no project.
- **Markdown's HTML is shown as it is** but for a few entities; a
  quote's `>` is text; a table wider than the panel wraps, row by row;
  and a number that starts a line is taken to start a list.
- **Only clangd and pyright have been looked at in the running app**,
  and of what they do only the errors, hover, definition, completion,
  and a completion's documentation.

Still owed by the half that needs no server:
- **Peek lies over the lines under its line; it does not move them
  down.** They are out of sight while it is up. Of several definitions
  it shows the first, and says how many there are, with no way to the
  others but Go to Definition. A file that is not open is shown as it
  is on disk, as a copy: what a server found wrong in it, and a
  server's colors, are not on it. A file over 2 MB that is not open is
  not shown. It has no key of its own; the plan names none.
- **The breadcrumbs know only what the outline knows.** A Rust `impl`
  block is in it now, as an `implementation` named for its type (the
  window has no title or picture for that kind yet); a thing's crumb
  goes to it and does not list what is beside it, as a folder's does;
  and the mark that stands for crumbs that gave way cannot be clicked.
  The bar cannot be put away.
- **A place follows edits only while its document is open.** A file
  changed while it is closed, by another program or between runs, is
  gone back to by the line and column its text was last at. A file
  read again from disk under its place leaves the place where it was.
  Only places in files are kept in the session: a place in a document
  that was never saved is not.
- **The lists fill when a pass over the folder ends, not file by
  file.** The index answers from the last pass that finished, so a
  list that is up while a large folder is first read stays empty until
  the folder has been read, and then fills.
- **A key in Go to Symbol in Folder is slow over a very large
  folder**: 170 ms at the median over a million definitions (section
  8), since every name is put in order again at each key. `make bench`
  holds it to 750 ms, which is no limit to be pleased with.
- **A file over 16 MB defines nothing**, as far as the index knows.
  One over 2 MB is asked after the rest, so that it does not hold
  them up: what the smaller files define can be found while it is
  read, and it keeps what it said before until it has been.

**M8 - Git and worktrees.** Section 7.8.
Exit: in scripted fixture repos, status, staging by hunk, commit, branch,
stash, and every worktree operation produce the same repository state as
the equivalent git commands; destructive actions always confirm.

Built to its exit, with what section 7.8 lists and is not built under
"Still owed". Built, in the engine: the git layer (section 7.8). The
exit is its tests: each of staging and unstaging (a file, a hunk, some
lines), discarding, commits and amending, branches, stashes, every
worktree operation, fetch, pull, and push is done by drift in one
fixture repository and by git itself in its twin, and the two must end
up with the same refs, index, status, stashes, worktrees, and files
(`engine/crates/drift-git/tests`). Status is read from git's second
format and checked against its first. Each destructive command is
tested to change nothing until it is told it was asked about
(`engine/crates/drift-kernel/tests/git.rs`).

Built, in the editor: a window on a folder that is in a repository
says where the checkout is at the end of its status line. Show Changes
(Ctrl+Shift+G) puts what has changed down the side. Stage, Unstage,
Stage All, Unstage All, Discard Changes, Commit, and Amend Last Commit
are in a Git menu; they act on the file selected in the list, or with
the keyboard in the editor on the file in front. In the list Space
stages or unstages, Return opens, and Delete discards, which asks
first.

Looked at in the running app, on the repository drift is written in:
the status line said `brettbergin/m3-syntax, 14 changed`; the panel
listed the fourteen; Space staged one, which moved under a Staged
heading with the selection still on it, and Space again put it back;
Return opened it. Looking found one fault: two long names in one
folder were cut to the same text, since a name and its folder were
shortened as one. A name now has the room it needs and the folder what
is left. Committing and discarding were not done there, it being this
repository; tests do both in repositories of their own, and nobody has
yet seen the alert that discarding puts up.

Built since: marks in the margin beside the lines that are not as the
index has them, Next Change and Previous Change (F7, Shift+F7), and
Stage Change and Discard Change for the change the caret is in.
Looked at in the running app, on the same repository: the lines added
to `docs/keys.md` for those commands had a green bar beside them and
the lines above them none; Next Change went to the first of them; a
letter typed into another line put a blue bar beside it within a
moment, with nothing saved, and Undo took the bar away again. Staging
and discarding a change were not done there; tests do both.

Built since: the rest of the Git menu. Switch Branch, New Branch,
Delete Branch; Stash Changes, Stash Changes and New Files, Pop Stash,
Apply Stash, Drop Stash; Fetch, Pull, Push, and Push, Overwriting;
Show Log, Show File History, Blame Line, Show Reflog; Take Our Side
and Take Their Side. None has a key of its own.

And worktrees: Show Worktrees, New Worktree, Remove Worktree, Lock
Worktree, Unlock Worktree, Prune Worktrees.

Looked at in the running app, on the repository drift is written in,
and only looked: nothing was chosen from a list that changes
anything. The Git menu has every command. Show Worktrees listed this
repository's three, each with its branch, its changes, and its last
commit, this one marked "here". Switch Branch listed the branches
with the last commit of each, Show Reflog where the checkout has
been, and Blame Line said in the status line who last changed line 1
of the Makefile. Looking found two faults, both older than these
commands and both in how a long thing is shown. In Show Log a
commit's first line, longer than its row, was wrapped over the rows
above and below it: a row is now one line. And Blame Line's message
lost its start, the commit's name, to the status line's field, which
cut a long line there: the line is now fitted, and what was said is
cut at its end. Both were looked at again, mended. Fetch, Pull, and
Push were not tried (this repository had no remote then), nor anything
that stashes, switches, deletes, or makes a worktree here; tests do
all of those in repositories of their own.

Done since, each with tests written first; not yet looked at in the
running app:
- A remote's branch is told from the remote's own name. The engine
  says which configured remote each of a remote's branches is on (the
  longest whose name and a `/` start it), so Switch Branch on
  `team/origin/idea` checks out `idea`, not `origin/idea`.
- A commit's message can have more than one line. In the changes
  panel Option-Return starts the next line and the field grows to
  show up to eight; Return still commits, and git gets the message as
  typed, its body under its first line. The down arrow goes down the
  lines, and from the last into the list.
- The tree marks what has changed: a dot at the end of each row git
  says is new (green), changed (blue), or going (red), in the look's
  change colours. A folder has one if anything in it has changed, as
  that has if it is all one way, and blue if not; a file that is gone
  has no row, so its folders say so. Which mark a row has is decided
  in DriftCore (`TreeMarks`).
- While a fetch, a pull, or a push runs the status line says so
  ("Fetching...", "Pulling...", "Pushing main..."), before anything
  else said there, until it is done or refused. Typing does not take
  it away.

Done since, each with tests written first: a view of a file's
changes, the log drawn as a graph with a chosen commit's message and
files, Blame File, and in the engine the changes inside a line and a
commit shown (section 7.8). Show File Changes, Show History, and
Blame File are in the Git menu with no key of their own.

Looked at in the running app, on a scratch repository of six commits
on three branches, one merged, with a file both staged and changed:
the diff view put Staged above Changes, each hunk with its buttons
(Unstage; Stage and Discard), and marked "Hello" against "Hi there"
and "1" against "40" inside their lines. Show History drew two
columns, the merged branch leaving the merge and meeting the first
commit, with the branch names beside the subjects, and under them the
newest commit's message and its one file. Blame File named each run
at its top and said "Not committed yet" by the two lines that were
not. Looking found one fault: in Blame File the selection and the
lines between runs stopped short of the window's edge, the view
having kept the width it had before its window was laid out. It now
follows its window, and was looked at again, mended. Staging from the
view was not done there; tests do it.

Done since, each with tests written first (the engine's seen to fail
first; the shell's were written before what they test, which they
could not be built without):

- **Some lines of a hunk at a file's last line.** Where a line has no
  line ending, leaving changes out could put lines after it on one
  side of the patch. git did not refuse such a patch: it took it and
  put the wrong text in the index (the line and the one after it run
  together). A line that ends its file with no ending on one side of
  the patch and not on the other is now written as a change of its
  own, gone as it is on one side and come as it is on the other
  (`FileDiff::patch_of_lines`). Six tests against git itself: staging,
  unstaging, and discarding. With every change chosen the patch is
  still the hunk's own, byte for byte.
- **The lines of a changed run are paired by how alike they are**
  (`pairs` in `diff.rs`): each pair is the two most alike of those not
  yet paired, by the share of their bytes that is in words they have
  in common; of pairs as alike as each other, the nearest in order,
  then the earliest, so lines that are all alike pair in order as
  before.
- **The graph goes on across pages** (`graph_from`): `git.log` answers
  with the commit each column is `waiting` for under its last commit,
  and takes that back with the next page. A log drawn a page at a time
  is the log drawn at once, wherever it is cut.
- **The diff view is colored** as the file's language, with the
  editor's highlighter (`EngineSession.syntaxRoles(of:like:)`): the
  old side's lines are one text and the new side's another
  (`DiffSheet.text(of:)`, `color`), and a line that did not change is
  colored as the new side has it.
- **Some lines of a hunk are staged, unstaged, or discarded from the
  diff view** (`DiffSheet.lines`, `chosenLines`): chosen by a click, a
  click with Shift, or a drag; or the right arrow goes into the hunk
  at its first change, the arrows move a line at a time, Shift takes
  every line passed, and the left arrow or Escape comes back out. The
  buttons and Space and Delete then act on those lines ("Stage
  Lines"). What a commit did, and a file git does not know, have no
  lines to choose.
- **The drawn log reads its next page** (200 commits) when its end
  comes within 40 rows of what is in view, or its last commit is
  chosen, until a page comes back short.
- **Blame is read again** 0.4 seconds after the text of its file last
  changed, and when the repository changes, in the view that is up:
  the selection stays where it was. An answer about text that has
  changed again since is dropped.
- **A file in conflict is shown a place at a time** in the diff view
  (`ConflictSheet`, from the engine's `git.conflicts`): our lines,
  what was there before if the file says, and their lines. Each place
  is settled by itself with Ours, Theirs, or Both (O, T, B), by the
  engine (`git.resolve_region`), in the file on disk: one side asks
  first, both does not, and the file is staged with the last place.
  The key the engine gave a place is sent back with it, so a place
  that has moved or changed since it was shown is refused, and the
  file is shown again. A file open with unsaved text is saved first,
  which is asked.
- **A fetch, a pull, or a push says how far it has got** in the
  status line, after what is running ("Fetching... Receiving objects
  45%"), from the engine's `progress` events (`Git.Event.progress`),
  and **is called off** by Stop Fetch, Pull, or Push (`git.stop`,
  `Git.cancel`), which is on only while one runs or waits its turn.
  One called off says so in a line ("Fetch called off"), with no
  alert.

Done since, each with tests written first; not yet looked at in the
running app:
- A file with unsaved text has a change staged or discarded once it is
  saved, which is asked first, and so does a whole file that is open
  with unsaved text. Declined, nothing is done.
- New Worktree chooses where a new branch starts (this checkout, or any
  branch here or on a remote) and where the folder goes (beside the
  repository, or somewhere chosen in a panel).
- Lock Worktree asks why. A window on a worktree that is removed, from
  another window or in a terminal, closes: there is one window to a
  worktree, and moving it to the main checkout would make a second
  window there. One with unsaved text stays and says so.
- New Branch can start a branch from any other branch, and Rename
  Branch (Git menu) renames one, the one checked out too.
- Stash Changes and Stash Changes and New Files ask what to call the
  stash (nothing typed leaves it to git), and the lists of stashes say
  how many files each holds and which (the engine's `git.stashes`
  gives each stash's files).
- `git.enabled = false` in config.toml turns drift's git off: windows
  ask git nothing and forget what they showed, git's views close, and
  the margin's marks go (`git.untrack` in the engine). True brings it
  back.
- A window on a folder inside a repository, or on a worktree, watches
  the repository's own files too, so a commit made in a terminal shows
  without the window coming to the front.
- What the index holds of an open file is fetched from git only when
  the index has changed since it was last fetched. The engine
  (`git.track`) keeps what it fetched of each file with how git's
  index file stood just before (its size, when it was written, and
  which file it is on the disk; git writes a new one each time), and
  answers from that while the index file stands the same. Staging or
  committing, in drift or in a terminal, writes a new index, so the
  next track fetches again. At most 256 files are kept at once. Where
  the index cannot be found (git told to keep it elsewhere), every
  track fetches, as before. Finding the repository is still asked of
  git each time.
- Tags and submodules, in a window. Git > Show Tags lists the tags
  newest first (those of one moment by name, the higher number first),
  each with its commit, its day, and what it says. New Tag... asks for
  a name and makes the tag where the checkout is; its second row asks
  what the tag is to say, which makes it annotated. Delete Tag... asks
  first, by the engine's question. Check Out Tag... checks out the
  tag's commit with no branch checked out: `git.switch` takes `detach`
  for that. Push Tag... sends one tag. Show Submodules lists each
  submodule's path and how it stands, and Update Submodules checks
  out what is recorded in each, cloning those not there yet, asking
  first if one has moved or has changes. Push Tag and Update
  Submodules say that they run in the status line and are called off
  by Stop Fetch, Pull, or Push, as a fetch is. `Git` (DriftCore) has
  the calls: `tags`, `createTag`, `deleteTag`, `pushTag`, `checkOut`,
  `submodules`, `updateSubmodules`. In the engine `git.tag_push` and
  `git.submodule_update` now run as a fetch does, so they tell how far
  they have got where git says and are called off by `git.cancel`.
- Git > Stash Selected Files... lists the files that have changed;
  choosing one picks it or takes it back out, and the list comes back
  with what would be put away at its top. Choosing that asks what to
  call it and stashes those files and no others (`git.stash` with
  `paths`), a new file among them too.

Still owed by the editor's use of git:
- **The diff view is a window beside the editor's**, not a tab. Each
  side of the changes is colored as a text of its own, the lines the
  view shows and no others, so a line inside something that starts
  above its hunk (a long string, a comment) may be colored as code.
- **Our lines and theirs of a place in conflict are not colored** as
  the file's language, a place cannot be settled with some lines of
  each side, and nothing in the view takes what both sides started
  from, though the engine can (`take: base`). The view shows the file
  as it is on disk, not text typed since.
- **A tag is made only where the checkout is**, not on another commit
  chosen from the log, and the tags are not drawn in a view of their
  own. **One submodule cannot be updated alone** from a window (`Git`
  can: `updateSubmodules` takes paths), a submodule is not opened as a
  folder from the list. **Files to stash are picked one at a time**
  from a list that is put up again, not ticked in one list.
- **Staging from text not yet saved saves it**: there is no staging
  of the text in the window while the file on disk is left as it was,
  which would need the engine to stage text git has not got.
- **Nothing is found in the drawn log by typing.** A page that does
  not fill its view is not followed by the next until the last commit
  is chosen; and a log whose branches move while it is being read a
  page at a time (`--skip`) may show a commit twice or miss one until
  it is shown again.
- **Blame is a window of its own**, not a gutter in the editor, which
  section 7.8 does not ask for.

Still owed by the engine's half:
- **Lines of a changed run are paired by likeness only up to 1024
  pairs compared** (32 lines gone and 32 come): a longer run is paired
  in order. Any two lines with a word in common may be paired, however
  little that is.
- **The first page of the log waits for git to walk the whole
  history** when the repository has no commit graph file. It asks for
  commits before their parents (`--topo-order`), and git can only be
  sure of that order once it has seen every commit; `--date-order`
  is no faster, and only git's own order is, which does not promise
  it. `make bench` times the first 200 of 100,000 made-up commits
  (`log-budget`): on a 4-core Linux VM about 600 ms, against a limit
  of a second, and 10 ms once `git commit-graph write --reachable`
  has run (about 140 ms for every branch). Writing that file is
  git's to do, by `gc` or `fetch.writeCommitGraph`; drift does not
  write it.
- **What reads git's output is tried on what git would print, not
  fuzzed.** `engine/crates/drift-git/src/property_tests.rs` makes a
  status, a log, a diff, a blame, and a file in conflict from a model
  at random (renames and copies, files in conflict, paths with spaces,
  line feeds and bytes that are not UTF-8, new, gone, and binary
  files, a mode changed, a last line with no line ending), prints
  each as git would, and asks that it reads back as the model. Then
  it cuts what it printed short at every byte, drops or repeats each
  field, and swaps its separators, and asks that nothing panics. A
  failure gives its seed and the bytes read, made smaller first;
  `DRIFT_GIT_SEED` runs that case alone. It found that a copy
  (`diff.renames=copies`) was read with no name, now fixed.
  `random_tests.rs` still hands each reader bytes at random. Still
  owed: nothing learns from what it covers, as the fuzzing section 10
  asks for does; and the worktree and stash lists are read inside
  `Repo`, where these tests do not reach. A diff's name that git
  quotes (one with a `"`, a `\`, or a control character) is read as
  the name it is, which tests with git itself show, but these tests
  do not yet print such names.
- **A name that is not UTF-8 is shown as best it can be** and cannot
  be staged by that name.
- **A locked worktree** can be removed without unlocking it first:
  `git.worktree_remove` asks, saying why it was locked, and once told
  it was asked about removes it with `git worktree remove -f -f`. The
  editor shows that question as it shows the others.

**M9 - Flow.** Section 7.7.
Exit: for small deliberately vulnerable fixture apps (Flask and Express
to start), drift finds the known source-to-sink paths and no path in the
fixed variants where the call is removed; paths export to SARIF.

Built to its exit: the engine's half and the editor's (section 7.7,
[flow.md](flow.md)). The exit is
`engine/crates/drift-flow/tests/apps.rs`: a small Flask
app and a small Express app written to be wrong, read by the catalogs
the packs really have, in which every way from a request to SQL, a
shell, a file's path, and a template is listed and has to be found,
no more and no fewer; the same apps with those calls taken out, in
which none may be; and each written out as SARIF with a result to a
path. The apps are in `tests/apps` and are read, never run.

Looked at in the running app, on the Flask fixture: Find Flows said
"5 paths, in 3 files" and listed the five, the first open; Next Step
put the caret on the source in `app.py` with a dot beside its line
and another beside the sink's; Show Flow Graph drew the four routes
that read a request along the top and what they call under them, and
choosing `run` went to it in `db.py`. Looking changed three things.
A path's row and a step's row each had everything on one line, cut
to a few letters in a panel that wide: a path's row is now two lines
and a step's three, each with the row's width. The graph's second
row was in the order its functions were found, so its lines crossed:
a layer is now in the order of what reaches it. And the graph's
window was a fixed size with scroll bars it did not need: it is now
the size of its graph. Marking a name and writing out were not tried
there, the fixtures being files this repository keeps; tests do
both.

Done since, in the editor:
- **What is listed is as the folder is.** A change under the folder,
  or a save, looks again: a second after the last change, once for
  however much changes together, never while a look is under way, and
  at most ten seconds after the first change. The path that is open
  stays open, and a look nobody asked for says what it found only if
  that is not what was found before.

Done since, in the engine:
- **Files are read several at a time, and a file that has not changed
  is not read again.** `make bench` holds a look to limits over
  twelve thousand made-up files (9,000 Python, 3,000 JavaScript, 47
  MB): the first look, 4 s; a look after it, with nothing changed or
  with one file changed, 1.2 s. Before, each took 4.1 s; now the
  first takes about 1.0 s and one after it about 0.2 s.
- **The SARIF is held to the SARIF 2.1.0 schema**, vendored as OASIS
  publishes it. No JSON Schema library was taken on: the schema uses
  a dozen words, and the test checks each itself and refuses a schema
  that uses another.

Still owed by the editor's use of flow:
- **A change that is typed and not saved** does not make the list
  again: a look reads it as it is in the editor, when a look is made.
- **The folder's rules are changed on disk.** A `.drift/flow.toml`
  that is open in a tab and not saved is not what is changed, by
  marking or by these.

Done since, of what the editor's use of flow owed:
- **The graph picks out the path the list is on.** Its boxes and
  lines are drawn strongly and the rest dimmed, and the step the list
  is at is in the caret's color, a box for a source or a sink and a
  line for a hop. Clicking a line selects the hop that makes it, of
  the path that is picked out if it has one there and of the first
  that has if not, opens that path in the list, and shows the hop's
  line in the editor. In the graph the arrows step along the path
  and Escape gives the editor the keyboard. `FlowGraph` keeps each
  path's way through it and the hops that make each line.
- **A mark is taken back from a window, and a rule switched off and
  on from the list of rules.** Remove a Mark lists what is marked;
  choosing a rule in What Flow Looks For switches it off, and the
  rules switched off are listed over those in force, to switch on.
  Both change `.drift/flow.toml` as text (`FlowRules`): the rule that
  marking made is taken out, or one name put in or taken out of
  `disable`, and every comment, the order, and the spacing of the
  rest stay as written; a `disable` laid out a name to a line stays
  so. A look is made again, and the list of rules comes back as it
  now is. Drift's own TOML reader does not write and does not read
  arrays of tables, so this is not built on it: it finds where the
  tables start, minding a query's brackets inside a string that goes
  on over lines, and reads only a rule's own keys and `disable`.
- **A mark is of the one definition, where that is asked for.** Mark
  This Definition finds the one thing the name at the caret is, by
  the folder's index of names (the one the caret is on, the only one,
  or one chosen from several), and asks `flow.mark` for a mark of it
  (`defined`: its file and line), which the engine makes and answers
  for. It is listed in Remove a Mark with where it is, apart from a
  mark of the name alone, and is taken back whole.
- **A rule that is switched off is listed with its language and its
  kind**, as `flow.catalog` now says them, one row for each language
  that has a rule of that name. A name in `disable` that no rule has
  is still listed, by itself, to be taken out.
- **The dot in the margin has room of its own.** The margin is wider
  by what the padding and the space before the numbers do not already
  give the marks at its outer edge: nothing at the usual padding, a
  few points where there is little. A test holds the dot clear of a
  five-figure number at paddings from none to 24.
- **The open path is marked in every file it passes through.** Each
  step's line is tinted across in the color of what the step is, as
  well as dotted in the margin, in every document of the window that
  is one of the path's files, open then or opened later; the step the
  list is on is tinted more strongly, and the strong tint moves with
  the list. The engine keeps where each line is as it keeps a
  feature's marks (`marks.set`, under `drift.flow`, a name no feature
  can have), so a mark stays on its text through edits and through
  the list moving. Which lines in which file, and which is the
  stronger, is `FlowMarks`. The marks go when the path is closed, the
  flow panel gives the side up or is put away, what was found is
  forgotten, or the folder closes. Not looked at in the app: the
  tests read the tint back from what a pane draws.
- **Test files are left out.** A look read every file of a language
  with a catalog, so a Go folder's `*_test.go` handlers and helpers
  were sources, hops and sinks. Each pack now says which of its files
  are tests (`[tests]` in `language.toml`: whole names and folders'
  names, docs/packs.md), and a look does not read them, so a path
  through one is gone. A folder's own `.drift/flow.toml` turns them
  back on with `tests = true`, and `flow.start` takes `tests` for one
  look; there is no global setting, as there is none for any other
  flow rule. `flow.poll` says `tests_left_out`, and the panel's
  summary says "3 test files left out". Rust's inline
  `#[cfg(test)]` modules are still read with their file. Not looked
  at in the app.

Still owed by the engine's half:
- **The engine does not ask a language server itself.** A look takes
  what a server said calls reach (`flow.start` with `calls`), and the
  shell has to gather it with `lsp.call_hierarchy` first; nothing in
  the editor does yet, and no bound or timeout is on the asking.
- **Imports are read for Python and JavaScript only**, for the whole
  file: a local function of an imported name does not hide the
  import, a method of an imported class is still matched by name, and
  TypeScript's `import x = require()` and re-exports are not read.
- **Calls are found by the catalog's own queries, not from the symbol
  index**, which keeps what files define and not what they call. So
  a folder is parsed once for the index and again for a look.
- **Every file is still read from disk for every look**, to see
  whether its text has changed; what is kept goes when the folder is
  closed; and the bench's folder is made up, and warm.
- **Go, Rust, and Bash have catalogs of calls only.** In Go a gin
  call with a key that is not a literal is read as SQL; Rust's
  extractors are sources by type, but `query!` macros are not sinks;
  in Bash a function's own `$1` is a source too. A Rust path
  (`db::run`) is matched by its last name.
- **A fix that checks a value is not seen**: there is no value
  tracking and no catalog of sanitizers, which the plan has as
  "later". The fixed fixture apps take the call away.
- **Only a script with no extension is read by its `#!` line.** A
  script named `deploy.cgi`, whose extension no pack knows, is not.

**M10 - Open the extension API.**
`make feature` scaffolder and `docs/extending.md` are finished; the
command and event bus is served on a Unix socket; `drift ctl <command>`
drives a running IDE.
Exit: a sample feature written outside the repo adds a command and a
panel to a running drift without rebuilding it.

Built to its exit ([extending.md](extending.md)). The exit is a test,
`Tests/DriftCoreTests/SampleFeatureTests.swift`: `Scripts/feature.sh`
makes a feature in a folder outside the repository, the feature is run
as the program it is against drift's listening end with an engine
behind it, and its command and its panel are there; its command is
run and it is told, and shows an item in its panel; a row is chosen
and it is told which; `drift ctl` lists and runs its command from
outside; and when it stops, what it added goes. Nothing of drift is
built between any of those.

What there is:
- **The socket** (`ControlSocket`): lines of JSON over a Unix socket
  at `~/Library/Application Support/drift/ctl.sock`, or where
  `DRIFT_SOCKET` says, or beside the session file when that is kept
  elsewhere. Its file is the user's alone and a connection from
  another user is closed unread. `control.socket = false` stops it.
- **The commands** (`ControlServer`): every engine command, passed
  through as it is; the shell's own (`app.windows`, `app.open`,
  `app.say`, `app.commands`, `app.run`); and the ones that add to
  drift (`feature.register`, `feature.unregister`, `panel.set`,
  `panel.show`). What a program changes in the engine is shown in
  the windows at once.
- **Features** (`Features`): a feature's commands and panels belong
  to the connection that added them and go when it closes. They are a
  Features menu, which is there only while it has something in it,
  and so are in the palette; a panel is a list or a text down the
  side of a window, on a folder or not.
- **`drift ctl`**: `Sources/drift-ctl`, in the app at
  `Contents/Helpers`, run by the `drift` launcher. One command, its
  answer as JSON, and a status that says which of four things
  happened.
- **`make feature`**: `Scripts/feature.sh` and the templates under
  `Scripts/feature`: a Python 3 program with no dependencies, its own
  tests against a stand-in for drift, and a README.

Looked at in the running app, with a feature the scaffolder made in a
folder outside the repository: Features > Add to Todo list put "Item
1" in a panel down the side and said so in the status line; `drift
ctl app.run` added two more from a terminal; clicking a row and
pressing Return marked it done; stopping the program took the menu
away and gave the side back to the folder's tree; `drift ctl
app.open` put a scratch file in the window, `edit.insert` wrote in
it, and the words were there without the window being touched; and
`app.run app.quit` ended drift and took the socket's file with it.
Looking changed two things: a panel that its program asks to be shown
no longer takes the keyboard from whoever is typing, and an answer
with nothing in it is printed as `{}` and not over three lines.

Two faults were found by running the tests over and over, not by any
one test failing when it was written. One was the tests' own: one
that made no window could run first and find no application. The
other was the socket's: a connection that had ended was closed, and
then shut down by its descriptor's number by a socket that was
stopping, after the number had become another connection's; one run
in about fifteen, some unrelated program was told drift had gone.
Nothing is now done to a descriptor by number unless it is in the
list of what is open, with the lock held, and the listener is closed
by the one thread that waits on it. A hundred and sixty runs since
have had no failure. The test written to provoke it never failed
itself, before or after: it made the others fail more often.

A third was found by reading the socket's code again, with no test
failing at all: drift writes answers and events from the thread its
windows are on, and a program that had stopped reading would have
stopped them for good. A program that takes nothing for two seconds
is now let go, and a test holds that the sending comes back.

Done since, each with tests written first:
- **drift starts features** (`FeatureFolder`, `FeatureRunner`): each
  folder in `~/.config/drift/features` (or `DRIFT_FEATURES_DIR`)
  whose `feature.toml` has `run` is run from its folder once drift
  listens and knows the person's search path, with `DRIFT_SOCKET`
  set. One that stops is started again, at once if it had run ten
  seconds, otherwise after a wait that doubles from a second to a
  minute; that it did not start is said once in the status line and
  the log, with the last line it wrote to standard error; and they
  are stopped when drift quits or stops listening. `make feature`'s
  `feature.toml` is the one drift reads.
- **A feature's command has a key** if `keys.toml` gives it one by its
  id. A line naming no command of drift's is kept for a feature when
  it is a feature's command's shape and starts with none of drift's
  names; the key is on the item in the Features menu.
- **Events**: `events.subscribe` asks for any of `doc.opened`,
  `doc.saved`, `doc.closed`, and `caret.moved`, which the windows
  tell the control channel of. The caret is said where it comes to
  rest, a fifth of a second after it stops, and not where it already
  was. `make feature`'s feature asks for saves, and adds an item for
  each file saved.
- **`app.run` is answered when the command is done**: a menu command
  when the shell has done it, a feature's when the feature sends
  `command.done` with the `run` number its event carried (refused
  `feature_gone` if it goes first). `"wait": false` is the old
  answer on handing over. `make feature`'s feature says when it is
  done.
- **Every command is described** (`commands.describe`, over the
  socket and from `drift ctl`): what it takes, each parameter with
  its kind and whether it is needed; what it gives, in words; the
  permission a feature needs to send it; and what a window must take
  in again after it. The engine's 168 are in `drift-kernel`'s
  `describe.rs`, written beside the commands and held to them by
  tests: a command with no description fails, and each parameter
  described is put to its command, left out and of the wrong kind,
  to see that it is read as described. `docs/commands.md` is the
  descriptions written out, and a test fails when it is not. The
  shell's fifteen are described in the same shape, and a test reads
  the server's source for a case that has none.
- **A window takes in only what a program could have changed.** A
  command that only reads has no window do anything; one that names
  a document or a view has the windows that show it take that
  document in; the rest have every window take in everything, as all
  once did. Timed in a test on four windows of three tabs, a hundred
  commands cost the windows' thread 252 ms and 163 ms in two runs
  when each had everything taken in, 35 ms and 25 ms when each named
  one document, and nothing when each only read.
- **A feature has permissions** (`read`, `edit`, `files`, `git`,
  `run`), which its `feature.toml` lists. drift gives each feature it
  starts a token in `DRIFT_TOKEN`; the feature gives it back
  (`connection.identify`), and from then on a command outside its
  permissions is refused `not_allowed`, saying what it needs and what
  it has, with nothing done. A `feature.toml` that says nothing of
  permissions allows everything, as before. A program that gives no
  token does as it always could, unless `control.require_token` is
  set, when it is refused everything; the user's own token is kept
  beside the socket, for the user alone, and `drift ctl` gives it.
  `docs/extending.md` says what this does not keep out, which is any
  program that means harm.
- **`app.run` stops waiting on a feature** after half a minute, or
  the `timeout` the call gives, and answers `timed_out`. The feature
  is not stopped.
- **A command with nothing to say is answered `null`** over the
  socket. It was answered as refused, with the command done: found
  by the test of what windows take in.

- **Trees, tables, and forms are panel kinds** (`Features.Kind`,
  `FeatureList`, `FeatureListView`). A tree's items have `children`
  and may say they are `open`; a person opens and closes rows with
  the arrows or a click, and that outlasts the feature setting the
  tree again. A table has `columns` and `rows` of `cells`. A form has
  `fields` (text, check, choice) drawn as the system's own controls
  and a button; pressing it sends the feature `panel.submitted` with
  what each field holds, and what a person typed outlasts the feature
  setting the form again.
- **A status item** (`status.set`): a few words of a feature's at the
  end of every window's status line, gone when it says nothing or
  goes.
- **Marks** (`marks.set`, and the engine's `marks.set` and
  `marks.list` in `drift-kernel/src/marks.rs`): a coloured dot in the
  margin of a line, with a note the pointer is told. Each is a
  tracked range over its line's text (layer 3), so it follows edits
  and undo; a window asks where they are after each change, and only
  while some feature has marks. They are a feature's by its name, and
  go when it goes.
- **Settings**: `[settings]` in a feature's `feature.toml` declares
  them with defaults, `[features.<id>]` in config.toml gives a
  person's values, and `FeatureSettings.resolve` lays one over the
  other, leaving out and reporting what is not the default's kind or
  not declared. The feature is told them in the answer to
  `feature.register` and by `settings.changed` when they change.
- **The features folder is read again when it changes**
  (`FeatureFolder.watch`, `FeatureRunner.update`): a feature put in
  is started, one taken out is stopped, one run another way is run
  that way, and one that is as it was is left running.
- **A feature's command is listed with its key** in `app.commands`,
  when keys.toml gives it one.
- **`make feature`'s feature shows each**: its items as a tree and a
  table, a form that adds one, a status item that counts what is
  left, a mark on a saved file until its item is done, and two
  settings.
- **A window asks for marks only when they moved, and a reload is
  told to the feature.** A pane keeps the revision of the marks it
  draws; the pane on the document in front is left alone while
  `doc.info` names that revision, and any other is asked with `since`.
  A window that reads a file again draws the marks where the engine
  put them, and each feature with marks there is sent `marks.changed`
  with the ones it still has.

Still owed:
- **Diff and graph are not panel kinds.** A table's columns cannot be
  sorted or sized by a person; a form has text, checks, and choices
  and no other field.
- **A feature draws marks in the editor and nothing else**: no
  highlights of its own, no text between lines. A mark cannot be
  clicked, and neither can a status item. A line two features marked
  shows one dot; a line that is a step of the open flow path shows
  that and not a feature's mark.
- **A pane on another document than the one in front is asked about
  its marks after every change**, with the revision it has, and is
  answered that nothing moved; the pane on the document in front is
  not asked at all unless its marks' revision moved. Timed in the
  engine with 10,000 marks in 100,000 lines (`tests/marks.rs`; a
  4-core Linux machine in the cloud, not this Mac): setting them
  23 ms, listing them 28 ms, a key typed 2.3 ms with them there, and
  `marks.list` with `since` when nothing moved 5 microseconds. Not
  timed: drawing them.
- **A feature is told its marks changed only when a window reads the
  file again** (`marks.changed`): not when an edit takes a marked
  line away, and not when a replace across files reads a document
  again that no window reloads.
- **A feature cannot give its command a default key**, only
  `keys.toml` can.
- **A feature drift does not start declares no settings drift can
  read**: it is told what `[features.<id>]` holds, unchecked.
- **The features folder is watched with everything under it**: a
  feature that writes files in its own folder has the folder read
  again each time, which changes nothing but is work.
- **A feature is told four things besides its own commands and
  panels**: that a document was opened, saved, or closed, and where
  the caret came to rest. Not that text was typed, the selection
  changed, or git's state did; it can ask, and is not told.
- **Permissions hold a feature that keeps to them and no other
  program.** A feature runs as the user: it can do without drift
  what drift refuses it, read the user's token, or give none.
  Nobody is asked before a `feature.toml` is believed, a file that
  says nothing of permissions allows everything, and there is none
  narrower than the five: not one folder, not one document. A
  command that would lose work answers with its question first, and
  a program can answer it itself.
- **What a command gives is described in words.** Its parameters are
  held to the command by tests; its result is not, and a parameter a
  command reads that is not needed and not described is seen by no
  test.
- **A command that does not name its document has every window take
  everything in**: git's, a search's replacing, a pin. And
  `git.poll` and `lsp.poll` hand each event over once, so a program
  that polls takes what a window was waiting for.
- **A menu command run with `app.run` is not timed out**, only a
  feature's; and a feature whose command timed out is not told.
- **That a connection from another user is refused has no test**: a
  test cannot be another user.
- **In-repo features** (a `features/` folder of crates behind a
  `Feature` trait, with generic panels the engine describes) were not
  built. Section 6 says what is there instead.

## 10. Testing and CI

- **Behavior first.** Each slice starts from a written contract and a
  failing test; the test is not changed to make the code pass.
- **Engine:** unit tests; property tests (rope against a plain string
  model; edit then undo is identity); fuzzing for the rope and for every
  parser of outside input (git output, LSP frames, Ghostty config);
  snapshot tests for highlighting; fixture repos for project detection,
  git, and flow; a scripted fake language server.
- **Shell:** view models live in AppKit-free DriftCore and are unit
  tested; rendered lines are compared against reference images; end to
  end tests drive the app through its command bus.
- **`make check`** is the one canonical gate: cargo fmt, clippy with
  warnings as errors, cargo test, benchmarks against budgets, swift
  build, swift test, shellcheck, assemble the app.
- **CI:** berg-runner (`.berg-runner/ci.yaml`), as ghostgrid does. The
  engine has no macOS-only code outside small adapters (file watching),
  so it builds and tests in a Linux container: format, clippy, the
  packs' grammars, the pinned Python and TypeScript language servers,
  and every engine test. The app is checked by `make check` on a Mac.
  The job's steps were first run by hand on 2026-12-01 (Docker on this
  Mac, linux/aarch64): 1020 tests passed. The Mac runs one test more,
  which is the Mac's alone by `cfg` (writing to a server that has gone,
  `drift-lsp/tests/broken_pipe.rs`). On 2026-12-05 it ran on x86-64 in
  a container with 2 CPUs, 2 GB and no capabilities: 1394 tests passed,
  the real-server tests for Python and TypeScript included, with memory
  at 1.3 GB at most. Clippy flagged `Matcher` there
  (`large_enum_variant`: memchr's `Finder` is bigger on x86-64), now
  allowed with the reason. CI has run it on every push to `main` since
  then.

## 11. Risks

| Risk                                                     | What we do about it                                   |
|----------------------------------------------------------|-------------------------------------------------------|
| Quick Look cannot edit, take keys, or open the app       | Measured in spike 1; hand-off by notification to a running drift; opt-in Finder Space mode as fallback |
| A custom text engine is a lot of surface (IME, emoji, fallback fonts, accessibility) | CoreText does shaping; IME is in M1; right-to-left and VoiceOver editing are deferred, not designed out |
| Two toolchains and an FFI seam                           | Narrow seam, generated protocol types, engine tested alone in CI |
| Call resolution in Python and TypeScript is imprecise    | Every hop labeled with how it was resolved; fixtures with known answers; never presented as proof |
| No Apple Developer ID                                    | Spikes 1 and 3 passed self-signed on this Mac; other Macs and real downloads are untested and may need a one-time approval; a Developer ID removes this risk |
| The numbers come from one very fast Mac                  | M1 turns the spike's benchmark into gates with headroom; re-measure on any slower Mac you use |
| Language servers must be installed per language          | Packs declare the install command; the symbol index covers the gap |
| Size of the whole build                                  | Every milestone is usable on its own; M1-M5 is the point where drift replaces your editor |

## 12. Questions that do not block M0

1. Do you have, or want, an Apple Developer ID? It decides signing in M2
   and removes the main Quick Look risk.
2. Answered 2026-12-01: brettbergin/drift on GitHub is private. The
   updater then needs a token ([releasing.md](releasing.md)).
3. Do you want vim keys? The command system allows it; it is not planned.
4. Does work need Ruby or anything else not on this Mac? That sets pack
   and catalog priority after Python and TypeScript.

Raised by the spikes, needed by M6:

5. Should drift take `.ts` previews away from the system's video
   previewer? Real `.ts` videos would then come to drift too.
6. Should drift preview files with no extension? It can only claim all of
   them, text and binary alike.
7. May drift keep a small agent running in the background so the preview's
   Edit button always has something to hand the file to?

## 13. How we work in this repo

- Branches are `brettbergin/<short-slug>`; implementation happens in
  worktrees, not the primary checkout.
- `make check` passes before any push. Two failed CI fix attempts, stop
  and report.
- Nothing is pushed, published, or released without you saying so.
