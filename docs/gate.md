# The gate: drift check

`drift check` holds a folder to the assertions in its
`.drift/flow.toml` (docs/flow.md, Architecture rules) without a
window, and exits 1 when something new breaks one. It is the engine
the apps link, driven by the commands they send it (`workspace.open`,
`arch.start`, `arch.poll`), so it finds what the editor underlines.
A git hook, an agent's hooks, and CI run it. docs/assertions.md is
the plan it is part of.

It is the binary `drift-check` (crate `engine/crates/drift-gate`).
Until it is shipped (milestone A6), build it from a checkout:

```sh
cd engine && cargo build --release -p drift-gate
engine/target/release/drift-check --staged --base HEAD
```

## Usage

```
drift-check [check] [PATH] [--staged] [--base REV] [--files FILE...]
            [--format text|json|sarif] [--strict] [--verbose]
            [--packs DIR] [--grammars DIR]
```

- `PATH` is the folder: by default the top of the repository the
  current folder is in, or the current folder. Its own
  `.drift/flow.toml` is the one held; paths are said from it.
- Without `--staged`, the working tree is checked as it is on disk,
  files git has not been told of included (and ignored ones not).
- `--staged` checks exactly what is staged: the index is written out
  to a scratch folder (`git checkout-index`) and that is checked, so a
  file not added and a change not staged are not there. Paths are
  still the repository's. A `.drift/flow.toml` or
  `.drift/accepted.toml` that is on disk and not in the index is held
  as it is on disk, and said: assertions being written are the
  person's all the same.
- `--base REV` blocks only on what is new since REV: `HEAD` itself, or
  for anything else where it and `HEAD` last had a commit in common,
  as `flow.start`'s `since` is (a hook checks against `HEAD`, CI
  against the branch it merges into). The commit is written out to a
  scratch folder by an index of the gate's own and checked by the
  assertions as they are now, not as the commit had them. So a
  requirement added since does not make what already broke it new: it
  is said as broken before and does not block. Accept those breaks in
  `.drift/accepted.toml` to say they are known. In a repository with
  no commit yet, everything is new.
- Breaks are compared by fingerprint, which leaves out where lines are
  (docs/flow.md, Reviewed paths): lines written above a path or between
  its steps leave it the same break; renaming or moving a function it
  goes through makes it another.
- What the base breaks is kept under git's own folder,
  `.git/drift/check-cache/<tree>-<hash>.json`, by the commit's tree and
  by a hash of the assertions, the folder in the repository, and
  drift's version, so a second check against the same commit checks
  one tree, not two.
- `--files a.py b.py` reports, and blocks on, only the breaks whose
  place or any step of whose path is in one of those files, given
  whole or from the current folder: for a hook that runs after an
  edit.
- `--format`: `text`, the default (What the text says, below); `json`
  (`--json`) and `sarif` (`--sarif`) for programs. What is wrong is
  said on standard error; the report alone on standard output.
- `--verbose` says on standard error how long each part took.

The gate does not look at who runs it. A person at a terminal, a git
hook, a coding agent of any maker, and CI are all told the same, in
the same words, and held the same: nothing in the environment changes
what is said or what blocks.

## What blocks

A break blocks when drift is sure of it, it is not accepted, and
(with `--base`) it was not broken at the base. Three kinds are found,
as the engine finds them (docs/flow.md, Architecture rules):

- **A path** from a source to a sink that does not pass the mark, by
  call or by value (`by = "value"`).
- **A write** (a requirement with no `from`): a call of the sink
  handed what did not pass the mark. It has no source; the way to it
  starts where what it is handed is from (a step of kind `origin`).
- **A call made where it may not be** (Only Here: `calls`,
  `only_in`). It is one place, not a path: the report says what is
  called, which calls the requirement is about, and every place they
  are allowed.

**What drift could not tell of never blocks.** Where the engine says
`uncertain` (a write handed a field of an object, a name from another
file), the gate says "not sure": apart from the breaks in every
format, never counted as blocking, and with no say in the exit
status, with `--strict` or without. It is not compared with what is
accepted or with the base either: what was not sure at the base and
is surely broken now is new.

## Exit status

