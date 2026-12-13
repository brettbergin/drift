# Language packs

A language is a folder under `packs/`, named for the language. Adding a
language is adding its folder; no Rust and no Swift changes. `make
grammars` builds its grammar, the tests find it, and the app carries it.

```
packs/python/
  language.toml        how to tell its files, how it comments, its grammar
  queries/
    highlights.scm     what each piece of text is
    injections.scm     where another language starts (optional)
    tags.scm           what a file defines (optional)
    folds.scm          what folds where indentation does not say (optional)
    locals.scm         where names are declared and used (optional)
  flow.toml            its sources and sinks, for flow (optional; flow.md)
  effects.toml         its runtime's doors (optional; below, and flow.md)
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
macOS the app runs on (docs/releasing.md, The oldest macOS). The
repository must carry the generated parser; a C++ scanner is not
built.

## Its tests

`[tests]` says which of the language's files are its tests and not its
program. Flow leaves them out (`docs/flow.md`).

```toml
[tests]
files = ["test_*.py", "*_test.py", "conftest.py"]   # whole names
folders = ["tests", "src/test"]                     # folders' names
```

A name in `files` is a file's whole name, `*` standing for any run of
characters; it has no `/` in it. A name in `folders` makes a test of
every file of the language under a folder of that name, at any depth;
with a `/` in it, under such a run of folders (`src/test` is
`app/src/test/...`, not `src/main/test/...`). Names are matched against
the path from the folder's root, in the case they are written in. Both
are optional; a pack with no convention for its tests says none. Only a
file of the pack's own language is its test: Python's `tests` is not a
Go file's.

What the packs say:

| Pack                              | Files                          | Folders          |
|-----------------------------------|--------------------------------|------------------|
| Go                                | `*_test.go`                    | `testdata`       |
| Python                            | `test_*.py`, `*_test.py`, `conftest.py` | `tests` |
| JavaScript, TypeScript, TSX       | `*.test.*`, `*.spec.*`         | `__tests__`, `test`, `tests` |
| Rust                              |                                | `tests`          |
| C                                 |                                | `test`, `tests`  |
| Swift                             |                                | `Tests`          |
| Bash                              |                                | `test`, `tests`  |

Rust's tests written inside a file (`#[cfg(test)] mod tests`) are part
of that file, and are read with it.

## What Flow reads: flow.toml

`flow.toml` is the pack's catalog for Flow: what a function and a call
are in the language, and its sources, sinks and marks. docs/flow.md
("Rules") says how each is read. Its queries are tree-sitter queries
over the pack's grammar, each a key:

| Key | What it finds |
|---|---|
| `functions` | A function, as `@function`, by its `@name`; `@local` too where the name is bound where it is written |
| `calls` | A call, as `@call`, and what is called, as `@callee`; a macro's call as `@macro` too |
| `imports` | What a file imports: the `@module`, the name it is known by as `@local`, the `@name` taken from it. A module taken in with no name the file can call it by is `@loaded`, alone (`from m import *`, `import "./m"`, Rust's `mod m;`), and a file taken in by its path `@loaded.path` (Rust's `#[path = "m.rs"]`, `include!`): they bind nothing, and say only what the folder's own code reaches (docs/flow.md, What is left out, and what the gate still holds) |
| `spaces` | What functions are written in, each all of it as `@space`: by its `@name` and as `@module` (Rust's `mod name { }`, Ruby's `class` and `module`), as `@type` (Rust's `impl` and trait, a Go method), or as `@own` (Ruby's `class << self` and `def self.name`); and the package a file says it is of, as `@package` (Go). Optional. Calls between files in Go, Rust and Ruby are worked out from it: without it they are found by name alone |
| `uses` | What may be a mention of a door (effects.toml, below): a name or a chain of names as `@use`; what holds names that are no mention as `@skip`; a type only as `@typed`; what is asked about and not used as `@tested`; a type made a value of as `@made` (with `@use`); a call that takes a name out of what it is handed (`getattr`) as `@looked`. A door named and not called is found through it (docs/flow.md, Mentions), so a pack without it finds calls only |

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

