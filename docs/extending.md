# Extending drift

A feature is a program outside drift that talks to a running drift
over a socket. It can run any command drift has, add commands and
panels of its own, and be told when they are used. drift is not
rebuilt for it, and it can be written in anything that can open a
socket and write JSON. `make feature NAME=todo` makes one that works.

A language is not a feature: it is a pack, which is data
([packs.md](packs.md)).

## A feature in five minutes

```
make feature NAME=todo DIR=~/drift-features
python3 ~/drift-features/todo/todo.py      # while drift is running
```

drift's menu bar now has a Features menu with "Add to Todo" and "Show
Todo", and the command palette has them too. Stop the program
(Ctrl+C) and they go. The folder has the feature (`todo.py`, Python 3
and nothing else), its tests against a stand-in for drift
(`python3 -m unittest test_todo.py`), and a README. Change `register`
and `handle` into what you want.

Without `DIR` the folder is `features/todo` under the folder you ran
make in. A feature may be anywhere: it is not built with drift.

## From a terminal

`drift ctl` asks one thing of the drift that is running and prints
the answer:

```
drift ctl app.windows
drift ctl app.open '{"path": "/Users/me/code/app.py"}'
drift ctl app.say '{"text": "hello"}'
drift ctl app.run '{"command": "file.save"}'
drift ctl edit.insert '{"doc": 12, "text": "written from outside"}'
drift ctl commands.list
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
- **Whoever can connect can do what you can do in drift**, which
  includes writing files and talking to git. There is no finer
  permission than that. A command that would lose work still answers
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

An event is something drift tells a feature. It has an `event` and no
`id`, and can come between a request and its answer:

```json
{"event": "command", "command": "todo.add"}
{"event": "panel.chosen", "panel": "todo.list", "item": "3"}
```

A line that is not a request is answered `bad_request`, and the
connection goes on. An empty line is nothing. A line longer than 16 MB
closes the connection.

Read what drift sends. Answers and events are written from the thread
drift's windows are on, so a program that takes none of what it is
sent for two seconds is let go: its connection is closed, and what it
added goes.

## Commands

**Any command the engine has can be sent**: the ones the menus, the
keys, and the tests use. `drift ctl commands.list` lists them. They
are named `doc.*`, `edit.*`, `cursor.*`, `find.*`, `fold.*`,
`workspace.*`, `search.*`, `symbols.*`, `syntax.*`, `lsp.*`, `git.*`,
`flow.*`, and take and give what they take and give inside drift.

- A command names what it acts on by number: a document (`doc`), a
  folder (`workspace`), a look. `app.windows` gives the numbers of
  what the windows show, under the same names. A number is good for
  as long as drift runs.
- What a program changes shows in the windows at once.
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
| `app.run`      | `command` | Runs a menu command, or a feature's, in the window in front, as choosing it from the menu would. `no_such_command` if there is none; `not_now` if it has nothing to act on. It is answered when the command has been handed over, not when it is done: one that puts up a sheet does not hold the answer |

And these add to drift:

| Command              | Arguments | What it does |
|----------------------|-----------|--------------|
| `feature.register`   | `id`, and any of `title`, `commands`, `panels` | Adds a feature, or says again what one this program added is |
| `feature.unregister` | `id`      | Takes it away |
| `panel.set`          | `panel`, and `items` or `text` | Says what a panel shows |
| `panel.show`         | `panel`   | Puts the panel down the side of the window in front. The keyboard stays where it was |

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
- Its commands are in the Features menu and the command palette.
  When one is run, by a person or by `app.run`, the feature is sent
  `{"event": "command", "command": "todo.add"}`. What the command does
  is the feature's to do, by sending requests of its own.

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

## What there is not

- **drift does not start a feature**: you do, and it lasts as long as
  its program runs. There is no folder drift looks in for features.
- **Only lists and text.** A tree, a table, a diff, a graph, and a
  form are not panel kinds yet, and a feature cannot draw in the
  editor: no marks in the margin, no highlights of its own, no text
  between lines.
- **No keys.** A feature's command has no key of its own, and
  `keys.toml` cannot give it one.
- **Few events.** A feature is told when its own commands and panels
  are used, and nothing else: not that a file was saved or opened, or
  that the caret moved. It can ask (`app.windows`, `doc.info`,
  `git.status`), but it is not told.
- **No settings and no status item** of a feature's own.
- **One panel to a window**, in the side. A feature cannot have a
  window of its own.
- **In-repo features** as section 6 of the plan first drew them (a
  `features/` folder of Rust crates behind a `Feature` trait) were not
  built. What is in the repository is the engine's crates; what is
  outside it is this.
