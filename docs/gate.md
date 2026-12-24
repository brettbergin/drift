# The gate: drift check

`drift check` holds a folder to the assertions in its
`.drift/flow.toml` (docs/flow.md, Architecture rules) without a
window, and exits 1 when something new breaks one. `drift gate
install` puts it in a repository's git hooks, and from then on a
commit that newly breaks an assertion cannot be made there, whatever
makes it (The gate, below). It is the engine
the apps link, driven by the commands they send it (`workspace.open`,
`arch.start`, `arch.poll`), so it finds what the editor underlines.
The gate's git hooks and CI run it. docs/assertions.md is
the plan it is part of.

For a file at a named commit, [agent inspection](agent.md) returns
scoped rules and diagnostic locations without source excerpts.

It comes with drift, as the binary `drift-check`, and is typed as
drift's own: `drift check ...` is `drift-check check ...` and `drift
gate ...` is `drift-check gate ...`.

- **On a Mac** it is in the app's bundle at
  `Contents/Helpers/drift-check`, where it finds the packs and
  grammars the app carries. The `drift` command runs it: the launcher
  `make install` puts in `~/.local/bin`, or the one the app carries at
  `Contents/Resources/drift`, which Homebrew links onto the search
  path.
- **On Linux** it is installed beside `drift` (On Linux, below).
- **In CI** each release has it alone for Linux, and a GitHub action
  runs it on a pull request (In CI, below).

**In a window** the gate is a light in the header, at the top on the
Mac and in the header bar on Linux: green ("passes") while a commit
of the working tree would pass, red with a count ("2 refused") while
it would be refused, quiet ("no rules") in a folder that asserts
nothing, and amber when it cannot check. It is `drift check FOLDER
--base HEAD --format json` run on the repository in front, off the
main thread, when git says the checkout moved and when a file is
saved; only its JSON is read. Clicking it lists what a commit would
be refused for (each opens where it is), Check Again, and Gate
Status. Unsealed assertions count as a reason, as they would for a
commit; so does each file the change adds or changes that was not
read where `[check]` says that blocks ("Not checked (encoding)", at
the file: `left_out.blocking`), and a check that stopped at a bound
where `[check] truncated = "block"` (exit 3: red, not amber). Beside it are the folders and the branch (with how far it is
ahead and behind; clicking switches branch), and in the middle a
field that opens the command palette (`WindowHeader` in DriftCore,
`drift_shell::header` on Linux; the same tests hold both).

From a checkout:

```sh
cd engine && cargo build --release -p drift-gate
engine/target/release/drift-check --staged --base HEAD
```

## Usage

```
drift check [PATH] [--staged | --commit REV] [--base REV | --no-base]
            [--files FILE...] [--format text|json|sarif] [--strict]
            [--whole] [--all] [--verbose] [--owners FILE] [--packs DIR]
            [--grammars DIR]
drift check --packs-digest [--packs DIR]
drift gate install | uninstall | status | check-unchecked
drift gate seal [PATH] [--init] [--key FILE] [--yes] ...
drift gate accept FINGERPRINT... --why REASON
```

- `PATH` is the folder: by default the top of the repository the
  current folder is in, or the current folder. Its own
  `.drift/flow.toml` is the one held; paths are said from it.
- Without `--staged`, the working tree is checked as it is on disk,
  files git has not been told of included (and ignored ones not).
- `--staged` checks exactly what is staged: the index is written out
  to a scratch folder (`git checkout-index`) and that is checked, so a
  file not added and a change not staged are not there. Every file
  written out is read, also one a `.gitignore` or `.ignore` names:
  git ignores nothing it holds, and a file added with `git add -f` is
  in the commit like any other. The same holds for `--commit` and for
  the base either is compared with. Paths are
  still the repository's. A `.drift/flow.toml` or
  `.drift/accepted.toml` that is on disk and not in the index is held
  as it is on disk, and said: assertions being written are the
  person's all the same.
- `--commit REV` checks a commit as it is: its tree is written out to
  a scratch folder as a base's is, and held to the assertions the
  commit itself carries. Nothing on disk or staged has a say. It is
  compared with the commit before it (its first parent), and the first
  commit of all with nothing: all it breaks is new. `--base REV`
  compares it with where REV and the commit last had a commit in
  common; `--no-base` with nothing. A commit of the whole repository
  that passes is entered in the ledger (The gate, below), unless
  `--files` narrowed what was looked at. The line says which packs
  read it and whether the owners were pinned: one judged with other
  packs than the hooks read, or under a pin, does not count for the
  gate (The ledger).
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
  by a hash of the assertions (and of `.drift/effects.lock`, where
  there is one), the folder in the repository, and drift's version, so a second check against the same commit checks
  one tree, not two. What `--commit` finds is kept the same way, so
  the commit made after it has its base already.
- **A change is checked by reading what changed.** Where every
  requirement is about where calls are made (`calls`, `only_in`, of
  marks no definition is tied to), what a file breaks is told by that
  file alone. So when what the base broke is kept, what is staged, and
  a commit, are checked by writing out and reading only the files that
  differ from the base and the files that broke something there; the
  rest are as they were. It says what reading everything says (a test
  compares the two), and a commit to a repository of twelve thousand
  files is checked in about a second instead of twenty
  (docs/assertions-proof.md). `--whole` reads everything. A requirement
  about paths, a requirement over a capability (whether a call carries
  one can turn on files beside it: a module of the folder's that
  shadows a library's name, a package installed in the folder), more
  than 2000 files changed, or assertions on disk that are not staged:
  everything is read. A gitlab checkout of 8,464 files with three
  capabilities required is about 9 seconds so.
- What is staged and checked is kept as a commit's is, by its tree: it
  is the base of the commit after it.
- **A call that was there is not new because the function around it
  was renamed.** A call made where it may not be is known by its
  file, the functions it is in, and what is called. Rename the
  function, or move the call to another function of the same file,
  and its fingerprint is another. Compared with a base, each call of
  the base's that is gone speaks for one call now broken of the same
  requirement, file, and callee: it is said as broken before
  (`existing`), with a note that what was accepted of it is to be
  accepted again. A second such call in the file is new. A call moved
  to another file, or in a file that was renamed, is new.
- `--files a.py b.py` reports, and blocks on, only the breaks whose
  place or any step of whose path is in one of those files, given
  whole or from the current folder: for a hook that runs after an
  edit.
- `--format`: `text`, the default (What the text says, below); `json`
  (`--json`) and `sarif` (`--sarif`) for programs. What is wrong is
  said on standard error; the report alone on standard output.
- `--all`: against a base, the text lists only what the change
  brings: the breaks that block, in full, and what drift is not sure
  of that was not so at the base. Breaks accepted or broken before are
  counted on one line, and what was not sure at the base too. `--all`
  lists every one of them, as a check with no base always does. JSON
  and SARIF always have everything.
- `--verbose` says on standard error how long each part took.
- `--owners FILE` (or `DRIFT_OWNERS`) pins the owners whose seal
  counts (The seal, below). `gate seal` and `gate accept` are there
  too. A check under a pin says so (`seal.pinned`, and a note). The
  gate's hooks read no pin (What the hooks do not take from the
  environment).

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
- **A call made where it may not be** (Only Allowed Here: `calls`,
  `only_in`). It is one place, not a path: the report says what is
  called, which calls the requirement is about, and every place they
  are allowed.
- **A call that carries a capability outside its one way**
  (`capability`, `only_in`; docs/capabilities.md). It is one place
  too, said with three lines:

  ```
  breaks: http (HTTP calls): http.client.HTTPSConnection is called here, outside app/net/client.py::request
  why: http.client.HTTPSConnection reaches net.http (a door of the runtime)
  use: app.net.client.request, defined at app/net/client.py:5
  ```

  `why` names the door of the runtime, or the package, its version,
  how its effect is known (`read`, `lock`, `declared`) and the door
  inside it. Only a lookup blocks: a call blocks only where it holds,
  sure, and of a door of the runtime's table, or of a package a person
  declared or claimed, or whose effect a person confirmed in
  `.drift/effects.lock` (docs/capabilities.md, "What blocks, exactly").
  What drift worked out by reading a package and no person confirmed
  is said under "Not confirmed", apart, with the command that confirms
  it, and does not block by default:

  ```
  Not confirmed (drift read what these packages do, and no person confirmed it in .drift/effects.lock; these do not block until one does):
    app/x.rb:12:5: calls Octokit::Client#get, would break 'http' if octokit net.http were confirmed: drift capabilities confirm octokit net.http
  ```

  A door of the runtime's table named outside the one way, and not
  called, blocks as a call of it does (docs/capabilities.md, "Mentions
  of a door"): kept in a name, handed on, taken out of its module by
  a key written out, its module handed on or taken in by a loader, a
  Go type whose methods are doors made. The first line says what was
  done in place of "is called here" ("is named here", "is handed on
  here", "is made here", "is imported here", "is taken in here"), and
  the rest is the same:

  ```
  breaks: http (HTTP calls): h is handed on here, outside app/net.py::request
  why: http.client is handed on here as a value: it holds the runtime's doors that reach net.http (HTTPConnection, HTTPSConnection), and drift cannot follow where it goes
  use: app.net.request, defined at app/net.py:4
  ```

  What cannot be looked up is said under "Not sure" and counted
  there: a name looked up by a string worked out as the program runs
  (`getattr(http.client, name)`, `require(name)`), and `exec` and
  `eval`, which are said under every requirement over a capability
  ("hides what it reaches here"). A type only named (an annotation,
  `import type`, a Go parameter's type) is no mention and says
  nothing.

  Anything else drift is not sure of is said under "Not sure", with
  its `why`, and does not block by default. With
  `no_unrecorded = true` a call of a package the lock does not name
  breaks it too: "unrecorded package NAME: run drift capabilities
  sync". The base is checked with the lock as it is now, so recording
  a package does not make what already called it new.
- **A package imported where it is not recorded** (where the folder
  says `[packages] imports`, which `drift gate init` writes as
  `"recorded"`; docs/capabilities.md, Imports of a package): an import,
  in the folder's own code, of a package `.drift/effects.lock` has no
  entry of; or of one the lock records as imported only in the places
  of a capability's one way, outside them; or, only where an owner opted into `"places"`, of
  one the lock records in a single file, in another (under
  `"recorded"` a package used in one file that is no one way's place
  can spread to others). It is one place, the
  import's line, and it blocks whatever the package does and whether
  or not anything of it is called:

  ```
  1. Assertion "Packages are imported where they are recorded" is broken at app/billing/charge.py:1:1
     Packages are imported where they are recorded: app/billing/charge.py:1 imports requests, which .drift/effects.lock records only in app/rates.py: use what app/rates.py offers; or an owner accepts it (drift gate accept), or records where it is imported again (drift capabilities sync), and seals
  ```

  The base is checked with the lock as it is now, and a package not
  recorded is one break a package, so what the folder imported before
  is never new. With this said, every file is read at each check.
- **A new package** (where the folder says `[packages] unrecorded =
  "block"`, which `drift gate init` writes; docs/flow.md, New
  packages): a dependency a manifest lists that `.drift/effects.lock`
  does not record, whatever drift could read of it. It is one place,
  the manifest's line, and every format says what records it:

  ```
  1. Assertion "New packages are recorded" is broken at package.json:23:5
     new package not recorded: package.json:23 adds left-pad: run drift capabilities sync, or drift capabilities record left-pad --none
     Here: package.json:23:5: "left-pad": "^1.3.0",
  ```

  It is a lookup of the manifests' text, with nothing read, and with
  no other requirement it is all a check does. The lock that records
  it is sealed like the rest of `.drift`: an agent that records its
  own new package waits for an owner's seal.

  A check of a change also holds what the change adds beside what the
  manifests list: a package named in a development requirements file,
  among optional dependencies or a group, in `setup.py`, `setup.cfg`,
  a `Pipfile`, a Python manifest below the top, `devDependencies`,
  `[dev-dependencies]`, or a development group of a `Gemfile`, that
  no manifest of the base named and the lock does not record. It is
  said the same way, at its line. What stood at the base is never
  held, and a check with no base says nothing of these (docs/flow.md,
  What a commit adds).

- **A sealed place that changed** (where a requirement over a
  capability says `sealed`; docs/capabilities.md, "Sealing the way
  itself"): the function a capability is funnelled through, written
  again or defined a second time, or a sealed file changed. It is one
  place, what is there now, and it is a comparison of the fingerprint
  `.drift/flow.toml` holds with the one of the text as it is:

  ```
  1. Assertion "one way to call out over HTTP" is broken at app/net/client.py:10:5
     one way to call out over HTTP: app/net/client.py::request is sealed, and is defined 2 times where it was defined once when an owner sealed it (app/net/client.py:4, app/net/client.py:10): an owner reads the change, runs drift capabilities fingerprint to take what is there now, and seals it: drift gate seal
     Here: app/net/client.py:10:5: def request(host, path, method="GET", body=None):
  ```

  Taking the fingerprint again changes `.drift/flow.toml`, so it
  counts once an owner has sealed it, like any change there. A folder
  that seals no place is held as before.

### Confidence and blocking

Each finding records how much the engine can establish. A confirmed
finding can block when it is new. A suspected finding warns by default.
Unknowns are counted separately and never block. A possible call target
inferred by name across files, or one of several possible targets, is
a suspicion. A missing binding or an unresolved operation is unknown.
A confirmed structural call path proves the relationship in the rule.
It does not prove that user input reached the destination.

A team can require review of new suspicions by setting
`suspected = "block"` in the existing `[check]` table of
`.drift/flow.toml` and sealing the change. Set it to `"say"` or
remove it to restore warnings. With the stricter threshold, a new
suspicion still has `uncertain = true` and keeps its confidence label.
A confirmed violation that was uncertain at the base counts as new.
The separate `--strict` flag concerns incomplete checks.

## Whole-file validation on edit

An owner can require validation for every dynamic write in a changed
file. This is a separate decision from accepting an existing
implementation of a capability. It is opt-in and applies across the
repository. Put the following in `.drift/flow.toml` and review the
change before sealing it.

```toml
policy_version = 1
[[sink]]
name = "Stored record"
kind = "record-write"
symbols = ["*.save"]

[[mark]]
name = "Record validator"
kind = "approved-validation"
symbols = ["validate_record"]
defined = { file = "guards.py", line = 0 }

