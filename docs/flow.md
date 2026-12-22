# Flow

Flow finds the ways, by calls, from where a stranger's data comes into
a program (a source) to where it must not reach unchecked (a sink). It
is reachability, not proof: it follows calls, and what is handed on
at each only by name, roughly. A path
says "this function reads a request, and by these calls what it has
can be handed to that query". It does not say the data arrives, or
arrives unchecked, and a check on the way does not remove the path.

It is `engine/crates/drift-flow`, and the engine's `flow.*` commands.
Python, JavaScript, TypeScript, TSX, Go, Rust, and Bash have catalogs
so far.

## In a window

The Flow menu (docs/keys.md has every command):

- **Find Flows** looks through the folder and lists what it finds
  down the side. Any number of paths can be open at once, each with
  its steps under it: source at the top, sink at the bottom, each
  with how it was worked out and its line of code. Click a path's
  arrow, or press Return or Space on it, to open or close it. Paths
  of more than one kind go under a heading for each kind ("Command
  line to Code evaluation"), with how many it holds: the most trusted
  kind first, and the most trusted path first in each. A path's row
  then says where it starts and ends. Click a heading, or press Left
  and Right on it, to fold it away or unfold it; Left on a closed
  path goes to its heading. The Group By menu at the top of the panel
  puts them together instead by **Sink** (what must not be reached,
  as "SQL execution"), by **File** (the file the path ends in), or
  not at all (**None**). A look of more than 15 paths starts with
  every group folded, so it reads as its kinds and their counts; a
  group keeps how it was through the next look. Once a folder has been looked through,
  it is looked through again by itself when a file under it changes
  or is saved: a second after the last change, once for however much
  changes together, so what is listed is as the folder is. The paths
  that are open stay open. In a window of several folders it looks
  through the folder of the file in front, by that folder's rules,
  and the panel names the folder; what it found stays that folder's,
  marked only in its files, whichever folder is in front later.
- **Flows Touched by My Change** looks compared with the last
  commit and lists only the paths that what is not committed touches;
  **Flows Changed Since a Branch...** compares with where the
  checkout left a branch; **Show All Flows** lists everything again
  (see "Against a change" below).
- **What Reaches Here** and **Where Does This Go** ask about the
  function the caret is in, with no rule written: the paths from the
  rules' sources to it, or from it to the rules' sinks (see "Asking
  about one function" below).
- **Next Step** and **Previous Step** (F9, Shift+F9) walk the path
  the list is on, opening it if it is closed. The editor shows each step; the keyboard stays where it is.
  In the list the arrows do the same, and Return on a step goes to
  it. Every line of the open path the list is on is marked in every file it passes
  through: the line is tinted across in the color of what the step
  is, with a dot in the margin, and the step the list is on is tinted
  more strongly. A file of the path opened later is marked as it
  opens, and the marks stay on their text as lines are typed above
  them. They go when the path is closed, when the side is given to
  something else or put away, and when the folder closes.
- **Show Flow Graph** draws every path: a box for each function, the
  ones that hold a source along the top. A line is a call, a dashed
  line what is handed back, a dotted line a function written inside
  another. The path the list is on is picked out and the rest
  dimmed, and the step the list is at is in the caret's color: a box
  for a source or a sink, a line for a hop. Choosing a box goes to
  its function; choosing a line selects the hop that makes it and
  shows its line in the editor; the arrows step along the path.
- **Mark as a Source**, **Mark as a Sink** take the name at the
  caret, wherever it is defined. **Mark This Definition as a Source**
  and **as a Sink** ask for a mark of the one thing of that name the
  folder's index says is meant, and say whether that is what was
  made (see below). **Remove a Mark** lists what is marked and takes
  one back.
- **What Flow Looks For** opens the folder's Flow Console at
  Sources & Sinks (below): every rule in force, each switched off or
  on there by its name, in every language that has a rule of that
  name; and a name switched off that no rule has, to be taken out.
- **Mark Path Reviewed, Fine...**, **Mark Path Needs Fixing...**
  say what the path the list is on is, with a note if one is typed,
  and **Clear Path Review** takes that back (see "Reviewed paths"
  below). Once anything is said of a path the list is in two: the
  new paths first, under New, then the reviewed under Reviewed, each
  saying what was said of it.
- **Flow Console** opens everything that sets what Flow looks for in
  the folder as a tab: Overview; Sources & Sinks, every rule by
  language with a switch, how many paths of the last look it starts
  or ends, a pack's rule copied into the folder to be changed, and the
  folder's own changed, taken out, added, and tried on the folder
  before it is written; Rules, each as a sentence with how it stands and what breaks it,
  under how the gate and the seal stand; Reviews; and Look, the folder's
  bounds and whether test files are read. Every change is written to
  `.drift/flow.toml` as text (see "The configuration as one thing"),
  and a look is made again if one has been.
- **Write Out as a Report**, **Write Out as SARIF** open what was
  found as a document, to be saved wherever it is wanted.

Right-click a path or a step in the list for everything that can be
done to it: expand or collapse it, or every path; go to its source,
its sink, or the step; show the graph; mark it reviewed, fine or
needing a fix, or clear that; ask what reaches the function its sink
is in, or where what the function its source is in has goes (on a
step, the function the step is in); mark the name at a step as a
source or a sink; copy the path as text, or a step's place; and
write out everything found.

## What a path is

Every function is a place data can be, and so is the top of every
file. Data moves from one place to another in three ways:

- **Calls.** Down a call, to the function called.
- **Hands back.** Back up a call, to the caller: what a function has,
  it may return.
- **Encloses.** From a function to one written inside it, which sees
  what the outer one holds.

A path is a source, some of those hops, and a sink in the place they
end at. Each hop says how it was worked out and how far to trust it.

At each hop something of the source must be handed on, by name:

- **A call** is a hop only if it names something that holds the
  data, in what it is handed or what it is called on (`find(q)`,
  `job.run()` after `job.term = q`), or the source is written inside
  it (`find(request.args.get("q"))`). `tidy()` after a request was
  read is no hop.
- **In the function called**, the data is in the names the function
  is handed things as (everything written where it starts, up to its
  body), and in what those are put in from there on. A shell's
  function holds it in `$1`, `$@`; JavaScript's also in `arguments`.
  Which of them was handed the data is not worked out: all are taken
  to hold it.
- **A function hands back** only if a `return` of its names something
  that holds the data, or is around the source. One with no `return`
  written in it is taken to hand back what it ends with. In the
  caller the data is then in what the call's answer is put in
  (`args = parse_arguments()`), or goes where the call is written
  (`run(parse_arguments())`).
- **A function written inside another** sees every name the outer one
  holds the data in; and if it is written in a statement that names
  one (`rows.forEach((row) => ...)`), what it is handed holds it too.
- **What the top of a file holds, the file's functions see.** A name
  the data was put in outside every function (`target = sys.argv[1]`)
  is within reach of a function of that file that names it, called
  from the top of the file with or without it.
- **The sink** must be handed something that holds it, as in one
  function, below.

This is by name and from the text, the same in every language, and
can be wrong both ways: two things of one name are one, and data that
goes round by a field of another object, a global set in one function
and read in another, or a callback kept and called later is lost.

In one function, without a hop, the sink must be handed something of
the source: the source is written inside it (`eval "$@"`), or it
names what the source's data was put in. That is read from the text,
roughly, the same way in every language: `q = source` (also `:=`,
`for q in source`, `with source as q`), then each later statement
that puts a name holding it in another, or adds it to a list
(`parts.append(q)`). A file read and a second file opened by a fixed
name in the same function is no path. Where a source is put in
nothing that can be told (`read -r line`, an extractor in a
handler's parameters), the names written in it are taken to hold it.

A sink handed only what is written out in full is no sink, however
the calls lead to it: nothing a program is sent can be in
`execute("PRAGMA user_version = 1;")`, `open("settings.json")`, or
`subprocess.run(["ls", "-l"])`. Written out means strings with
nothing put in them, numbers, and the brackets about them: any name
at all, an f-string or a template with something in braces, a string
joined to a name, `%` or `.format` with a name, and a shell string
with a `$` in it are not. A sink that is a query (`sql`) is judged by
its query alone, the first thing it is handed, because the values
beside a query are kept apart from it by the database:
`execute("... WHERE id = ?", (id,))` is no sink, and `id` does not
reach it in one function either, while `execute("... WHERE id = " +
id)` and `execute(query, (id,))` are. A call handed nothing
(`statement.execute()`) is still a sink: what it is called on may be
what was put together. This too is read from the text and not
proved: a query held in a name is a sink even if that name is only
ever a fixed string.

- **A call to an imported name goes where the import says.** If the
  calling file imports the name (`from store import run`, `import
  store as s` then `s.run()`, `const { run } = require('./store')`,
  `import { run as go } from './store'`), the call is to the function
  of the imported name in the file the module is, and only there. A
  Python module is looked for beside the importing file, from the
  top of the folder, then as the end of any path (`a.b` is `a/b.py`
  or `a/b/__init__.py`); leading dots are relative to the importing
  file's package. A JavaScript module is a relative path, with or
  without `.js`, `.ts`, `.tsx`, `.jsx`, `.mjs`, `.cjs`, or an
  `index` file of a folder. A name imported from outside the folder
  (a library) is a call to nothing in it, and is not followed. If
  the file has no function of the name (it hands on another's), or
  the module is one a build tool names (`@/x`, `~/x`), the call is
  resolved by name. A call through a module from outside the folder
  is the library's however far in it goes: `os.path.join` is as
  `os.getcwd` is.
- **A call in Go goes to the package the import names.** A package
  is a folder, and an import names one by a path. The `module` line
  of a `go.mod` says what the paths under its folder start with (a
  folder may hold several, each its own module); a path under none of
  them is a copy kept under `vendor`, or is outside the folder and is
  not followed (`fmt.Println`, `errors.New`). Under no `go.mod`, a
  path that starts with a host's name is the one folder, beside the
  importing file or above it, that ends as the path does: two that
  do, or none, and the call is resolved by name. `store.Load(x)` is
  then the function `Load` of that folder's files, by the name the
  file gives the package (`st "example.com/shop/store"`) or the one
  the package gives itself: no method, and nothing of its
  `_test.go` files. A name of the package that is no function (a
  type written as a call) reaches nothing. A bare `load(x)` is a
  function of the calling file's own package: one in the calling
  file is in this file, as before; one in another file of the
  package is told by name among the package's (`resolved.how` is
  `name`, `same_file` false) and trusted as an import is. Several
  (one for each system, under build tags) are each a candidate. A
  test's functions are only a test's to call. A package taken in
  bare (`import . "..."`) gives its functions to bare names too. A
  method of a value (`disk.Save()`) is resolved by name.
- **A call sent to a constant in Ruby goes to that class's own
  method.** `Billing::Invoice.create(x)` is to `create` as
  `Billing::Invoice` has it of its own (`def self.create`, one
  written in `class << self`, or any method of a module that says
  `extend self` or a bare `module_function`), wherever in the folder
  that class or module is opened; no file's path is gone by. The
  constant is looked for as Ruby looks: from the classes and modules
  the call is written in, outward (`Invoice.create` written inside
  `module Billing` is `Billing::Invoice` if the folder opens one),
  then from the top; `::Invoice` is the top's. One such method is by
  import; the same method written where the class is opened twice is
  one of two. A method the class does not write itself (one it
  inherits, one a library gives it, `new`), a constant the folder
  does not open, a call sent to a value and a call sent to nothing
  are resolved by name, as before.
- **A path in Rust goes to the function of the module it names.**
  `crate::a::b::f()`, `self::`, `super::`, a module of the file
  (`store::load()`), a name `use` brings in (`use db::notes_for;` and
  then `notes_for(id)`), followed through what a module hands on with
  `pub use` and through a glob, a function written in an `impl` of a
  type (`Disk::open()`), and another crate of the folder by its
  package's name (`kit_tools::wipe()`, from each `Cargo.toml`): each
  is to the function in the file the module is (`src/a/b.rs`,
  `src/a/b/mod.rs`, a `mod b { }`), and the hop says "imported". A
  path that starts outside the folder (`std::fs::read`, a crate from
  the registry) reaches nothing in it and is not followed. A method
  of a value (`disk.save()`), `Self::`, what a macro writes, and a
  file that is part of no crate are resolved by name, as below
  (`drift-flow/src/resolve.rs`, `tests/resolve_rust.rs`).
- **Any other call is resolved by name.** `self.db.run(q)` is a call to `run`.
  A function called `run` in the calling file is taken to be the one
  meant. Failing that, every function of that name in a language of
  the same family is a candidate, and the hop says "one of 3". More
  than four, and the name says too little: the call is not followed.
  Nor is a method of the language's own followed out of the calling
  file: one called on a value written in place (`", ".join(x)`), or
  one the catalog's `builtins` name (`parts.join(",")`, `d.items()`).
  A function written as a statement inside another (a nested `def`,
  `const retry = () => ...` in a function's body) is that other's
  own: it is a candidate only for a call from inside that other.
- **Unless a language server said where it goes.** A look can be
  handed what a server said calls reach (`calls`, below). Such a call
  goes to the function the server named and to no other, and a call
  the server says reaches nothing in the folder (a library's, or a
  file not looked through) is not followed. A call with no answer is
  resolved by name. The look does not ask a server itself: the shell
  asks, and hands the answers over.
- **Order inside a function is kept to.** Nothing is followed inside a
  function, but a sink or a call written wholly before the source is
  not reached by it, nor is one written inside the source's own
  expression.
- **A path goes back up before it goes down, never after.** What a
  function is handed, it is not taken to hand back to its other
  callers. By default a path goes back up once.
- **The top of a file is not a function.** What is read there is not,
  for that, in reach of every function written under it.
- **A call by a path that cannot be worked out is followed by its
  last name.** Rust's `db::run(q)` is then a call to `run`, as
  `store.run(q)` is.
- **Languages of one family call each other.** JavaScript,
  TypeScript, and TSX are one family; Python, Go, Rust, and Bash are each
  their own.

What Go's packages, Rust's modules and Ruby's constants say is read
once for a look,
from what each file's scan kept (its imports, its `package`, the
classes, modules and methods a catalog's `spaces` query finds, what
each call is sent to) and from each `go.mod` and `Cargo.toml` beside
the files read or above them. No call looks at a file again.

Trust is a number from 0 to 1: 0.9 for a call to a function by
import (and for one to a function of the calling file's own package
in Go), 0.8 for one to a function in the calling file by name, 0.6
for one elsewhere, divided by the number of candidates; 0.95 for a
call a server worked out, divided by the number of functions it
named; 0.9 for a function written inside another; and a hop that
hands back is trusted 0.7 as much as the call it goes back up. A
path's trust is its hops' multiplied.

## Reviewed paths

Flow follows calls and has no catalog of checks, so many paths it
finds are fine once a person has looked. What is said of a path is kept
in the folder's `.drift/flow-reviews.toml`, meant to be kept with the
code, so that a path looked at once is not listed as new again:

```toml
[[path]]
fingerprint = "3f0c2a9b81d4e677"
title = "Flask request data to SQL execution"
verdict = "fine"              # or "fix"
note = "q is checked against a list first"
```

A path is known by its fingerprint: 16 hex digits made from the rule
at each end and each function it goes through (its file and its name,
in order, with how each hop got there), and not from where any of it
is. Lines written above a path or between its steps leave it the same
path; renaming or moving a function it goes through makes it another.
Two paths that differ only in where they are in the same functions
are one path to this, and what is said of one is said of both.

drift writes the file, in the order of the fingerprints so that two
people's changes merge; `title` is for a person reading it. A file
that cannot be read is said as a problem of the look and is not
written over. Every look puts on each path what the file says now, and
so does the look already made when it is asked again: saying
something does not look again.

The report says of a reviewed path "Reviewed: fine." and its note.
SARIF gives every result its fingerprint (`partialFingerprints`,
`driftFlow/v1`), and a path said to be fine a suppression (`kind`
`external`, `status` `accepted`, the note as its `justification`), so
that code scanning shows it as dismissed; one that needs fixing is not
suppressed. Both say what was said in the result's `properties`.

## Against a change

A look can be compared with what the folder was at a commit
(`flow.start`'s `since`): `HEAD`, for what is not committed, or a
branch, which is compared from the commit the checkout and the branch
last had in common, so that what was committed since leaving it counts
and what the branch has done since does not. Each path then says two
things (`changed`):

- `touched`: a step of it (its source, a hop, its sink) is on a line
  written since. The lines are git's: what differs from the commit in
  the working tree, staged or not, and all of a file git has not been
  told of. Where lines were only taken out, the line before and the
  line after count.
- `new`: no path of its fingerprint was there at the commit. That is
  found by looking through the files as the commit has them, by the
  rules as they are now, so a rule added since makes no path new. What
  was found there is kept for the next look compared with the same
  commit.

In a window, only the paths that are either are listed, each saying
which; the panel says how many of how many. The report and SARIF still
write out every path.

What this does not do: text that is open and not saved is looked
through as it is, but which lines changed is as the files are on disk;
what a language server said calls reach (`calls`) is not used for the
commit, so a hop only a server could work out may make a path look
new; and staging or committing changes no file, so what is listed is
as of the last look. A folder in no repository, or a name git does not
know, is said as a problem of the look, and every path is listed.

## When a path came in

When Did This Path Come In? (`flow.origin`) finds the commit that
brought the path the list is on into the folder, and says it in the
status line with who made it and when. Blame says who last changed a
line; this says when calls first led from that source to that sink.

- **The commits looked through** are those from the one checked out
  back along each first parent, so what a branch did before it was
  merged came in with the merge.
- **The folder is read as a commit has it**, by the rules as they are
  now and as far as the look looked, the way a look compared with a
  commit is. A file no commit in between changed is not read through
  again.
- **The path is there if one of its shape is**: the same rule at each
  end and the same functions, by name, in the same order, whatever
  files they are in. So a file given a new name, or a function moved
  to another file, does not bring the path in again; and two paths
  through functions of the same names in different files are one
  shape.
- **The commits are halved**: there at the newest, not at the oldest,
  so the one in the middle says on which side it came in. A hundred
  commits are settled by reading the folder at about nine. What is
  found is a commit at which the path is there and at whose first
  parent it is not. A path that came, went, and came again came in
  more than once, and this is one of those times.
- A path not there at the last commit came in with what is not
  committed, and is said so; one there at the first commit came in
  with it.

What it does not do: it is by calls, as the paths are, and says when
the calls came to be and not when data arrived. What a language server
said calls reach is not used for the commits, so a hop only a server
could work out is not found in them, and such a path is said to have
come in with what is not committed.

## Asking about one function

A look can be about one function in place of the rules' ends
(`flow.start`'s `ask`), with nothing written in any `flow.toml`:

- `"what": "reaches"`: the function is the one sink, and the sources
  are the rules'. All of the function is the place, so a source
  written in it counts, and so does a path that comes back up to it
  from a function it calls.
- `"what": "goes"`: the function is the one source, from its first
  byte, and the sinks are the rules'. What it has goes down its calls,
  into the functions written inside it, and back to its callers, as
  from any source.

The function is the innermost one the `file`, `line`, and `column`
given are in. Given a `name` as well, it is the function of that name
nearest the line: a window asks that way when it looks again by
itself, so that lines written above the function do not lose it. What
was asked comes back with the paths (`asked`: `{what, file, function,
at}`), and the function's end of each path has its name for a rule and
`here` for a kind.

The paths are paths like any others: listed, walked, drawn, and
written out the same way, and by calls and not by values like any
others. "Reaches" says a chain of calls joins the two, not that
anything arrives. A place in no function, or a file flow does not
read, is said as a problem of the look, and no path is found. A look
that asks is not compared with a commit: `ask` with `since` is
refused. What is said of such a path (**Mark Path Reviewed**) is kept
by its fingerprint like any other, and a look by the rules will not
find a path of that fingerprint.

## Tests are left out

A look reads a folder's program, not its tests. A file its language's
pack calls a test (`[tests]` in the pack's `language.toml`,
docs/packs.md: Go's `*_test.go`, Python's `test_*.py` and `tests/`,
JavaScript's `*.test.js`, `__tests__/`, `test/` and `tests/`, Rust's `tests/`, and so
on) is not read for sources, for hops, or for sinks, so a path that
would go through one is not found. The panel says how many were left
out: "2 paths, in 40 files, 3 test files left out". Rust's tests
written inside a file (`#[cfg(test)]`) are part of the file and are
read with it.

To look through them too, say so in the folder's own rules:

```toml
tests = true
```

A test is not a place to put what a requirement would refuse. Under a
requirement over a capability (`capability`, `only_in`) the test
files are read as well, and one the folder's own code reaches is held
as the folder's own: a file of the folder's own code, or a file
reached so, imports it, or makes a call worked out to be into it by
an import or by where the language says names are (never by a name
alone). `app/seed.py` that imports `app/tests/factories.py` makes
that file the folder's code; a test that opens a door for itself, and
a test only tests import, stay left out. An entry of `ignore` that
names the test leaves it out whatever reaches it, and that file is
sealed. What is left out is counted, by rule, by `arch.poll`
(`left_out`) and by `drift check` (docs/gate.md, What a check leaves
out). A requirement over paths, or over the calls of a mark, leaves
tests out as above.

`flow.start` takes `tests` as well, which goes over what the folder
says for that one look.

## Bounds

| Bound       | Usual | What it limits                                         |
|-------------|-------|--------------------------------------------------------|
| `depth`     | 8     | Hops in a path                                         |
| `returns`   | 1     | Of those, hops that hand back                          |
| `each`      | 3     | Paths kept from one source to one sink: the shortest   |
| `limit`     | 500   | Paths kept in all                                      |

A folder can say its own in its rules, which a look goes by when
`flow.start` does not say otherwise (what it says goes over the
folder's, and the folder's over the usual); a requirement is checked
by them too:

```toml
[look]
depth = 12
limit = 900
```

A bound out of its range (depth and returns 0 to 32, each 1 to 20,
limit 1 to 5000) is refused, as a word the file does not know is.

`servers = true` in `[look]` (or `flow.start`'s `servers`) puts a
look's calls to the language servers. Once the look is done by names,
each call on its paths that was followed by name or by import is put
to the server of its file (`textDocument/definition`), and the look is
made again with what they said, as `calls` (above): a call then goes
where its server says and nowhere else, and one the server says goes
out of the folder (a library's) is not followed. A call its server
could not answer, or did not answer within 30 seconds, is followed by
name as before. Until then `flow.poll` says the look is not done, and
`servers` says how many calls were asked about and how many answered.
A file that is not open is opened for the asking and closed after; it
starts the language's server if one is installed and none runs, even
with a window's language servers switched off. It takes longer, and
finds fewer paths that are not there.

A look that stops at a bound says so (`truncated`). A file over 2 MB
is not read. A script with no ending to its name is read by what its
first line says runs it (`#!/usr/bin/env python3`).

What a look finds in each file is kept for the look after it: a file
whose text is as it was is not parsed again. What a file's tree says
(its functions, calls, imports, and what each rule's query found) is
kept apart from the rules, which are judged over it: a rule added,
changed, or switched off by its names parses no file again, and only a
rule with a new query parses the files of its language, once.
Files are read on up to eight threads.

What is found is kept beyond the run too, in one SQLite database for
every folder (`~/Library/Caches/drift/flow.sqlite` on macOS,
`~/.cache/drift/flow.sqlite` on Linux): the apps and `drift check` use
it, so a file drift has read before, in any folder, at any commit, is
not parsed again after the app is started again, by a census, or by the
gate. An entry is known by the file's text, its grammar, the queries
that find functions, calls and imports, and the drift that read it,
never by where the file is, so it is never stale. Entries not used in
thirty days go, and the oldest past a gigabyte. `flow.store` says where
it is (`DRIFT_FLOW_STORE=off`, or a path, for `drift check`);
`flow.store_clear` empties it. Deleting the file is safe. On a GitLab
checkout of 28,000 files, a look after a restart takes 4 s in place of
14 s, and one after a mark is added 3.4 s in place of 14 s.
`make bench` holds a look to limits over twelve thousand made-up
files: 4 s for the first, 1.2 s for one after it.

## A pack's catalog: flow.toml

A language is looked through if its pack has a `flow.toml`.

```toml
# What a function is: all of one as @function, its name as @name,
# and as @local too if its name is bound where it is written.
functions = '''
(function_definition name: (identifier) @name) @function @local
(lambda) @function
'''

# What a call is: all of one as @call, what is called as @callee. A
# call captured as @macro too (Rust's `println!(..)`) is kept apart
# from the calls, its name written with its `!`: no path goes through
# one and no rule names one; only a door can (Effects, below).
calls = '''
(call function: (_) @callee) @call
'''

# Optional. What an import is: the module as @module, the name taken
# from it, if one is, as @name, the name it goes by, if another, as
# @local.
imports = '''
(import_statement name: (dotted_name) @module)
(import_from_statement module_name: (_) @module name: (dotted_name) @name)
'''

# Optional. The methods the language's own values have.
builtins = ["join", "items", "split", "read_text"]

# Optional. What may be a mention of one of the runtime's doors
# (Effects, below): a name or a chain of names as @use, and what
# holds names that are no mention as @skip. What a mention is there
# for, where the tree says: @typed (a type only), @tested (asked
# about, not used), @made (a type made a value of, with @use), and
# @looked (a call that takes a name out of what it is handed).
uses = '''
(attribute) @use
(identifier) @use
(import_statement) @skip
(import_from_statement) @skip
(type) @typed
'''

[[source]]
name = "Flask request data"   # what a report calls it
kind = "request"              # the sort of thing, in a word
framework = "flask"           # optional
query = '''
(attribute
  object: (identifier) @object
  attribute: (identifier) @part
  (#eq? @object "request")
  (#any-of? @part "args" "form")) @source
'''

[[sink]]
name = "SQL execution"
kind = "sql"
symbols = ["*.execute", "sqlalchemy.text"]
```

- `functions`, `calls`, and `imports` are tree-sitter queries over
  the pack's grammar. Imports are understood for Python, the
  JavaScript family and Go; a catalog without `imports` resolves
  every call by name. `spaces` is a query for what functions are
  written in: all of one as `@space`, its name as `@name`, and what
  it is as `@module` (Rust's `mod name { }`, Ruby's `class` and
  `module`), `@type` (Rust's `impl`, a Go method), or `@own` (Ruby's
  `class << self` and `def self.name`); and the package a file says
  it is of as `@package` (Go). Calls between files in Go, Rust and
  Ruby are worked out from them (What a path is, above). An import's module captured as `@path` too
  is one the file knows by the last part of its path when it gives it
  no name: Go's `"net/http"` is `http`, `"math/rand/v2"` is `rand`. A function several patterns find is one function, with a
  name if any of them gives it one. A function captured as `@local`
  too is one whose name is bound where it is written (`def`,
  `function f()`, `const f = ...`): written inside another function,
  only a call from inside that one is to it. A method, or a function
  put on an object, is not `@local`: it is reached through the object.
- `builtins` names the methods the language's own values have: a
  string's `join`, a dict's `items`. A call of one on something
  (`parts.join(",")`) is the language's: it goes to a function of
  that name in the calling file, if there is one, and otherwise
  nowhere. A catalog that inherits has its own and the other's.
- A rule finds its places by a `query` (each place is what it captures
  as `@source`, or `@sink`), by `symbols`, or by both.
- `symbols` are names of things whose calls are the places. A name is
  the callee as written: `os.system`. `*` is anything at all, and
  something: `*.execute` is `execute` called on anything, and is not
  a bare `execute`. Spacing does not matter, nor `?.` and `!.`.
- A sink's `argument` says which one thing its calls are handed is the
  one that must not be reached, counted from 0: `argument = 0` for
  the query of `execute(query, values)`. The rest are not looked at,
  for whether the call is written out in full and for what reaches it
  in one function. Where what is handed up to it is handed by a name
  (`sql=query`) or spread out (`*parts`), counting says nothing and
  all of it is looked at. Without `argument`, all of it always is.
- A sink's `builds = true` says what its calls make is handed more by
  the calls that follow (`Command::new("ping").arg(host)`): one
  handed only what is written out is a sink all the same.
- `globals` names the object every global name is a member of too
  (JavaScript's `globalThis`, `window`, `self`): `window.fetch` is
  then the door `fetch` is (Effects, below), whatever the file calls
  `fetch`, unless the file makes `window` itself.
- `inherits = "javascript"` makes a catalog another pack's, with its
  own rules added. A rule of the same name takes the other's place.
  Packs that inherit are of one family.
- A word the file does not know is refused, so a misspelling is said
  and not passed over. A rule whose query is wrong is left out and
  said (`problems`); the rest still find their places.

The kinds the packs use: sources `request`, `environment`, `argv`,
`input`, `file`, `browser`; sinks `sql`, `command`, `eval`,
`deserialize`, `path`, `outbound`, `template`; marks, the families
(Architecture rules, Only here) `cipher`, `password-hash`, `hash`,
`token`, `random`, `sql-connect`, `http-client`, `subprocess`,
`deserialize`.
Ruby also has a `redirect` sink. The Ruby catalog follows Rails
parameters and request accessors, environment lookups, command-line
arguments, standard input and file contents. It lists file operations,
process calls, code evaluation, dynamic method selection, SQL,
outbound HTTP and redirects. For `where` and `order` the SQL rule looks
for interpolation in the first string. A static method symbol in `send`
is outside the dynamic dispatch rule. These are possible paths based on
syntax and call resolution. They do not establish how a value is used
at runtime.

## Effects

An effect site is a place in a file that touches the world outside
the program through one of its runtime's doors: a socket, a file, the
environment, another program, the clock, randomness, a cipher or a
digest, a database, standard output, native code. Each pack names its
language's doors in `effects.toml` (docs/packs.md), and
docs/capabilities.md says what effects are for. This is the first
part of that plan: a file's own sites, by the runtime's names, in
Python, JavaScript, TypeScript, TSX, Go, Rust and Ruby. What a
function reaches through the functions it calls is "Effect
summaries", below; what a package the folder uses reaches is
"Dependencies", below that, for Python, JavaScript, TypeScript, Go,
Rust and Ruby.
Python is shown first; Rust and Ruby say what is called in their own
ways, below.

```python
import os
import urllib.request as request
from subprocess import run

def sync(url):
    token = os.environ["TOKEN"]        # env        os.environ (a mention)
    os.environ["SEEN"] = "1"           # env.write  os.environ (a value put in)
    page = request.urlopen(url)        # net.http   urllib.request.urlopen
    run(["logger", "synced"])          # proc       subprocess.run
    print(page.status)                 # stream     print (the language's own)
    with open("seen", "w") as out:     # fs.write   open (the mode says)
        out.write(url)
```

A site is found only where the file itself says what is called:

- **By its imports.** What is called is written out by what the file
  imports, and it is a site if what that comes to, module and name,
  is a door:
  - Python: `import a.b`, `import a.b as c`, `from a import b`,
    `from a import b as c`, and a chain from any of them
    (`urllib.request.urlopen`, `os.path.exists`).
  - JavaScript, TypeScript, TSX: `const x = require("m")`,
    `const { a, b: c } = require("m")`, `import x from "m"`,
    `import { a, b as c } from "m"`, `import * as x from "m"`, and
    `require("m").a(...)` written in place. A built-in asked for as
    `node:fs` is the door `fs` is, and the site says `fs`; a module
    that exists only as `node:sqlite` is a door only written so.
  - Go: `import "net/http"` (known as `http`, the last part of the
    path), `import web "net/http"`, `import . "os"` (its names bare:
    `Getenv("HOME")`), `import "C"`. `import _ "x"` names nothing.
- **As the language's own name.** `open`, `print`, `fetch`,
  `console.log`, `println`: a door with no module. It is a site
  unless the file makes that name its own: a function it defines, a
  name it imports, something a function is handed, or a name a value
  is put in. A method of a class does not hide it (`def open(self)`,
  `func (s *store) Open()` beside a bare `open(path)`). In
  JavaScript a global named through the global object is the global
  (`globalThis.fetch`, `window.fetch`, `self.crypto.randomUUID`).
- **By a mention**, for a door that says so (`uses = true`):
  `os.environ["HOME"]`, `os.environ.get("HOME")`,
  `"CI" in os.environ`, `process.env.PORT`, `os.Stdout`. The site is
  as much of what is written as names the door. A mention a value is
  put in, or that is deleted, is the site of the door that says
  `writes = true` (`os.environ["X"] = v`, `process.env.X = "1"`,
  `delete process.env.X`: `env.write`), and not a read.

What a door says beyond its names decides the rest
(docs/packs.md):

- **How many things it is handed** (`args`): `new Date()` and
  `Date()` read the clock, `new Date(0)` and `new Date(text)` do
  not.
- **The module itself** (`default`): `new Database(path)` after
  `const Database = require("better-sqlite3")` or `import Database
  from "better-sqlite3"`.
- **What one thing it is handed says** (`mode`): `open(path)` and
  `open(path, "rb")` are `fs.read`, `open(path, "w")` and
  `open(path, mode="a")` are `fs.write`. Where the mode is not a
  string written out (`open(path, mode)`), the site has the door's
  own effect and is not sure.
- **A method of a type** (`typed`, Go): `client.Do(req)` may be
  `http.Client`'s, and nothing here knows a value's type. In a file
  that imports the type's module, a call of the method on anything
  is said as a site that is not sure (`how`: `name`); in any other
  file it is nothing.

Where two doors could be meant: a name written out in a table wins
over `*`, the longer module over the shorter (`os.path` `exists`
over `os` `path.exists`), and a call that is a door is the one site
of its place, in place of a mention the same place starts with
(`os.environ.setdefault(...)` with a door of its own is that door's
site, and not also `os.environ`'s).

And nowhere else:

- A name imported from a file of the folder's (`from .storage import
  open`, `require("./http")`), or from a module that is not the
  door's (`from helpers import urlopen`, `import fetch from
  "node-fetch"`, Go's `"example.com/app/http"`), is not the door,
  whatever it is called.
- A method of a value is no site: after `conn =
  http.client.HTTPSConnection(host)`, `conn.request(...)` is a call
  on a value whose type nobody said. The call that made the value is
  the site.
- A library is no door of a table's: `requests.get(url)`,
  `axios.get(url)` have no effect in a file read alone
  (`flow.effects` with no read of the folder's packages done). In a
  folder a call of a package's name is a site
  by what the package was read to reach (Dependencies, below), for
  Python, JavaScript, TypeScript, Go, Rust and Ruby.
- A name handed to the function it is used in is that function's
  (`def wait(time): time.sleep(1)`, `func wait(time clock)`), and so
  is one a function declares before it uses it (`http := client()`,
  `const fs = fake()`); `const fs = require("fs")` in a function is
  the module still.
- A door named and not called is no site, unless its mention is the
  effect: `const read = fs.readFileSync`, `kind = hashes.SHA256`. It
  is a mention (Mentions, below), kept apart from the sites.

Every site says how it was worked out (`how`: `import`, `global`, or
`name`) and whether it is `sure`. A site is sure except: a name the
file imports from two places, of which a door is one (`try: from
Crypto.Cipher.DES import new as des`, then `except ImportError: from
pydes import des`); an `open` whose mode is not written out; and a
method of a type, by its name. What is not looked at, and so can be
wrong: a module of the folder's own that has a door's name and is
imported as the door is (`import random` beside a `random.py`), a
value put in the name a module was imported as outside the function
that uses it, what `from x import *` and `export * from` bring in,
`await import("fs")`, a Go package whose name is not the last part of
its path, a file of a Go package that declares a name another file
of it calls bare beside a dot import, and flags that are not a
string (`os.open(path, os.O_WRONLY)`, Go's `os.OpenFile`: `fs.read`
and `fs.write` as their tables say, whatever they are handed).

### Rust

What is called in Rust is a path, and a file says what a path starts
with by its `use`s, so that is what is read (from the file's text,
roughly, and for effects alone: Flow's own following of calls does
not go by it).

```rust
use std::fs::{self, File};
use std::process::*;
use std::thread::sleep as pause;

fn sync(path: &str) {
    let text = fs::read_to_string(path);   // fs.read     std::fs read_to_string
    let out = File::create("out");         // fs.write    std::fs File::create
    let home = std::env::var("HOME");      // env         std::env var
    Command::new("git").status();          // proc        std::process Command::new
    pause(Duration::from_secs(1));         // clock.sleep std::thread sleep
    println!("done");                      // stream      println!
}
```

- A path is written out from its crate by what `use` brings in: a
  name, `as`, `{self, a, b::{c}}`, a `use` of a name another `use`
  brought in, and `extern crate a as b`. A path nothing brings in
  starts at a crate (`std::env::var`, `::std::env::var`,
  `libc::getenv`). It is a site if the longest door module it starts
  with, and the rest as the name, is a door.
- A `use` holds where it is written: in the braces it is in (a
  function's, a block's) and those inside them, and no further out
  than its module (the file, or a `mod name { }` written in it).
- A glob (`use std::process::*`) may be what has a name only where
  no item of the file's and no `use` of the name itself does: those
  come first.
- The program's own is no door: a path that starts at `crate`,
  `self`, `super` or `Self`; at an item the file makes (`mod`,
  `struct`, `enum`, `union`, `trait`, `type`, `const`, `static`,
  `fn`); at a name `use` brings in from one of those or from a crate
  that is no door (`use tokio::fs;`); and one bare name that the
  function it is called in is handed or makes.
- A macro is a door by its name with its `!`, as the language's own
  (`println!`) or by its path (`std::println!`), unless the file
  makes a macro of that name (`macro_rules!`) or brings one in
  (`use defmt::println;`). A macro's call is kept apart from the
  file's calls: no path goes through one.
- A method of a value is no site (`command.spawn()`,
  `"host:80".to_socket_addrs()`), nor a path through a type
  (`<T as Read>::read`).

A site is not sure where the file brings the name in from two places
of which a door is one (under two `cfg`s), and where a glob nearer
the call than what brought the name in could have it too.

What is not looked at, and so can be wrong: a call written inside a
macro's brackets (`assert!(fs::read(p).is_ok())`), which the tree
does not read as a call, so it is missed; a macro a crate makes for
all of its files under a name std has (`println!` in a program built
without std), which is taken for std's; an item a macro writes; and
functions declared in an `extern "C"` block, which are native code
called by a name the file gives them: no door names them, and
nothing says `native` of them yet.

### Ruby

Ruby has no import that says where a name comes from (`require` only
loads a file, and is not looked at), and what is called is kept as
the method's name alone. So a call is a door by what it is sent to,
as it is written.

```ruby
def sync(url)
  token = ENV["TOKEN"]              # env       ENV (a mention)
  body = Net::HTTP.get(URI(url))    # net.http  Net::HTTP get
  File.write("out", body)           # fs.write  File write
  $stderr.puts "synced"             # stream    $stderr puts
  system("logger", "synced")        # proc      system (Kernel's)
  rev = `git rev-parse HEAD`        # proc      ` (Kernel's)
end
```

- **Sent to a constant.** What is written before the method's name,
  without a `::` it starts with, is a door's module letter for
  letter, and the method one of its names: `Net::HTTP.get`,
  `::File.read`, `File&.read`, `Kernel.system`. `Net::HTTP::Get.new`
  is not `Net::HTTP`'s `new`.
- **Sent to a stream by its name.** `$stdout`, `$stderr`, `STDOUT`
  and `STDERR` are doors' modules as they are written.
- **Sent to nothing.** `system("ls")`, `puts line`, `sleep 1` are
  Kernel's, a door with no module, unless the file defines a method
  of that name anywhere: then the call may be to the file's own, and
  is no site. What is run in backticks, or `%x(..)`, is a call of
  Kernel's method named with one backtick.
- **By a mention.** `ENV` wherever it is written as a constant
  (`ENV["HOME"]`, `ENV.fetch("PORT")`, `ENV` handed on), and not
  `Config::ENV`, a string or a symbol. A call that is a door of its
  own (`ENV.delete("X")`, `env.write`) is the one site.

And nowhere else: a call sent to a variable, to `self`, or to what
another call gave back (`shell.system("ls")`, `File.new(path).read`,
`socket.write(..)`) is none. A constant the file itself defines
(`class Random`, `module Logger`, `Random = ...`), wherever in the
file, is taken to be what the file means by the name: `Random.rand`
is then no door, and `::Random.rand` still is.

Every site in Ruby is `global`, and sure. What is not looked at, and
so can be wrong: a class or module of a door's name that another
file of the program defines in a namespace the call is written in
(`Gitlab::Logger` beside a `Logger.new` inside `module Gitlab`), and
a method of Kernel's name that the class comes by from another file
(a class it is made from, a module it takes in: `warn(..)` in a
class whose parent defines `warn`): one file cannot see either, and
both are for what follows calls through the folder to settle. Nor
the mode `File.open`, `File.new` and `open` are handed (they are
`fs.read` whatever it is), whether `ENV[...]` is read or set, and a
call sent to nothing, handed nothing and written without brackets
(`fork`), which the tree does not read as a call, so it is missed.

### Mentions

A door named and not called is kept as a mention, beside the sites
and not among them: `flow.effects`, summaries, the lock and what is
read of a package are as they were. Two things read mentions: a
requirement over a capability, which a sure mention breaks outside
its places (docs/capabilities.md, "Mentions of a door", which has
the rule in full), and the census over capabilities, which counts
them.

Each is `{kind, effects, module, name, holds, by, at, text, sure,
unsure}`. `kind` is what was done:

| `kind` | What | Sure |
|---|---|---|
| `door` | The door as a value, or taken from its module by a key written out | yes, unless the door is one of the language's own names, or says `args`, `mode` or `typed` |
| `holder` | The module or class that holds doors, handed on (`holds` names them) | yes; in Ruby only where it is put in a name |
| `member` | A value of the module that a door is a method of (`http.DefaultClient`, `sys.stdout`) | never |
| `made` | A type whose methods are doors (`typed`), made (`@made`) | yes |
| `imported` | The door imported by name and used nowhere in the file's code | yes, unless the name is written again in a string or a comment |
| `loaded` | A loader (`[[load]]`) called with a module that holds doors, written out or joined from strings written out | yes |
| `hidden` | A loader handed a name worked out as the program runs, or a runner (`[[run]]`: `exec`, `eval`) | never; it has no effect and is said under every requirement over a capability |

A mention is by import, as a site is: the name resolves through the
file's imports to an entry of the table. A name the file imports
from two places, or puts something of its own in too, is not sure. A
name a function is handed or declares, one imported inside another
function, a use captured `@typed` or `@tested`, an assignment's
target and a call are no mention. Where a use is the same place as a
site, the site stands and there is no mention.

How it is told from what is written, with no tree beyond the query:
`UseAs` (`value`, `stored`, `called`, `typed`, `tested`, `made`,
`import`, `looked`) is worked out per use from the captures and the
text beside it (`x = USE`, `USE(`, `USE ==`, `in USE`).

A requirement's break by a mention has a fingerprint of its own (the
site's, with the kind), so a call accepted does not accept a mention
on its line; a call's fingerprint is what it was.

### What is kept

Sites are among what is kept of a file (`effects`, beside its
sources and sinks), and are judged from what the file's tree said as
marks are: a table changed reads no file through again, unless what
changed is which doors are doors by a mention. Mentions are kept
with them (`mentions`, left out where there are none). `flow.effects` answers
with one file's.

## Effect summaries

A function has the effects of what it calls. `flow.summary_start`
takes every effect site up the calls a look follows (imports, a
language server's answers, then names) and says, for each function of
the folder, each effect it reaches: how many calls away the door is,
the chain of calls that gets there, and whether every link of the
chain is **sure**. It says; nothing blocks on it. What is sure here is
what a requirement over capabilities will hold a folder to
(docs/capabilities.md), and what is not sure is counted and never a
reason to stop a commit.

```python
# app/doors.py
def fetch(url):
    return urllib.request.urlopen(url)   # net.http, here: depth 0

# app/client.py
from app.doors import fetch
def get(url):
    return fetch(url)                    # net.http, sure, depth 1

# app/jobs.py
def nightly(worker):
    return worker.fetch("/nightly")      # net.http, not sure: by name
```

**Places.** Effects are summed up for each function that has a name,
and for the top of each file (what is written in no function). A call
or a site belongs to the innermost function with a name that it is
written in: what a lambda or a closure does, the function it is
written in does. A function with a name written inside another is a
place of its own, and the outer one reaches what it does only by
calling it.

**A sure call.** A call is a sure link of a chain when one of these
holds, and the function it is to has a name:

- a language server said what it reaches (`calls`, as `flow.start`
  takes them), and that is one function;
- the file's imports say (`from app.doors import fetch`, or
  `client.get(...)` of a module it imports), the name is imported from
  one place, and the file it names has one function of that name,
  which is no method. The import has to name the file by a path: one
  written from the importing file (`.doors`), the file's path from the
  top of the folder or from beside the importing file, or the end of
  its path in more than one name (`app.doors` for `src/app/doors.py`).
  A single name that only ends the file's path (`import yaml`, with a
  `tools/deep/yaml.py`) may be a library the folder does not hold;
- in Go, the file's import names a package of the folder
  (`store.Load(x)`) that has one function of the name, or a bare name
  is of one function of the calling file's own package; and the name
  the call starts with is nothing a function round the call is
  handed and nothing the file puts a value in;
- in Ruby, it is sent to a constant the folder opens
  (`Billing::Invoice.create(x)`), and that class or module has one
  method of the name of its own, in all the folder;
- it is a bare name (`fetch(url)`), the calling file has one function
  of that name, which is no method, and the name is nothing a
  function round the call is handed and nothing the file puts a value
  in;
- it is a call on the function's own (`self.run()`, `this.run()`,
  `cls.run()`, `Self::run()`), and the calling file has one function
  of that name: a method, written in the class the caller is written
  in.

Every other call a look would follow is followed and is not sure: a
name matched in another file with no import to say so, a name several
functions have, a method of a value (`worker.fetch()`), a bare name
that could only be a method. A name alone is not followed at all
where the file says it is something else: the call is itself a door
(`open(path)` beside a class with an `open` method), or is written as
a call of another module or type (`json.loads` is not the folder's
`loads`), as the census leaves those out.

**A sure site.** A site is sure as its file said (Effects, above),
unless the file's import of the door's package is worked out to be a
file of the folder's: `import random` beside a `random.py`, or
anywhere a `random.py` could be the module meant. Which of the two a
program gets is decided where it is started, so the site is said and
is not sure in a summary.

**The chain.** An effect is sure for a function when there is a chain
from it to a door in which every call is sure and the site is; the
chain kept is then the shortest such. Where there is none, the
shortest chain of any calls is kept and the effect is not sure. A
sure chain is kept before a shorter one that is not. Chains are found
nearest the door first, so a function that calls itself, or one that
calls it back, ends like any other. Each step of a chain says its
file, its function, where the call is and its line, what is called,
the function that was worked out to be, how (`import`, `server`,
`name`), and whether it is sure; the chain ends at the site: the
door's module and name, where it is, and its line.

**Bounds.** A chain is kept with at most `depth` calls (8, or the
folder's `[look] depth`, or what `flow.summary_start` is asked). An
effect further away than that is still said, with the start of its
chain and no door (`cut`), and is not sure. The work is at most two
passes over the folder's calls for each effect, and is bounded (51
million calls looked at, which no folder drift has read comes near);
where it runs out, the effects not yet followed are named
(`unfinished`) and a function has of them only what it does itself.
Either way `truncated` says a bound was met. An effect is never left
out without that being said.

**Crossings and wrappers.** A function's own sites, grouped by the
package the door is of (`urllib` of `urllib.request`; empty for the
language's own names) and by effect, are where the folder's code
crosses its edge there (`crossings`). `callers` is how many calls
elsewhere in the folder are worked out to be to the function, and
`unsure_callers` how many of those are not sure; one with callers is
a `wrapper`.

`flow.summary_poll` answers a page at a time (50 functions unless
asked, at most 500), narrowed by `file`, by `effect` (`net` is every
effect under it), and by `sure`; `counts` says for each effect how
many places reach it surely and how many not, over the whole folder.
`flow.why` answers for one place: of a call, what it reaches, and of
the function round it, each effect with its chain, as steps and as
lines to show:

```
app/api.py:6  profile calls client.get
app/client.py:6  get calls fetch
app/doors.py:9  fetch reaches urllib.request.urlopen: net.http
```

Summaries are worked out from what is kept of each file (its
functions, calls, imports and sites): nothing is parsed again that a
look or a census has read. On sqlmap (584 files, 5,000 functions,
36,000 calls) they take 0.15 s once the files are read, and on a
GitLab checkout (8,300 files, 56,000 functions, 255,000 calls) 0.6 s.

What is not followed, and so is missed: a function handed on and
never called by name (`map(fetch, urls)`), a class made (`Client()`
runs its `__init__`), a call through a value whose type nobody said,
and what runs because a module is imported. What can be sure and
wrong: a method called on `self` that a class written elsewhere
replaces, and a name bound some way a file's text does not show at
its top or in what a function is handed (a loop's name, a `with`).
In Rust a call by a path the folder's modules say (What a path is,
above) is a sure link, as a call by import is; a method of a value is
by name, and so never sure. In Go a method of a value is by name. In Ruby what is called is kept as the method's name alone,
so a call is a sure link only where it is sent to a constant the
folder opens, as above, or to nothing or to `self`: to a function
written at the top of the file, or, from a method, to a method of
the same class of the same kind (`def self.` to `def self.`). A call
sent to anything else (`store.load`) is to a value. What can be sure
and wrong in Ruby: a method of a class's own that a module prepended
to its own replaces.

## Dependencies

`requests.get(url)` is in no table, and it reaches the network. What a
package reaches is worked out by reading it: the package's files are
read with the reader that reads the folder, each function of it is
summed up as a folder's functions are, and each name the folder calls
is given the effects its function reaches. No interpreter is run and
nothing is installed: a package is files. This stands for Python;
JavaScript and TypeScript, Ruby (by the constant a call is sent to)
and the other languages are below.

**Where packages are.** In three places, in this order, and a package
found in one is not looked for in the next:

1. a virtualenv in the folder: any folder at its top that holds a
   `pyvenv.cfg` (`.venv`, `venv`, `env`), and its
   `lib/python*/site-packages` (`Lib/site-packages` on Windows);
2. what the folder's `.drift/flow.toml` lists, each a virtualenv or a
   folder of packages, from the folder:

   ```toml
   [dependencies]
   python = ["../venv", "vendor/site-packages"]
   ```

3. `$VIRTUAL_ENV`, as drift was started with it.

A package is found by the name it is imported by (`yaml`, not
`PyYAML`): a folder `yaml/`, a file `yaml.py`, or a compiled module
`yaml.*.so` there. Its version, and the name it was installed as, are
read from the `*.dist-info` beside it. An import of the language's own
modules (`os`, `json`) is no package, and neither is a module the
folder holds itself at its top or under `src/`. Its `tests` folders
are not read.

**How a package is read.** Every `.py` file of it, by content: what a
file came to is kept as a folder's files are, and what the package
came to is kept under a digest of its files, so a package read once,
by any folder, is not read through again (`flow.store`). Inside it:

- A name is what the package's files export it as: `requests.get` is
  `requests/api.py`'s `get`, through `from .api import get` in
  `__init__.py`. Re-exports are followed through the package and into
  the packages it imports.
- A call is followed where it is written out: to a name the file
  imports, to a function of the file, to a method of the function's
  own class (`self.send`, `cls.build`, `super().send`), and to a
  method of a value whose class is written beside it (`s =
  Session()`, `with Session() as s`, `self.pool = Pool()`, a
  class-level `ConnectionCls = HTTPConnection`). A call into another
  package goes on in that package.
- A call to a method of a value nobody typed (`conn.urlopen(...)`) is
  followed **by the method's name** among the package's own classes,
  and what is reached through it is not `certain`. The methods of one
  name are grouped by the class at the top that first has it: where
  the calling file has such a class, only those are taken; more than
  three groups, or more than sixteen methods, and the call is
  dropped (and counted, `dropped`). The language's own methods
  (`append`, `items`), names a value of the language's own has that
  a class often has too (`get`, `close`, `read`, `write`), and
  dunders are never followed by name. Nothing is followed by name out of the package.
- A call on the function's own (`self.run()`) is also, not
  certainly, to what a class further down puts in the method's place.
- A class the folder calls (`requests.Session()`) has the effects of
  all its methods, inherited ones too: the value is used somewhere,
  and which methods are called on it is not followed. A class made
  inside a package is its `__init__` and no more.
- A class that inherits one of the runtime's doors
  (`class Server(http.server.HTTPServer)`) reaches that door's
  effect.
- A compiled module (`_speedups.cpython-313-x86_64-linux-gnu.so`)
  cannot be read: a name that reaches one has `native`, with the
  module's name as its door.

Each name has, for each effect, the runtime's door it ends at (`via`),
whether it is `certain`, and the calls from the name to the door, to
be read by a person:

```text
main.py:28  relay reaches wrapper.fetch: net.http (read of its package)
wrapper/__init__.py:6  fetch calls fakehttp.get
fakehttp/api.py:10  get calls request
fakehttp/api.py:6  request calls session.request
fakehttp/sessions.py:24  Session.request calls self.send
fakehttp/sessions.py:27  Session.send calls self.adapter.send
fakehttp/adapters.py:9  Adapter.send calls self.connect
fakehttp/adapters.py:14  Adapter.connect reaches http.client.HTTPConnection: net.http
```

A package has `reaches` too: every effect a sure site anywhere in it,
or in a package it imports, has. None of its names can go beyond it.

**In a folder.** Each call of a package's name that reaches an effect
is an effect site of the file it is written in, as a call of one of
the runtime's doors is, with two things more: `origin` (`read`: the
package as installed; `lock` or `declared`: the lock, below; the
table's own sites are `table`) and `certain`. A summary takes them up
the calls with the rest (`flow.summary_start`, `flow.why`), and an
effect reached only through a door that is not certain is not sure.
Where a table's door and a package's name are the same call, the
table's stands. A file read alone (`flow.effects`) has the table's
sites only (`table_only`): a lone file has no folder to say where its
packages are. A file of an open folder whose read of its packages
(`flow.packages_start`) is done, and that is as it was read, has the
package sites that read made too, each with its `origin`, `certain`
and `package` (`{name, version, how}`): the read is used, and nothing
more is read.

**Whether a site holds.** One question is asked of a site wherever
it is to count for more than being said, and it is asked in one place
(`EffectSite::holds` in `engine/crates/drift-flow/src/effects.rs`).
Only a lookup holds: a door of a pack's table, or a person's word.

    holds = sure and (origin is table    and certain
                      or origin is declared
                      or origin is lock     and certain and confirmed)

`sure` is that the call is of the name. `certain` is that what the
package does behind the name was worked out with no link by a name
alone; every door of a pack's table is certain. `confirmed` is that a
person confirmed that effect of the package in `.drift/effects.lock`
(The effects lock, below). So:

- an effect drift read of a package where it is installed now
  (`origin` `read`) never holds: it is a suggestion, said with what to
  run;
- an effect recorded in the lock as drift read it (`origin` `lock`)
  holds only where it is certain and a person confirmed it, by its
  exact name (`drift capabilities confirm PACKAGE EFFECT`). Until
  then it is said, with the command, and does not block. A guess
  (`certain` false) never holds, confirmed or not: a guess written
  down is still a guess;
- an entry a person declared (`origin` `declared`) holds, as theirs.
  A person who knows what a name does, where drift only guessed, makes
  it hold by declaring it: the package's entry written `how =
  "declared"`, with the names and effects they say (The effects lock,
  below), which a rewrite of the lock keeps as written;
- a call of a package a capability claims (`packages`) holds by the
  claim, read or recorded, confirmed or not.

A site that would hold once confirmed (`EffectSite::awaits_confirmation`)
is said so wherever it is said: a requirement's break carries
`unconfirmed`, with the package, the effects and the command, and
does not block.

The ways of a capability count by this (The census over capabilities,
below), and what will block is to ask it too (docs/capabilities.md,
"What blocks, exactly"). A chain inside the folder does not: a
summary's `sure` (Effect summaries, "A sure site") stays the stricter
thing, `sure` and `certain` whatever the lock says, because a chain is
what drift worked out and the lock is what a person recorded.

Nothing of a file's own facts changes, so nothing kept of a file is
read through again because a package was read, and no path changes:
a path is worked out as it was.

**Handed out.** A package's read of the environment is configuration
only where the package hands what it read out of the name the folder
calls. Most packages read the environment for themselves: go-md2man's
`Render` reads `MD2MAN_DEBUG` to decide whether to wrap what renders,
semver reads `NODE_DEBUG` to decide whether to log. Neither gives the
folder configuration, and a second config reader they are not. So of
an `env` effect (and any under it but `env.write`) the read of a
package keeps, at the door and at each call on the way from the name
to it, whether what the door or the call gives back is handed out of
the function it is in, by the names Flow follows (`link.rs`): it is in
what a `return` hands back; or it is put in a member of what the
function calls its own or is handed (`self.home = os.environ["X"]`,
`this.home = process.env.X`, `s.Home = os.Getenv("X")` with `s`
returned), or in a value written out with a brace that is returned or
put in a name (`return &Config{Home: os.Getenv("X")}`); or the
function's body is a value (`lambda: ...`, `(n) => ...`); or, in Rust
and Ruby, the function ends with it (`ENV["X"]` as a method's last
line, `@home = ENV["X"]`). In Ruby what a trailing `if`, `unless`,
`while` or `until` tests is only tested (`return unless ENV["X"]`,
`return false if ENV["X"]`). What is only tested (`if
os.Getenv("X") != ""`), or put in a name that is only tested, is used
inside. An effect reached by certain calls only where something on
the way is used inside is `certain = false` with `inside = true`, in
the read and in the lock (`{ effect = "env", certain = false, via =
"os.Getenv", inside = true }`): said with the reason "used inside, not
handed out", and it never holds. In weighing which capability a call
carries (Capabilities, `weight`), such an effect is weighed only where
nothing else fits, and never outweighs what the call certainly does.
It is by names, roughly, as all of Flow is: a function that hands back
an error it got from a call that read the environment is taken to hand
the read out. The folder's own read of the environment
(`os.environ["X"]` in its files) is a door of the table and is
configuration as before.

**What is missed.** What a package does only when a value says so:
`boto3.client("s3")` builds its client from data, and no network is
found; `sqlalchemy.create_engine(url)` picks its driver by the URL,
and no `db` is found; `click.echo` writes through a value of
`sys.stdout`. What can be wrong the other way: a link by name is a
guess, and a class's union is every method, so `redis.Redis()` is
said to reach what any of its commands may. Every effect of the
network in `requests`, `httpx`, `urllib3` and `redis` is by name
somewhere on its way, and so not certain: it does not hold, read
live or recorded in the lock, confirmed or not, until a person
declares it (Whether a site holds, above). An import written inside a
function is read as one at the top of its file. A person who knows
better says so in the lock.

**Bounds.** At most 200 packages, 4000 files and 64 MiB of a package,
calls followed 12 deep through re-exports; what is left out is said
(`cut`, `truncated`).

**JavaScript and TypeScript.** The same, with Node's rules for where
a package is and what of it is imported (`packages_javascript.rs`).
Nothing is run: not node, not npm, and no install script.

- *Where.* A bare import (`axios`, `@scope/pkg`, `pkg/sub/path`) is
  looked for in `node_modules` from the folder up to the root, the
  nearest first, then in what `[dependencies]` lists, each a folder
  that holds `node_modules` or is one:

  ```toml
  [dependencies]
  javascript = ["../vendor"]
  ```

  and in the `node_modules` of a workspace's packages, three deep. A
  package that is a link (pnpm's `node_modules/.pnpm`) is read where
  the link leads, and kept by its content as any package is. Its
  version is `version` of its `package.json`; one installed inside
  another (`a/node_modules/b`) is found from `a`, is named
  `a/node_modules/b`, and is `indirect`. Node's own modules (`fs`,
  `node:fs`, `http`) are the runtime's and no package; a relative
  import is the folder's own.
- *What of it is read.* Its entries: `exports` (a string, conditions,
  subpaths and `*` patterns; of conditions `import`, `module`, `node`,
  `default`, `require` are taken, in that order), else `module`, else
  `main`, else `index.js`; then every file they lead to by a relative
  import. A package with no `exports` is read whole, its `.js`,
  `.mjs` and `.cjs` (its `.ts` and `.tsx` when it ships no
  JavaScript), but for a minified file nothing of it leads to (a
  build for browsers kept beside the code). `.d.ts` files are not
  read.
- *Minified.* A file with a line of more than 32 KiB, or more than 4
  KiB with 400 bytes a line on average, is minified: it is read for
  what it reaches, up to 1 MiB, and its names are not followed. The
  package is then `cut`, and a name of it that reaches nothing is
  given, not certainly, everything the package reaches (`via` the
  package). A bigger one is not read, and says so.
- *Native.* A package with `.node` files, a `binding.gyp`, `gypfile`,
  or a dependency on a loader of them (`bindings`, `node-gyp-build`,
  `@mapbox/node-pre-gyp`, `@neon-rs/load`) is native where it loads
  one; a name that reaches the load, or a
  package whose entry is compiled, has `native`.
- *Names.* What a file exports, in each form: `module.exports = x`,
  `= function`, `= class`, `= { a, b: c, ...require("./d") }`,
  `= new X()`; `exports.a =`, `module.exports.a =`,
  `Object.defineProperty(exports, "a", { get })`, `__exportStar`,
  `Object.assign`; `export function`, `export class`,
  `export const`, `export const { a, b: c } = x`, `export { a as b }`,
  `export { a } from`, `export * from`, `export * as ns from`, and
  `export default`. What `module.exports =` or `export default` is
  bound to is the name `default`, and a package called itself
  (`axios(url)`, `express()`) is `default`. A class is an ES `class`
  (with `extends`), or a function with `X.prototype.m =` methods
  (`util.inherits`, `Object.setPrototypeOf`, `X.prototype =
  Object.create(Y.prototype)` give its base), or an object written out
  (`const app = {}`, `app.listen = function`). `this.m()` is a
  method of the class it is written in; `new X()` is the class's
  `constructor` and the class's union as in Python. `require` and
  `import` of every form, and TypeScript's compiled
  `__importDefault`, `__importStar`, come to the same package.
- *Missed.* What a package builds at run time: `axios.get` is put on
  an instance by a loop over method names, `express()` returns an app
  whose `listen` is a mixin, `pg.Pool` and `@redis/client` make their
  clients by a factory; `lodash` and other UMD wrappers
  (`(function () { ... }.call(this))`) bind nothing at the top. A
  name of one reaches what is found and no more, and a person says
  the rest in the lock. Which package a name is is worked out for the
  folder, not for each file: a package installed at two places
  under one folder is the one nearest its top.

**Ruby.** A gem is read where it is installed, as a Python package
is, and what is looked up is the constant a call is sent to: Ruby
has no import that says which gem `Faraday` is (`require` loads a
file), so `Faraday.get(url)` is `faraday`'s because `faraday` is the
gem that opens `Faraday`. No `ruby`, `bundle` or `gem` is run.

- **Which gems.** The folder's `Gemfile.lock`: each gem of its `GEM`,
  `GIT` and `PATH` sections at its version (`pg (1.7.1)` and its
  platform builds are one gem). A `PATH` gem inside the folder is the
  folder's own code. Ruby's own gems (`json`, `net-http`, `uri`,
  `logger`, ...) are the runtime's whatever the lock says. With no
  `Gemfile.lock`, a gem is what the folders `[dependencies] ruby`
  lists hold, at its highest version, and that is said (`problems`).
- **Where.** `<name>-<version>` in a folder of gems, the first that
  has it: the folder's `vendor/bundle/ruby/*/gems` (and what
  `.bundle/config` or `$BUNDLE_PATH` sets), what `[dependencies]
  ruby` lists, `$GEM_HOME`, each of `$GEM_PATH`, `~/.gem/ruby/*`,
  `~/.local/share/gem/ruby/*`, rbenv's, rvm's and asdf's, then the
  system's (`/usr/lib/ruby/gems/*`, `/usr/local/lib/ruby/gems/*`,
  `/var/lib/gems/*`). A gem from git is under `bundler/gems/<name>-
  <revision>`. The variables and the home folder are what whoever asks
  says (`Environment`); nothing is read from the process here.
- **Which gem a constant is of.** A call sent to a constant path
  (`Faraday::Connection.new`) whose first name the folder does not
  open itself (a `class` or `module` of its own files, as Ruby looks
  it up from where the call is) is looked for among the gems. A cheap
  pass over each installed gem's `lib` (line by line, kept by its
  files' names and sizes) says which classes and modules it opens,
  and over its C extension (`rb_define_module("Oj")`) which constants
  that defines. One gem opens the path's first name: it is that
  gem's, sure. Several (`Faraday` is opened by `faraday` and by
  `faraday-net_http`): the longest part of the path one of them
  defines decides, where defining is having the file of its name
  (`Faraday` and `lib/faraday.rb`, `Net::HTTP::Persistent` and
  `lib/net/http/persistent.rb`), or failing that opening it. Still
  several, and the call is each one's and not sure. A path the pack's
  table names (`Net::HTTP`, `PG`, `BCrypt::Password`) or whose first
  name is Ruby's own (`File`, `JSON`, `Net`, `String`) is never a
  gem's, unless a longer part of it is defined by one
  (`Net::HTTP::Persistent`). Only the gems that own a constant the
  folder calls are read through, and the gems their calls go to.
- **Inside a gem**, as in a Python package, a link is certain where
  the text says what is called: a call sent to a constant of the gem
  (`Request.get`: its own method, `def self.`, `class << self`,
  `extend self`, `module_function`, by what it is made from, the
  modules it extends, and what a module it takes in extends in its
  `self.included`); a class made (`Client.new`: its `initialize`); a
  call sent to nothing or to `self`, to a method of the same class
  of the same kind, written with brackets or not (`current = http`);
  `super`; and a method of what the class makes (`new.get(*args)`,
  `Client.new(..).get`). By a name alone, and not certain: a method of
  a value (`conn.request`), first among the classes the value is
  named for (`connection_adapter.call` is `ConnectionAdapter`'s), then
  among the gem's methods of that name, the calling file's first,
  with the safeguards Python has (at most 3 families, 16 methods,
  never a method Ruby's values have, never out of the gem); what a
  class hands on (`def_delegators :session, :fetch`, `def_delegator`,
  `delegate :get, to: :client`); and a name a constant does not
  have where the class has `method_missing`. A class's own `new` that
  makes another (`Faraday.new`) takes hold of what it makes, not
  certainly. A call of another gem's constant goes on in that gem;
  one of a class the gem's class is made from outside it
  (`class Client < ::RedisClient`) too.
- **A name the folder calls.** `Const::Path.method` is that method;
  `Const::Path.new` is its `initialize`, certain as each call there
  is, and every other method of the class and of what it is made from
  not certainly, as a constructor in Go or Rust is: what the folder
  calls on what it made is not seen from the name. The chain says so
  (`Webby::Client.new calls Webby::Client#request (of the
  Webby::Client it makes, not sure)`). A class with its own `new` is
  that `new`. A name of a gem with a C extension
  (`ext/*/extconf.rb`, a `.so` or `.bundle` in `lib`) that is not
  written in Ruby (`Oj.dump`) is `native`: certain where only the C
  defines its constant, not certain where Ruby opens the constant and
  the method may be made some other way. The lock writes a name as
  Ruby does (`Faraday.get`, under the package `faraday`).
- **Not installed.** A constant no installed gem opens is `unknown`,
  said by the gem of the lock whose name spells it (`rest-client` of
  `RestClient`, `net-http-persistent` of `Net::HTTP::Persistent`), or
  by the constant where none does. Nothing is guessed of its effects.
  A first name the folder opens or sets anywhere, at any depth
  (`ALL = [...]` in a class), is taken as the folder's and not said,
  as Ruby would most likely find it there.

What is missed, read by hand on faraday, httparty, rest-client, redis,
jwt, dotenv, sidekiq, rack and oj: what a gem decides by data. Faraday
picks its adapter from a registry another gem fills, and builds its
verbs with `class_eval` strings, so `Faraday.get` reaches nothing and
`Faraday.new` only its environment; `Sequel.connect` loads its adapter
by the URL's scheme; redis reaches the network through a driver
`redis-client` picks from its configuration. A call inside a class
that took a module in (`include HTTParty`, then `get "/x"`) is not
looked for; nor is a method made by `define_method`,
`class_eval`, `attr_*`, or a refinement; nor a `Struct.new` block's
methods. A call with no brackets is told from a local name by the
method's text, roughly. Rails is read like any gem: `Rails.logger`
is `railties`'s, and what it reaches is what falls out.

**Other languages.** A language is given packages by a locator
(`Locator` in `engine/crates/drift-flow/src/packages.rs`,
`packages_python.rs` for Python, `packages_javascript.rs` for
JavaScript and TypeScript, `packages_go.rs` for Go, `packages_rust.rs`
for Rust): where its packages are, which import is
which package, which files of one are read, and either the outline of
a file (Python's classes and their bases, what is bound at its top) or
a reading of its own (Go, Rust). A locator may know the folder it is
for (`for_folder`: Go's `go.mod`, Rust's `Cargo.toml` and
`Cargo.lock`), say what a file imports and what a call is of in its
own way (`imports`, `called`: each name said, and as the package's
read has it), read a package itself (`read`), and say how its modules
call themselves and their own (`itself`, `selves`, `makers`), which
pack reads a file (`pack`), what a file hands on (`taken`), and what
beyond its files a read is kept under (`keyed`); each has a default,
which is Python's way. A language whose files do not say by an import
which package a name is of reads its folder its own way
(`read_folder`: Ruby, `packages_ruby.rs`, above), and may say how a
lock writes its names (`name_of`).

### Go

A Go program's modules are read where Go put them, by the same rules
of what holds and of the lock as Python's packages. The lock names a
module by its path, with the version `go.mod` requires (`language =
"go"`, `name = "github.com/go-resty/resty/v2"`, `version =
"v2.17.2"`), and a name the folder calls by its import path and its
name: `github.com/go-resty/resty/v2.New`,
`golang.org/x/crypto/bcrypt.GenerateFromPassword`.

**Which module.** An import whose first part has a dot and that is
not under one of the folder's own modules (each `go.mod` in it, a few
folders deep) is a package of a module: the longest `require` or
`replace` of the folder's `go.mod` files the path starts with, or,
with none, the module its host lays out (`github.com/a/b`, and a
`/vN` after it). Anything else is the standard library's.

**Where it is.** In this order:

1. a `replace` with a folder: that folder (one inside the folder is
   the folder's own code, and not read as a module); a `replace`
   with a version is that module at that version, below;
2. `vendor/<module>` of the folder, with its version from
   `vendor/modules.txt`;
3. what `[dependencies] go = [...]` of `.drift/flow.toml` lists, each
   laid out as `vendor/` or as the module cache;
4. the module cache: `$GOMODCACHE`, else `$GOPATH/pkg/mod`, else
   `~/go/pkg/mod`, as drift was started (read once where it starts,
   never deeper). A module is `<path>@<version>` there, each capital
   of either written `!` and the small letter
   (`github.com/!sirupsen/logrus@v1.9.3`).

The version is the one the folder's `go.mod` requires (since Go 1.17
it lists every module it builds with), else one a module found so far
requires, else the highest in the cache. Two versions of one module
in one folder are one: the folder's.

**What is read.** Only the packages (folders) of a module that are
imported, by the folder or by a module read, and those of the module
they import, found from each file's imports; all of it where nothing
says which. Of each, its `.go` files but its tests (`_test.go`), and
not `testdata`, `vendor`, `examples`, folders that start with `.` or
`_`, or a module inside the module. A file built only for another
system is left out, by its name (`_windows.go`, `_js_wasm.go`) or its
`//go:build` line: what is kept is what is built for Linux or a Mac on
a 64-bit machine with cgo (`linux`, `darwin`, `unix`, `amd64`,
`arm64`, `cgo`, any `go1.N`); every other tag is false, so `!purego`
holds and `appengine` does not. Files for Linux and for a Mac are
both read, and a function written in each is one name with both
bodies.

**How it is read.** A module is one package of the lock, and each of
its folders one module of what it comes to, by import path. A
function is a place (`Get`), a method is `Type.Method`, and a named
type is a class with its methods and what it embeds. Go says the type
of nearly every value, so a call is followed by it, certainly: the
receiver (`func (c *Client)`), what a function is handed, `x :=
&T{..}`, `x := T{..}`, `new(T)`, `var x T`, `x := pkg.NewT()` and `a,
b := f()` by what the function is written to give back, a field of a
struct (and of what it embeds), and a method's result in a chain
(`c.R().Get`). A method of one of the standard library's types is the
table's door when the table names it (`http.Client.Do` on a field
written `*http.Client`): what is `typed = true` in the table, and
never sure in a folder's own file, is certain here, since the type is
written. A call into another package of the module is followed by its
import; into another module, it goes on in that module, as Python's
packages do. Then:

- A call on a value whose type is not written anywhere it is read
  from, or is an interface (`Sender.Send`), is followed by the
  method's name among the module's types, with Python's safeguards:
  those of the calling package first, at most three types and sixteen
  methods, and never a name every value tends to have (`Close`,
  `Read`, `Write`, `String`, `Get`, ...). What it reaches is not
  certain.
- A value at a package's top that a function names (`std.Info(..)`,
  `NewRandomFromReader(rander)` after `var rander = rand.Reader`) brings in what
  was done to make it, not certainly.
- A door handed on and not called (`DialFunc:
  dialer.DialContext`, `Reader: rand.Reader` where the table names
  it) is reached by the function that hands it, not certainly: it is
  called later, by whatever it is handed to.
- cgo (`import "C"`): every call of `C.name` is `native`, by the
  table, and so is what reaches it; the module is `native`.

**Constructors.** A function the folder calls that gives back one of
its module's types (`func New() *Client`, `func Default() *Engine`,
`func Connect(..) (*Conn, error)`) has the effects of that type too:
all of its methods and of what it embeds in the module, as a class the
folder calls has in Python. Go code calls methods on values (`c :=
resty.New(); c.R().Get(url)`), which are no sites in the folder; the
call of `resty.New` is the one there is, and it carries what the
client can do. Which of those methods are called on the value is not
followed, so what the constructor reaches only through them is not
certain (a guess: `huh.NewInput` would otherwise be a sure way to run
a program, by its external editor's method); what its own body does
is certain as each is. The chain says so:

```text
fake.example/fakehttp@v1.2.0/client.go:15  New calls Client.send (of the Client it gives back) (not sure)
fake.example/fakehttp@v1.2.0/client.go:26  Client.send reaches net/http.Client.Do: net.http
```

A function that gives back an interface, or a type of another module,
has its own effects alone. Inside its module, a constructor called is
the function and no more.

**What is missed.** What is called through a function in a field or a
variable (`cfg.DialFunc(ctx, ..)`, a handler registered and called
later), unless the door is handed on where it is read (above); what
an interface with more than three implementations in the module does
(`afero.Fs.Open`: `viper.ReadInConfig` reaches no `fs.read`;
`jwt.SigningMethod.Sign`: `Token.SignedString` no `crypto.sign`);
methods a type gets from a type of another module it embeds; type
parameters; what a method value or a closure passed in does; anything
done by reflection or by `go:linkname`. What can be wrong the other
way: a constructor's type is all of its methods (`gin.Default` is
every method of `Engine`, `RunQUIC` and its ciphers too), said and
never holding since it is not certain, and a value of the module's
own with a door's method name is taken by name.

### Rust

A Rust program's crates are read where cargo put them, by the same
rules of what holds and of the lock as Python's packages. The lock
names a crate by the name its code writes (`serde_json`, a dash as
`_`, a renamed dependency by its new name), with the version
`Cargo.lock` has (`language = "rust"`, `name = "reqwest"`, `version =
"0.12.28"`), and a name the folder calls by its path with dots:
`reqwest.blocking.get`, `postgres.Client.connect`. No `cargo` is run.

**Which crate.** A path the folder calls whose first name is a crate
it depends on, by any of its `Cargo.toml` files (`[dependencies]`,
`[workspace.dependencies]`, and `[target.'cfg(..)'.dependencies]`
whose `cfg` holds, below) or its `Cargo.lock`. A package of the
folder's own (each `Cargo.toml` a workspace lists) and a path
dependency inside the folder are its own code; `std`, `core` and
`alloc` are the table's; a type (`String::new`) is no crate.

**Where it is.** In this order:

1. a path dependency outside the folder: that folder;
2. `vendor/<package>` of the folder (`cargo vendor`), or
   `vendor/<package>-<version>`;
3. what `[dependencies] rust = [...]` of `.drift/flow.toml` lists,
   each laid out as the registry;
4. the registry: each `$CARGO_HOME/registry/src/*/`, else
   `~/.cargo/registry/src/*/`, as drift was started, a crate as
   `<package>-<version>` there.

A git dependency is not looked for: it is unknown, as a crate in no
registry is. The version is the one `Cargo.lock` says the folder's
own packages use, else one a crate found so far uses, else the
highest in the lock or the registry. Two versions of one crate in
one folder are one: the folder's (`wrap` built with `dual` 1.1 is
read with the folder's `dual` 1.0).

**What is read.** The crate's library: its root (`[lib] path`, else
`src/lib.rs`) and the `.rs` files in the folder of it, each a module
by its path (`src/blocking/mod.rs` is `reqwest.blocking`), and a
`mod name { }` in one a module too. Not read: `main.rs`, `build.rs`,
`bin`, `tests`, `examples`, `benches`, a module declared under a
`cfg` that does not hold (`#[cfg(test)] mod tests;`), a file a
`#[cfg_attr(windows, path = "..")]` names, and modules called
`wasm`, `wasi`, `windows` or `win32`, which are most often declared
behind a macro that says so (`if_wasm! { mod wasm; }`). A file a
`#[path]` that holds names is the module it declares. Inside a file,
an item, an `impl` or a module under a `cfg` that does not hold, or
`#[test]`, is left out. What holds is what is built for Linux or a
Mac on a 64-bit machine, every feature on: `unix`, `target_os =
"linux"` or `"macos"`, `target_arch = "x86_64"` or `"aarch64"`, any
`feature`; `test`, `windows`, `doc` and `miri` do not. A `-sys`
crate, and one whose `Cargo.toml` says `links`, is not read: it is
`native`, and so is every name of it the folder calls.

**How it is read.** A crate is one package of the lock. A function
is a place (`get`), a method `Type::method`, and a `struct`, `enum`
or `trait` a class with the methods each `impl` of it writes. A
`pub use` hands a name on (`pub use self::async_impl::Client`), a
`pub use x::*` every name of `x`, and a `type` names another; a
`use` and a `pub use` written inside braces a macro is handed at a
module's top (`if_hyper! { .. }`, a branch of `cfg_if!` that holds)
count as the module's. A path a function calls is written out from
its crate by the file's `use`s (and `crate::`, `self::`, `super::`,
`Self::`), and followed where it is: a function of the crate, a
door of the table (std, `libc`, `ring`, ...: the file's own sites),
or a name of another crate, read on demand as Python's packages are.
A method is followed by the type of what it is called on, as far as
the crate writes it, certainly: `self` and its fields, what a
function is handed, `let x: T`, `let x = T::new()?` by what the
function is written to give back (through `Result` and any `..Result`,
`Option`, `Box`, `Arc`, `Rc`, `Mutex`, `Pin` and their like),
`T { .. }`, `s.parse::<T>()`, and a chain of those
(`ClientBuilder::new().build()`). A method of another crate's type is
that crate's name (`tokio_postgres.Config.connect`). Then:

- A call on a value whose type is not written anywhere it is read
  from (a trait object, a generic `T: Read`, a closure's), and a
  trait's method, is followed by the method's name among the crate's
  types, with Python's safeguards: those of the calling module first,
  at most three types and sixteen methods, and never a name every
  value tends to have (`new`, `clone`, `read`, `write`, `get`,
  `send`, `poll`, ...). What it reaches is not certain.
- A function declared in an `extern "C"` block is `native` where it
  is called.
- A macro of the crate's own that calls a path with the name it is
  handed (`macro_rules! syscall { ($fn: ident ..) => { libc::$fn(..)
  } }`, as mio, socket2 and their like write) is that path where it
  is called: `syscall!(socket(..))` is `libc::socket`, the table's
  door.

**Constructors.** As in Go: a function the folder calls that gives
back a type of its crate (`fn new() -> Self`, `fn open(..) ->
RedisResult<Client>`, `fn get(url) -> Request`) has the effects of
every method of the type's own `impl`s (not of the traits it
implements), not certainly, and what its own body does, certain as
each is. The chain says so:

```text
fakehttp-1.2.0/src/client.rs:19  Client::new calls Client::connect (of the Client it gives back) (not sure)
fakehttp-1.2.0/src/client.rs:36  Client::connect reaches std::net::TcpStream::connect: net.raw
```

So `reqwest::Client::new()` reaches `net.raw` through its connector:
reqwest, hyper-util, socket2, then `libc::bind` in socket2's
`syscall!`.

**What is missed.** Whatever a macro writes, calls or wraps, but the
`syscall!` above: an item written inside a macro's braces is not
read at all (tokio writes most of `tokio::net` inside `cfg_net! {
}`, so `tokio::net::TcpStream::connect` is not found and a chain
through it ends there), nor is a `thread_local!` or a `lazy_static!`
(`rand::thread_rng` reaches nothing), nor what `println!`-like macros
of a crate's own do. What goes through a trait (`tower::Service`,
`AsyncRead`, `RngCore`) beyond the by-name rule; what goes through a
closure, a channel or another thread (`reqwest::blocking` hands each
request to a thread of its own: `reqwest::blocking::get` reaches no
`net`); a trait's default method; a derive; generic code
(`impl<T: Read> ..`); a `cfg` written on a statement or an
expression; a crate's `build.rs` and what it compiles (a crate whose
`build.rs` uses `cc` or `cmake` is `native`, by that alone). Crypto
written in Rust itself (`sha2`, `aes-gcm`, rustls's own) reaches no
door, by the table's design: `sha2::Sha256::digest` is nothing.
What can be wrong the other way: every feature is on, so a crate
built with only one TLS stack is read with each (rustls and
native-tls); files for a Mac are read with those for Linux; and a
constructor's type is all of its methods.

## The effects lock

What a package reaches is one machine's answer until it is written
down. `.drift/effects.lock` is that: the packages a folder uses, what
each was when it was read, and what each name the folder calls
reaches. It is committed, and with it the same commit has the same
answer on a laptop with everything installed and on a machine with
nothing. `flow.lock_write` writes it from a read of the folder's
packages; `flow.lock_read` answers with it. What drift read blocks a
commit only for the effects a person confirmed (`confirmed`, below).

```toml
version = 2

[[package]]
language = "python"
name = "fakehttp"
version = "1.2.3"
digest = "b67f4a35d9e83a3e93f84259d883e43e"
how = "read"
reaches = ["env", "net.http"]
confirmed = ["net.http"]

[[package.name_used]]
name = "fakehttp.get"
effects = [
    { effect = "env", certain = true, via = "os.environ" },
    { effect = "net.http", certain = true, via = "http.client.HTTPConnection" },
]

[[package.name_used]]
name = "fakehttp.helpers.quote"
effects = []
```

It is written one way: packages by language and name, names in order,
effects in order, one effect a line, and nothing of when or where it
was written, so the same packages give the same bytes and a change to
it reads as what changed. A Python package imported by another name
than it was installed as says what it was installed as,
`distributions = ["PyYAML"]` of `yaml`: that is the name a manifest
lists it by (New packages, below). Where several distributions the
manifests list install into one namespace, each is said:
`distributions = ["zope.event", "zope.interface"]` of `zope`. The `digest` is of the files that were read
(their paths in the package and their content) and the names of its
compiled modules. A name the folder calls that reaches nothing is
written with no effects: that it was read and found quiet is known,
too. A name that was not found in the package says `unresolved =
true`.

**What a person confirms.** `confirmed` is the effects of a package
drift read that a person vouches it does, by their exact names (`net`
does not confirm `net.http`): only those of its recorded names'
effects that are `certain` hold (Whether a site holds). drift writes
none of it from a read: `drift capabilities confirm PACKAGE
[EFFECT...]` (`flow.capabilities_confirm`) writes it, and `drift
capabilities unconfirm` (`flow.capabilities_unconfirm`) takes it back;
`drift capabilities review` (`flow.capabilities_review`) lists the
packages whose calls wait for it. Writing the lock again keeps each
confirmation for as long as the package still reaches the effect; an
effect it newly reaches is not confirmed, and is said so:

```text
pg 8.11.0 -> 8.12.0 now reaches fs.write: not confirmed
```

**Layouts.** drift writes `version = 2`. A lock of layout 1, written
before there were confirmations, has no `confirmed`; drift reads every
effect such a lock records as certain, and not only inside, as
confirmed, so a lock an owner sealed blocks what it blocked, and
writes it as layout 2 with those confirmations said. A lock that says
no version is layout 2 where it says `confirmed` and layout 1 where it
does not. Layout 1 with `confirmed` in it is said as wrong (write
`version = 2`), and a layout this drift does not know is refused whole.
A drift from before 0.1.63 refuses a lock of layout 2: it warns,
reads no package from it, and will not write over it.

**What a person says.** An entry with `how = "declared"` is a
person's, for a package drift cannot read or reads wrong:

```toml
[[package]]
language = "python"
name = "boto3"
how = "declared"
effects = ["net.http"]          # every name of it not listed below

[[package.name_used]]
name = "boto3.session.Session"
effects = [{ effect = "env" }]
```

It stands over what is installed, always, and is kept when the lock
is written again (its comments are not: the file is written whole).
It is also how a guess is made to hold. What drift reads of a name
through a link by a method's name is written `certain = false`, and
does not hold however long it stays in the lock (Whether a site
holds); a person who has read the package and knows the name does
it writes the package's entry as declared, and from then on it holds,
as theirs.

**How it is used.** For each package the folder's files import:

- the lock names it: what the lock says is the answer, whether or
  not it is installed, and a site from it has `origin` `lock` (or
  `declared`). If what is installed is another version, or the same
  with another digest, the package is `stale`: said, and the lock is
  used all the same. A name the folder calls that the entry lacks is
  read where the package is installed, and is said
  (`unrecorded_names`);
- the lock does not name it and it is installed: it is read, `origin`
  `read`, and where there is a lock it is `unrecorded`;
- neither: it is `unknown`, and nothing is said of what it reaches. A
  person can declare it.

`flow.packages_start` with `live` reads every installed package
whatever the lock says, for writing the lock again; a person's
entries stand, and so does the entry of a package that is not
installed where it is written. `flow.lock_write` answers with what
changed in words, a line each:

```text
requests was 2.31.0 and is 2.32.3
requests 2.31.0 -> 2.32.3 now reaches fs.write: not confirmed
requests.post is added: net.http
requests.get gains fs.read
single.stamp loses clock
pg: db is confirmed
```

A lock with something wrong in it is used as far as it can be read,
says what is wrong, and is not written over.

The gate reads a folder's packages the same way when the folder has a
lock (`drive::check` in `engine/crates/drift-gate/src/drive.rs`). A
requirement over capabilities blocks a call of a package only where a
person declared it, claimed it, or confirmed the effect
(docs/capabilities.md, "What blocks, exactly").

## New packages

Where a folder says so, a dependency its manifests list that
`.drift/effects.lock` does not record blocks a commit, at its line of
the manifest, whatever drift could read of the package. It is a
lookup: the manifests' text against the lock's, with no package read
and nothing installed looked at, so a commit has one answer on every
machine. An agent that adds a dependency is stopped until a person
records it.

```toml
[packages]
unrecorded = "block"     # or "allow"; left out, it is allow
```

`drift gate init` writes it, unless the folder says otherwise or
`--unrecorded allow` is given; changing it is a change to
`.drift/flow.toml`, which waits for a seal where the folder's
assertions are sealed. A folder that does not say it is as it was.
What breaks is the requirement `New packages are recorded`, one break
for each dependency the lock does not record, known by its manifest
and its name (not its line):

```text
new package not recorded: package.json:23 adds left-pad: run drift capabilities sync, or drift capabilities record left-pad --none
```

A dependency is recorded when the lock has an entry of it of any
kind: read (`drift capabilities sync`), declared, or declared to reach
nothing (`drift capabilities record left-pad --none`,
`flow.capabilities_record`, for a package drift cannot read because it
is installed nowhere it looks). A Python one is matched as Python
matches names (`PyYAML`, `pyyaml`, `py_yaml`), by the entry's name or
by what it was installed as (`distributions`).

The manifests, and of each the program's direct dependencies, not
what only its development or tests need (that is held only as a commit
adds it: What a commit adds, below):

| Language | Manifests | Counted | Not counted |
|---|---|---|---|
| JavaScript | each `package.json` at the top and up to three folders in | `dependencies`, `optionalDependencies` | `devDependencies`, `peerDependencies` (but as a commit adds one: What a commit adds, below); a folder (`file:`, `link:`, `workspace:`, `portal:`, a path) |
| Python | at the top: `pyproject.toml`, `requirements*.txt`, `requirements/*.txt` | `[project] dependencies`, `[tool.poetry.dependencies]`, each requirement | optional dependencies, groups and extras, a requirements file whose name says dev, test, lint, docs, ci or typing, `setup.py`, `setup.cfg`, `Pipfile`, and a manifest below the top (each but as a commit adds one, below); a path or a URL that names no package; `uv.lock` and `poetry.lock` are not read |
| Go | each `go.mod` at the top and up to three folders in | each `require` | `// indirect`, `tool`, a module the folder holds, one replaced by a folder |
| Rust | the top's `Cargo.toml`, its workspace's members, and the crates of the folder its path dependencies name | `[dependencies]`, `[build-dependencies]`, and those of each `[target.*]`, by the name code writes (`serde-json` as `serde_json`) | `[dev-dependencies]`; a crate of the folder |
| Ruby | the top's `Gemfile` and `Gemfile.lock` | each gem of the `Gemfile`, and each of the lock's `DEPENDENCIES` | a gem only in the development or test group, or in an optional one; one from a folder (`path:`, `PATH`); one that is Ruby's own, a default or a bundled gem (`json`, `net-http`), whose constants are the runtime's whatever the lock says |

A manifest is not the folder's under what it leaves out (`ignore`,
`node_modules`, `vendor`), under a hidden folder, or under a folder
whose name says it holds tests, fixtures, examples or what a build
made (`test`, `tests`, `spec`, `testdata`, `fixtures`, `examples`,
`target`, `dist`, `build`, `out`, `venv`, `site-packages`). A gem is
placed at its line of the `Gemfile`, else of the lock.

Recording what the manifests list: `drift capabilities sync` reads
each listed package that is installed, called or not (`flow.packages_start`
with `recording`), and records it as read; what it cannot find is
said, with the command that records it as reaching nothing. Written
again, the lock keeps the entry of a package the manifests still list
though nothing calls it, and drops it once they do not. So a folder
adopted with `drift gate init` and then `drift capabilities sync`
starts with nothing unrecorded but what is installed nowhere.

`flow.packages_poll` says what is not recorded as `not_recorded`, each
at its line; `flow.lock_write` says what is still not recorded once
written; `drift gate status` counts them. The call-level check of a
requirement over capabilities (`no_unrecorded`) is as it was.

### What a commit adds

A package named in a manifest beside what the table above counts is a
new package too, where a commit adds it: a check of a change (`drift
check --staged`, `--commit`, `--base`, the gate's hooks) breaks `New
packages are recorded` at its line when

- a manifest of the tree checked names it, in a place that is not
  counted (the table below),
- no manifest of the commit it is compared with named it, counted or
  not, by its language and its name, wherever it stood, and
- the lock does not record it.

It is the same lookup, made twice: the manifests' text now, the
manifests' text at the base (read from git), and the lock's. Nothing
is installed, read or run, and no name of any package is known to
drift.

| Language | Named, and counted only as a commit adds it |
|---|---|
| JavaScript | `devDependencies`, `peerDependencies` |
| Python, at the top | a requirements file whose name says dev, test, lint, docs, ci or typing; in `pyproject.toml`: `[project.optional-dependencies]`, `[dependency-groups]`, `[build-system] requires`, `[tool.poetry.group.*.dependencies]`, `[tool.poetry.dev-dependencies]`, `[tool.uv] dev-dependencies`, `[tool.pdm.dev-dependencies]` (not the project named for its own extras, `shop[http]`); `setup.py`: the strings written out in `install_requires=`, `extras_require=`, `setup_requires=`, `tests_require=`; `setup.cfg`: those of `[options]` and each extra of `[options.extras_require]`; `Pipfile`: `[packages]` and `[dev-packages]`, but a `path` |
| Python, up to three folders in | all of the above, and `requirements*.txt`, `requirements/*.txt`, `[project] dependencies` and `[tool.poetry.dependencies]` there |
| Rust | `[dev-dependencies]`, and those of each `[target.*]`, but a crate of the folder |
| Ruby | a gem only in the development or test group, or in an optional one, but one from a folder |

What stood is not held against the folder. A development group as it
was when the folder was adopted breaks nothing, in any check; a line
whose version changes adds no name; a name moved from one manifest to
another is not added. `drift check` of a folder with nothing to
compare with (no `--staged`, `--commit` or `--base`; the first commit
of all; `--no-base`), the editor, `drift gate status` and `sync` do not
count these: only what the table of the section above counts is listed
there. So an added package is recorded by `drift capabilities sync`
once the folder's code imports it and it is installed, as any package
the code uses is, or by `drift capabilities record NAME --none`, which
finds its language in these manifests too.

What this does not see:

- **What is worked out.** A `setup.py` whose requirements are a name,
  a call, or a file it reads names nothing: the file is read as text
  and never run. `environment.yml` (conda), `uv.lock`, `poetry.lock`
  and `Pipfile.lock` are not read.
- **A package in no manifest**, there because another brought it, and
  imported directly: no manifest's text says it. That is held at the
  import, not here.
- **A package named long ago and first imported now.** A development
  package that stood at adoption and is imported from application code
  by a later commit adds no name to a manifest. That, too, is the
  import's to hold.
- **Go's `// indirect` lines**, which a change of one direct module
  rewrites by the dozen, and a manifest under a folder that is not the
  program's (above).

## Imports of a package

Where a folder says so, its own code may import a package only where
`.drift/effects.lock` records it (docs/capabilities.md, "Imports of a
package"). It is a lookup of each file's imports in the lock and in
the places of the folder's requirements over capabilities: no package
is read and nothing installed is looked at.

```toml
[packages]
imports = "recorded"     # or "places", or "allow"; left out, it is allow
```

- `recorded`: an import of a package the lock has no entry of breaks
  `Packages are imported where they are recorded`, once a package; and
  an import of a package the lock records as imported only in files
  among a requirement's `only_in`, made outside them, breaks that
  requirement.
- `places`: that, and an import of a package the lock records in one
  file, made in another, breaks `Packages are imported where they are
  recorded`.

`drift gate init` writes `recorded`, unless the folder says otherwise
or `--imports` is given. Under `recorded` a package used in one file
that is no requirement's place can spread to other files unless the
owner opts into `places`. The lock of such a folder says where each
package is imported, written by `drift capabilities sync` and every
other write of the lock:

```toml
[[package]]
language = "python"
name = "requests"
how = "read"
reaches = ["env", "net.http"]
imported_in = ["app/net/client.py"]
```

`imported_in` is the files of the folder's own code that import the
package, from the folder, in order. It is written only of a package
that is held when the lock is written: one imported only in files
among a requirement's `only_in`, and with `places` one imported in a
single file (and in no more than 8). It is left out of every other
package, of a person's entry unless they write it, and of every
package where the folder does not hold its imports (so that a folder that does not is written the lock it always
was, which a drift from before reads). A package with no `imported_in`
is held to no place. What a package is: what the language's locator
says an import is of, not its runtime (the table each locator keeps of
the language's own modules), not a module of the folder's, not an
import written from the importing file, and not a name no registry of
the language could hold (`@/x`, `virtual:x`). A break is `{requirement,
said, file, at, fingerprint, package}` with `package` `{language, name,
import, places, loaded}`: `import` is `unrecorded`, `capability` or
`place`, `places` what the lock records, `loaded` whether a call took
the module in by name. `arch.poll` sums the first and third up last,
as `{name: "Packages are imported where they are recorded", packages:
"imports", imports, broken}`; the second is counted with its
requirement.

## A folder's own rules: .drift/flow.toml

Read over the packs' each time a look starts.

```toml
disable = ["Template rendering"]   # switch rules off, by name
tests = true                       # look through test files too

[[sink]]
name = "Our own shell"
kind = "command"
symbols = ["run_shell", "*.run_shell"]   # no language: every language

[[source]]
name = "The queue"
kind = "queue"
language = "python"                # a query needs a language
query = "(call function: (identifier) @f (#eq? @f \"take\")) @source"
```

A rule of the same name as a pack's takes its place. `flow.mark` adds
a rule that makes calls of a name sources or sinks, and leaves the
rest of the file as it is written. Given `defined`, the rule is tied to
one definition, `defined = { file = "store/db.py", line = 11 }` (the
file from the folder, the line of the function's name from 0), and is
called `run (marked at store/db.py:12)`: a call of the name is its
place only where the look works out that the call is to that function
(by a server, by import, or by name). The mark of the name alone, and
marks at other definitions, are rules of their own.

`[dependencies]` says where the folder's packages are installed, by
language, each a path from the folder (Dependencies, above).
`[packages] unrecorded = "block"` holds the folder to its new packages
(New packages, above), and `[packages] imports` to where its packages
are imported (Imports of a package, above). `[check]` says whether what a check did not
read blocks the commit that adds or changes it (`unread`,
`unsupported`), and whether a check that stopped at a bound does
(`truncated`): each `"block"` or `"say"`, and said only where left
out (docs/gate.md, What a check does not read; `check` of
`flow.config_edit`, `{op, key, block}`).

`ignore` says what is in the folder and is not its own code:

```toml
ignore = ["thirdparty/**", "lib/generated", "!app/vendor/**"]
```

Each entry is a glob from the folder, as `only_in` writes one; one
that starts with `!` says a path is the folder's own. A path is left
out, asked in this order: never, if a `!` entry names it; if an entry
names it; if it is under a directory called `node_modules`, `vendor`,
`third_party` or `thirdparty`, at any depth. drift takes a directory
of one of those four names to hold someone else's code unless the
folder says it is its own, and that holds with no `ignore` written and
with no `.drift/flow.toml` at all. So is a path under a directory
called `.github`, `benches` or `benchsuite`: what builds, checks or
measures the program and is not the program, as its tests are not.
And of a Rust file, the census over capabilities leaves out what is
written for its tests inside it: an item marked `#[cfg(test)]` and a
`mod tests` (or `mod test`) block, whole. A `!` entry that names the
file keeps them.

What is left out is left out of four things and no more: the census
over capabilities (such a file is no way, and is counted in no
capability), a requirement over a capability (with one difference,
below), the functions an effect summary lists and counts
(`flow.summary_poll`, which says how many files as `left_out`; a
`file` asked for by name is answered all the same), and the finding
of the packages a folder imports (what only a vendored copy imports
is not read, and is in no lock). It is still read. A look follows
data into it and out of it as before, a call into it is a call and
counts among a way's callers, and any other requirement is checked in
it as anywhere: the gate does not go by `ignore`, and what a requirement
leaves alone it says itself (`only_in`). `flow.config` says the list.
A drift from before this refuses a `.drift/flow.toml` that has
`ignore`, as it does any key it does not know.

**What is left out, and what the gate still holds.** An entry of
`ignore` is written in a file an owner seals, so what it names is
left out of a requirement over a capability whatever calls it. A
directory's name is not: anyone can make one called `vendor`. So
under a requirement over a capability a file left out only by such a
name (`node_modules`, `vendor`, `third_party`, `thirdparty`,
`.github`, `benches`, `benchsuite`), or as a test, is left out only
while nothing of the folder's own code reaches it
(`drift_flow::left_reach`). It is reached when a file of the folder's
own code, or a file reached so:

- imports it, where the import names that one file: Python's
  `from app.vendor.client import fetch`, `import app.vendor.client`,
  `from .vendor import client`, and a module found by the end of its
  path where exactly one file ends so; JavaScript's
  `require("./vendor/client")` and `import ... from "./vendor/client"`;
- takes it in with no name of its own (`@loaded` of a pack's
  `imports`): `from app.vendor.client import *`, `import
  "./vendor/x.js"`, `export ... from "./vendor/x.js"`; in Rust a
  module it declares (`mod vendor;`), one at a path (`#[path =
  "..."]`) and `include!("...")`, what it writes for its tests apart;
  in Go a package of the folder's own module it imports, whatever it
  calls it (`import _ ".../third_party/wire"`);
- calls what the runtime's table says takes a module in by its name
  or a file in by its path (`[[load]]`, and `path = true`;
  docs/packs.md), handed strings written out:
  `importlib.import_module("app.vendor.client")`,
  `require("./vendor/client").fetch`, `await import("./x.js")`,
  `importlib.util.spec_from_file_location("wire",
  ".github/scripts/wire.py")`, `runpy.run_path(...)`, Ruby's
  `require_relative "../vendor/wire"`, `load`, and `require` of a
  path. A path is from the file's own folder or from the top of the
  folder. A name or a path worked out as the program runs, text that
  is run, and a path only written (`open(...)`) reach nothing;
- or makes a call worked out to be into it by an import, or by where
  the language says names are: a function of a Go package the
  folder's own module names (`example.com/shop/third_party/kit`; the
  files beside it are reached with it, a package being a folder), a
  path in Rust (`crate::third_party::save`), a constant in Ruby
  (`Kit.fetch`, wherever `Kit` is opened). A call told by its name
  alone reaches nothing.

A file reached is the folder's own, whole: its calls are held as any
other file's, the packages it imports are the folder's, and a break
in it says which file reaches it. Never reached, whatever calls
them: what `ignore` lists; a Go file under `vendor/` (Go lets nothing
import a path through `vendor`: it is a package kept by `go mod
vendor`, read as a package and held by the lock); a Rust file of a
crate of its own under such a directory (a `Cargo.toml` between the
directory and the file, as `cargo vendor` keeps one). A package under
`node_modules` asked for by its name is never worked out to be a file
of the folder's, so it stays a package too.

The census, the effect summary and the editor's lists still leave
out by the name alone, so that a real vendored tree does not crowd
them. `drift gate init` lists the `node_modules`, `vendor`,
`third_party` and `thirdparty` directories a folder has when it
adopts the gate in `ignore` (`ignore` of `flow.config_edit`), so that
an owner seals them; `drift gate seal` says an entry added as weaker.

The editor changes the file in two more ways, as text, and likewise
leaves the rest as it is written, comments and all (`FlowRules` in
`Sources/DriftCore/FlowRules.swift`). Taking a mark back takes out
the rule that marking made, which it knows by its `kind = "marked"`,
with the blank line that set it off. Switching a rule off puts its
name in `disable`, after the last name there and laid out as they
are, and switching it on takes it out; a file with no `disable` is
given one above its first rule. A `disable` that is not a list of
names is not written over.

Mark This Definition asks for such a mark with `flow.mark`'s
`defined`, and says "the one in store/db.py" when the answer has
`defined: true`. Only an engine that does not answer so has marked
the name, and then the editor says that instead. Remove a Mark lists
a mark of one definition with where it is, and takes its rule out
with the line that ties it there.

## Architecture rules

A folder can say what it requires of its paths, and where the calls of
a mark may be made, and drift holds the code to it as it is typed. In the folder's `.drift/flow.toml`:

```toml
# What places are for. A mark is neither a source nor a sink.
[[mark]]
name = "Login check"
kind = "auth"
symbols = ["require_login", "*.require_login"]

# What the folder requires.
[[require]]
name = "Handlers check the login before the database"
from = "request"      # sources: a rule's kind or its name, or "*"
to = "sql"            # sinks, the same
through = "auth"      # marks, the same; left out: no path may go at all
message = "call require_login first"   # optional: what to say there

# Every write goes through it, by value.
[[require]]
name = "Every write is encrypted"
to = "datastore"      # no from: every call of the sink
through = "encrypt"
by = "value"          # optional: "call" (the usual) or "value"
```

- **A mark** finds its places as a source or a sink does: by `symbols`
  (calls of a name), by a `query` that captures each place as `@mark`
  (which needs a `language`), or both. A query that captures all of a
  function marks the whole of it: a Python function under
  `@login_required` can be marked so.
- **A requirement** is about the paths, by calls, from the sources
  `from` names to the sinks `to` names. With `through`, each is to
  pass a mark it names. Without, there is to be no such path: "the
  handlers never reach `eval`".
- **A path passes a mark** when, in a function it goes through, it
  leaves that function, or reaches its sink there, by what is written
  after the mark begins. `require_login()` above the call that goes on
  to the database is passed; one under it is not. A mark written
  inside the call or the sink itself (`cursor.execute(escape(q))`) is
  passed. A function marked whole is passed by every path through it.
- **By value** (`by = "value"`), a mark is passed only by what it
  made: the sink is handed the mark's call (`db.save(encrypt(row))`),
  or a name its answer was put in (`sealed = encrypt(row)`, then
  `db.save(sealed)`), by the names a path hands on at each step. A
  function every `return` of which hands back only that
  (`return encrypt(r)`) makes it too. `encrypt(x)` above `db.save(y)`
  is passed by call and not by value. A mark that is not a call (one
  of all of a function) makes nothing that can be told apart, and is
  passed by call even by value. By call is the usual.
- **With no `from`, every write goes through it.** Every call of a
  sink `to` names, whatever it is handed, is to be handed what passed
  a mark `through` names (by call or by value, as above); with no
  `through`, only what is written out. A call handed only what is
  written out is not judged, nor is one handed nothing. What it is
  handed is judged by name, where it is written: a name is what it
  was last put in above it, and what was added to it since; a name
  the function is handed is judged at each call of the function (by
  where it stands among what the call hands, or by its name), up as
  far as a path goes; a function of the folder's is what it hands
  back; a library's is what it is handed, or, handed nothing, what it
  is called on. Is from outside, and breaks it: a source's data, a
  library's call handed nothing (`input()`), and what a function no
  call in the folder hands is handed (a handler's request). The break
  is at the sink, and its path starts where what it is handed came
  from, with the calls down to it.
- **What drift cannot tell is said, not broken.** A field of `self`
  or `this`, a name from another file, a function called some way that
  was not worked out or handed on as a callback (`rows.map(save)`),
  and a sink handed what the mark made beside something it did not
  (`db.save(key, encrypt(row))`: which of the two the requirement is
  about the sink's `argument` says, and without it drift cannot tell):
  the sink is said as uncertain (`uncertain: true`), as information
  and not a warning, and is not counted as broken. Two such sinks in
  one function are two, each known by its turn among them (after a
  write of that function that breaks the requirement, if there is
  one), as two calls of Only Allowed Here in one function are: a second is
  new in a change.
- **What breaks a requirement** is a path that does not. They are
  looked for as they are, not picked out of what Find Flows lists:
  ways that pass the mark are not taken, so a way that does not is
  found however many shorter ones do. The bounds are a look's usual.

In a window, a folder that requires anything is checked when it is
opened, half a second after the typing stops (four seconds at most
while it does not stop), and when a file is saved or the folder
changes. Text that is not saved is read as it is. What breaks a rule
is underlined at the path's sink, or at the call, as a warning is, and is a problem
like any other: F8 goes to it, Show Problems lists it, and it says
which rule and where the path comes from ("Logins are checked: Flask
request data at app.py:7 reaches here by calls, passing no auth"). A
break that is new is said in the status line as it appears, and so is
the last one going. The underline stays on its text as lines are
written above it, and goes with the first check that does not find
the path.

- **Check Rules** (`flow.check_rules`) checks now and lists each
  path that breaks one; choosing one goes to its sink.
- **Mark as a Check...** marks calls of the name at the caret as
  being for something, typed in a word (`auth`), and checks again.

None of this needs the file written by hand. Settings > Architecture
Rules (Cmd+,) shows the marks and the requirements of a folder of the
window in front, a row each:

- **A mark** has its name, what it is for, and the names whose calls
  it is of, with commas between. A mark found by a `query` keeps its
  query as it is written; that is still written in the file.
- **A requirement** has its name, where its paths are from and to,
  what they are to pass, and what to say where one does not. From, to,
  and passing are chosen from the kinds and the names the folder's
  catalog has (`flow.catalog`), the folder's own marks among them, one
  that waits for Apply included; "No mark" is no `through`. What the
  file says that is none of them is still shown, as not known.
- **Add Mark**, **Add Requirement**, and each row's **Remove** add an
  entry under the last of its kind and take one out.
- **How the rules stand** is said over the rows and beside each
  requirement: how many are broken and by how many paths, as the
  window on the folder last checked, and again each time it checks. A
  change that waits has not been checked, and the count says so.

As everywhere in Settings, nothing is written until Apply. Then each
change is made to the file as it is at that moment, as text
(`ArchRuleEdit` in `Sources/DriftCore/ArchRuleEdit.swift`): a value
that changed is written over where it is, and the file's comments, its
order, and every other line stay, so it can be kept by hand and here
both. An entry is known by what it says, not where it is: one that was
changed or taken out by hand meanwhile is left as the hand left it.
The rules are checked as soon as they are written. An entry the engine
would refuse the whole file for (a mark that names nothing to call, a
requirement with no name, two requirements of one name) is not
applied: Apply waits and says what is missing.

By call, a mark on the way is passed whether or not it checks the
data that goes by. By value is by name, as a path is, and proves no
more: a value handed through a field of an object, or a callback, is
not followed. A path that breaks a rule says that calls lead there,
not that data arrives.
A requirement whose `from`, `to`, `through`, or `calls` no rule is
called or is of is said as a problem: it could never be broken.

### Only here

A requirement can say where the calls of a mark are made, and that
they are made nowhere else: "only `app/security/crypto.py` calls a
cipher". Each call made anywhere else breaks it, at the call. It is not
about paths: a call is there or it is not, whatever reaches it, so no
source or sink is needed.

```toml
[[require]]
name = "One way to encrypt"
calls = "cipher"      # marks: a rule's kind or its name, or "*"
only_in = ["app/security/crypto.py", "legacy/sync.py::Vault.seal"]
message = "encrypt with app.security.crypto.encrypt"   # optional
```

- **`calls`** names marks as `through` does: the folder's own, or a
  family (below), so `calls = "cipher"` works in any folder without a
  mark written. One that no mark is called or is of, and that is no
  family, is said, as an unknown `through` is.
- **`only_in`** lists the places, at least one. A place is a glob of
  files from the folder (`*` is any of one name, `?` one character,
  `**` any names; a folder is all that is in it), or one function of
  them, `file::function`. A function's name can be dotted with what it
  is written in, innermost last (`crypto.py::Vault.seal`): the lines
  it is indented under that open a class, a module, an impl, or a
  function name them, and a Go method's receiver does. A call in a
  function written inside the one named is inside it.
- **`from`, `to`, `through`, and `by`** do not go with `calls`: the file is
  refused if they are there, and so is `only_in` without `calls` or
  `capability` (below).
- **What is said** at a call outside is the requirement's `message`,
  or what is called and where it may be: "One way to encrypt: Fernet is
  called here, outside app/security/crypto.py".

Every break, of a path or of a call, has a `fingerprint` that lines
moving do not change: of a path, the requirement and the path's
fingerprint; of a call, the requirement, the mark, the file, the
functions the call is in, and what is called (a second such call in one
function is known by its turn).

**Over a capability.** `capability` in place of `calls` holds what
carries a capability (Capabilities, below) to its places: every call
the folder makes across its edge that carries it, by a door of the
runtime or by a name of a package, is to be made inside `only_in`.

```toml
[[require]]
name = "one way to call out over HTTP"
capability = "http"
only_in = ["app/net/client.py::request"]
message = "Call out over HTTP with app.net.client.request"   # optional
no_unrecorded = true   # optional: a package the lock does not name breaks it too
sealed = ["app/net/client.py::request w1-1-5a0c41d2..."]   # optional: the place held as it is
```

- It goes alone: `calls`, `from`, `to`, `through`, and `by` are
  refused beside it, and `only_in` is required. `no_unrecorded`
  without `capability` is refused.
- Each call breaks it once, where it is, whatever effects of the
  capability it has. What is said is the message, or "one way to call
  out over HTTP: http.client.HTTPSConnection is http here, outside
  app/net/client.py::request"; `arch.poll` gives the break a
  `capability` with the door or package, how drift knows (`why`), and
  the sanctioned ways to `use`, each with where it is defined.
- A call breaks it surely only where it holds (Whether a site holds,
  above): sure, and a door of a table, or a package's name whose
  effect was worked out with no call by a name alone or is recorded in
  `.drift/effects.lock`. Every other call that carries the capability
  is a break that is not sure (`uncertain`), said and never counted.
- With `sealed`, what is at each place it lists is held as it was
  when an owner sealed it (docs/capabilities.md, "Sealing the way
  itself"). An entry is a place as `only_in` writes one and, after a
  space, the fingerprint drift took of it (`drift capabilities
  fingerprint`; `seal_way` of `flow.config_edit`): `w1-`, how many
  definitions it is of, `-`, and 32 hexadecimal digits, of the text
  of every definition of the function in the files the place names
  (with the lines straight over each), or of all of each file for a
  place that is files. A place whose fingerprint now is another, or
  that has none written, breaks the requirement surely, at what is
  there (`drift_flow::sealed_ways`); `arch.poll` gives the break a
  `way`, `{place, stored, now, definitions}`, and that place alone as its `path`. Its
  fingerprint as a break is of the requirement, the place, and `now`.
  `sealed` without `capability` is refused, as is a place written
  twice, or an entry that names no place. Left out, nothing of the
  kind is held. A drift from before `sealed` refuses the file for the
  key it does not know, as it does any.
- With `no_unrecorded = true`, each call outside the places of a
  package the folder imports that the lock does not name breaks it
  too: "unrecorded package loose: run drift capabilities sync", not
  sure where the call is not.
- Of a capability no effect tells (one with `functions` and no
  `effects`: `money`, pointed at), what is held is the calls of its
  `functions` (those pointed at, and the look-alikes confirmed): each
  call worked out to be to one of them outside `only_in` breaks it, as
  a call of a mark does under `calls`. One that is sure (by an import,
  or the one function of the name in its file: Effect summaries, "A
  sure call") blocks; one worked out by its name alone is said and
  not counted. `only_in` is where they may be called from
  (`app/billing/**`), so naming only the sanctioned function there
  would leave every call of it outside. A look-alike that was not
  confirmed is none of its functions and never breaks it.
- A file the folder leaves out (`ignore`, `node_modules`, ...), and
  what a Rust file writes for its tests (`#[cfg(test)]`, `mod tests`),
  is not the folder's edge, and breaks nothing: a requirement over a
  capability leaves out what the census leaves out, asked in one
  place (`Left::in_file`).
- Its fingerprint is of the requirement, the capability, the file,
  the functions the call is in, and what is called, with its turn for
  a second such call in one function: lines moving do not change it,
  and the gate pairs a call whose function was renamed as it does for
  `calls`.

`flow.capabilities_propose` says what choosing ways as a capability's
one way would write and break, writing nothing; `flow.capabilities_promote`
writes it (the capability's `sanctioned` and `packages`, the
requirement, the lock where calls of a package carry the capability
and were only read, and, unless `accept` is false, what breaks it
today in `.drift/accepted.toml`, those not sure of too, `why` "there
when http was given one way"); a second promote of the capability adds
its places to the one requirement. `flow.capabilities_demote` takes the
requirement out and keeps the capability, and says the accepted
entries it leaves behind (orphaned). `drift capabilities choose` is the
same at the command line (docs/gate.md).

**Families, read as capabilities.** A family was a mark the packs
shipped, of a kind a person need not write, that listed the libraries
each language uses most. They are retired into capabilities
(docs/capabilities.md): a call is one of a family because of what it
does at the edge of the language's runtime, read from the runtime's
table (`packs/<language>/effects.toml`) and from the packages the folder
imports (Dependencies, above), and not because its name is on a list.
`calls = "<family>"` works in any folder, with no mark written, and
means the calls that carry the family's capability with one of its
effects:

| Family | Capability | Its effects |
|---|---|---|
| `cipher` | `encryption` | `crypto.cipher` |
| `password-hash` | `hashing` | `crypto.kdf` |
| `hash` | `hashing` | `crypto.digest` |
| `token` | `signing` | `crypto.sign` |
| `random` | `random` | `random`, `random.secure` |
| `sql-connect` | `database` | `db` |
| `http-client` | `http` | `net.http` |
| `subprocess` | `subprocess` | `proc` |

- **Which calls.** A call carries the capability as a requirement over
  the capability says (`Capabilities::carried`: a door of the table by
  its effect, a call of a package's name by the heaviest capability its
  effects fit), and is the family's if an effect of the family's is
  among them. Of `hashing`, a call with a key derivation is
  `password-hash` and not also `hash`. Each such call is a mark of the
  family's kind, at the call, made after the folder's packages
  (`drift_flow::families`, done by `arch.*` and `flow.census_*`), and
  Only Allowed Here, the census and what choosing a way would break go on over
  it as they did over the lists.
- **What it is known by.** A break of Only Allowed Here is known by the
  requirement, the rule's name, the file, the functions it is in, and
  what is called. A mark made of a capability is given the name the
  pack's rule of its family and language had (`Python cipher
  (cryptography, PyCryptodome, PyNaCl)`), so a call the list found and
  the capability finds has the fingerprint it had, and what was
  accepted of it still is. Where a language had two or three rules of
  one family, the effect picks one (`random.secure` is the one for
  secrets), and the break is known by the others too: `arch.poll` says
  it accepted under any of them, by the fingerprint it was accepted
  under. That table is of rule names alone, no library is in it. A
  language that had no rule of a family gives the family's own name.
- **What blocks.** A mark made of a capability holds as its call does
  (Whether a site holds): sure to be the door, and the door's effect
  the table's, worked out by imports alone, or recorded in
  `.drift/effects.lock`. One that does not hold is said and never
  blocks (`uncertain`). A list blocked on a name alone; a capability
  does not.
- **What a list found that a capability does not.** A package drift
  has not read (not installed where the check runs, and not in the
  lock) does nothing drift can see: install it and run `drift
  capabilities sync`, and its calls are the family's again. A library
  that does its work in the language itself (`crypto-js`), a
  declaration that makes a model encrypt later (`attr_encrypted`,
  `has_secure_password`), and a name a file uses without importing it
  are no effect at all; a folder that wants those held writes its own
  mark of the family's kind, which counts as it always did. So is a
  door bound to a name of the file's own by an assignment (`urlopen =
  urllib.request.urlopen`): an assignment is no import, and is not
  followed. A database driver or an HTTP client written in the
  language itself (pg, mysql2, pgx, sqlx, reqwest) reaches a socket,
  which is `network`, not `database` or `http`; Rust's std has no HTTP
  door, so `http-client` finds nothing in Rust. A request made and not
  yet sent (`http.NewRequest`, `Net::HTTP::Post.new`) is no door.
- **What a capability finds that a list did not.** A library no list
  named (`pymssql`), another door of the runtime (`build_opener`,
  `uuid4`, `crypt`, `Process.fork`, RbNaCl's `SimpleBox`), and HMAC,
  which Python's table makes `crypto.sign` (`token`) where the list
  made it `hash` (the other languages' tables keep it a digest, and
  ActiveSupport's MessageVerifier, an HMAC, is `hash` where the Ruby
  list made it `token`). Compared with
  a base, as the gate's hooks and CI compare, a call that was there
  before is not new whichever finds it.
- **Packs that still have the lists** (a pack from before, or a folder
  that keeps its own copy) still make their marks: one at a call a
  capability finds gives way to the mark made of it, which takes its
  rule's name, and one no capability finds stays as the list made it.
- `deserialize` is not retired: loading what is unsafe to load is a
  property of an interface, not an effect at the runtime's edge, and
  the packs still ship its marks (`pickle.loads`, `yaml.load`,
  `Marshal.load`). A family is switched off by its rule's name as any
  rule is, and a folder adds its own families as marks.

A program outside drift asks the same (`arch.start`, `arch.poll`
over the socket, docs/extending.md): an agent that has edited a file
can ask what its edit broke before it goes on. What is asked reads
the files as they are and the open text as it is; nothing is refused
yet on the answer.

## The census

`flow.census_start` says how a folder does each thing today, before
anything is required of it: for each family (the marks of one kind:
`cipher`, read now as its capability, `deserialize`, or the folder's
own) with a call in the folder, every way it is done, the most called
first. It is the census over capabilities (below) in the shape the
family census always had, which the windows read: a family read as a
capability says it (`capability`), and its `libraries` are the rule
names its calls are known by. It is what adopting the
gate starts from (docs/gate.md, `drift gate init`): "encryption is done
four ways" is four entries to read, and one to choose.

- **A way** is a function of the folder's that calls the family
  itself, with the calls it makes (`direct`) and how many calls there
  are of it from elsewhere in the folder (`callers`). One that others
  call is a `wrapper`; the top of a file, and a function nothing
  calls (a handler that calls `Fernet` where it stands), is `direct`.
  A call written in a closure is its function's: the outermost
  function with a name.
- **Callers are worked out as a look works out calls**: by what the
  file imports (in Go by its packages, in Ruby by the constant a
  call is sent to), then by name. A function of the same name that another
  file imports from somewhere else is not a caller, nor is a call
  written as a call of another module the file imports (`json.loads`
  is not `signing.py`'s `loads`) or of another type (`HeaderMap::new()`
  is not `impl Client`'s `new`). The ways drift is sure are called
  come first. A call matched by
  name alone from another file (`vault.seal(x)`), or to a name several
  functions have, is counted and said as not sure (`unsure`): the
  number is to read, and nothing blocks on it.
- **`place`** is the way as `only_in` writes it
  (`app/security/crypto.py::Vault.seal`; the file, for its top).
- **`libraries`** are the rules found, and **`callees`** what is
  called as it is written with how often (`Fernet` 2, `AES.new` 2):
  four ways are often four of those. Each carries **`shown`** beside
  `callee`: the same with what it is sent to, where a language's
  catalog takes a call's name alone as what is called (Ruby's
  `OpenSSL::Cipher.new`, whose `callee` is `new`). `shown` is what a
  window and a message say; a break is known by `callee`, so its
  fingerprint is as it was.
- **`phase`** says what a census under way is doing: `reading` the
  files (`read` of `files`), then `counting` who calls what once
  every file is read, then `done`, or `cancelled`. A window says
  that, and guesses nothing from the numbers: every file read is not
  yet the end.
- Tests are left out unless the folder says `tests = true`, and text
  open and not saved is read as it is, as a look reads.

`flow.census_propose` says what choosing would write, and writes
nothing: for a family and the places chosen (a way's `place`, or
files), a requirement `One way to encrypt` with `calls` and `only_in`
and a message that names the function (`use
app.security.crypto.seal`); a mark of kind `sanctioned` tied to the
definition, when one function was chosen; both as the `edits`
`flow.config_edit` takes; and each call that breaks it today, with the
fingerprint `arch.poll` will give it, so that what is there already
can be accepted (`.drift/accepted.toml`, by `flow.accept`) and only
what is new blocks.
A place that makes no call of the family is refused: every call would
break it. A mark of kind `sanctioned` is the answer, not a family, and
the census leaves it out.

## Capabilities

A capability is a kind of work a codebase wants done one way (calling
out over HTTP, reading configuration, running another program), told
by the effects a place has (Effects, above) and not by a list of
libraries. docs/capabilities.md says what they are for. drift ships a
short list, the same for every language, in `packs/capabilities.toml`
(docs/packs.md):

| Name | Title | Effects |
|---|---|---|
| `http` | HTTP calls | `net.http` |
| `network` | Other network | `net`, except `net.http` |
| `database` | Database access | `db` |
| `config` | Configuration and secrets | `env`, except `env.write` |
| `subprocess` | Subprocesses | `proc` |
| `random` | Randomness | `random` |
| `encryption` | Encryption | `crypto.cipher` |
| `hashing` | Hashing | `crypto.digest`, `crypto.kdf` |
| `signing` | Signing | `crypto.sign` |
| `files-write` | File storage | `fs.write` |
| `clock` | Clock (quiet) | `clock`, except `clock.sleep` |
| `logging` | Logging and output (quiet) | `stream` |
| `files-read` | Files read (quiet) | `fs.read` |

A place **carries** a capability if its effect is one the capability
lists or is under one (`net.raw` and `net.smtp` are under `net`), and
is not one it excepts or under one of those: "other network" is `net`
less `net.http`. A **quiet** capability is one a program does
everywhere by its nature; it is counted like any other and said after
all the others, for a window to fold away.

A folder changes these, and adds its own, in `.drift/flow.toml`:

```toml
# One drift ships, by its name: the keys written here take the place
# of drift's, and the rest stay as drift ships them.
[[capability]]
name = "http"
title = "Calls out over HTTP"
sanctioned = ["app/net/client.py::request"]

# One of the folder's own, told by effects.
[[capability]]
name = "feature-flags"
title = "Feature flags"
does = "check a feature flag"      # after "one way to"
effects = ["env"]
quiet = false

# One no effect tells: a person points at the functions that are it.
[[capability]]
name = "money"
title = "Money arithmetic"
functions = ["app/money.py::add", "app/money.py::Money.round"]
```

- **`name`** is lower-case words with hyphens between. Of a name drift
  ships, `title`, `does`, `effects`, `except` and `quiet` each take
  the place of drift's where they are written, and the capability
  keeps its place in the list. A new name adds a capability after
  drift's: called by its name where it gives no `title`, and left out
  and said (`problems`) if it has neither `effects` nor `functions`.
- **`sanctioned`** are the ways the folder has chosen, each
  `file::function` as `only_in` writes one, or a file for its top. It
  marks those ways in the census, and is what a requirement over the
  capability says to `use`; it holds nothing alone: a requirement
  (`capability =`, Only here, above) does.
- **`weight`** decides which capability a call of a package's name
  carries when its effects fit several: only the heaviest (shipped:
  `http` 100, `network` 90, `database` 100, `subprocess` 80,
  `encryption`, `hashing` and `signing` 70, `files-write` 60, `config`
  50, `random` 40, `files-read` 30, `clock` 20, `logging` 10; 50 where
  none is said). A call that reads the environment and opens a socket
  on its way to HTTP, all of it certain, is `http` alone. What a call does
  certainly is weighed before a guess: where any of its effects that
  fits a capability is `certain`, only those are weighed and carry,
  and a certain one with a heavier guess beside it does not hold
  (`CarriedBy::outweighed`: which is the call's work cannot be told);
  a call whose every effect is a guess carries the heaviest of them,
  and never holds. A call of a door of the runtime carries every
  capability it fits.
- **`packages`** are packages, by the name they are imported by
  (`httpx`, `@scope/pkg`, Go's whole path `github.com/go-resty/resty/v2`),
  whose calls are this capability and no other of what it **`claims`**
  (effects; left out, the roots of its effects: `net` for `http`): a
  call of `httpx` with an effect under `net` is `http` and not
  `network`, whatever weights say. `claims` without `packages` is
  refused. The census and a requirement decide this one way
  (`Capabilities::carried`).
- **`functions`** are the functions a person pointed at, each
  `file::function`, and the look-alikes they confirmed. They are ways
  of the capability whatever they do.
- **`fingerprint`** is what the function pointed at looked like when
  it was (`f1-` and twelve hexadecimal digits: Fingerprints and
  look-alikes, below), written by `flow.capability_define`. The census
  says whether it has changed since; anything else is refused.
- **`dismissed`** are look-alikes a person said are not ways of it,
  each `file::function`: never suggested again, wherever their lines
  move.
- **`dismissed_packages`** are packages, by the name they are imported
  by, that a person said are not this capability's: never suggested
  for it again (Unclaimed packages, below).
- **`words`** are words a package's own names use for this kind of
  work (shipped: `query`, `sql`, `execute`, ... for `database`;
  `encrypt`, `decrypt`, `cipher`, ... for `encryption`; `hash`,
  `digest`, `sha`, ... for `hashing`): what Unclaimed packages, below,
  looks for, and nothing else. Of a name drift ships, a folder's take
  the place of drift's.
- **`may_be`** are effects of other capabilities that may be this
  one though no table says so (shipped: `net.raw` and `proc` for
  `http`, `proc` for `network`): a call of such a door outside the
  places a requirement over this capability lists is said as not
  sure, and never blocks (docs/capabilities.md, "What may carry
  another"). Of a name drift ships, a folder's take the place of
  drift's: `may_be = []` says none.
- A capability that is wrong refuses the file, as any entry does: a
  name that is not such a name, two of one name, an effect that is
  none, something excepted that is under none of the effects, an empty
  place, a key that is not one of these.
- **A drift from before capabilities refuses a file that has a
  `[[capability]]` table**: it reads `.drift/flow.toml` strictly, and
  a table it does not know is an error for the whole file ("unknown
  field `capability`"). Its `drift check` then cannot say (exit 2),
  so every drift that checks a folder (each person's, and CI's) has to
  be this one or later before a folder writes one.

`flow.config` says the capabilities as they stand (`capabilities`,
each with `folder` where the folder wrote or changed it), and
`flow.config_edit` writes them as it writes the rest, leaving every
other line as it is: `capability` puts one (the table then says what
the entry says, and a key the entry leaves out is taken out), under
the last one, or changes the one called `was`; `uncapability` takes
one out; `sanction` sets the sanctioned ways of one and leaves the
rest of it, making a table with only the name for a capability drift
ships that the folder has said nothing of, and taking the line out
(and such a table with it) when handed no places; `confirm` puts a
look-alike among a capability's `functions` (once) and out of its
`dismissed`, and `dismiss` puts one among its `dismissed` (once);
`claim` puts a package among a capability's `packages` (once), out of
its `dismissed_packages`, and what it is handed among its `claims`, and
`dismiss_package` puts one among its `dismissed_packages` (once).

## The census over capabilities

`flow.capabilities_start` says every way a folder does each capability
today. It is the census (above) taken over capabilities instead of
families, and what choosing a sanctioned way will start from; the
family census and its commands answer as they did, each retired family
read as its capability (Only here, "Families, read as capabilities").

- **A way** is a function of the folder's, or the top of a file, with
  a site of its own that carries the capability: its own call of a
  door, not one it reaches through the functions it calls. It is where
  the folder's code crosses its edge for that kind of work. Its
  `place` is as `sanctioned` writes it.
- **Named, not called.** A capability that has a way says the
  mentions of its doors too (Effects, Mentions): `mentions` (how
  many), `mentions_sure` (how many would break a requirement outside
  its places) and `mentioned`, each `{file, at, text, indent, kind,
  door, sure}`. All three are left out where there are none. `drift
  capabilities` prints them as "named, not called".
- **What it goes through** (`via`) is the package its doors are of:
  `urllib` for `urllib.request.urlopen`, `http` for
  `http.client.HTTPSConnection`, and nothing for the language's own
  names (`open`, `fetch`, `ENV`). With it go the language (by its
  family: `javascript` for TypeScript too) and where the door comes
  from: `own` (one of the language's own names), `runtime` (its
  runtime or standard library), `native` (a compiled package the
  boundary table names, such as `psycopg2`), or `pointed` (a function
  a person pointed at). Ways are grouped by these three. A function
  that crosses through two packages is two ways, one in each group.
- **Through a package.** A call of a name of a package the folder
  imports (`requests.get`), read where it is installed or recorded in
  the effects lock (Dependencies, above), is a site as a call of the
  runtime's door is. Its way goes through that package: `via` is the
  name it is imported by, `from` is `package`, and `version` is the
  package's where one is known. Each such site says its `origin`
  (`read`, `lock`, `declared`), whether it is `certain`, whether it
  `holds`, and its `package` (`{name, version, how}`); a door of a
  pack's table says none of these, and is as it was. This is so for
  Python, the one language with a locator. `flow.capabilities_start`
  reads the folder's packages as `flow.summary_start` does (there is
  one way a folder is read for its effects), and handed a summary it
  uses that summary's.
- **Who calls it.** `callers` is how many calls elsewhere in the
  folder are worked out to be to the function, `unsure_callers` how
  many of those are not sure, and `caller_files` how many files they
  are in, as Effect summaries count them. One with callers is a
  `wrapper`, and the rest are `direct`. That says the function is
  called, not what for: a function that reads the clock in passing and
  is called everywhere is a wrapper of the clock by this count.
- **Who reaches it.** `users` is how many functions (and tops of
  files) reach the way through any number of calls: its callers, their
  callers, and so on. `unsure_users` of them reach it only through a
  call that is not sure, and `user_files` is how many files they are
  in. It is how far a way has spread, and what would have to change if
  another way were chosen. Where many calls are matched by name alone
  the number that is not sure is large, and is to be read as such.
- **Sure.** A way's `sure_sites` are its sites that hold
  (Dependencies, "Whether a site holds"): sure to be the door, and
  what the door does either worked out with no link by a name alone
  or in the effects lock. `sure` is whether all are. For a door of a
  pack's table that is a sure site as Effect summaries say one ("A
  sure site"). For a name of a package it is the difference a lock
  makes: `requests.get` reaches the network by a method's name
  somewhere inside `requests`, so read live its way has no sure site
  and is ranked with those that have none; with `.drift/effects.lock`
  written, the lock is the record, the site holds, and the way counts.
  A site whose door's package is a file of the folder's own (`import
  random` beside a `random.py`) never does. A function pointed at has
  no sites and is what a person said.
- **The order of capabilities** is by spread: the ways with a sure
  site (and those pointed at), most first; then how many things they
  go through; then how many files; then every way; then the order of
  `packs/capabilities.toml`. The quiet ones come after all the others,
  in the same order among themselves.
- **The order of ways** in one capability: the sanctioned ones; then
  the program's own ways, and after them, in the same order among
  themselves, those under a tooling folder at the folder's top
  (`script/`, `scripts/`, `tools/`, Go's `hack/`; not where the
  folder's `ignore` says the directory is its own): tooling folders
  are listed last, and are left out of nothing, so a call there is
  still a way and still breaks a requirement. Within each: the ways
  with a sure site, by how many files have a sure call of
  each, then by how many sure calls there are of each, then by all
  calls, by users, and by sites; and last the ways none of whose sites
  is sure, however many call them. Files come before calls because a
  way called from many files is the folder's habit, and one called
  many times from one file is that file's.
- **Pages.** A folder can have hundreds of ways of one capability, so
  each capability comes with at most `limit` of them (10 unless
  asked, at most 200), grouped, with how many `more` there are;
  `capability` with `offset` asks for the rest of one. A group says
  how many ways go through it in all (`total`), on the page or not. A
  way's chains (`flow.why`'s, one for each effect of its sites) come
  only with `chains`.
- **What is read.** Tests are left out unless the folder says
  `tests = true`, and text open and not saved is read as it is, as a
  look reads. Handed a `summary` that is done, the census reads
  nothing and sums nothing up again: it counts the ways in what that
  summary read.
- **What is left out.** A file that is not the folder's own code
  (`ignore`, and a directory called `node_modules`, `vendor`,
  `third_party`, `thirdparty`, `.github`, `benches` or `benchsuite`:
  A folder's own rules, above) is no way and is counted in no
  capability, nor is what a Rust file writes for its tests
  (`#[cfg(test)]`, `mod tests`). It is read, and a call from it
  to a way is one of the way's callers.
- **`phase`** is `reading`, then `packages` while a package is read,
  then `counting` (the effects summed up, then the ways), then `done`,
  or `cancelled`.

It is a query over what summaries hold. On a GitLab checkout (8,464
files read) the folder is read and summed up in 19 s from nothing, and
the census over that takes 0.02 s; on sqlmap (597 files) 0.025 s.

What it gets wrong, read by hand on flask, sqlmap, juice-shop and
that checkout:

- **Libraries are seen for Python only.** GitLab's HTTP is three ways
  through `Net::HTTP`; what goes through a gem is not there, and nor
  is what goes through an npm package or a Go module, until each has
  a locator (Dependencies, "Other languages"). sqlmap reaches
  `urllib` through a module of its own (`thirdparty.six.moves`), so
  its HTTP is four ways, none sure.
- **Code that is not the program's.** `examples/` is counted as the
  program is, and `scripts/` (with `script/`, `tools/`, `hack/`) is
  counted and listed last. Vendored code under a directory of one
  of the four names is left out, and so are JavaScript's `test/` and
  `tests/` folders, which the pack now calls tests; a copy kept under
  another name needs an `ignore`.
- **A wrapper is a function with callers.** See "Who calls it".
- **Configuration is everywhere.** The environment is read in many
  functions that are each called once; the count is true, and the
  ways worth reading are the first few.

## Fingerprints and look-alikes

Some kinds of work have no effect to tell them by: money arithmetic,
validation, a feature-flag check, authentication in one framework, a
retry loop, paging. A person points at the function that is the way
(`flow.capability_point`, then `flow.capability_define`), and drift
takes its fingerprint and finds the functions shaped like it. Those
are **look-alikes**: suggestions, and nothing more. A look-alike is
never a way of a capability, never counted in `ways_total` or
`ways_sure`, never a break of any requirement, and never blocks. The
same finds a second retry loop written round another HTTP client:
it is a look-alike of the sanctioned way even though it is no wrapper
of it.

**A fingerprint** is worked out from what the read of a file already
holds (its functions, calls, imports and text) and from the effect
summaries: nothing is parsed again, and nothing more is kept in the
Flow cache. It has four parts.

- **Effects**: each effect the function reaches (Effect summaries,
  above), the sure ones and the rest apart.
- **Shape**: its parameters, without a receiver (`self`, `cls`,
  `this`), each name in lower-case words joined by `_` (`maxRetries`
  and `max_retries` are both `max_retries`); whether it hands a value
  back (`return` and something after it on its line; a JavaScript
  arrow whose body is no block; Rust's `->`; what Go writes after its
  parameters; every Ruby method); whether it is `async`.
- **Callees**: the functions of the folder its calls are surely worked
  out to be to, by place, and the name each of its calls ends in, in
  lower case, with the package where the file imports what the call
  starts with (`requests.get` is `get` of `requests`).
- **A normalised body**: the function's text as tokens. Comments and
  space are dropped, and a Python docstring; a string is `S` and a
  number `N`; keywords, operators and brackets are kept as written;
  each name the function is handed or puts a value in (its
  parameters, and a name written to: `x =`, `a, b =`, `let x`, `for x
  in`, `as x`, `|x|`, `x =>`, `catch (e)`) is `$1`, `$2`, ... in the
  order each is first used; its own name is `F`; a module the file
  imports whole, where a name is taken from it (`requests` of
  `requests.get`), is `M`; and every other name (what it calls, a
  member after `.`, a type) is kept. The tokens come from a small
  reader of each family of languages (what a comment and a string
  are, its keywords), not from the tree. From them, the set of the
  body's **k-grams**: each 5 tokens in a row, hashed with its `$n`
  numbered again from 1 inside the window, so that one more local
  early on does not change every window after it.

A body under 24 tokens is **trivial** (a getter, a one-line
delegation): it is not compared, has no look-alikes, and is none.
Every number is fixed arithmetic on the text (FNV-1a of each token,
SplitMix64's finish to mix a window, a fixed MinHash), so a
fingerprint is the same in every run and on every machine, and after
a file's scan is written to the cache and read back. Its `id`, `f1-`
and twelve hexadecimal digits, is the number of the normalised body,
the count of parameters, and whether it returns and is async: renamed
copies have one `id`, and `flow.capability_define` keeps it as
`fingerprint`, so a later census can say the function changed shape.
The `f1` is the recipe; a change to it changes the version.

**The score** of two functions, from 0 to 1, weighs four parts:

| Part | Weight | What it is |
|---|---|---|
| Body | 0.55 | the k-grams both have, over those either has |
| Callees | 0.2 | the names called and functions surely called by both, over either |
| Effects | 0.1 | the effects both reach, over either |
| Shape | 0.15 | the mean of: as many parameters (a half for one more or less), how alike the words of their names are, both or neither return, both or neither async |

A part neither function has (no calls, no effects) is left out and the
rest weigh as much between them. A function is **suggested** where it
scores at least 0.6 and their bodies are at least 0.3 alike; at least
0.8 where neither calls anything, and 0.9 where either is a
constructor (`__init__`, `initialize`, `constructor`): constructors
that keep what they are handed are alike by their nature. Each comes
with what they share, in words: "the same normalised body" or "bodies
73% alike", "both loop", "both catch an error", "both call `get`,
`sleep`", "both reach net.http", "the same 3 parameters (url,
attempts, delay)", "both return a value".

**What is never suggested**: the function itself, a function it is
written in or that is written in it, one that calls it (a caller is a
user of the way, not another way of it), a trivial one, what the
folder leaves out of its ways (`ignore`, `node_modules`, `vendor`, and
the like), test files where the census leaves them out, and of a
capability, its own `functions`, `sanctioned` and `dismissed`.

**Fast.** The census over capabilities takes every function's
fingerprint once, as it counts, with a MinHash of its k-grams in 64
numbers put in 32 bands of 2: a function that shares a band with the
one asked about is a candidate, and only candidates are scored
exactly. On the GitLab checkout (8,462 files, 51,543 functions) that
takes 2 s once the folder is read and summed up, and a look for one
function's look-alikes about 0.3 ms; on sqlmap 0.3 s
and 0.15 ms (a release build, on a machine shared with other work).

**In the census.** A capability whose `functions` or `sanctioned` name
functions of the folder has, in `flow.capabilities_poll`, its first
five look-alikes (`lookalikes`, each `suggested: true`) and how many
more (`lookalikes_more`), left out where it has none; and, where the
folder keeps a `fingerprint`, `fingerprint` as `{stored, now,
changed}`. A person confirms one (`confirm` of `flow.config_edit`: it
is put among the capability's `functions`, and is a way pointed at
from then on) or dismisses it for good (`dismiss`: it is put in
`dismissed`, by place, so a line moving keeps it dismissed).

**Pointing.** `flow.capability_point` takes a place and answers the
function round it: its fingerprint, the capabilities its effects fit
(by the rule a call of a door carries a capability by: Capabilities,
above; quiet ones last, then those reached surely, then the heaviest)
with their first ways, the capabilities that name it already, and its
look-alikes, a page at a time (`flow.capability_lookalikes`). It
answers from a census that is done and reads nothing again: handed a
`workspace` with none, it sets one going and answers with its number.
`flow.capability_define` makes the function the sanctioned way: of
the heaviest capability its effects fit that is not quiet, as
`sanction` writes it; or, where none fits or it is asked (`new`), a
`[[capability]]` of the name given with the function as its
`functions` and `sanctioned` and its `fingerprint`. It says which it
did (`sanctioned`, `defined`, or `pointed` where the folder had a
capability of that name). `drift capabilities point FILE:LINE` says
the same at the command line (docs/gate.md).

What it gets wrong, read by hand on flask, sqlmap, juice-shop and the
GitLab checkout (64 suggestions, at 0.6 and over):

- **Families of small functions match each other**, rightly: Flask's
  `Scaffold.get` and `post`, sqlmap's `_u8` and `_u16` in four files,
  juice-shop's Angular services' `get` and `getById`. They are look-
  alikes; whether they are other ways of one thing is the person's to
  say, and dismissing is for that.
- **Ruby's methods all return**, so shape says little between them.
- **A constructor or a predicate with no call** was the noise before
  the floors for bodies with nothing called and for constructors.
- **What tells a local is what is written to it**, by the text: a
  name bound some other way (a pattern in a `match`, a `with` in
  Ruby) is kept by its name, and a renamed copy then looks less alike
  than it is.

## Unclaimed packages

Some libraries are written in the language itself, and no effect puts
them in their capability. A database driver of that kind (a pure `pg`,
`mysql`, Go's `pgx`, Rust's `sqlx`) reaches only a socket, so its calls
are other network; a cipher of that kind (`crypto-js`, RustCrypto, Go's
`x/crypto`) reaches no door at all, so its calls are nothing. A folder
says what such a package does by claiming it (`packages` of a
`[[capability]]`, Capabilities, above), and the census says which
packages might want a claim: **unclaimed packages**. Like look-alikes,
they are suggestions and nothing more: never a way, never counted in
`ways_total` or `ways_sure`, never a break, never blocking.

**Which are suggested.** A package the folder's own code imports and
calls (code left out of the ways is not counted), read where it is
installed or recorded in the effects lock, whose calls, weighed as the
census weighs a call of a package (`Capabilities::carried`), carry
either

- no capability but those under `net` and not `net.http`: it
  **reaches only a socket** ("reaches only a socket", or "...through a
  call worked out by a method's name" where no link to the socket is
  sure); or
- no capability that is not quiet: it **reaches no door** ("reaches no
  door: code of its own").

Not one a capability already claims, one whose calls carry another
capability (an HTTP client is HTTP already), one a person declared in
the lock, a compiled one, one known by no lock and not installed, nor
one whose every name the folder calls was not found in it. A file of
the folder's own is no package, and never suggested.

**What it could be claimed for.** Each capability that is not quiet,
told by an effect, not one the package's calls carry already (nor,
for a socket, another under `net`; nor, for what reaches no door, one
of the network, HTTP or other: what calls out reaches a socket, and
drift would have read it), and not one that has the package among its
`dismissed_packages`, is looked for in what the package
says of itself: the names its own code defines as drift read it (its
functions, methods and classes: `Client.query`, `AES.encrypt`), and
the names of it the folder calls. Each name is split into lower-case
words (`queryStream` is `query` and `stream`, `HmacSHA256` is `hmac`
and `sha256`), and a capability's word is said by a word that is it,
or it with a number after it (`sha256` of `sha`) or one of a few
endings (`s`, `es`, `ed`, `er`, `ers`, `ing`, `ion`, `ions`, `or`,
`ors`: `encrypted`, `signer`; not `signal`). The words are the
capability's `words` (Capabilities, above), kinds of work and never
names of libraries. A capability any of whose words a name says is
offered (of a package that reaches no door, where two of its names or
more say them: one word alone is too little), the one most of its
names say first, then the heaviest.
A capability is offered too where the package's own files write the
constants of an algorithm or a wire protocol that tell it (Constants
as evidence, below): SHA-256's round constants say hashing, Postgres's
startup codes say database, whatever the names say. Such evidence is
enough alone, for a package that reaches no door too, and what it
tells is offered first.
Where neither its names nor its constants say anything: a package that
reaches only a socket is offered every capability as heavy as other
network or heavier (HTTP, database) with no words, as a guess; one
that reaches no door is not suggested, as nothing says what it could
be.

**The order** is: those whose files carry constants that are evidence
of what they are offered for first; then those whose names say a
capability's words before those that say none; among them, one that
reaches no door and is called from one file only after the rest; then by how many files call
it, then how many calls there are, then how many of its names say the
words, then the language and the name. So a cipher of its own called
from one file does not rank high, and a driver called from twenty files
does.

**Claiming.** `flow.capabilities_claim` writes the package among the
capability's `packages`. Where the census read that its calls reach a
socket, it writes `claims` too: the capability's own (the roots of its
effects, `db` of `database`, or what it claims already) and the
socket's (`net`), so that its calls carry the capability and not other
network. A package that reaches no door has no effect to claim it by,
so a claim of one stands for the capability's own effect: each call of
a name of it that is a site of nothing is made a site of the first of
the capability's effects its claims cover (`crypto.cipher` of
`encryption`), declared, as what a person says of a package is
(`Packages::claim`, done wherever the folder's packages are made sites
of its files: a summary, the census, and a check). It holds where the
call is sure to be of the name, and a requirement over the capability
holds it as any other way; it needs the package neither installed nor in
the lock where a call of it is known by the file's imports (Ruby's
gems are known only where installed or locked). A package
claimed by two capabilities (a cipher and a digest in one) makes each
call of it a site of both.

**Dismissing** writes the package among a capability's
`dismissed_packages` (`dismiss_package` of `flow.config_edit`); it is
not suggested for that capability again, and not at all once every
capability it was suggested for has it.

`flow.capabilities_poll`, asked of all capabilities, says the first
five (`unclaimed`, each `suggested: true`) and how many more
(`unclaimed_more`), left out where there are none;
`flow.capabilities_unclaimed` pages through all of them. Each says
`{language, package, version, how, reaches, known, effects, certain,
files, calls, names, first, could, constants}`, and each of `could`
`{capability, title, words, names, claims, constants}` (the names of
the sets that suggest it); `constants`, left out where there are none,
is the evidence for what it is offered for, each `{set, capability,
found, needed, of, file, line, said}` (Constants as evidence, below).
In the same way the
poll says the first five packages whose calls wait for a person to
confirm what drift read of them (`unconfirmed`, `unconfirmed_more`),
and `flow.capabilities_review` pages through them: those the folder
calls whose names reach, certainly and not only inside, an effect a
call of them carries a capability that is not quiet by, which no
person confirmed, ranked by files and then calls, each `{language,
package, version, how, recorded, effects, confirmed, files, calls,
first, command, constants}` and each effect `{effect, capabilities,
via, chain, names, files, calls}`; `constants` is the package's
evidence, said next to what drift read for the person who confirms it,
and never blocking. `flow.packages_poll` says it of each package read
too.

Read on juice-shop with its packages installed (`npm install
--omit=dev`, 586 packages, the first 200 read): 13 suggested, from 22
before what reaches no door was kept from the network's capabilities
and held to two names. Right, or near enough to show: `jsonwebtoken`,
`jws` and `otplib` as signing, `sequelize` and `marsdb` as database
(sequelize reaches its driver by data), `proxy-agent` (a socket) as
HTTP, `unzipper` as encryption (it decrypts zips). To dismiss:
`ethers` offered database first (127 of its names say `transaction`
or `query`), `prom-client`, `zod`, `ai` and `winston`, whose names say
`hash`, `sha`, `execute` or `query` in passing, and `socket.io` (a
socket, offered HTTP).

What it gets wrong:

- **Words are evidence, not proof.** A package whose names say
  `query` may query anything; one that says `sign` may sign in a user.
  The person claiming decides.
- **A package with many names says many words.** Its own code read
  whole, a large framework says a little of everything; what the
  folder calls is in it too, and its spread decides the order before
  the words do.
- **What reaches no door reaches no door.** A helper library that
  says no capability's words is not suggested, whatever it does,
  unless its files carry a set of constants (below).

### Constants as evidence

Words say what a package is called; constants say what it computes.
An algorithm or a wire protocol has numbers and strings its code
cannot help writing when it does that work itself, in any language:
SHA-256's 64 round constants, the AES S-box, Blowfish's P-array,
ChaCha's `expand 32-byte k`, Postgres's SSL request code `80877103`,
MySQL's `mysql_native_password`. A digest written in JavaScript
reaches no door and a driver written in Python reaches only a socket,
so effects do not say what either does; its constants do. They are
evidence for a suggestion and nothing more: never a way, never a site,
never counted, never a break, never blocking.

**The sets** are `packs/constants.toml`, one for every language
(docs/packs.md, constants.toml): each has a name, the capability it
tells, its values (integers, strings, or a table matched as a run),
and how many must be written (`at_least`) so that one common number
never counts. They are kinds of work and protocols, never names of
libraries: a set is what every library that does the work writes.
The sets shipped are the round constants and initial values of SHA-1,
SHA-256 and SHA-512, the MD5 sine table, the magic text of bcrypt (as
a string, as words, as bytes), the AES S-box, inverse S-box and
T-tables, Blowfish's P-array, ChaCha's and Salsa20's constant words
and strings, the Mersenne Twister's constants, Postgres's startup
codes, MySQL's auth plugins and handshake flags, MongoDB's opcodes,
SQLite's file header and schema tables, and Redis's error replies.

**What is read.** The literals of a package's own files, as the
package's reader reads them (Packages, above), so nothing more is
parsed: each pack's `[literals]` names the kinds of node its grammar
writes an integer or a string as (docs/packs.md), and a file's are
matched as it is scanned, kept with what is kept of the file. An
integer is matched however its language writes it: in any base, with
`_` between digits, with a type after it (`u32`, `n`, `L`), as a
string of hex (`"0x428a2f98"`), or with a minus before it as its 32-
and 64-bit two's complement; a 64-bit value of a set that says
`halves` also where its two 32-bit halves are both in one file (how
JavaScript writes SHA-512). A string is matched by the text inside its
quotes, whole. A table is matched only as a run of its values one
after another in one array literal, with nothing but commas and blanks
between: each byte of an S-box is a small number every program writes,
and only the run says anything. Each value counts once in a package,
wherever it is; a set counts where `at_least` of its values (or a run
that long) are in the package's own files, and its `with` too. The
evidence names the file with most of them and the first line there:
"contains 64 of 64 SHA-256 round constants (sha/index.js:40)".

**Where it shows.** Of each package read (`flow.packages_poll`'s
`constants`); of each unclaimed package, for what it is offered
(above); and in `drift capabilities review` and
`flow.capabilities_review`, next to what drift read of a package that
waits for a person, for the person who confirms it. `drift
capabilities` says it under the suggestion: "evidence for hashing:
contains 64 of 64 SHA-256 round constants (sha/index.js:40)". The
Linux console says it under the package's row in Unclaimed Packages
and in Packages.

**What it costs.** The literals are found in the walk that scans a
file, kept with the file, and judged as a package's read is finished
(and kept with it); the sets are held in hash maps, so a literal costs
a lookup. On ten real folders, read cold, a census took from 1% less to
3% longer, run beside the release before, twice each; read warm, the
same (the sets are part of what is kept, so the first census after an
upgrade reads packages again).

Read on ten real folders (netbox, CTFd, mastodon, juice-shop, immich's
server, GitHub's cli, gitea, ripgrep, lemmy, GitLab's gems) with their
packages installed: no way changed, and no suggestion came or went;
four true ones moved to first: `redis` as database in netbox (from
eleventh), `passlib` as hashing in CTFd, `ioredis` as database in
immich, `bcrypt` as hashing in lemmy. Among every package read, sets
were found where they are true: Go's `x/crypto` (Blowfish, bcrypt,
ChaCha20, BLAKE2), `go-sql-driver/mysql`, `go-redis`, `modernc.org/sqlite`,
RustCrypto's `sha2`, `chacha20` and `blowfish`, `bcrypt`, `postgres-protocol`,
`aes-js`, `@noble/hashes`, Postgres.js, `ioredis`, `redis-py`,
`redis-client`, `pymysql`, `passlib`. A few true in what the package
does and wrong as what a folder would claim it for: Angular's HTTP
client hashes with SHA-256 (it is not suggested: its calls carry HTTP),
SQLite's random numbers use ChaCha20, BLAKE2 and BLAKE3 start from
SHA-256's and SHA-512's initial values.

What it cannot see:

- **A table computed as the package loads.** `crypto-js` builds its AES
  tables and SHA-256's and MD5's constants with a loop when it is
  loaded, so its files write none of them; its words still say it.
- **An algorithm written without its tables.** RustCrypto's `aes` is
  bitsliced: it has no S-box to find.
- **Constants in another package.** Evidence is of a package's own
  files, not of what it imports (one hop would give an ORM hashing
  through `uuid`): `pg` writes its protocol in `pg-protocol`, which
  writes one of Postgres's codes only, so neither carries the set.
- **A package known by the lock alone.** One the effects lock records
  is not read again unless the read is live, and the lock keeps no
  constants: it has none.
- **What a file writes oddly.** A string with an escape in it is matched
  as written; a comment inside a table breaks its run; a value spread
  across arithmetic (`0x6a09 << 16 | 0xe667`) is not one literal.
- **What has no set.** Elliptic curves, Poly1305, Argon2 and scrypt
  have no set yet.

## The configuration as one thing

What sets what flow looks for in a folder is in several places: each
pack's `flow.toml`, the folder's `.drift/flow.toml` (its own rules,
what it switches off, `tests`, `[look]`, its marks and requirements),
and `.drift/flow-reviews.toml`. `flow.config` says all of it at once,
for a window to show as one thing (the Flow Console): every rule with
where it comes from (`pack` or `folder`), whether it is switched off,
and whether one of the folder's takes a pack's rule's place; what the
folder requires, and what each requirement names that nothing is; the
bounds a look goes by, those the folder sets, and the most each may
be; and each path that has been said to be fine or to need a fix.

`flow.config_edit` changes the folder's file an entry at a time, as
text (`edit` in `engine/crates/drift-flow/src/config.rs`). What it
does not change stays as it is written: comments, order, spacing, and
every other entry, so that the file can be kept by hand and from a
window both. A rule or a requirement is known by its name, and a new
one goes under the last of its kind; `disable` is made above the first
table if there is none, and goes with the last name taken out of it;
`[look]` is made over the rules, and goes with its last line. The
edits are made together: if one cannot be (a rule to change that is
not there, a `disable` that is not a list of names) or what they make
is a file a look would refuse (a rule with nothing to find, a query
with no language, two of one name), nothing is written and the answer
says why (`bad_rules`). Handed the `version` `flow.config` gave, an
edit to a file changed since is refused (`changed`), so that a window
does not write over a change made by hand that it has not seen.

`flow.config_try` finds the places one rule would find in the
folder's files of one language before it is written: the Flow
Console's Try It. The packs' rules are read as they are and nothing is
written; at most 200 places are given, from at most 5000 files, and a
rule that can find nothing (no query and no symbols, a query that is
wrong) says why.

### The Flow Console

To start from a call on Mac, select `db.run_query(user_id)` in the editor
and open Flow Console, then Sources & Sinks and **Create Rule from
Example**. You can also type the example. On Linux, create a rule and
enter the example in the rule form.

1. Pick a source for data entering the program, a sink for a use of data
   such as this query, or a mark for a step worth tracing.
2. Keep `db.run_query` for that name alone. To include
   `other.run_query(q)`, choose any receiver. The resulting
   `*.run_query` still excludes `other.read(q)`. The example identifies
   a call name. It cannot constrain argument values or match a whole
   assignment.
3. Run **Try It**. Check both matches and omissions in your own folder.
   If you edit the rule, try it again before saving. A rule describes
   what Flow recognizes. To block a commit, add a requirement and
   follow the folder's policy review process.

Flow > Flow Console (Cmd+Opt+Shift+F) opens this as a tab of the
folder's, one per folder: Overview, Sources & Sinks, Rules,
Capabilities, Reviews, and Look, each
with a count at the side. What it shows comes
only from `flow.config`, read again when the folder's files change and
when a look or a check ends; every change goes through
`flow.config_edit` with the version it last read, and a refusal for a
file changed meanwhile reads it again and keeps what was being typed.
A pack's rule is changed by Override in This Folder, which copies it
into the folder's file, where it takes the pack's place. A rule being
written is tried before it is saved (`flow.config_try`). Your own
`flow.auto_look` and `flow.group_by` (docs/config.md) are in Look too.
A sink's form also sets which argument it judges and whether it
builds a command (`argument`, `builds`); Look switches `servers`, a
look's calls put to the language servers, and the Flow panel says how
many they have answered while it asks.

#### Rules

Rules is where a folder is told what must stay true, and where
it says whether anything holds it to that (docs/assertions.md,
docs/gate.md). Commit Check Status (`flow.gate_status`) opens the console
here. The page opens on how things stand, and shows the rest one
part at a time.

The app says these in plain words; the files, the `drift` command and
the rest of these documents keep the names they had:

| The app says | The files and the command say |
|---|---|
| rule | assertion, requirement (`[[require]]` in `.drift/flow.toml`) |
| violation | break |
| allowed exception | accepted break, debt (`.drift/accepted.toml`) |
| commit check | the gate (`drift gate`, docs/gate.md) |
| sign-off, Sign Off | the seal, Approve (`drift gate seal`, `.drift/seal`) |
| scan, Standardize | the census, Find the Ways |
| standard way, Make This the Standard | sanctioned way (`kind = "sanctioned"`), Make This the One Way |
| enforced | held |
| Only allowed here, Must pass through, Every write passes through, Must never reach | Only Here, Paths pass a mark, Every write goes through, No path |

Lines that come from `drift gate` itself (what changed since the
seal, why a commit was refused) are shown as that program words
them.


- **How things stand**, in a card at the top: the gate, the seal and
  the assertions, each a row with a mark (holding, wants attention,
  or only said), a title, and one sentence. What else there is to say
  of the gate or the seal is under **Details**, open at first only
  when the row wants attention. One button stands out, the one thing
  to do next: Sign Off, else Turn On Commit Check or Put It Back in Place, else
  Check Them Now; the rest are plain. The rules' row says "All 3
  rules hold" or "1 of 3 rules violated, in 2 places", with
  what is accepted and not sure under it. Overview has the same card,
  with **Open Rules**.
- **Three parts under it**, one shown at a time: **Rules**,
  **Allowed Exceptions** and **Standardize**, each with its count. An
  assertion is a row: its mark, its name, how it stands, and its
  sentence. A row with something broken or not sure is open at
  first; the others open when asked ("2 violations", "More"). The form
  shows only after **Add a Rule** or **Edit**, and until
  something is typed in it says what is still needed in one quiet
  line, not as a warning. A folder with no assertion says so and
  offers **Standardize** and **Add a Rule**. Writing an
  assertion from the census goes back to Rules.

What each part holds:

- **The gate.** Whether the folder is in a git repository; whether
  drift's three hooks (pre-commit, reference-transaction, pre-push)
  are there, are drift's, and name a program that exists; and each
  commit that went round them, with **Check Them Now**, which checks
  each and says what it found. **Turn On Commit Check** sets the hooks, and
  **Turn Off Commit Check** takes them out after asking. It is what `drift gate
  status`, `install` and `uninstall` do: on Linux called as a library,
  on the Mac run as the app's own `Contents/Helpers/drift-check` off
  the window's thread, its JSON read (`--json`), never its text.
  Turn On Commit Check names the program the hooks run as `drift gate install`
  from the launcher would: the `drift` command where it is installed,
  else the app's own `drift-check`, and says which (docs/gate.md,
  install).
- **The seal.** Not sealed, with **Start Signing Off** (`drift gate seal
  --init`, your `user.email` the first owner); sealed, by whom and
  when; or CHANGED SINCE SEAL, with each change in words, those that
  make the gate hold less first and marked `(weaker)`, and
  **Sign Off** (`drift gate seal`). Signing runs off the window's
  thread and has no terminal: a key that must ask for a passphrase
  asks through `SSH_ASKPASS` if one is set, and if it cannot, what
  ssh-keygen said is shown as it said it with the command to run in a
  terminal, `drift gate seal`. After any change made here to an
  assertion or to what is accepted, the strip says the change waits
  for a seal.
- **Each assertion** as a sentence, whichever kind it is: "Paths from
  request to sql pass auth" (with ", by value: what reaches sql came
  out of it"), "Every call of datastore is handed what encrypt made",
  "No path from request to eval", "Calls of cipher are made only in
  app/security/crypto.py::seal". Beside it, how it stands: Holds, or
  how many breaks are broken, not sure, and accepted. Opened, it has
  its breaks, the broken first; choosing one goes to it, and
  **Allow...** on a broken one asks why and writes it to
  `.drift/accepted.toml` (`flow.accept`) under your git `user.name`.
  A break drift is not sure of says so and that it does not block.
- **The form** of an assertion, new or opened: its kind (Paths pass a
  mark, Every write goes through, Only here, No path) and the fields
  of that kind, chosen from what the folder's rules name, a family by
  its plain title ("Encryption (cipher)"). By value is on for a new
  one. Only here has its list of places, with **Add This File** for
  a file open in the window (asked which, if several are). What cannot be written is said under the form as
  the engine would say it (no name, a name taken, Only here with no
  place, a place that is neither a file, a glob, nor
  `file::function`). **What Would This Violate?** on Only here runs a
  census if none is done and lists the calls it would break today
  (`flow.census_propose`), nothing written.
- **Standardize** runs the census ("The census" above): each family
  a card that starts shut, saying itself in one line: "N ways, M
  uses", and the call it makes most. Opened, it says the capability
  it is read as, then lists what it calls as a table, each call with
  how often, the most called first: five of them, and the rest on
  **Show All N**. Under that are its ways, the most called first, a
  part at a time: each a row to choose and go to, with its callers
  and what it calls. **Make This the Standard** shows what
  would be written to `.drift/flow.toml`, as text, and each call that
  breaks it today; **Write and Allow N** makes the edits
  (`flow.config_edit` with the proposal's `edits`) and then accepts
  those calls (`flow.accept`, why "there before the assertion"), so
  that only a new one is refused. A family whose calls an assertion
  already holds to its places says "The standard way is chosen",
  and offers none again: **Choose Again** takes the assertion out,
  and one held as its capability is changed in Capabilities. Such a
  family has left what there is to choose: the tab does not count
  it, and it is listed after the rest under "Already standardized",
  shut; opened, it shows its ways with the standard one marked.
- **Allowed Exceptions**: every entry of `.drift/accepted.toml` with
  where, who, when and why. One the last check no longer finds says
  "no longer broken": debt paid, to take out. **Remove** takes an
  entry out through the engine (`flow.unaccept`, over the file's one
  writer), leaving the rest as written; the break is underlined
  again, and the gate holds it again.

**Nothing here waits, and what is under way is said.** An action's
own result shows as soon as the action is done: the seal's row when
the signing returns, the gate's when the hooks are set, the new
assertion's row when it is written. The check that follows a change
runs after, off the window's thread, once: the folder's watch sees
the window's own write a moment later, and a change the check under
way already read asks for no other; sealing and installing ask for
none. While a census runs its section says what it is doing beside a
spinner ("Counting the ways: 15031 of 15031 files read, working out
who calls what..."), and while the assertions are checked the list
says "Checking the assertions: N of M files read..."; the button that
started either waits until it is done. Several changes to `.drift`
at once are read again once, a moment after the first.

**What is drawn is what changed.** The page is in parts (the strip,
the form, the folder's assertions, the census, what is accepted), and
a part whose making did not change is left as it is, scrolled where
it was. A list is given to the window a part at a time: a family's
ways the ten most called first, with **Show 50 More**; accepted
breaks the same; the changes since a seal the first twelve, the
weaker first. A row is the function first, its file under it, then
who calls it and what it calls, and a place wraps where it is joined
(`/`, `::`, `.`), never inside a name. This is not for looks only: a
row whose text may wrap anywhere costs a window about a hundred times
as much to lay out, and a census of GitLab (820 ways) drawn that way,
whole, on every change, held the window for half a minute after each
action (docs/linux.md).

**Make This the Standard Way of a Family...** (`flow.sanction`, in
Flow and in the editor's menu) starts from a function: with the caret on or in
its definition, it asks what the function is the one way to do. A
family the function calls itself, found by a census, is offered
first and leads to the same confirmation as Make This the Standard.
Words of your own ("check the login") write only a mark tied to the
definition, of a kind made from the words, and open Rules on a
new assertion through that mark for you to finish: none is guessed.


#### Capabilities

The console has a sixth section, Capabilities, the same on the Mac
and on Linux (C7 and C8 of docs/capabilities.md). Flow > Capabilities
(`flow.capabilities`) opens the console there; the count at the side
is how many capabilities the folder holds. It runs the census over
capabilities (The census over capabilities, above) when opened, and
**Take It Again** runs it again; while it runs, the section says what
it is doing and the last census stays shown.

- **The census, ranked.** Each capability done in the folder, the
  most spread first, as "HTTP calls: 4 ways in 3 files", then on
  the same line how many of its ways are sure (how many not, only
  when some are) and through how many things (`vias`), and at its
  end whether it is enforced: "Enforced", "Enforced, 1 violated"
  (from the last check), or "Not enforced". Hovering says each in
  full: "Enforced: only in shop/net/client.py::request. 3 allowed as
  exceptions, 1 violated, 2 not sure", or "Not enforced: nothing
  stops another way". The quiet ones (files read, logging, the clock) are folded
  under Everywhere by Nature, hidden until **Show**: they are counted
  like the rest, and are seldom what to hold to one way. A
  capability whose sanctioned place no longer names a function says
  so.
- **A capability opened** shows its ways grouped by what they go
  through: "through requests 2.31.0 (a package): 3 ways", "through
  urllib (python's runtime): 2 ways", "python's own names", "pointed
  at by a person". The first ten ways come with the census; **Show N
  More** asks the engine for the next fifty (`offset`, `limit`), the
  ways in rank order. A way is its function, then a line of where it
  is, whether it is a wrapper, how many call it and how many places
  reach it, and "not sure" where drift is not, then its first three
  sites each a link to the line. Each is one line, cut short where it
  is too long; hovering shows the whole of it (the line under the
  name says the callers' files, how many are sure, and why drift is
  not sure). Its buttons, **Why** and **Make Standard**, are small
  and at the end of the row, in a column as wide on every row, so
  that they line up. Choosing a way goes to it. **Why** asks the census
  for that way's chains (`chains`) and shows how each site gets to
  the runtime, each step a link. Nothing of a capability's ways is
  built until it is opened, and an opened one is drawn again alone.
- **Make Standard** on a way (its tooltip: "Make this the standard
  way to <does>: ...")
  (`flow.capabilities_propose`, nothing written) shows what would be
  written: the TOML for `.drift/flow.toml`, the lock entries the
  requirement needs, how many calls are there today and so accepted
  as debt, which of those are not sure (said apart, as they do not
  block), and the count by file. **Write and Allow N**
  (`flow.capabilities_promote`, accepted under your git `user.name`)
  writes it, says in words what was written, and takes the census
  again. Where the folder is sealed it says the change waits for a
  seal and offers **Sign Off**, which signs it as Rules does.
- **A held capability** offers **Also Allow Here** on each of
  its other ways (the same confirmation, the place added to
  `only_in`) and **Stop Enforcing** (`flow.capabilities_demote`), which
  asks first and says how much accepted debt the requirement leaves
  behind.
- **Packages** the folder uses, read after the census
  (`flow.packages_start`): each with its version and how it is known
  (read where it is installed, as the lock records it, as a person
  declared it), paged like the ways. Then three lists, each with what
  it means: Unrecorded (read where installed and not in the lock: a
  call through one never blocks until it is recorded, and what was
  worked out by a name never blocks until a person declares it),
  Unknown (in no
  lock and not installed here) and Stale (the lock says one thing and
  what is installed is another).
  **Record in the Lock** (`flow.lock_write`) is on only where a dry
  run says the lock differs, and says in words what it changed.

- **Looks like.** Under a capability whose sanctioned way is a
  function of the folder's, after its ways and apart from them, the
  functions shaped like it (`lookalikes`, Fingerprints and
  look-alikes, above), each with where it is, how alike, and what
  they share: suggestions, counted in nothing and never blocking.
  **Confirm** makes one a way of the capability, pointed at
  (`confirm` of `flow.config_edit`); **Dismiss** says it is not one,
  and it is not suggested again (`dismiss`). Either takes the census
  again. Where the function pointed at changed shape since, it says
  so.
- **Unclaimed packages.** After the capabilities and apart from
  them, the packages the census suggests claiming (Unclaimed packages,
  above), each with what drift knows of it, how many files and calls,
  what it could be, and the constants its files carry as evidence
  (Constants as evidence, above): suggestions, counted in nothing and
  never blocking. **Claim** writes it among the capability picked beside it
  (`flow.capabilities_claim`); **Dismiss** writes it among the
  `dismissed_packages` of each capability it was suggested for
  (`dismiss_package` of `flow.config_edit`), and it is not suggested
  again. Either takes the census again. Choosing one goes to where it
  is first called.
- **Packages.** Under it all, the packages the folder uses, each with
  how it is known and what it reaches, the constants its files carry
  as evidence for the person who confirms it (never blocking), and,
  for one the lock records as drift read it, what a person confirmed
  and what waits:
  **Confirm** confirms every effect the lock records its names reach
  certainly (`flow.capabilities_confirm`), **Unconfirm** takes every
  one back (`flow.capabilities_unconfirm`), and either takes the
  census again. Record in the Lock writes the lock from the read of
  the packages. **Not Recorded** lists each dependency the folder's
  manifests list that the lock does not record, at its manifest's
  line: Record in the Lock records each one that is installed, as
  read, and **Record as None** records one as a person's, declared to
  reach nothing (`flow.capabilities_record`; New packages, above), for
  one installed nowhere drift looks.
- **Not confirmed** (on the Mac). After the capabilities, the packages
  the census found waiting for a person (`unconfirmed`, and
  `flow.capabilities_review` for more): each with what it reaches
  that a held capability carries, how far it is called, and what is
  confirmed of it already; **Confirm <effect>** confirms that effect
  alone and **Confirm All** every one listed, by
  `flow.capabilities_confirm`, and either takes the census again. One
  the lock does not record as it is says the command to run first.
  Choosing one goes to where it is first called. A call that waits
  for a confirmation is said as "not confirmed" in a problem's lines
  and in the list of what is broken, with what to run, and never
  blocks.
- **Make This the Standard Way...** (`flow.point_capability`, in
  the editor's menu) points at the function the caret is in
  (`flow.capability_point`; a census is taken first if the folder
  has none done) and shows what it looks like (its parameters,
  whether it hands a value back, what it reaches) and, first, its
  look-alikes, each going to where it is. Then: **Sanction in <the
  capability its effects fit>** and **Enforce as the Only Way of <it>...** (the
  console's Make This the Standard, with what it would write and
  break), where its effects fit one that is not quiet; and always
  **Make a Capability of It**, from words (money rounding: a
  capability `money-rounding` of the folder's own, by
  `flow.capability_define`, kept by the function's fingerprint).
  This is how a kind of work with no effect (money arithmetic,
  validation, a feature-flag check) gets a sanctioned way.

Rules shows a requirement over a capability as its sentence
("Calls that carry HTTP calls are made only in ...") with how it
stands and **Show in Capabilities**; it has no form there, since the
form is for the requirements of paths and calls.

In the editor, a break of a requirement over a capability says, in
its hover and as the next problem, the lines `drift check` says:
`breaks:`, `why:` and `use:`. Where the door is named there and not
called (the break's `capability` has `mention`: docs/capabilities.md,
"Mentions of a door"), the first line says what was done in place of
"is called here", as `drift check` does and on Linux and the Mac
alike: "is named here", "is handed on here", "is made here", "is
imported here", "is taken in here", "hides what it reaches here". A
break with no `mention`, which is every break of a drift from before
mentions, says "is called here". **Why Is This a Capability?**
(`flow.why_capability`, in Flow and the editor's menu) sums the
folder up if it has not (`flow.summary_start`) and asks `flow.why` of
the caret: a popover under it shows what the call there reaches (or,
on a line with no call, what the function round it reaches from that
line), each effect with the capability it carries, sure or not, and
its chain of calls, each step of the folder's own a link to its line.
Where the line's own sites (`flow.effects`) carry a capability, the
menu names it: Why Is This Configuration and Secrets? Once the
folder's packages are read (the console's Packages, under
Capabilities), a call of a package's name counts too: Why Is This
HTTP Calls? on `requests.get(url)`.

## Commands

| Command        | Arguments                                         | Answer |
|----------------|---------------------------------------------------|--------|
| `flow.start`   | `workspace`, and any of `depth`, `returns`, `each`, `limit`, `calls`, `tests`, `since`, `ask` | `{flow, listing}`: a number for the look, and whether the folder was still being listed |
| `flow.poll`    | `flow`                                            | `{done, cancelled, files, read, parsed, tests_left_out, paths, since, asked, truncated, problems}`: `paths` is empty until it is done; `parsed` is how many files were read through this time, the rest being as they were the look before; `tests_left_out` how many test files were not read |
| `flow.cancel`  | `flow`                                            | Calls it off and forgets it |
| `flow.export`  | `flow`, `format` (`markdown` or `sarif`)          | `{text}` |
| `flow.mark`    | `workspace`, `name`, `as` (`source`, `sink`, or `mark`), `kind?` (for a mark: what it is for), `defined?` (`{file, line}`) | `{path, changed, defined}` |
| `flow.review`  | `workspace`, `fingerprint`, `verdict?` (`fine` or `fix`; left out takes it back), `note?`, `title?` | `{path, changed}` |
| `flow.catalog` | `workspace`                                       | `{languages, disabled, requirements, problems}`: for each language, its family and the rules in force, its `marks` among them; each rule the folder switches off, as `{name, language, kind, framework, as}`; and what the folder requires |
| `flow.effects` | `doc`, or `path` and `text?` (left out: the file is read) | `{language, effects, table_only, problems}`: each site as `{effect, module, name, bytes, at, text, indent, sure, how, call, native, origin, certain}`, `inside: true` where a package reads the environment for itself (Dependencies, "Handed out"), and `package` for a name of a package (Effects, above; Dependencies) |
| `flow.packages_start` | `workspace`, `live?`                       | `{packages, listing}`: a number for a read of the folder's packages (Dependencies, above). `live`: read what is installed whatever the lock says. A folder has one at a time |
| `flow.packages_poll` | `packages`, `chains?`                       | `{done, cancelled, phase, files, read, package, packages_read, packages_wanted, problems, lock}`, and once done `{locked, live, roots, packages, unrecorded, unrecorded_names, unknown, stale, parsed, sites, truncated}`: each package as `{language, name, direct, version, distribution, found, how, digest, reaches, names, native, imports, not_found, files, parsed, cached, millis, cut, dropped}`, each name as `{name, effects, origin, calls, unresolved, recorded}`, each effect `{effect, certain, via}` and its `chain` if asked |
| `flow.packages_cancel` | `packages`                                | Calls it off and forgets it |
| `flow.packages_wait` | `packages`                                  | For tests: does not answer until the read is done |
| `flow.lock_write` | `workspace`, `packages`, `dry_run?`            | `{path, written, differs, packages, bytes, changes, unknown, live}`: writes `.drift/effects.lock` from a read that is done (The effects lock, above), or with `dry_run` writes nothing and says whether it `differs`; `changes` has `lines`, what differs in words |
| `flow.lock_read` | `workspace`                                     | `{path, exists, packages, problems}`: the lock as it is |
| `flow.summary_start` | `workspace`, `depth?`, `calls?`             | `{summary, listing}`: a number for the folder's effect summaries (Effect summaries, above). A folder has one at a time |
| `flow.summary_poll` | `summary`, and any of `file`, `effect`, `sure`, `chains`, `offset`, `limit` | `{done, cancelled, phase, files, read, tests_left_out, problems, truncated, unfinished, places, counts, total, offset, functions}`: `phase` is `reading`, `following`, `done`, or `cancelled`; each function as `{file, function, place, at, effects, crossings, wrapper, callers, unsure_callers}`, each effect `{effect, sure, depth, cut}`, with `chain`, `door` and `lines` if `chains` |
| `flow.why`     | `summary`, `file`, `line`, `column`, `effect?`    | `{call, function, truncated, unfinished}`: what the call written there reaches, and the function round it, each effect with its `chain`, `door` and `lines` |
| `flow.summary_cancel` | `summary`                                  | Calls it off and forgets it |
| `flow.summary_wait` | `summary`                                    | For tests: does not answer until the summaries are done |
| `flow.config`  | `workspace`                                       | Everything that sets what is looked for, as one thing (above) |
| `flow.config_edit` | `workspace`, `edits`, `version?`              | `{path, changed, version}`: each edit an object with an `op`: `disable`, `enable`, `tests`, `look`, `put`, `remove`, `require`, `unrequire`, `capability`, `uncapability`, `sanction`, `confirm`, `dismiss`, `claim`, `dismiss_package`, `unrecorded`, `imports` (`{op: "imports", hold}`: `places`, `recorded`, or `allow`, which takes the line out), `ignore` (`{op: "ignore", path}`: adds a path to `ignore`) |
| `flow.config_try` | `workspace`, `as`, `language`, `query?`, `symbols?` | `{places, truncated, problem}`: where the rule would find its places, nothing written |
| `flow.capabilities_start` | `workspace`, `summary?`, `depth?`      | `{capabilities, listing}`: a number for the census over capabilities (above). A folder has one at a time |
| `flow.capabilities_poll` | `capabilities`, and any of `capability`, `offset`, `limit`, `chains` | `{done, cancelled, phase, files, read, tests_left_out, problems, truncated, unfinished, total, capabilities}`: each capability as `{name, title, does, effects, except, quiet, folder, ways_total, ways_sure, vias, files, sanctioned, sanctioned_missing, offset, more, groups}`, each group `{via, language, from, total, ways}` |
| `flow.capabilities_cancel` | `capabilities`                        | Calls it off and forgets it |
| `flow.capabilities_unclaimed` | `capabilities`, `offset?`, `limit?` | `{offset, unclaimed, more}`: a page of the packages the census suggests claiming (Unclaimed packages, above) |
| `flow.capabilities_claim` | `capabilities`, `package`, `capability` | `{capability, package, claims, edits, path, written, waits_for_seal}`: writes the package among the capability's `packages`, and `claims` where its calls reach a socket |
| `flow.capabilities_review` | `capabilities`, `offset?`, `limit?` | `{offset, unconfirmed, more}`: a page of the packages whose calls wait for a person to confirm what drift read of them (The effects lock, "What a person confirms") |
| `flow.capabilities_confirm` | `workspace`, `package`, `effects?`, `language?` | `{package, language, added, confirmed, path, written, lines, waits_for_seal}`: writes the effects (none named: every one the lock records its names reach certainly) among the package's `confirmed` in `.drift/effects.lock` |
| `flow.capabilities_unconfirm` | `workspace`, `package`, `effects?`, `language?` | `{package, language, removed, confirmed, path, written, lines, waits_for_seal}`: takes them out of `confirmed` (none named: every one) |
| `flow.capabilities_propose` | `capabilities`, `capability`, `sanctioned`, `packages?`, `no_unrecorded?` | `{capability, title, entry, requirement, edits, written, path, allowed, blocking, not_sure, files, lock, lock_changes, already, problems}`: what making the places the capability's one way would write and break (Only here, above), nothing written |
| `flow.capabilities_promote` | as propose, and `accept?`, `by?`      | What propose says, and `{wrote, accepted, waits_for_seal}`: writes the rules, the lock where needed, and what breaks it today as accepted |
| `flow.capabilities_demote` | `workspace`, `capability`             | `{capability, removed, edits, orphaned, path, waits_for_seal}`: takes the requirement over the capability out, keeps the capability, says its accepted entries orphaned |
| `flow.capabilities_wait` | `capabilities`                          | For tests: does not answer until the census is over |
| `flow.capability_point` | `capabilities` or `workspace`, `file`, `line`, `column`, `limit?` | `{capabilities, done, function, fingerprint, trivial, fits, named_by, lookalikes, more}`, or `{capabilities, done: false, started}` while the census is going (Fingerprints and look-alikes, above) |
| `flow.capability_lookalikes` | `capabilities`, `place`, `offset?`, `limit?` | `{place, offset, lookalikes, more}`: a page of a function's look-alikes |
| `flow.capability_define` | `workspace`, `capabilities?`, `name`, `title?`, `does?`, `file`, `function`, `new?` | `{did, capability, place, fingerprint, edits, path, written, waits_for_seal}`: `did` is `sanctioned`, `defined` or `pointed` |
| `flow.census_start` | `workspace`, `kinds?`                        | `{census, listing}`: a number for the census. A folder has one at a time |
| `flow.census_poll` | `census`                                      | `{done, cancelled, phase, files, read, tests_left_out, families, problems}`: `phase` is what it is doing (`reading`, `counting`, `done`, `cancelled`); each family as `{kind, title, calls, uses, ways, libraries, callees}`, and each way as `{kind, function, file, place, at, calls, direct, callers, unsure, caller_sites}` (The census, above) |
| `flow.census_propose` | `census`, `kind`, `places`                 | `{kind, requirement, mark, edits, written, allowed, breaks, already, path, problem}`: what choosing would write and would break, nothing written |
| `flow.census_cancel` | `census`                                    | Calls it off and forgets it |
| `flow.census_wait` | `census`                                      | For tests: does not answer until the census is over |
| `flow.accept` | `workspace`, `breaks` (each `{fingerprint, requirement?, where?}`), `why`, `by` | `{path, written, accepted, already, waits_for_seal}`: writes each into `.drift/accepted.toml` as `drift gate accept` does (docs/gate.md); what is accepted is no longer marked, and `arch.poll` says it with `accepted: true` and counts it as `accepted`, not `broken` |
| `flow.unaccept` | `workspace`, `fingerprints`              | `{path, removed, waits_for_seal}`: takes each fingerprint's entry out of `.drift/accepted.toml`, the rest left as written; the break is marked again, and `arch.poll` counts it as `broken` |
| `flow.wait`    | `flow`                                            | For tests: does not answer until the look is over |
| `flow.origin`  | `flow`, `fingerprint`                             | `{origin}`: a number for the look for where that path came in |
| `flow.origin_poll` | `origin`                                      | `{done, cancelled, searched, checked, commit, before, uncommitted, first, problems}`: `commit` is null until it is done |
| `flow.origin_cancel` | `origin`                                    | Calls it off and forgets it |
| `flow.origin_wait` | `origin`                                      | For tests: does not answer until it is over |
| `arch.start`   | `workspace`                                       | `{check, listing}`: a number for the check of the folder's requirements. A folder has one at a time |
| `arch.poll`    | `check`                                           | `{done, cancelled, files, read, requirements, broken, truncated, problems}`: each requirement as `{name, from, to, through, calls, only_in, broken}` (with `by: "value"` if it is by value, and `uncertain`, how many drift could not tell of, if any), and each break as `{requirement, through, by, uncertain, said, file, at, fingerprint, path}`, `file` and `at` being the path's sink or the call, and `uncertain` whether drift could not tell (said as information, and not counted in `broken`). A call made outside where it may be has `calls`, `callee`, and `only_in` too, and its `path` is the call alone, at both ends; one that carries a capability has `capability` too (the door or package, `why`, `use`), and its requirement `capability` and `no_unrecorded`. Answered done for the first time, what is broken is marked in what is open |
| `arch.cancel`  | `check`                                           | Calls it off and forgets it |
| `arch.wait`    | `check`                                           | For tests: does not answer until the check is over |

Nothing waits on a look: it runs on a thread of its own. A folder has
one at a time, and starting another calls off the one before. Text
that is open and not saved is read as it is in the editor.

`calls` is what a language server said calls reach, at most 100,000:

```json
"calls": [
  {"path": "app.py", "line": 5, "column": 4,
   "to": {"path": "/abs/c.py", "line": 0, "column": 4}},
  {"path": "app.py", "line": 9, "column": 4, "to": null}
]
```

`path`, `line`, and `column` are a place in the call: in what it calls,
as a server's `fromRanges` or the caret given `lsp.call_hierarchy` is.
`to` is where the name of the function it reaches is, or `null` for
nothing in the folder. A path is whole or from the folder's root, and
anything else in `to` is let be, so an item from `lsp.call_hierarchy`
or a call's `item` from `lsp.outgoing_calls` can be handed over as it
came. The shell gathers them: `lsp.call_hierarchy` at a call gives
what it reaches; `lsp.outgoing_calls` of a function gives each
function it calls with its `sites`, one entry for each site. A call
several entries are about reaches each function they name.

A path, as `flow.poll` gives it:

```json
{
  "source": {"rule": "Flask request data", "kind": "request",
             "file": "app.py", "function": "search",
             "function_at": {"line": 5, "column": 4, "end_line": 5, "end_column": 10},
             "at": {"line": 6, "column": 8, "end_line": 6, "end_column": 20},
             "text": "q = request.args.get('q')", "indent": 4},
  "hops": [{"kind": "calls", "file": "app.py",
            "at": {"line": 7, "column": 11, "end_line": 7, "end_column": 23},
            "text": "return db.run_query(q)", "indent": 4,
            "from": "search", "to": "run_query", "to_file": "store/db.py",
            "to_at": {"line": 0, "column": 4, "end_line": 0, "end_column": 13},
            "resolved": {"how": "name", "candidates": 1, "same_file": false},
            "confidence": 0.6}],
  "sink": {"rule": "SQL execution", "kind": "sql", "file": "store/db.py",
           "function": "run_query",
           "function_at": {"line": 0, "column": 4, "end_line": 0, "end_column": 13},
           "at": {"line": 1, "column": 4, "end_line": 1, "end_column": 18},
           "text": "cursor.execute(q)", "indent": 4},
  "confidence": 0.6,
  "fingerprint": "3f0c2a9b81d4e677",
  "review": {"verdict": "fine", "note": "q is checked first"}
}
```

`review` is null for a path nothing has been said of. A path of a look
that was compared has `"changed": {"touched": true, "new": false}`
too, and the look's `since` is `{"name": "main", "commit": "..."}`.

Lines count from 0 and columns are UTF-16 units, as everywhere in the
engine. `text` is the line without the space around it, cut short if
it is long; `indent` is how much space was taken from its start, so
`at`'s columns less `indent` are where the step is in `text`. `function` is the function's name, `""` for one with no name,
and `null` for the top of a file; `function_at` is where its name is,
or all of it if it has none, and `null` for the top of a file. That,
not the name, is what tells one function from another. A hop's `kind` is `calls`,
`returns`, or `encloses`; its `resolved.how` is `name`, `import` (with
`candidates`), `written`, or `server` (with `candidates`, how many
functions the server named).

## Written out

- **Markdown**: a report, a path to a section, a step to a line with
  its line of code.
- **SARIF 2.1.0**: a result for each path, at its sink, with the path
  as its code flow and a rule for each kind of sink (`flow/sql`).
  Lines and columns count from 1 there, and columns are said to be
  UTF-16 units. Paths are relative to the folder, which is given as
  `SRCROOT`. A test holds it to the SARIF 2.1.0 schema as OASIS
  publishes it (`engine/crates/drift-flow/tests/schemas`).

## What it does not do

- It does not follow values, so it cannot tell a checked value from
  an unchecked one. There is no catalog of sanitizers.
- It does not ask a language server who calls whom itself: it takes
  what it is handed (`calls`).
- It does not follow `export ... from`, a class that is imported and
  then called on in Python or JavaScript (`User.create()`), a method
  a Ruby class inherits, a `replace` line of a `go.mod`, or a module found through a path
  the program sets up as it runs (`sys.path`, a bundler's aliases):
  those calls are matched by name.
- It does not follow data through a variable at the top of a file, a
  field of an object, or a callback handed to another function.
