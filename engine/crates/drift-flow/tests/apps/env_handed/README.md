# env_handed

Packages that read the environment, in Python, Go, JavaScript and Ruby,
and an app for each that calls them, for `tests/env_handed.rs`
(docs/flow.md, "Dependencies", "Handed out"). Read as text, never
installed, built or run.

Each package `envpkg` has the same three kinds of read:

- a debug switch: the value read is used in a condition, or put in a
  name that is only tested, and nothing of it is handed back (`render`,
  `run`; go-md2man's `MD2MAN_DEBUG`, semver's `NODE_DEBUG`);
- a getter that hands back what it read (`token`);
- a settings object that stores what it read in a field of what it
  gives back (`Settings`, `Load`).