| Status | Means |
|---|---|
| 0 | Nothing new is broken: every break is accepted, was broken at the base, or is one drift is not sure of. A folder that asserts nothing is 0 and says so. |
| 1 | Something new is broken and not accepted. |
| 2 | The assertions (`.drift/flow.toml`), `.drift/accepted.toml`, or the folder cannot be read; the packs or grammars are not found; git is needed and is not there; the base is not a commit; or what was asked is not an option. |
| 3 | With `--strict`, the check (or the base's) stopped at a bound (`[look]`) before it could say, and nothing new was found. Without `--strict` that is a warning, and the status is as found. |

## Accepted breaks: .drift/accepted.toml

Kept with the code. An accepted break never blocks; it is reported as
accepted and counted.

```toml
[[accepted]]
fingerprint = "b81bfec2f09159ff"     # the only word needed
requirement = "Logins are checked"   # for a person reading it
by = "Ada"
at = 2026-12-09T10:00:00Z            # RFC 3339, bare or in quotes
why = "search is public"
where = "db.py:2"                    # for a person reading it
```

A break's fingerprint is in every report. Words the gate does not know
are let be; a file that is not TOML, or an entry with no fingerprint
in quotes, is exit 2. `drift gate accept` is to write entries (A4).

## Where the packs are

As the apps find them, the first that is there: `--packs` and
`--grammars`; `DRIFT_PACKS` and `DRIFT_GRAMMARS`; `DRIFT_RESOURCES`
holding `packs` and `grammars`; beside the executable, in the Mac's
bundle (`Contents/Resources/packs`, `Contents/Frameworks/grammars`,
from `Contents/Helpers` or `Contents/MacOS`), in an installed Linux
layout (`PREFIX/share/drift/packs` and `grammars`, from
`PREFIX/bin`), or both beside it; and a checkout of drift above it
(`packs`, `build/grammars`). No built grammar there is exit 2, saying
where it looked.

## JSON

`--format json` writes one object. Its shape is `schema` 1: a later
version only adds to it, or is `schema` 2. Lines and columns count
from 1; columns are UTF-16 units, as the engine's are.

```json
{
  "schema": 1,
  "drift": "0.1.46",
  "folder": "/home/ada/shop",
  "mode": "staged",
  "base": {"rev": "HEAD", "commit": "4f1e...", "kept": true},
  "requirements": [
    {"name": "Logins are checked", "from": "request", "to": "sql",
     "through": "auth", "message": "call require_login first", "broken": 1}
  ],
  "counts": {"broken": 1, "reported": 1, "blocking": 1, "existing": 0, "accepted": 0,
             "not_sure": 0},
  "breaks": [
    {
      "requirement": "Logins are checked",
      "message": "call require_login first",
      "said": "Logins are checked: call require_login first",
      "fingerprint": "b81bfec2f09159ff",
      "status": "blocking",
      "uncertain": false,
      "by": "call",
      "only_here": null,
      "file": "db.py", "line": 2, "column": 5, "end_line": 2, "end_column": 19,
      "steps": [
        {"kind": "source", "file": "app.py", "line": 8, "column": 9,
         "rule": "Flask request data", "function": "search",
         "code": "q = request.args.get('q')"},
        {"kind": "calls", "file": "app.py", "line": 9, "column": 12,
         "to": "run_query", "code": "return db.run_query(q)"},
        {"kind": "sink", "file": "db.py", "line": 2, "column": 5,
         "rule": "SQL execution", "function": "run_query",
         "code": "cursor.execute(q)"}
      ],
      "sanctioned": {"name": "require_login", "mark": "Login check",
                     "file": "auth.py", "line": 1},
      "accepted": null
    }
  ],
  "not_sure": [],
  "truncated": false,
  "problems": [],
  "notes": [],
  "exit": 1
}
```

- `mode` is `worktree` or `staged`; `base` is null without `--base`,
  and its `commit` null when there is no commit yet; `kept` says the
  base's breaks came from the cache.
- A requirement is `{name, from, to, through, message, broken}`,
  `broken` being how many breaks of it drift is sure of. One about
  where calls are made has `calls` and `only_in` too (and empty
  ends); one by value has `by: "value"`; and `uncertain`, when there
  is any, is how many drift could not tell of. `from` is empty for
  every call of the sink.
- `counts.broken` is every break drift is sure of; `reported` those
  `--files` kept, which `breaks` lists and the rest count.
  `counts.not_sure` is how many are in `not_sure`.
- `not_sure` lists what drift could not tell of, each as a break is,
  with `status` `not_sure` and `uncertain` true. They are never in
  `breaks`, and never block.
- A break's `fingerprint` is the engine's own (`arch.poll`), for a
  path, a write, and a call alike.
- A break's `by` is how its mark was to be passed, `call` or `value`.
- `only_here` is null for a path. For a call made where it may not be
  it is `{calls, callee, only_in}`: the marks the requirement is
  about as it names them (a family, `cipher`), what is called as it
  is written (`Fernet`), and the places it may be made. Its `steps`
  are the one place, of kind `site`, with `to` what is called.
- A break's `status` is `blocking`, `existing` (broken at the base
  too), or `accepted` (then `accepted` is its entry: `fingerprint`,
  `requirement`, `by`, `at`, `why`, `where`, each null if not said).
