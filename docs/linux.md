# drift on Linux

A Linux drift is a second shell over the same engine: Rust, GTK 4 and
libadwaita (gtk4-rs), in `linux/`. It reaches parity with the Mac app
milestone by milestone (L0 to L10 below), each milestone a few small
PRs. The Mac app, the engine, and `make check` do not change for it.

## Decisions

- **GTK 4 and libadwaita are the platform, as AppKit is on the Mac.**
  They give windows, header bars, menus, popovers, the file chooser,
  dark and light, input methods, and accessibility. They are not a
  framework choice in the sense of PLAN.md section 5: the editor is
  still ours. It is a widget of our own that draws with Pango through
  `GtkSnapshot` and takes text through `GtkIMContext`, as the Mac's
  draws with CoreText and takes text through `NSTextInputClient`.
  `GtkTextView` and GtkSourceView are never the editor, for the same
  reason `NSTextView` is not.
- **The engine is linked as Rust, not through the C ABI.** The shell
  depends on `drift-kernel` by path and calls `Engine::run` (the same
  named commands, with `serde_json::Value` arguments) and
  `Engine::viewport`. There is no FFI, no hand-written command mirror,
  and no ABI version to keep in step: the compiler holds the two sides
  together. The engine is not thread-safe, so the shell keeps it in an
  `Rc<RefCell<Engine>>` on the GTK main thread, as the Mac keeps it on
  the main thread.
- **Background work is polled, as on the Mac.** Parsing, search, git,
  LSP, and Flow already run on the engine's own threads and are asked
  for with `*.poll` commands and the viewport's `pending` flag. The
  shell polls from `glib::timeout_add_local` while something is pending.
  No async runtime.
- **The Linux shell is its own Cargo workspace** (`linux/Cargo.toml`),
  not a member of `engine/`. `cargo test --workspace` in `engine/`
  stays as it is, on the Mac and in CI, and needs no GTK.
- **Logic that is not drawing lives in `drift-shell`**, a crate with no
  GTK in it: themes and roles, settings and keys files, the key map,
  pane layout, the file tree's model, tabs. It is tested with plain
  `cargo test`. `drift-gtk` (the `drift` binary) stays thin, as
  `DriftUI` does. If a Windows shell ever comes, `drift-shell` is what
  it shares.
- **Files and conventions are the Mac's.** `~/.config/drift/`
  (`config.toml`, `keys.toml`, `theme.toml`, `themes/`) is already the
  Mac's place for them. The language packs, grammars, and icons are
  the same files. Cmd becomes Ctrl in the default keys; `keys.toml`
  reads `cmd` as Ctrl on Linux.
- **Targets: GTK 4.14 and libadwaita 1.5** (Ubuntu 24.04 LTS, Debian
  13, Fedora 40 and later), x86-64 and arm64.
- **Packaging: Flatpak first** (GNOME runtime, Flathub-ready manifest),
  **then an AppImage** for distributions without Flatpak. A Flatpak is
  updated by Flatpak; the AppImage updates itself from GitHub releases
  with the same signed manifest the Mac's updater checks.

## Layout

```
linux/
  Cargo.toml            the Linux workspace
  crates/drift-shell/   logic with no GTK: theme, settings, keys, tree, tabs, panes
  crates/drift-gtk/     the GTK app (binary `drift`)
  data/                 .desktop file, icon, AppStream metadata
  flatpak/              the Flatpak manifest
```

`make linux` builds it, `make linux-run` runs it, `make linux-check`
is its gate (fmt, clippy with warnings as errors, tests, and a headless
smoke run that opens a window under a virtual display and screenshots
it). None of these are part of `make check`.

## Milestones

Each is usable on its own; screenshots go in the PR that lands it.

| | Milestone | What it takes |
|---|---|---|
| L0 | **An editor window** | Window with a header bar; open a file (argument or Ctrl+O); text drawn by our view with line numbers and syntax colors from the engine; typing, deleting, arrows, Home/End, page keys, mouse placement and drag selection, undo/redo, cut/copy/paste, save (Ctrl+S); the Drift Dark theme |
| L1 | **The editor, whole** | Multiple cursors, input methods (preedit), find and replace in a file, folding gutter, git change marks beside lines, long lines in slices, soft wrap with the row estimate, bracket marks, font size keys, every editor command in keys.md |
| L2 | **Folder tree with icons** | Open a folder (argument or Open Folder...), `workspace.children` tree in a sidebar with the Material icons from `icons/`, open on click, file watching, git status colors in the tree, sidebar width remembered |
| L3 | **Tabs and split panes** | Tab bar per pane, pane grid (split right/down, move, close, zoom), the same session restore as the Mac |
| L4 | **Commands and keys** | Command palette, file finder (`workspace.find`), `keys.toml`, a menu per area below the header bar, jump list, breadcrumbs, outline |
| L5 | **Search** | Search across folders with the Mac's options, results panel, replace across files with undo |
| L6 | **Git** | Changes panel (stage, unstage, discard, by hunk and line), commit, branches, stashes, worktrees, blame, history, function history, diff views, fetch/pull/push |
| L7 | **Flow** | Find flows, where does this go, the flow graph, archaeology, architecture rules, review |
| L8 | **Language servers** | Diagnostics, hover, completion, signature help, definition, references, rename, code actions, format |
| L9 | **Settings and preview** | `config.toml` and `theme.toml` read live, the Settings window (libadwaita preferences) writing the same files, every theme, the Markdown preview tab |
| L10 | **Shipping** | Flatpak and AppImage, signed releases, the AppImage's self-update, Linux CI job on the existing runner, Quick Look's place taken by nothing (there is no system previewer to join) |

## What stays shared, and who changes it

- **Engine changes** made for Linux go through the engine's own tests
  and the Mac's `make check`. A new or changed command also needs its
  line in the Swift mirror (`Sources/DriftCore/EngineSession.swift`),
  which only a Mac can check: such a PR is handed to the Mac session
  and not merged from a Linux thread.
- **Swift is never touched** from Linux work.
- The engine has macOS-only pieces behind small adapters already (it
  builds and tests in Linux CI); Linux gaps found there are engine PRs
  of their own.

## Status

- L0: done. One document a window, drawn by drift's own view with
  syntax colors and line numbers; typing (input methods included),
  the arrow, word, line, page and document motions, Shift to select,
  mouse placement, drag, double- and triple-click, Alt+click for
  another cursor, undo and redo, cut, copy and paste, indent and
  outdent, toggle comment, select next occurrence, save, save as, and
  a prompt for unsaved changes on close. `make linux-smoke` types into
  it and checks what is saved.
- L1, first part: folding (click the margin, Ctrl+Alt+[ and ]; the
  view scrolls by rows through a fold map, `drift-shell::folds`),
  long lines drawn a screen's worth at a time from `drift_line_slice`,
  font size keys (Ctrl+= / Ctrl+- / Ctrl+0, every window), and the
  find bar (Ctrl+F; Ctrl+H or Ctrl+Alt+F to replace; Ctrl+G and F3
  for next, with Shift for previous) marking matches for its window
  alone.
- L1, soft wrap: View > Soft Wrap in the menu, Alt+Z (or
  Ctrl+Shift+Alt+L, the Mac's key with Cmd as Ctrl). Rows are counted
  from the engine's row estimate in blocks of 32 lines
  (`drift-shell::wrap`) and laid out exactly within a block, so a
  scroll finds its place without laying out the lines above it. Up and
  Down move by rows through wrapped lines; a long line wraps in slices.
  A caret in sight stays in sight when the pane's width changes (a
  split, a narrower window), and one brought into sight before the
  pane had a width is shown once it has one, as on the Mac.
- L1: done. Every editor command in keys.md is an action. Use
  Selection for Find (Ctrl+E) takes one selection on one line as what
  Find Next looks for, without the bar; Find in Selection (Ctrl+Alt+L,
  or the switch on the bar beside Regular Expression) keeps the bar to
  what is selected (`find.within`), shaded, until the bar is put away
  or another document is in front; Expand and Shrink Selection are the
  engine's `selection.expand` and `shrink`; Set Language... lists the
  packs, Automatic first (`drift-shell::languages`), and puts the
  document in the one chosen (`doc.set_language`). Undo Replace in
  Files is a command too, on while the search panel has a Replace All
  to undo.
