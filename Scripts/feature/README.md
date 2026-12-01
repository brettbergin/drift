# __TITLE__

A feature for drift, written outside drift. It adds a command, "Add to
__TITLE__", and a panel, "__TITLE__". The command adds an item to the
panel; choosing an item marks it done.

Run it while drift is running, and stop it with Ctrl+C:

```
python3 __NAME__.py
```

Its command is then in drift's Features menu and its command palette,
and its panel under Features > Show __TITLE__. What it added goes when
it stops. drift is not rebuilt, and this folder can be anywhere.

- `__NAME__.py`: the feature. `Drift` is the connection; `Feature` is
  what it adds and what it does when it is used. Change `register` and
  `handle` into what you want.
- `test___MODULE__.py`: its tests, against a stand-in for drift.
  `python3 -m unittest test___MODULE__.py`
- `feature.toml`: what it is, for a person. drift does not read it.

`docs/extending.md` in drift's repository lists what a feature can ask
of drift and what drift tells it. `drift ctl <command>` asks the same
things from a terminal.
