# drift architecture

One Rust engine serves the native editors and the standalone checker.
Keep policy evaluation in that engine so the same rules and input files
give the same answer in every client.

See the [roadmap](roadmap.md) for delivery order, [release notes](releases/)
for shipped changes and [AGENTS.md](../AGENTS.md) for repository rules.

## 1. Entry points

| When you change | Start in |
| --- | --- |
| A command or its JSON contract | [drift-kernel](../engine/crates/drift-kernel/src/) |
| Text storage, selections or undo | [drift-rope](../engine/crates/drift-rope/) and [drift-buffer](../engine/crates/drift-buffer/) |
| Parsing, folder search or language servers | [drift-syntax](../engine/crates/drift-syntax/), [drift-workspace](../engine/crates/drift-workspace/) or [drift-lsp](../engine/crates/drift-lsp/) |
| Repository operations | [drift-git](../engine/crates/drift-git/) |
| Call analysis and rule evidence | [drift-flow](../engine/crates/drift-flow/) |
| Which tree to check, policy signatures or Git hooks | [drift-gate](../engine/crates/drift-gate/) |
| Optional model requests and task review | [drift-chat](../engine/crates/drift-chat/) |

## 2. Desktop shells

On macOS, [DriftCore](../Sources/DriftCore/) wraps the engine and owns
testable view models. [DriftUI](../Sources/DriftUI/) handles AppKit,
CoreText and text input. Swift calls the static Rust library through
[the C header](../Sources/CDrift/drift.h) and [drift-ffi](../engine/crates/drift-ffi/).
Keep the ABI and command mirrors in sync as described in [the engineering rules](../AGENTS.md#rules).

On [Linux](linux.md), [drift-shell](../linux/crates/drift-shell/) holds
the models and [drift-gtk](../linux/crates/drift-gtk/) handles GTK,
Pango and input methods. Its separate Cargo workspace calls the Rust
kernel directly so the shared engine builds without GTK.

The [Windows preview](windows.md) calls the same kernel and shares
models with drift-shell. The native shell owns Win32 windows, input,
Direct2D drawing and DirectWrite text layout.

## 3. Documents and views

The engine owns the text. Each pane has a view of a document with its own
selections. An edit through one view moves the other views' cursors with
the text. The persistent rope tracks bytes, lines and UTF-16 units so the
editor, parser and language servers can address the same range.

A window can hold multiple folders. [Workspace ownership](workspaces.md#ownership-contracts)
determines which open buffer, folder or Git checkout a command may change.

## 4. Commands and rendering

Keep the engine in process. Edits and viewport reads run synchronously on
the UI thread. The shell shapes visible text and draws the style runs.
Workers use snapshots, threads and channels for longer operations. A
client starts a job, retains its ID and polls for results without waiting
in the input path.

Menus and the palette dispatch [named actions](keys.md). The kernel
describes [engine commands](commands.md) and their effects. External
features use the [local control socket](extending.md). A new language
usually needs [pack data](packs.md) alone.

## 5. Dependency policy

drift owns the editor, search, analysis, protocol clients, Git integration,
updater and extension API. Add a row and rationale before introducing a
dependency outside this list.

| Area | Allowed dependency and reason |
| --- | --- |
| Native UI | AppKit, CoreText and Metal on macOS. GTK 4, Pango and libadwaita via gtk4-rs on Linux. Use platform windows, shaping and input methods with drift's own editor view. |
| Windows UI | Microsoft's `windows` and `windows-numerics` Rust bindings for typed handles and COM lifetimes in the native shell. |
| Windows installer | NSIS 3 with an amd64 Unicode stub packages the portable ZIP as a per-user installation. It is a build tool only. |
| Windows language servers | The existing `sha2` crate checks the pinned Node ZIP. System curl and tar fetch and unpack it. |
| Parsing and search | Tree-sitter runtime and grammars for syntax, `regex` and `memchr` for matching, `ignore` for ignore files, `unicode-segmentation` for grapheme boundaries. |
| Protocols | Serde for JSON and TOML, `toml_edit` to preserve comments and ordering in policy edits. `lsp-types` is allowed for definitions. |
| Persistence | Bundled SQLite through `rusqlite` for concurrent Flow cache access, shared settings and separate private chat history. |
| Git and seals | Installed Git for repository behavior and `ssh-keygen` for SSH signatures. Keys stay with the owner. |
| Updates | URLSession and CryptoKit on macOS. Blocking `ureq` with rustls and system roots, `sha2` and the system's `gpgv` on Linux for download and verification. |
| Optional chat | The pinned native Copilot SDK runtime for subscription access and browser sign-in over a separate process's JSON-RPC pipes, system curl for direct APIs, Keychain, Secret Service or Windows Credential Manager for credentials. Keep these out of the gate. |
| File icons | Material Icon Theme data for recognizable file types. See [credits](../icons/NOTICE.md). |

Do not introduce an async runtime, Electron, Tauri, webviews, GPUI, egui,
Qt, Monaco, CodeMirror, Scintilla, Sparkle, libgit2 as the Git engine,
or LSP frameworks such as tower-lsp. Keep NSTextView, GtkTextView and
GtkSourceView out of the editor implementation.

## 6. Policy boundary

[Flow](flow.md) collects evidence. The [gate](gate.md) selects the
revision and base, validates authority, compares findings and reports
the result. An editor can inspect unsaved buffers. A commit check must
be reproducible from its Git inputs. A provider outage must leave both
editing and enforcement available.

## 7. Build and distribution

Use the [Make targets](../AGENTS.md#commands) to stage the engine before
linking Swift. [Release packaging](releasing.md) supplies the checker,
packs and grammars for each platform. The macOS Quick Look extension
needs its own resources because its sandbox cannot read the enclosing
app's copies. The original experiments cover [preview handoff](spikes/quick-look.md),
[rendering](spikes/render.md) and [update recovery](spikes/update.md).

## 8. Performance budgets

These are product targets on Apple silicon. The measured regression
limits live in [the Mac benchmark checks](../Scripts/bench-check.py),
[Linux checks](../Scripts/linux-bench.sh) and the Rust examples invoked
by [Make](../Makefile). See [editor validation](editor-validation.md)
for the procedure, hardware and results.

| Operation | Target |
| --- | --- |
| Launch to usable window | 150 ms |
| Keystroke to pixels | 8 ms |
| Scroll 100,000 lines | No dropped frames |
| First paint of a 1 GB file | 1 s |
| Reparse and recolor after an edit | 2 ms typical |
| Filter 500,000 paths | 16 ms per key |
| Literal search in a 1 GB checkout | First results in 50 ms, complete in 1 s |
| Quick Look preview up to 1 MB | 100 ms |
| First log page over 100,000 commits | 1 s |
| Git status refresh | Never block typing |
