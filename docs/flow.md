# Flow

Flow finds the ways, by calls, from where a stranger's data comes into
a program (a source) to where it must not reach unchecked (a sink). It
is reachability, not proof: it follows calls, never values. A path
says "this function reads a request, and by these calls what it has
can be handed to that query". It does not say the data arrives, or
arrives unchecked, and a check on the way does not remove the path.

It is `engine/crates/drift-flow`, and the engine's `flow.*` commands.
Python, JavaScript, TypeScript, and TSX have catalogs so far.

## In a window

The Flow menu (docs/keys.md has every command):

- **Find Flows** looks through the folder and lists what it finds
  down the side. One path is open at a time, its steps under it:
  source at the top, sink at the bottom, each with how it was worked
  out and its line of code. Once a folder has been looked through,
  it is looked through again by itself when a file under it changes
  or is saved: a second after the last change, once for however much
  changes together, so what is listed is as the folder is. The path
  that is open stays open.
- **Next Step** and **Previous Step** (F9, Shift+F9) walk the open
  path. The editor shows each step; the keyboard stays where it is.
  In the list the arrows do the same, and Return on a step goes to
  it. The open path's lines have a dot in the margin.
- **Show Flow Graph** draws every path: a box for each function, the
  ones that hold a source along the top. A line is a call, a dashed
  line what is handed back, a dotted line a function written inside
  another. Choosing a box goes to its function.
- **Mark as a Source**, **Mark as a Sink** take the name at the
  caret. **What Flow Looks For** lists the rules in force.
- **Write Out as a Report**, **Write Out as SARIF** open what was
  found as a document, to be saved wherever it is wanted.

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

- **A call is worked out three ways, the surest first**, and the hop
  says which it was.
  - **By a language server.** Where a server that is running for the
    folder says it knows call hierarchies, it is asked what each
    function that makes calls calls. A call it places is to where it
    says, and one it places outside what was read is not followed.
    What it does not place, does not know, or is too long saying is
    left to the next two. Nothing waits on it: it is asked between
    one `flow.poll` and the next, is given the time a server is given
    to answer and at most ten seconds in all, and is asked about at
    most two thousand functions. A file the editor has not open is
    shown to it for the asking and taken back after.
  - **By what the calling file imports.** `db.run(q)` after `import
    db` is a call to the `run` of `db.py`, whatever else is called
    `run`. Python: `import x`, `import x.y as z`, `from x import y as
    z`, relative imports, and a name a package's `__init__.py` hands
    on. JavaScript, TypeScript, and TSX: `import` in each of its
    forms, `require` with and without `{ }`, a module's default, and
    a name exported as another. A module is looked for among the
    folder's files: Python's from the importing file's folder and
    each above it, Node's from the importing file's folder, and a
    package (`require('express')`) is not in the folder. Where the
    module is not found, or has nothing of the name, the call is
    matched by name.
  - **By name.** `self.db.run(q)` is a call to `run`. A function
    called `run` in the calling file is taken to be the one meant.
    Failing that, every function of that name in a language of the
    same family is a candidate, and the hop says "one of 3". More
    than four, and the name says too little: the call is not
    followed.
- **Order inside a function is kept to.** Nothing is followed inside a
  function, but a sink or a call written wholly before the source is
  not reached by it, nor is one written inside the source's own
  expression.
- **A path goes back up before it goes down, never after.** What a
  function is handed, it is not taken to hand back to its other
  callers. By default a path goes back up once.
- **The top of a file is not a function.** What is read there is not,
  for that, in reach of every function written under it.
- **Languages of one family call each other.** JavaScript,
  TypeScript, and TSX are one family; Python is another.

Trust is a number from 0 to 1: 0.95 for a call a language server
placed; 0.9 for one to what the calling file imports, 0.8 for one to
a function of the name in the calling file, and 0.6 for one
elsewhere, each divided by the number of candidates; 0.9 for a
function written inside another; and a hop that hands back is trusted
0.7 as much as the call it goes back up. A path's trust is its hops'
multiplied.

## Bounds

| Bound       | Usual | What it limits                                         |
|-------------|-------|--------------------------------------------------------|
| `depth`     | 8     | Hops in a path                                         |
| `returns`   | 1     | Of those, hops that hand back                          |
| `each`      | 3     | Paths kept from one source to one sink: the shortest   |
| `limit`     | 500   | Paths kept in all                                      |

A look that stops at a bound says so (`truncated`). A file over 2 MB
is not read. A script with no ending to its name is read by what its
first line says runs it (`#!/usr/bin/env python3`).

What a look finds in each file is kept for the look after it: a file
whose text is as it was is not parsed again, and everything is read
again when the rules change. Files are read on up to eight threads.
`make bench` holds a look to limits over twelve thousand made-up
files: 4 s for the first, 1.2 s for one after it.

## A pack's catalog: flow.toml

A language is looked through if its pack has a `flow.toml`.

