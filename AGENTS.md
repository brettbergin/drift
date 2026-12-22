# Working in this repository

drift is an editor (Mac and Linux) and a provider-neutral commit gate
that hold a codebase's foundations still while agents change what is
around them: one sanctioned way to do each common thing, found from the
effects code has at the edge of its runtime, held by the gate, and
sealed by its owners ([docs/capabilities.md](docs/capabilities.md),
[docs/assertions.md](docs/assertions.md), [docs/gate.md](docs/gate.md)).
The editor's other features (Flow's paths, git, language servers, the
rest) are built on the same engine.

It is a Rust engine (`engine/`) with two shells: Swift/AppKit on the Mac
(`Sources/`) and GTK4 on Linux (`linux/`, docs/linux.md); `drift check`
and `drift gate` are the engine without a window (`engine/crates/drift-gate`).
Read [docs/PLAN.md](docs/PLAN.md) before changing anything; it holds the
decisions, the architecture, and the milestone you are in.

## Commands

| Command      | What it does                                                    |
|--------------|-----------------------------------------------------------------|
| `make check` | The canonical gate: lint, every test, release app, its packs, smoke check, benchmark |
| `make test`  | Engine tests (cargo) and shell tests (swift)                     |
| `make lint`  | rustfmt check, clippy with warnings as errors, shellcheck        |
| `make run`   | Debug build of `build/drift.app`, opened                         |
| `make smoke` | Launch the built app, check its window, exit (needs a GUI login) |
| `make fmt`   | Apply rustfmt                                                    |
| `make bench` | Measure the built editor against its limits (a window scrolls for a few seconds, twice: unwrapped, then wrapped), the space-bar preview of a megabyte against its own, then the file finder, the search of a folder, and the index of what a folder defines against theirs (the first run writes a 1 GB folder and an 85 MB one under `build/bench`), then a look for flows against its own (needs `make grammars`) |
| `make grammars` | Fetch and build each language pack's tree-sitter grammar into `build/grammars` (needs the network the first time; `make test` and the app builds run it) |
| `make notices` | Write `THIRD_PARTY_NOTICES.txt` again: every crate linked into the engine with its license files, and the grammars' notice; `make test` and CI fail while it is out of date |
| `make icons` | Write `icons/` again from the icon theme at the version `Scripts/icons.py` pins (needs the network; only for a change of version or of the names drift adds) |
| `make logs`  | What drift has reported to the system log in the last ten minutes (`MINUTES=60` for an hour) |
| `make check-update` | Real self-updates against a local feed: installs, refusals, a rollback (builds four release apps with hidden test windows) |
| `make release` | Build and sign a release into `dist/`; publishes nothing (see `docs/releasing.md`) |
| `make register` / `make unregister` | Add or remove drift as this Mac's Quick Look previewer |
| `make feature NAME=x` | Start a feature in `features/x`, or under `DIR=`: a program outside drift that adds commands and panels to a drift that is running (`docs/extending.md`) |
| `make linux-check` | drift for Linux (`linux/`, docs/linux.md): fmt, clippy, tests, the gate as it is installed (`make linux-gate-check`: `drift check` and `drift gate` from a scratch prefix, a breaking commit refused in a scratch repository), and a smoke run that types into the GTK app under a virtual display and saves. Not part of `make check`; `make linux-run FILE=x` runs it |
| `make cask-check` | Holds the Homebrew cask (`Casks/drift.rb`) and the script that writes each release into it (`Scripts/cask.sh`) to what they say; runs anywhere, without `brew` (docs/releasing.md, Homebrew) |
| `make pack-check` | Holds the language packs `build/drift.app` carries to the checkout's, by digest, as Linux's and the gate's tarball's are held (`Scripts/packs.sh` is the one place that says which ship; docs/gate.md, The pin) |
| `make action-check` | Holds the CI action (`.github/actions/drift-check`) to the release it says it runs: the one the checked folder's seal records (docs/gate.md, The pin), read from a real seal made with a throwaway key; runs anywhere |
| `make linux-update-check` | Real self-updates of a Linux tarball install against a local feed signed with a throwaway key: installs and each refusal |
| `make linux-bench` | drift for Linux measured against its limits under a virtual display: a release build's editor scrolls, jumps and types, unwrapped then wrapped, then the Markdown preview of a megabyte, the file finder, the search of a folder, the index of names and a look for flows (the first run writes about 1.4 GB under `build/bench`; needs `make grammars`); `NO_LIMITS=1` to only see the numbers |

