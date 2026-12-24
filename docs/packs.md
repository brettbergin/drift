# Language packs

Add a folder under [packs](../packs/) with a manifest, grammar,
queries and test samples. Run `make grammars` and [check the snapshots](#highlight-snapshots).
For [Flow](flow.md) support, add a catalog and runtime effects.
A pack can provide editing without supporting every check.

```
packs/python/
  language.toml        how to tell its files, how it comments, its grammar
  queries/
    highlights.scm     what each piece of text is
    injections.scm     where another language starts (optional)
    tags.scm           what a file defines (optional)
    folds.scm          what folds where indentation does not say (optional)
    locals.scm         where names are declared and used (optional)
  flow.toml            its sources and sinks, for flow (optional)
  effects.toml         its runtime's doors (optional)
  tests/
    sample.py          a sample, named as such a file would be
    expect.txt         what a person would say its pieces are
    sample.snap        all of its colors, as last accepted
```

## language.toml

```toml
name = "python"          # the folder's name
title = "Python"         # what a person calls it

[detect]
extensions = ["py", "pyi"]
filenames = ["SConstruct"]            # whole names
prefixes = ["Dockerfile."]            # how a name can begin
interpreters = ["python", "python3"]  # what a #! line can run
modes = ["python"]                    # what a vim or emacs modeline says
first_line = ["<?xml"]                # how the text can begin
aliases = ["py3"]                     # what else a fence can call it

[comment]
line = "#"
block = ["/*", "*/"]

[indent]
after = [":"]            # a line ending in this indents the next

[tests]
files = ["test_*.py"]    # which files are tests: flow leaves them out
folders = ["tests"]

[types]
known = ["public.python-script"]      # what macOS calls these files

[grammar]
source = "https://github.com/tree-sitter/tree-sitter-python"
rev = "293fdc02038ee2bf0e2e206711b69c90ac0d413f"   # a whole commit id
path = ""                # where src/parser.c is, in a shared repository
symbol = "tree_sitter_python"         # this is the default
```

Only `name` is needed. A file is known by its whole name, then how its
name begins, then its extension, then how its text begins. Where a
folder is gone through without opening its files (counting its
languages, its symbols, a flow look), only a name with no extension
(`bin/deploy`) is read for how it begins: its `#!` line, a modeline,
or `first_line`. A pack with
no grammar still names its files and comments; its text gets the colors
any text has. `hidden = true` is for a pack no file is by itself, which
another pack brings in.

`make grammars` fetches exactly `rev`, checks that is what it got, and
builds `src/parser.c` and `src/scanner.c`, on the Mac for the oldest
macOS the app runs on ([deployment target](releasing.md#the-oldest-macos)). The
repository must carry the generated parser; a C++ scanner is not
built.

## Test files

Declare file and folder conventions under `[tests]` in `language.toml`.
For the impact on review and enforcement, see [check exclusions](gate.md#what-a-check-leaves-out).

```toml
[tests]
files = ["test_*.py", "*_test.py", "conftest.py"]   # whole names
folders = ["tests", "src/test"]                     # folders' names
```

Both lists are optional and apply only to this language. Match file
names case-sensitively with `*` for any run of characters. A file
pattern cannot contain `/`. Folder paths match at any depth relative
to the project root. For example, `src/test` matches `app/src/test`
but skips `src/main/test`. Inline tests such as Rust's `#[cfg(test)]`
remain part of the file. See the [pack manifests](../packs/) for defaults.

## What Flow reads: flow.toml

Start with a [working catalog](../packs/python/flow.toml). The queries
below capture syntax using the pack's grammar. The [folder rules](flow.md#folder-rules)
guide explains how to match sources, sinks and marks.

| Key | What it finds |
|---|---|
| `functions` | A function, as `@function`, by its `@name`; `@local` too where the name is bound where it is written |
| `calls` | A call, as `@call`, and what is called, as `@callee`; a macro's call as `@macro` too |
| `imports` | What a file imports: the `@module`, the name it is known by as `@local`, the `@name` taken from it. A module taken in with no name the file can call it by is `@loaded`, alone (`from m import *`, `import "./m"`, Rust's `mod m;`), and a file taken in by its path `@loaded.path` (Rust's `#[path = "m.rs"]`, `include!`): they bind nothing, and say only what the folder's own code reaches ([check exclusions](gate.md#what-a-check-leaves-out)) |
| `spaces` | What functions are written in, each all of it as `@space`: by its `@name` and as `@module` (Rust's `mod name { }`, Ruby's `class` and `module`), as `@type` (Rust's `impl` and trait, a Go method), or as `@own` (Ruby's `class << self` and `def self.name`); and the package a file says it is of, as `@package` (Go). Optional. Calls between files in Go, Rust and Ruby are worked out from it: without it they are found by name alone |
| `uses` | What may be a mention of a door (effects.toml, below): a name or a chain of names as `@use`; what holds names that are no mention as `@skip`; a type only as `@typed`; what is asked about and not used as `@tested`; a type made a value of as `@made` (with `@use`); a call that takes a name out of what it is handed (`getattr`) as `@looked`. A door named and not called is found through it ([mentions](flow.md#mentions)), so a pack without it finds calls only |

Use `inherits` to extend another pack's catalog, as
[TypeScript](../packs/typescript/flow.toml) does for JavaScript.
`builtins` lists common method names to skip when searching other files
by name. Local definitions still count. See [call resolution](flow.md#resolving-calls).

Its `[literals]` table names the kinds of node its grammar writes a
number and a string as, for the constants of algorithms and protocols
a package's files carry (constants.toml, below):

```toml
[literals]
integers = ["integer"]           # Python; Go's int_literal, Rust's integer_literal
strings = ["string"]             # and template_string, raw_string_literal, simple_symbol
```

A kind the grammar does not have is said as a problem. A pack without
the table finds no constants; one that inherits another's catalog
(TypeScript, of JavaScript) inherits it too.

Use a mark for a property of an interface, such as `deserialize`
for unsafe loading. Use effects for work a program does. Preserve
[legacy family mappings](assertions.md#legacy-families) so existing
exceptions keep their identities.

## Its runtime's doors: effects.toml

List the runtime and standard library entry points that cross a
boundary. Each [door](flow.md#effects) has one effect. Drift reads
`effects.toml` only in packs with a `flow.toml`.

```toml
# One [[door]] for each group of names of one module with one effect.
[[door]]
effect = "net.http"        # which effect (the list is below)
module = "http.client"     # the module, as a file imports it
names = ["HTTPConnection", "HTTPSConnection"]

[[door]]
effect = "env"
module = "os"
names = ["environ"]
uses = true                # a mention is the effect, not only a call

[[door]]
effect = "stream"
module = ""                # the language's own names: nothing imports them
names = ["print"]

[[door]]
effect = "crypto.cipher"
module = "cryptography.fernet"
names = ["*"]              # every name of the module, and of what is in it
native = true              # a compiled package that is itself the door

[[door]]
effect = "env.write"
module = "os"
names = ["environ"]
uses = true
writes = true              # only where a value is put in it, or it is deleted

[[door]]
effect = "fs.read"
module = ""
names = ["open"]
mode = { arg = 1, name = "mode", write = "[wax+]" }  # "w" makes it fs.write

[[door]]
effect = "clock"
module = ""
names = ["Date"]
args = 0                   # new Date(), and not new Date(0)

[[door]]
effect = "db"
module = "better-sqlite3"
names = ["default"]        # the module itself, called or constructed
native = true

[[door]]
effect = "net.http"
module = "net/http"
names = ["Client.Do"]
typed = true               # a method of a type: said, and never sure

[[door]]
effect = "fs.write"
module = "std::fs"
names = ["OpenOptions::new"]
unsure = true              # what it opens for is said after it: never sure
```

- `effect` is one of `net`, `net.http`, `net.smtp`, `net.dns`,
  `net.raw`, `fs.read`, `fs.write`, `env`, `env.write`, `proc`,
  `clock`, `clock.sleep`, `random`, `random.secure`, `crypto.cipher`,
  `crypto.digest`, `crypto.sign`, `crypto.kdf`, `db`, `stream`,
  `native`.
- `module` is the module as an import names it (`http.client`,
  `node:fs` or `fs`, `net/http`, `std::fs`). Empty is the language's
  own names, which no file imports: `open`, `print`, `fetch`,
  `process.env`, `console.log`.
- `names` are names in the module. A dotted name is a member of one
  (`environ.get`, `datetime.now`, `DefaultClient.Do`). `*` alone is
  every name of the module and of the modules in it, where it is
  called (never with `uses`); it cannot be a name of the language's
  own (`module = ""`).
- The name `default` is the module itself, called or constructed:
  what `require("better-sqlite3")` hands back, or a default import
  (`new Database(path)`).
- `module` may end in `.*` or `::*`: every module exactly one name
  further in. `module = "Digest::*"` with `names = ["hexdigest"]` is
  `Digest::SHA256.hexdigest` and `Digest::MD5.hexdigest`, and not
  `Digest.hexdigest` or `Digest::SHA256::Inner.hexdigest`. A site
  says the module it was (`Digest::SHA256`).
- `uses = true` makes any mention of the name the effect
  (`os.environ["HOME"]`, `"CI" in os.environ`, `process.env.HOME`),
  not only a call of it. It needs the pack's `flow.toml` to say what
  a mention is: `uses`, a query that captures a name or a chain of
  names as `@use`, and what holds names that are no mention (an
  import) as `@skip`.
- `[[load]]` and `[[run]]` are beside the doors, each `module` and
  `names` as a door's: a loader takes a module in by a name it is
  handed (`importlib.import_module`, `require`, `const_get`), and a
  runner runs text as code (`exec`, `eval`, `vm.runInThisContext`).
  Neither has an effect. A loader called with a module that holds
  doors, written out, is a mention of them; one handed anything else,
  and every runner, is said as not sure under each requirement over a
  capability ([mentions](flow.md#mentions)). A loader
  may say `arg`, which thing it is handed names what is taken in
  (from 0), and `path = true`: it is handed a file's path and no
  module's name (`runpy.run_path`, `require_relative`). Such a one is
  no mention of a door. A loader handed strings written out that name
  a file of the folder's also says that the file is taken in: what
  the folder's own code reaches under a directory left out by its
  name ([check exclusions](gate.md#what-a-check-leaves-out)).
- `writes = true`, with `uses = true`, makes the door one only where
  a value is put in the mention or a part of it, or it is deleted:
  `os.environ["X"] = v`, `os.environ["X"] += v`, `del
  os.environ["X"]`, `process.env.X = "1"`, `delete process.env.X`.
  A door without it is then not one at those places. Write both to
  tell `env.write` from `env`. In a table with no door that writes,
  `os.environ["X"] = v` is the mention it would be without.
- `args = N` makes the door one only where the call or construction
  is handed exactly N things: `names = ["Date"]` with `args = 0` is
  `new Date()`, `new Date` and `Date()`, and not `new Date(0)`. A
  call that spreads what it is handed (`f(...parts)`) is none.
- `mode = { arg = 1, write = "[wax+]" }`, for a door of `fs.read` or
  `fs.write`, lets one thing the call is handed say which of the two
  it is. `arg` is which thing, counted from 0; `name`, optional, is
  the name it may be handed by instead (`name = "mode"` for Python's
  `open(path, mode="w")`, Ruby's `mode: "w"`). `write` is what a
  string written out there has when the call writes: `[wax+]` is any
  one of those characters, and anything not in square brackets is
  itself, somewhere in the string. A string that has it makes the
  site `fs.write`; one that does not, or a call not handed the thing
  at all, `fs.read`; anything else (a name, a string with something
  put in it) leaves the site with the door's own effect and not
  sure. `open(path, "w")`, `File.open(path, "w")`,
  `fs.openSync(path, "a")`.
- `typed = true` says each name is a method of a type of the module
  (`Client.Do` in `net/http`, `DB.Query` in `database/sql`): a door
  only by what a value's type is. Nothing here knows types, so a call
  of the method on anything (`client.Do(req)`), in a file that
  imports the module, is a site that is not sure, and in any other
  file nothing. It is never sure. A member of a name of the module's
  own (`DefaultClient.Do`) is not typed: it is written out.
- `unsure = true` says a call of the door may as well have another
  effect, decided by what is done after it rather than by what it is
  handed (which `mode` reads): Rust's `OpenOptions::new` opens for
  whatever `.read(true)` or `.write(true)` says on what it makes, and
  `libc::open` for its flags. A site of it is said with the door's
  effect and is never sure, so it never blocks; inside a package, what
  is reached through it is not certain.
- `native = true` is for a third-party package that is compiled code,
  which drift cannot read, and is itself the door. Only a door of
  `crypto.*`, `random.secure` or `db` may be one.
- Which door, where more than one could be meant: a name written
  out wins over `*` and over a module that ends in `.*`; the longer
  module wins over the shorter; and a call that is a door is the one
  site of its place, in place of a mention the place starts with.
- JavaScript: a built-in is written once, bare (`fs`), and a file
  that asks for `node:fs` gets the same door. A module written with
  `node:` in the table (`node:sqlite`) is a door only for a file that
  writes it so. `globals` in the pack's `flow.toml` names the object
  every global is a member of too (`window.fetch` is `fetch`).
- Go: `module` is the import path, whatever the file calls the
  package; the pack's `imports` query says a package given no name
  is known by the last part of its path (`@path`).
- In Rust and in Ruby a file says what is called another way, and a
  door is written to match. In Rust `module` and a name are one path, joined by `::`
  (`std::fs` and `File::open`), found as the path is written or as
  the file's `use`s bring it in; a macro is named with its `!`
  (`println!`), and the pack's `calls` query captures a macro's call
  as `@macro` too. In Ruby `module` is what a call is sent to, as it
  is written (`Net::HTTP`, `File`, `$stderr`), and `names` are the
  methods sent to it; `module = ""` is a call sent to nothing, which
  is Kernel's, and the name that is one backtick is what backticks
  and `%x(..)` run (the pack's `calls` query captures a `subshell`
  as both `@call` and `@callee`). `args`, `mode`, `writes` and a
  module that ends in `::*` are read in both as anywhere; `default`
  and `typed` say nothing there.
- Only the runtime is named. A library that reaches a door
  (`requests`, `axios`, `reqwest`) is in no table: what it does is
  told by reading it where it is installed.
- A catalog that inherits (`inherits = "javascript"`) has the other
  pack's doors and then its own.
- A door that is wrong (an effect that is none, no names, `native`
  with another effect, `writes` without `uses`, a `mode` on a door
  that is not `fs.*`, `typed` with a name that is no method of a
  type) is left out and said as a problem
  (`python/effects.toml: ...`); the rest stand. A file that is not
  TOML, or has a word nobody knows, has no doors and is said.

## The capabilities: capabilities.toml

All packs share [capabilities.toml](../packs/capabilities.toml). Without
this file the catalog has no built-in capabilities.

```toml
[[capability]]
name = "network"                 # what rules call it: lower-case, hyphens
title = "Other network"          # what a person calls it
does = "open a connection that is not HTTP"   # after "one way to"
effects = ["net"]                # these, and every effect under them
except = ["net.http"]            # but not these, or what is under them
quiet = false                    # true: said after every other
weight = 90                      # which a call of a package carries
```

and, of a capability a library written in the language itself may do,
its `words`:

```toml
[[capability]]
name = "database"
title = "Database access"
does = "reach the database"
effects = ["db"]
weight = 100
words = ["query", "sql", "execute", "transaction", "cursor"]
```

- Supply `name`, `title`, `does` and `effects`. A capability includes
  every listed effect and its descendants, excluding `except` and its
  descendants. For package calls matching several capabilities, only
  those with the highest `weight` (default 50) apply.
- `quiet = true` moves ubiquitous capabilities to the end of the
  census. File order breaks ties when no other ordering applies.
- `words` lists lowercase terms for the work, such as `query` or
  `encrypt`. They suggest [unclaimed packages](flow.md#unclaimed-packages)
  and cannot establish a capability on their own.
- `may_be` lists other effects (including descendants) that might
  provide this capability, such as `net.raw` or `proc` for HTTP.
  See [confidence and blocking](gate.md#confidence-and-blocking).
- Drift reports and skips invalid entries. Use unique lowercase names
  with hyphens, known fields and effects, a nonempty effects list and
  exceptions under those effects.

See [project overrides](capabilities.md#define-a-project-capability)
for additional fields in `.drift/flow.toml`.

## The constants of algorithms: constants.toml

All languages share [constants.toml](../packs/constants.toml). A set
matches characteristic numbers or strings in a package's source. These
matches support review only. They cannot establish a capability or
block a change. Omitting the file disables this evidence.

For example, this set needs a plugin name and three handshake flags.
See the catalog for complete integer sequences and lookup tables.

```toml
[[set]]
name = "MySQL handshake values"
capability = "database"
strings = ["mysql_native_password", "caching_sha2_password", "sha256_password"]
with = { integers = [0x00000200, 0x00002000, 0x00008000, 0x00010000, 0x00020000, 0x00080000, 0x00100000, 0x00200000, 0x01000000], at_least = 3 }
at_least = 1
```

- `name`, `capability` and `at_least` are required, and one of
  `integers`, `strings` or `table`; a set may have `integers` and
  `strings` both (each value counts), not a `table` with either.
- `integers` are numbers in any base TOML writes, or strings of them
  (`"0x..."`, `"0o..."`, `"0b..."`, decimal) for those wider than
  TOML's integers. A file's integer is matched however its language
  writes it: in any base, with `_` or `'` between digits, with a type
  or a suffix after it (`u32`, `usize`, `n`, `L`, `U`), as a string of
  hex, or with a minus before it as its 32- and 64-bit two's
  complement.
- `strings` are the text inside a string's quotes, matched whole
  (a symbol's name too, Ruby's `:name`); blanks around it are not
  counted.
- `table` is numbers in an order, matched only as a run of them one
  after another in one array literal, with nothing but commas and
  blanks between; `at_least` is then how long a run must be.
- `halves = true`: a 64-bit integer counts too where its two 32-bit
  halves are both written in one file.
- `at_least` is how many of the values must be written in one
  package's files, each counted once, so that one common number never
  counts. A value no other code writes may stand alone (`at_least =
  1`).
- `with` is values of the other kind (`integers` or `strings`, with
  their own `at_least`) that must be written in the same package too:
  numbers too common to count alone that count beside a name.
- A set that is wrong is left out and said (no values, an `at_least`
  it could never meet, a value that is not an integer, an empty
  string, a table with values beside it, `halves` with no integers, a
  `with` that is wrong, a second set of one name); the rest stand. A
  key that is not one of these refuses the whole file, said as a
  problem.

Never a library's name: a set is what an algorithm or a protocol is,
written by every library that does it.

## What macOS calls its files

`[types]` is why a language's files get drift's preview when you press
Space in Finder, and are offered drift in Open With. macOS offers a
file to a previewer only if the previewer names the file's type
exactly, so each pack lists its own, and the app's bundle is built
from the lists (`make pack-types KIND=quicklook` prints one).

```toml
[types]
known = ["public.c-source", "public.c-header"]

# A type macOS does not have, which drift declares.
[[types.declare]]
identifier = "com.brettbergin.drift.rust-source"
extensions = ["rs"]                   # must be among the pack's own
description = "Rust source"           # the default: the title and "source"
conforms = ["public.source-code"]     # the default
```

`mdls -name kMDItemContentType file` says what macOS calls a file. If
it says `dyn.` and a run of letters, macOS has no type for it and the
pack must declare one, under `com.brettbergin.drift.`. Three things
no pack claims, and why, are in a comment in the packs they would be
in: plain text and HTML (macOS keeps them), files with no extension
(only to be had by taking every such file), and `.ts` (macOS calls it
video).

## Its language server

List candidate programs in preference order. Set `lsp.language_id`
when a server uses a different name for the language, for example
`"shellscript"` for Bash. A Python pack could offer these two choices.

```toml
[lsp]
[[lsp.servers]]
name = "pyright"
command = ["pyright-langserver", "--stdio"]
install = "npm install -g pyright"
provide = { by = "npm", package = "pyright" }

[[lsp.servers]]
name = "pylsp"
command = ["pylsp"]
install = "pip install python-lsp-server"

[lsp.servers.settings.pylsp.plugins.pycodestyle]
enabled = false
```

When a file opens, drift tries the project (`node_modules/.bin`,
`.venv/bin`, `venv/bin`), then the shell search path and drift's
server directory. A relative path such as `tools/bin/server` starts
at the project root. See [server settings](config.md#language-servers)
for command overrides and configuration precedence.

The innermost open folder containing the document sets its workspace.
For a standalone file, use the nearest enclosing project below the
home directory or the file's own directory. Within that workspace,
`root_markers = ["go.work", "go.mod"]` selects the closest ancestor of
the file containing either marker. With no match the workspace itself
is the server root. Identical commands share a server only for the
same workspace and root. Closing the workspace stops its servers.
See [server selection](../engine/crates/drift-kernel/src/lsp.rs).

### Servers drift gets itself

When no candidate is installed and `languages.get_servers` is on,
drift can install the first candidate with `provide`. Otherwise it
shows `install`. An explicit user command disables automatic supply.
Downloads live outside the signed app.

- macOS uses `~/Library/Application Support/drift/servers`.
- Linux uses `$XDG_DATA_HOME/drift/servers`, normally
  `~/.local/share/drift/servers`. `DRIFT_DATA_DIR` overrides the
  drift data directory.

| `by` | What drift does | Pinned by |
|---|---|---|
| `npm` | Gets Node from nodejs.org, checks it against the SHA-256 drift pins (`ServerSupply.pinnedNode`), and installs drift's own lockfile with it (`npm ci --ignore-scripts`). The program runs with that Node, whatever Node is on the search path. | `servers/npm/package.json` and its `package-lock.json`, which hold every package's version and checksum. A pack names the package, and a test holds the two together. |
| `go` | `go install package@version`, with the Go on the search path. | `version`, which must be a version and not `latest`. |
| `gem` | `gem install package --version version`, into drift's folder, with the Ruby on the search path, which must be Ruby 3 or later. The program runs with that Ruby. | `version`. |

Go and Ruby must already be installed. Server dependencies include
Pyright (MIT), typescript-language-server and TypeScript (Apache-2.0),
vscode-langservers-extracted (MIT, HTML, CSS and JSON), gopls
(BSD-3-Clause), ruby-lsp (MIT) and Node (MIT).

## Kinds of project

A pack can declare kinds of project, which a folder's profile then
finds as it finds the kinds read in code (Python, Node, Rust, Go,
Swift, Make, Docker):

```toml
[[project]]
kind = "cmake"
markers = ["CMakeLists.txt"]          # any of these makes a folder one
runtime = [".cmake-version"]          # first line of the first there
environment = ["build"]               # first folder there
tasks = [
  { name = "build", command = "cmake -B build && cmake --build build" },
  { name = "test", command = "ctest --test-dir build", when = ["CTestTestfile.cmake"] },
]
```

Only `kind` and `markers` are required. `manager` names the package
manager. Use file or directory names within the project for markers,
runtime and environment. A task with `when` needs at least one of the
listed files. A nested project can have its own marker. Built-in
detectors take precedence for the same kind in the same directory.

## Queries

Embedded language names, including Markdown fences, match a pack's
name, aliases, modelines, extensions or shebang interpreters in that
order, ignoring case. `syntax.languages` lists the accepted `names`.

A pack's queries are its own files of the usual names. To use others,
or another pack's, list them:

```toml
[queries]
highlights = ["javascript/highlights.scm", "highlights.scm"]
```

**Where two patterns take the same node, the later one wins**, and a
node inside another paints over it. So put what any identifier is
first and what a call or a definition makes of it after. Grammar
repositories differ on this: some order their queries the other way
round, and those need reordering here. The pack's tests say when.

Capture names become roles by the longest beginning drift knows:
`keyword.function` is a keyword, `string.escape` an escape. The roles
are in [theme.md](theme.md). A name drift knows no beginning of paints
nothing; `@none` clears what is under it.

An injection (`@injection.content`, with `@injection.language` or
`#set! injection.language`) is parsed in place and painted over what
the outer language made of it; where it paints nothing, the outer color
stays. The content's named children are left out of it unless the
pattern sets `injection.include-children`.

## What a file defines

`tags.scm` is the outline: what Go to Symbol lists. A pattern that
captures a name as `@name` and all of the thing as `@definition.kind`
defines one; `kind` is yours to choose (`function`, `class`) and is
shown beside the name. Patterns that find uses (`@reference.call`) are
allowed and do nothing yet.

```
(function_definition
  name: (identifier) @name) @definition.function
```

A thing is inside another when its `@definition` node is inside the
other's, so capture the whole of each thing, not its parent. Where the
tree does not nest the way the outline should, say the level with a
number on the end: Markdown's headings are `@definition.heading.1` to
`.6`. What two patterns both find is what the first says it is, so put
a method before any function.

## Where names are declared

`locals.scm` lets a use of a name be colored as what it names: a use of
a parameter as the parameter, whatever the name looks like, while the
same name outside its function is what its spelling makes it. It is
tree-sitter's usual locals query. `@local.scope` is a stretch that what
is declared in it does not leave, `@local.definition` declares a name
(`@local.definition.function` and the like are the same to drift), and
`@local.reference` is a use:

```
[(function_definition) (lambda)] @local.scope
(parameters (identifier) @local.definition)
(identifier) @local.reference
```

A use of a name declared before it, in a scope it is in, takes the
color the highlights query gives the declaration; a use of anything
else keeps its own. A highlights pattern with `(#is-not? local)` (a
builtin's name) is left out for a name that is local. What is declared
outside every scope is not looked at, and nor is a declaration more
than 16 KB above what is being colored: colors are found for what is
on screen, and that is how far up drift looks for what a name there
was declared as.

## What folds

Any text folds by indentation, with no help from a pack: a line folds
what is indented under it, up to the next line that is not indented
further. So most languages need nothing here.

`folds.scm` is for a language where indentation does not say: capture
as `@fold` each thing that should fold under the line it starts on.
Markdown's is a section under its heading, and TOML's a table under
its name:

```
(section . (atx_heading)) @fold
```

Capture only things that start with their own heading. A node that
starts where its first child does, and holds a run of siblings (a
block of statements, a mapping), would fold the whole run under its
first member. Blank lines at the end of what is captured stay in view.
Where a pack and indentation would both fold a line, the pack's is the
fold.

## Highlight snapshots

`expect.txt` is written by hand, from the language and before looking
at what the queries do. One line each, `role: text`: the first `text`
in the sample is all of that role. `before{{text}}after` picks an
occurrence by what is around it. At least five must hold.

```
keyword: def
function: greet
string: """Says hello."""
function: static int {{greet}}(
```

`sample.snap` is every color in the sample. Make it, read it, and keep
it if it is right:

```bash
DRIFT_SNAPSHOTS=write make test
```

Queries copied from a grammar's repository keep that repository's
license; add the pack to `packs/NOTICE.md`.

## Partial capability tables

A pack with a limited effects table declares its supported capability
names at the top of its own flow.toml, before any tables.

```toml
coverage = ["config"]
```

If a rule for the path requires an unlisted capability, the result
includes the file under the language reason for incomplete checks.
The folder's unsupported setting determines whether this blocks.
A validation rule can still check values and an active configuration
rule still runs. An omitted list keeps the existing behavior for
packs with a nonempty effects table. A missing effects table cannot
establish coverage. A listed capability describes the cases tested
in the [language matrix](language-matrix.md). See [coverage limits](conformance.md).
