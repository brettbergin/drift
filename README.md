# drift

A native macOS IDE with a Rust engine and a Swift (AppKit) shell, built
from scratch: no Electron, no webview, no borrowed editor component.

Status: the editor core (M1), self-update (M2), syntax (M3), the
workspace (M4), and search (M5) are built. drift opens, edits, and
saves real files:
multiple cursors, undo, input methods, files in any common encoding,
tabs, and windows split into panes with Ghostty's split keys.
Seventeen languages are colored from language packs, and the editor
comments, indents, selects, matches brackets, folds, and lists symbols
by what the language says. A window opens on a folder: its tree, a file
finder, what kind of project it is, and its tasks. Find works in a
document and across the folder, with replace in both and pins that
keep a term picked out everywhere. The installed app previews source
files when you press Space in Finder and opens them in a small Quick
Edit window (M6: built and measured, not yet looked at). F12 goes to
where a name is defined in the folder, by an index of what every file
defines; Shift+F12 lists where it is used, Cmd+Opt+O finds a symbol by
typing, and Ctrl+- goes back. A window on a folder starts the
language servers its languages name, if they are installed (drift never
fetches one): what they find wrong is underlined, and they are asked
where a name is defined and used, who calls it, what it is, what could
be typed, and for renames, fixes, and formatting (M7; run against
clangd and sourcekit-lsp, not yet against Python or TypeScript
servers). A window on a folder in a git repository says which branch
is checked out, marks in the margin the lines that are not as git's
index has them (F7 goes to the next), and with Ctrl+Shift+G lists what
has changed, to stage, unstage, discard, and commit by file or by the
change the caret is in. The Git menu switches, makes, and deletes
branches, stashes, fetches, pulls, pushes, lists the log and the
reflog, says who last changed a line, and lists, makes, and removes
worktrees, each of which opens in a window of its own (M8; a view of
a file's changes and a drawn graph are owed). Flow > Find Flows looks
through a folder for the ways by calls from where a request's data
comes in to SQL, a shell, a file's path, or a template: it lists
them, F9 walks one with the editor following, and they can be drawn
as a graph and written out as a report or as SARIF (M9:
[docs/flow.md](docs/flow.md); it follows calls, not values, and
resolves them by name). A program outside drift can drive it and
add to it over a socket: `drift ctl <command>` runs any command drift
has from a terminal, and a feature, which `make feature NAME=todo`
starts for you, adds commands and panels of its own to a drift that is
running, without drift being rebuilt (M10:
[docs/extending.md](docs/extending.md); a panel is a list or a text,
and drift does not start features itself). The build plan is
[docs/PLAN.md](docs/PLAN.md), which also lists what each milestone
still owes, and what the M0 spikes found is in [docs/spikes](docs/spikes).

## Build and run

Needs macOS 14+, Xcode (Swift 6.2+), and Rust through rustup
(`brew install rustup`, then `rustup toolchain install stable`; the pinned
compiler in `rust-toolchain.toml` is fetched on first build).

```bash
make run     # debug build, assemble build/drift.app, open it
make test    # engine tests (cargo) and shell tests (swift)
make check   # lint + tests + release app + smoke check
make logs    # what drift has reported to the system log lately
make feature NAME=todo   # start a feature: a program that adds to a running drift
```

Build through make, not bare `swift build`: make builds the Rust engine
first and stages `libdrift.a` where the Swift package links it.

`make install` puts the app in /Applications and a `drift` launcher in
~/.local/bin. `drift file` opens a file as a tab of the window in
front, and `drift folder` opens a window on a folder: its tree down the
side, Cmd+P to find a file, and Cmd+Shift+B to run one of the
project's tasks. `drift --wait file` returns when its window is
closed, so git can use drift as its editor:

```bash
git config --global core.editor "drift --wait"
```

Cmd+F finds in the document and Cmd+Shift+F in the folder, in a panel
where the tree was (Cmd+Shift+E brings the tree back). The arrows go
through the results and show each one; Return opens it. Type in the
replace field to see what every match would become; Replace All asks
before it writes. Cmd+Shift+H pins what is selected, so that it stays
picked out in every file in a color of its own: pin three names and
follow them through the code.

Press Space on a source file in Finder and the installed drift shows
it in its language. With drift running, the preview has an Edit
button, which opens the file in Quick Edit: a small window where
Cmd+S saves, Escape closes, and Cmd+Return makes it a full window on
the file's project. A file opened from Finder lands there too, unless
a window is already on its folder. Which files get the preview is in
each language's pack ([docs/packs.md](docs/packs.md)).

Every menu command has a name and a key you can change in
`~/.config/drift/keys.toml`; see [docs/keys.md](docs/keys.md).

Quitting does not ask about a document you never saved: its text is
kept, and it is there, still unsaved, the next time drift starts.
Closing its window does ask.

Cmd+= and Cmd+- make the editor's text bigger and smaller, with the
side, the tabs, and the status line, in every window, until drift
quits; Cmd+0 puts it back to `font-size` in your Ghostty config, which
is the size that lasts.

View > Soft Wrap (Control+Shift+Cmd+L) wraps a window's long lines to
the width of each pane. To have every window you open start that way,
put this in `~/.config/drift/config.toml`; see
[docs/config.md](docs/config.md):

```toml
[editor]
soft_wrap = true
```

A language is a folder of data under `packs/`; adding one needs no
code ([docs/packs.md](docs/packs.md)). Colors come from your Ghostty
theme, and `~/.config/drift/theme.toml` changes any of them
([docs/theme.md](docs/theme.md)).

## What it is for

- Open a folder and have the IDE work out what kind of project it is.
- Fast editing, search, and navigation over large checkouts.
- Syntax color for any language through tree-sitter language packs.
- Source-to-sink tracing: find and walk the call paths from where data
  enters a program to where it is used dangerously.
- Git and worktree management without leaving the window.
- Space bar in Finder previews a file and hands it to a quick edit window.
- An Update button that replaces the app with the newest release.
- Looks like [ghostgrid](https://github.com/brettbergin/ghostgrid): theme
  and font from your Ghostty config, glass, spring motion.

## How it is put together

- `engine/`: the Rust workspace.
  - `drift-rope`: text storage; a persistent rope that counts bytes,
    UTF-16 units, and lines.
  - `drift-buffer`: an open document: cursors, editing commands, the undo
    tree, and reading and writing files.
  - `drift-syntax`: language packs, tree-sitter parsing, and what each
    piece of the text on screen is.
  - `drift-workspace`: an open folder: its tree, its list of files,
    the matcher that finds one by typing, and what kind of project it
    is.
  - `drift-lsp`: the language server client: how messages travel, one
    server's life, and reading what servers answer.
  - `drift-git`: the git layer: it runs the git you already have and
    reads what git prints for programs.
  - `drift-flow`: flow: the ways by calls from sources to sinks, the
    catalogs that say what those are, and writing paths out.
  - `drift-kernel`: the engine: open documents, named commands, and the
    viewport the shell draws.
  - `drift-ffi`: the C ABI; builds `libdrift.a`.
- `packs/`: one folder for each language: how to tell its files, its
  grammar's source, and its queries.
- `Sources/CDrift`: the C header for that ABI.
- `Sources/DriftCore`: AppKit-free Swift with unit tests: the engine
  session, the typed document wrapper, update logic, and the control
  channel programs outside drift talk to it by.
- `Sources/DriftUI`: the editor view and its window.
- `Sources/Drift`: the app: menus, opening files, launch.
- `Sources/drift-updater`: the helper that swaps the app bundle during an
  update.
- `Sources/drift-wait`: what `drift --wait` runs: it opens files and
  returns when their windows have closed.
- `Sources/drift-ctl`: what `drift ctl` runs: one command to a running
  drift, over its socket, and its answer.
- `Scripts/feature.sh` and `Scripts/feature/`: `make feature`, which
  starts a feature in a folder of its own from these templates.
- `Sources/DriftQuickLook`: the Finder space-bar preview, which is
  `FilePreviewView` in `DriftUI` inside an extension. `make app`, `make
  debug`, and `make check` leave it out; the installed app and a release
  carry it; `make register` builds a debug app with it and makes that
  this Mac's previewer for source files, and `make unregister` undoes
  that.
- `Scripts/bundle.sh`: assembles `build/drift.app` and stamps its version
  from the engine's.

Releases and the Update button are in [docs/releasing.md](docs/releasing.md).

The name: ice drifts, and so does data through a program.
