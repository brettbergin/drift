# Fixture apps for the census

Two small apps that do one thing several ways, as a codebase does once
agents have written in it for a while. They are read by
`tests/census.rs`, by `drift-kernel/tests/flow_census.rs`, and by
`drift-gate/tests/init.rs`, and never run: nothing here is installed,
started, or imported, and nothing here is to be tidied into one way.

- `python`: encrypts four ways and hashes a password two.
  `app/security/crypto.py::seal` (Fernet) is the one most of the app
  calls; `utils/fields.py::encrypt_field` (PyCryptodome) is a second
  wrapper; `billing/export.py::export_rows` calls Fernet where it
  stands; `legacy/sync.py` calls `AES.new` at the top of the file.
  `app/security/passwords.py::hash_password` (bcrypt) and
  `legacy/users.py::reset_password` (hashlib) hash a password.
  `tools/archive.py::seal` is a function of the same name that
  encrypts nothing: `tools/cli.py` imports it, so its call is no
  caller of the cipher's `seal`. `app/reports.py` calls `vault.seal`,
  which could be either, and is counted as not sure.
- `node`: `lib/crypto.js::seal` (node:crypto) with two callers, and
  `routes/export.js::exportAll`, which calls Web Crypto's
  `crypto.subtle.encrypt` where it stands. (It called crypto-js, which
  does its work in JavaScript itself and so reaches no door: no way to
  encrypt since the families are made of capabilities.)
