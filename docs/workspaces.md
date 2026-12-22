# Several folders in one window: a plan

Status: agreed 2026-12-05; all three phases built (see "Phases"). The
three questions at the end were answered then (see "Settled").

Today a drift window is on one folder or on none. Open Folder and Close
Folder (`file.open_folder`, `file.close_folder`) change which folder
that is. This plan is for a window that holds several folders at once,
added and taken away while it stays open: a service and the library it
uses, or a repository and the documents beside it.

## What stays as it is

- A window on one folder looks and works as it does today. A workspace
  is just a window that has more than one folder in it. There is no
  separate mode to switch on.
- Each folder is still a folder of its own to the engine. The engine
  can already hold several folders open at once, each with its own
  number from `workspace.open`, because every window already opens
  its own. Its index, its language servers (started per folder root)
  and its git state (per repository) are kept apart already.

## What the user does

| Command | What it does |
|---|---|
| Add Folder to Window... | Asks for a folder and adds it to this window's tree, below the others. A folder that is open already, here or inside one that is, is shown and selected instead of being added twice. A window with no folder simply gets it, as Open Folder does. |
| Remove Folder from Window | On a folder's top row in the tree (context menu), or from a list of the window's folders. Tabs of its files stay open as plain files. If a task is running in it, drift asks first. Removing the last folder is Close Folder. |
| Open Folder... | As now: the window goes onto that one folder alone. If the window has several, it asks first, since all of them go. |
| Close Folder | As now, for all of the window's folders at once. |

There are no saved workspace files: the session remembers each window's
folders, and that is enough. A folder opened from Finder or dropped on
the Dock icon opens a window of its own, as today; Add Folder to Window
is the way to put a second folder in a window.

From the command line, `drift --add <folder>` adds a folder to the
window in front, as `code --add` does in VS Code.

## How the sidebar shows several folders

- The tree has one top row for each folder, in the order they were
  added, and they can be dragged to reorder. Each top row shows the
  folder's name, with its parent folder's name in grey when two names
  are the same (`api - work`, `api - fork`). If those still collide, drift
  shows enough of each parent path to tell them apart. Each one opens
  and closes like any other folder row, and its context menu adds Remove Folder
  from Window.
- A window with one folder shows no top row, just as today, so nothing
  changes for single-folder windows.
- The search panel puts a folder's name over each folder's results,
  and the file rows under them.
- The changes panel shows one section for each repository, with its
  branch in the header. Committing happens in one repository at a
  time, the one whose section has the keyboard.
- Flows: Find Flows looks in the folder of the file being read, and the
  panel says which folder that is. Looking across folders is left out
  on purpose, because the rules (`.drift/flow.toml`) belong to one
  folder.
- The status line shows the branch of the repository the file in front
  belongs to.

## Lists that cover the whole window

Go to File, Go to Symbol in Folder, Find in Files, Find References with
no server, and Run Task cover every folder in the window. Each item
shows its folder's name where the folders would otherwise be confused.
Tasks run in the folder they come from.

## What the session saves

`Session.Window` now has `folder` (a string) and `treeOpen` (paths
under it). It gains:

```json
"folders": [
  {"path": "/Users/me/code/api", "treeOpen": ["src"]},
  {"path": "/Users/me/code/lib", "treeOpen": []}
]
```

- A window with one folder keeps writing `folder` and `treeOpen` as it
  does now, so a session file written for one folder is the same as
  today's.
- A window with several also writes `folder` as its first folder, so an
  older drift that reads the file opens on that folder and loses
  nothing worse than the others.
- When a session is brought back, a folder that is gone is dropped and
  the window keeps the rest, the way open folders in the tree are
  dropped today.

## What the engine needs

The engine does not need a new idea of a workspace. What it needs is
for these commands to take a list of folders as well as one, so that
results are ranked together rather than stitched together in Swift:

| Command | Change |
|---|---|
| `workspace.find` (Go to File) | Takes `workspaces: [number]` as an alternative to `workspace`. It ranks across all of them, and every result says which folder it came from. |
| `search.start` | The same. Progress and `stale` are reported for each folder. |
| `symbols.find` (Go to Symbol in Folder) | The same. |

