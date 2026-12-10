# Packages to read

A folder of packages as an installer leaves one (`site-packages`),
and a small app that uses them (`app`), for `tests/packages.rs`, the
kernel's `tests/flow_packages.rs` and the gate's `tests/packages.rs`.
Nothing here is installed, imported, or run: the packages are read as
text, as drift reads a real one where it is installed
(docs/flow.md, "Dependencies").

- `fakehttp` (1.2.3): wraps `http.client` the way an HTTP library
  does: a function (`get`) that makes a `Session`, whose methods call
  each other on `self` and reach an `Adapter` it holds, which opens
  the connection. `fakehttp/__init__.py` hands `get`, `post` and
  `Session` on from the modules they are written in. `helpers` is
  pure: `quote` and `CaseDict` reach nothing.
- `wrapper` (0.5): imports `fakehttp`. `fetch` reaches the network
  through it; `label` reaches nothing; `relay` calls a method of
  what it is handed, which is followed nowhere.
- `single.py` (installed as `single-file` 2.0): one module, a file.
- `crowd` (0.1): the same method name in many classes. `start` calls
  `run` on what it is handed: five classes have one, so the name says
  nothing and the call is dropped. `pair` calls `flip`, which two
  classes have: followed, and not certain. `calm` makes a class
  whose `__init__` calls `super().__init__()`: that is the class
  above, and not the other class beside it that starts a program.
- `speedy` (3.1): compiled code alone (the `.so` here is a line of
  text): `native`, its effects unknown.
- `mixed` (1.0): Python over a compiled module: `mixed.fast` is
  `native`, `mixed.slow` reaches nothing.

`app/main.py` calls them, a door of the runtime's own, a package
that is not installed (`absent`), and a module of its own
(`tools.text`).
