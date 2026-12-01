# Spike 1: Quick Look

Run 2026-11-29 on macOS 27.2.1, Apple M5 Max, Xcode 27.2. Code:
`Sources/DriftQuickLook`, `Resources/QuickLook`, `Scripts/spike-ql-*`.

The spike's code is gone: M6 replaced the extension with the real
preview and took out the probe (`SpikeProbe`) and the `Scripts/spike-*`
helpers this report names. They are in the history before M6. What M6
built on these findings, and what it found in its turn, is in
[PLAN.md](../PLAN.md), sections 7.9 and 9.

## Answer

The space-bar preview works, self-signed. The hand-off works, but not the
way the plan assumed.

- **Loads without a Developer ID.** An extension assembled by
  `Scripts/bundle.sh` and signed ad hoc is accepted by macOS and draws the
  preview in Finder.
- **It gets every source type it names exactly.** macOS keeps plain text
  (`.txt`) and HTML for itself; everything else tested went to drift,
  including `.ts` and files with no extension.
- **The preview cannot open the app.** Its sandbox refuses to open a
  `drift://` URL. It can post a notification, and a running drift shows a
  window about 8 ms after the click.
- **The preview does not get the keyboard.** Finder keeps it. The Edit
  button works with the mouse.

So section 7.9 of the plan stands with two changes: the hand-off goes by
notification to a drift that is already running, and a keyboard route has
to come from Finder, not from inside the preview.

## How it was tested

- **Matrix:** `Scripts/spike-ql-matrix.sh` previews each fixture with
  `qlmanage -p`. The extension reports each file macOS hands it; no report
  means macOS gave the file to something else.
- **Finder:** the real thing, driven through the app's Finder access:
  select a file, press Space, look at the Quick Look window, click Edit.
  Done for `.rs` and `.c`. The other types were only run through qlmanage.
- **Hand-off timing:** three runs with the app running, timestamps from
  both processes.

## File types

Type is what macOS assigns the file. "drift" means drift's extension was
asked to draw it.

| File          | Type macOS assigns                 | Drawn by | Note                          |
|---------------|------------------------------------|----------|-------------------------------|
| `.py`         | public.python-script               | drift    |                               |
| `.rs`         | com.brettbergin.drift.rust-source  | drift    | macOS has no type; ours       |
| `.go`         | com.brettbergin.drift.go-source    | drift    | macOS has no type; ours       |
| `.ts`         | public.mpeg-2-transport-stream     | drift    | macOS calls it video; see 4   |
| `.tsx`        | com.microsoft.typescript           | drift    | only once named exactly       |
| `.js`         | com.netscape.javascript-source     | drift    |                               |
| `.json`       | public.json                        | drift    |                               |
| `.yaml`       | public.yaml                        | drift    |                               |
| `.toml`       | public.toml                        | drift    | only once named exactly       |
| `.md`         | net.daringfireball.markdown        | drift    |                               |
| `.sh`         | public.shell-script                | drift    |                               |
| `.swift`      | public.swift-source                | drift    |                               |
| `.c`          | public.c-source                    | drift    |                               |
| `.css`        | public.css                         | drift    |                               |
| `.xml`        | public.xml                         | drift    |                               |
| `.log`        | com.apple.log                      | drift    | only once named exactly       |
| `Dockerfile`  | public.data                        | drift    | no type at all; see 5         |
| no extension  | public.data                        | drift    | no type at all; see 5         |
| `.txt`        | public.plain-text                  | macOS    | claimed, never offered        |
| `.html`       | public.html                        | macOS    | claimed, never offered        |

## Findings

1. **Assembly and signing.** A SwiftPM executable linked with
   `-e _NSExtensionMain`, wrapped in an `.appex` by `bundle.sh`, signed ad
   hoc with sandbox entitlements. No Xcode project was needed. A rebuilt
   dev copy must be registered again (`make register`) or macOS keeps its
   old record and stops loading it.
2. **Type matching is exact.** Claiming `public.source-code` or
   `public.text` did not bring their child types: `.tsx`, `.toml`, and
   `.log` went to macOS until their own identifiers were listed. The
   extension's list therefore has to name every type, which means it must
   be generated from the language packs.
3. **Types macOS lacks have to be declared.** `.rs` and `.go` had no type
   until the app declared one. Packs must carry these declarations too.
