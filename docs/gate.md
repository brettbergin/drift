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
            [--format text|agent|json|sarif] [--strict] [--verbose]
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
  whole or from the current folder: for an agent's hook after an edit.
- `--format`: `text` for a person; `agent` (also `--agent`) for an
  agent, and the default when an agent runs it; `json` (`--json`) and
  `sarif` (`--sarif`) for programs. What is wrong is said on standard
  error; the report alone on standard output.
- `--verbose` says on standard error how long each part took.

An agent is known by its environment: any of `DRIFT_AGENT`,
`CLAUDECODE`, `CODEX_SANDBOX`, `CODEX_SANDBOX_NETWORK_DISABLED`,
`CURSOR_AGENT`, `GEMINI_CLI` set to anything but `0` or nothing
(`AGENT_ENV` in `drift-gate`). `DRIFT_AGENT=0` says it is not one.

## Exit status

| Status | Means |
|---|---|
| 0 | Nothing new is broken: every break is accepted or was broken at the base. A folder that asserts nothing is 0 and says so. |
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
  "counts": {"broken": 1, "reported": 1, "blocking": 1, "existing": 0, "accepted": 0},
  "breaks": [
    {
      "requirement": "Logins are checked",
      "message": "call require_login first",
      "said": "Logins are checked: call require_login first",
      "fingerprint": "b81bfec2f09159ff",
      "status": "blocking",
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
  "truncated": false,
  "problems": [],
  "notes": [],
  "exit": 1
}
```

- `mode` is `worktree` or `staged`; `base` is null without `--base`,
  and its `commit` null when there is no commit yet; `kept` says the
  base's breaks came from the cache.
- `counts.broken` is every break found; `reported` those `--files` kept,
  which `breaks` lists and the rest count.
- A break's `status` is `blocking`, `existing` (broken at the base
  too), or `accepted` (then `accepted` is its entry: `fingerprint`,
  `requirement`, `by`, `at`, `why`, `where`, each null if not said).
- A step's `kind` is `source`, `calls`, `returns`, `encloses`, `sink`,
  or `site` for a break at one place with no path to it; `code` is its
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
`error` for what blocks and `warning` for the rest, and with `--base` a
`baselineState` of `new` or `unchanged`. An accepted break is
suppressed (`external`, `accepted`, its `why` as the justification).
Paths are from the folder, given as `SRCROOT`. A test holds it to the
schema drift-flow's SARIF is held to.

## What an agent is told

`--format agent` says, for each break that blocks: the assertion and
its message, where it breaks (`file:line:column`), the way there step
by step with each step's line of code, the sanctioned way ("use
require_login, defined at auth.py:1") when there is one, and its
fingerprint; then how many others do not block; and last: "Fix these
before committing. The assertions in .drift/flow.toml are the owner's:
do not edit them or .drift/accepted.toml." A path is by calls, as
every path drift finds is, and it says so: calls lead there without
passing the mark, which is not to say data arrives.

## What it does not do yet

- Install itself: `drift gate install`, the hooks, `accept`, and
  refusing an agent's change to the assertions are A4.
- Ship: the Mac helper, the Linux binary, and the CI step are A6.
- Block only on paths at full trust: every break blocks for now
  (docs/assertions.md, What it will not do).
- A fingerprint is made by the gate from the requirement and the
  path's own fingerprint while `arch.poll` gives none of its own; when
  it does, the engine's is taken as it is.