- The editor's right-click menu (`drift-gtk/src/menus.rs`, what it
  offers in `drift-shell::menus::editor_menu`, the Mac's EditorMenu):
  the caret goes where was clicked first, unless that is inside what is
  selected; then a `GtkPopoverMenu` of command actions, in the Mac's
  groups: Go to Definition, Peek Definition, Find References, Go to
  Implementation and Show Callers when there is a name there; Rename
  Symbol, Quick Fix, Format Document; Cut and Copy with a selection,
  Paste; Where Does This Go, What Reaches Here, When Did This Path Come
  In?, and the Mark as a Source, Sink and Check with a name; Blame
  Line, Show Function History, and Stage Change and Discard Change on a
  changed line. Each shows its key, and one that is off is grey. Not
  there: the Mac's Add to Split Screen and Exit Split Screen, which
  Linux has no split screen of tabs for.
- L9, settings: `config.toml`, `theme.toml` and `themes/` are read
  from the settings folder (`DRIFT_CONFIG_DIR`, `$XDG_CONFIG_HOME/drift`
  or `~/.config/drift`) at start and again the moment one is saved
  (`drift-shell::settings`, `toml`, `toml_edit`, the Mac's reader and
  in-place writer ported line for line). The theme follows the
  system's dark and light mode (`appearance.theme_dark` and
  `theme_light`); without a system preference it is light mode's, and
  libadwaita's own chrome takes that theme's side. The font, its size,
  line height, padding, the cursor's shape and `editor.soft_wrap` are
  taken in; theme.toml's colors and slants paint the roles. A mistake
  is said on standard error with its file and line, and on the
  Settings window's General page. The Settings window (Ctrl+, or the
  menu) has the Mac's pages (Editor, Keys, Appearance, Syntax Colors,
  Git, AI, Languages, Extensions, Updates, Project, Architecture Rules) and
  writes the same files only on Apply (Ctrl+Enter), keeping their
  comments.
  The Keys page lists every command with its key and its name in
  keys.toml, narrowed by a search: click a command (or Record Key) and
  press the new key, which the command that had it loses, saying so; No
  Key and Reset; Ctrl is written as `cmd`, so the file reads the same on a
  Mac. The Project page is a folder of the window in front (a chooser
  with several): its `.drift/servers.toml` as a list of named values,
  its `flow.toml`'s `tests` and `disable`, buttons that open flow.toml,
  flow-reviews.toml and servers.toml (made empty if need be), and the way
  to its Architecture Rules. Languages lists each server the packs name,
  its command to type over (emptied, the pack's own) and how it stands
  (got by drift, installed where, or how to get it), then the
  `servers.*` values; Extensions lists each feature's declared settings
  at their own value until the file gives another. What each shows and
  writes is `drift-shell::settings_pages` (the Mac's `KeyAssignment`,
  `SettingsEntriesView`, `SettingsKeysView`).
  Settings honored: `git.enabled = false` asks git nothing (`git::ask`
  answers at once), untracks open documents, takes the tree's and the
  margin's marks away, has the changes panel say "git is turned off in
  the settings", closes the views beside the window, and turns every Git
  command but Show Changes off, with Flows Touched by My Change, Flows
  Changed Since a Branch and When Did This Path Come In
  (`drift-shell::git::needs_git`); on again, git is asked again.
  `languages.servers = false` shows no document to a server and lets
  every server go. The Appearance font is drift's font everywhere: the
  side, the tabs, the panels, the status line and the pickers are drawn
  in the fonts `appearance.font_family` names (the system's monospaced
  one with none installed), and grow and shrink with the font size keys
  from the settings' size (`drift-shell::chrome`, the Mac's
  `EditorTheme.mono` and `scale`); the find bar and the header bar keep
  their size, and what a server says is prose in the system's font.
  `background_opacity` is the window's background, under every pane
  (the panes draw none of their own), where a compositor can show
  through it; without one it is drawn whole. A pane without the
  keyboard in a split window is drawn under the background at
  `1 - unfocused_pane_opacity`, as the Mac fades it; `divider_color` is
  the line between panes, or one from the theme.
