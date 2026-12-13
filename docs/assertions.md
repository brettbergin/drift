# Assertions and the gate

In the app an assertion is a "rule", a break a "violation", the gate
the "commit check" and the seal the "sign-off": docs/flow.md, "Rules",
has the table. The files and the `drift` command keep these names.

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
The assertions are the person's: nothing changes them without the
person's seal, and nothing is committed past them.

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

**Families** were the first form of "one way": marks the packs
shipped (`cipher`, `password-hash`, `hash`, `token`, `random`,
`sql-connect`, `http-client`, `subprocess`), each a list of library
names. They are now capabilities: see docs/capabilities.md. A
requirement that says `calls = "cipher"` keeps working, read as the
capability `encryption`, and what was accepted under it still is
(docs/flow.md, "Families, read as capabilities"). `deserialize` is
still a mark the packs ship, and a folder can still write its own
families as marks.

**The place itself** is not held by `only_in`, which says where a
thing may be done and not what is done there. A requirement over a
capability can seal its places (`sealed`; docs/capabilities.md,
"Sealing the way itself"): the function that is the one way is then
held as it was when an owner sealed it, and a change to it, or a
second definition of it, blocks until an owner seals again. It is off
unless the folder says it.

## The gate

The gate is drift's own. It rests on git and on drift, and on nothing
any one agent or its maker provides: whatever wrote a change, a person,
a script, or an agent of any kind, the commit meets the same gate.
Telling agents the assertions before they write, through each
provider's own means, is a later step built on this one and is not
part of it.

`drift check` is drift without a window: one binary, the same engine
and packs, that the gate's hooks and CI run. It is built (A3):
docs/gate.md says how to run it, its exit status, its JSON, and
`.drift/accepted.toml`.

- `drift check` checks the working tree; `--staged` checks what is
  staged, exactly as it will be committed (the index written out to a
  scratch folder), not the files on disk; `--commit <rev>` checks a
  commit as it is, against the commit before it.
- `--base <rev>` reports only what breaks now and did not at the
  commit (by fingerprint, so moved lines are not new). What the base
  found is kept under `.git/drift/` by tree, so a second check is
  quick.
- Breaks a person has accepted are in `.drift/accepted.toml`, each by
  fingerprint with who accepted it, when, and why. An accepted break
  never blocks.
