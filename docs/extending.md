# Extending drift

A feature is a program outside drift that talks to a running drift
over a socket. It can run any command drift has, add commands and
panels of its own, be told when they are used, and be told when a
file is opened, saved, or closed and where the caret is. drift is not
rebuilt for it, and it can be written in anything that can open a
socket and write JSON. `make feature NAME=todo` makes one that works,
and drift starts the ones in its features folder by itself.

A language is not a feature: it is a pack, which is data
([packs.md](packs.md)).

## A feature in five minutes

```
make feature NAME=todo DIR=~/drift-features
python3 ~/drift-features/todo/todo.py      # while drift is running
```

drift's menu bar now has a Features menu with "Add to Todo" and "Show
Todo", and the command palette has them too. Saving a file adds an
item to look it over. Stop the program (Ctrl+C) and they go. The folder has the feature (`todo.py`, Python 3
and nothing else), its tests against a stand-in for drift
(`python3 -m unittest test_todo.py`), and a README. Change `register`
and `handle` into what you want.

Without `DIR` the folder is `features/todo` under the folder you ran
make in. A feature may be anywhere: it is not built with drift.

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
run = ["python3", "todo.py"]
permissions = ["read"]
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
- The folder is read once, when drift starts listening: a feature
  added to it later is started by the next drift.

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

## The socket

drift listens at `~/Library/Application Support/drift/ctl.sock`.
`DRIFT_SOCKET` names another place, for drift and for whatever talks
to it. `control.socket = false` in [config.toml](config.md) stops
drift listening.

- **It is yours alone.** The file can be opened by nobody else, and a
  connection from another user is closed unread.
