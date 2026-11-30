# drift

A native macOS IDE with a Rust engine and a Swift (AppKit) shell, built
from scratch: no Electron, no webview, no borrowed editor component.

Status: planning. Nothing is built yet. The build plan is
[docs/PLAN.md](docs/PLAN.md).

What it is for:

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

The name: ice drifts, and so does data through a program.