Its marks are what places are for, to be passed or to be held to one
place: a pack ships few. The lists of libraries it once shipped as
families (`cipher`, `http-client`, and the rest) are retired into
capabilities: what makes a call one of a family is the effect it has
(effects.toml, and capabilities.toml, below), and `calls = "cipher"`
is read as the capability `encryption` (docs/flow.md, "Families, read
as capabilities"). The engine keeps one table of the names those rules
had, family and language to rule name, so that a break accepted under
one is known by it still; it names no library, and nothing is added to
it. `deserialize` (`pickle.loads`, `yaml.load`, `Marshal.load`) stays a
mark of the Python, JavaScript and Ruby packs: unsafe loading is a
property of an interface, not an effect.

## Its runtime's doors: effects.toml

`effects.toml` is the pack's boundary table: the names of the
language's own runtime and standard library through which a program
touches the world outside itself, each with the one effect it has
(docs/capabilities.md, docs/flow.md "Effects"). It is read with the
pack's `flow.toml`, and only a pack that has a `flow.toml` is read at
all.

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
  capability (docs/capabilities.md, "Mentions of a door"). A loader
  may say `arg`, which thing it is handed names what is taken in
  (from 0), and `path = true`: it is handed a file's path and no
  module's name (`runpy.run_path`, `require_relative`). Such a one is
  no mention of a door. A loader handed strings written out that name
  a file of the folder's also says that the file is taken in: what
  the folder's own code reaches under a directory left out by its
  name (docs/flow.md, What is left out, and what the gate still
  holds).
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
  is known by the last part of its path (`@path`, docs/flow.md).
- In Rust and in Ruby a file says what is called another way, and a
  door is written to match (docs/flow.md "Effects", "Rust" and
  "Ruby"). In Rust `module` and a name are one path, joined by `::`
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

One file for every language, `packs/capabilities.toml`, beside the
packs' folders: the kinds of work drift tells apart by effects alone
(docs/capabilities.md; docs/flow.md, Capabilities). It is read with
the packs, from the folder they are in. A folder of packs without it
has no capabilities and nothing wrong.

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

- `name`, `title`, `does` and `effects` are required; `except`,
  `quiet`, `weight` and `words` are not. `weight` (50 left out) decides
  which capabilities a call of a package's name carries where its
  effects fit several: only the heaviest (docs/flow.md, Capabilities). An effect is one of those `effects.toml` may name.
- A place carries the capability if its effect is one of `effects` or
  under one, and is not one of `except` or under one.
- `quiet = true` is for what a program does everywhere by its nature
  (reading a file, reading the clock, printing): the census counts it
  as any other and says it last. It is a flag and not a rank: among
  the quiet, and among the rest, the order is by what the folder does.
- `words` are words, in lower case, that a package's own names use
  for this kind of work (`query` for `database`, `encrypt` for
  `encryption`). They tell nothing by themselves and no call carries a
  capability by them: the census suggests a package whose calls carry
  no capability but other network, or none, as one a folder might
  claim for each capability whose words its names say (docs/flow.md,
  "Unclaimed packages"). They are words of a kind of work, never names
  of libraries.
- `may_be` are effects of other capabilities that may be this one
  though no table says so, each with those under it (`net.raw` and
  `proc` for `http`): a call of such a door is said as not sure under
  a requirement over this capability, and never blocks
  (docs/capabilities.md, "What may carry another").
- An entry that is wrong is left out and said (a name that is not
  lower-case words with hyphens, an effect that is none, no effects,
  something excepted that is under none of them, a second of one
  name, a key that is not one of these); the rest stand.
- The order of the file is the order capabilities are said in where
  nothing else orders them.

A folder's own `.drift/flow.toml` takes the same keys in its
`[[capability]]` tables, with `sanctioned`, `functions`, `packages`
and `dismissed_packages`, over these (docs/flow.md, Capabilities).

A family that was retired is read as one of these, and some of an
effect of it (docs/flow.md, "Families, read as capabilities"):
`cipher` is `encryption`, `password-hash` and `hash` are `hashing` by
`crypto.kdf` and `crypto.digest`, `token` is `signing`, `random` is
`random`, `sql-connect` is `database`, `http-client` is `http`, and
`subprocess` is `subprocess`. A name of these that a family's mapping
uses is not to be changed.

## The constants of algorithms: constants.toml

One file for every language, `packs/constants.toml`, beside
capabilities.toml: the numbers and strings a package's own code cannot
help writing when it does a kind of work itself (SHA-256's round
constants, the AES S-box, Postgres's startup codes), each set evidence
of a capability (docs/flow.md, "Constants as evidence"). Evidence is
said with a suggestion and in a review, and nothing more: no call
carries a capability by it, and nothing blocks on it. A folder of
packs without the file has no sets and nothing wrong.

```toml
[[set]]
name = "SHA-256 round constants"   # what evidence calls it
capability = "hashing"             # what it is evidence of
integers = [0x428a2f98, 0x71374491, ...]   # 64 of them
at_least = 16                      # how many must be written

[[set]]
name = "SHA-512 round constants"
capability = "hashing"
integers = ["0x428a2f98d728ae22", ...]     # wider than TOML's integers
halves = true                      # or both 32-bit halves in one file
at_least = 16

[[set]]
name = "AES S-box values"
capability = "encryption"
table = [0x63, 0x7c, 0x77, 0x7b, ...]      # matched as a run
at_least = 16                      # this long a run

[[set]]
name = "MySQL handshake values"
capability = "database"
strings = ["mysql_native_password", "caching_sha2_password", "sha256_password"]
with = { integers = [0x200, 0x8000, 0x80000, ...], at_least = 3 }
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

`[lsp]` names the programs that can serve the language. drift starts
the first one it finds when a file of the language is opened in a
window, one server for each folder. When none is found, drift gets the
first itself if it says how (`provide`, below) and the
`languages.get_servers` setting lets it; otherwise it says which is
missing and shows `install`, the command a person would run to get it.

```toml
[lsp]
language_id = "shellscript"   # what servers call the language, when
                              # that is not the pack's name

[[lsp.servers]]               # the one to try first, first
name = "pyright"
command = ["pyright-langserver", "--stdio"]
install = "npm install -g pyright"

[[lsp.servers]]
name = "pylsp"
command = ["pylsp"]
install = "pip install python-lsp-server"

[lsp.servers.settings.pylsp.plugins.pycodestyle]   # optional: settings
enabled = false                                    # for the server above
```

A server can set `root_markers = ["go.work", "go.mod"]`, as the Go
pack does. Each marker is a file name. From the document's directory
up to the opened folder, the nearest directory containing any marker
becomes the server's working directory and sole workspace folder.
Modules with different roots get separate servers. With no match or
no markers the opened folder is used. Program lookup and folder
settings stay with the opened folder. Closing it stops all its servers.

### Servers drift gets itself

```toml
[[lsp.servers]]
name = "pyright"
command = ["pyright-langserver", "--stdio"]
install = "npm install -g pyright"
provide = { by = "npm", package = "pyright" }
```

`provide` says how drift gets the server when its program is found
nowhere, and it is got only then, once, when a file of the language is
opened. Everything is got into `~/Library/Application
Support/drift/servers`, whose `bin` is looked in after the search path:
a server you installed yourself is always used first, and one your
settings start some other way (`servers.<name>.command`) is never got.

| `by` | What drift does | Pinned by |
|---|---|---|
| `npm` | Gets Node from nodejs.org, checks it against the SHA-256 drift pins (`ServerSupply.pinnedNode`), and installs drift's own lockfile with it (`npm ci --ignore-scripts`). The program runs with that Node, whatever Node is on the search path. | `servers/npm/package.json` and its `package-lock.json`, which hold every package's version and checksum. A pack names the package, and a test holds the two together. |
| `go` | `go install package@version`, with the Go on the search path. | `version`, which must be a version and not `latest`. |
| `gem` | `gem install package --version version`, into drift's folder, with the Ruby on the search path, which must be Ruby 3 or later. The program runs with that Ruby. | `version`. |

drift does not get Go or Ruby: without them, it says so and shows
`install`. Nothing got is part of the app, so the app's signature does
not cover it, and nothing in the app is needed to run it: Node is
signed by its makers, and the rest is scripts and what Go builds on
this Mac. The servers drift gets this way are pyright (MIT),
typescript-language-server (Apache-2.0) with TypeScript (Apache-2.0),
vscode-langservers-extracted (MIT, the HTML, CSS, and JSON servers),
gopls (BSD-3-Clause), and ruby-lsp (MIT), with Node (MIT).

A server's `settings` are given to it as its options when it starts
(`initializationOptions`), and when it asks for its configuration it is
answered from them by section: `pylsp.plugins` is the table under
`pylsp` and then `plugins`, no section is all of them, and a section
that is not there is answered with nothing.

The program is looked for in the project (`node_modules/.bin`,
`.venv/bin`, `venv/bin`) and then on your shell's search path. Given
with a folder (`"tools/bin/server"`), it is that file, from the
project's root. Two packs that name the same command share one running
server, which is how TypeScript, TSX, and JavaScript are one. A pack
no file is in by itself names none.

A code block in Markdown, or any language named inside another, is
found by any name the pack answers to, in any case: its own, then an
alias, a modeline's name, an extension, a `#!` program. So `py`,
`python3`, and `golang` need no alias, and `cpp` and `c++` select
the C++ pack. `syntax.languages` lists each pack's `names`.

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

Only `kind` and `markers` are needed; `manager` names what manages its
packages. A task with `when` is offered
only if one of those files is in the project's folder. Every name is a
file's or folder's name in the project's folder, never a path. A
folder under the root with a marker is a project of its own, and a
file's language server starts in the nearest folder above it that is a
project of any kind. Where the code already found a kind in a folder,
a pack's detector of the same kind adds nothing there: the code is for
the kinds whose files need reading.

## Queries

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

## Tests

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
in the language matrix, with the limits in docs/conformance.md.