- A step's `kind` is `source`, `calls`, `returns`, `encloses`, `sink`;
  `origin`, where what a sink is handed is from, for a requirement
  with no `from`; or `site` for a break at one place with no path to
  it; `code` is its
  line as the checked tree has it, trimmed. `rule`, `function`, and
  `to` are left out when they do not apply.
- `sanctioned` is the way the requirement names, when its `through`
  names one mark (by name or kind) that is tied to one definition
  (`defined`); otherwise null.
- `problems` are what the engine said was wrong that did not stop the
  check (a requirement naming what nothing is); `notes` what else is
  worth saying (truncated, assertions not staged).

## SARIF

`--format sarif` writes SARIF 2.1.0: a rule for each requirement (its
name the `ruleId`, its message the rule's `help`), a result for each
reported break at its place with the path as its code flow (each step
with its line of code), `partialFingerprints.driftGate/v1`, level
`error` for what blocks, `warning` for what is accepted or was broken
before, and `note` for what drift is not sure of; and with `--base` a
`baselineState` of `new` or `unchanged`. An accepted break is
suppressed (`external`, `accepted`, its `why` as the justification).
A result's `properties` have its `status`, `uncertain`, and `by`, and
for a call made where it may not be `calls`, `callee`, and `only_in`;
its message says where the call may be made, and its code flow is the
one place.
Paths are from the folder, given as `SRCROOT`. A test holds it to the
schema drift-flow's SARIF is held to.

## What the text says

`--format text`, the default, says the same to whoever runs it. For
each break that blocks: the assertion, where it breaks
(`file:line:column`), its message (or what the engine says there),
the way there step by step with each step's line of code, the
sanctioned way ("use require_login, defined at auth.py:1") when there
is one, and its fingerprint.

```
drift check: 1 break of this folder's assertions.
A path here is by calls: calls lead to the place named without passing what the assertion requires, which is not to say data arrives.

1. Assertion "Logins are checked" is broken at db.py:2:5
   Its message: call require_login first
   The way there, step by step:
     1. app.py:8:9 source (Flask request data): q = request.args.get('q')
     2. app.py:9:12 calls run_query: return db.run_query(q)
     3. db.py:2:5 sink (SQL execution): cursor.execute(q)
   The sanctioned way: use require_login, defined at auth.py:1 (the mark "Login check").
   Fingerprint: b81bfec2f09159ff
```

A call made where it may not be says the call, the calls the
requirement is about, and every place they are allowed, in place of
a way there:

```
2. Assertion "One way to encrypt" is broken at app/billing/export.py:5:12
   What it says: One way to encrypt: Fernet is called here, outside app/security/crypto.py and app/legacy.py::seal
   The call: Fernet, one of the calls of "cipher"
   Allowed only in: app/security/crypto.py, app/legacy.py::seal
   Here: app/billing/export.py:5:12: return Fernet(key).encrypt(rows)
   Fingerprint: 8c2bf41dfc0672b1
```

A break by value says so, and a write with no source starts at where
what it is handed is from. Then come what does not block ("Not
blocking:", each break that is accepted or was broken before, on a
line with its fingerprint), and what drift could not tell of:

```
Not sure (drift could not tell what is handed there; these do not block):
  app.py:13:9: Encrypted: drift cannot tell whether what is handed here passed encrypt
```

Last are what it was compared with, the count ("drift check: 2 breaks
block (2 assertions); 1 not sure."), and, when something blocks, a
plain note: "Fix these before committing. The assertions in
.drift/flow.toml, and what is accepted in .drift/accepted.toml, are
sealed by their owner: change the code, not them." A path is by
calls, as every path drift finds is, and the text says so: calls lead
there without passing the mark, which is not to say data arrives.

## What it does not do yet

- Install itself: `drift gate install`, the hooks, `accept`, and
  sealing the assertions are A4.
- Ship: the Mac helper, the Linux binary, and the CI step are A6.
- Block only on paths at full trust: every break blocks for now
  (docs/assertions.md, What it will not do).
- Make fingerprints: each break's is the engine's own, as
  `arch.poll` gives it. Only for an engine that gave none would the
  gate make one, from the requirement and the path's own fingerprint.