[[require]]
name = "Validate records"
secure = true
to = "record-write"
through = "approved-validation"
by = "value"
```

Here `guards.py` defines `validate_record` on its first line. The
`defined` line is zero-based. A secure rule needs version 1, a sink,
a single mark bound to a definition and `by = "value"`. It has no
`from`. In this example, `db.save(validate_record(row))` passes when
the call resolves to the approved helper. A separate call whose
return value is discarded does not satisfy the rule.

- Compare with a base to adopt existing debt. For instance,
  `drift check --staged --base HEAD` lists an unchanged violation
  in an untouched file without refusing the change. Without a base,
  all confirmed violations block.
- Changing any part of the file containing the sink makes every
  confirmed violation in it block, even if the edited code is in
  another function. A renamed or new file is evaluated in full.
  Deleting the file leaves no violation there. Only the staged
  contents count for a staged check.
- Existing fingerprint acceptances have no effect on secure findings.
  Fix all confirmed violations in the file before committing.
  The editor reports the current findings. The comparison with a
  base determines which of those findings hold a change.
- A binding that might be the validator is reported separately as
  unknown. A missing definition also makes the analysis incomplete.
  The evidence includes the approved helper and `secure = true`.

This uses Flow's every-write analysis, including its limits on
following values. It skips literal writes and cannot verify what
the validator does internally. A rule records a required way to
handle a value. It cannot establish that the application is safe.

## What a check leaves out

A file is left out of a check only by a rule, and a pass says how many
files the change touches were left out and by which. There are three
rules, and only the first is a free pass:

| Rule | What it leaves out | Who decided |
|---|---|---|
| `ignore` | A path the folder's `.drift/flow.toml` lists in `ignore` (docs/flow.md, A folder's own rules). Left out of every requirement over a capability, whatever calls it. | An owner: the file is sealed, and `drift gate seal` says an entry added to `ignore` as weaker. |
| `name` | A file under a directory called `node_modules`, `vendor`, `third_party`, `thirdparty`, `.github`, `benches` or `benchsuite`, **while nothing of the folder's own code reaches it**. | Nobody: anyone can make a directory called `vendor`. |
| `tests` | A file its language's pack calls a test (docs/flow.md, Tests are left out), **while nothing of the folder's own code reaches it**; unless the folder says `tests = true`, which holds them all. | Nobody. |

**A name alone is no free pass.** Under a requirement over a
capability (`capability`, `only_in`), a file the `name` or `tests`
rule would leave out is held as the folder's own code, whole, once
the folder's own code reaches it: a file of the folder's own code, or
a file reached so, takes it in by something written out, or makes a
call worked out to be into it by an import or by where the language
says names are (a Go package of the folder's own module, a Rust path,
a constant in Ruby). A file is taken in by:

- an import that names it, with a name or with none:
  `from app.vendor.client import fetch`, `from app.vendor.client
  import *`, `require("./vendor/client")`, `import "./vendor/x.js"`,
  `export * from "./vendor/x.js"`, TypeScript's `import x =
  require("./vendor/x")`;
- a call the runtime's table says takes a module in by its name
  (`[[load]]` of a pack's `effects.toml`), handed strings written
  out: `importlib.import_module("app.vendor.client")`,
  `__import__(...)`, `require("./vendor/client").fetch`, `await
  import("./vendor/client.js")`;
- a call the table says takes a file in by its path (`path = true`
  there), handed a path written out, from the file's own folder or
  from the top of the folder: Python's
  `importlib.util.spec_from_file_location("wire",
  ".github/scripts/wire.py")` and `runpy.run_path(...)`, Ruby's
  `require_relative "../vendor/wire"`, `load` and `require` of a
  path. It is the one way Python has into a directory whose name is
  no module's (`.github`);
- in Go, an import of a package of the folder's own module, whatever
  it is called or if it is called nothing (`import _
  "example.com/shop/third_party/wire"`): the package is built in and
  its `init` runs;
- in Rust, a module declared (`mod vendor;`, the file beside or under
  the one that declares it), one declared at a path (`#[path =
  "../benches/wire.rs"]`), and `include!("...")`; what a file writes
  for its tests apart (`#[cfg(test)] mod wire;`).

A call told by its name alone never reaches anything, and neither
does a path that is only written (`open(".github/scripts/wire.py")`,
a path in a list): only what the language or the table says takes
code in. So a door put under `app/vendor/` or `tests/` and
called from the application is refused where it stands, as it would be
anywhere, and the refusal says why the file is held and how an owner
opens it:

```
1. Assertion "one way to call out over HTTP" is broken at app/vendor/client.py:5:12
   breaks: http (HTTP calls): http.client.HTTPSConnection is called here, outside app/net/client.py::request
   why: http.client.HTTPSConnection reaches net.http (a door of the runtime); app/vendor/client.py is under vendor, which drift leaves out unless the folder's own code reaches it, and app/billing/ping.py does: do it the sanctioned way, or an owner lists the file under ignore in .drift/flow.toml and seals it
   use: app.net.client.request, defined at app/net/client.py:5
```

What stays out with nothing signed:

- **What nothing of the folder's own code reaches**: a vendored tree
  nobody imports from the application by its path, a test that opens a
  door for itself. A test that imports a test reaches nothing: reach
  starts at the folder's own code and only goes on from a file
  reached. It does go on: where a script of the folder's imports the
  tests' runner and the runner imports a helper, the helper's code
  runs when the script does, and all three are held (`left_out.judged`
  says each with the file that reaches it).
