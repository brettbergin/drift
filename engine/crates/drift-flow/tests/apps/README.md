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