- What it prints says what whoever made the change needs to fix it:
  the assertion and its message, the path step by step with each line
  of code, and the sanctioned way ("encrypt with
  `app.security.crypto.encrypt`, defined at
  app/security/crypto.py:14"). It prints the same whoever runs it.
  `--json` and `--sarif` give the same for programs.
- Exit status: 0 nothing new is broken, 1 something is, 2 the
  assertions or the folder cannot be read, 3 the check ran out of
  bounds before it could say (a gate set to strict blocks on 3). A
  break drift is not sure of is said and never blocks.

**Where it holds.** `drift gate install` in a repository sets three
hooks, beside any already there and under `core.hooksPath` if that is
set, and `drift gate uninstall` takes them out:

- `pre-commit` checks what is staged against `HEAD`, so that what is
  wrong is said early, before a message is written.
- `reference-transaction` is the hold. git runs it whenever a branch
  is about to move, by a commit, an amend, a merge, a rebase, a
  cherry-pick, a pull, or `update-ref`, and `--no-verify` does not
  skip it. drift checks the commit the branch would move to against
  the one it is at, and a break stops the move: the branch stays
  where it was. Commits drift has already checked (below) cost
  nothing, so a fast-forward to a checked commit is not checked again;
  nor is a branch going back, or a new name for a commit a branch
  already holds. A rebase is checked once, where the branch lands.
- `pre-push` checks what is about to leave, at its tip against what
  the remote has, every time and whatever the ledger says, and
  refuses the push if it breaks an assertion or carries assertions
  that are not sealed.
- The hooks take neither their owners nor their language packs from
  the environment of whoever commits: `DRIFT_OWNERS`, `DRIFT_PACKS`
  and the like are said and ignored there (docs/gate.md, What the
  hooks do not take from the environment).

**What has been checked is written down.** Each commit the gate lets
through is entered in a ledger under `.git/drift/` with the assertions
it was held to, the drift and the language packs that judged it, and
the commit it was compared with; an entry speaks for the commits that
came with it since. The ledger is a note, not proof: anyone who can
commit can write a line, so `drift gate status` and `pre-push` check
what is not pushed again, and CI is the hold. A commit on a branch that no
entry speaks for got there round the gate. `drift gate status` says whether the hooks are
in place and are drift's, whether `core.hooksPath` points away from
them, and which commits were never checked; a drift window on the
folder says the same as it happens, and offers to check them.

**The assertions are sealed.** `.drift/flow.toml` and
`.drift/accepted.toml` say what the gate holds, so whoever can change
them can open it. A change to either counts only once a person has
sealed it: `.drift/seal` holds a signature over the two files, made
with an SSH key of an owner (`ssh-keygen -Y sign`, namespace
`drift-seal`: no key of drift's own, and a key in an agent, a
security key, or the Secure Enclave asks the person each time).
`.drift/owners` lists whose keys count, in git's allowed-signers form.
The seal is over that file too, and is verified by the owners the
commit before listed, not by the tree's own: so a change to the
owners must be sealed by a key that was already one. Where no commit
before lists any (first adoption) the tree's own are trusted, and the
report says so; CI pins the owners from outside the repository
(`--owners`), which closes that. A seal carries a number, so an
earlier one put back with its files is refused.
The gate refuses any commit whose assertions are not sealed by an
owner, whatever else it changes. `drift gate seal` shows what changed
in words (a requirement taken out, an `only_in` widened, a break
accepted) and signs; the Flow Console does the same with Sign Off.
`drift gate accept` writes an accepted break, which then waits for a
seal like any change; the editors write one through the engine
(`flow.accept`), by the same writer, and a break accepted is no longer
underlined: `arch.poll` says it as accepted, as the gate does. A
check of the working tree says what is not
sealed and does not block on it (a person may be mid-edit) unless
`--strict`; what is staged, and a commit, block, and so every hook
of the gate refuses a commit whose assertions are not sealed, before
it checks anything else. It is built (A4b):
docs/gate.md, The seal, has the files, the commands, and what it does
not keep out, first of all a key that does not ask its person.

**What this does not keep out, and what does.** A program running as
the person on their machine can delete a hook or point git elsewhere;
nothing in a working copy can stop that, and drift does not pretend
to. What the gate does is make going round it a deliberate act, that
is said (status, the window), that a push refuses (pre-push, unless
the push itself is told `--no-verify`), and that cannot forge a seal
without the person's key. The hold compares a commit with where its
branch is, so a break committed round the gate does not block the
commits made on top of it: it stays said, and is checked again at the
push and in CI. The place nothing
gets round is the repository everyone pushes to: each release attaches
`drift-check` for Linux x86-64 and arm64 and macOS with the packs, and
a CI step (docs/gate.md, In CI) runs `drift check` on a pull
request's head against the branch it merges into, verifies the seal
across its commits against the owners where it left that branch (or
pinned ones), and fails on a new break or an unsealed change; asked,
it holds every commit on the way too. Made a required check, it is
the same gate where it cannot be skipped. The Linux tarballs and the
step (a GitHub action, and two commands for any other CI) are built
(A6); the macOS one is the Mac half's.

## Adopting it on a codebase that exists

`drift gate init` (and the Flow Console's Rules section) takes a
census: for each capability, and for each family as older assertions
name it, every place the codebase does it, grouped by the function
that does (docs/capabilities.md, "Discovery"). "Encryption is done 4 ways: `Crypto.seal`
(31 callers), `utils.encrypt_field` (6), a direct `Fernet` in
`billing/export.py`, a direct `AES.new` in `legacy/sync.py`." Choosing
the sanctioned one writes its mark and an Only Allowed Here assertion, and
accepts the places that break it today (so the gate blocks only what
is new), listed as debt to pay down. Nothing is written without the
person choosing.

It is built (A5). The engine takes the census (`flow.census_start`,
`flow.census_poll`) and says what a choice would write and break
without writing (`flow.census_propose`): docs/flow.md, The census.
`drift gate init` prints it, asks at a terminal or takes
`--choose cipher=app/security/crypto.py::seal`, and writes the
requirement and the accepted breaks: docs/gate.md, Adopting it. It
then says what is next: where the assertions are sealed, that what it
wrote waits for `drift gate seal` (the hooks refuse it until then),
and where they are not, `drift gate seal --init`; and `drift gate
install`.
Callers are counted as a look works out calls, by imports and then by
name; one matched by name alone is counted and said as not sure. The
mark is of kind `sanctioned`, tied to the definition.

## In the editor

On the Mac and Linux both (what each part does is in docs/flow.md,
"Rules"):

- The Flow Console's Requirements section becomes **Rules**: each
  kind written in a sentence, the census, accepted breaks with who and
  why, and whether this repository's gate is installed, with Turn On Commit Check,
  and how the seal stands, with Sign Off. The page says how the gate,
  the seal and the assertions stand first, in one card with the one
  thing to do next; the assertions, the accepted breaks and the
  census are each a part under it, one shown at a time.
- **Make This the Standard Way...** on a function's definition marks
  it and asks what it is the one way to do. For a family it writes
  the assertion after showing what it would break; for words it marks
  the function and opens the assertion to finish, by value, and
  guesses none.
- Breaks are underlined as typed, as now, for every kind.

## What it will not do

- **Pass over a file without saying so.** A file a change touches
  that no assertion was held in (not UTF-8, too large, of a language
  drift has no table for, text of no language it knows) is counted
  and named by the check and by the hook, and blocks where the
  folder's sealed `[check]` says so (docs/gate.md, What a check does
  not read). It is still not read.

- **Block on a guess.** A gate that blocks on a false path is turned
  off. Only Allowed Here is exact: a call of a name is there or it is not. A
  path assertion blocks only on paths drift would show at full trust;
  others are said and do not block. Each kind is held to zero false
  blocks on drift's own corpora (flask, juice-shop, sqlmap, a gitlab
  checkout) before it blocks by default.
