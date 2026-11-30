# drift

A native macOS IDE with a Rust engine and a Swift (AppKit) shell, built
from scratch: no Electron, no webview, no borrowed editor component.

Status: M0 is done. The skeleton builds and three spikes are answered:
Quick Look, the render loop, and self-update all work, self-signed, on the
one Mac they were tried on ([docs/spikes](docs/spikes)). `make run` opens
a glass window that shows the engine's version. There is no editor yet;
that is M1. The build plan is [docs/PLAN.md](docs/PLAN.md).

## Build and run

Needs macOS 14+, Xcode (Swift 6.2+), and Rust through rustup
(`brew install rustup`, then `rustup toolchain install stable`; the pinned
compiler in `rust-toolchain.toml` is fetched on first build).

```bash
make run     # debug build, assemble build/drift.app, open it
make test    # engine tests (cargo) and shell tests (swift)
make check   # lint + tests + release app + smoke check
```

Build through make, not bare `swift build`: make builds the Rust engine
first and stages `libdrift.a` where the Swift package links it.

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

- `engine/`: the Rust workspace. `drift-kernel` is what features build on;
  `drift-ffi` is the C ABI and builds `libdrift.a`.
- `Sources/CDrift`: the C header for that ABI.
- `Sources/DriftCore`: AppKit-free Swift with unit tests.
- `Sources/DriftUI`, `Sources/Drift`: the AppKit views and the app.
- `Sources/drift-updater`: the helper that swaps the app bundle during an
  update.
- `Sources/DriftQuickLook`: the Finder space-bar preview. Ordinary builds
  leave it out; `make register` builds with it and makes drift this Mac's
  previewer for source files, `make unregister` undoes that.
- `Scripts/bundle.sh`: assembles `build/drift.app` and stamps its version
  from the engine's.

Code marked "M0 spike" (`drift-spike-text`, `Sources/DriftUI/Spike`, the
`Scripts/spike-*` helpers) exists to reproduce the spike reports and is
removed as M1, M2, and M6 replace it.

The name: ice drifts, and so does data through a program.
