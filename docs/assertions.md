# Assertions and the gate

drift lets a person say what must stay true of a codebase at the
places that hold it up, and holds every change to it, an agent's
first of all, before the change is committed.

## Why

An agent that writes code without the whole of a codebase in view
makes up what it is missing. Asked for a feature that needs a token
checked, it writes a fourth way to check one; asked to store a field,
it encrypts it with a library the other three ways do not use. Each
change makes sense on its own, and the codebase drifts: three ways to
log a user in, four ways to encrypt. Review catches some of it, late.

drift's answer is deterministic. A person marks the touch points (the
one `encrypt`, the one login check, the data layer) and says what must
hold over them. drift checks those assertions as code is typed, as an
agent edits, and at every commit, and refuses a commit that breaks one.
The assertions are the person's: an agent cannot change them, and
cannot commit past them.

Finding vulnerabilities is what Flow did first. It is now the second
use of the same machinery: the first is holding a codebase's
foundations still while agents change what is around them.

## What can be asserted

An assertion is a `[[require]]` in the folder's `.drift/flow.toml`
(docs/flow.md, Architecture rules). Today one can say that every path
from some sources to some sinks passes a mark, or that there is none.
That stays, and three more kinds come:

1. **Every write goes through it** (`to` with no `from`): every call of
   a sink, whatever it is handed, is handed what passed the mark.
   "Every write to the data layer is encrypted first." A call handed
   only written-out values is not judged, as now.
2. **Through it by value** (`through` with `by = "value"`): the mark
   passed is not only above the sink, it made what the sink is handed:
   `db.save(encrypt(row))`, or `sealed = encrypt(row)` and then
   `db.save(sealed)`. `encrypt(x)` followed by `db.save(y)` breaks it.
   This uses the names a path already hands on at each step
   (`held`, PR 169). An assertion made from the editor or by
   `drift gate init` is by value.
3. **Only here** (`calls` and `only_in`): calls of what a mark or a
   family names are made only inside the places listed, files by glob
   or `file::function`. "Only `app/security/crypto.py` calls a cipher."
   This is the snowflake rule: a fifth way to encrypt calls a cipher
   somewhere else, and is found the moment it is written, whether or
   not any path reaches it.

**Families** come with the packs, as marks of kinds a person need not
write: `cipher`, `password-hash`, `token` (JWT and the like),
`session`, `random` (randomness for secrets), `sql-connect`,
`http-client`, `subprocess`, `deserialize`, each for the libraries
each language uses most (Python, JavaScript and TypeScript, Go, Rust,
Ruby first). A folder can add its own families as marks.

## The gate

`drift check` is drift without a window: one binary, the same engine
and packs, that a git hook, an agent's hooks, and CI run.

`drift check` is built (A3): docs/gate.md says how to run it, its exit
status, its JSON, and `.drift/accepted.toml`.

- `drift check` checks the working tree; `--staged` checks what is
  staged, exactly as it will be committed (the index written out to a
  scratch folder), not the files on disk.
- `--base <rev>` reports only what breaks now and did not at the
  commit (by fingerprint, so moved lines are not new). A hook checks
  against `HEAD`, CI against the branch it merges into. What the base
  found is kept under `.git/drift/` by tree, so a second check is
  quick.
- Breaks a person has accepted are in `.drift/accepted.toml`, each by
  fingerprint with who accepted it, when, and why. An accepted break
  never blocks. `drift gate accept` writes one; it refuses to when an
  agent runs it.