Each change needs an entry in `describe.rs` and regenerated
`docs/commands.md`. Language servers need nothing new: a file is
already served by the server for its folder's root. Git needs nothing
new either, since it already works per repository.

## How the shell has to change

`EditorWindowController` has a single `workspace` in about 300 places
across 22 files. The plan is to give it `folders: [Workspace]` and two
lookups: the folder of a document (from its path) and the folder in
front (that of the file in front, or the first). Most of those places
want "the folder of this file" and will switch to that lookup.
Searching, Go to File, and tasks will use the whole list.

## Phases

Each phase is one PR, with tests first and the window tests running
headless.

1. **Model, tree, add and remove, session.** Covers `folders`, the
   per-document folder lookup, the tree's top rows, Add and Remove,
   reorder, session read and write, and `drift --add`. Everything else
   still uses the folder in front, so nothing breaks. This is the
   largest phase. Built. Decided while building: a
   folder that holds one of the window's is refused with a message,
   not put in its place; top rows come back from a session open; a
   file dragged from one folder of the window into another is copied;
   `drift --add` goes through a new shell command, `app.add_folder`.
2. **Lists across folders.** The engine's `workspaces` arguments, then
   Go to File, Go to Symbol, Find in Files, references with no server,
   and Run Task across folders. Built. Decided while building: a
   search across folders is one search per folder under one number,
   and each folder's own number can be asked too; `search.poll` takes
   `after` as a list, one for each folder. Replace All asks once and
   replaces in each folder, which keeps its own undo; Undo Replace in
   Files puts back each. A task's tab is named with its folder, so the
   same command in two folders has two tabs. Every row of a list names
   its folder in a window of several, not only where two would clash.
   References a language server gives are listed as before, from the
   folder in front.
3. **Git and flows.** The changes panel by repository, the status
   line's branch per file, and flows per folder. Built. Decided while
   building: the panel has one message field, which commits to the
   repository chosen in it (by a row, or a click on its heading; at
   first the folder in front's), and says which; the rest of the Git
   menu acts on the repository of the file in front; a look for flows
   stays the folder's it was made in, whichever folder is in front.

## Settled

1. No `.drift-workspace` files: the session remembering each window's
   folders is enough.
2. A folder opened from Finder or dropped on the Dock icon still opens a
   window of its own; Add Folder to Window is the only way to add one.
3. Adding a folder that lies inside one already open shows it in the
   tree and selects it; it does not become a root of its own.

## Ownership contracts

Choose a target once. Switching tabs may change the default for the
next command. Keep the owner of a pending operation until it ends, or
cancel the operation when that owner goes away.

- A document is identified by its real file path in the engine. The
  engine may share it across views and windows. Opening a file already
  in memory returns that document. After an external write, refresh
  clean buffers and leave pending user edits intact.
- Each desktop folder owner opens a workspace with lease=true. Balance
  each acquisition with one close. Other windows sharing that ID keep
  their indexes, searches and servers until the last owner releases it.
- Use the workspace ID with a validated folder-relative path, or an
  absolute target, for navigation. Keep display labels separate from
  targets. Never send a tree index or an absolute name to a relative opener.
- The chat process starts in the open folder. WorkspacePaths maps file
  names to the enclosing Git checkout before looking up committed bytes.
  Explicit scope / includes the whole checkout. History and Undo Task
  refer to the checkout. Git operations use its root and repository paths.
- Pass the review identifier from git.diff back for hunk and line actions,
  including confirmation. Re-read before applying the reviewed patch.
  Replace All and its undo skip external file links. An alias within
  the folder shares its target's dirty state.

Run make workspace-integrity for the shared checks in gate-suites.
make check runs the Swift window tests, including switching between
two repositories with the same filenames. make linux-check exercises
the GTK build, tests, installed gate and smoke run. Runtime identity,
review freshness and filesystem containment require behavioral tests.
The sealed policy files are unchanged.
