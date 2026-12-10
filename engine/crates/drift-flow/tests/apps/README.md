# Fixture apps for flow

Small services written to be wrong, and the same services with the
dangerous calls taken out. They are read by `tests/apps.rs` and never
run: nothing here is installed, started, or imported.

- `flask/vulnerable`, `express/vulnerable`, `nethttp/vulnerable` (Go,
  net/http), `axum/vulnerable` (Rust, axum): what a request brings
  reaches SQL, a shell, a file's path, and a template. The test lists
  every path drift has to find in each.
- `script/vulnerable` (Bash): what a script is handed and what is
  typed reach `eval` and `bash -c`.
- `flask/fixed`, `express/fixed`, `nethttp/fixed`, `axum/fixed`,
  `script/fixed`: the same routes, with the calls that
  carried a request's data to those places removed. The test asks that
  no path is found.

Flow is reachability, not proof: it follows calls, not values. So a
fix here takes the call away, or makes it before the request is read.
A fix that checks the value and then makes the same call would still
be reported.

`census` holds apps of another kind, that do one thing several ways:
see its own README.

`effects` holds, for Rust and for Ruby, small files that reach the
doors of the language's runtime (`packs/<language>/effects.toml`,
docs/capabilities.md) by every way a name is written, beside names
that only look like doors. Each folder's `expected.txt` lists the
sure effect sites, one a line as
`<file>:<line>:<effect>:<module>:<name>` (the module is empty for a
global or a macro, so the line then has `::` before the name), and a
`# not: <file>:<line> <reason>` for each place that must not be one.

`effects_graph` holds a small Python app whose functions reach those
doors through each other, for `tests/summary.rs`: see its own README.

`resolve` holds, for Go, Rust and Ruby, a small folder each in which
calls go from one file to another in every way the language writes
them (a package by its import and its `go.mod`, a path through
modules and crates, a method sent to a constant), beside calls that
must stay by name or not sure: for `tests/resolve_go.rs`,
`tests/resolve_rust.rs` and `tests/resolve_ruby.rs`.

`packages` holds a small Python app beside the packages it imports,
laid out as a `site-packages` folder with nothing installed into it,
and the effects lock they come to, for `tests/packages.rs`: see its
own README.

`capabilities` holds a small app in Python and JavaScript that does
HTTP, configuration and a few other things several ways, with its own
`.drift/flow.toml`, for `tests/capabilities.rs`: see its own README.