- What it prints says what an agent needs to fix it: the assertion and
  its message, the path step by step with each line of code, and the
  sanctioned way ("encrypt with `app.security.crypto.encrypt`, defined
  at app/security/crypto.py:14"). `--json` and `--sarif` give the same
  for programs.
- Exit status: 0 nothing new is broken, 1 something is, 2 the
  assertions or the folder cannot be read, 3 the check ran out of
  bounds before it could say (a gate set to strict blocks on 3).

**Installing it.** `drift gate install` in a repository:

- adds a git `pre-commit` hook (beside any hook already there, under
  `core.hooksPath` if that is set, and as a `pre-commit` framework
  entry if the repository uses one) that runs
  `drift check --staged --base HEAD`;
- adds Claude Code hooks to `.claude/settings.json`: after an edit, the
  edited files are checked and a break goes back to the agent as the
  reason to fix it then, not at the commit; before an edit, a write to
  `.drift/flow.toml` or `.drift/accepted.toml` is refused; before a
  shell command, `git commit --no-verify` and changes to
  `core.hooksPath` are refused; when a session starts, the assertions
  are given to the agent as instructions (`drift gate brief`);
- writes a block drift keeps in `AGENTS.md` (made if there is none)
  saying the assertions in words, for agents with no hooks;
- says what it did, and `drift gate uninstall` undoes each part.

**The assertions are the person's.** A commit that weakens them
(takes a requirement or a mark out, widens `only_in`, adds to
`disable` or to `accepted.toml`) is refused when an agent makes it.
An agent is known by its environment (`CLAUDECODE`, and the variables
other agents set: so far `CODEX_SANDBOX`, `CODEX_SANDBOX_NETWORK_DISABLED`,
`CURSOR_AGENT`, `GEMINI_CLI`; `AGENT_ENV` in drift-gate) or by
`DRIFT_AGENT=1`. A person's commit that weakens them goes through
and is said.

**CI is the backstop.** A hook can be skipped on a machine; CI cannot.
Each release attaches `drift-check` for Linux x86-64 and arm64 and
macOS with the packs, and docs/assertions.md gives a GitHub Actions
step that runs `drift check --base origin/<target> --sarif` and fails
the job on a new break.

## Adopting it on a codebase that exists

`drift gate init` (and the Flow Console's Assertions section) takes a
census: for each family, every place the codebase calls it, grouped by
the function that does. "Encryption is done 4 ways: `Crypto.seal`
(31 callers), `utils.encrypt_field` (6), a direct `Fernet` in
`billing/export.py`, a direct `AES.new` in `legacy/sync.py`." Choosing
the sanctioned one writes its mark and an Only Here assertion, and
accepts the places that break it today (so the gate blocks only what
is new), listed as debt to pay down. Nothing is written without the
person choosing.

## In the editor

On the Mac and Linux both:

- The Flow Console's Requirements section becomes **Assertions**: each
  kind written in a sentence, the census, accepted breaks with who and
  why, and whether this repository's gate is installed, with Install.
- **Make This the Sanctioned Way...** on a function's definition marks
  it and asks what it is the one way to do (a family, or words), then
  writes the assertion, by value, after showing what it would break.
- Breaks are underlined as typed, as now, for every kind.

## What it will not do

- **Block on a guess.** A gate that blocks on a false path is turned
  off. Only Here is exact: a call of a name is there or it is not. A
  path assertion blocks only on paths drift would show at full trust;
  others are said and do not block. Each kind is held to zero false
  blocks on drift's own corpora (flask, juice-shop, sqlmap, a gitlab
  checkout) before it blocks by default.
- **Follow every value.** By value is by name, as a path is: a value
  passed through a field of an object, or a callback, is not followed,
  and the path is said, not blocked.

## Milestones

Each lands on the engine, Linux and the Mac, a PR each, and is
released after it merges.

| | What | Where |
|---|---|---|
| A1 | Only Here, families in the packs | engine, packs |
| A2 | Every write, by value | engine |
| A3 | `drift check`: staged, base, accepted, output, exit status | new crate `engine/crates/drift-gate` |
| A4 | `drift gate install/uninstall/brief/accept`, agent hooks, guarding the assertions | drift-gate |
| A5 | Census and `drift gate init`; engine `flow.census` | engine, drift-gate |
| A6 | `drift check` shipped: Mac app helper and launcher, Linux binary, release assets, CI step | Makefile, Scripts, linux, release workflow |
| A7 | Assertions in the Flow Console, Make This the Sanctioned Way | Linux, Mac |
| A8 | End to end: an agent in a scratch repo is stopped from adding a second way to encrypt; corpora show zero false blocks | tests, docs |