- **Whoever can connect, and gives no token, can do what you can do
  in drift**, which includes writing files and talking to git. A
  feature drift started is held to what its `feature.toml` allows,
  and `control.require_token` has drift listen to nobody who gives no
  token: see [Permissions](#permissions), which also says what
  neither keeps out. A command that would lose work still answers
  with its question first (see below), but a program can answer the
  question itself.
- **One drift has it.** A second drift started while one is listening
  goes on without a socket and says so in the log (`make logs`). A
  file left by a drift that has gone is taken over.
- A drift that keeps its session somewhere of its own
  (`DRIFT_SESSION_FILE`, as a test run does) listens beside it, not
  in the usual place.

## Lines

Everything is a JSON object on one line, in UTF-8.

A request:

```json
{"id": 1, "cmd": "doc.new", "args": {"text": "hello"}}
```

`id` is anything, or nothing; `args` may be left out. The answer comes
back on the same connection with the same `id`:

```json
{"id": 1, "ok": true, "result": {"id": 12, "lines": 1}}
{"id": 2, "ok": false, "error": {"code": "unknown_command", "message": "..."}}
```

An event is something drift tells a program. It has an `event` and no
`id`, and can come between a request and its answer:

```json
{"event": "command", "command": "todo.add", "run": 4}
{"event": "panel.chosen", "panel": "todo.list", "item": "3"}
{"event": "doc.saved", "doc": 12, "path": "/Users/me/code/app.py"}
```

A feature is told of its own commands and panels. Anything else it is
told of only if it asks: see [Events](#events).

A line that is not a request is answered `bad_request`, and the
connection goes on. An empty line is nothing. A line longer than 16 MB
closes the connection.

Read what drift sends. Answers and events are written from the thread
drift's windows are on, so a program that takes none of what it is
sent for two seconds is let go: its connection is closed, and what it
added goes.

## Commands

**Any command the engine has can be sent**: the ones the menus, the
keys, and the tests use. They are named `doc.*`, `edit.*`,
`cursor.*`, `find.*`, `fold.*`, `workspace.*`, `search.*`,
`symbols.*`, `syntax.*`, `lsp.*`, `git.*`, `flow.*`, and take and
give what they take and give inside drift.

**What each takes and gives is in [commands.md](commands.md)**, and
drift says the same as data: `drift ctl commands.describe` answers
with every command, the engine's and the shell's, each with what it
is `about`, its `params` (a `name`, a `type`, whether it is
`required`, and what it is), its `result` in words, the `access` a
feature needs to send it, and what it `changes`. `{"command":
"edit.insert"}` asks about one. The engine's descriptions are held to
its commands by tests: a command with no description fails one, and
each parameter described is put to its command to see that it is
read, and as the kind it is said to be. What a command gives is
described in words, and no test reads those.

- A command names what it acts on by number: a document (`doc`), a
  folder (`workspace`), a look. `app.windows` gives the numbers of
  what the windows show, under the same names. A number is good for
  as long as drift runs.
- What a program changes shows in the windows at once, and only the
  windows it could have changed do anything. A command that only
  reads (`changes` is `nothing`) has no window do anything; one that
  names a document or a view (`document`) has the windows that show
  that document take it in again; the rest (`everything`) have every
  window take in every document, as every command once did. Timed on
  four windows of three tabs each, a hundred commands cost 252 ms of
  the windows' thread when each had every window take everything in,
  35 ms when each named one document, and nothing when each only
  read: at a hundred commands a second, a quarter of every second
  before, and a thirtieth or none now.
- `git.*`, `lsp.*`, `search.*`, `symbols.*`, and `flow.*` commands
  that take time answer with a number, and their answer is asked for
  with the matching `*.poll`. Nothing waits; do not use `*.wait`,
  which is for tests and holds every window up while it waits.
- A command that would lose work that is in no commit does nothing
  and answers with the question to ask, saying what would be lost.
  Sent again with `"confirmed": true`, it is done.
- A document made with `doc.new` or `doc.open` here is in the engine
  and in no window. `app.open` is what puts a file in a window.

These are the shell's:

| Command        | Arguments | What it does |
|----------------|-----------|--------------|
| `app.windows`  |           | `{windows}`: each window, the one in front first, with its `folder` and `workspace` if it is on a folder, and its `tabs`: each a `doc`, a `title`, a `path` if it has one, whether it is `current`, and whether it is `edited` |
| `app.open`     | `path`    | Opens a file as a tab of the window in front, or a folder in a window on it, as the `drift` launcher does. The path starts at `/`. `no_such_file` if nothing is there; `not_opened` if drift could not open what is, which it also says in the window, as when a person asks |
| `app.say`      | `text`    | Says it in the status line of the window in front, until the caret next moves |
| `app.commands` |           | `{commands}`: every menu command (`id`, `title`, and `key` if it has one, as [keys.toml](keys.md) writes keys) and every command a feature added (`id`, `title`, `feature`) |
| `app.run`      | `command`, and if wanted `wait` and `timeout` | Runs a menu command, or a feature's, in the window in front, as choosing it from the menu would, and is answered when it is done. A menu command is done when what it does has been done: one that puts up a sheet, when the sheet is up; one that ends drift is never answered, and the connection closes. A feature's command is done when the feature says so (`command.done`), and the answer is the `result` it gives; `feature_gone` if it goes first, and `timed_out` if it has not said so in `timeout` seconds, which is 30 unless the call says. The feature is not stopped: it may be at it still. With `"wait": false` it is answered as soon as the command is handed over. `no_such_command` if there is none; `not_now` if it has nothing to act on. `drift ctl` waits a minute for an answer, or five seconds longer than the `timeout` it was given |
| `events.subscribe` | `events` | Says what this connection is to be told of, from the list under [Events](#events): it replaces what it asked before, and `[]` is nothing. `{events}`: what it will be told of |
| `commands.describe` | if wanted `command` | `{commands}`: what every command takes and gives, the engine's and these, or the one named (see above) |
| `connection.identify` | `token` | Says which program this is, by the token it was started with (`DRIFT_TOKEN`). `{name, permissions}`: who drift takes it to be and what it is allowed; `bad_token` if drift gave no such token. See [Permissions](#permissions) |

And these add to drift:

| Command              | Arguments | What it does |
|----------------------|-----------|--------------|
| `feature.register`   | `id`, and any of `title`, `commands`, `panels` | Adds a feature, or says again what one this program added is |
| `feature.unregister` | `id`      | Takes it away |
| `panel.set`          | `panel`, and `items` or `text` | Says what a panel shows |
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

- A feature's `id` is small letters, digits, `-` and `_`, starting
  with a letter. Its commands and panels are named for it: `todo.add`.
  A command and a panel each have a `title`, which is what a person
  reads. The feature's own `title` is kept and shown nowhere yet.
- **It belongs to the connection that added it.** While that
  connection is open nobody else can take its name, and only it can
  change its panels. When the connection closes, what it added goes:
  from the menu, the palette, and any window that showed its panel.
- Registering again on the same connection replaces what was said
  before. A panel that is still there, and still the kind it was,
  keeps what it showed.
- Its commands are in the Features menu and the command palette, and
  on the keys [keys.toml](keys.md) gives them by their ids
  (`todo.add = "cmd+ctrl+t"`). When one is run, by a person or by
  `app.run`, the feature is sent `{"event": "command", "command":
  "todo.add", "run": 4}`. What the command does is the feature's to
  do, by sending requests of its own; when it has done it, it sends
  `command.done` with the `run` it was given, so that a program that
  ran the command knows it is done. A feature that never says so
  keeps that program waiting half a minute, or as long as its
  `"timeout"` says, and then it is answered `timed_out`.

## Permissions

A feature drift starts says what it may ask of drift, in its
`feature.toml`:

```toml
permissions = ["read", "edit"]
```

| Permission | Lets it |
|------------|---------|
| `read`  | Ask what drift holds: documents and their text, cursors, windows, folders and their files' names, searches, outlines, what git and the language servers say; and be told of events |
| `edit`  | Change open documents: their text, cursors, selections, folds, and what is picked out in them |
| `files` | Read and write files through drift: open, save, reload, replace in files, apply a server's edit, open a folder |
| `git`   | Change a repository: stage, commit, switch, stash, pull, push, discard |
| `run`   | Have programs run: any menu command (`app.run`), a language server, and where git, servers, and packs are looked for |

- **Every command needs one of them, or none.** Which is its `access`
  in [commands.md](commands.md) and in `commands.describe`. A
  feature's own commands and panels, `command.done`, `app.say`,
  `commands.describe`, and `connection.identify` need none
  (`always`).
- **drift knows a feature by its token.** Each time drift starts a
  feature it makes a token for it and puts it in the feature's
  environment as `DRIFT_TOKEN`. The feature sends it first:
  `{"cmd": "connection.identify", "args": {"token": "..."}}`. From
  then on that connection is that feature, with its permissions, and
  a command outside them is refused and nothing is done:
  `not_allowed: the feature todo is not allowed edit.insert: it needs
  "edit", and the permissions in its feature.toml allow read`.
- **`permissions = []` allows a feature only what is its own.** A
  `feature.toml` that does not say `permissions` at all allows it
  everything, as every feature was allowed before there were any:
  say it. `make feature` writes `permissions = ["read"]`.
- **`drift ctl` gives a token too**: the one in `DRIFT_TOKEN` if it
  has one, so a feature that runs `drift ctl` has the feature's
  permissions; otherwise yours, which drift keeps in `ctl.token`
  beside its socket, readable by you alone, and which allows
  everything.
- **A program that gives no token is not held to anything**, unless
  `control.require_token = true` in [config.toml](config.md). Then a
  connection is refused everything but `connection.identify`
  (`token_needed`) until it has given a token drift made.

What this is for is a feature that does only what it said it would:
one that says `read` cannot, by a mistake of its own or by being
handed text that tells it to, write a file or push a branch through
drift. What it does not do:

- **It does not hold a program that means harm.** A feature is a
  program run as you. It can write your files and run git without
  drift, and nothing here stops it. It can also read `ctl.token`,
  which is yours, and be you; or leave its token out and, without
  `control.require_token`, be nobody, who is refused nothing.
  Permissions say what a feature that keeps to them can do through
  drift, not what a program on your Mac can do.
- **`feature.toml` is the feature's own word.** drift does not ask
  you before it believes it. Read it, as you would read the program.
- **`read` reads a great deal**: every open document, saved or not,
  and the names of the files in every open folder.
- **`run` is as good as all of them**: a menu command can save,
  commit, and push.
- **`git.poll` and `lsp.poll` need only `read`**, and what they hand
  over they hand over once: a program that polls takes answers a
  window was waiting for. Do not poll from a feature.
- **A program that answers a command's question for it** (`"confirmed":
  true`) is not asked twice: a feature with `git` can discard work.

## Panels

A panel is described as data, and drift draws it.

| Kind   | `panel.set` takes | What a person can do |
|--------|-------------------|----------------------|
| `list` | `items`: each a `title`, and if wanted a `detail` (shown at the row's end) and an `id` | Move through the rows with the arrows; choose one with Return or a double click. The feature is sent `panel.chosen` with the row's `id`, or its place in the list if it has none |
| `text` | `text`            | Read it. It is wrapped to the panel and scrolls |

A panel is shown from Features > Show, or when its feature asks
(`panel.show`). It takes the tree's place down the side of a window,
on a folder or not; View > Sidebar puts it away, and Show Files gives
the side back to the tree. Escape gives the editor the keyboard.

A list keeps its selection on the row it was on when the feature sets
its items again, as long as that row's `id` is still there: give rows
ids if their order changes.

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

## What there is not

- **Only lists and text.** A tree, a table, a diff, a graph, and a
  form are not panel kinds yet, and a feature cannot draw in the
  editor: no marks in the margin, no highlights of its own, no text
  between lines.
- **No default key.** A feature cannot give its command a key of its
  own; `keys.toml` can.
- **Four events.** Not that text was typed, that the selection
  changed, or that git's state did. It can ask (`app.windows`,
  `doc.info`, `git.status`), but it is not told.
- **No asking the person** whether a feature may have what its
  `feature.toml` says it may, and no permission narrower than the
  five: not one folder, not one document.
- **No settings and no status item** of a feature's own.
- **One panel to a window**, in the side. A feature cannot have a
  window of its own.
- **In-repo features** as section 6 of the plan first drew them (a
  `features/` folder of Rust crates behind a `Feature` trait) were not
  built. What is in the repository is the engine's crates; what is
  outside it is this.