Always build through make. Bare `swift build` links whatever engine was
staged last and does not notice Rust changes. Rust comes from rustup
(`brew install rustup`); the Makefile finds cargo without a PATH change, and
`rust-toolchain.toml` pins the compiler.

## Rules

- **The seam is narrow.** `Sources/CDrift/drift.h` and
  `engine/crates/drift-ffi/src/lib.rs` change together. Bump `ABI_VERSION`
  (drift-kernel) and `Engine.expectedABI` (DriftCore) on any incompatible
  change. Nothing unwinds across the boundary.
- **Dependencies.** Section 5 of the plan lists what may be borrowed. Adding
  anything else needs a line in that table and a reason.
- **Tests come first.** Write the contract test, watch it fail on the
  assertion, then implement. Do not change an expectation to get green.
- **A menu item is a command.** Add one to the list in
  `Sources/DriftUI/Commands/MainMenu.swift` with an id and a default
  key, and to the table in `docs/keys.md`; a test compares the two. The
  palette and the keys file pick it up from there.
- **A setting is a line in a list.** Add one to `Settings`
  (`Sources/DriftCore/Settings.swift`): a property, an entry in `all`,
  a case where the file is read, a row in `docs/config.md`, and a field
  in `SettingsCatalog` (`Sources/DriftCore/SettingsCatalog.swift`) so
  the Settings window shows it; tests compare them.
- **Keep logic out of AppKit.** Anything testable lives in `DriftCore`
  (Swift) or the engine (Rust); `DriftUI` and `Drift` stay thin.
- **One version.** `engine/Cargo.toml` `[workspace.package]` is the only
  place the version is written; `Scripts/bundle.sh` stamps it into the app.
- **Docs are plain ASCII**, conclusion first.
- **Running the app changes this Mac if it carries the Quick Look
  extension.** macOS registers the extension as soon as the app runs,
  and takes in which files the app opens. `make app`, `make debug`,
  and `make check` leave both out; `make install` and `make release`
  put them in, which is what installing drift means. Only build with
  `DRIFT_QUICKLOOK=1` (or `make register`) on purpose, run `make
  unregister` afterwards, and do not start the app in the same second
  as a preview: macOS kills a plug-in it is still taking in.
- **Report through `DriftLog`.** `DriftLog.problem` and `DriftLog.note`
  (`Sources/DriftCore/DriftLog.swift`) write to the system log and to
  standard error; `make logs` reads the log, and a test reads it back.
  Every line is public, so nothing from a document and no document's
  path goes in one: put what might hold either in a problem's `detail`,
  which only standard error sees. Do not log any other way. The system
  log shows `<private>` in place of text it was not told is public
  (`os_log` with a plain `%@`, `Logger` without `privacy: .public`, all
  of `NSLog`), leaves info lines out of `log show` without `--info`, and
  does not keep debug lines; and the app's process is `Drift`, with a
  capital. Each of these makes a line look as if it never arrived, which
  is what M0 saw (`docs/spikes/quick-look.md`, finding 11).
- **A source or a sink is a line in a pack's `flow.toml`**, or in a
  folder's own `.drift/flow.toml` (`docs/flow.md`). Flow follows calls,
  and what is handed on at each only by name, roughly; it proves
  nothing, and says so wherever it reports: do not word a path
  as a finding that data arrives. The apps under
  `engine/crates/drift-flow/tests/apps` are written to be wrong and
  are read, never run: do not install, start, or import them, and do
  not "fix" the vulnerable ones.
- **Only the owner publishes.** `make publish` puts a release on
  GitHub, where every installed drift picks it up, and `make
  release-key` makes the key releases are signed with. Do not run
  either; write the change, run `make check-update`, and say what is
  ready.
