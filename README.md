<h1 align="center">drift</h1>

<p align="center">
  <b>A native macOS code editor that traces how data moves through your program.</b><br>
  A Rust engine linked into a Swift/AppKit app. No Electron, no webview, no borrowed editor component.
</p>

<p align="center">
  <a href="https://github.com/brettbergin/drift/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/brettbergin/drift?label=release"></a>
  <img alt="macOS 14 or later" src="https://img.shields.io/badge/macOS-14%2B-informational">
  <img alt="Rust engine" src="https://img.shields.io/badge/engine-Rust-orange">
  <img alt="Swift and AppKit app" src="https://img.shields.io/badge/app-Swift%20%2F%20AppKit-blue">
</p>

<p align="center">
  <a href="#install">Install</a> |
  <a href="#features">Features</a> |
  <a href="#flow-from-source-to-sink">Flow</a> |
  <a href="#configuration">Configuration</a> |
  <a href="#build-from-source">Build</a> |
  <a href="#architecture">Architecture</a> |
  <a href="#contributing">Contributing</a>
</p>

![Find Flows on a small Flask app, then F9 walking one path from request.args through two calls to cursor.execute, the editor following into each file](docs/images/demo.gif)

<p align="center"><i>Find Flows on a small Flask app, then F9 walks one path from <code>request.args</code> to <code>cursor.execute</code>.</i></p>

<!-- TODO screenshots. Only real captures go here; add each file under
     docs/images/ and a line beside the section it belongs to.
       docs/images/git-history.png Show History with its graph
       docs/images/update.png      the Update button in the status line
     The captures in docs/images/ other than editor.png are drawn by a
     test (Tests/DriftUITests/ReadmeCaptureTests.swift):
       DRIFT_CAPTURE_DIR=$PWD/docs/images swift test --filter ReadmeCaptures
-->

## Why drift

Most editors are a browser wearing an editor's clothes. drift is the
other thing: one macOS process, where a keystroke is a synchronous call
into a Rust engine and back within the same frame. The text storage,
the layout and drawing, the LSP client, the git layer, the search, the
indexes, and the updater are all written for it. What is borrowed is
narrow and replaceable: tree-sitter, a regex engine, the `ignore`
crate, serde.

On top of that editor sits the feature drift is named for. **Flow**
finds the call paths from where a stranger's data enters a program
(a request, an argument, the environment) to where it must not arrive
unchecked (SQL, a shell, `eval`, a file path, a template), and walks
you along each one with the editor following. Ice drifts, and so does
data through a program.

## Features

**Flow analysis, from source to sink**
- Find Flows lists every path by calls from a source to a sink, with a
  trust score for each hop. F9 and Shift+F9 walk a path step by step.
- Draws the paths as a graph, and writes them out as a Markdown report
  or as SARIF 2.1.0.
- Catalogs for Python, JavaScript, TypeScript, TSX, Go, Rust, and Bash.
  A folder adds its own sources and sinks in `.drift/flow.toml`.

**An editor written from scratch**
- Multiple cursors, an undo tree, input methods, files in any common
  encoding, soft wrap, folding, and bracket matching.
- Tabs, and windows split into panes with Ghostty's split keys.
- A command palette (Cmd+Shift+P). Every menu item is a named command
  whose key you can change.
- An unsaved document survives quitting: it is there, still unsaved,
  the next time drift starts.

![drift editing its own source: the file tree, breadcrumbs, Swift colored from a language pack, and the status line with the git branch](docs/images/editor.png)

**Projects and workspaces**
- Open a folder and drift works out what kind of project it is and
  which tasks it can run (Cmd+Shift+B): Makefile targets, package
  scripts, the usual build and test commands.
- Several folders in one window. Add Folder to Window, or
  `drift --add <folder>`, puts a service beside the library it uses.
  Go to File, Go to Symbol, Find in Files, and Run Task cover all of
  them. There are no workspace files: the session remembers.
- A file tree with a picture for each kind of file
  ([docs/icons.md](docs/icons.md)), a fuzzy file finder (Cmd+P), and
  breadcrumbs.

![One window on two folders, shop-api and shop-lib, each a top row in the file tree](docs/images/workspace.png)

**Search**
- Find and replace in a document (Cmd+F) and across folders
  (Cmd+Shift+F), with results listed as they are found and a preview of
  what every replacement would write.
- Pins keep a term picked out in every file in a color of its own: pin
  three names and follow them through the code.