4. **`.ts` can be had, at a cost.** macOS types every `.ts` file as an
   MPEG-2 video stream and our own declaration for the extension loses.
   Claiming the video type works: drift is asked. But then a real `.ts`
   video also comes to drift, which cannot play it or pass it back.
5. **Files with no type can be had, at a cost.** Claiming `public.data`
   brings `Dockerfile`, `Makefile`-style names, and any extensionless
   file, text or binary. drift would have to tell text from binary itself.
6. **macOS keeps plain text and HTML.** No claim changed that.
7. **Hand-off.** From the sandbox, `NSWorkspace.open` and the extension
   context's `open` both returned false. A distributed notification gets
   through: the app received it in under 1 ms and had the window up 6 to
   10 ms later (debug build, three qlmanage runs and one from Finder). It
   only works if drift is running. Today's empty app takes about 110 ms
   from launch to a visible window (`Scripts/spike-launch-time.sh`, median
   of 10, release build).
8. **Keyboard.** With the panel open in Finder, a key press went to Finder
   and changed the selection. The preview never became first responder. A
   key press after focusing the preview's text did not reach the preview's
   key handler either, but that test is inconclusive (the text view may
   have swallowed it). Treat the preview as mouse-only.
9. **Preview time.** 0.3 to 3.2 ms to read and show these tiny files; the
   first call in a fresh extension process is the slow one. The 100 ms
   budget for a 1 MB file was not tested: there is no highlighter yet.
10. **Running the app registers the extension.** macOS registered a dev
    build's extension as soon as the app ran, even started from a
    terminal, making it this Mac's previewer for the claimed types.
    Ordinary builds therefore leave the extension out; `make register`
    builds with it and registers it, `make unregister` removes every copy.
11. **System log.** Nothing drift's processes wrote with `os_log` or
    `NSLog` appeared in `log show` or `log stream` on this Mac. The cause
    is unknown (`log config` needs root). The spike used notification
    probes instead (`SpikeProbe`). Check logging before M1 relies on it.

    Looked into in M1. The lines arrive; nothing in the log's
    configuration was in the way. Tried on the same Mac with a marked
    line written every way: `os_log` and `Logger` lines whose text is
    marked public are in `log show` and `log stream` at the default,
    error and fault levels; the same lines without the mark, and every
    `NSLog` line, are there with `<private>` in place of their text, so
    a search for the text finds nothing; info lines need `--info`; debug
    lines are not kept; and the app's process is `Drift`, so
    `process == "drift"` matches nothing. The spike's own logging code
    was never committed, so which of these it was cannot be shown. drift
    now reports through `DriftLog` (subsystem `com.brettbergin.drift`),
    which a test reads back. This was tried from the app and from a
    plain process, not from inside the sandboxed extension.

## Security notes

- The hand-off request, by URL or by notification, can be sent by any
  local process. It only names a file; `QuickEditRequest` accepts one
  exact shape and the app checks the file exists. A notification is also
  heard by any local process, so the path being edited is visible to them.
  M6 should look at a private channel (an XPC service with a mach-lookup
  exception) before this ships.
- `SpikeProbe` broadcasts what the extension is doing. It is off except
  for the spike's fixture folder and must be removed in M6.
- A registered build is this Mac's previewer for the claimed types. The
  spike leaves none registered, and ordinary builds cannot register one
  (finding 10).

## Not tested

- Any other Mac, or a downloaded build under Gatekeeper.
- Every type in Finder itself (only `.rs` and `.c`; the rest via qlmanage).
- A keyboard route through Finder: with drift as the default app for a
  type, the panel's own "Open with" button would name drift, and Finder's
  Open command should work while the panel is up. Expected, not run.
- Large files, and preview time with real highlighting.

## What this changes in the plan

- **7.9 hand-off:** notification to a running drift, not a URL. drift
  needs a small always-on agent (login item), or the first Edit click of a
  session has to launch the app some other way. Decide in M6.
- **7.9 keyboard:** no key inside the preview. Options, in order of
  preference: make single files opened from Finder land in Quick Edit and
  let Finder's Open do the work; or the opt-in mode where drift takes
  Space in Finder (Accessibility permission).
- **Packs:** each language pack lists its macOS type identifiers and any
  type declarations; `bundle.sh` generates both plists from the packs.
- **Open decisions for you:** take `.ts` away from the video previewer
  (finding 4)? Preview extensionless files (finding 5)?
