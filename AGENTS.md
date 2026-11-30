# Working in this repository

drift is a native macOS IDE: a Rust engine (`engine/`) linked into a
Swift/AppKit shell (`Sources/`). Read [docs/PLAN.md](docs/PLAN.md) before
changing anything; it holds the decisions, the architecture, and the
milestone you are in.

## Commands

| Command      | What it does                                                    |
|--------------|-----------------------------------------------------------------|
| `make check` | The canonical gate: lint, every test, release app, smoke check, benchmark |
| `make test`  | Engine tests (cargo) and shell tests (swift)                     |
| `make lint`  | rustfmt check, clippy with warnings as errors, shellcheck        |
| `make run`   | Debug build of `build/drift.app`, opened                         |
| `make smoke` | Launch the built app, check its window, exit (needs a GUI login) |
| `make fmt`   | Apply rustfmt                                                    |
| `make bench` | Measure the built editor against its limits (a window scrolls for a few seconds, twice: unwrapped, then wrapped) |
| `make register` / `make unregister` | Add or remove drift as this Mac's Quick Look previewer |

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
  a case where the file is read, and a row in `docs/config.md`; a test
  compares the last two.
- **Keep logic out of AppKit.** Anything testable lives in `DriftCore`
  (Swift) or the engine (Rust); `DriftUI` and `Drift` stay thin.
- **One version.** `engine/Cargo.toml` `[workspace.package]` is the only
  place the version is written; `Scripts/bundle.sh` stamps it into the app.
- **Docs are plain ASCII**, conclusion first.
- **Running the app changes this Mac if it carries the Quick Look
  extension.** macOS registers the extension as soon as the app runs.
  Ordinary builds leave it out; only build with `DRIFT_QUICKLOOK=1` (or
  `make register`) on purpose, and run `make unregister` afterwards.
- **Do not trust the system log.** On the Mac M0 was built on, `os_log`
  and `NSLog` output from drift never appeared in `log show`. Until that
  is understood, observe through return values, files, or `SpikeProbe`.
- **Spike code is temporary.** Anything marked "M0 spike" is there to
  reproduce a report in `docs/spikes/`; replace it, do not build on it.

## Workflow

- Branches are `brettbergin/<short-slug>`. Work in a worktree, not the
  primary checkout.
- `make check` passes before any push. Nothing is pushed, published, or
  released without the owner saying so.
- CI is berg-runner (`.berg-runner/ci.yaml`): the engine on Linux. The app
  is checked by `make check` on a Mac.