- **A language's server is the one its pack names.** `[lsp]` in a
  pack's `language.toml` says which programs serve the language and
  how a person gets each (`docs/packs.md`). drift starts one it finds.
  It gets one itself only as a pack's `provide` says, at the version
  pinned there or in `servers/npm`, into its own folder
  (`ServerSupply`), and only when it is found nowhere: install nothing
  any other way from code, and nothing from a test, whose feed and
  tools are its own scripts (`ServerSupplyTests`). Tests run against the scripted server (`drift_lsp::fake`), and
  against a real one only if it is already there
  (`engine/crates/drift-kernel/tests/lsp_real.rs`).
- **Nothing waits on a language server.** An `lsp.*` request answers
  with a number and its answer is an event (`lsp.poll`). `lsp.wait` is
  for tests.
- **Nothing waits on git either, and git is the one already here.** A
  `git.*` command answers with a number and its answer is an event
  (`git.poll`); `git.wait` is for tests. `drift-git` runs the installed
  git and reads only what git prints for programs. Its tests make
  their own repositories in temporary folders and run git with an
  environment of their own (`tests/common`): a test never touches this
  repository and never reads this Mac's git settings.
- **What cannot be undone is asked about first, in the engine.** A
  `git.*` command that would lose work that is in no commit does
  nothing without `"confirmed": true` and answers with the question to
  ask, saying what would be lost. Write a new one the same way, with a
  test that asking changes nothing. Nothing may tell git to force a
  push except with `--force-with-lease`.
- **What a program outside drift can ask is in `docs/extending.md`.**
  The socket (`ControlSocket` and `ControlServer`, in DriftCore)
  carries every engine command as it is, so a new engine command needs
  nothing there but its description: what it takes and gives, the
  permission a feature needs to send it (`access`), and what a window
  must take in again after it (`changes`), in
  `engine/crates/drift-kernel/src/describe.rs`. A test fails without
  one; `docs/commands.md` is written from them (`DRIFT_WRITE_DOCS=1
  cargo test -p drift-kernel --test describe`). A command that is the
  shell's to do (`app.*`) or that adds to drift (`feature.*`,
  `panel.*`) is a case in `ControlServer`, a description in
  `Control.shellCommands`, and a row in that document; a test holds
  the three together. Whoever can open the socket and gives no token
  can do what the user can: it stays the user's alone, and nothing
  may listen anywhere wider. Permissions hold a feature that keeps to
  them, not a program that means harm: do not word them as more. A test listens on a socket of its own in a temporary
  folder, never at `~/Library/Application Support/drift/ctl.sock`,
  which a drift the owner is running may hold; a drift started with
  `DRIFT_SESSION_FILE` listens beside that file for the same reason.
- **A language's files are previewed because its pack says so.** The
  types the Quick Look extension is offered, the types the app
  declares, and what it opens are built into the bundle from the
  packs' `[types]` tables (`Scripts/bundle.sh`, `make pack-types`). Do
  not write a type into a property list by hand.

- **A file's picture in the tree is a line in a table.** `icons/` is
  written by `Scripts/icons.py` from the icon theme it pins
  (`docs/icons.md`): add a name there, not in `icons/icons.json`, and
  not in Swift. Which picture a name gets is `FileIcons` (DriftCore);
  a language's files get theirs through the pack that detects them.
  Pictures from anywhere else need a license a public repository may
  carry and a credit in `icons/NOTICE.md`.

- **drift is held by its own gate.** `.drift` says where a program
  may be started, where SQLite is opened, and where a socket and HTTP
  are used; `engine/.drift` and `linux/.drift` that a new crate is
  recorded, and where `ureq` is called (docs/gate.md, drift's own
  repository). A commit that breaks one is refused by the hooks and
  in CI: use the sanctioned place the message names. Do not edit `.drift/flow.toml`, `.drift/accepted.toml`,
  `.drift/effects.lock`, `.drift/owners` or `.drift/seal` to get past
  it: a change there counts only once an owner has sealed it, and
  sealing is the owner's alone.

## Workflow

- Branches are `brettbergin/<short-slug>`. Work in a worktree, not the
  primary checkout.
- `make check` passes before any push. Nothing is pushed, published, or
  released without the owner saying so.
- CI is berg-runner (`.berg-runner/ci.yaml`): the engine on Linux. The app
  is checked by `make check` on a Mac.