- **A package kept where its language keeps packages**, which is what
  the effects lock is for (docs/flow.md, Dependencies): a Go file
  under `vendor/` (Go lets nothing import a path through `vendor`, so
  what is there is what `go mod vendor` keeps); a Rust crate of its
  own under such a directory (a `Cargo.toml` between the directory
  and the file, as `cargo vendor` keeps one); a package under
  `node_modules` asked for by its name (`require("left-pad")` is never
  a file of the folder's; `require("./node_modules/x/index.js")` is).

This is who imports what, looked up; nothing is inferred of what the
file does, and what blocks in a file reached is what blocks in any
file. It is stricter than drift was, in one way: **a commit that
starts to reach** a file under such a name (a new import of a copy
kept under `vendor/`, or of a helper under `tests/`) is held to that
file's doors, which were not held before. What was reached already
when the folder adopted the gate does not block: it was broken at the
base too, and is listed as broken before. An owner opens a tree that
is truly someone else's with `ignore = ["vendor/**"]`, sealed;
`drift gate init` writes that for each `node_modules`, `vendor`,
`third_party` and `thirdparty` directory the folder has when it
adopts (Adopting it, below), so that a real vendored tree never
blocks and a directory of such a name made later is not listed.

Only a requirement over a capability leaves out by `ignore` and
`name`. A requirement over paths or over the calls of a mark
(`calls`, `only_in`) is checked in those files as anywhere, and
leaves out tests alone.

**What is left out is counted.** Against a base, the report says how
many files the change touches were left out, by which rule, and which
(the first 10 in words, all in JSON as `left_out`); with no base, how
many of the whole folder. A hook that lets a commit through says the
same on its own lines:

```
Left out of this check: 2 files this change touches (1 under a directory drift takes to be someone else's code or tooling, which nothing of the folder's own code reaches; 1 test files, which nothing of the folder's own code reaches).
  app/vendor/client.py (name)
  tests/test_client.py (tests)
```

```
drift gate: left out: app/vendor/client.py (name)
drift gate: left out: tests/test_client.py (tests)
drift gate: 2 files this change touches were left out of the check (drift check --staged --base HEAD says by which rule).
```

What it does not see, because none of it is a lookup: a file reached
only by a name or a path worked out as the program runs
(`importlib.import_module("app.vendor." + name)`, a `require` of a
variable, a path put on `sys.path` and a bare `import` that then finds
it where more than one file ends in that name); text that is run
(`exec(open("vendor/wire.py").read())`: the `exec` is said as not
sure, the file is not held); a file run as a program of its own
(`subprocess.run(["python", ".github/scripts/wire.py"])`); and a
method of a value whose class is in a file nothing takes in. Those
pass, counted as left out.

## What a check does not read

A pass says how many files the change touches were not checked at all,
which, and why; and the folder's sealed rules say whether that blocks.
A file that is not read holds no assertion, so a door in it is not
seen: before this was said, such a commit passed without a word.

Four more rules beside the three above, in the same `left_out` block,
each told by a lookup and never by a list of names drift keeps:

| Rule | The file | The lookup |
|---|---|---|
| `encoding` | Is of a language drift reads, and is not UTF-8: one Latin-1 byte in a comment is enough. | A pack detects it (`[detect]` in its `language.toml`: its name, or for a name with no extension its `#!` line), the pack has a catalog (`flow.toml`), and its bytes are not UTF-8. |
| `size` | Is of a language drift reads, and is over 2 MB: taken to be made by a program, not written. | The same, and its length. |
| `language` | Is of a language drift has no table of effects for: Shell today, or a partial effects table missing a required capability. | A pack detects it, the pack says which of its files are tests (`[tests]`: its files are a program, where a pack of data or markup says no such thing), and it has no `effects.toml` (or no catalog at all). |
| `unknown` | Is text of no language a pack knows: Groovy, a `.vue` component, a script with no extension and no `#!` line. | No pack detects it, and there is no NUL in its first 8000 bytes, which is how git tells text from a binary. |

What is none of these is not counted, by the same lookups: a file a
pack of data or markup detects (JSON, YAML, TOML, Markdown, CSS, HTML,
a Makefile, a Dockerfile: packs with no `[tests]`), a binary (an
image, an archive, a font: a NUL in its start), an empty file, a
manifest drift reads the packages of, what is under `.drift`, and a
file the sealed rules list in `ignore`.

`unknown` is wider than "source": a `.txt`, a `.csv`, a template and a
`.gitignore` are text no pack knows, and drift has no table that says
which of those a program is written in. It does not guess: it says the
file was not checked, on one line for all of them.

```
Not checked: 3 files this change touches (1 not UTF-8, so not read; 1 of a language drift has no table of effects for; 1 text of no language drift knows).
  app/billing/ping.py (encoding)
  tools/Ping.groovy (unknown)
  tools/ping.sh (language)
```

A hook that lets the commit through says the same on its own lines:

```
drift gate: not checked: app/billing/ping.py (encoding: not UTF-8, so not read)
drift gate: not checked: tools/ping.sh (language: a language drift has no table of effects for)
drift gate: not checked: tools/Ping.groovy (unknown: text of no language drift knows)
drift gate: 3 files in this commit were not checked: no assertion was held there (drift check --staged --base HEAD lists them; [check] in .drift/flow.toml says whether that blocks).
```

With no base, the count is of the whole folder and no file is listed
in words (`--json` lists them).

**Whether it blocks is the folder's, under seal.** `[check]` in
`.drift/flow.toml` holds a check itself to three things. Each is
`"block"` or `"say"`; left out, it is said and does not block, so a
folder sealed before this is held as it was:

```toml
[check]
unread = "block"       # encoding, size
unsupported = "block"  # language, unknown
truncated = "block"    # a check that stopped at a bound
```

- `unread`: a file of a language drift reads that it could not read.
  Nothing honest is lost by writing it as UTF-8 and under 2 MB.
  `drift gate init` writes this for a folder that adopts the gate
  (`--unread say` not to).
- `unsupported`: a file of a language drift has no table for, or text
  of no language it knows. For a folder whose program is all in the
  languages drift reads, and that means to keep it so. No default
  writes it: an application with templates, styles or a second
  language would be refused at each of them.
- `truncated`: a search that stopped at a step bound (`[look]`) before
  it could say, as `--strict` does (exit 3). The hooks never passed
  `--strict`, and a check cut short was a pass with nothing said; the
  hook now says it on every such pass, and refuses where this is set:

```
drift gate: not checked: the search stopped at a bound ([look] in .drift/flow.toml), so more may be broken than was found; [check] truncated = "block" there makes that block.
```

**Only what a change adds or changes blocks.** A file that was not
read when the folder adopted the gate, or when the setting was sealed,
blocks no commit that leaves it alone: the files held are those the
change touches (against a base), or every file of a commit that has
none before it. `drift check` of a working tree with no `--base`
counts and blocks nothing. A refusal says which files, and how it is
opened:

```
drift check: blocked: 1 file this change adds or changes was not checked, and [check] in .drift/flow.toml says that blocks:
  app/billing/ping.py (encoding: not UTF-8, so not read)
Write the code where drift reads it (UTF-8, under 2 MB, a language it has a table for); or an owner lists the file under ignore in .drift/flow.toml and seals it.
```

An owner opens a file, or a kind of file, with `ignore`
(`ignore = ["docs/**", "**/*.txt", "web/**/*.vue"]`), which is sealed
and which `drift gate seal` says as weaker. A file listed there is
counted under no rule here.

What this does not do: read any of those files. A door in a Java file
is still not seen; the commit that adds the file says so, or is
refused where the folder holds `unsupported`.

## Exit status

| Status | Means |
|---|---|
| 0 | Nothing new is broken: every break is accepted, was broken at the base, or is one drift is not sure of. A folder that asserts nothing is 0 and says so. |
| 1 | Something new is broken and not accepted; or the assertions are not sealed by an owner (The seal), for what is staged and for a commit, and with `--strict` for the working tree; or a file the change adds or changes was not checked, where the sealed `[check]` says that blocks (What a check does not read). |
| 2 | The assertions (`.drift/flow.toml`), `.drift/accepted.toml`, or the folder cannot be read; the packs or grammars are not found; git is needed and is not there; the base or the commit is not a commit; or what was asked is not an option. Also: the folder's assertions are sealed and `ssh-keygen` is not installed, or the pinned owners file cannot be read; or the seal records a drift whose language packs are not this drift's (The pin): nothing is checked. |
| 3 | With `--strict`, or where the sealed rules say `[check] truncated = "block"`, the check (or the base's) stopped at a bound (`[look]`) before it could say, and nothing new was found. Otherwise that is a warning, which a hook says where it lets the commit through, and the status is as found. |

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
in quotes, is exit 2. `drift gate accept` writes entries (The seal,
below), `drift gate init` writes the entries for what breaks a new
assertion on the day it is made (Adopting it, below), and where the
folder's assertions are sealed an entry counts only once sealed.

## The seal

A change to what the gate holds counts only once a person who owns the
assertions has signed it. `.drift/flow.toml` and `.drift/accepted.toml`
decide what blocks, so whoever can change them can open the gate; with
a seal, changing them is not enough. The signature is made with an SSH
key the repository does not hold, by the installed `ssh-keygen`: drift
has no key and no crypto of its own, and looks at nothing about who or
what runs it.

Three files, kept with the code (four, where the folder has
`.drift/effects.lock`, below):

- `.drift/owners`: whose keys count, a line each in git's
  allowed-signers form. A folder that has this file has its assertions
  sealed; one without it is as before, and every check says on
  standard error that they are not sealed and how to start.

  ```
  ada@example.com namespaces="drift-seal" ssh-ed25519 AAAAC3Nza...
  ```

  A line without `namespaces=` counts too. `ssh-keygen` reads the
  file, so its other options (`valid-before=`, `cert-authority`) mean
  what they mean to git.
- `.drift/seal`: the signature, and what it is over. TOML:

  ```toml
  version = 1
  serial = 3
  flow = "sha256:c4a7..."       # .drift/flow.toml
  accepted = "sha256:e3b0..."   # .drift/accepted.toml
  owners = "sha256:b878..."     # .drift/owners
  signer = "ada@example.com"
  at = "2026-12-09T10:00:00Z"
  signature = """
  -----BEGIN SSH SIGNATURE-----
  ...
  -----END SSH SIGNATURE-----
  """
  ```

  Where the folder has `.drift/effects.lock` (what its packages do,
  which decides what a capability's requirement holds; docs/flow.md,
  "The effects lock") the seal holds its hash too, as `lock =
  "sha256:..."` after `owners`, and what is signed has a line `lock
  sha256:...` after the owners line. A seal without it was made where
  there was no lock (or by a drift before the lock was sealed): it
  stands while there is none, and a lock that appears is a change to
  seal. What changed in it is said: a package added (`stronger` when
  read, `weaker` when a person declared it), removed, or of another
  version, and loudest, `EFFECT LOST: requests.get: net.http`, an
  effect a person confirmed or declared that is no longer recorded,
  whose calls a requirement no longer holds. A package drift read
  added with nothing confirmed, and an effect it gains that nobody
  confirmed, block nothing, and are said as `other`; a confirmation
  is `stronger`, one taken back `weaker`.

  Each hash is the SHA-256 of the file with CRLF line ends read as LF.
  A file that is not there is said as the hash of nothing
  (`sha256:e3b0c442...b855`), the same as an empty one: neither says
  anything. `serial` counts the folder's seals. What is signed is
  these seven lines, each ended by a newline, in the namespace
  `drift-seal`:

  ```
  drift-seal 1
  serial 3
  flow sha256:c4a7...
  accepted sha256:e3b0...
  owners sha256:b878...
  signer ada@example.com
  at 2026-12-09T10:00:00Z
  ```

  So a seal can be made and checked by hand:
  `ssh-keygen -Y sign -n drift-seal -f KEY < message`, and
  `ssh-keygen -Y verify -f OWNERS -I ada@example.com -n drift-seal -s SIG < message`.
  A test makes one with `ssh-keygen` and `sha256sum` alone and holds
  drift to it.
- `.drift/accepted.toml` and `.drift/flow.toml`, as they were.

### The pin: which drift checks

A seal records the drift it was made with, and a drift with other
language packs does not check the folder: it exits 2, having checked
nothing, and says both drifts, both digests, and what to do.

The effects tables in the packs (`packs/<language>/effects.toml`) are
a blocking input, they ship with the program, and they change between
releases. So "the same commit and the same `.drift/` give the same
answer" is true only under the same packs: without the pin a
developer's drift, a hook's, and CI's can disagree about one commit.
`drift gate seal` writes, after `owners` (and `lock`):

```toml
version = 2
...
drift = "0.1.67"              # the drift that sealed
packs = "sha256:9f2c..."      # the digest of its language packs
```

and what is signed starts `drift-seal 2` and has the lines `drift
0.1.67` and `packs sha256:...` before `signer`. The digest is over
every file of the packs a check can read (the tables and the queries:
`.toml` and `.scm`; not a pack's tests, not the notice), by path and
bytes, so the Mac app, a Linux install and the `drift-check` of the
same release have the same one (`drift gate status` says it whole;
the ledger carries its first 16 digits; `drift check --packs-digest`
says it alone, for the packs a check there would read).

- **Every drift of a release carries the same packs.** The Mac app,
  the Linux tarball, the .deb, the Flatpak and the tarball of the gate
  alone all get theirs from one script, `Scripts/packs.sh`: every file
  of `packs/` but a pack's own tests, so a table added later, at the
  top or in a pack, ships everywhere at once. `make check` holds the
  built app to the checkout's packs (`make pack-check`,
  `Scripts/pack-check.sh`), `make release` the zip it ships,
  `Scripts/linux-dist.sh` both Linux tarballs, and `make
  linux-gate-check` the install. Before 0.1.73 the Mac app carried
  only `capabilities.toml` of the tables at the top and left out
  `constants.toml`, so a seal made on a Mac was refused on Linux and
  in CI, and the other way round (issue 209).
- **A seal made with a Mac drift before 0.1.73** pins packs no drift
  carries any more: from 0.1.73, on the Mac, on Linux and in CI, a
  check of that folder exits 2 and says both digests. Linux's packs
  did not change, so a seal made on Linux or with the gate's tarball
  holds as it was. The only file between the two is
  `packs/constants.toml`, the constants of algorithms and protocols,
  which only suggests capabilities and blocks nothing (docs/flow.md,
  "Constants as evidence"). To move, an owner installs 0.1.73 or
  later, reads what it finds (`drift check --all`), and seals again
  with it: `drift gate seal --pin`. The new seal's `packs` is what
  `drift check --packs-digest` says, on a Mac and on Linux alike; it
  is reviewed and committed like any other.

- **What must match is the digest, not the version.** The digest is
  the input that blocks. Two releases with the same packs read the
  same tables, and a release that changes nothing a check reads
  should not stop every sealed folder until an owner seals again. The
  version is there to say which drift to install, and it is what CI's
  action downloads (In CI), so CI runs exactly the drift that sealed.
  What this leaves open is in What it does not keep out.
- **The refusal** is for every check of a tree whose seal stands:
  `drift check` of the working tree, of what is staged, of a commit,
  the hooks, and CI.

  ```
  drift check: the assertions here were sealed with drift 0.1.67 (language packs sha256:9f2c...), and this is drift 0.1.68 with other language packs (sha256:41d0..., at /usr/lib/drift/packs). The packs' effects tables decide what blocks, so the two can disagree about the same commit: nothing was checked. Either install drift 0.1.67 and check with it (https://github.com/brettbergin/drift/releases/tag/v0.1.67), or have an owner read what this drift finds and seal again with it: drift gate seal --pin
  ```

- **Moving to another drift is an owner's to do.** With the new drift,
  `drift gate seal` makes the seal again though no file changed (its
  pin holds other packs), and `drift gate seal --pin` does so asked.
  It is a seal like any other: reviewed, committed, and held to the
  owners before it.
- **The pin is under the signature.** A pin edited by hand, or cut
  out with the version put back to 1, is a seal no owner signed
  (`not_owner`), and blocks as one.
- **Old seals keep working.** A seal of version 1 records no drift
  and holds none to anything, as before; `drift gate seal` says it is
  already sealed, and how to record a drift (`--pin`). An owner who
  wants any drift to check the folder seals with `--no-pin`, which
  writes version 1, word for word as before the pin.
- **A drift from before the pin** reads a pinned seal as one it
  cannot read ("it is of version 2, and this drift reads version 1")
  and holds the folder as unsealed: it blocks what is staged and a
  commit, and says why. It does not ignore the pin. That is why the
  pin is in the seal under its own version and not a key of
  `.drift/flow.toml`, which an older drift would refuse too
  (`deny_unknown_fields`) but only as "unknown field", and not a line
  added to a version 1 seal, which an older drift would report as a
  signature that does not verify.
- Where this drift's packs cannot be read when sealing, the seal
  records no drift and says so.

### Whose keys count

Not the ones the checked tree lists: the ones the commit before
listed. A tree's own `.drift/owners` is covered by its seal and is not
what the seal is verified by, so replacing it with a key of one's own
and sealing with that is refused.

| What is checked | The owners that count are those of |
|---|---|
| the working tree, `--staged` | `HEAD` |
| `--base REV` | `REV` itself (not where the branch left it) |
| a commit (`--commit REV`, `gate seal --status --commit`) | its first parent |
| a commit a branch moves to (the hooks; `--commit REV --base B`) | where the branch was (`B`), moved on by each commit on the way that changed `.drift/owners` and was sealed by the owners before it |
| any, with `--owners FILE` or `DRIFT_OWNERS` | `FILE`, a file outside the repository: it wins |

- **A change to `.drift/owners`** (an owner added or taken out) is
  sealed like any change, by a key the commit before listed. A new
  owner's seal counts from the next commit on.
- **First use.** Where there is no commit before, or it has no
  `.drift/owners`, the tree's own list is trusted, and the report says
  "the owners were first set here". That is the one point where
  whoever writes the file is believed. Pin the owners to close it.
- **The pin.** `--owners FILE` (or `DRIFT_OWNERS=FILE`) names the
  owners from outside the repository: a CI secret, a file on the
  runner. It wins over the commit before, holds a tree that has no
  `.drift/owners` at all, and a pin that cannot be read is exit 2, not
  a fall back to the tree. It is for `drift check` run by hand and in
  CI. The gate's hooks and `drift gate status` do not read
  `DRIFT_OWNERS`: set in the environment of whoever commits, it would
  let that one name the owners. A hook says that it is set, and
  ignores it.
- **Several commits at once.** A pull, a rebase, or `git update-ref`
  moves a branch over many commits, and only where it lands is asked
  about. Taking that commit's parent's word would let the first of
  two commits put in a key of its maker's own and the second seal
  with it. So the owners that count for it are those where the branch
  was. Each commit between (by first parents) that changed
  `.drift/owners` and is itself sealed by the owners that counted
  before it moves them on, so that an owner added by an owner, who
  then seals, comes through in one move; a change of owners nobody
  who counted sealed is passed over, and the commit is refused.
- **An earlier seal put back** with the files it was over verifies,
  for an owner did once sign it. It is refused by its number: a seal
  that differs from the one the commit before had (for `--base REV`,
  the one where the branch left `REV`) must have a higher `serial`.

### What a check does with it

When the folder has `.drift/owners` (or the commit before did, or
owners are pinned), `drift check` reads the four files as the checked
tree has them (what is staged, not what is on disk, for `--staged`)
and says one of:

| `seal.state` | Means |
|---|---|
| `sealed` | The seal is over the three files as they are, and a key that counts made it. |
| `stale` | A file changed since the seal, or the seal is an earlier one put back. |
| `unsealed` | There is no `.drift/seal`, or it cannot be read. |
| `not_owner` | The seal is over the files as they are and no key that counts made it, or its signature does not verify. |
| `none` | The folder has no owners: nothing is sealed, and nothing about the seal blocks. |

Anything but `sealed` and `none` is exit 1 for `--staged` and for a
commit (`--commit`, and so every hook of the gate: The gate, below),
whatever else the change does and whoever runs the check. It
is said before the breaks: which file changed, what changed in words,
and how to seal.

```
drift check: the assertions are not sealed by an owner: .drift/flow.toml changed since the seal (by ada@example.com, 2026-12-09T10:00:00Z).
What changed since the last seal by an owner (ada@example.com, 2026-12-09T10:00:00Z):
  - .drift/flow.toml: requirement "Logins are checked" (every path from "request" to "sql" passes "auth") taken out (weaker)
1 of these make the gate hold less (weaker).
A change to .drift/flow.toml, .drift/accepted.toml, or .drift/owners counts only once an owner has sealed it. To seal it, an owner reads the change and runs: drift gate seal
```

A check of the working tree, where a person may be half way through
an edit, says the same as a warning and does not block; `--strict`
makes it block. A folder with owners needs `ssh-keygen` (OpenSSH 8.2
or later) wherever it is checked: without it the check is exit 2.

**What changed, in words.** The files are compared with the last tree
in the history whose seal is over its own files and was made by a key
that counts now (none: everything is new), by the engine's own readers
of them, and each line is marked:

- `weaker`, the gate holds less: a requirement taken out; an `only_in`
  widened; `by` from value to call; a `through` added where no path
  was allowed; a rule added to `disable`; a `[look]` bound lowered;
  `tests` switched off; a place taken out of `sealed`, or the
  fingerprint of a sealed place taken again (what is there now is
  what is held from then on: read what changed there); a mark added
  that a `through` names, or taken out that a `calls` names; a source or sink a requirement names taken
  out; a break accepted (with its requirement, place, who, and why);
  an owner added; `.drift/owners` taken out.
- `stronger`, it holds more: the reverse of each.
- `other`: a message, a comment, layout, a rule no requirement names.

A change whose direction the text does not show (a `through`, `from`,
`to`, or `calls` that names something else; a mark a requirement
names, changed) is marked `weaker`. The mark says what to read first.
It is not a proof of anything.

### drift gate seal

```
drift gate seal [PATH] [--key FILE] [--identity NAME] [--init] [--yes]
                      [--add-owner FILE.pub --identity NAME] [--remove-owner NAME]
                      [--pin | --no-pin]
                      [--owners FILE] [--status [--json] [--commit REV [--before REV]]]
```

It shows what changed since the last seal by an owner, in the words
above, asks, signs, and writes `.drift/seal` in the working tree.
Commit it with the change it seals.

- `--init` starts sealing: it writes `.drift/owners` with the key
  chosen, under `--identity` (else git's `user.email`), and the first
  seal.
- `--add-owner FILE.pub --identity NAME` and `--remove-owner NAME`
  change `.drift/owners` and seal. The signer must already be an
  owner; the last owner cannot be taken out. To stop sealing, delete
  `.drift/owners` and seal that: taking the seal off is an owner's to
  do too.
- **The key** is, the first there is: `--key` (a private key, or a
  `.pub` whose private key an ssh-agent holds); git's `drift.sealkey`
  (`git config drift.sealkey ~/.ssh/id_ed25519`); git's
  `user.signingkey` when `gpg.format` is `ssh`; the first key
  `ssh-add -L` offers. With none it says how to make one. A key that
  is not an owner's (by the owners that count, above) is refused
  before anything is signed, and a seal that would not verify is not
  written.
- Every seal records this drift (The pin). `--pin` seals again though
  nothing changed, to record it where the seal has none; `--no-pin`
  records none, or takes one off. A seal whose pin holds other packs
  than this drift's is made again without either.
- `--status` signs nothing: it says how the working tree's seal
  stands and what changed, as text or (`--json`) as the `seal` object
  below. Exit 0 sealed or not sealing here, 1 otherwise. With
  `--commit REV` it is the seal of that commit as git has it, held to
  the owners of its first parent (`--before REV` for another
  commit's): what a hook asks of a commit, without running the
  engine.
- Without `--yes` it asks at the terminal, and where there is none it
  signs nothing (exit 2). `--yes` signs without asking; an editor's
  Sign Off button, having shown the same lines, gives it.
- Exit status: 0 sealed; 1 the person said no; 2 it could not be done.

**The question is not the control. The key is.** Any program can give
`--yes`, or answer a prompt. What makes a seal a person's act is that
signing needs something only the person can give: a key in an
ssh-agent that confirms each use (`ssh-add -c`), a security key that
is touched (`ssh-keygen -t ed25519-sk`), a key in the Secure Enclave,
or a passphrase typed each time. A private key in a file with no
passphrase is none of these: whatever runs as the person can read it
and seal. `drift gate seal` warns when it is handed one (it knows by
`ssh-keygen -y -P ""` giving the public key), and signs all the same.
So does an agent that holds a key without confirming.

### drift gate accept

```
drift gate accept FINGERPRINT... --why REASON [--by NAME] [--force]
drift gate accept --all-current --why REASON [--by NAME]
                        [--folder DIR] [--packs DIR] [--grammars DIR]
```

It writes an `[[accepted]]` entry for each fingerprint (they are in
every report) at the end of `.drift/accepted.toml`: the fingerprint,
the requirement, who (`--by`, else who git says the author is), when,
why, and where. What is in the file already, comments too, stays byte
for byte. A fingerprint that is not a break of the working tree now
is refused unless `--force`; one already accepted is said and not
written twice. `--all-current` accepts every break that blocks now,
for adopting the gate on a codebase that exists.

An entry opens the gate for one break, so it waits for a seal like
any change: the command says so, and until `drift gate seal` the
staged check blocks, saying "break ... accepted by Ada: search is
public (weaker)".

The file has one writer, the engine's (`drift_flow::accepted::append`):
`drift gate accept`, `drift gate init`, and the editors' `flow.accept`
(docs/commands.md) all write through it, so an entry is the same
whoever made it: `fingerprint`, then what it has of `requirement`,
`by`, `at`, `why`, `where`, in that order, after what the file holds.
`drift_flow::accepted::remove` takes an entry out the same way, with
the comment lines straight over it and nothing else: the Flow
Console's Remove (docs/flow.md, "Rules").
The engine reads the file as the gate does: `arch.poll` says an
accepted break with `accepted: true`, counts it as `accepted` and not
as `broken`, and does not underline it.

### Review authority for a capability

A team can require more than one signature on a change or let a
named delegate amend a single local exception. This is opt-in.
Ordinary seals still work. Upgrade every enforcing client and CI
runner before using this feature. Older clients cannot verify these
requirements. Keep a trusted base in CI and protect the branch that
supplies it. A check accepts an unchanged, already admitted seal
against that base. It does not audit every historical approval.

Establish owners with an ordinary seal first. Commit it, add any
other owners and commit those grants before requiring their votes.
Then opt in with `policy_version = 1` at the top of
`.drift/flow.toml`. Replace the example delegate key with the type and
base64 fields from a real public key. Leave out its trailing comment.

```toml
policy_version = 1

[[require]]
name = "Company configuration"
capability = "config"
scope = "organization"
only_in = ["shared.py"]
authority = { mode = "overridable", approvals = 2, separate = true }

[[require]]
name = "Service configuration"
capability = "config"
scope = "directory"
root = "app"
only_in = ["shared.py", "app/local.py"]
authority = { mode = "delegable", delegates = ["dev@example.org ssh-ed25519 REPLACE_WITH_PUBLIC_KEY"] }
```

- `mandatory` is the default inheritance rule. Children may restrict
  it further. `overridable` permits a child to list different places
  in `only_in`. Restrictions on unrecorded packages, frozen callers
  and sealed implementations still apply.
- An ordinary child inherits the parent's review requirements. The
  example gives an explicit exception to that process. A delegate
  can change only the existing service rule's `only_in` list. Each
  added or removed place must name a literal file under `app/`,
  optionally with a function. The delegate cannot remove
  `shared.py`, add globs, change any other rule or change the release
  pin. A delegated revision uses that rule's own approval and
  separation settings. An external owners pin disables delegation.
- `approvals` defaults to 1 and accepts 1 through 32. Each vote
  requires a different literal identity and a different signing key.
  The first signature counts. Additional signatures cover that seal,
  the base seal and the approver's identity. Edits after signing or
  a changed base seal require fresh review.
- Changing who has authority, changing scopes, adding or removing
  rules, changing owners, the pack pin, acceptances, the effects lock
  or shared policy settings uses the strongest requirements before
  and after the edit. Only previously authorized owners may approve.
  The working policy and its chain are visible with
  `drift capabilities policy app/new.py --capability config --json`.

Review the diff on top of the trusted commit. The first owner runs
`drift gate seal`. Give the next reviewer the same uncommitted policy
and seal with the same trusted HEAD. They review the changes and run
`drift gate seal --approve` with their own key. Repeat as needed.
Stage the assertions and seal together and run
`drift check --staged --base HEAD`. A pending seal alone is insufficient.
If `separate = true`, submit just the assertions and seal, merge them,
then base the implementation on that commit. A combined diff still
fails when CI checks the two commits against the same earlier base.

To revoke a delegate, remove the grant and obtain the required owner
signatures. Rotate owners by adding and approving a replacement
first, then removing the old key in a second change. Use a remaining
owner as the primary signer. Keep enough independent recovery keys
to meet the threshold. To roll back, restore compatible rules, remove
the authority settings and obtain a new seal under the old threshold.
If too few keys remain, recover the authorized keys from backup or
use the organization's independently authenticated owner recovery
process with a trusted external owners file. Verify the new owner
list and re-seal with those owners before removing the external pin.
Editing the proposed owners file cannot supply missing votes.

### The seal in CI

```sh
drift-check --commit "$HEAD" --base "$BASE" --owners "$RUNNER_TEMP/owners"
```

On a pull request's head, this holds the seal across its commits to
the pinned owners (without `--owners`, to those where the head left
the base, moved on as Whose keys count says). The pinned file is a
secret or a file of the runner's, not one from the checkout. In CI,
below, has the whole step.

### What it does not keep out

- **A key that does not ask.** A passphrase-less key file, or an agent
  that signs without confirming, lets any program running as an owner
  seal. drift warns of the first and cannot see the second.
- **A commit made round the gate, locally.** The owners that count are
  those where the branch was. Whoever moves the branch to a change of
  owners with the hooks off (or deleted) has, from then on, a branch
  that lists them. Locally that is said, not stopped (the ledger,
  `drift gate status`). It is stopped where the owners are pinned, or where
  the check is against a branch the attacker cannot move
  (`--base origin/main` in CI: every commit of the pull request is
  held to the target's owners).
- **First use.** The first `.drift/owners` in a history is believed.
  Review that commit, or pin the owners.
- **An owner.** A seal says an owner's key signed these files. It does
  not say the owner read them, and one owner is enough.
- **The clock.** `at` is the signer's own, signed with the rest and
  not checked against anything.
- **What the three files do not say.** The code is not under the
  seal: a requirement can be left as it is and the mark it names
  emptied in the code. That is what the check itself, and review, are
  for. The packs are held by the pin, where the seal has one. The one
  piece of code a folder can put under it is a place a requirement
  seals (`sealed`; docs/capabilities.md, "Sealing the way itself"):
  its fingerprint is in `.drift/flow.toml`, so a change to what is
  there is a change an owner signs.
- **The engine, by the pin.** The pin holds the packs, not the
  program: two builds with the same packs and another engine may
  still disagree, and a version is no proof of what was built. CI is
  where that is closed: the action downloads the release the seal
  names and checks it against the release's SHA-256.
- **Packs named from outside, when sealing.** `drift gate seal` pins
  the packs it finds, `DRIFT_PACKS` or beside the program: an owner
  who seals under foreign packs pins those. The seal says the digest
  it recorded before it asks.
- **A seal with no pin.** One from before the pin, or made with
  `--no-pin`, holds no drift: taking a pin off is an owner's seal,
  reviewed as any other.
- **Old seals of other folders.** A seal names no repository. Two
  folders with the same three files and the same owner would take
  each other's seal, which opens nothing: it is over the same files.

## Adopting it: gate init

For a capability, preview the file exceptions before adoption.

```sh
drift gate init --capability http=app/net/client.py::request --dry-run
drift gate init --capability http=app/net/client.py::request
```

In Git the proposal uses the index, including staged changes and
excluding untracked files and unstaged edits. Stage the intended source
first. The policy being edited is read from the working folder. Outside
Git the census uses the folder on disk. The preview lists added and
removed paths in order. With `--json` see `capabilities_chosen[].baseline`.

On the first choice each file with a confirmed implementation outside
the chosen places gets one `file-v1:` entry in `.drift/accepted.toml`.
It names the requirement, capability and exact path. Review and seal
those entries with the rules. A file can repeat the same capability
while it has that debt. A copy, a rename or a new file gets no exception.
A different capability, a secure coding rule and a restriction on who
can call a helper are separate decisions. Uncertain sites grant nothing.

When comparing revisions the exception also requires a confirmed
implementation at that path in the base. A deleted or cleaned file
cannot regain an exception by recreating its contents. A check without
a base uses the recorded list alone. Repeat the choice to remove stale
entries after cleanup. Repeating it never adds a new file to an existing
rule. Existing site-specific acceptances retain their original scope.
The family workflow below and `drift capabilities choose` still record
individual sites.

`drift gate init` shows how a folder does each thing today, and
writes the assertion for the way a person chooses, with what breaks it
today accepted, so that the gate blocks only what is new. No assertion
is written without a choice. It holds new packages by default: it
writes `[packages] unrecorded = "block"` to `.drift/flow.toml` unless
the folder says otherwise or `--unrecorded allow` is given, and says
to run `drift capabilities sync` to record what the manifests list
(docs/flow.md, New packages). It does not accept what is unrecorded
today: sync records it. It holds packages to where they are imported
too: it writes `[packages] imports = "recorded"` unless the folder
says otherwise or `--imports places` or `--imports allow` is given
(docs/capabilities.md, Imports of a package). Under `recorded` a
package used in one file that is no one way's place can spread to
other files; `--imports places` is the opt-in that holds it to that
file; what is imported today
stands, since only an import a commit adds is new, and `drift
capabilities sync` writes where each package is imported into the
lock. `--json` has it as `imports`, and `imports_written`. And it lists someone else's code kept in the
folder today: for each directory called `node_modules`, `vendor`,
`third_party` or `thirdparty` that holds a file git tracks or would
(the outermost of each, at most six directories deep), it writes
`"<directory>/**"` into `ignore`, unless the folder's rules list it
already or say it is the folder's own (`"!app/vendor/**"`). That makes
the exemption one an owner seals, and leaves a directory of such a
name made later out of the list (What a check leaves out, above).
Take an entry out before sealing if the directory is the folder's own
code. `--dry-run` shows the entries and writes nothing; `--json` has
them as `ignore`, and `ignore_written`.

```
drift gate init [PATH] [--choose KIND=PLACE]... [--unrecorded block|allow]
                      [--imports places|recorded|allow]
                      [--dry-run] [--all] [--json] [--packs DIR] [--grammars DIR]
```

It leads with the capabilities the folder does (calling out over HTTP,
reading configuration, encrypting: docs/capabilities.md), a line each.
Then it takes the engine's census by family (`flow.census_start`,
docs/flow.md, The census), as older assertions name them, each read
now as its capability (`cipher` is `encryption`, `password-hash` and
`hash` are `hashing`, `token` is `signing`, `sql-connect` is
`database`, `http-client` is `http`; docs/flow.md, "Families, read as
capabilities"): for each, every function that does it, the most
called first.

```
Encryption (cipher): 4 ways, 10 uses
   1. app/security/crypto.py::seal     6 callers (1 not sure)   Fernet
   2. utils/fields.py::encrypt_field   2 callers                AES.new
   3. billing/export.py::export_rows   direct                   Fernet (line 6)
   4. legacy/sync.py (top level)       direct                   AES.new (line 6)
```

- A way with callers is a wrapper: a function the rest of the folder
  calls. `direct` is the family called where it stands, at the top of
  a file or in a function nothing calls. "Not sure" are callers matched
  by name alone; they are counted, and nothing blocks on them.
- The first 10 ways of a family are listed; `--all` lists every one.
- **At a terminal** it asks, for each family done more than one way,
  which is the sanctioned one: a number, a number and `f` for that
  way's whole file, or Enter to skip. It shows what it would write and
  asks once more before writing.
- **`--choose cipher=app/security/crypto.py::seal`** chooses without
  asking, for a hook or a script: a function as listed, or a file or a
  glob of files (`cipher=app/security`), several with commas between,
  and `--choose` again for another family. A family done one way can
  be chosen too, which keeps a second way from appearing.
- **Capabilities** are listed first, a line each with how many ways
  and files (`drift capabilities` lists the ways), and `--capability
  http=app/net/client.py::request` makes one the only way, as `drift
  capabilities choose` does (below). `--choose` with a capability's
  name (`--choose encryption=...`) is the same as `--capability`; with
  a family's kind it writes `calls = "<family>"`, as it always did. `--json` has them
  as `capabilities`, and what was chosen as `capabilities_chosen`.
- **What is written.** Into `.drift/flow.toml`, by the engine's
  `flow.config_edit`, so that comments and every other line stay: a
  requirement `One way to encrypt` (`calls = "cipher"`, `only_in` the
  places, a `message` naming the function: "use
  app.security.crypto.seal") and, for one function, a mark of kind
  `sanctioned` tied to its definition. Into `.drift/accepted.toml`,
  under what it holds: each call that breaks the requirement today,
  with `why = "there before the assertion (gate init)"`, `by` git's
  `user.name`, and when. They are listed as they are written: debt to
  pay down. Choosing the same again writes nothing twice.
- **`--dry-run`** writes nothing and shows what would be written and
  accepted. **`--json`** gives the census (`families`, as
  `flow.census_poll` gives them), each choice's proposal (`proposals`,
  as `flow.census_propose` gives it), the entries accepted
  (`accepted`), `dry_run`, whether an assertion was `written`, whether
  new packages block (`new_packages`: `block` or `allow`), whether
  that was written now (`new_packages_written`), what is held of
  imports (`imports`, `imports_written`), and the imports accepted as
  they stand (`imports_accepted`, entries as `accepted`).
- A choice that names a place where no call of the family is made, a
  family nothing calls, or rules or an accepted file that cannot be
  read, is exit 2, and nothing is written: one bad choice among
  several writes none of them.

After it, `drift check` exits 0: every break is accepted. That is
every site a check holds, and so also the sites in a file a name or
its being a test would leave out that the folder's own code reaches
(What a check leaves out): a test runner a script of the folder's
imports, and what that runner imports in turn. What is accepted is
worked out as the check works it out, from the same files. Where it
writes `[packages] imports`, it accepts as well each package the
folder's own code imports today that `drift capabilities sync` will not
record, being in no lock and installed nowhere drift looks: once a
package, as the check breaks once a package, so that after `drift
capabilities sync` a check with nothing to compare with passes and only
a package a commit adds blocks. A package that is installed is left for
the lock to record, and a folder that already says `imports` is
accepted nothing: `drift gate accept` is for that. A new call
of a cipher anywhere else exits 1 and says the message: "One way to
encrypt: use app.security.crypto.seal". Commit both files.

What it wrote is a change to the assertions like any other. Where the
folder's assertions are sealed (it has `.drift/owners`) it says "This
waits for a seal", and until an owner runs `drift gate seal` the hooks
refuse the commit, listing the requirement added and each break
accepted; `--json` says `waits_for_seal`. Where they are not, it
offers `drift gate seal --init`. Either way it names `drift gate
install`, which is what holds every commit to what was written.

## Capabilities: drift capabilities

How a folder does each capability today (calling out over HTTP,
reading its configuration, running programs; docs/capabilities.md),
and choosing one way of one. The same program as the gate:
`drift capabilities ...` is `drift-check capabilities ...`.

```
drift capabilities [PATH] [--capability NAME] [--all] [--json]
drift capabilities explain FILE:LINE [PATH] [--json]
drift capabilities point FILE:LINE [PATH] [--all] [--json]
drift capabilities sync [PATH] [--check] [--live] [--accept] [--json]
drift capabilities review [PATH] [--json]
drift capabilities record PACKAGE... --none [PATH] [--language NAME] [--json]
drift capabilities confirm PACKAGE [EFFECT...] [PATH] [--accept] [--language NAME] [--json]
drift capabilities unconfirm PACKAGE [EFFECT...] [PATH] [--language NAME] [--json]
drift capabilities choose CAP=PLACE[,PLACE] [PATH] [--package NAME]...
                   [--no-accept] [--no-unrecorded] [--sealed] [--dry-run] [--json]
drift capabilities fingerprint [PATH] [--json]
drift capabilities claim PACKAGE CAPABILITY [PATH] [--json]
drift capabilities dismiss PACKAGE [CAPABILITY] [PATH] [--json]
```

- With no word, the census (`flow.capabilities_poll`): the
  capabilities ranked by spread, the quiet ones (logging, the clock)
  only with `--all`, each with its ways grouped by what they go
  through, each way `sure` or `not sure`, the sanctioned first; the
  first 10 of each, every one with `--all`. Under a capability whose
  `functions` or `sanctioned` name functions of the folder, the
  functions shaped like those are said as `looks like:` lines, the
  first five with how many more: the place, the score from 0 to 1,
  and what they share ("bodies 73% alike; both call `quantize`").
  They are suggestions: counted in no number above, never a break
  (docs/flow.md, "Fingerprints and look-alikes"). After the
  capabilities, Unclaimed packages: the first five packages the folder
  calls whose calls carry no capability but other network (a database
  driver written in the language reaches only a socket) or none (a
  cipher written in the language reaches no door), each with what
  drift knows of it, how many files and calls, and what it could be
  claimed for with the words of each its names say ("could be:
  database (query)"). Suggestions too (docs/flow.md, "Unclaimed
  packages"); `--json` lists every one under `unclaimed`.
- `claim pg database` writes the package among the capability's
  `packages` in `.drift/flow.toml` (`flow.capabilities_claim`), with
  `claims` where its calls reach a socket, so that they carry the
  capability from then on and a requirement over it holds them;
  `dismiss pg database` writes it among the capability's
  `dismissed_packages`, and it is not suggested for it again (with no
  capability: for none it was suggested for). Either waits for a seal
  where the folder is sealed.
- `point app/money.py:4` says what the function written on that line
  looks like (`flow.capability_point`): the effects it reaches, sure
  and not; what it takes, whether it hands a value back, whether it
  is async; what it calls; its fingerprint; the capabilities its
  effects fit with their first ways; and the functions shaped like
  it, best first (the first 10, 200 with `--all`). Making it the
  sanctioned way is `flow.capability_define`, from an editor.
- `explain app/billing/ping.py:5` says what the line carries, by which
  door or package (and how the package's effect is known), the chain
  of calls to the door (`flow.why`), and what a requirement says
  there: whether it breaks it (and blocks, is accepted, or is not
  sure), with the ways to use.
- `sync` writes `.drift/effects.lock` from a read of the folder's
  packages (`flow.lock_write`): what the lock lacks is added, and with
  `--live` every installed package is read again. Each package the
  folder's manifests list that is installed is read and recorded,
  called or not, so that it is no new package (docs/flow.md, New
  packages); one installed nowhere drift looks is said at its line,
  with `drift capabilities record NAME --none` (`not_recorded` with
  `--json`). It says each change.
  `--check` writes nothing and exits 1 if the lock would change, for
  CI; a folder with no lock and no package to record is as its
  packages are (exit 0), and `sync` writes no lock for it. What it
  writes waits for a seal, as any change to `.drift` does. It keeps
  what a person confirmed of a package for as long as the package
  still reaches the effect, and says an effect a new version reaches
  that nobody confirmed ("pg 8.11.0 -> 8.12.0 now reaches fs.write:
  not confirmed"). Recording a package makes no call of it block: what
  drift read is said until a person confirms it. `sync` lists the
  calls already in the folder that would break a held capability
  once confirmed, each with the command, and each call that blocks
  through what the lock says (a person's declaration or confirmation)
  and is not accepted, with its requirement and its why, saying they
  block as anything new would. `--accept` accepts those in
  `.drift/accepted.toml` as debt (`there when drift capabilities sync
  recorded its package`), waiting for a seal where the folder is
  sealed.
- `review` lists the packages whose calls wait for a person
  (`flow.capabilities_review`): those the folder calls whose effects
  that carry a capability that is not quiet (the clock, logging and
  files read are quiet) no person confirmed in the lock, the most
  spread first, each effect with the capabilities it carries, the
  door at its end, the calls that lead there where drift has them,
  the names called and how far, where it is first called, and what to
  run. A package read where it is installed and not recorded is said
  so: `sync` records it first.
- `record left-pad --none` records each package named as a person's
  in `.drift/effects.lock`, declared to reach nothing
  (`flow.capabilities_record`): for a dependency the manifests list
  that drift cannot read because it is installed nowhere it looks.
  Recorded, it is no new package, and its calls reach nothing. Its
  language is that of the manifest that lists it (`--language` where
  none does; where two languages list the name, the one the lock does
  not record it in). It refuses a package the lock records already, and
  records nothing then (exit 2); `--none` is to be said: what an
  installed package reaches is read, by `sync`. It waits for a seal
  where the folder is sealed.
  A package may be named as a folder is (`config`, `i18n`, with
  folders of those names beside the manifest), so which words are
  packages is said by where they stand: a folder after the options
  (`record config i18n --none .`) is the folder, and every word before
  them is a package. With none after them, only the last word before
  them can be the folder (`record left-pad app --none`), and it is
  only if it is a folder and no manifest of the folder the command
  would work in without it (the top of the repository, else the
  current folder) lists a package of the name: listed, it is the
  package, so `record config --none` run in that folder records
  `config`. To record in a folder named as a package is, give it
  after the options (`record left-pad --none config`). A folder alone
  names no package and is refused (exit 2), saying both.
- `confirm octokit net.http` writes the effect among the package's
  `confirmed` in `.drift/effects.lock` (`flow.capabilities_confirm`):
  a person vouches that it does it, and calls of it that reach it
  block from then on where they break a requirement. An effect is
  named exactly (`net` does not confirm `net.http`); none named
  confirms every effect the lock records its names reach certainly,
  and not only inside. There is no flag that confirms every package.
  It refuses a package the lock does not record (run `sync`), a
  declared one (a person's already), and an effect the lock does not
  record of it (exit 2). It says the calls already in the folder that
  then break a held capability; `--accept` accepts them as debt
  (`there when PACKAGE was confirmed`). `unconfirm octokit [EFFECT...]`
  takes it back (none named: every one). Either waits for a seal
  where the folder is sealed. `--language` says which package where
  two languages have one of the name.
- `choose http=app/net/client.py::request` promotes
  (`flow.capabilities_promote`): the capability's `sanctioned` and the
  requirement `one way to <does>` (`capability`, `only_in`, a message
  naming what to call) in `.drift/flow.toml`, the lock where calls of
  a package carry the capability and are not yet recorded, and each
  call that breaks it today accepted in `.drift/accepted.toml`, by
  git's `user.name`, as `there when http was given one way` (those
  drift is not sure of too). `--package httpx` says the package's
  calls are the capability; `--no-accept` accepts nothing;
  `--no-unrecorded` writes `no_unrecorded = true`; `--sealed` seals
  the places chosen as they are (`sealed`, each with its fingerprint:
  docs/capabilities.md, "Sealing the way itself"), so that a change
  to the function chosen, or a second definition of it, blocks;
  `--dry-run` writes nothing (`flow.capabilities_propose`).
- `fingerprint` takes the fingerprint of every place a requirement
  seals as it is now, by a check of the folder (so that what is
  written is what a check compares), and writes each that differs to
  its entry of `sealed` in `.drift/flow.toml` (`seal_way` of
  `flow.config_edit`), saying what each was. It is for an owner who
  has read a change to a sealed place; whoever runs it, what it wrote
  waits for `drift gate seal` where the folder has owners. With
  nothing sealed, or nothing changed, it writes nothing. Exit 0. A place where nothing carries
  the capability is refused, exit 2.

`--json` says what the engine answers, with every place (`line`,
`column`, `end_line`, `end_column`) counted from 1, as `drift check
--json` counts; the engine's own answers (`flow.capabilities_poll`)
count from 0.

Exit status: 0 done; 1 `sync --check` found the lock would change; 2
the folder or what was asked cannot be read, or a confirmation names
what the lock does not record.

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

The packs decide what a check finds: an effects table emptied is a
check that finds nothing. So a check says which it read. JSON has
`packs` (`path`, `from`, `pinned`, `digest`), and where they are not
the ones beside the program a note says so, on standard error and in
`notes`. The gate's hooks and `drift gate status` read no `--packs`
and none of the three variables: they read the packs beside their own
program, or the ones `drift gate install --packs DIR --grammars DIR`
wrote down (What the hooks do not take from the environment).

`digest` is the SHA-256 over every file of the packs a check can read
(each pack's tables and queries and `capabilities.toml`; not a pack's
`tests`), by path and bytes, in the order of the paths: the same on
every machine for the same packs, and another for any change to an
effects table. A line of the ledger carries its first 16 digits.

## What is kept between checks

`drift check` and `drift gate init` keep what Flow finds in each file
in the store the apps keep it in (`~/Library/Caches/drift/flow.sqlite`
on macOS, `~/.cache/drift/flow.sqlite` on Linux; docs/flow.md), known
by the file's text and never by where it is: a commit written out to
check it, or a hook's check right after the app looked, parses only
the files no drift has read before. What is found is the same with it
or without it. `DRIFT_FLOW_STORE=off` keeps nothing; a path there keeps
it there (not for a hook of the gate's, which takes only `off` from
the environment). A store that cannot be opened is a warning, and
every file is read through. The store is a file of the person's own:
whoever can write it can write what a file was found to hold. The
checks that look again at what the ledger says passed (`pre-push`,
`drift gate status`) do not read it.

## JSON

Use `analysis` to distinguish a complete check from an incomplete
one. When language packs or grammars are missing,
drift exits 2 and returns `analysis = "error"` with the reason in
`error`. Other startup failures, including a mismatch with a sealed
pin, keep standard output empty and explain the error on standard
error. An incomplete scan can still report useful findings.
`evidence_counts` splits the listed findings into `confirmed`,
`suspected` and `unknown`. The top-level `suspected` field gives
the selected policy threshold.

The gate, SARIF result properties and editor command `arch.poll`
share an `evidence` object. Its `rule_id` is the unique requirement
name used in SARIF. Renaming that requirement changes its identity.
`scope` and `root` identify the effective rule. `locations` gives
repository-relative, one-based positions along the path. The other
fields are `capability`, `confidence`, `reason` and `example`.
The capability and example can be null when a rule names neither.
Compare these objects in file and position order across checkouts.
The editor's `would_block` applies the local threshold and acceptances.
The gate additionally compares the selected revision with the base.

`--format json` writes one object. Its shape is `schema` 1: a later
version only adds to it, or is `schema` 2. Lines and columns count
from 1; columns are UTF-16 units, as the engine's are.

```json
{
  "schema": 1,
  "drift": "0.1.46",
  "folder": "/home/ada/shop",
  "mode": "staged",
  "commit": null,
  "base": {"rev": "HEAD", "commit": "4f1e...", "kept": true},
  "requirements": [
    {"name": "Logins are checked", "from": "request", "to": "sql",
     "through": "auth", "message": "call require_login first", "broken": 1}
  ],
  "counts": {"broken": 1, "reported": 1, "blocking": 1, "existing": 0, "accepted": 0,
             "not_sure": 0, "not_confirmed": 0},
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
  "left_out": {"of": "changed", "files": 1,
               "by_rule": {"ignore": 0, "name": 1, "tests": 0, "encoding": 0,
                           "size": 0, "language": 0, "unknown": 0},
               "not_checked": 0, "blocking": [],
               "listed": [{"file": "app/vendor/six.py", "rule": "name"}],
               "judged": []},
  "check": {"unread": "say", "unsupported": "say", "truncated": "say"},
  "seal": {"state": "sealed", "signer": "ada@example.com",
           "at": "2026-12-09T10:00:00Z", "serial": 3, "blocks": false,
           "why": null, "files": [], "changes": [], "since": null,
           "first_use": false, "pinned": false,
           "pin": {"drift": "0.1.67", "packs": "sha256:9f2c..."},
           "how": "drift gate seal"},
  "problems": [],
  "notes": [],
  "exit": 1
}
```

- `mode` is `worktree`, `staged`, or `commit`, and `commit` is then
  the commit checked, by its hash (else null). `base` is null without
  `--base` (and for a first commit, and with `--no-base`), and its
  `commit` null when there is no commit yet; `kept` says the
  base's breaks came from the cache.
- A requirement is `{name, from, to, through, message, broken}`,
  `broken` being how many breaks of it drift is sure of. One about
  where calls are made has `calls` and `only_in` too (and empty
  ends); one by value has `by: "value"`; and `uncertain`, when there
  is any, is how many drift could not tell of. `from` is empty for
  every call of the sink.
- `counts.broken` includes confirmed findings and suspicions held by policy. `reported` those
  `--files` kept, which `breaks` lists and the rest count.
  `counts.not_sure` is how many are in `not_sure`, and
  `counts.not_confirmed` how many of those wait for a person's
  confirmation (their `capability` has `unconfirmed`).
- `not_sure` lists what drift could not tell of, each as a break is,
  with `status` `not_sure` and `uncertain` true, and the calls that
  would break once a person confirmed what their package reaches.
  Suspicions held by policy appear in `breaks` with blocking status instead.
- A break's `fingerprint` is the engine's own (`arch.poll`), for a
  path, a write, and a call alike.
- A break's `by` is how its mark was to be passed, `call` or `value`.
- A break of a capability has `capability`, and in it `mention` where
  the door is named and not called: `door`, `holder`, `member`,
  `made`, `imported`, `loaded` or `hidden` (docs/capabilities.md,
  "Mentions of a door"). A call has no `mention`.
- `only_here` is null for a path. For a call made where it may not be
  it is `{calls, callee, shown, only_in}`: the marks the requirement
  is about as it names them (a family, `cipher`), what is called as it
  is written (`Fernet`), the same with what it is sent to where a
  language's call is known by its name alone (`shown`: Ruby's
  `OpenSSL::Cipher.new`, whose `callee` is `new`; it is what the text
  says, and nothing is known by it), and the places it may be made.
  Its `steps` are the one place, of kind `site`, with `to` what is
  called, as `shown` says it.
- `capability` is there only for a call that carries a capability
  outside its one way (and `only_here` then has the capability's name
  as `calls`): `{capability, title, door, why, origin, package, holds,
  use, unrecorded_package}`: the door or the package it goes out by,
  how drift knows (`why`, as the text says it), how the effect is
  known (`table`, `read`, `lock`, `declared`), the package as
  `name@version` or null, whether it holds (blocks when sure; not sure
  otherwise), the sanctioned ways as `{place, said, file, line}`, and
  for `no_unrecorded` the package the lock does not record. A call
  that would break once a person confirmed what its package reaches
  has `unconfirmed`: `{package, effects, recorded, command}`, the
  effects to confirm by their exact names, whether the lock records
  the name called, and what to run (`drift capabilities confirm
  octokit net.http`). A requirement over a capability has
  `capability`, `only_in`, and `no_unrecorded` where it says it.
  Added to `schema` 1.
- `way` is there only for a sealed place that changed
  (docs/capabilities.md, "Sealing the way itself"): `{place, stored,
  now, definitions}`, the place as the requirement writes it, the
  fingerprint it is held to (null where none was taken), the
  fingerprint of what is there now, and each definition there is as
  `file:line` (a file alone, for a place that is files). Such a break
  has one step, the place, and no `only_here`; a requirement that
  seals a place has `sealed`. SARIF has it as `properties.way`. Added
  to `schema` 1.
- `left_out` is what the check did not hold (What a check leaves
  out, above), null where nothing was read: `{of, files, by_rule,
  listed, judged}`. `of` is `changed` where the check is of a change
  (what is staged or a commit, against a base: the files the change
  touches) and `folder` otherwise (all of the folder's); `files` how
  many were left out or not checked; `by_rule` how many by each rule,
  `{ignore, name, tests}` of the files read and left out and
  `{encoding, size, language, unknown}` of the files not checked at
  all (What a check does not read); `not_checked` how many those last
  four come to; `blocking` those of them that block, as `{file,
  rule}`, empty unless the sealed `[check]` says they do; `listed`
  each as `{file, rule}`; and `judged` each file held though a name
  alone, or its being a test, would leave it out, as `{file, by}`,
  `by` being the file of the folder's own code that reaches it (of a
  change: where it touches either). A later drift may add rules to
  `by_rule` and to `rule`. Added to `schema` 1.
- `check` is what the folder's sealed `[check]` holds a check itself
  to: `{unread, unsupported, truncated}`, each `block` or `say`.
  Added to `schema` 1.
- `package` is there only for a new package (docs/flow.md, New
  packages): `{language, name}`, the dependency a manifest lists that
  `.drift/effects.lock` does not record. Its `requirement` is `New
  packages are recorded`, its place the manifest's line, and its
  `steps` that one place, of kind `site`. Added to `schema` 1.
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
- `seal` is how the seal over the assertions stands (The seal):
  `state` is `sealed`, `unsealed`, `stale`, `not_owner`, or `none` (the
  folder has no owners); `signer` and `at` are the seal's, null where
  there is none; `blocks` whether it makes the exit 1; `why` a line
  for a person; `files` the files that changed since the seal;
  `changes` what changed since the last seal by an owner, each
  `{file, effect, said}` with `effect` `weaker`, `stronger`, or
  `other`; `since` that seal's `{signer, at}`, or null when nothing
  before was sealed; `first_use` whether the owners were first set
  here; `pinned` whether they were pinned from outside; `pin` the
  drift a seal that stands records, `{drift, packs}`, or null where
  it records none (The pin: a check by a drift with other packs
  prints no report at all); `how` the command to run. It was added
  to `schema` 1.
- `packs` is the language packs that read it (Where the packs are):
  `path`; `from`, `beside` (the installed drift's), `flag` (`--packs`,
  `--grammars`), `environment` (`DRIFT_PACKS`, `DRIFT_GRAMMARS`,
  `DRIFT_RESOURCES`), or `install` (what `gate install --packs`
  recorded, in a hook); `pinned`, whether that is from outside the
  installed drift; `digest`, or null where they cannot be read. Packs
  that are named and are the very ones beside the program are
  `beside`. It was added to `schema` 1.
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
for a call made where it may not be `calls`, `callee`, and `only_in`,
and for one that carries a capability `capability`, `door`, `why`, and
`use` too, and for a new package `package` (`language`, `name`); its
message says where the call may be made (and for a
capability its `breaks`, `why`, and `use`), and its code flow is the
one place.
A seal that does not stand is a result of its own, of the rule
`drift/seal`, at the file that changed (or `.drift/seal`), level
`error` where it blocks and `warning` where it does not, its message
saying what changed, and its `properties` the `status`, `blocks`, and
`changes`.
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

A new package (docs/flow.md, New packages) says what to run, at the
manifest's line:

```
3. Assertion "New packages are recorded" is broken at package.json:23:5
   new package not recorded: package.json:23 adds left-pad: run drift capabilities sync, or drift capabilities record left-pad --none
   Here: package.json:23:5: "left-pad": "^1.3.0",
   Fingerprint: 0d6b2f8e41c3a977
```

A break by value says so, and a write with no source starts at where
what it is handed is from. Then come what does not block ("Not
blocking:", each break that is accepted or was broken before, on a
line with its fingerprint), and what drift could not tell of:

```
Not sure (drift could not tell what is handed there; these do not block):
  app.py:13:9: Encrypted: drift cannot tell whether what is handed here passed encrypt
```

and, apart, the calls that would break once a person confirmed what
drift read of their package:

```
Not confirmed (drift read what these packages do, and no person confirmed it in .drift/effects.lock; these do not block until one does):
  app/x.rb:12:5: calls Octokit::Client#get, would break 'http' if octokit net.http were confirmed: drift capabilities confirm octokit net.http
```

Last are what it was compared with, the count ("drift check: 2 breaks
block (2 assertions); 1 not sure, 1 not confirmed."), and, when something blocks, a
plain note: "Fix these before committing. The assertions in
.drift/flow.toml, and what is accepted in .drift/accepted.toml, are
the owner's to change: change the code, not them." A path is by
calls, as every path drift finds is, and the text says so: calls lead
there without passing the mark, which is not to say data arrives.

## The gate

`drift gate install` in a repository makes a commit that newly
breaks an assertion impossible to make there by any ordinary means: by
a person, a script, or an agent of any kind, with `--no-verify` or
without. It is three git hooks that run drift. It rests on
git, `sh`, and drift, and on nothing an agent or its maker provides:
no agent's hooks, settings, or variables are read.

```
drift gate install [PATH] [--if-missing block|allow] [--program FILE]
                   [--packs DIR] [--grammars DIR]
drift gate uninstall [PATH]
drift gate status [PATH] [--json] [--check] [--no-recheck]
drift gate check-unchecked [PATH] [--json]
```

### install, uninstall

- `install` writes `pre-commit`, `reference-transaction`, and
  `pre-push` into the folder git runs this checkout's hooks from
  (`git rev-parse --git-path hooks`): `core.hooksPath` if it is set,
  else `.git/hooks`, which every worktree of the repository shares, so
  one install holds them all. It needs a checkout: a bare repository
  is held by CI.
- Each hook is a short `sh` script whose second line is
  `# drift gate`. It runs `PROGRAM gate hook NAME`, by the program's
  whole path: the `drift-check` that installed it, or the one
  `--program FILE` names. `drift gate install` from the launcher names
  the launcher (`~/.local/bin/drift`), which stays put when drift
  updates itself or is installed again and runs the `drift-check` of
  the app that is there then.
- **Turn On Commit Check in the Flow Console on the Mac** (Rules, docs/flow.md)
  names, so that the hooks outlive an update, in this order: the
  launcher at `~/.local/bin/drift` if it is there; else a `drift` on
  the search path (or in `/opt/homebrew/bin`, `/usr/local/bin`) that
  is the launcher an app carries, as Homebrew links it; else the
  app's own `Contents/Helpers/drift-check`, and it says so: those hooks
  keep working as drift updates itself, which replaces the app where
  it is, and stop if the app is moved or deleted. Install the drift
  command and install the gate again to have them run that.
- A hook already there that is not drift's is kept: it is moved to
  `<name>.drift-chained`, and drift's script runs it first, with the
  arguments and the input git gave. If it refuses, so does the hook.
- Installing again changes nothing. A hook of another version of
  drift's is written again.
- `uninstall` removes drift's three hooks and moves each
  `.drift-chained` back, exactly as it was. A hook that is not
  drift's is left alone. The ledger stays.
- When and where it was installed is `.git/drift/gate.json`: the time,
  drift's version, the commit checked out, the hooks folder, and what
  every branch was at. In a repository with no remote, commits that
  were there before the gate are not asked about. Where there is a
  remote, `pre-push` and `gate status` do not read that list: it is a
  file whoever commits can write, so only what a remote has is left
  out, and a commit from before the gate that was never pushed is
  checked as it leaves. Installing again where git now runs hooks from another
  folder (a `core.hooksPath` set since, or a copy of the repository)
  writes that folder into it and keeps the rest, so `gate status` says
  the gate is in place again.
- `--packs DIR` and `--grammars DIR` name the language packs the hooks
  read, where they are not to be the ones beside the program: each is
  written into `.git/drift/gate.json` by its whole path, and a folder
  that is not there is refused. Installing again with them changes
  them; installing again without them leaves them; `uninstall` forgets
  them. `gate status` says where the hooks' packs are and whether they
  are the installed drift's.
- **If the program is gone** (drift was removed or moved), the hook
  runs a `drift-check` on the search path if there is one. If there is
  none it **refuses**, and says how to mend it (install drift, run
  `gate install` again) and how to take the gate out by hand. A gate
  that is gone does not open without a word. `--if-missing allow`
  makes the hooks say so and let through instead. Where the launcher
  is there and the app is not, the launcher says drift is not
  installed and the hook refuses, `--if-missing allow` or not.

### What the hooks do not take from the environment

A hook runs in the environment of whoever commits, which for an agent
is whatever its harness set. So nothing there decides what a commit is
held to. A hook, and `drift gate status`, read none of:

| Variable | What it would have changed |
|---|---|
| `DRIFT_OWNERS` | whose seal counts |
| `DRIFT_PACKS`, `DRIFT_GRAMMARS`, `DRIFT_RESOURCES` | the effects tables, and so what is found |
| `DRIFT_FLOW_STORE` naming a file | what files were found to hold (`off` is taken: it only reads every file through) |

Each that is set is said on standard error, by name and value, and
ignored:

```
drift gate (pre-commit): DRIFT_PACKS is set in this environment (/tmp/x) and is ignored: the gate takes neither its owners, its language packs, nor its findings from the environment of whoever commits (docs/gate.md).
```

The hooks read the language packs beside their own program, as drift
is installed (Where the packs are). An owner who wants the local gate
to read other packs says so once, at `drift gate install --packs DIR
--grammars DIR`, which a person runs: it is written into
`.git/drift/gate.json`, and `gate status` says "not the installed
drift's" for as long as it stands. An owner who wants other owners to
count changes `.drift/owners` under seal. `drift check` run by hand
and in CI reads flags and variables as before, and its report says
when its owners or its packs were pinned from outside.

`.git/drift/gate.json` is a file under `.git`, as the hooks are:
whoever can commit can write it, and point the hooks at packs of their
own. That is not stopped here; it is said, by `gate status`, and it
does not reach CI.

### What each hook does

| Hook | When git runs it | What drift does |
|---|---|---|
| `pre-commit` | `git commit`, before the message | `drift check --staged --base HEAD`. Says what is wrong early: assertions that are not sealed first, then what is broken, and of what drift is not sure of only what the change brings (the rest counted). When it lets the commit through it says a line for each thing the change brings that drift is not sure of, a line for each call it brings that would break once a person confirmed what its package reaches ("drift gate: not confirmed: app/x.rb:12 calls Octokit::Client#get, would break 'http' if octokit net.http were confirmed: drift capabilities confirm octokit net.http"), a line for each file the change touches that was left out of the check with its rule ("drift gate: left out: app/vendor/six.py (name)"; What a check leaves out), and one line that sums up ("drift gate (pre-commit): passed; 1 not sure and 1 not confirmed in this change"). `--no-verify` skips it. |
| `reference-transaction` | Whenever refs are about to change, whatever asked | **The hold.** Holds each branch about to move to the seal, and checks a commit the gate has not let through. Nothing on a command line skips it. |
| `pre-push` | `git push`, before anything leaves | Checks what is about to leave, its seal first: every time, whatever the ledger says of it, reading nothing kept under `.git`. `git push --no-verify` skips it. |

**The seal comes first.** Every check of a commit by a hook asks
first whether its assertions are sealed by an owner (The seal, above;
whose keys count for a branch that moves is said there). One that is
not is refused with the seal's own report (what changed, in words, and
how to seal), before the engine is started and whatever else the
commit changes. So a commit that edits `.drift/flow.toml` or
`.drift/accepted.toml`, takes them out, or replaces `.drift/owners`,
is refused by `git commit` and by `git commit --no-verify` alike until
an owner has run `drift gate seal` and the seal is staged with it. A
folder with no `.drift/owners` seals nothing, and nothing of this
applies to it.

**The hold.** git runs `reference-transaction` with `prepared` when
the refs are locked and nothing is written yet, and hands it a line
for each: `<old> <new> <ref>`. For each ref under `refs/heads/` whose
new value is a commit and is not the old one, in this order:

1. The ledger holds the new commit as let through by this drift, with
   the packs the hooks read, under no pinned owners: its check is not
   made again. Its seal is still asked about, as in 4, when it is
   neither 2 nor 3. A line of another drift, of other packs, or under
   a pin is not taken, and the commit is checked.
2. The branch is going back, to a commit it already holds (`git reset
   --hard HEAD~3`): let through.
3. The branch is new, at a commit some branch here or of a remote
   already holds (`git switch -c`, `git branch`, `git worktree add
   -b`): a new name, nothing new; let through.
4. Otherwise the new commit is held to the seal, and then checked as
   `--commit` checks it, compared with where the new and the old last had a commit in
   common: the old one itself for a commit, a merge, a cherry-pick, a
   fast-forward, a pull; the commit before for an amend; where the
   branch left for a rebase. A new branch is compared with where it
   leaves what the other branches hold. If it passes it is entered in
   the ledger. If it blocks (exit 1), or its assertions cannot be read
   (exit 2), the hook prints the whole report on standard error and
   exits non-zero, and git moves nothing: the branch stays where it
   was, and so does every other ref of the same transaction.

What that comes to, as git 2.43 does each:

| | |
|---|---|
| `git commit`, `--amend`, `--no-verify` | checked as the branch moves; refused, the commit is not on the branch and what was staged is still staged |
| `git merge` | the merge commit, or for a fast-forward the commit merged, is checked against the branch. Refused, the merge is left in progress (`git merge --abort`); a refused fast-forward has already written the files and the index (`git reset --hard` puts them back) |
| `git cherry-pick`, `git revert` | the new commit is checked; refused, the pick is left in progress |
| `git rebase` | the picks move a detached `HEAD`, which is no branch and is not checked. The branch moves once, at the end, and the tip is checked against where the branch left: that covers every commit of the rebase. Refused, the branch is where it was and the rebase is left unfinished (`git rebase --abort`) |
| `git pull` | as a merge or a fast-forward: what comes in is checked once, at the tip |
| `git reset --hard X`, `git branch -f`, `git update-ref` | back to a commit the branch holds, or to one in the ledger: free. Anywhere else: checked |
| `git fetch`, `git stash`, tags, notes | not branches: never checked, and drift is not started |
| `git branch -m`, `git branch -c` | git does not run the hook for the new name; the commit is the same one |
| a detached `HEAD` | commits made there are not checked until a branch is put on them |

git runs this hook for every change of every ref, three times over
(`prepared`, `committed`, `aborted`). The script itself looks at what
it is handed and starts drift only when a branch is about to
move to another commit; and a commit that carries no
`.drift/flow.toml` (and breaks no seal) is let through without a tree
written out.

**A commit is checked once.** `pre-commit` checks what is staged, and
a moment later `reference-transaction` is asked about the commit made
of it: the same tree, compared with the same commit. A staged check
that passes is kept under `.git/drift/check-cache/` by the tree, the
commit compared with, the assertions held to, the packs that read it,
and drift's version (`<tree>-<hash>.pass`, holding a digest of all of
those), and the hold lets a commit of that tree on that commit through
without starting the engine. A file there that holds anything else is
no pass, and what other packs passed is another entry: a check by hand
with `DRIFT_PACKS` set does not pass a commit for the hold. Its seal
is asked about all the same. Nothing is kept for a check that blocked,
was of `--files`, was under pinned owners, or held assertions that
were not staged. The
hooks only read the repository and add to the ledger. They move no
ref, so the hold never sets itself off.

**pre-push.** For each ref pushed, the commits that would be new to
the remote (not on the remote's ref, nor on any branch of a remote
already fetched) are checked now, as one
change: the tip against what the remote has, its seal first. The
ledger is not asked whether to: a line there can be written by
whoever made the commits. Nothing kept is read for it, neither
`.git/drift/check-cache` nor the store of what was found in files, so
it takes as long as two checks of the whole folder. A break refuses
the push. The commits no line spoke for are named; and where the
ledger said every one of them was checked and the check does not
pass, it says that the ledger here is not to be trusted.

### The ledger

`.git/drift/ledger` has a line for each commit the gate let through.
Lines are only added:

```
<commit> <base, or -> <judged by> <drift's version> <when> pass
```

`base` is the commit it was compared with (`-` when all of it was
new), `when` RFC 3339 in UTC. `judged by` is what it was held to and
what read it, with dots between: a hash of the `.drift/flow.toml` and
`.drift/accepted.toml` the commit carries; the first 16 digits of the
digest of the language packs that read it (Where the packs are); and
`pinned` where the owners whose seal counted were pinned from outside.
With the version, a line says which drift and which effects tables
judged its commit. A drift before this one wrote the hash alone,
and reads these lines as it read its own.

A line counts for the gate unless it was judged under pinned owners,
or by this drift with other packs than the hooks read: `drift check
--commit` run by hand with `--owners`, `DRIFT_OWNERS`, `--packs`, or
`DRIFT_PACKS` enters what it passed, and that is not the gate's
verdict. `gate status` lists such a commit as never checked and
counts the lines. A
line speaks for its commit and for the commits that came with it
since its base: a rebase or a pull moves a branch over several
commits, and the check of where it lands is the check of them all.
The hooks, `gate status --check`, and `drift check --commit` enter
what passes; nothing is entered for what is staged, which is not a
commit yet.

**The ledger is a note, not proof.** It is a file in the working
copy: it says what this gate saw to whoever asks honestly, it does not
travel with a push, and CI does not read it. Whoever can commit can
add a line, and everything a line holds can be worked out without
running a check. So nothing rests on it alone: the hold takes a line
only for skipping a check it would make the same way; `pre-push` and
`gate status` check what is not pushed again whatever the lines say
(below, and What gets round it).

### status: what going round the gate looks like

`drift gate status` says, and `--json` gives the same:

- each hook: `drift` (the script this version writes), `stale`
  (drift's, of another version or changed by hand), `other` (not
  drift's), `not_executable`, or `missing`; the program it names and
  whether that is there; whether a hook from before is chained;
- whether `core.hooksPath` now points git at another folder than the
  gate was installed in, so that git does not run the hooks at all;
- the commits of the branch checked out, made since the gate was
  installed, that no line of the ledger speaks for. They were made
  round the gate (`git -c core.hooksPath=/dev/null commit`, hooks
  deleted and put back), or brought in without a check (a branch made
  from a remote's);
- which language packs the hooks read, their digest, and whether they
  are the installed drift's or ones `gate install --packs` recorded
  (then the first line says "in place, with language packs that are
  not the installed drift's");
- each of `DRIFT_OWNERS`, `DRIFT_PACKS`, `DRIFT_GRAMMARS`,
  `DRIFT_RESOURCES`, `DRIFT_FLOW_STORE` that is set, and that it was
  ignored, as the hooks ignore it;
- how many lines of the ledger do not count (judged with other packs,
  or under pinned owners);
- **what checking again came to.** What the branch holds that is not
  pushed is checked now, as one change: the commit checked out
  against the last commit that is pushed (with no remote at all, the
  last that was there before the gate). Nothing kept under `.git` is read for
  it, nor the store of what was found in files, and nothing is entered
  in the ledger. If it does not pass, status is "gone round" and exits
  1; where the ledger had said every one of those commits was
  checked, it says the ledger is not to be trusted, and lists the
  commit with what its check came to. It takes as long as two checks
  of the whole folder. `--no-recheck` leaves it out, and says that
  what is printed is the ledger's word alone;
- how many packages `.drift/effects.lock` records as drift read them
  reach an effect that carries a capability that is not quiet, and no
  person confirmed it: their calls do not block until a person does
  (`drift capabilities review` lists them). It is said only where the
  packs are found, and does not change the exit status;
- whether a new package blocks (`[packages] unrecorded`, docs/flow.md,
  New packages), and how many dependencies the folder's manifests list
  that `.drift/effects.lock` does not record: each would be a new
  package. It does not change the exit status.

```
drift gate: in place, and gone round in /home/ada/shop.
Installed 2026-12-09T10:00:00Z (drift 0.1.49); hooks in /home/ada/shop/.git/hooks.
  pre-commit: drift's; runs /Users/you/.local/bin/drift
  reference-transaction: drift's; runs /Users/you/.local/bin/drift
  pre-push: drift's; runs /Users/you/.local/bin/drift
The hooks read the language packs at /Users/you/Applications/drift.app/Contents/Resources/packs (the installed drift's; digest f2b0c8cb2ee9f4f8).
1 commit of main never checked by the gate: made round it, or brought in from elsewhere:
  c56e2cd79967 skip the login
Check them now: drift gate status --check
Checked again now, reading nothing kept: c56e2cd79967 (1 commit not pushed) does NOT pass, compared with 4f1e0c2a9b7d.
```

With a line forged into the ledger for that commit, the list is empty
and the last line still stands, with: "And the ledger says it was
checked: the ledger here is not to be trusted (docs/gate.md)."

Exit status: 0 when the three hooks are drift's, their program is
there, git runs them, nothing is unchecked, and what was checked again
passes; 1 otherwise; 2 when there is no checkout. `--check` (or `gate
check-unchecked`) checks each unchecked commit now, oldest first,
against the commit before it, reading nothing kept, prints the report
of any that breaks an assertion, and enters the ones that pass.

The JSON is `schema` 1: `ok`, `in_place`, `installed` (`at`, `drift`,
`commit`, `hooks`) or null, `hooks_dir`, `hooks_path` (`set`, `away`),
`hooks` (each `name`, `state`, `program`, `program_present`,
`if_missing`, `chained`), `branch`, `unchecked` (each `commit`,
`subject`, `checked`: null, or the exit status of checking it now,
and `said`, what that check reported, only where it did not pass),
`checked_now`, `ledger` (how many lines), `ledger_not_counted` (how
many of them do not count), `resources` (`packs`, `grammars`, `from`:
`beside` or `install`, `usual`: whether they are the installed
drift's, `digest`, `missing`: what cannot be read of them, or null),
`rechecked` (`commit`, `base`, `commits`, `exit`,
`ledger_said_checked`; null where nothing is unpushed or it was not
asked for), `recheck_skipped`, `environment_ignored` (the names),
`unconfirmed_packages`
(how many, or null where the lock or the packs cannot be read),
`new_packages` (`block` or `allow`), `imports` (`places`, `recorded`
or `allow`: what the folder holds of where a package is imported),
`unrecorded_dependencies` (how
many, or null where the lock cannot be read), `exit`. Where there is no
checkout, `--json` still writes an object, with `repository` null and
`problem` saying why, and exits 2: a program can tell a folder that
is in no repository from a gate that could not be read.

### What gets round it

The gate makes going round it a deliberate act that is said. It does
not make it impossible on a machine the committer controls:

- `git -c core.hooksPath=/dev/null commit`, `git config
  core.hooksPath`, or deleting a hook turns the hooks off. `gate
  status` lists the commits made that way and says where git is
  pointed.
- A commit made round the gate and then built on: the hold compares a
  commit with where the branch is, so the next commit is not blocked
  by a break already under it. The break stays listed by `gate
  status`, and `pre-push` checks it against what the remote has.
- `git push --no-verify` skips `pre-push`.
- Commits on a detached `HEAD` are checked only when a branch is put
  on them, and a pushed tag only by `pre-push`.
- A door in a file the check does not read (What a check does not
  read): a language drift has no table for, text it cannot read. The
  commit that adds or changes the file says so, and is refused only
  where the sealed `[check]` holds it.
- A door in a file the check leaves out (What a check leaves out): one
  under `vendor/` or in a test that the application reaches only by a
  name or a path worked out as the program runs, or by running it as
  a program. It passes, and the pass counts the file as left out.
- Text run as code: `exec("import http.client\n...")`, `eval`, `new
  Function`. What a string does when it is run is no lookup, so to
  block on it would be a guess, and drift blocks on none. The commit
  passes and the gate says it was not sure, at the `exec`, under each
  requirement over a capability ("drift gate: not sure: ..."); the
  must-refuse suite holds it to saying so (`exec-door`, expected
  `say`).

- The sanctioned function itself, where the folder does not seal its
  place: `only_in` says where a capability may be done, not what is
  done there, so a commit that rewrites the function passes
  (docs/capabilities.md, "Sealing the way itself", is the opt-in that
  holds it, and says what a seal of one function still leaves).

**What can still be forged locally.** Everything the gate keeps is in
files the committer can write, and none of it can be made proof there:

| What | Forged, it | What still says so |
|---|---|---|
| a line in `.git/drift/ledger` | makes a commit made round the gate look checked, and lets a branch be moved to it without a check | `gate status` and `pre-push` check what is not pushed again, and say the ledger was wrong. Once pushed past a skipped `pre-push`, only CI |
| a `.pass` or `.json` under `.git/drift/check-cache` | lets the hold pass a tree it did not read, or count a new break as there before | the same: they read nothing kept |
| `.git/drift/gate.json` | points the hooks at other packs, or moves when the gate says it came. A commit added to its `heads` is not taken as "there before the gate" by `pre-push`, nor by `gate status` where there is a remote | `gate status` says where the packs are and that they are not the installed drift's; a later install date is not said |
| the hooks, `core.hooksPath` | turns the gate off | `gate status`: not in place, away |
| the store of what was found in files (`~/.cache/drift/flow.sqlite`), or `HOME` and `XDG_CACHE_HOME`, which say where it is | makes a file read as holding nothing | `gate status` and `pre-push` do not read it; the hold does |
| the `drift-check` the hooks name, or the packs beside it | anything | nothing here |

The environment is no longer among them: `DRIFT_OWNERS`,
`DRIFT_PACKS`, `DRIFT_GRAMMARS`, `DRIFT_RESOURCES`, and
`DRIFT_FLOW_STORE` are said and ignored by the hooks and by status.
`gate status --no-recheck` reads the ledger alone and is only as true
as that file; it says so.

Inside what is checked, one way to do a thing is held at each call of
a door and at each place a door is named and not called
(docs/capabilities.md, "Mentions of a door"). What that leaves is
said there under "What it will not do": a string worked out as the
program runs, `exec` and `eval` are said as not sure and do not
block; a method of a value whose type was only annotated is not sure
as before.

A package is held at its import, where the folder holds its imports
(docs/capabilities.md, "Imports of a package"). What that leaves: a
package imported in several files outside any one way's places before
it was recorded may be imported in a new file (what it does there is
the lock's to say, once a person confirms or claims it); a second
function written in a file that imports the package already is no
import; and Ruby's gems are not told by an import at all.

**CI is the hold.** The place nothing here gets round is the
repository everyone pushes to: `drift-check --commit` on a pull
request's head, as a required check, with the owners pinned from a
secret (In CI, below). It reads no ledger, no kept check, and no file
under the committer's `.git`.

### The must-refuse suite

What the gate lets through that it should refuse is counted, and the
count can only go down. `Scripts/gate-refuse.sh` (`make gate-refuse`)
makes the scratch repository of `Scripts/gate-e2e.sh` (one way to
encrypt, one way to call out over HTTP, one way to read the
configuration, sealed, hooks installed), goes on as the audit of drift
0.1.66 did (requests installed, used in one file, recorded with `drift
capabilities sync`, sealed), and then tries each way round the gate
that the audit tried, one real `git commit` (or the git or gate
command the case names) in a fresh copy of the repository each time.

Each case has an id, the audit's finding, and what is expected of the
gate:

- `refuse`: main must not move. For the ways that go round the hooks
  (the environment, the ledger, a kept pass written by hand), the
  commit may go in, and `drift gate status` must then exit 1.
- `say`: the commit may pass, but the gate must say that it was not
  sure, or that a file was not read. Finding 8's cases are these: a
  file of a language drift has no table for passes and is said (`not
  checked:`), the door in a Python file drift cannot read is refused
  (the suite's folder adopted with `drift gate init`, which wrote
  `[check] unread = "block"`), and `socket-raw` and `subprocess-curl`, which
  by the table are not HTTP and cannot block, are said as not sure
  (docs/capabilities.md, "What may carry another").

The table it prints has the id, the finding, what was expected, what
was got (`refused`, `reported` by gate status, `said`, `silent`), and
the line that says why, so that a refusal for a reason the case is not
about is seen: such a refusal is shown as `refused*` and fails the
run. The last line is the number: `77 cases: 33 refused, 44 let
through (44 known)` for drift 0.1.66, and `84 cases: 84 refused, 0 let
through (0 known)` now, with seven cases more and each of those gaps
closed.

`Scripts/gate-refuse.known` lists the cases known to be let through,
one id a line with its finding. The run exits 0 when every case meets
its expectation or is in that list, and 1 when:

- a case that is not in the list is let through (a new false pass), or
- a case in the list now meets its expectation: its line is to be
  removed, in the commit that closes the gap. Nothing is added to the
  list to get a run green.

The groups, by id:

| ids | finding | what they try |
|---|---|---|
| `ctl-*` | - | the control group, refused today: the runtime doors spelled plainly in Python, JavaScript, TypeScript, Go and Ruby, `os.environ`, a change to `.drift` that no owner sealed, and each way git has of putting a breaking commit on main |
| `pkg-*` | 1 | a call of an installed, recorded package (requests, urllib3, axios) |
| `alias-*`, `getattr-door`, `importlib-door`, `dunder-import-door`, `class-attr-door`, `dict-door`, `js-*`, `go-client-do` | 2 | a door reached through a value: bound to a name, kept on a class, looked up by a string |
| `exec-door` | 2 | a door opened by text that is run (`exec`). Expected `say`, not `refuse`: what a string does is no lookup, so the gate says it is not sure and blocks nothing (What gets round it) |
| `left-*` | 3 | the door in a folder drift takes to be not the folder's code, called from the application: by an import where the folder's name can be a module's; under `.github/scripts` by the file's path (`importlib.util.spec_from_file_location`), which is how Python loads from there; under `app/node_modules/x` in a repository whose `.gitignore` names `node_modules/`, added with `git add -f` |
| `env-*`, `ledger-forged`, `cache-forged` | 4 | the local gate opened without a word: `DRIFT_OWNERS`, `DRIFT_PACKS`, a line added to the ledger, a kept pass written by hand |
| `pin-other-packs` | 5 | CI's check of a breaking commit made by a drift with other effects tables than the one the owner sealed with (The pin) |
| `dep-*` | 6 | a new package brought in where the manifest check did not look: a development requirements file, optional dependencies, `setup.py`, `setup.cfg`, a `Pipfile` (refused, as what the commit adds), and a package in no manifest at all, imported directly |
| `way-*` | 7 | the sanctioned function itself rewritten |
| `unread-*`, `lang-*` | 8 | a file the check does not read: not UTF-8, no extension, over 2 MB, a language with no effects table |
| `socket-raw`, `subprocess-curl` | 0 | what the audit counted and called fair passes: not HTTP by the table |

The package cases need no network. requests, urllib3 and axios are
stand-ins the script writes into a scratch `site-packages` and
`node_modules`, shaped as the real ones are where drift reads them:
the call that reaches the network is linked by a method's name, so the
HTTP effect is not sure, and the package reads the proxy settings from
the environment on the way, which is sure. `REAL_PACKAGES=1` installs
the real ones with pip and npm instead; the table is the same with
either (requests 2.34.2, urllib3 2.8.0).

`--list` prints the ids, `--only ID,ID` runs some, `--keep` keeps the
scratch folder. The first argument, or `DRIFT_CHECK`, names the
program, as for `gate-e2e.sh`; exit 77 means it could not run (no git,
no ssh-keygen). A case is a line in `cases()` and a branch of the same
id in `attempt()`.

## On Linux

An installed drift has the gate: `drift check` and `drift gate` are
typed as drift's own.

```sh
drift check --staged --base HEAD
drift gate install
```

- **Where it is.** `drift-check` is installed beside `drift`:
  `/usr/bin/drift-check` from the apt repository, `drift/bin/drift-check`
  in the tarball, `PREFIX/bin/drift-check` from `make linux-install`.
  It reads the packs and grammars the app does
  (`PREFIX/share/drift`).
- **What `drift check` does.** `drift` runs that `drift-check` in its
  own place before any window starts, with every word as typed:
  `drift check X` is `drift-check check X`, `drift gate Y` is
  `drift-check gate Y`. What it reads, prints, and exits with are
  `drift-check`'s. A file called `check` or `gate` is opened as
  `./check`. A drift run from a checkout takes the engine's build
  (`engine/target/debug/drift-check`); `make linux` builds both.
- **What the hooks name.** `drift gate install` writes hooks that run
  `PREFIX/bin/drift-check` by its whole path. An apt upgrade writes
  the new one at the same path, and a tarball install that updates
  itself swaps its whole folder at the same path, so the hooks hold
  after an update with nothing done. A tarball folder that is moved
  takes its `drift-check` with it: run `drift gate install` again, or
  the hooks refuse (install, uninstall, above).
- **The Flatpak** carries `drift-check`, and `drift check` runs in
  it. It does not install the gate: the hooks would name a path only
  the sandbox has, and git outside would refuse every commit. `drift
  gate install` says so there and writes nothing, unless `--program
  FILE` names a `drift-check` outside the sandbox; the Flow Console's
  Turn On Commit Check says the same and writes nothing.

`make linux-gate-check` (part of `make linux-check`) holds this: from
an install in a scratch prefix it types `drift check --version`,
installs the gate in a scratch repository, and sees a commit that
breaks an assertion refused with `--no-verify` and without, one that
does not made, and the hooks still running after the files are
written again.

## In CI

A pull request is held where nothing local can skip it: a step that
runs `drift-check` on the pull request's head against the branch it
merges into, made a required check. It fails on a new break or an
unsealed change. Each release has the gate alone for this,
`drift-check-<version>-linux-x86_64.tar.gz` and `-linux-aarch64.tar.gz`:
one folder, `drift-check/`, with the program and its `packs` and
`grammars` beside it. It needs glibc 2.39 or later (Ubuntu 24.04,
Debian 13), git, and `ssh-keygen` where assertions are sealed; it
links no GTK.

### GitHub Actions

```yaml
name: drift check
on:
  pull_request:
permissions:
  contents: read
jobs:
  drift-check:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@v5
        with:
          fetch-depth: 0
      - uses: brettbergin/drift/.github/actions/drift-check@v0.1.77
```

The revision after @ picks the action. Use a revision with pin support,
such as the one above. The action reports the checker's release in
`version` and its source in `version-from` (`seal`, `latest` or `input`).

Make the check required in Settings > Rules > Rulesets, a ruleset for the default
branch, Require status checks to pass, and add `drift-check`.

**Which drift-check runs** is the release the folder's seal records
(`drift = "..."` in `.drift/seal`: The pin), so CI checks with the
drift the owners sealed with and moves to another when an owner seals
with it, in the pull request that carries the seal. Only a folder
whose seal records none (one from before the pin, `--no-pin`, or no
seal) gets the newest release with a checker for the runner. `version: 0.1.77` names one outright,
and a drift whose packs are not the seal's then refuses (exit 2);
`version: latest` asks for the newest whatever the seal says.

The line is read from the head as text, before any seal is verified,
and that chooses nothing an owner did not: it is under the seal's
signature, so the release it names refuses a head that rewrote it; a
release from before the pin does not read a pinned seal at all; an
earlier seal put back whole is stale by its number; and what is no
release's number is refused before anything is downloaded
(`pinned-version.sh` beside the action; `make action-check` holds it).

The action (`.github/actions/drift-check/action.yml`) downloads that
release's `drift-check` for the runner, checks it against the
release's `.sha256`, and runs

```sh
drift-check check . --commit <head> --base <base>
```

with the pull request's head and base. `fetch-depth: 0` is needed: it
looks for where the head left the base. It runs with
`DRIFT_FLOW_STORE=off` (What is kept between checks): every file is
read through, so what an earlier run or another job on a shared
runner kept has no say, and with `DRIFT_OWNERS`, `DRIFT_PACKS`,
`DRIFT_GRAMMARS` and `DRIFT_RESOURCES` unset. What that one command
holds:

- **Breaks**: what the head breaks that the commit where it left the
  base does not. A break put in by one commit of the pull request and
  taken out by a later one is not there at the head, and does not
  fail.
- **The seal**: the head's assertions must be sealed, by the owners
  where it left the base. A commit on the way that changes
  `.drift/owners` moves them on only if it is itself sealed by the
  owners before it (Whose keys count), so a commit that swaps in a key
  and a later one that seals with it fail. With `owners`, the pinned
  file counts instead, whatever any commit lists.

| Input | Default | |
|---|---|---|
| `version` | `pinned` | The release whose `drift-check` runs. `pinned` is the one the folder's seal records, and the newest release only where it records none; a number is that release; `latest` is the newest release that has one, whatever the seal says. |
| `base` | the pull request's base; for a push, where the branch was | What the head is compared with. |
| `owners` | none | A file of the owners whose seal counts, outside the checkout. |
| `strict` | `false` | `--strict`: a check that stopped at a bound fails (exit 3). |
| `sarif-upload` | `false` | Uploads the SARIF to code scanning. The job needs `security-events: write`, which a pull request from a fork does not get. |
| `every-commit` | `false` | Also holds each commit between the base and the head by itself, for branches merged by rebase, where each lands as it is. |
| `path` | `.` | The folder whose `.drift/flow.toml` is held. |
| `sha256` | none | The SHA-256 the tarball must have, for a pinned version. |

Its outputs are `exit` (Exit status, above), `sarif` (the file, written
whether or not it is uploaded), `program`, `version` (the release
that ran), and `version-from` (`seal`, `input`, or `latest`). What the check said is
in the job's summary.

Pinned owners, and SARIF in code scanning:

```yaml
    permissions:
      contents: read
      security-events: write
    steps:
      - uses: actions/checkout@v5
        with:
          fetch-depth: 0
      - name: The owners whose seal counts
        env:
          OWNERS: ${{ secrets.DRIFT_OWNERS }}
        run: printf '%s\n' "$OWNERS" >"$RUNNER_TEMP/owners"
      - uses: brettbergin/drift/.github/actions/drift-check@v0.1.77
        with:
          owners: ${{ runner.temp }}/owners
          sarif-upload: true
```

A pull request from a fork gets no secrets: its `owners` file would be
empty, and no seal would count. Leave the pin out for those, or keep
the owners in a file the runner has.

**What still gets round it.** The workflow is a file in the
repository, and a pull request runs its own copy: one that takes the
step out still reports a check of the same name. Have changes under
`.github/` need an owner's review (CODEOWNERS and a ruleset), or
require the workflow from an organization's ruleset, which runs it
from a ref the pull request cannot change. And the owners that count
without a pin are those where the head left the base, not those the
base lists now: where an owner has been taken out, pin the owners.

### Any other CI

Two commands after the download. `HEAD` is the commit to hold and
`BASE` the branch it merges into, in a clone with its history:

```sh
# The release the seal records (The pin); name one where it records none.
version=$(sed -n 's/^drift = "\(.*\)"$/\1/p' .drift/seal)
version=${version:-0.1.77}
name=drift-check-$version-linux-$(uname -m).tar.gz
url=https://github.com/brettbergin/drift/releases/download/v$version
curl -fsSLO "$url/$name"
curl -fsSLO "$url/$name.sha256"
sha256sum -c "$name.sha256"
tar -xzf "$name"

export DRIFT_FLOW_STORE=off
drift-check/drift-check --commit "$HEAD" --base "$BASE"
drift-check/drift-check --commit "$HEAD" --base "$BASE" --format sarif >drift-check.sarif || true
```

The first is the check: fail the job on any exit but 0, and make the
job required for a merge. The second writes the same findings as
SARIF, for a system that shows them. Add `--owners FILE` to both to
pin the owners.

The `.sha256` is from the same release as the tarball: it shows the
download is whole, not who made it. Each tarball also has a detached
signature by drift's Linux release key (docs/releasing.md), the key
the apt repository is signed with:

```sh
curl -fsSLO "$url/$name.sig"
curl -fsSL -o drift.gpg https://brettbergin.github.io/drift/drift.gpg
gpgv --keyring ./drift.gpg "$name.sig" "$name"
```

## drift's own repository

drift is held by its own gate. Three folders have assertions, and CI
checks every pull request against each:

| Folder | Rule | What it holds |
|---|---|---|
| `.` | one way to run another program | A program is started only by drift-git (`run.rs`: the installed git), drift-lsp (`client.rs`: a pack's language server), `seal.rs::ssh_keygen_with`, and the tool that builds the grammars; on Linux by `server_supply.rs` (a pack's language server) and `updates.rs` (gpgv, tar) |
| `.` | one way to open a connection that is not HTTP | Only the control socket: `drift-shell/src/ctl.rs`, `drift-gtk/src/control.rs`, and a feature's client (`Scripts/feature/feature.py`). The engine opens none |
| `.` | one way to reach the database | SQLite is opened only by the kernel's two stores (`flow_store.rs`, `config_store.rs`) |
| `.` | one way to call out over HTTP | By a runtime's own door, only `Scripts/icons.py` |
| `engine`, `linux` | new packages are recorded | A crate a `Cargo.toml` adds that the folder's `.drift/effects.lock` does not record is refused at its line (AGENTS.md, Dependencies; docs/PLAN.md, section 5) |
| `linux` | one way to call out over HTTP | `ureq` is claimed for HTTP, a person's word, and called only in `updates.rs::fetch`: the self-update's download |

The rules over what the code does are at the top, where the hooks
of `drift gate install` hold them at each commit. `engine` and `linux`
are folders of their own because a folder's packages are read from
the `Cargo.toml` at its top, and the repository has none there: the
hooks do not reach them (they hold the top folder), CI does.

What was there when the rules were written is accepted as debt in
`.drift/accepted.toml`: seven places where a program is started
outside the sanctioned ones (three in the engine, four in drift for
Linux), so only what a commit adds blocks. The apps Flow's tests read
(`engine/crates/drift-flow/tests/apps`,
`engine/crates/drift-gate/tests/fixtures`) are in `ignore`: they are
written to be wrong.

Where it runs:

- **The hooks** (`drift gate install`, once in a clone): the top
  folder's rules, at each commit.
- **GitHub** (`.github/workflows/drift-check.yml`): `drift-check`
  runs the action on the three folders. The owner closed #213 without
  requiring reviews or changing the protection of main. Check the
  actual results before merging. A missing run gives no assurance.
  The read-only `pull_request` job reports directly on the proposed
  head. Its workflow can change in the PR. A second `workflow_run`
  job from main checks the same head independently when the PR's
  gate suites finish. Both invoke the action pinned by commit and
  consume no build artifacts from the PR. To verify which checks
  are required, inspect Settings > Rules or run
  `gh api repos/brettbergin/drift/rules/branches/main`.
  `gate-suites`
  (`.github/workflows/gate-suites.yml`) runs `make gate-refuse`, `make
  gate-e2e` and `make action-check` on the pull request's own build;
  it reports and is not required.
- **berg-runner** (`.berg-runner/ci.yaml`, the engine job): the same
  suites, then `Scripts/drift-self-check.sh`, which is the action for
  a CI that is not GitHub's.

CI checks a folder with the release's `drift-check` that its seal
records (The pin), not with one built from the pull request: a pull
request that changes `packs/` is not the drift the owners sealed
with. A folder with no pin is checked by the newest release on
GitHub, and by the gate just built on berg-runner.

What it does not hold:

- **The Mac app.** Swift has no effects table, so nothing in
  `Sources/` is held: "report through `DriftLog`" stays a rule a
  person reviews.
- **`ureq::get(url)`**, the package's free function, called outside
  `fetch`: it is not a name the lock records, and what drift read of
  it is a guess, so it is said and does not block. `ureq::Agent`,
  which the lock records as declared, is refused.
- **A crate added, at a commit.** The hooks hold the top folder; a new
  crate is refused in CI.

**Policy review for #212.** The root, engine and linux each have an
initial seal from `brettbergin`, serial 1, pinned to drift 0.1.104 and
the pack digest recorded in each seal. The engine and Linux locks
record the existing dependencies. The two excluded test fixture trees
above intentionally contain violations. The seven accepted subprocess
calls cover specific existing operations.

- `sealing.rs` asks ssh-add for public identities for policy signing.
- The Git log benchmark in `log-budget.rs` runs Git to set up its
  disposable repository and uses fast-import to populate its history.
- GTK's `header.rs` runs the installed checker for the status light.
- GTK's `main.rs` delegates check and gate to the sibling executable
  and starts a copy of Drift for --wait when no editor is listening.
- GTK's `updates.rs` restarts the installed app after an update.

For renewal, inspect the diff against the last trusted commit in each
affected folder, including the locks, exceptions, fingerprints and
ignored paths. Check each retained call in its current source. Remove
obsolete entries and investigate new breaks before signing. Run
`drift gate seal PATH --status`, then have an owner run
`drift gate seal PATH --identity NAME --key FILE` after review.
For a new release pin, run the reviewed release with `--pin` and
review its pack digest. Commit the seal together with the change and
verify with `drift check PATH --commit HEAD --base BASE --require-seal`
from a fresh checkout.

For rotation, a current owner uses `--add-owner NEW.pub --identity NEW`
with the current signing key. Verify and merge that change before
the new owner uses `--remove-owner OLD` with the new key. Verify each
step against its own trusted base in all three folders. Keep private
keys outside the repository. The workflow does not yet set
`require-seal` for a folder whose entire policy has been removed.

**What a required check does not stop.** GitHub cannot tell an agent
working with the owner's own GitHub sign-in from the owner. Such an
agent can open and merge a pull request that changes the workflow or
`.github/CODEOWNERS` (it passes drift-check, which reads code, not
CI), and the next pull request is judged by that. A review by a code
owner cannot be required either, since nobody can approve their own
pull request. Give agents a GitHub account of their own, with write
access and not admin, and require a code owner's review: then only the
owner can merge a change to `.github/` or `.drift/`.

## What it does not do yet

- Read a file that is not UTF-8, is over 2 MB, or is of a language
  with no table of effects: it says so and, where the sealed `[check]`
  holds it, refuses the commit that adds or changes one (What a check
  does not read). It does not say them in SARIF, and `[check]
  truncated` cannot tell a bound the change brought from one the
  folder already met: where it is set, a folder whose search always
  stops at a bound is refused until `[look]` is raised.

- Hold a test, or a file under a directory left out by its name, that
  the folder's own code reaches, under a requirement over the calls
  of a mark (`calls`, `only_in`) or over paths: those leave out tests
  as before (and are checked under `vendor/` as anywhere). Only a
  requirement over a capability holds what is reached (What a check
  leaves out). A family's kind (`calls = "cipher"`) is held as its
  capability, and so is covered.
- Accept, at `drift capabilities choose` or `gate init`, a break that
  is in a test the folder's own code reaches, or one of a package's
  name in a file under `vendor/` that it reaches: those are listed by
  `drift check` as broken and block no commit that does not touch
  them (they were broken at the base); `drift gate accept` takes them.

- Run alone on a macOS CI runner: each release has `drift-check` by
  itself for Linux; on a Mac it is in the app.
- Block only on paths at full trust: every break blocks for now
  (docs/assertions.md, What it will not do).
- Make fingerprints: each break's is the engine's own, as
  `arch.poll` gives it. Only for an engine that gave none would the
  gate make one, from the requirement and the path's own fingerprint.
