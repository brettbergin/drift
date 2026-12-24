# __TITLE__

A feature for drift, written outside drift. It adds a command, "Add to
__TITLE__", and a panel, "__TITLE__". The command adds an item to the
panel, and so does saving a file (to look it over); choosing an item
marks it done.

It also shows each other thing a feature can add, small enough to
read: the same items as a tree ("__TITLE__ by State") and as a table
("__TITLE__ as a Table"); a form ("New in __TITLE__") whose button
adds an item with the words typed into it; a status item at the end of
drift's status line that says how many are left to do; a mark in the
margin of the first line of a file that was saved, until its item is
done; and two settings.

On Windows, use a trusted Python 3 installation on PATH. Change
`python3` in `feature.toml` to `python.exe`. Copy this folder to
`%LOCALAPPDATA%\Drift\features\__NAME__`. Drift starts it and supplies
the named pipe and token. Open Ctrl+Shift+P for its command and panels,
Ctrl+Alt+K to bind the command. Put overrides under `[features.__NAME__]`
in `%LOCALAPPDATA%\Drift\features.toml`. Remove the folder to uninstall.

On macOS or Linux, run it while drift is running and stop it with Ctrl+C:

```
python3 __NAME__.py
```

Its command is then in drift's Features menu and its command palette,
and its panel under Features > Show __TITLE__. What it added goes when
it stops. drift is not rebuilt, and this folder can be anywhere.

On Linux drift has no menu bar: the command and Show __TITLE__ are in
the command palette (Ctrl+Shift+P), and the panel is down the side.

To have drift start it, put this folder in drift's features folder,
`~/.config/drift/features` (or where `DRIFT_FEATURES_DIR` says). drift
runs what `run` in `feature.toml` says, from this folder, whenever it
starts; starts it again if it stops; and stops it when drift quits.
A key for its command goes in `~/.config/drift/keys.toml`:

```toml
__NAME__.add = "cmd+ctrl+t"
```

Its settings are declared in `feature.toml`, and changed in
`~/.config/drift/config.toml`; the feature is told when you save it:

```toml
[features.__NAME__]
item = "Task"
mark_saved = false
```

- `__NAME__.py`: the feature. `Drift` is the connection; `Feature` is
  what it adds and what it does when it is used. Change `register` and
  `handle` into what you want.
- `test___MODULE__.py`: its tests, against a stand-in for drift.
  `python3 -m unittest test___MODULE__.py`
- `feature.toml`: what it is, how drift runs it (`run`), its settings
  (`[settings]`), and what it may ask of drift when drift starts it
  (`permissions`): a command outside them is refused `not_allowed`.
  Add to the list what your feature comes to need: `edit` to change
  documents, `files` to open and save, `git`, `run`.

`docs/extending.md` in drift's repository lists what a feature can ask
of drift and what drift tells it. `drift ctl <command>` asks the same
things from a terminal.