- **Follow every value.** By value is by name, as a path is: a value
  passed through a field of an object, or a callback, is not followed,
  and the path is said, not blocked.

## Decisions

Taken while it was built and proved (docs/assertions-proof.md), each
toward not blocking on a guess:

- **The pairing of a renamed function's debt is kept.** A call made
  where it may not be is known by its file, the functions it is in,
  and what is called, so renaming the function made accepted debt
  new, and the commit was refused. Compared with a base, a call of
  the base's that is gone now speaks for one call broken of the same
  requirement, file, and callee: it is said as there before, with a
  note to accept it again. That also lets one call be taken out of a
  file and another of the same thing be put in elsewhere in that file
  without a block. It is kept all the same: the debt does not grow.
- **A file renamed with debt in it still asks to be accepted again.**
  The path is part of what a break is known by, and nothing pairs
  across files: rename a file that holds an accepted break, or the
  file an `only_in` names, and the commit is refused until the break
  is accepted again or the assertion is changed, both of which wait
  for a seal where the folder seals.
- **A bare `exec` in JavaScript is a subprocess only when the file
  imports it from `child_process`.** (Of the lists; a door of the
  runtime's table is found by imports in the same way.) A file's own `exec`, or one from
  another library, is not one. The same goes for every bare name a
  family lists: one the file makes itself, is handed, or imports from
  a file beside it is the file's own.
- **`session` is not a family.** No pack names one.

## Milestones

Each lands on the engine, Linux and the Mac, a PR each, and is
released after it merges.

| | What | Where | Stands |
|---|---|---|---|
| A1 | Only Allowed Here, families in the packs | engine, packs | done |
| A2 | Every write, by value | engine | done |
| A3 | `drift check`: staged, base, accepted, output, exit status | new crate `engine/crates/drift-gate` | done |
| A4 | The gate: `drift gate install/uninstall/status`, the three hooks, the ledger, `--commit` | drift-gate | done |
| A4b | The seal: `.drift/seal`, `.drift/owners`, `drift gate seal/accept`, refusing what is not sealed | drift-gate | done |
| A5 | Census and `drift gate init`; engine `flow.census` | engine, drift-gate | done |
| A6 | `drift check` shipped: Mac app helper and launcher (`Contents/Helpers/drift-check`, `drift check`, `drift gate`), Linux binary beside `drift`, release assets for Linux, the CI step; drift itself from Homebrew (a cask of the notarized DMG, kept in step by each release) | Makefile, Scripts, linux, release workflow | done, with the launcher in the app's bundle and the cask's `drift` command (0.1.51); left: `drift-check` alone for macOS CI |
| A7 | Rules in the Flow Console, Make This the Standard Way | Linux, Mac | done, on both |
| A8 | End to end: an agent in a scratch repo is stopped from adding a second way to encrypt; corpora show zero false blocks | tests, docs | done: docs/assertions-proof.md |
| C1-C10 | Capabilities (docs/capabilities.md) supersede the family parts of A1, A5 and A7: what a family was is told by effects, the census is over capabilities, and `calls = "<family>"` is read as its capability | engine, packs, Linux, Mac | see docs/capabilities.md, Status |

Status, as of 0.1.51. A1 to A6 are done, on Linux as on the Mac: the
engine, `drift check`, the gate, the seal, the census, and both
shipped, with the CI step. A7 is done on both: the Flow Console's
Rules, over the same engine commands (`flow.accept`,
`flow.unaccept`, `flow.census_*`), with the gate and the seal read
through the app's own `drift-check` on the Mac and as a library on
Linux. A8 is done: docs/assertions-proof.md has the eight repositories
read, what was judged and what was wrong, the false blocks found and
fixed, the timings, and the limits that remain. `make gate-e2e`
(Scripts/gate-e2e.sh, and `cargo test -p drift-gate --test e2e`) plays
the agent. The `hash` family came after that reading: it is held by
the same lookalike tests as the others, and was read on four of the
eight (docs/assertions-proof.md, Left).