- L9, Markdown preview: Toggle Markdown Preview (Ctrl+Shift+V, View in
  the menu) opens "Preview: <file>" in the pane on the file's right,
  made if there is none, and the file keeps the keyboard; pressed
  again, in the file or in the preview, it closes it. The preview is a
  tab of the window like any other, tied to one file: it draws that
  file's text as it is typed, saved or not, at the editor's font size
  and in the theme's colors, its fenced blocks colored by the pack
  their fence names; it follows the editor's top line one way
  (scrolling the preview moves no file); a link opens in the browser;
  it closes with the file's tab, and is never kept with a session. The
  Markdown is read as the Mac reads it (`drift-shell::markdown`, a
  port of `MarkdownPreview` and the hover's reader), shown in a
  read-only `GtkTextView` (each pane its own view of one buffer), not
  in the editor widget. There is no pinned side panel, on purpose.
  It drags like any tab (L3 below), and to another window takes its
  file with it.
- Keys that clash once Cmd is Ctrl (the Mac's `go.line` is Ctrl+G and
  `go.back` Ctrl+-, which on Linux are find next and smaller text)
  are settled with the key table in L4.
- L2: done. Open Folder... (Ctrl+Alt+Shift+O; Ctrl+Shift+O is
  Go to Symbol, as on the Mac) or a folder on the
  command line puts the window on a folder, with its tree down the left
  in a sidebar (Ctrl+B shows and hides it): the engine's
  `workspace.children`, a folder read when first opened, each row with
  its picture from `icons/` by the Mac's lookup (`drift_shell::icons`),
  and a dot in green, blue or red where git says it was added, changed
  or deleted (`drift_shell::tree::Marks`, the Mac's `TreeMarks`). A click
  on a file opens it as a tab of the window, or shows its tab, and the
  tree selects the file in front. The open folders are watched (GIO file
  monitors) and read again, and git asked again, a moment after something
  in them changes. The divider beside the sidebar drags. Each page
  down the side (the tree, search, changes, flows, the outline, a
  feature's panel) has a width of its own, as on the Mac: the tree
  starts at 240 points, search at 340, changes and a feature's panel at
  300, flows at 380 (`drift_shell::side_views`); a page shows again at
  the width it was dragged to, a new window starts at the widths the
  last ones were dragged to, and the session keeps each window's (the
  tree's as `side_width`, the others as `panel_widths`; L3 below).
  - **The tree's commands** are the Mac's, on a right-click of a row (on
    the empty part below the rows, New File and New Folder there) and in
    the palette: New File in Folder and New Folder make `untitled` (or
    `untitled 2`) beside what is selected and ask its name in its row, a
    file named opening; Rename File... (or F2 with the keyboard in the
    tree, where it is not Rename Symbol) makes the row's name a field
    with the stem selected: Return gives it the name, Escape leaves it as
    it was, and the keyboard going elsewhere gives it too (a small prompt
    asks instead only where the row cannot be drawn). A document open on
    the file keeps its tab, its unsaved text and its
    undo (`doc.moved`; other windows' tabs follow too); Duplicate copies
    each row selected beside itself as `name copy.ext`, then `name copy
    2.ext`, a folder whole, and selects the copies; Move to Trash asks
    first, once for several rows, saying how many open documents have
    unsaved changes (those stay open; the others' tabs close), and uses
    the system Trash (`gio::File::trash`); Reveal in File Manager asks the
    file manager to show the rows (`org.freedesktop.FileManager1`
    ShowItems over D-Bus), or opens the folder they are in where nothing
    answers. Something in the way of a rename is asked about, and goes to
    the Trash on a yes. The checks and the disk work are
    `drift_shell::tree_files`, the Mac's `TreeFiles` ported with its
    tests; nothing is made or renamed outside the folder, and nothing is
    written over.
  - **Dragging files**, as on the Mac: a row dragged onto a folder of the
    tree (or onto a file, for the folder it is in, or below the rows, for
    the top) moves there, with the other selected rows if it is one of
    several (`tree_files::TreeFiles::move_into`), and the documents open
    on what moved follow it. Files dragged in from the file manager, or
    from another folder of the window, are copied in (`copy_in`); a row
    dragged out of drift carries its file (a `GdkFileList`, which the
    file manager reads as `text/uri-list`) and is only ever copied, so a
    file never leaves its folder by being dropped somewhere. Where
    something of the same name is there it is asked about, once for one
    and once for them all (`tree_files::replace_question`); what is
    replaced goes to the Trash, and never while it is open with changes
    not saved. A folder does not go into itself.
  - **Several folders in one window**, as on the Mac: Add Folder to
    Window... (or `drift --add <folder>` from a terminal, which reaches
    the drift already running and adds to the window in front) puts
    another folder below the others; the tree then has a bold top row
    for each, with its parent's name beside it where two have the same
    name, which drags onto another top row to change the order. A folder
    the window has, or one inside one, is shown and selected instead;
    one that holds a folder of the window is refused, saying why. Remove
    Folder from Window takes one out (the selected top row's, or one
    chosen from a list; also on a top row's right-click); Close Folder
    lets go of them all, leaving the window and its tabs, unsaved text
    and all. The file finder (`workspace.find` with `workspaces`) and
    Find in Files (`search.start` with `workspaces`) look through every
    folder, each result naming its folder; Replace All replaces in each
    folder, and one Undo puts them all back. git and Flow go by the
    folder in front, as on the Mac: the one the file in front is in, or
    the first (`window_folders::in_front`). git's commands and Flow work
    on it; the changes panel has a section for each repository the
    folders are in, headed by its name and where its checkout is
    ("api  main, 2 ahead, 3 changed"), what is staged or discarded
    going to the file's repository and a commit to the one chosen
    ("Commits go to api" over the list; a click on a heading or a file
    chooses),
    which starts as the folder in front's (`drift_shell::git_folders`,
    the Mac's `GitRepositories` and `ChangesList`); every folder's files
    get their tree marks and their margin marks from their own
    repository; and Flow's paths go only with the folder they were
    found in. A file opened from outside the window (the command line,
    `drift ctl app.open`, File > Open) goes to the window whose folder
    holds it, else the window in front (`drift_shell::open_route`, the
    Mac's `OpenRoute`). Open Folder in a window of several asks first,
    in the Mac's words: "Close every folder of this window?" The paths
    and labels are `drift_shell::window_folders` (the Mac's
    `WindowFolders`). The session keeps a window's folders in
    order, with what was open in each one's tree (L3 below).
  - **Revert to Saved** reads the file again, asking first when that
    loses changes; **Open Recent...** is a picker of the folders and
    files opened lately, kept as the Mac keeps them (`recents.json`, two
    lists of whole paths) in drift's state folder (beside
    `DRIFT_SESSION_FILE` when that is set, else `$XDG_STATE_HOME/drift`
    or `~/.local/state/drift`; `drift_shell::recent`); **Settings...**
    from File is the same window as from the app; **Third-Party
    Notices** shows `THIRD_PARTY_NOTICES.txt` (installed into
    `share/drift` by `make linux-install`); **Minimize** and **Zoom**
    (maximize, again to restore) are window commands.
- L4, first part: the command palette (Ctrl+Shift+P), the file finder
  (Ctrl+P), and `keys.toml`.
  - **A command is an action named after it.** `file.save_as` is the
    `gio` action `file.save-as` (actions take no `_`), in the app's
    group (`app.`) for `app.*`, `file.new` and `file.open`, in the
    window's (`win.`) for the rest (`drift-gtk/src/keys.rs`). The
    commands, titles and Mac keys come from the table in docs/keys.md
    (`drift-shell::commands`), so a slice that adds a command adds
    only the action: the palette offers it while it is enabled, and it
    gets its key. Do not set accelerators by hand.
  - **Keys.** `keys.toml` is read as on the Mac (`drift-shell::keys`)
    and again when it is saved; a mistake is reported with its line.
    `cmd` is Ctrl, `ctrl` is Ctrl too, both together are Ctrl+Super,
    and `opt` is Alt. The Mac's defaults that would share a key here
    have Linux defaults of their own (`LINUX_DEFAULTS`): Go to Line is
    Ctrl+I, Back Ctrl+Alt+-, Show Callers Ctrl+Alt+H, Format Document
    Ctrl+Alt+Shift+F, Show Changes Ctrl+Alt+Shift+G, Replace Ctrl+H,
    Soft Wrap Ctrl+Alt+Shift+L; Hide and Hide Others have none. A test
    holds every default to one command a key.
  - A window's keys come before its widgets' (GTK runs application
    accelerators in the capture phase), so the edit commands act on a
    text field when one has the keyboard (the find bar, a picker), and
    the editor keeps only keys that are no command's (Ctrl+Y, Ctrl+L,
    Ctrl+[ and ], the keypad's font keys). F3 and Alt+Z are gone with
    the hand-set accelerators: one key a command, as on the Mac.
  - The finder looks through the window's folders (all of them, with
    several); a window on no folder looks through the git repository its
    file is in, or the file's folder. A file it opens is a tab of the
    window (L3).
  - **The menus.** The menu bar below the header contains File, Edit,
    Selection, View, Go, Project, Git, Flow and Window. The header
    keeps the Chat toggle and the app menu (Settings, About, Quit)
    within reach on smaller displays. They are made from the command table
    (`drift-shell::menus::main_menu`): each command that has an action
    in the window or the app, in its area's menu, grouped where the
    Mac has separators, so a command given an action shows by itself.
    GTK shows each one's key from the app's accelerators and greys one
    that is off. Hide drift, Hide Others and Open in Full Window are
    left out (`NOT_ON_LINUX`).
  - Breadcrumbs: a bar over the panes says where the caret of the
    pane with the keyboard is, the folders down to its file from the
    window's folder, the file, then the things in it the caret is
    inside (`drift-shell::breadcrumbs` and `outline`, the Mac's
    `Breadcrumbs`; `drift-gtk/src/crumbs.rs`). It follows the caret,
    the theme and the font size, and is not there for a document with
    no file (the Mac has no setting for it, so neither does this).
    When it is short of room the first crumbs give way to a mark.
    Clicking a folder or the file lists what is beside it in its
    folder (a folder chosen lists what is in that; a file chosen
    opens); clicking a thing in the file lists the things beside it,
    inside what it is inside. Each goes through the jump list. The
    outline is asked for again when the document in front changes,
    and 0.2 s after typing stops.
  - The outline: an Outline page down the side of a window on a folder
    (the list button in the row at the side's foot) shows what the
    document in front defines as a tree, the innermost thing the caret
    is inside picked out as it moves; a click or Return on a row goes
    to its name (a jump), the triangle beside one opens and closes it.
    Its symbols are the breadcrumbs', asked for once for both. The Mac
    has no such page: its outline is Go to Symbol's list and the
    breadcrumbs, both here too; there is no command for the page,
    since a command needs the Mac's menu to have it.
  - With the menus, the breadcrumbs and the outline, L4 is done. (The
    jump list is L8's.)
- Tasks: Run Task (Ctrl+Shift+B) lists what the window's folders can
  run as the engine's `workspace.profile` finds it (Makefile targets,
  package scripts, the usual build and test commands; "This folder has
  no tasks drift knows of" otherwise), narrowed as you type and asked
  again while a folder is still being read. In a window of several
  folders it lists every folder's, each said by the folder's name
  (`build in drift/web`, `Task::detail_in`), and runs it in its own.
  The one chosen runs in its project's folder through `$SHELL -l -c`
  (a login shell, for the person's own environment; `sh` without
  `-l`), with `TERM`, `CLICOLOR_FORCE` and `FORCE_COLOR` set and
  `NO_COLOR` taken out, as on the Mac (`drift-shell::tasks`,
  `drift-gtk/src/tasks.rs`). It is a `gio::Subprocess` in a process
  group of its own (two libc calls declared by hand, no new crate),
  its output read with asynchronous reads on the main context. What it
  prints shows in a panel under the panes, not in a tab as on the Mac:
  in the colors it printed it in (the Mac's `TerminalText` ported, the
  theme's sixteen, the 256 and true color, bold, underline; cursor
  moves and titles left out), with each `path:line` or
  `path:line:column` it names underlined, a click opening the file
  there (a jump). The field under it sends a line on Return, Ctrl+C
  interrupts the task (SIGINT to its group) and Ctrl+D ends its input;
  while the field has the keyboard the commands on those keys stand
  aside. Stop Task (or the panel's stop button) ends the group,
  killing what is left two seconds later; the panel says "finished",
  "exit N" or "stopped". Several tasks run at once: each run has its
  own output and its own tab at the panel's head (its command, the
  folder said when the window has several, how it stands, its own X),
  one shown at a time (`tasks::Runs`), where the Mac gives each a tab
  among the documents. Running the same task again starts it over in
  its run; another task runs beside the ones running. Stop Task ends
  the task shown, or the one running when that one is not. Closing a
  run's tab asks before stopping its task, and the panel goes with the
  last run; putting the panel away asks once for all that run ("Stop
  the tasks?", `tasks::stop_all_question`). As on the Mac, a task's
  output is not part of a session: it stays in its run for the
  window's life. Open Folder and Close Folder ask before a window's
  folder with a task running goes, and Remove Folder from Window
  before the folder a task runs in goes (`tasks::runs_in`); closing
  the window stops them. `make linux-smoke` runs a Makefile target.
- L3: tabs and panes, partly. Each pane has a tab bar; files open as
  tabs of the window in front (a blank tab gives its place up, and a
  file open already has its tab shown). Split Right (Ctrl+D) and Split
  Down (Ctrl+Shift+D) show what was showing in a new pane, through
  another view of the document (`view.open`), so each pane has its
  caret; dividers drag. Close (Ctrl+W) closes the pane with the
  keyboard while split, else the tab; Close Tab is the tab's X. Focus
  moves with Ctrl+Alt+arrows or a click; Show Next/Previous Tab go
  through a pane's tabs; Zoom Pane (Ctrl+Shift+Return) and Equalize
  Panes are commands. The find bar finds in the focused pane and marks
  every pane; Soft Wrap is for every pane of a window. The logic is
  `drift_shell::panes` (the Mac's PaneLayout) and `drift_shell::tabs`
  (PaneTabs, with the tab each pane shows and the focus).
  A tab drags (`GtkDragSource`, in-app only): along its bar it goes in
  the gap it is let go at; onto another pane's bar, it moves there
  (its editor, carets, folds and scroll with it, and a pane left with
  nothing closes); near the edge of a pane, a pane is made on that side
  for it (the edge shows where while it is over it); onto another drift
  window's bar or pane edge, the document moves there with its unsaved
  text, undo, carets and scroll, and a window left with nothing closes.
  Let go of anywhere else (the desktop, the middle of a pane, its own
  window included) it becomes a window of its own, on the same folder,
  as on the Mac; so does Move Tab to New Window (`tab.to_new_window`),
  which is off while the window has one document. A right click on a
  tab offers the Mac's tab menu (`drift_shell::tab_titles::menu`, its
  `TabMenu`): Add to Split Screen in the window's first pane (off for
  its last tab), which moves the tab with its editor into the pane on
  the first one's right, made if there is none; Exit Split Screen in
  the other panes, back to the end of the first pane's row (a pane left
  with nothing closes); then Move Tab to New Window and Close Tab. Two
  tabs on files of one name are told apart by as many of their folders
  as it takes (`index.ts - src`, `index.ts - lib`; the Mac's
  `TabTitles`). With one pane the row of tabs is not there for a
  window's one untitled document (the Mac's `TabBarRule`): it shows
  once a file opens or a second tab does, and not for the one file of
  a window `drift --wait` opened (the Mac's transient window). A
  Markdown preview
  drags the same way between panes; dragged to another window, or to
  one of its own, it takes its file along and is shown there. GTK
  cannot place a window, so a torn-off window goes where the desktop
  puts a new one, not under the pointer. Move Divider Left, Right, Up
  and Down (`pane.divider_*`, Ctrl+Alt+Shift+arrows, since
  Ctrl+Super+arrows are the desktop's) move the nearest divider across
  that way 10 points, stopping 80 short of squeezing a pane
  (`PaneLayout::resize`).
  The session (`drift-shell::session`, the Mac's `Session`): what is
  open is kept as it changes, half a second after, in
  `$XDG_STATE_HOME/drift/session.json` (`~/.local/state/drift/`, or
  `DRIFT_SESSION_FILE`), and comes back when drift starts: each
  window's size, tabs in order, how it was split, what each pane held
  and showed and where it was in each (caret, scroll, folds), the pane
  with the keyboard, soft wrap, its folders in order and the folders
  open in each one's tree, what was down its side, whether the side
  showed and how wide it was, what its search panel asked for (looked for
  again), what the search panels had looked for, the pins, and the
  window's jump list (its places in files still there). A
  document never saved comes back with it: its text is kept in a draft
  beside the session (`drafts/`), written when it changes and at most
  twice a second, so Quit (Ctrl+Q) and closing the last window ask
  nothing about it; closing a window otherwise still asks. A file or
  folder gone since is left out; a Markdown preview is not kept. The
  last window closing is drift quitting, so it comes back too. A
  window keeps `folders` (each a path and its open folders) beside the
  one `folder` and `tree_open` an older drift reads, and a session
  written by one still comes back.
- L10, first part: the app's icon (`linux/data/icons`), desktop file
  and AppStream metadata (both validate), `make linux-install`
  (PREFIX, ~/.local by default; the app finds its packs, grammars and
  icons in `PREFIX/share/drift`), and `make linux-dist`, a tarball of
  that layout that runs from wherever it is unpacked, on systems with
  GTK 4.14 and libadwaita 1.5 or later. CI has a `linux-app` job
  (`make linux-check` in the engine's image with Debian's GTK).
  `make linux-flatpak` builds a Flatpak bundle (`dist/drift.flatpak`)
  on the GNOME 49 runtime, with the Rust drift is pinned to fetched
  from rust-lang.org, since the SDK's rust-stable extension lags it;
  built and run on arm64 under Xvfb. Still owed: Flathub (it needs the
  crates and grammars vendored as sources), an AppImage, and the
  license the metadata names (the repository has none yet).
- L10, releases and updates: each published release is built for Linux
  by GitHub Actions on x86-64 and arm64 (`linux-release.yml`): a
  tarball (one folder, `drift/`) and a .deb, added to the release, and
  a signed apt repository with the update feed on GitHub Pages
  (docs/releasing.md, README > Install > Linux). Check for Updates
  (`app.check_for_updates`) and the status line's "New version ...
  available" (`updates.rs`, logic in `drift_shell::updates`): an apt
  install updates through apt (`pkexec`, or the command copied), a
  tarball install replaces itself after checking the hash in the
  signed feed and that the new drift starts, then restarts.
  `updates.check` and `updates.interval_minutes` are read; the time of
  the last check is kept in the state folder (`update-checked`).
- The gate (docs/gate.md, On Linux; docs/assertions.md, A6): an
  installed drift has `drift-check` beside it (`PREFIX/bin`), in the
  tarball, the .deb and the Flatpak, and `drift check ...` and `drift
  gate ...` run it in drift's place before a window starts, every word
  as typed (`drift_shell::gate_cli`). Hooks written by `drift gate
  install` name `PREFIX/bin/drift-check`, which an apt upgrade and a
  tarball's own update leave at the same path. In a Flatpak `gate
  install` is refused without `--program`. `make linux-gate-check`
  (in `make linux-check` and CI) installs into a scratch prefix and
  sees a breaking commit refused, with `--no-verify` too. Each
  release also has the gate alone for CI, `drift-check-<version>-linux-<arch>.tar.gz`.
  `drift --version`, and `drift --update-now` for scripts
  (`make linux-update-check`).
- L5: search in files, one folder. Find in Files (Ctrl+Shift+F) shows
  the search panel where the tree was, with what is selected on one
  line in its field; Show Files (Ctrl+Shift+E) brings the tree back,
  and a row of buttons at the foot of the side switches between the
  two (`drift-gtk` `side.rs`, the Mac's SideSwitcherView; the git
  panel adds its page there). The row's width is shared out among the
  pages; when they would need shares narrower than 28 points, the last
  is a More button whose menu lists the rest, and the page shown always
  keeps a button of its own (`side_views::RowLayout`, the Mac's
  `SideRowLayout`). After the pages of a window on a folder the row
  has Flow Console and Problems, which run `flow.console` and
  `problem.list` and put nothing down the side (`side_views::OPENS`,
  the Mac's `SideView.Kind.opens`). It searches as you type (`search.start`,
  polled with `search.poll`), with Match Case, Whole Words, Regular
  Expression, and files to include and exclude; results come by file,
  each line cut to show its match. The arrows show each match in the
  editor: a file that was not open gets a tab only being looked at,
  its name in italics, which the next file looked at takes the place
  of; typing in it, Return, a click, or moving it keeps it, and one
  with changes is never closed this way (`tab_titles::look`, the Mac's
  preview tabs). Return or a click opens a match there with the keyboard, and
  Delete leaves a match (or a whole file) out of Replace All, struck
  out. With text in Replace each row shows what its match becomes;
  Replace All asks first (`search.replace`), then Undo puts the files
  back (`search.undo`). The up and down arrows in the field step
  through what was looked for. The logic is `drift_shell::search`.
  What was looked for is kept with the session. Pin Selection
  (Ctrl+Shift+H) pins what is selected, or with the keyboard in the
  find bar or the search panel what that looks for: it stays picked out
  in every file in a color of its own, eight at once, each with a chip
  at the left of the status line that lets go of it on a click; Clear
  Pins lets go of all (`drift-shell::pins`). Pins are kept with the
  session.
  A window of several folders searches them all (L2 above).
- L8: language servers, done. A document is shown to its
  language's server as its editor is made (`lsp.open`; the server is
  the one its pack names, found on `PATH`, then in what drift got
  itself), and `config.toml`'s
  `[servers.<name>]` is given to the engine (`lsp.configure`) at the
  start and whenever the settings folder changes. `drift-gtk/src/lsp.rs`
  polls `lsp.poll` while a server lives and hands each answer to whoever
  asked; what servers answer is read in `drift-shell::lsp` (tested
  there): the completion list narrowed as you type, a signature with
  its parameter picked out, problems in order. A hover, a completion's
  docs and a signature's are drawn as the Mac's `TipStyle` draws them
  (`drift-shell::lsp::tip_markup`): Markdown read as the preview reads
  it, fenced blocks colored by the pack their fence names and slanted
  where the theme slants a role (a parameter), lists a line an item,
  what wraps of an item set in under its words and what wraps of a
  table's row under its last column, as the Mac's `headIndent` sets it
  (`lsp::tip_pieces`: such a line is a row of two labels of its own,
  `drift-gtk/src/tip.rs`, since a GTK label sets no line in from the
  others), tables in columns, prose in the system's font and code in
  drift's.
  A server found nowhere whose pack says how drift gets it (`provide`)
  is got once, with `languages.get_servers` on, away from the main
  thread, into `$XDG_DATA_HOME/drift/servers` (`~/.local/share`;
  `DRIFT_DATA_DIR` to name it): npm servers from drift's own lockfile
  (`servers/npm`, installed in `share/drift`) run with the Node drift
  pins (nodejs.org's Linux tarball, its checksum checked), go and gem
  servers with the Go and Ruby 3 installed. Its program is a script in
  that folder's `bin`, looked in after the search path, so one you
  installed is used first. The status line says "Getting pyright, which
  drift does once...", then "pyright is ready." or why not, in the
  Mac's words (`drift-shell::server_supply`, the Mac's `ServerSupply`,
  tested with a feed and a Node of its own). Over the editor, in popovers of its own: a hover when the
  pointer rests on a name or on Show Hover (Ctrl+Shift+I), with what is
  wrong there; the completion list as a name is typed, after a key the
  server names (`.`), or on Ctrl+Space (arrows move, Return or Tab
  takes, Escape puts away; an import that comes with one is made too);
  signature help after `(` and `,`. Go to Definition (F12),
  Implementation, Type Definition, Find References (Shift+F12, a list),
  Rename Symbol (F2; asks first when it writes files that are not
  open), Quick Fix (Ctrl+.), Format Document, Next and Previous Problem
  (F8, Shift+F8), Show Problems (Ctrl+Shift+M), Show Language Servers
  and Restart Language Servers are commands; the status line counts the
  file's errors and warnings. Show Language Servers lists as the Mac's
  does (`lsp::server_lines`): each server started with how it stands and
  the folder it serves from `~` ("running   ~/proj", "crashed: why"),
  then each missing one with how to get it; choosing a server starts it
  again ("pyright started again"), choosing a missing one says how to
  get it. Restart Language Servers ("Language servers restarted") is on
  only once a document has been shown to a server, so with
  `languages.servers = false` it is off and the list has only what is
  missing, as on the Mac. A file renamed or moved in the tree is another
  file to its server: `doc.moved` closes it with the server and opens it
  where it is, as the Mac's engine does, and one that had no server
  (`notes.txt` named `notes.py`) is shown to its new language's. Set
  Language does the same for a document put in another language: the
  server it was shown to lets go of it and its new language's is shown
  it: `lsp.close` closes that one document with its server (which
  keeps running for what else it has, and lets go of what it found
  wrong there), then `lsp.open` shows it to its new language's. The Mac
  does the same.
  Getting around by name (`drift-gtk/src/navigate.rs`, logic in
  `drift-shell::navigate`, tested there): Go to Definition asks the
  server and gives it 0.6 s, then goes by the folder's index of names
  (`symbols.definitions`; one definition is gone to, so is the one in
  the file being read, several are a list; while the folder is still
  being read it waits for it). Ctrl+click on a name does the same, and
  while Ctrl is held the name under the pointer is underlined in the
  link color with a hand pointer. Peek Definition (`peek.rs`) lays a
  few lines of the definition, in a read-only editor of its own, under
  the caret's line: Return goes there, Escape or leaving the line puts
  it away. Find References lists into the search panel: the server's
  places, or with no server every place the name is written, whole and
  as it is. Show Callers (Ctrl+Alt+H) and Show Callees ask the server's
  call hierarchy. Go to Line (Ctrl+I), Go to Symbol, Go to Symbol in
  Folder (filling while the folder is read; `:12` in either goes to a
  line) and Go to Matching Bracket are commands. Back (Ctrl+Alt+-) and
  Forward go through the window's jump list (the Mac's JumpList: places
  kept on their text with `mark.set`); a definition, a symbol, a line,
  a search result opened, a Flow step and a blame line each record a
  jump (`navigate::record`). `navigate::jumps` and `set_jumps` are for
  the session to keep. The editor's right-click menu offers them (L1
  above).
- L6, git: done. A window on a folder has two sidebar pages,
  Files and Changes, with a switcher over them (another panel adds a
  page to the same `ViewStack`). Show Changes (Ctrl+Alt+Shift+G) shows
  the changes panel: the branch with Fetch, Pull and Push beside it, a
  field for the commit's message (Return commits, Alt+Return starts a
  line), Commit and Amend, then what is in conflict, what is staged and
  what is not, each file with buttons to stage, unstage or discard it.
  In the list Space stages or unstages, Delete discards (asking first,
  as the engine says), Right or a click shows the file's changes and
  Return opens it. Show File Changes, Show History, Show File History,
  Blame File and a commit chosen from Show Log or Show Reflog are shown
  in a window beside this one (`drift-gtk/src/gitview.rs`): a file's
  changes a hunk at a time, staged and not, each hunk with Stage,
  Unstage or Discard for the whole hunk or the lines chosen in it; the
  log of every branch, read a page at a time as its end is scrolled
  near, with the chosen commit's message and files below (a click on a
  file shows what the commit did to it); blame in runs of one commit,
  Return on a line going to it. Branches (switch, new, rename, delete),
  stashes (stash, with new files, pop, apply, drop) and worktrees
  (open, new beside the repository, remove, lock, unlock, prune) are
  pickers from the palette; Take Our Side and Take Their Side settle a
  conflicted file whole. Fetch, Pull and Push say how far they have got
  at the left of the status line ("Fetching... Receiving objects 45%"),
  and Stop Fetch, Pull, or Push calls one off; Push follows a branch of
  the same name when the branch follows none. Blame Line says the
  caret's line's commit there. Everything asks git through
  `git::ask` and the one `git.poll` loop (which now hands progress
  events to whoever asked, `git::ask_watching`); what git's answers
  say is read in `drift_shell::git`, with tests. Since then
  (`drift-gtk/src/gitmarks.rs`, `gittags.rs`): every file of a window
  in a repository is tracked (`git.track`), so the margin marks new,
  changed and removed lines as they are typed, and the repository
  changing tracks them again; Next and Previous Change (F7, Shift+F7)
  go round them, and Stage Change and Discard Change act on the run of
  lines the caret is in (saving first). The history draws its graph
  beside the log (`drift_shell::git::graph`), and Return goes to the
  chosen commit's files. A file's changes take the keyboard: Up and
  Down go from hunk to hunk, Space stages or unstages, Delete discards,
  Return opens the file at the hunk, Right goes into the hunk's lines
  (Shift to choose more, Left or Escape back out). A file in conflict
  is shown a place at a time, ours, what was there before, and theirs,
  with Take Ours, Take Theirs and Take Both (O, T, B), in the file on
  disk. Blame is read again a moment after its text changes, and Blame
  File again puts it away. Stash Selected Files, Show Tags, New Tag
  (its second row makes an annotated tag), Delete Tag, Check Out Tag,
  Push Tag, Show Submodules and Update Submodules are pickers from the
  palette; New Branch and New Worktree have the Mac's second rows (start
  from another branch; put the folder somewhere else). Space in Show
  Function History shows the version's commit. A file's changes and a
  commit's are drawn as the Mac draws them: each line in its language's
  colors (each side parsed as a text of its own, as the Mac does), and
  the characters that changed in a line paired with one on the other
  side marked behind in green or red (`drift_shell::diff_colors`). Blame
  File opens on the caret's line, chosen and in sight. Windows of
  several folders: L2 above.
- L7: Flow, done (`drift-gtk/src/flow/`, the models in
  `drift-shell::flow`, `flow_graph`, `arch`, `history`, ported from the
  Mac's `Flow`, `FlowList`, `FlowGraph`, `ArchRules` and
  `FunctionHistory`). Flow > in the main menu, or the palette:
  - **Find Flows** looks through the window's folder and lists the
    paths down the side, as a page of its own beside Files, Search and
    Changes.
    Each open path has its steps under it, source to sink, each with
    how it was worked out and its line. The arrows move, Right and
    Left open and close, Space toggles, Return on a step goes to it,
    Escape gives the editor the keyboard; a right-click offers the
    rest (open or close all, go to source or sink, review, when it
    came in, copy, write out). **Next Step** and **Previous Step** (F9,
    Shift+F9) walk the path. Every line of the open path is tinted
    across in each file it passes through, with a dot in the margin,
    the step the list is on more strongly; the marks are the engine's
    (`marks.set`, owner `drift.flow`), so they stay on their text as
    lines are typed above them, and go when the side shows something
    else. A save looks again a second later.
  - **What Reaches Here** and **Where Does This Go** ask about the
    function the caret is in; the panel says what was asked.
  - **Show Flow Graph**: a box for each function, sources along the
    top; a line is a call, dashed hands back, dotted is written
    inside. The path the list is on is picked out, the step it is at in
    the caret's color; a click on a box goes to the function, on a line
    to the hop; the arrows walk.
  - **When Did This Path Come In?** (`flow.origin`) says the commit,
    who and when, in the status line and over the list, and shows the
    commit as Show History does. **Show
    Function History** (`git.history`) opens the function the caret is
    in a version at a time, along a slider (Left and Right), the lines
    each version wrote marked; Return goes to the function.
  - **Architecture rules**: a folder whose `.drift/flow.toml` requires
    anything is checked when a file of it opens, half a second after
    typing stops (four seconds at most while it goes on), and on save.
    What breaks a rule is underlined at its sink (the engine marks it
    as a warning, so it is a problem like a server's), a new break and
    the last one going are said in the status line, and the rules'
    standing is under the flow list. In a window of several folders the
    rules checked are the folder in front's, checked again whenever a
    file of another folder comes in front (what the last folder broke is
    let go, and what this one breaks said as new), as the Mac's
    `noteFolderInFront` does. **Check Rules** lists
    what breaks one; choosing one goes to its sink. **Mark as a
    Check...**, **Mark as a Source** and **Mark as a Sink** write the
    folder's rules through `flow.mark`; **Mark Path Reviewed, Fine...**,
    **Needs Fixing...** and **Clear Path Review** go through
    `flow.review`. **Write Out as a Report** and **as SARIF** open a
    new tab.
  - **Flows Touched by My Change** and **Flows Changed Since a
    Branch...** compare a look with the last commit, or with where the
    checkout left a chosen branch (`flow.start`'s `since`), and list only
    the paths the change touches; looks made after, by hand or by
    themselves, are compared too until **Show All Flows**.
  - **Mark This Definition as a Source** / **as a Sink** marks the one
    thing the name at the caret is, where the folder's index of names
    says it is defined (`symbols.definitions`, one chosen from several).
    **Remove a Mark...** lists what is marked, the name at the caret
    first, and takes the chosen rule out of `.drift/flow.toml`. **What
    Flow Looks For...** lists the rules in force, those switched off
    first; choosing one switches it off or on in `disable`. Both edit
    the text and nothing else of it (`drift_shell::flow_rules`, a port of
    `FlowRules`).
  - The list's right-click menu is the row's own, as the Mac's
    `FlowMenu`: on a step, what reaches it, where it goes, mark the name
    there, copy its place.
  - A look is made again when the folder changes on disk (a GIO watch of
    each folder that holds a file of it, and git's own changes), a moment
    after it is left alone and ten seconds at most (`flow::Refresh`); the
    rules are checked again too.
  - A function's history is colored as the editor colors the language of
    the file each version was in.
  - A folder's marks and assertions are set in its Flow Console
    (below); Settings > Architecture Rules is gone, as on the Mac.

- The command line and features (docs/extending.md), done. drift
  listens on a Unix socket, `$XDG_RUNTIME_DIR/drift/ctl.sock` (beside
  the session with `DRIFT_SESSION_FILE`, `DRIFT_SOCKET` to name it;
  the state folder without a runtime folder), served with GIO on the
  main context (`drift-gtk/src/control.rs`): the Mac's JSON lines, its
  shell commands by the same names (`app.windows`, `app.open`,
  `app.add_folder`, `app.say`, `app.commands`, `app.run`), every
  engine command, its events, tokens and permissions (`ctl.token`
  beside the socket, `control.require_token`), and `control.socket =
  false` to stop listening. What each line does is
  `drift_shell::control_server` (the Mac's `ControlServer`), with
  `control`, `features`, `feature_list` and `feature_programs`, all
  tested there. The `drift` binary answers `drift ctl <command>
  [json]` and `drift --wait FILE...` itself before GTK starts
  (`drift_shell::ctl`): `git config core.editor "drift --wait"` opens
  each file in a window of its own in the drift running, or starts
  one, and returns when they have closed, as the Mac's `drift-wait`
  (`app.open` with `"waiter": true`, Linux's, routed by
  `open_route::route` as the Mac's `OpenRoute.forWaiter`). Closing the
  file's tab closes its window; such a window has no row of tabs, is
  not kept in the session and is not a recent file. A file open
  already is waited on in the tab that has it. `app.commands` gives
  each command's key as keys.toml set it (written as the file writes
  keys, `ctrl+shift+p`), a feature's too. `app.run` of a menu command
  runs it on the main loop's next turn, as the Mac's menu does, and is
  answered once it has been done, after what it did was told of (a
  tab opened, a dialog up); one that ends drift is never answered.
  Features with marks in a document are sent `marks.changed` whenever
  its text is changed other than by typing: read again from disk
  (Revert, a change on disk, git, a large file read whole), a Replace
  in Files or its undo, a language server's edit across files or a
  format (the Mac's `documentsWereReloaded`). Features drift starts from `~/.config/drift/features`
  run as GIO subprocesses with a token of their own, are started again
  with the Mac's backoff, and are read again when the folder changes.
  A feature's commands and Show <panel> are in the Features menu of the
  menu bar, before Window, while features have added something (the
  Mac's `FeaturesMenu`, `drift_shell::menus::features_menu`; an item
  runs `app.feature-run` or `win.feature-panel` with the id), and in
  the palette. A feature's command has the key keys.toml gives its id
  (`todo.add = "ctrl+alt+t"`, a line kept for a feature as on the Mac),
  shown on its item, taken from a command of drift's that had it, and
  set before the feature is there; its panel (list,
  tree, table, text or form) is a page down the side, on a folder or
  not, with a button of its own in the row at the foot of the side
  (its title for the pointer, the Mac's `SideViews.all`; they share one
  page, which shows the panel whose button is pressed); its status item
  is at the end of the status line; its marks are dots in the margin,
  their notes a tooltip. `make feature` writes a feature that finds the
  Linux socket.

- The status line, files changed under a window, and the benchmark,
  done (`drift_shell::status_line`, `drift-gtk/src/window/disk.rs`,
  `drift_shell::bench`).
  - **The status line** says, as the Mac's: `vX.Y.Z` at its very left
    (an update's button goes after it), then the pins, then what was
    said; at its right what is wrong in the file, then "Ln 12, Col 4",
    "N cursors" or "N selected", "Spaces: 4" or "Tabs", the encoding
    ("UTF-8", "UTF-8 BOM", "UTF-16 LE", "UTF-16 BE", "Latin-1"), the
    line ending ("LF", "CRLF", "Mixed"), the language, "binary" and
    "deleted on disk", and git's summary of the checkout the file is in
    ("main, 2 ahead, 1 behind, 1 conflict, 3 changed",
    `Changes::status_summary`). What does not fit loses its start.
  - **Large files**: a file of 32 MB or more opens at once with its
    first lines and is read behind its tab (`doc.loading`, asked every
    50 ms); a thin bar along the top of each pane on it, in the caret's
    color, runs as far across as has been read (the Mac's
    `EditorView.loadBarRect`, `status_line::load_bar`), and the status
    line says "Loading big.log 42%" until it is all there, and then it
    can be typed in and saved. A load that fails
    says "big.log could not be read: why".
  - **Files changed on disk**: when the window comes to the front, each
    open file that changed on disk and has nothing unsaved is read
    again; the file in front, changed under unsaved changes, asks once
    '"x" changed on disk. / Keep My Changes / Reload'. Files git wrote
    through drift (a pull, a checkout, a stash popped, a discard) are
    read again the same way. A worktree's window (its folder's `.git` is
    a file) closes when its folder is gone, or says "This worktree's
    folder is gone: save what is open somewhere else" while something
    in it is unsaved. git's status and the changes panel are asked
    again too.
  - **git run outside drift**: the own files of each folder's
    repository (its `.git`, or the folder a worktree's `.git` names, and
    the shared one) are watched with GIO monitors: the folder itself
    (`HEAD`, the index, `packed-refs`) and the folders under
    `refs/heads` and `refs/remotes`, 256 at most
    (`git::repository_folders`, `watched_git_folders`; the Mac's
    `Git.repositoryFolders` and its watcher). Half a second after a
    commit, a reset, a checkout or a fetch in a terminal, git is asked
    again for the tree's marks, the changes panel, the status line and
    each file's margin marks, without the window coming to the front.
    What drift asks git writes nothing there (`GIT_OPTIONAL_LOCKS=0`),
    so asking does not set it off.
  - **Out-of-date search results**: on coming to the front and after a
    save, `search.stale` is asked; the rows of a file that changed since
    it was searched are drawn fainter, and "Results may be out of date"
    shows over the list with a Search Again button.
  - **The benchmark**: `drift --benchmark FILE --report REPORT [--wrap]
    [--at LINE:COLUMN] [--no-limits]` opens FILE in a window of its
    own (no session, no socket) and, a frame at a time, settles,
    scrolls for two seconds at ten screens a second, jumps to 150
    random places and types 150 characters, as the Mac's
    `EditorBenchmark`; the report has the Mac's keys and `"platform":
    "linux"`. `make linux-bench` builds a release binary and runs it on
    `build/bench/source-100k.py` unwrapped and wrapped under Xvfb
    (`Scripts/linux-bench.sh`), failing on a missed limit
    (`drift_shell::bench::LIMITS`: open 300 ms, first frame 1500 ms,
    scroll draw p99 16 ms and 80 frames dropped, jump draw p99 40 ms,
    key to drawn p99 80 ms, about twice what a release build measured
    under Xvfb, where the CPU draws every frame; a draw is the editor's
    snapshot, which GTK renders after). Typing in wrapped text is the
    slowest part (p50 about 18 ms against 4 ms unwrapped): the row
    estimate of the whole file is asked again at each new revision. It is not part of `make linux-check`, which the
    numbers of a shared machine would make flaky.
  - **The Mac's other benchmarks** (`drift-gtk/src/bench_more.rs`,
    the made-up files in `drift_shell::bench_fixtures`, the limits in
    `drift_shell::bench`), run by `make linux-bench` after the
    editor's. `drift --benchmark-preview FILE --report REPORT` makes the
    Markdown preview of FILE (a megabyte written there if there is
    none) in a window and draws its first frame, once and twenty times
    more, as the Mac's `PreviewBenchmark` does its space-bar preview,
    which Linux has no counterpart of. `drift --benchmark-folders DIR
    [--only finder,search,symbols,flow]` writes the Mac's folders under
    DIR once (the search's, the index's and the flow's byte for byte,
    so the two platforms share them; the finder's half a million paths
    as empty files two or three folders deep) and, with no window,
    measures through the engine's commands as the windows ask them:
    each key of the file finder (`workspace.find`), the first and last
    results of a search of a gigabyte (`search.start`, `search.poll`),
    the index of twenty thousand files from nothing, again, a key of Go
    to Symbol in Folder and a name's definitions (`symbols.*`), and a
    look for flows first, again, and after one file changed
    (`flow.*`). The limits are about twice what a release build
    measured on a shared machine of four cores, or the Mac's where that
    is more: the preview of a megabyte 2 s first and 2.5 s at the median
    (measured 1.0 s and 1.1 s: it lays out every block and colors every
    fence, where the Mac's space-bar preview of source is held to 100
    ms), a key of the finder 180 ms (89), a search's first result 100
    ms and all of it 1 s (35 ms and 96 ms), the index 16 s from nothing
    and 1.5 s again (8.2 s and 0.6 s), a key in its list 1.5 s at the
    median (0.6 s), a name's definitions 100 ms (16), and a look for
    flows 9 s first and 4.8 s again or after one change (4.6 s, 2.3 s
    and 2.3 s). The first run writes about 1.4 GB under `build/bench`.

- Flow Console: done (`drift-gtk/src/flow/console.rs`, the model in
  `drift-shell::flow_console`), the Mac's twin. Flow > Flow Console
  (Ctrl+Alt+Shift+C: the Mac's Cmd+Opt+Shift+F is Format Document's
  here) opens a tab of the window's folder, one to a window, with
  Overview, Sources & Sinks, Rules, Reviews and Look down its
  side. It reads `flow.config` and writes only through
  `flow.config_edit`, with the version it read, so a change made by
  hand meanwhile is never written over; it watches `.drift` and draws
  again after each look and check. Sources & Sinks: every rule by
  language, switched on or off, with how many paths of the last look
  it starts or ends; a pack's rule copied into the folder to override
  it; the folder's own changed, taken out, added, and tried first
  (`flow.config_try`). Rules: see below. Reviews with those the
  last look did not find. Look: the `[look]` bounds and test files.
  The tab is not kept in the session.
  Settings > Flow has `flow.auto_look` and `flow.group_by`, as on the
  Mac, and opens the console of the window it was opened over.
  What Flow Looks For opens the console at Sources & Sinks, which also
  lists names `disable` switches off that no rule has, each to take
  out. A sink's form has the argument it judges and whether it builds;
  Look has "Ask language servers where calls go" (`[look] servers`).

- Rules in the Flow Console (A7 of docs/assertions.md): done on
  Linux, ahead of the Mac, which still says Requirements
  (`drift-gtk/src/flow/console/assertions.rs` and `flow/adopt.rs`; the
  model, with every word shown, in `drift-shell::assertions`; what it
  does is in docs/flow.md, "Rules"). At its top, how things
  stand, a row each: the gate, the seal, and the assertions all
  together, with Turn On Commit Check, Turn Off Commit Check, Check Them Now, Start Signing Off
  and Sign Off. Under that, three parts, one shown at a time:
  Rules, every kind as a sentence with how it stands and its
  breaks broken, not sure and accepted, and a form for each kind;
  Allowed Exceptions; and Standardize, the census, with Make This the
  Standard (a family whose way is chosen says which, and offers Choose
  Again in its place: `assertions::chosen`). Each family starts shut,
  saying itself in one line (`Family::summary`); opened, it lists what
  it calls, the most called first, five until all are asked for
  (`assertions::callee_rows`), then its ways. Two commands: Commit Check Status (`flow.gate_status`) and Make
  This the Sanctioned Way of a Family... (`flow.sanction`, in the
  editor's menu too).
  - The top says one sentence for each row (`GateStrip::summary`,
    `SealStrip::summary`, `assertions::summary`), with a mark for how
    it stands. What more a row has to say (`details`) is under it,
    open at first only when something wants doing; what asks for
    something (`notices`: dependencies to record, packages to
    confirm, a check of what is not pushed that does not pass) is
    always said, and so is each commit that went round the gate. One
    button is the marked one: Sign Off, else Turn On Commit Check or Put It Back in
    Place, else Check Them Now. Overview has the same three rows at
    its top, to read, each going to Rules.
  - The parts are tabs that say how many each lists
    (`assertions::Pane`); only the chosen one is built, and it stays
    the chosen one. The form for a new assertion is there once Add an
    Assertion is pressed, and an assertion's own once Edit is, under
    its row. A form nobody has changed says what it still needs on
    one quiet line (`assertions::still_needed`); once something in it
    is changed, what is wrong is said as it was. An assertion's row
    is open at first only when it is broken, not sure, or can never
    be broken (`assertions::opens_at_first`). With no assertion the
    part says so, with Standardize and Add a Rule. Opening
    the form, from Make This the Standard Way too, and writing a
    way as the one way show Rules; taking back an accepted
    break stays on Allowed Exceptions.
  - The strip's gate is asked twice, and never on the thread that
    draws: by its hooks and ledger, which is quick, then with what is
    not pushed checked again (`drift_gate::status::rechecked`, as
    `drift gate status` does; it takes as long as two checks of the
    folder). Until that answers the strip says it is the ledger's word
    alone and shows no mark. One such check is out at a time: asked
    again meanwhile, its answer is dropped and one more is started when
    it is back; an answer for another folder, branch or commit than is
    in front when it comes is dropped the same way
    (`drift-shell::gate_recheck`, with its tests). Not done: a change
    of branch or a new commit does not by itself ask again; the strip
    is asked when the console opens, when `.drift` changes, and after
    Turn On Commit Check, Turn Off Commit Check, Check Them Now and Sign Off.
  - It answers at once on a large folder (B1, measured on GitLab's
    `app/` and `lib/`, 15,031 files read, 820 ways in 9 families, a
    release build under Xvfb at 2560x1440, scale 2). Before, each
    action held the window for 25 to 40 s: the census was drawn to
    its window 38 s after the click though the engine had it in 11,
    a new assertion's check was said after 28 s, the seal after 25,
    the gate after 21. The engine was never the wait (the census
    reads for 6.4 s on four cores and counts for 0.4, in the app as
    in `drift gate init`). Every drawing took the whole page down and
    built it again, 820 rows of libadwaita's with titles that wrap
    anywhere, which GTK needs 5 to 14 s to lay out, twice a drawing;
    and each action drew three times or more (busy, done, the gate
    read again, each echo of its own write from the folder's watch).
    Now the page is drawn in parts and only what changed
    (`Console::draw_parts`), lists are plain rows that wrap by words
    at break opportunities the model puts in (`assertions::soft`) and
    are given a part at a time (`assertions::paged`), changes to
    `.drift` are read once (`Console::read_soon`), and one change is
    checked once (`assertions::Rechecks`). After: the census is drawn
    8.7 s after the click (`drift gate init --json`: 7.0 to 7.7 s),
    the new assertion's row 0.3 s after Write and Allow (its check
    done at 8.7 s, off the window's thread; `drift check`: 6.8 s),
    the seal's row 0.6 s after Start Signing Off, the gate's 0.5 s after
    Install, and the main loop is never held longer than 0.25 s.
  - The gate is linked, not run: `drift-gtk` depends on `drift-gate`
    and `drift-flow` and calls `status::of`, `status::check_unchecked`,
    `install::install_at` and `uninstall_at`, `sealing::status_of` and
    `seal_folder`, and reads `.drift/accepted.toml` with
    `drift_flow::accepted`, each off the main thread. Nothing of the
    gate's text is parsed. Accepting a break and taking one back go
    through the engine (`flow.accept`, `flow.unaccept`).
  - Turn On Commit Check needs the program the hooks run, `drift-check`: the one
    beside `drift`, then one on `PATH`, then a checkout's
    `engine/target/release` or `debug`. With none, Turn On Commit Check says so
    and how to build it. In a Flatpak Turn On Commit Check is refused in the words
    `drift gate install` uses there (docs/gate.md, On Linux): the
    hooks would name a path only the sandbox has.
  - Signing has no terminal. `seal_folder` runs ssh-keygen with
    `SSH_ASKPASS_REQUIRE=force`, so a passphrase is asked for by the
    desktop's askpass or an agent, or the signing fails at once with
    what ssh-keygen said, shown with `drift gate seal` to run in a
    terminal. OpenSSH before 8.4 does not know the variable and uses
    askpass only with no terminal, which is so here.
  - libadwaita 1.5 crashes measuring an `AdwAlertDialog` whose content
    width is set: the dialogs here ask the width of their content.

- Capabilities in the Flow Console (C7 of docs/capabilities.md): done
  on Linux, ahead of the Mac (`drift-gtk/src/flow/console/capabilities.rs`
  and `flow/why.rs`; the model, with every word shown, in
  `drift-shell::capabilities`; what it does is in docs/flow.md,
  "Capabilities" under The Flow Console). The census ranked, the quiet
  ones folded; a capability's ways grouped by what they go through,
  ten at first and fifty more at a time from the engine, each a line
  cut short with the whole of it on hover, and Why and Make Standard
  in a column of their own at the end of the row; Also Allow Here and
  Stop Holding, and Sign Off where the change waits for a seal; the
  folder's packages with the unrecorded, unknown and stale, and
  Record in the Lock; Not Recorded, what the manifests list that the
  lock does not, each with Record as None
  (`flow.capabilities_record`). In the editor, a capability break's hover and
  problem say `breaks:`, `why:` and `use:` (the engine's diagnostic
  has the first; the rest is the last check's `capability`, kept by
  the window), and Why Is This a Capability? shows the chain in a
  popover. Two commands: Capabilities (`flow.capabilities`) and Why
  Is This a Capability? (`flow.why_capability`, in the editor's menu
  too, named for the capability the line carries). Under a capability
  whose sanctioned way is a function of the folder's, after its ways
  and apart from them, Looks Like: the functions shaped like it (C5),
  each with where it is, how alike and what they share, and Confirm
  (`confirm` of `flow.config_edit`) and Dismiss (`dismiss`), after
  which the census is taken again; a suggestion is never counted.
  Make This the Standard Way... (`flow.point_capability`, in the
  editor's menu) points at the function the caret is in
  (`flow.capability_point`, taking a census first if there is none),
  shows what it looks like and its look-alikes first, then makes it
  the sanctioned way (`flow.capability_define`) of the capability its
  effects fit, or of a capability of the folder's own named in words,
  or holds the capability it fits to it through Make This the One
  Way. The model is `drift-shell::lookalikes`; the dialog is
  `drift-gtk/src/flow/point.rs`.
  - Measured on a copy of a GitLab checkout (8,464 files read, 9
    capabilities, Configuration and secrets 275 ways in 211 files), a
    debug build under Xvfb at 2880x1800, scale 2: the census is
    painted 0.41 s after the engine answers, and a capability opened
    0.61 to 0.64 s after its click (`DRIFT_CONSOLE_TIMES=1` says
    both). The census itself is the engine's, about two minutes in
    that debug build.
  - flow.config says `capability` and `no_unrecorded` of a
    requirement over a capability, so that Rules does not take
    it for one of calls and write it back without them.

## Parity gaps (audit of 2026-12-08)

What the Mac app does that drift for Linux does not yet, from
`Sources/`, docs/keys.md, docs/PLAN.md and the README, against `linux/`
as of main at 598abe3 with the several-folder windows. Each line names
the thread that owns it; a line goes when its PR merges. Commands are
by their name in docs/keys.md: 3 of its 182 have no action on Linux,
`app.hide`, `app.hide_others` and `file.open_in_full_window` (Quick
Edit, from Finder), which have no Linux meaning and stay without one.

**Shipping** (thread "Ship drift through apt with updates")
- The Flatpak and AppImage (L10).

**Engine** (needs a Mac make check)
- Set Language starts again the server the document was shown to (the
  engine has no command that closes one document with its server).
