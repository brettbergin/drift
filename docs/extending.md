# Extending drift

Use a feature to automate the editor, register commands or display
panels, status text and margin marks. A feature runs as a separate
process and exchanges JSON with the editor. For language support,
[write a pack](packs.md).

For the [Windows preview](windows.md#local-tools-and-features), use
the same JSON lines protocol over authenticated local named pipes.
Install features under `%LOCALAPPDATA%\Drift\features`. The socket
paths and launch commands below apply to macOS and Linux.

## A feature in five minutes

From a source checkout, scaffold a Python 3 feature in a new directory.
Run it while the editor is open.

```sh
make feature NAME=todo DIR="$HOME/drift-features"
python3 "$HOME/drift-features/todo/todo.py"
```

Choose **Add to Todo** and **Show Todo** in the command palette.
On Mac you can also use the Features menu. Ctrl+C stops the process.
The generated README explains how to change and test it. Omitting
`DIR` creates `features/todo` in the checkout.

## Features drift starts

```
make feature NAME=todo DIR=~/.config/drift/features
```

drift looks in `~/.config/drift/features` when it starts (the
`features` folder beside [keys.toml](keys.md), so `XDG_CONFIG_HOME`
and `DRIFT_CONFIG_DIR` move it; `DRIFT_FEATURES_DIR` names it
outright). Each folder in it with a `feature.toml` is a feature, and
`run` in that file says how to start it:

```toml
id = "todo"
run = ["python3", "todo.py"]
permissions = ["read"]

[settings]
item = "Item"
mark_saved = true
```

- drift runs it from its own folder, with `DRIFT_SOCKET` set to where
  drift listens and the search path your login shell has, once drift
  is listening and has asked your shell where your tools are. A
  folder with no `feature.toml` is passed over.
- **`permissions` says what it may ask of drift**, and `DRIFT_TOKEN`
  is the token it gives to be known by: see
  [Permissions](#permissions). A word there that is no permission is
  a reason not to start it, and is said as the others below are.
- **It is started again if it stops.** One that had run for ten
  seconds or more is started again at once; one that stops sooner
  waits a second, then two, then four, up to a minute, for as long as
  drift runs.
- **That one did not start is said once**, in the status line and in
  the log (`make logs`): one whose `run` cannot be read, one that
  cannot be run, and one that stops in its first ten seconds, with
  the last line it wrote to standard error. drift goes on trying.
- **It is stopped when drift quits**, or when drift stops listening
  (`control.socket = false`). Its standard output goes nowhere.
- **The folder is read again when it changes.** A feature put in it
  while drift runs is started then; one taken out is stopped; one
  whose `run` is changed is stopped and run the new way; and one that
  is as it was is left running.
- `id` is what the feature calls itself when it connects, if that is
  not its folder's name, and `[settings]` is its settings: see
  [Settings](#settings).

## From a terminal

`drift ctl` asks one thing of the drift that is running and prints
the answer:

```
drift ctl app.windows
drift ctl app.open '{"path": "/Users/me/code/app.py"}'
drift ctl app.say '{"text": "hello"}'
drift ctl app.run '{"command": "file.save"}'
drift ctl app.run '{"command": "todo.add", "wait": false}'
drift ctl edit.insert '{"doc": 12, "text": "written from outside"}'
drift ctl commands.list
drift ctl commands.describe '{"command": "edit.insert"}'
```

The word after `ctl` is a command and the one after that its
arguments, a JSON object in quotes. What it prints is the command's
result, as JSON. Its exit status:

| Status | Means |
|--------|-------|
| 0      | The command was run |
| 1      | drift refused it: the code and the reason are on standard error |
| 64     | It was not asked properly |
| 69     | No drift is listening |

`drift ctl --socket <path> <command>` names the socket outright.
`drift` is the launcher `make install` puts in `~/.local/bin`; the
program it runs for `ctl` is in the app, at
`Contents/Helpers/drift-ctl`, and can be run by itself.
On Linux `drift ctl` is the `drift` binary itself, which answers it
before it starts a window; so is `drift --wait`, which opens the files
in the drift that is running (starting one if none is) and returns once
their tabs have closed.

## The socket

Only the current user can open the socket. Drift rejects connections
from other users. The [permission model](#permissions) determines what
a connected process can do.

| Platform | Default socket |
| --- | --- |
| macOS | `~/Library/Application Support/drift/ctl.sock` |
| Linux | `$XDG_RUNTIME_DIR/drift/ctl.sock` or the state directory's `ctl.sock` (normally `~/.local/state/drift/ctl.sock`) |

`DRIFT_SOCKET` specifies a path for the app and its clients. A private
session (`DRIFT_SESSION_FILE`) uses a socket beside the session file.
A second instance logs a conflict and runs without a socket. A stale
socket can be reused.

## Lines

Send one UTF-8 JSON object per line. A request needs `cmd` and can
include `args` and any `id`. Drift echoes the ID in its reply.

```json
{"id":1,"cmd":"doc.new","args":{"text":"hello"}}
```

Expect a result or an error.

```jsonl
{"id":1,"ok":true,"result":{"id":12,"lines":1}}
{"id":2,"ok":false,"error":{"code":"unknown_command","message":"..."}}
```

An event has an `event` name and no request ID. Events can arrive
while a reply is pending. Features receive their own command, panel
and settings events automatically. [Subscribe](#events) for window events.

Drift ignores empty lines and replies `bad_request` to malformed requests.
A line over 16 MB or a blocked write lasting two seconds closes the
connection. Keep reading while waiting for a particular reply.

## Commands

The [engine reference](commands.md) lists arguments and results.
`drift ctl commands.describe` includes shell commands too. Inspect
`access` for required permissions and `changes` for which windows
refresh (`nothing`, `document` or `everything`).

- Use `app.windows` to get the running instance's document and workspace
  IDs. `doc.open` and `doc.new` create engine documents. Use `app.open`
  to display a file in a window.
- Long-running commands return job IDs. Poll the matching command for
  jobs you start. Test-only `*.wait` calls block the UI. Observe the
  [polling restrictions](#permissions) for Git and language servers.
- Commands that could lose uncommitted work return a question. Show
  the risk and get approval before resending with `"confirmed": true`.
  This also applies to `lsp.apply` deleting or overwriting a file.

### Window commands

| Command        | Arguments | What it does |
|----------------|-----------|--------------|
| `app.windows`  |           | `{windows}`: each window, the one in front first, with its `folder` and `workspace` if it is on a folder, and its `tabs`: each a `doc`, a `title`, a `path` if it has one, whether it is `current`, and whether it is `edited` |
| `app.open`     | `path`    | Opens a file as a tab of the window in front, or a folder in a window on it, as the `drift` launcher does. The path starts at `/`. `no_such_file` if nothing is there; `not_opened` if drift could not open what is, which it also says in the window, as when a person asks |
| `app.add_folder` | `path` | Adds a folder to the window in front, as Add Folder to Window does and `drift --add` asks: one the window has, or one inside one it has, is shown in its tree instead, and a window on no folder goes onto it. The path starts at `/`. `no_such_file` if nothing is there; `not_a_folder` for a file; `not_added` if drift did not add it, which it says in the window |
| `app.say`      | `text`    | Says it in the status line of the window in front, until the caret next moves |
| `app.commands` |           | `{commands}`: every menu command (`id`, `title`, and `key` if it has one, as [keys.toml](keys.md) writes keys) and every command a feature added (`id`, `title`, `feature`, and `key` if keys.toml gives it one) |
| `app.run`      | `command`, and if wanted `wait` and `timeout` | Runs a menu command, or a feature's, in the window in front, as choosing it from the menu would, and is answered when it is done. A menu command is done when what it does has been done: one that puts up a sheet, when the sheet is up; one that ends drift is never answered, and the connection closes. A feature's command is done when the feature says so (`command.done`), and the answer is the `result` it gives; `feature_gone` if it goes first, and `timed_out` if it has not said so in `timeout` seconds, which is 30 unless the call says. The feature is not stopped: it may be at it still. With `"wait": false` it is answered as soon as the command is handed over. `no_such_command` if there is none; `not_now` if it has nothing to act on. `drift ctl` waits a minute for an answer, or five seconds longer than the `timeout` it was given |
| `events.subscribe` | `events` | Says what this connection is to be told of, from the list under [Events](#events): it replaces what it asked before, and `[]` is nothing. `{events}`: what it will be told of |
| `commands.describe` | if wanted `command` | `{commands}`: what every command takes and gives, the engine's and these, or the one named (see above) |
| `connection.identify` | `token` | Says which program this is, by the token it was started with (`DRIFT_TOKEN`). `{name, permissions}`: who drift takes it to be and what it is allowed; `bad_token` if drift gave no such token. See [Permissions](#permissions) |

### Feature commands

| Command              | Arguments | What it does |
|----------------------|-----------|--------------|
| `feature.register`   | `id`, and any of `title`, `commands`, `panels` | Adds a feature, or says again what one this program added is. `{feature, commands, panels, settings}`: how many of each it has, and its [settings](#settings) |
| `feature.unregister` | `id`      | Takes it away, with its status item and its marks |
| `panel.set`          | `panel`, and what its kind takes: see [Panels](#panels) | Says what a panel shows |
| `status.set`         | `feature`, `text` | Says what the feature's [status item](#a-status-item) reads. `""` takes it away |
| `marks.set`          | `feature`, `doc`, `marks` | Makes the feature's [marks](#marks) in a document the ones given, in place of those it had there. `[]` is none |
| `panel.show`         | `panel`   | Puts the panel down the side of the window in front. The keyboard stays where it was |
| `command.done`       | `run`, and if wanted `result` | Says that the run of one of this feature's commands numbered `run` is done. Whoever ran it with `app.run` is answered then, with `result` (any JSON) or `{}`. A run nobody waits on is done all the same |

## A feature

```json
{"id": 1, "cmd": "feature.register", "args": {
  "id": "todo",
  "title": "Todo",
  "commands": [{"id": "todo.add", "title": "Add to Todo"}],
  "panels": [{"id": "todo.list", "title": "Todo", "kind": "list"}]
}}
```

Use a lowercase feature ID starting with a letter. Digits, `-` and
`_` can follow. Prefix command and panel IDs with it. Their titles
appear in the UI. The registering connection owns the feature and its
panels until it closes. Registering again replaces the definition but
retains contents of panels with the same IDs and kinds.

Commands appear in the Features menu and palette. Users can
[bind keys](keys.md#feature-commands). When someone runs the command,
including through `app.run`, handle the event and return the same `run`
in `command.done`.

```jsonl
{"event":"command","command":"todo.add","run":4}
{"cmd":"command.done","args":{"run":4}}
```

A waiting client receives `timed_out` after 30 seconds unless it
sets a different `timeout`.

## Permissions

**Install only trusted features.** They run as your user, can call
Git and write files directly, and can read your full-access token.
Drift uses the permissions declared in `feature.toml` without prompting.
The restrictions help prevent accidental commands on an identified
connection. They provide no process isolation.

| Permission | Lets it |
|------------|---------|
| `read`  | Ask what drift holds: documents and their text, cursors, windows, folders and their files' names, searches, outlines, what git and the language servers say; and be told of events |
| `edit`  | Change open documents: their text, cursors, selections, folds, and what is picked out in them |
| `files` | Read and write files through drift: open, save, reload, replace in files, apply a server's edit, open a folder |
| `git`   | Change a repository: stage, commit, switch, stash, pull, push, discard |
| `run`   | Have programs run: any menu command (`app.run`), a language server, and where git, servers, and packs are looked for |

Specify `permissions` explicitly. Omitting the field grants full
access. `make feature` starts with `["read"]`. An empty list allows
only commands marked `always`, including registration and updates
to the feature's own UI.

### Identify a connection

Drift gives each managed feature a fresh `DRIFT_TOKEN` at startup.
Send it first in `connection.identify`. A request outside the declared
permissions returns `not_allowed`.

```json
{"cmd":"connection.identify","args":{"token":"..."}}
```

`drift ctl` uses `DRIFT_TOKEN` if present, otherwise the owner's
`ctl.token` beside the socket. **By default, a client that omits its
token has full access.** With `control.require_token = true`, a new
connection receives `token_needed` until it identifies successfully.

- `read` covers unsaved documents and file names across all open folders.
  Avoid `git.poll` and `lsp.poll` from a feature. Both consume results
  only once and can take an answer a window needs.
- Treat `run` as full access. Menu commands can save, commit and push.
  A client can supply its own confirmation, so `git` alone can discard work.

## Panels

A window has one side panel. Choose one of the following kinds.
Table columns have fixed order and size. Features cannot open windows.

| Kind   | `panel.set` takes | What a person can do |
|--------|-------------------|----------------------|
| `list` | `items`: each a `title`, and if wanted a `detail` (shown at the row's end) and an `id` | Move through the rows with the arrows; choose one with Return or a double click. The feature is sent `panel.chosen` with the row's `id`, or its place in the list if it has none |
| `text` | `text`            | Read it. It is wrapped to the panel and scrolls |
| `tree` | `items`: each as a list's, and if wanted `children` (items again, to 32 deep) and `open` (whether its children show to begin with: they do not unless it says so) | As a list; and open a row with the right arrow or a click on its arrow, close it with the left. `panel.chosen` has the row's `id`, or its place if it has none: `"0.2"` is the third row under the first |
| `table` | `columns`: the name of each; and `rows`: each its `cells`, words for each column in turn (fewer is blank at the end; more is refused), and if wanted an `id` | As a list. `panel.chosen` has the row's `id`, or its place |
| `form` | `fields`: each an `id`, and if wanted a `label`, a `kind` (`"text"`, which it is if none is said, `"check"`, or `"choice"`), a `value` to start with (words; true or false for a check), and for a choice its `options`; and if wanted `submit`, what the button says | Fill in the fields and press the button, or Return. The feature is sent `panel.submitted` with `values`: what each field holds, by its `id` |

```jsonl
{"cmd":"panel.set","args":{"panel":"todo.tree","items":[{"id":"todo","title":"To do","open":true,"children":[{"id":"3","title":"Write it down"}]}]}}
{"cmd":"panel.set","args":{"panel":"todo.table","columns":["Item","State"],"rows":[{"id":"3","cells":["Write it down","to do"]}]}}
{"cmd":"panel.set","args":{"panel":"todo.new","submit":"Add","fields":[{"id":"title","label":"What to do"},{"id":"done","label":"Done already","kind":"check"},{"id":"size","label":"Size","kind":"choice","options":["small","large"]}]}}
{"event":"panel.submitted","panel":"todo.new","values":{"title":"Write it down","done":false,"size":"small"}}
```

A panel is shown from Features > Show, or when its feature asks
(`panel.show`). It takes the tree's place down the side of a window,
on a folder or not; View > Sidebar puts it away, and Show Files gives
the side back to the tree. Escape gives the editor the keyboard.

A list, a tree, and a table keep their selection on the row it was on
when the feature sets them again, as long as that row's `id` is still
there: give rows ids if their order changes. A row of a tree a person
opened or closed stays as they left it, whatever `open` says, until
another panel is shown. A field of a form keeps what a person put in
it when the feature sets the form again, unless the feature gives
that field something else than it gave before.

## A status item

```json
{"cmd": "status.set", "args": {"feature": "todo", "text": "3 to do"}}
```

A feature has one status item: a few words at the end of the status
line of every window, after where the caret is and what git says.
Features' items are in order of the features' names. It is one line,
and no more than 60 characters: the rest is cut. `""` takes it away,
and it goes when the feature does. It cannot be clicked.

## Marks

```json
{"cmd": "marks.set", "args": {"feature": "todo", "doc": 12, "marks": [
  {"line": 41, "note": "Look this over", "color": "yellow"}]}}
```

A mark is a noninteractive dot in the margin of a line of a document, in the first
row of the line. `line` counts from 0; `note` is what the pointer is
told when it rests on the dot, and may be left out; `color` is one of
`blue` (which it is if none is said), `green`, `yellow`, `orange`,
`red`, `purple`, and `gray`.

- **A feature's marks in a document are set together.** `marks.set`
  replaces the ones that feature had there, and nobody else's.
- **A mark stays on its text.** Lines typed or taken away above it
  move it with its line, and undo moves it back. The engine keeps
  where it is; `marks.list` with a `doc` gives every feature's marks
  there, each with its `owner` and the `line` it is on now, and the
  `revision` that list is. Given `since`, the revision last listed,
  and nothing has moved, it lists nothing and says `unchanged`. An
  edit's answer carries the revision as `marks` once a document has
  had marks, so a window need not ask after a change that moved none.
- **A file read again from disk keeps them.** Each goes to the line
  with the text its line had (the nearest, if there are several),
  failing that stays on the line it was on, and goes when there is no
  such line any more. When a window reads the file again, each
  feature with marks in it is sent `{"event": "marks.changed",
  "feature": "todo", "doc": 12, "path": "...", "marks": [...]}`: the
  marks it has there now, each a `line`, a `note`, and a `color`, so
  that it can set again what went. It is not asked for: a feature is
  told of its own marks.
- **They go with the feature**, and with the document when it closes.
- A line that two features marked has one dot, the colour of the
  first by name, and both notes. A line that is a step of the open
  flow path shows that step's dot and not a feature's.
- A line past the end, or a colour that is not one of those, is
  refused (`bad_arguments`), and the marks are left as they were.

## Settings

Declare defaults in the [feature manifest](#features-drift-starts).
[User overrides](config.md#a-features-settings) replace individual
values. Strings, numbers, booleans and lists are supported. Drift logs
unknown or mistyped overrides and ignores them. A manually started
feature receives its overrides directly and applies its own defaults.

`feature.register` returns the effective `settings`. A change in the
database or manifest sends the full set again only if the values change.

```json
{"event":"settings.changed","feature":"todo","settings":{"item":"Task","mark_saved":true}}
```

## Events

A program, a feature or not, asks to be told of what happens in
drift's windows with `events.subscribe`:

```json
{"id": 2, "cmd": "events.subscribe", "args": {"events": ["doc.saved", "caret.moved"]}}
```

| Event         | Says | When |
|---------------|------|------|
| `doc.opened`  | `doc`, and `path` if it has a file | A window opened a document in a tab: a file, a new document, a draft brought back with the session. A document opened in two windows is told of twice |
| `doc.saved`   | `doc`, `path` | A window saved a document to its file |
| `doc.closed`  | `doc`, and `path` if it has a file | A window closed a document's tab, or closed with it |
| `caret.moved` | `doc`, `path` if it has a file, `line`, `column` | The caret of the view with the keyboard came to rest somewhere else: it is said once it has been still for a fifth of a second, not on its way. `line` and `column` count from 0, as the engine's commands count them |

`doc` is the number commands know the document by. What a program does
with engine commands (`doc.new`, `doc.save`) is not told back to it:
these are what the windows do.

For selection, text or Git changes, query `app.windows`, `doc.info`
or `git.status` as needed.