```toml
# What a function is: all of one as @function, its name as @name.
functions = '''
(function_definition name: (identifier) @name) @function
(lambda) @function
'''

# What a call is: all of one as @call, what is called as @callee.
calls = '''
(call function: (_) @callee) @call
'''

# What a file imports: the module as @module, and what the file
# calls what it has from it: all of the module as @namespace, its
# default as @default, one name of it as @name (called @local here,
# if it is given another name).
imports = '''
(import_statement name: (dotted_name) @module @namespace)
(import_from_statement module_name: (_) @module name: (dotted_name) @name)
'''

# How a module's name finds its file: "python" or "node".
modules = "python"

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

- `functions` and `calls` are tree-sitter queries over the pack's
  grammar. A function several patterns find is one function, with a
  name if any of them gives it one.
- `imports`, `exports`, and `modules` are what lets a call be
  followed to what its file imports; a catalog without them has its
  calls matched by name. `exports` is a query for what a file hands
  out under a name that is not the one it is written under: its
  default as `@default`, and what is written `@local` and handed out
  as `@name`, each a function or the name of one.
- A rule finds its places by a `query` (each place is what it captures
  as `@source`, or `@sink`), by `symbols`, or by both.
- `symbols` are names of things whose calls are the places. A name is
  the callee as written: `os.system`. `*` is anything at all, and
  something: `*.execute` is `execute` called on anything, and is not
  a bare `execute`. Spacing does not matter, nor `?.` and `!.`.
- `inherits = "javascript"` makes a catalog another pack's, with its
  own rules added. A rule of the same name takes the other's place.
  Packs that inherit are of one family.
- A word the file does not know is refused, so a misspelling is said
  and not passed over. A rule whose query is wrong is left out and
  said (`problems`); the rest still find their places.

The kinds the packs use: sources `request`, `environment`, `argv`,
`input`, `file`, `browser`; sinks `sql`, `command`, `eval`,
`deserialize`, `path`, `outbound`, `template`.

## A folder's own rules: .drift/flow.toml

Read over the packs' each time a look starts.

```toml
disable = ["Template rendering"]   # switch rules off, by name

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
rest of the file as it is written.

## Commands

| Command        | Arguments                                         | Answer |
|----------------|---------------------------------------------------|--------|
| `flow.start`   | `workspace`, and any of `depth`, `returns`, `each`, `limit` | `{flow, listing}`: a number for the look, and whether the folder was still being listed |
| `flow.poll`    | `flow`                                            | `{done, cancelled, files, read, parsed, asked, paths, truncated, problems}`: `paths` is empty until it is done; `parsed` is how many files were read through this time, the rest being as they were the look before; `asked` is how many functions a language server was asked about |
| `flow.cancel`  | `flow`                                            | Calls it off and forgets it |
| `flow.export`  | `flow`, `format` (`markdown` or `sarif`)          | `{text}` |
| `flow.mark`    | `workspace`, `name`, `as` (`source` or `sink`)    | `{path, changed}` |
| `flow.catalog` | `workspace`                                       | `{languages, problems}`: for each language, its family and the rules in force |
| `flow.wait`    | `flow`                                            | For tests: does not answer until the look is over |

Nothing waits on a look: it runs on a thread of its own. A folder has
one at a time, and starting another calls off the one before. Text
that is open and not saved is read as it is in the editor.

A path, as `flow.poll` gives it:

```json
{
  "source": {"rule": "Flask request data", "kind": "request",
             "file": "app.py", "function": "search",
             "function_at": {"line": 5, "column": 4, "end_line": 5, "end_column": 10},
             "at": {"line": 6, "column": 8, "end_line": 6, "end_column": 20},
             "text": "q = request.args.get('q')"},
  "hops": [{"kind": "calls", "file": "app.py",
            "at": {"line": 7, "column": 11, "end_line": 7, "end_column": 23},
            "text": "return db.run_query(q)",
            "from": "search", "to": "run_query", "to_file": "store/db.py",
            "to_at": {"line": 0, "column": 4, "end_line": 0, "end_column": 13},
            "resolved": {"how": "name", "candidates": 1, "same_file": false},
            "confidence": 0.6}],
  "sink": {"rule": "SQL execution", "kind": "sql", "file": "store/db.py",
           "function": "run_query",
           "function_at": {"line": 0, "column": 4, "end_line": 0, "end_column": 13},
           "at": {"line": 1, "column": 4, "end_line": 1, "end_column": 18},
           "text": "cursor.execute(q)"},
  "confidence": 0.6
}
```

Lines count from 0 and columns are UTF-16 units, as everywhere in the
engine. `function` is the function's name, `""` for one with no name,
and `null` for the top of a file; `function_at` is where its name is,
or all of it if it has none, and `null` for the top of a file. That,
not the name, is what tells one function from another. A hop's `kind` is `calls`,
`returns`, or `encloses`; its `resolved.how` is `server`, `import`
(with `candidates`), `name` (with `candidates` and `same_file`), or
`written`.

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
- It asks a language server only about functions, never about a call
  written at the top of a file, and only a server that is already
  running: it starts none.
- It does not follow `export ... from`, a class that is imported and
  then called on (`User.create()`), or a module found through a path
  the program sets up as it runs (`sys.path`, a bundler's aliases):
  those calls are matched by name.
- It does not follow data through a variable at the top of a file, a
  field of an object, or a callback handed to another function.