**Languages**
- Seventeen languages colored by tree-sitter from language packs. A
  pack is a folder of data, so adding a language needs no code.
- An index of what every file defines answers Go to Definition (F12),
  Find References (Shift+F12), and Go to Symbol in Folder (Cmd+Opt+O)
  at once, with no language server.
- An LSP client for the rest: diagnostics, hover, completion, rename,
  quick fixes, formatting, callers and callees, implementations. drift
  starts the servers you already have installed. For Python,
  TypeScript, JavaScript, HTML, CSS, JSON, Go, and Ruby it gets the
  server itself the first time a file needs one and none is installed
  (Go and Ruby with the Go and the Ruby 3 you have), at a version it
  pins, into its own folder.
- Markdown Preview (Cmd+Shift+V) draws a Markdown file as you type,
  in a tab of its own beside it: drag it between panes like any tab.
  It scrolls with the file, to the part at the top of the editor.

![A README's Markdown text on the left and its Markdown Preview on the right](docs/images/markdown.png)

**Git**
- The branch in the status line, change marks in the margin and the
  tree, and a changes panel (Ctrl+Shift+G) to stage, unstage, discard,
  and commit by file or by the single change under the caret.
- Branches, stashes, tags, submodules, fetch, pull, and push; the log,
  a drawn history graph, a file's history and changes, blame, and the
  reflog.
- A worktree manager: each worktree opens in a window of its own.
- drift runs the git you already have. Anything that would lose
  uncommitted work asks first, and a forced push is always
  `--force-with-lease`.

![The changes panel with one file staged and two not, and change marks in the margin of the file open beside it](docs/images/git.png)

**At home on a Mac**
- Press Space on a source file in Finder for a preview in its language,
  with an Edit button that opens a small Quick Edit window.
- A Settings window (Cmd+,) for everything: themes, font, keys, syntax
  colors, language servers, and a folder's own settings and
  architecture rules.
- `drift --wait` makes drift your git editor.
- Releases are signed, notarized by Apple, and update themselves from
  an Update button in the status line.

**Extensible**
- `drift ctl <command>` runs any drift command from a terminal.
- A feature is a program outside drift, in any language that can open a
  socket and write JSON, that adds commands, panels, status items, and
  margin marks to a running drift without drift being rebuilt.

## Install

drift needs macOS 14 or later on Apple silicon.

1. Download `drift-<version>.dmg` from the
   [latest release](https://github.com/brettbergin/drift/releases/latest).
   There is nothing to build.
2. Open it and drag `drift.app` onto the `Applications` folder beside it.
3. Open drift from `/Applications`. Releases are signed with a
   Developer ID and notarized, so Gatekeeper opens it without a warning.

The release also carries `drift-<version>.zip`, the same app zipped;
it is what installed copies update from, and works as well by hand.

The version that is running is always at the left of the status line
(`v0.1.16`). From then on drift keeps itself current. It asks GitHub for a newer
release when it starts and once an hour, and says "New version
<version> available" in the status line; clicking it installs the
update and relaunches. drift > Check for Updates asks at once. An
update is installed only if its signature matches the key the running
app carries, and if the new version fails to start the old one is put
back. `updates.check = false` in `config.toml` stops it asking by
itself.

### Linux

drift for Linux runs on Ubuntu 24.04 or later and Debian 13 or later
(GTK 4.14 and libadwaita 1.5), on x86-64 and arm64. Add its apt
repository and install it:

```bash
curl -fsSL https://brettbergin.github.io/drift/drift.gpg | sudo tee /usr/share/keyrings/drift.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/drift.gpg] https://brettbergin.github.io/drift stable main" | sudo tee /etc/apt/sources.list.d/drift.list
sudo apt update && sudo apt install drift
```

apt keeps it current with the rest of the system. drift also asks for
a newer release by itself, says "New version <version> available" in
the status line, and Check for Updates offers to run apt for you (it
asks for your password) or copies the command. Elsewhere, unpack
`drift-<version>-linux-<arch>.tar.gz` from the
[latest release](https://github.com/brettbergin/drift/releases/latest)
anywhere you can write and run `drift/bin/drift`: that copy updates
itself in place, checking each update against the release key first.

### The command line launcher

`Scripts/drift` in this repository is a small shell script that drives
the installed app. `make install` puts it in `~/.local/bin`; with a
downloaded release, copy it anywhere on your `PATH`.

```bash
drift                  # bring drift forward, starting it if needed
drift file...          # open each file as a tab of the window in front
drift folder           # open a window on the folder
drift --add folder     # add the folder to the window in front
drift --wait file      # return when the file's window is closed
drift ctl app.windows  # run a command in the drift that is running
```

```bash
git config --global core.editor "drift --wait"
```

On Linux the `drift` binary does this itself (`make linux-install`):
`drift ctl` and `drift --wait` talk to the drift that is running over
its socket, and `--wait` starts one if none is (docs/linux.md).

## Flow, from source to sink

Open a folder and choose Flow > Find Flows. drift reads the folder on
background threads and lists what it finds down the side:

- **A path** is a source, some hops, and a sink. A hop is a call, a
  value handed back to a caller, or a function written inside another.
- **Each hop says how it was worked out**: by an import, by name (and
  among how many candidates), or by what a language server said. That
  gives each hop, and each path, a trust score from 0 to 1.
- **F9 walks the open path** toward its sink and Shift+F9 back toward
  its source. Every line of the path is tinted in every file it passes
  through.
- **Show Flow Graph** draws every path, a box for each function.
- **Mark as a Source** and **Mark as a Sink** take the name at the
  caret and write a rule into the folder's `.drift/flow.toml`.
- **Write Out as SARIF** gives you something other tools can read.

![The list of paths with the SQL path open: its source, two calls, and its sink, and the source and current call tinted in the editor](docs/images/flow.png)

![Show Flow Graph: a box for each function, the open path picked out from list_products through search to find_products](docs/images/flow-graph.png)

Once a folder has been looked through, drift looks again by itself when
a file under it changes. Test files are left out unless you ask for
them.

Flow is reachability, not proof. It follows calls, and what is handed
on at each only by name, roughly, so a path says "what this function
reads can be handed, by these calls, to that query". It does not say the data arrives, or arrives unchecked,
and it knows nothing of sanitizers. [docs/flow.md](docs/flow.md) has
the rules it follows, its bounds, and what it does not do.

## Configuration

drift's files live in `~/.config/drift/` (`$XDG_CONFIG_HOME/drift` if
that is set; `DRIFT_CONFIG_DIR` names the folder outright). None of
them is needed, and the Settings window (Cmd+,) writes them for you
when you press Apply. Each is read again the moment you save it, and a
mistake is reported with its line and changes nothing else.

| File | Holds | Reference |
|---|---|---|
| `config.toml` | Settings: the look, updates, language servers, git, soft wrap, the control socket | [docs/config.md](docs/config.md) |
| `keys.toml` | A key for any command | [docs/keys.md](docs/keys.md) |
| `theme.toml` | A color or a slant for any syntax role | [docs/theme.md](docs/theme.md) |
| `themes/` | Themes of your own, a file each | [docs/config.md](docs/config.md#themes) |
| `features/` | Features drift starts by itself | [docs/extending.md](docs/extending.md) |

A folder can carry rules of its own:

| File | Holds | Reference |
|---|---|---|
| `.drift/flow.toml` | The folder's sources and sinks, and the rules it switches off | [docs/flow.md](docs/flow.md) |
| `.drift/servers.toml` | Settings for the folder's language servers. It cannot say how a server is started, so opening someone else's folder never chooses what runs on your machine | [docs/config.md](docs/config.md) |

### keys.toml

```toml
# A command and its key.
file.revert = "cmd+shift+r"

# Or grouped under the part before the dot.
[pane]
split_right = "cmd+\\"
zoom = "f6"

# An empty key leaves a command with none.
[selection]
add_cursor_above = ""
```

### config.toml

```toml
[editor]
soft_wrap = true

[updates]
check = false

[servers.clangd]
command = ["clangd", "--offset-encoding=utf-8", "--background-index"]

[servers.pyright.settings.python.analysis]
typeCheckingMode = "strict"
```

### .drift/flow.toml

```toml
disable = ["Template rendering"]   # switch rules off, by name
tests = true                       # look through test files too

[[sink]]
name = "Our own shell"
kind = "command"
symbols = ["run_shell", "*.run_shell"]

[[source]]
name = "The queue"
kind = "queue"
language = "python"
query = "(call function: (identifier) @f (#eq? @f \"take\")) @source"
```

### The look

Theme, font, padding, and cursor are in Settings > Appearance (the
`appearance` table of `config.toml`). drift comes with eleven themes
and reads your own from `~/.config/drift/themes`, and `theme.toml`
changes the color of any syntax role. Cmd+= and Cmd+- change the text
size until drift quits, and Cmd+0 puts it back.

### Languages and language servers

The packs under [`packs/`](packs) cover Bash, C, CSS, Dockerfile, Go,
HTML, JavaScript, JSON, Make, Markdown, Python, Rust, Swift, TOML, TSX,
TypeScript, and YAML. A file in any other language is still painted:
strings, numbers, comments, and brackets.

Each pack names the language servers that serve it: clangd, gopls,
pyright, pylsp, rust-analyzer, sourcekit-lsp,
typescript-language-server, and others. drift starts one it finds on
your machine. One that is missing is named in the status line with the
command that installs it. [docs/packs.md](docs/packs.md) says how to
add a language.

## Build from source

You need:

- macOS 14 or later on Apple silicon
- Xcode with Swift 6.2 or later
- Rust through rustup: `brew install rustup`, then
  `rustup toolchain install stable`. The compiler pinned in
  `rust-toolchain.toml` is fetched on the first build.
- [shellcheck](https://www.shellcheck.net), for `make lint` and
  `make check`: `brew install shellcheck`

```bash
git clone https://github.com/brettbergin/drift.git
cd drift
make run        # debug build of build/drift.app, opened
make install    # release app into /Applications, launcher into ~/.local/bin
```

Always build through make, not bare `swift build`: make builds the Rust
engine first and stages `libdrift.a` where the Swift package links it.
The first build fetches each language pack's tree-sitter grammar at the
commit the pack pins, which needs the network.

| Command | What it does |
|---|---|
| `make run` | Debug build of `build/drift.app`, opened |
| `make test` | Engine tests (cargo) and app tests (swift) |
| `make lint` | rustfmt check, clippy with warnings as errors, shellcheck |
| `make check` | The gate: lint, every test, the release app, a smoke check, and the benchmarks |
| `make bench` | Hold the editor, the finder, the search, the index, and flow to their limits |
| `make install` / `make uninstall` | Put the release app and the `drift` launcher in place, or take them out |
| `make logs` | What drift has reported to the system log lately |
| `make feature NAME=todo` | Start a feature from a working template |
| `make release` | Build, sign, and notarize a release into `dist/` |

`make check` needs a logged-in GUI session: a window opens and scrolls
by itself for a few seconds. Its first run writes about a gigabyte of
made-up files under `build/bench`.

`make release` and `make publish` are for cutting releases, and need a
release key, a Developer ID, and notary credentials of your own;
[docs/releasing.md](docs/releasing.md) covers them. A fork that ships
its own releases signs them with its own key.

## Architecture

```
+---------------------- drift.app (one process) -----------------------+
|                                                                      |
|  Swift app (AppKit)                                                  |
|    windows, the editor view (CoreText), palettes, panels, menus      |
|    text input (NSTextInputClient), the updater's UI                  |
|                         |                    ^                       |
|        sync calls       |                    |   events (async)      |
|        edit, viewport   v                    |   diagnostics, hits   |
|  ------------------- C ABI: libdrift.a (the seam) ------------------ |
|                                                                      |
|  Rust engine                                                         |
|    kernel: documents, named commands, events, jobs                   |
|    rope, buffer, syntax, workspace, search, lsp, git, flow           |
|                                                                      |
+-----------+---------------------+------------------------------------+
            |                     |
      language servers           git
      (child processes)     (child process)
```

- **The engine is in-process.** Typing is a synchronous call into Rust
  and back in the same frame.
- **The seam is narrow.** Two hot-path calls pass plain C structs:
  apply an edit, and fetch the text and style runs for the visible
  lines. Everything else is one `send(command)` call and one event
  callback. Tests compare the Rust and Swift sides of the command list
  in both directions.
- **Background work reads snapshots.** The rope is persistent, so a
  snapshot is a pointer copy. Parsing, search, indexing, and flow run
  on worker threads and never block typing.
- **Everything is a command.** Menus, keys, the palette, `drift ctl`,
  features, and tests all invoke the same named commands.
  [docs/commands.md](docs/commands.md) lists every one.
- **No async runtime.** Threads and channels.

| Path | What it is |
|---|---|
| `engine/crates/drift-rope` | Text storage: a persistent rope that counts bytes, UTF-16 units, and lines |
| `engine/crates/drift-buffer` | An open document: cursors, editing commands, the undo tree, reading and writing files |
| `engine/crates/drift-syntax` | Language packs, tree-sitter parsing, and what each piece of text on screen is |
| `engine/crates/drift-workspace` | An open folder: its tree, its files, the fuzzy matcher, project detection |
| `engine/crates/drift-lsp` | The language server client: transport, a server's life, reading its answers |
| `engine/crates/drift-git` | The git layer: runs the installed git and reads what it prints for programs |
| `engine/crates/drift-flow` | Flow: paths from sources to sinks, the catalogs, the report and SARIF writers |
| `engine/crates/drift-kernel` | The engine itself: open documents, named commands, the viewport the app draws |
| `engine/crates/drift-ffi` | The C ABI; builds `libdrift.a` |
| `packs/` | One folder for each language: how to tell its files, its grammar's source, its queries, its flow catalog |
| `Sources/CDrift` | The C header for the ABI |
| `Sources/DriftCore` | Swift with no AppKit, and unit tests: the engine session, settings, update logic, the control socket |
| `Sources/DriftUI` | The editor view, its window, and every panel |
| `Sources/Drift` | The app: menus, opening files, launch |
| `Sources/DriftQuickLook` | The Finder space-bar preview |
| `Sources/drift-updater`, `drift-wait`, `drift-ctl` | Helpers inside the app bundle: swap the bundle during an update, serve `drift --wait`, serve `drift ctl` |
| `Scripts/` | Bundling, releasing, benchmarks, and the `drift` launcher |

[docs/PLAN.md](docs/PLAN.md) is the full design: the decisions, the
dependency policy, the performance budgets, and what each milestone
built and still owes.

## Extending drift

```bash
make feature NAME=todo DIR=~/.config/drift/features
```

That makes a working feature, in Python 3 and nothing else, which drift
starts by itself: it adds commands to a Features menu and the palette,
a panel, a status item, and marks in the margin. A feature declares the
permissions it wants, and can be written in anything that can open a
socket and write JSON. [docs/extending.md](docs/extending.md) has the
protocol.

## Status

drift is young: version 0.1, and moving quickly. Expect rough edges.

- macOS only, Apple silicon only.
- Flow follows calls, and values only by name, roughly: it proves nothing.
- No debugger, no built-in terminal, no remote editing, no notebooks,
  and no right-to-left text.
- Language servers are yours to install.

## Documentation

| Document | Covers |
|---|---|
| [docs/flow.md](docs/flow.md) | Flow: what a path is, catalogs, a folder's rules, the commands |
| [docs/workspaces.md](docs/workspaces.md) | Several folders in one window |
| [docs/config.md](docs/config.md) | Every setting, and language server settings |
| [docs/keys.md](docs/keys.md) | Every command and its default key |
| [docs/theme.md](docs/theme.md) | Every syntax role and its color |
| [docs/packs.md](docs/packs.md) | Language packs, and adding a language |
| [docs/extending.md](docs/extending.md) | Features, `drift ctl`, the socket, permissions |
| [docs/commands.md](docs/commands.md) | Every engine command: what it takes and gives |
| [docs/releasing.md](docs/releasing.md) | Signing, notarizing, publishing, and how an update installs |
| [docs/PLAN.md](docs/PLAN.md) | The design and the milestones |

## Contributing

Issues and pull requests are welcome. Until a license is chosen (see
below), please open an issue before starting on anything large.

- Read [AGENTS.md](AGENTS.md) first. It holds the repository's rules,
  for people as much as for coding agents.
- **Tests come first.** Write the test, watch it fail on the assertion,
  then implement. Do not change an expectation to get green.
- **`make check` passes before a pull request**, on a Mac. CI runs only
  the engine's half on Linux: formatting, clippy, and the cargo tests.
- **Keep logic out of AppKit.** What can be tested lives in the engine
  or in `DriftCore`.
- **A menu item is a command, and a setting is a line in a list.** Each
  has a row in its document, and a test holds the two together.
- **A new dependency needs a reason.** The dependency policy is section
  5 of [docs/PLAN.md](docs/PLAN.md).
- A new language is a pack ([docs/packs.md](docs/packs.md)), and a new
  source or sink is a line in a pack's `flow.toml`. Neither needs Rust
  or Swift.

## License

<!-- TODO: choose a license and add a LICENSE file. -->

No license has been chosen yet. Until one is added, the source is here
to read and build, and the usual copyright rules apply.

The language packs' queries began as the queries their tree-sitter
grammars ship, which are under the MIT License (the Markdown queries
came by way of nvim-treesitter, under Apache 2.0). Where each came from
is in [packs/NOTICE.md](packs/NOTICE.md).
