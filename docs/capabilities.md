# Capabilities: one way to do each common thing

drift holds a codebase to one sanctioned way of doing each common
thing (calling out over HTTP, logging, reading configuration and
secrets, checking a feature flag, reading the clock, reporting an
error, authenticating, encrypting, reaching the database), finds
where it is done several ways today, and refuses a commit that adds
another. It works out what code does from the effects it has at the
edge of the language's runtime, followed up the call graph, and not
from lists of libraries. This says what it does and how, with the
milestones it was built in kept as history (Milestones, Status);
docs/assertions.md is the gate it stands on.

## Which rule applies to a file

Run `drift capabilities policy svc/tasks/new.py --capability logging`
from the checked folder. The target need not exist. Use `--json` for
the rule, source, inherited chain, scope, relative root and allowed
places. This reads the local working policy. Use the staged or commit
gate to validate its signature and enforce it.

To opt in, put `policy_version = 1` at the top of
`.drift/flow.toml`, before the first table. The repository carries
all four layers. For example, a team that shares a logging standard
can allow fewer implementations within one module.

```toml
policy_version = 1

[[require]]
name = "Company logging"
scope = "organization"
capability = "logging"
only_in = ["common/log.py", "svc/local.py", "legacy.py"]

[[require]]
name = "Product logging"
scope = "repository"
capability = "logging"
only_in = ["common/log.py", "svc/local.py"]

[[require]]
name = "Service logging"
scope = "module"
root = "svc"
capability = "logging"
only_in = ["common/log.py", "svc/local.py"]

[[require]]
name = "Background jobs"
scope = "directory"
root = "svc/tasks"
capability = "logging"
only_in = ["common/log.py"]
```

A call in `svc/tasks/new.py` is held to Background jobs. It may
call the shared logger, but may not print directly. A call in
`svc/local.py` is held to Service logging. All paths start at the
checked folder, including places outside a child scope. Roots are
literal directories. A scope matches whole path components.

Layers are optional. Organization comes first, followed by repository
(the default), module and directory. Within a layer the deepest matching
root wins. A module cannot start inside a directory policy for the
same capability. Two rules at the same scope for the same capability
are an error. A child may remove places or restrict an allowed file
pattern to a function in it. Repeat inherited patterns exactly. Drift
does not guess whether one arbitrary glob is a subset of another.
Retain inherited sealed entries and any restriction on calls to
unrecorded packages. Only an explicitly overridable parent permits
different places. See [review authority](gate.md#review-authority-for-a-capability)
for delegated exceptions, signature thresholds and separate changes.
The policy lookup lists explicit authorities along the chain.

Where no rule applies, the command counts confirmed sites per local
implementation. A unique leader is an advisory inference. A tie or
missing evidence is uncertain. Inferences never add rules or exceptions
and cannot block a commit.

Unversioned rules retain their previous behavior. Before migrating,
review any independent rules for the same capability and assign
unambiguous scopes. Edit versioned rules by name in the policy file.
The unscoped choice command cannot extend an existing scoped rule.
Review the diff and the scope changes reported by `drift gate seal`
with the owner. Use a checker that supports the new schema. To roll
back, restore the previous policy text and have the current owner seal
that change with a fresh serial.

## Keep existing callers of a legacy helper

Choosing a standard normally restricts implementations. To prevent new
calls to a particular old helper as well, preview the choice first.

    drift gate init --capability config=shop/config.py::read_setting --dry-run

The preview lists eligible helpers with their resolved and ambiguous
call locations. Review which calls should stay, then name each helper
to freeze. For example, to keep only the current callers of
`get_old_setting`, run the following command. Add `--dry-run` to
review the selection without writing.

    drift gate init --capability config=shop/config.py::read_setting --freeze config=shop/legacy.py::get_old_setting

The same `--freeze CAP=FILE::FUNCTION` option works with
`drift capabilities choose`. Repeat it to select several helpers.
In the Flow Console, choose the standard, review each helper and its
callers, and check the helpers that should receive no new calls.
The boxes start unchecked.

A frozen entry on the capability requirement records the helper and
the resolved caller identities in `.drift/flow.toml`. Review and seal
that policy with the owner. Unresolved targets are reported separately.
An unrelated function with the same name does not inherit this rule.
Adding a resolved call in an existing caller file still counts as new.
An ordinary file exception for the implementation cannot cover it.

The identity includes the helper, caller file, enclosing functions and
call expression. Identical calls in one function are counted separately.
Moving lines alone keeps the identity. Changing the expression, even
its arguments, needs review. Repeating a choice keeps the original
caller list. Review that list when deleting a caller or completing a
migration. Remove the frozen entry and seal the change to retire the
rule. A missing or ambiguous helper definition makes the scan incomplete.

## Why this, and why not families

An agent without the whole codebase in view writes a second HTTP
client, a third way to read configuration, a fourth logger. Each
change reads well alone. The gate (docs/assertions.md) refuses a
commit that breaks an assertion, and Only Allowed Here is the assertion that
holds "one way". What it held first, the families, was too narrow and
too literal:

- **Families were lists of library names.** `http-client` was
  `requests.get`, `httpx.Client`, and forty more, per language, kept
  by hand in each pack. A library written next year, an alias, or a
  folder's own wrapper round `socket` is not on the list. The list is
  a grep with a table behind it.
- **Families were security plumbing.** Ciphers, tokens, password
  hashes. Encryption was an example of the foundation, not the
  foundation: the things a codebase wants done one way are mostly
  ordinary (HTTP, logging, configuration, the clock).

So the unit is the **capability**, and what makes a call one is what
it does. The families are retired into it (C10): `calls = "cipher"` is
read as the capability `encryption` (Definition, below).

## The model

**Effects.** A program touches the world outside itself through a
small set of doors its runtime gives it. drift names them:

| Effect | What it is |
|---|---|
| `net` | A socket opened or used. `net.http`, `net.smtp`, `net.dns` where the runtime's own door says the protocol; `net.raw` otherwise |
| `fs.read`, `fs.write` | A file opened, read, written, removed, renamed |
| `env` | An environment variable read (`env.write`: set) |
| `proc` | Another program started, or this one replaced |
| `clock` | The time of day or a timer read; `clock.sleep` |
| `random` | Randomness, `random.secure` where the runtime says so |
| `crypto` | A cipher, digest, signature, or key derivation primitive (`crypto.cipher`, `crypto.digest`, `crypto.sign`, `crypto.kdf`) |
| `db` | A database driver's connection or statement |
| `stream` | Standard output or error written |
| `native` | Code drift cannot read (a C extension, FFI): effects unknown |

In Python, `print` uses standard output by default. Explicit standard
streams count too. A direct `io.StringIO()` destination or a simple
assignment to one in the same block has no standard output effect.
An unresolved destination is uncertain. `input()` reads without
printing, while `input("Name")` writes a prompt. These distinctions
concern the output capability only.

**The boundary table.** Each language pack carries one small table,
`packs/<language>/effects.toml`, of the runtime's doors: for Python,
`socket.socket`, `http.client.HTTPConnection`, `open`, `os.environ`,
`subprocess.Popen`, `time.time`, `os.urandom`, `hashlib.*`,
`sqlite3.connect`, and their like. It names only the language's own
runtime and standard library, which is small and changes slowly, and
(because drift cannot read compiled code) the few native-bound
packages that are themselves the door for `crypto` and `db`
(`cryptography`'s bindings, `psycopg2`). A few dozen lines a
language. `requests`, `httpx`, `axios`, `reqwest` are in no table.

**Propagation.** A function has the effects of what it calls. drift
already works out calls for Flow (imports, a language server's
answers, then names: `Resolved`); effects go up the same graph. A
function's **effect summary** is each effect it reaches, with the
chain that reaches it (`api_get` -> `requests.get` ->
`urllib3...urlopen` -> `http.client.HTTPConnection`: `net.http`) and
whether every link is sure. A link worked out by name alone, or one
of several candidates, makes the effect **unsure**: said, counted,
and never a reason to block.

**Dependencies are read, not listed.** `requests.get` has `net.http`
because drift reads `requests` where it is installed (a virtualenv's
`site-packages`, `node_modules`, the Go module cache or `vendor/`,
cargo's registry, the gems) with the same reader, and finds that it
reaches the runtime's HTTP door. Only packages the folder imports
are read, each once: a package's summary (each name it exports, the
effects it reaches) is kept in the Flow cache by its content, so a
second folder using the same version reads nothing.

**The effects lock.** What was derived for the folder's dependencies
is written to `.drift/effects.lock`: per package and version, the
effects of each name the folder uses, and how it was known (read,
the boundary table, or declared by a person). It is committed and
sealed with the other `.drift` files. `drift check` in CI, with no
dependencies installed, reads the lock, so the same commit gets the
same answer everywhere. What drift read blocks nothing until a person
confirms it in the lock, by package and effect (Enforcement,
"Confirmed"). A package a commit starts to use that is neither in the
lock nor readable where the check runs is **unrecorded**: said, with
the command that records it, and blocking only where the folder
asserts `no_unrecorded = true`.

**Capabilities.** A capability is a name for a kind of work, defined
by a **fingerprint**: the effects a function has, and its shape (what
it takes, what it hands back, whether it is async). drift ships a
short, language-neutral list of capabilities that effects alone tell
apart (`packs/capabilities.toml`):

| Capability | Fingerprint |
|---|---|
| HTTP calls | `net.http` |
| Other network | `net.raw`, `net.smtp`, ... |
| Database access | `db` |
| Configuration and secrets | `env`, or `fs.read` whose result is handed back keyed by a name |
| Subprocesses | `proc` |
| Clock | `clock` |
| Randomness | `random` |
| Encryption, hashing, signing | `crypto.*` |
| Logging and output | `stream`, or the runtime's logger |
| File storage | `fs.write` |

A folder adds its own in `.drift/flow.toml` (`[[capability]]`), and
that is the only way for a capability with no effect to tell it by
(money arithmetic, validation, a feature-flag check, authentication
in one framework): a person **points at** the function that is the
way, drift takes its fingerprint (effects, shape, what it calls, and
a normalized form of its body), and names it.

**Ways.** A way of doing a capability is a place the folder's own
code crosses into it: a function of the folder's that calls
something outside it (a dependency, the runtime) carrying the
effect. Ways that go through the same dependency are grouped ("via
`requests`: 3 wrappers, 14 direct calls"). A function of the folder's
that others call for it is a wrapper, and a candidate for the
sanctioned way.

## Discovery: the census

The census (`flow.capabilities_*`, `drift capabilities`, `drift gate
init`, the console) is taken over capabilities. The family census
(`flow.census_*`) answers in its old shape for the windows that read
it, each retired family read as its capability. For each capability with a way
in the folder: every way, how many calls there are of it, the files
that use it, the chain that makes it one, and how sure drift is.
Capabilities are ranked by **spread** (how many separate ways, over
how many files), so "HTTP is done 4 ways across 31 files" comes
before "the clock is read in one place". It is a query over what the
Flow cache already holds for each file (functions, calls, imports),
with effect summaries kept the same way: nothing is parsed again.

**Look-alikes.** For a capability a person pointed at or sanctioned
a function of (docs/flow.md, "Fingerprints and look-alikes"), drift
also lists functions shaped
like the sanctioned one (the same normalized body or nearly, the same
callees, the same parameters). They are suggestions: shown with what
matched, never counted as ways, never blocking, and a person can turn
one into a way by confirming it or dismiss it for good.

**Unclaimed packages.** A library written in the language itself is
outside what effects say: a database driver of that kind reaches only
a socket (other network), and a cipher of that kind reaches no door.
The census suggests claiming such packages (docs/flow.md, "Unclaimed
packages"): those the folder's own code calls whose calls carry no
capability but other network, or none, ranked by whether their own
names say a capability's words (`words` in `packs/capabilities.toml`:
`query`, `encrypt`, never a library's name) and then by spread, each
with what drift knows of it and what it could be claimed for.
Suggestions as look-alikes are: never counted, never blocking. A
person claims one (`packages`, and `claims` for a socket), and its
calls carry the capability from then on, held as any way is; or
dismisses it for a capability (`dismissed_packages`).

## Definition: choosing the way

Two doors, one result:

- **From the census.** Choose one way of a capability as sanctioned.
  drift shows what that would write and break, then writes it.
- **By pointing.** On a function's definition, Make This the
  Sanctioned Way: drift shows the capability its fingerprint says it
  is (or asks for a name where none fits), finds the other ways and
  the look-alikes, and writes the same thing.

What is written, all in `.drift/` and all waiting for a seal:

```toml
[[capability]]
name = "http"
title = "HTTP calls"
sanctioned = ["app/net/client.py::request"]

[[require]]
name = "one way to call out over HTTP"
capability = "http"
only_in = ["app/net/client.py::request"]
message = "Call out over HTTP with app.net.client.request"
```

and each place that breaks it today in `.drift/accepted.toml`, as
debt (`why = "there when http was given one way"`), those drift is
not sure of too, so that a lock written later does not make them new;
and, where calls of a package carry the capability and were only read
where it is installed, `.drift/effects.lock`, so that they hold.
`capability = ` in a requirement is Only Allowed Here over the calls that
carry the capability across the folder's edge: it goes alone (no
`calls`, `from`, `to`, `through` or `by`), and `only_in` is required.
Choosing the same capability again adds its places to the one
requirement.

**The families, retired.** A folder that wrote `calls = "<family>"`
before capabilities keeps it: it is read as Only Allowed Here over the calls
that carry the family's capability with one of its effects, and the
break of a call is known by the fingerprint it had, so debt accepted
under the lists is accepted still:

| Family | Capability | Effects |
|---|---|---|
| `cipher` | `encryption` | `crypto.cipher` |
| `password-hash` | `hashing` | `crypto.kdf` |
| `hash` | `hashing` | `crypto.digest` |
| `token` | `signing` | `crypto.sign` |
| `random` | `random` | `random` |
| `sql-connect` | `database` | `db` |
| `http-client` | `http` | `net.http` |
| `subprocess` | `subprocess` | `proc` |

`hashing` stays one capability, as shipped; the two families that
were in it are told apart by the effect (a key derivation is a
password's). `deserialize` is not retired: loading what is unsafe to
load is a property of an interface, not an effect, and the packs keep
its marks. What a list found that a capability does not (a package
not read, a library that does its work in the language itself, a
declaration such as `attr_encrypted`) is no longer found, and what a
capability finds that a list did not is: docs/flow.md, "Families, read
as capabilities", has both, and a folder that wants a call held that
no effect tells writes its own mark, as ever.

**Which capability a package's call carries.** A call of a name of a
package carries only the heaviest capabilities whose effects it has
(`weight` in `packs/capabilities.toml`: HTTP 100, other network 90,
database 100, config 50, ...), so a call that reads the environment
and opens a socket on its way to HTTP, all of it worked out by
imports, is HTTP and not also configuration and other network. What a call does certainly
decides before a guess: where any of its effects that fits a
capability was read with every link by an import, only those are
weighed, so werkzeug's `send_file`, which reads a file and reaches a
digest only through a method's name, reads files and is no way to
hash. A call whose every effect is a guess carries the heaviest of
them and never blocks. And a certain effect with a heavier guess
beside it (`requests.get` reads `HTTP_PROXY` for certain and reaches
the network by a method's name) carries its own capability and does
not block either: which of the two is the call's work cannot be told.
A folder can say outright that a package does a capability and
nothing else it claims:

```toml
[[capability]]
name = "http"
packages = ["httpx"]
claims = ["net"]        # left out: the roots of the capability's effects
```

The census and the requirement go by the one function that decides
this (`Capabilities::carried`). A call of the runtime's own door
carries every capability that fits it.

## Enforcement

The gate does not change: `drift check`, the three hooks, the ledger,
the seal, CI. What changes is what an Only Allowed Here can name, and that
the seal is over `.drift/effects.lock` too where there is one. A commit
that adds a call carrying `net.http` outside the sanctioned place is
refused, and told why and what to do:

```
app/billing/sync.py:41  httpx.post(url, json=rows)
  breaks: one way to make HTTP calls
  why:    httpx.post reaches net.http (httpx 0.27.2, read)
  use:    app.net.client.request, defined at app/net/client.py:18
```

**Where it holds.** In the folder's own code. A file is left out
only by a rule (docs/gate.md, What a check leaves out): what the
sealed `.drift/flow.toml` lists in `ignore`, which is an owner's
word; and a file under a directory called `vendor`, `node_modules`,
`third_party`, `thirdparty`, `.github`, `benches` or `benchsuite`, or
a test, only while nothing of the folder's own code imports it or
calls into it. A door put under `app/vendor/` or `tests/` and
imported from the application is the folder's code, and is refused as
it would be anywhere. A package kept where its language keeps
packages (Go's `vendor/`, a vendored crate, `node_modules` by name)
stays a package, and is held by the lock. Every pass says how many
files the change touches were left out, and by which rule.

**What blocks, exactly.** Only a lookup blocks a commit. A call
blocks where it breaks a requirement and drift found what it does in
one of two places:

- **The runtime's table.** The folder's own code calls a door in
  `packs/<language>/effects.toml`, directly or through its own
  functions, every link sure: resolved by an import or a language
  server, not by a name alone.
- **A person's word.** A sanctioned or pointed function, a package a
  capability claims (`packages` of a `[[capability]]`), an entry of
  `.drift/effects.lock` written `how = "declared"`, or an effect a
  person confirmed of a package in the lock (Confirmed, below).

What drift works out by reading a package's code is a suggestion:
said, with what to run, and never blocking until a person confirms
it. That holds read where the package is installed, and just the same
once `.drift/effects.lock` records it with `how = "read"`. Everything
else (a name matched alone, a dynamic call, `native`, an unrecorded
package, a look-alike) is said and does not block. A requirement that
says `no_unrecorded = true` breaks at every call of a package the lock
does not name, whatever the package does, outside its places:
"unrecorded package loose: run drift capabilities sync" (a call drift
is not sure of is not sure there too).

**Mentions of a door.** Under a requirement over a capability, a
door of the runtime's table blocks outside the requirement's places
where it is named and not called, as a call of it does. A call lost
between an import and the place it is made is the commonest way round
one way: `K = http.client.HTTPSConnection`, then `K(host)` somewhere
drift cannot follow. So the naming is what is held, and it is a
lookup like any other: the name resolves by the file's import to an
entry of `packs/<language>/effects.toml`, or it is nothing.

What blocks (each sure, each a lookup):

| Kind | What is written | Said as |
| --- | --- | --- |
| `door` | The door as a value: put in a name, a field, a list or a table, handed to a call, returned, or taken out of its module by a key written out (`getattr(http.client, "HTTPSConnection")`, `https["get"]`, `const { get: g } = https`, `Net::HTTP.send(:get, uri)`, `.method(:get)`) | is named here |
| `holder` | The module or class that holds the doors, handed on as a value: `c = h` after `import http.client as h`, `this.h = https`, `make(http.client, host)`, `K = Net::HTTP` | is handed on here |
| `made` | Go: a type whose methods are doors, made: `&http.Client{}`, `http.Client{}`, `var c http.Client`, a field of that type by value, `new(http.Client)` | is made here |
| `imported` | The door imported by its own name and written nowhere else in the file: a re-export (`from http.client import HTTPSConnection` and nothing more) | is imported here |
| `loaded` | A loader of the table (`[[load]]`) called with a module that holds doors, written out or put together from strings written out: `importlib.import_module("http.client")`, `__import__("http.client")`, `require("node:" + "https")`, `await import("node:https")`, `Object.const_get("Net::HTTP")` | is taken in here |

What is said and never blocks (counted in "N not sure in this
change", with the reason):

- A name looked up by a string worked out as the program runs:
  `getattr(http.client, name)`, `https[name]`, `.send(name)`,
  `require(name)`, `importlib.import_module(name)`, `const_get(name)`.
- `exec`, `eval`, `new Function`, `vm.*` (`[[run]]` of the table;
  kind `hidden`): they are said under every requirement over a
  capability, since what they reach cannot be told. A door opened in
  the text they run (`exec("import http.client\n...")`) is not
  blocked: what a string does is no lookup. The gate says it was not
  sure and lets the commit through, and the must-refuse suite holds it
  to saying so (docs/gate.md, What gets round it).
- A value of the module that holds a door's methods, handed on
  (`member`): `http.DefaultClient`, `sys.stdout` as `file=`.
- A door that is one of the language's own names (`print`, `fetch`,
  `open`), one whose effect is told by what a call hands it (`args`,
  `mode`), a name the file imports from two places, and a name the
  file puts something of its own in too.
- A door imported by its own name and written again only in a
  string or a comment (`__all__ = ["HTTPSConnection"]`, a type in
  quotes): it may be handed on to whatever imports the file.
- Ruby: a class that holds doors handed to a call (`run(Net::HTTP)`);
  it blocks only where it is put in a name.

What is no mention, and says nothing:

- A call. It is a site, as it always was, and blocks as one.
- **A type only.** An annotation (`def f(c: HTTPSConnection)`, a
  quoted one too), `isinstance`/`issubclass`, `cast(T, x)`, a
  subscript (`Union[...]`), anything under `if TYPE_CHECKING:`;
  TypeScript's `import type`, a type annotation, type arguments; a Go
  type that is not made (a parameter `c *http.Client`, a field
  `*http.Client`, a result); a Rust signature; Ruby's `is_a?`,
  `rescue`, `when`. A type named makes no call, and a value of it
  came from a place that is held.
- A test: `is`, `==`, `in`, `hasattr`, `if x:`.
- Another name of the same module that is no door:
  `http.client.responses`, `from http import HTTPStatus`,
  `http.StatusOK`, `https.globalAgent`.
- A name a function is handed or declares for itself, and what is
  put in a name (`time := ...`, `time: float = 0`).

A type-only mention does not block and is not said, on purpose: types
are named wherever a value passes, and saying each would bury what
matters. The other side of that choice is the limit below: a value
of a door's type that arrives typed and is then called
(`def f(c: HTTPSConnection): c.request(...)`) is a call of a method of
a value, which is not sure today as before.

Mentions are breaks like calls: a mention there when a capability is
given its one way is accepted as debt by `drift gate init` and
`drift capabilities choose` (wherever a check holds it: in a test
the folder's own code reaches too); against a base only a new one blocks;
`drift check` says it with the sanctioned function to use, and so do
the editor's hover and problem on Linux and the Mac, with what was
done in place of "is called here" (docs/flow.md, "Capabilities"); its
fingerprint is its own, so accepting a call does not accept a mention
on the same line. The census counts them ("named, not called").

To open one that is meant: put the place in the requirement's
`only_in` (a file or a function), or accept it (`drift gate accept
FINGERPRINT --why ...`). Both are changes to `.drift` and wait for a
seal.

**A new package.** One more lookup blocks, and it reads no code: with
`[packages] unrecorded = "block"` in `.drift/flow.toml` (what `drift
gate init` writes), each dependency a manifest lists (`package.json`,
`pyproject.toml` and `requirements*.txt`, `go.mod`, `Cargo.toml`,
`Gemfile` and `Gemfile.lock`) that `.drift/effects.lock` does not
record breaks at the manifest's line, whether the folder calls it or
not:

```
new package not recorded: package.json:23 adds left-pad: run drift capabilities sync, or drift capabilities record left-pad --none
```

`drift capabilities sync` records each listed package that is
installed, read; `drift capabilities record left-pad --none` records
one as a person's, declared to reach nothing. Either is a change to
the lock, and so waits for a seal. A dependency recorded is never a
new package again; what it reaches is then the lock's to say, as
above. A folder without the setting is unaffected, and `no_unrecorded`
keeps holding where it is said. What each manifest counts is in
docs/flow.md, New packages.

A commit is held to more than what is listed: a package it adds to a
development requirements file, to optional dependencies or a group,
to `setup.py`, `setup.cfg`, a `Pipfile`, or a manifest below the top
breaks the same way, when no manifest named it at the commit before
and the lock does not record it. What stood when the folder was
adopted is not held against it (docs/flow.md, What a commit adds).

**Imports of a package.** What a package does is drift's reading of
it, and a reading blocks nothing until a person confirms it. Where a
package is imported is not a reading: it is a fact of the folder's own
files. With `[packages] imports` in `.drift/flow.toml` (`drift gate
init` writes `imports = "recorded"`: the first two below; `"places"`,
the third too, is an owner's to opt into under seal), lookups block at
the import, each against something an owner sealed, and none reads a
package, asks what one does, or goes by a name drift ships. Under
`"recorded"` a package used in one file that is no one way's place
(requests in `app/rates.py`, while the sanctioned client is made with
something else) can spread to other files: nothing an owner chose
singles it out. Write `imports = "places"` (`drift gate init --imports
places`) to hold such a package to its one file:

| | What a commit adds | Looked up in |
| --- | --- | --- |
| Not recorded | An import of a package `.drift/effects.lock` has no entry of (a transitive one, `urllib3` under `requests`; one in no manifest; one a development manifest lists) | the lock |
| The one way's own | An import, outside a requirement's `only_in`, of a package the lock records as imported only in files among those places | the lock's `imported_in`, the requirement's `only_in` |
| One place (`"places"` only) | An import of a package the lock records as imported in one file, in any other | the lock's `imported_in` |

```
package not recorded: app/billing/ping.py:1 imports urllib3, which .drift/effects.lock does not record: run drift capabilities sync, or drift capabilities record urllib3 --none
one way to call out over HTTP: app/billing/charge.py:1 imports requests, which .drift/effects.lock records only in app/net/client.py, the places of this assertion: use app.net.client.request; or an owner accepts it (drift gate accept), or records where it is imported again (drift capabilities sync), and seals
Packages are imported where they are recorded: app/billing/charge.py:1 imports requests, which .drift/effects.lock records only in app/rates.py: use what app/rates.py offers; or ...
```

`drift capabilities sync` writes where a package is imported into
the lock (`imported_in = ["app/net/client.py"]`), for a folder that
holds its imports and of each package that is held by the second or
third lookup when it is written, and the owner seals it with the
rest. So the
allow-list is the owner's own choice read back: they chose the
sanctioned place, the folder's files say which packages only that
place imports, and the seal fixes it. `requests.post`,
`requests.Session().post` and any other name of a held package are
refused at the import, whether or not drift is sure what they reach.

What is not held, on purpose, so that a sanctioned file's everyday
imports forbid nothing:

- The runtime and the standard library (`json`, `logging`, `node:fs`:
  the language's own table of its modules), and the folder's own
  modules, at its top or anywhere in it. They are no packages.
- A package imported both inside a requirement's places and outside
  them when the lock was written (a logger, a parser, a framework):
  it is held to none, and the lock says nothing of where it is
  imported, so that the lock does not change with every file that
  comes to import it.
- A package the runtime's table names as a door itself
  (`cryptography`, `psycopg2`): the table speaks for it, and its doors
  are held as doors.
- An import only for types (`import type`, under `if TYPE_CHECKING:`),
  what the folder leaves out (`ignore`, a test nothing of its own code
  reaches), a module an import could not be a package of (`@/lib/x`,
  `virtual:x`, `./x`), and Ruby, whose files do not say by an import
  which gem a name is of.

A module taken in by a call that names it with strings written out
(`importlib.import_module("requests")`, `await import("axios")`,
`require("ax" + "ios")`) is an import like any other: the mention
machinery finds it (`loaded`).

Only what a commit adds blocks. A package not recorded is one break a
package, whichever file imports it, so a package the folder imported
before the rule is the same break before and after, and never new;
`drift gate init`, where it writes the rule, accepts each such package
that is installed nowhere drift looks in `.drift/accepted.toml`, so
that a check with nothing to compare with passes too once the lock is
written (docs/gate.md, drift gate init). A package only a one way's
place imports cannot stand broken at adoption: the lock is written
from where it is imported then, and one imported outside those places
is held to none;
the other two are a break a file. To open one that is meant: `drift
gate accept FINGERPRINT --why ...` (that file, that package), or
`drift capabilities sync`, which writes the lock again (a package
then imported in two files, or outside the requirement's places, is
written with no places and held no longer; the seal's review says it
as weaker), or `imports = "recorded"` or `"allow"`. Each is a
change to `.drift` and waits for a seal. A folder that does not say
`imports`, and a lock written before `imported_in`, hold nothing: an
old sealed folder is as it was. `"recorded"` leaves out the third
lookup, which is the one that goes by a count and not by a choice: a
package used in one file that gains a second user is refused until an
owner records it, whether or not the first file was anyone's one way.

It is decided once (`EffectSite::holds`; docs/flow.md, "Whether a site
holds"): a door of the table holds where it is sure and certain; a
declared entry where the call is sure; a recorded one where the call
is sure, what drift read is certain, and a person confirmed that
effect of the package; one read now never. A call of a package a
capability claims holds by the claim, read or recorded, confirmed or
not. The call of the name must still be sure: a lock makes no guess
about which function is called into a fact. That is the rule the
census counts a way's sure sites by, and the one a requirement over
capabilities blocks by. A chain of calls inside the folder is not made
sure by the lock: a summary says `sure` only of what drift worked out
(`flow.summary_start`, `flow.why`).

**Confirmed.** Each package drift read has `confirmed = [...]` in the
lock: the effects a person vouches it does, by their exact names.
`net` does not confirm `net.http`, and `net.http` does not confirm
`net`; a confirmation is of the effect as the lock records it.

- `drift capabilities review` lists the packages waiting for one: those
  the folder calls whose effects that carry a capability that is not
  quiet (the clock, logging, files read are quiet) no person
  confirmed, the most spread first (files, then calls), each with its
  effects, the capabilities they carry, the door at the end (`via`),
  the calls that lead there where drift has them, the names called,
  how far, where it is first called, and what to run.
- `drift capabilities confirm PACKAGE [EFFECT...]` writes the
  confirmation (no effect named: every effect the lock records its
  names reach certainly, and not only inside); `--accept` accepts, as
  debt, what then breaks a held capability. `drift capabilities
  unconfirm PACKAGE [EFFECT...]` takes it back. There is no flag that
  confirms every package. Both wait for a seal where the folder is
  sealed, as any change to `.drift` does; the seal's review says a
  confirmation as stronger and one taken back as weaker.
- A guess, worked out through a method's name, never holds, confirmed
  or not: a person who knows what it does declares the package.
- `drift capabilities sync` keeps each confirmation when it writes the
  lock again, for as long as the package still reaches the effect. An
  effect a new version reaches is not confirmed, and sync says so:
  "pg 8.11 -> 8.12 now reaches fs.write: not confirmed".
- A call that would break once confirmed is said apart, by `drift
  check` and by the hook on a pass, with the command: "not confirmed:
  app/x.rb:12 calls Octokit::Client#get, would break 'http' if octokit
  net.http were confirmed: drift capabilities confirm octokit
  net.http". `drift gate status` counts the packages waiting.

The lock's layout says what it holds. drift writes layout 2
(`version = 2`). A lock of layout 1, written before there were
confirmations (or one that says no version and no `confirmed`),
counts every effect it records as certain, and not only inside, as
confirmed: what a sealed lock blocked, it still blocks, and drift
writes it as layout 2 with those confirmations said the next time it
writes it. A drift from before 0.1.63 refuses a lock of layout 2: it
warns, reads no package from it, and will not write over it.

Zero false blocks on drift's corpora (flask, juice-shop, sqlmap, a
gitlab checkout) is the bar for each milestone before it blocks by
default, as in docs/assertions-proof.md.

**Sealing the way itself.** `only_in` names a place and holds what
is outside it. What is at the place is not held by it: the function
everything is funnelled through can be written again (plain HTTP in
place of HTTPS), or defined a second time under the first, and no call
is outside its place. A requirement over a capability that says
`sealed` holds what is at a place as it was when an owner sealed it.
It is off unless the folder says it: a requirement without `sealed` is
held exactly as before.

```toml
[[require]]
name = "one way to call out over HTTP"
capability = "http"
only_in = ["app/net/client.py::request"]
sealed = ["app/net/client.py::request w1-1-5a0c41d2..."]
```

- Each entry of `sealed` is a place as `only_in` writes one, and after
  it the fingerprint drift took of what is there. A person writes the
  place; drift writes the fingerprint: `drift capabilities choose
  http=app/net/client.py::request --sealed` seals the places chosen as
  they are, and `drift capabilities fingerprint` takes every sealed
  place again as it is now.
- The fingerprint (`w1-`, how many definitions it is of, and 32
  hexadecimal digits) is of the text as it is written, line ends
  apart: of `file::function`, every definition of that function in
  the files the place names, each from the lines written straight
  over it (a decorator, an attribute, a comment with no empty line
  between) to its last line; of a file or a glob, all of each file.
  A string, a number, a comment inside it and how far a line is
  indented all count. That is on purpose not the fingerprint of a
  function's shape (docs/flow.md, "Fingerprints and look-alikes"),
  which reads every string as `S` so that renamed copies look alike:
  `"https://"` made `"http://"` is the change a seal is for.
- Where what is there now has another fingerprint, the requirement is
  broken there, and blocks: it is a comparison of two numbers, with
  nothing worked out. What is said is what changed and how an owner
  seals it, never the requirement's `message` (which is about calls
  made elsewhere):

  ```
  1. Assertion "one way to call out over HTTP" is broken at app/net/client.py:10:5
     one way to call out over HTTP: app/net/client.py::request is sealed, and is defined 2 times where it was defined once when an owner sealed it (app/net/client.py:4, app/net/client.py:10): an owner reads the change, runs drift capabilities fingerprint to take what is there now, and seals it: drift gate seal
     Here: app/net/client.py:10:5: def request(host, path, method="GET", body=None):
  ```

  A change inside it says "is not as it was when an owner sealed it";
  a function that is gone, "is no longer there"; an entry with no
  fingerprint yet, "is to be sealed, and no fingerprint of it has been
  taken" (so a place written by hand holds from the first check).
- It stops when the entry says the fingerprint of what is there. That
  is a change to `.drift/flow.toml`, which is under the seal: whoever
  runs `drift capabilities fingerprint`, the commit is refused until
  an owner has run `drift gate seal`, and what the seal shows the
  owner to read is "the fingerprint of the sealed
  app/net/client.py::request was taken again (it was ... and is ...)
  (weaker)". A folder with no owners has nothing that waits: there the
  fingerprint is a tripwire, and says so by being a change to
  `.drift`.
- The break is known by the requirement, the place, and what is there
  now, so lines moving above the function leave it the same break,
  and another change to the place is another. An owner may accept one
  (`drift gate accept`) in place of taking the fingerprint again; the
  next change blocks again.
- What is beside the place is not held by it. Lines above the
  function, and other functions of the file, may change.

**A second door beside the sanctioned function.** Where `only_in`
names the function (`app/net/client.py::request`), another function
of the same file that opens its own connection is outside the place,
and is refused as any call outside it is: no seal is needed. Where
`only_in` names the file, or a glob, the owner said every door in it
is allowed, and a second one there is not a break; the census counts
it as another way of the capability (`ways_total` goes up) and no
check says anything. To hold it, name the function in `only_in`, or
seal the file: `sealed = ["app/net/client.py"]` holds all of it, and
then any change to that file waits for an owner. A name bound again at
the top of a file (`request = other`, a decorator applied by
assignment) is neither a definition nor a door, and only a sealed
file sees it.

**Standing alone.** `drift check` and `drift gate` need no editor
and no dependencies installed (the lock). `drift capabilities` is the
census; `drift capabilities explain FILE:LINE` says what a line
carries and why; `drift capabilities sync` writes the lock again
(`--check`: exit 1 if it would change, for CI); `drift capabilities
review`, `confirm` and `unconfirm` are a person's word on what drift
read of a package; `drift capabilities choose CAP=PLACE` promotes
(docs/gate.md). The CI action is the same step. The editors (Mac and Linux)
are where a person looks at the census, points, promotes, and pays
down debt.

### What may carry another

Two kinds of door are of another effect and can do the same work. A
socket may speak HTTP, written by hand; and a program that is run may
do anything, `curl` among it. By the table neither is `net.http`, so
neither can block under "one way to call out over HTTP": that a
socket is opened is a lookup, that HTTP is spoken over it is not, and
what a program does is not read.

So the table says which effects of other capabilities may be which
capability (`may_be` in `packs/capabilities.toml`: `net.raw` and
`proc` may be `http`, and `proc` may be `network`; each with the
effects under it), and under a requirement over that capability a
call of such a door outside the places it lists is **said as not
sure**, at the call, with why. A socket whose door says its protocol
(`smtplib.SMTP`, `net.smtp`) is that protocol by the table, and is
not said:

```
Not sure (drift could not tell that these calls do what their capability is; these do not block):
  app/billing/ping.py:5:9: one way to call out over HTTP: socket.create_connection may be http here, outside app/net/client.py::request: drift cannot tell
    why: socket.create_connection reaches net.raw (a door of the runtime), which is Other network and may carry HTTP calls: what goes through it is not read, so drift cannot tell whether this is another way to call out over HTTP
```

It never blocks, and cannot be accepted or confirmed into blocking.
Only a door of the runtime's own table that the call is sure to be of
is said; a package's name that reaches a socket inside is weighed as
before. A hook says the ones a change brings and counts none from
before. A folder that wants them quiet writes `may_be = []` in its
own `[[capability]]` of that name (`http`), under seal, and one with
a capability of its own may give it a `may_be`; one that wants a socket or a subprocess held writes a
requirement over `network` or `subprocess`, which blocks by lookup.

## What it will not do

- **Block on what it read alone.** What drift works out by reading a
  package is a suggestion until a person confirms it, and a guess
  never blocks, as above. Where a package is imported is not such a
  reading, and does block (Imports of a package, above).
- **Name a capability drift cannot see.** With no effect and nobody
  pointing, there is nothing to hold. drift says which functions look
  alike; it does not invent "validation".
- **Read compiled code.** `native` is said. The boundary table names
  the native doors for `crypto` and `db`; a person can declare any
  other package's effects in the lock.
- **Follow a value.** drift does not trace where a door goes once it
  is named; it blocks the naming (Mentions of a door, above).
  Reflection by a string worked out as the program runs, `exec` and
  `eval` are said as not sure and do not block. Still silent: a
  method called on a value whose type was only annotated, a door
  reached through a package (a package's own doors are the lock's to
  say; importing the package is held where the folder holds its
  imports), and a Rust `type T = TcpStream;` then `T::connect`.
- **Hold a package nobody's choice or count singles out.** A package
  imported in several files outside any one way's places (`requests`
  used in three modules before adoption) is held to no place: a new
  file may import it, and what it does there is the lock's to say,
  confirmed or claimed (above). A client handed in as a value, and a
  second function written inside the file that already imports the
  package, are not imports.
- **Hold the sanctioned function unless asked.** What is at an
  `only_in` place can be rewritten by any commit unless the folder
  seals the place (Sealing the way itself, above). Sealed, a function
  is held by its own text: what it calls can still change under it (a
  helper it calls, a constant it reads from another file, a name
  bound again at the top of its file), unless those are sealed too.
- **Integrate with any agent provider.** Out of scope, as in
  docs/assertions.md.

## Milestones

Each is a PR (engine first, then Linux, then the Mac where a shell
changes), released after it merges.

| | What | Where |
|---|---|---|
| C1 | Effects: the boundary tables (`effects.toml`) for Python, JavaScript/TypeScript, Go, Rust, Ruby; a call resolved to a door is an effect site, kept with a file's scan in the Flow cache | packs, drift-flow |
| C2 | Propagation: effect summaries per function over the folder's call graph, the chain, sure and unsure; `flow.effects` (a function's, a file's) | drift-flow, drift-kernel |
| C3 | Dependencies: finding and reading installed packages per language, package summaries in the Flow cache, `.drift/effects.lock` written and read, `native` and declared effects | drift-flow, drift-kernel |
| C4 | Capabilities: `packs/capabilities.toml`, `[[capability]]` in `.drift/flow.toml`, ways, the census over capabilities ranked by spread, from the cache | drift-flow, drift-kernel |
| C5 | Fingerprints: shape and normalized body, define by pointing (`flow.capability_define`), look-alikes as suggestions | drift-flow, drift-kernel |
| C6 | Promote and hold: `capability =` requirements, propose and promote with debt accepted, `drift check` reading the lock and saying why and what to use, `drift capabilities`, `gate init` over capabilities, the seal over the lock, `no_unrecorded` | drift-flow, drift-gate |
| C7 | Linux: the console's Capabilities (census, ways, chain, promote, debt, look-alikes), Make This the Standard Way by pointing, why a call is what it is | linux |
| C8 | The Mac: the same | Sources |
| C9 | Proof: the four corpora and more, zero false blocks, the census read by hand for what it gets wrong, timings, an agent stopped from adding a second HTTP client and a second config reader (`make gate-e2e`) | tests, docs/capabilities-proof.md |
| C10 | The families retired into capabilities (the library lists out of the packs, `calls = "<family>"` read as its capability, debt accepted under them kept); README and docs say what drift is for | drift-flow, drift-kernel, drift-gate, packs, docs |
| Lookups | done in 0.1.63 (docs/releases/0.1.63.md): only a lookup blocks, the table or a person's word; `confirmed` in `.drift/effects.lock` (layout 2, layout 1 read as confirmed), `drift capabilities review`, `confirm` and `unconfirm` (`flow.capabilities_review`, `flow.capabilities_confirm`, `flow.capabilities_unconfirm`), what waits said apart by `drift check`, the hook and `drift gate status`, and Confirm and Unconfirm in the Linux Flow Console's Packages. The three false blocks seen on gems (Rake's `ENV` kept as it is made, Prawn's and rubyzip's constructors that write under an `if`, js-routes hashing its defaults) are fixtures that no longer block until confirmed. The Mac's Packages panel is owed |
| New packages | done in 0.1.66 (docs/releases/0.1.66.md): `[packages] unrecorded = "block"`, written by `drift gate init`; every dependency the manifests list that the lock does not record breaks at its line in the hook, `drift gate check` and `drift check`; `drift capabilities record PACKAGE --none` (`flow.capabilities_record`); `sync` records every listed package that is installed; `drift gate status` counts what is unrecorded; Not Recorded with Record as None in the Linux Flow Console's Packages. The Mac's list is owed |
| Constants as evidence | done in 0.1.67 (docs/releases/0.1.67.md): `packs/constants.toml`, sets of the constants of algorithms and wire protocols (SHA-1, SHA-256, SHA-512, MD5, bcrypt, AES, Blowfish, ChaCha and Salsa20, the Mersenne Twister, Postgres, MySQL, MongoDB, SQLite, Redis), each evidence of a capability, never a library's name; the literals of each package's own files matched as its reader reads them (`[literals]` of each pack's `flow.toml`), kept with the scan; a package whose files carry a set is suggested for its capability though its names say no word, first, with where (`constants` of `flow.capabilities_unclaimed`, `flow.capabilities_review` and `flow.packages_poll`; `drift capabilities` and `review` say it; the Flow Console's Unclaimed Packages and Packages too, on Linux and the Mac). Evidence is never a way and never blocks. On ten real folders no way changed and four true suggestions moved to first (docs/flow.md, "Constants as evidence"). The Mac's rows are owed |
| Proof of lookups | done (docs/capabilities-proof.md, "Only lookups block (0.1.63-0.1.65)"): ten applications adopted fresh with 0.1.65 (netbox, CTFd, mastodon, GitLab, juice-shop, immich's server, cli, gitea, ripgrep, lemmy); `drift check` exits 0 with nothing new on each, and none of the 1907 accepted sites is false (1767 true, 140 arguable). Of the 160 calls that wait for a confirmation 64 are true, 60 arguable and 36 misread; confirming what `drift capabilities review` got clearly right brought back 47 breaks (43 true, 4 arguable), and a new call of each confirmed package was refused. On all ten an agent's direct use is refused with and without `--no-verify`, the sanctioned way passes, and a new dependency is refused until it is recorded and sealed; a refusal takes 1.3 to 3.6 s on eight of them. An upgrade from 0.1.62 changes no break on five repositories, and Flow's paths are byte-identical to main's. Two fixes came of it: the package of a call of a Ruby constant another gem reopens is the gem that records the name (`Packages::of_site`), and `drift gate install` writes where git now runs hooks into an install record that names another folder |
| Sealed way | done in the engine and the gate in 0.1.68 (docs/releases/0.1.68.md): `sealed` on a requirement over a capability, each place with the fingerprint of its text (`drift_flow::sealed_ways`, `way_fingerprint`), a break with `way` in `arch.poll` and `drift check`; `drift capabilities choose --sealed` and `drift capabilities fingerprint` (`seal_way` of `flow.config_edit`); the seal says a fingerprint taken again as weaker. Off unless a folder says it. The must-refuse suite adopts with it: `way-second-def`, `way-rewrite` and `way-agent-fingerprint` are refused. The editors do not show or set it yet |

## How it is built

A fleet of agents in worktrees, three or four at a time, one
integrator. C1 goes first, alone, since everything reads its types.
Then C2 and C3 beside the other languages' tables; then C4 and C5;
then C6; then C7 and C8 beside C9; then C10. Each PR passes
`make linux-check` in the cloud, and `make check` on a Mac where it
touches Swift or what Swift tests read from the engine.

## Status

What stands of each milestone, kept as each lands. Effects, summaries
and packages stand for Python, JavaScript, TypeScript, TSX, Go, Rust
and Ruby.

| | Stands |
|---|---|
| C1 | done for Python, JavaScript, TypeScript, TSX, Go, Rust and Ruby (`packs/<language>/effects.toml`, `flow.effects`; docs/flow.md "Effects"): a file's own sites, with `env.write` told from `env` and `fs.write` from `fs.read` where the file says; Go's methods of a type (`client.Do`) are said and never sure until types are known |
| C2 | done (`flow.summary_start`, `flow.summary_poll`, `flow.why`; docs/flow.md "Effect summaries"), for every language with a table. A link between files is sure only where Flow's calls are resolved by imports (Python, the JavaScript family), by Go's packages, by Rust's paths and `use`s, by the constant a call is sent to in Ruby, or by a language server; a method of a value is by name in each, so what it reaches is said and not sure |
| C3 | done for Python, JavaScript, TypeScript, Go, Rust and Ruby (see docs/flow.md "Dependencies" for what each misses; `flow.packages_start`, `flow.packages_poll`, `flow.lock_write`, `flow.lock_read`; docs/flow.md "Dependencies" and "The effects lock"): packages found where each language installs them (a virtualenv or `$VIRTUAL_ENV`, `node_modules`, Go's module cache, cargo's registry, installed gems) or in `[dependencies]` of `.drift/flow.toml`, read as files and kept by content; each name a folder calls is an effect site with `origin` and `certain`; `.drift/effects.lock` written the same every time, read first, with a person's `declared` entries kept; compiled modules are `native`. Every effect of the network in the real HTTP libraries is by a method's name somewhere and so not `certain`: it is said and does not count, read live or recorded in the lock, until a person declares it ("What blocks, exactly", above). What a package does by data is missed (`boto3.client`, `sqlalchemy.create_engine`). |
| C4 | done (engine: `packs/capabilities.toml`, `[[capability]]` in `.drift/flow.toml`, `flow.capabilities_start`, `flow.capabilities_poll`; docs/flow.md "Capabilities" and "The census over capabilities"; commands only, no window yet): ways are a function's own sites through the runtime's doors and through the packages C3 reads (`via` the package, `from` `package`, counted as sure where the site holds); what is not the folder's own code is left out (`ignore`, `node_modules`, `vendor`, `third_party`, `thirdparty`), and so is its tooling (`.github`, `benches`, `benchsuite`) and what a Rust file writes for its tests (`#[cfg(test)]`, `mod tests`); a drift from before this refuses a `.drift/flow.toml` that has a `[[capability]]` |
| C5 | done (`flow.capability_point`, `flow.capability_lookalikes`, `flow.capability_define`; `confirm` and `dismiss` of `flow.config_edit`; a capability's `fingerprint` and `dismissed`; look-alikes in `flow.capabilities_poll` and `drift capabilities`, `drift capabilities point FILE:LINE`; `capability =` over a capability with no effects holds the calls of its `functions`; docs/flow.md "Fingerprints and look-alikes"). Read by hand at 0.6 and over on flask, sqlmap, juice-shop and a gitlab checkout: of 50, 37 are other ways and 13 near enough to show, none noise; the index takes 2 s on the gitlab checkout (51,543 functions) and a look 0.3 ms. Since the library lists left the packs, unclaimed packages too (`flow.capabilities_unclaimed`, `flow.capabilities_claim`, `dismiss_package` of `flow.config_edit`; `unclaimed` in `flow.capabilities_poll`; `drift capabilities claim` and `dismiss`; Unclaimed Packages in the Flow Console on Linux and the Mac; docs/flow.md "Unclaimed packages"): a package whose calls carry no capability but other network, or none, suggested by spread and by the `words` of a capability its own names say, and a claim of one that reaches no door made a declared site of the capability's effect |
| C6 | done (`capability =` requirements in drift-flow, checked by `arch.*` with the others; `flow.capabilities_propose`, `flow.capabilities_promote`, `flow.capabilities_demote`; `drift check` saying `breaks:`, `why:` and `use:`; `drift capabilities` with `explain`, `sync` and `choose`; `drift gate init --capability`; the seal over `.drift/effects.lock`; `no_unrecorded`; `weight` and a folder's `packages` and `claims`). On flask, sqlmap, juice-shop and a gitlab checkout, the three widest capabilities each promoted to their most called way: no new break blocks, and 82 accepted sites that block read by hand (all of flask's 7, 25 of each other) carried what they were said to; the one to argue with is Ruby's `OpenSSL::HMAC.digest`, which the Ruby table makes a digest (hashing) where Python's makes `hmac` a signature. A check of what is staged reads every file while a capability is required (the narrow check by changed files is for `calls =` alone): about 9 s on the gitlab checkout (8,464 files, three requirements, 982 accepted) |
| C7 | done on Linux (`drift-shell::capabilities`, `drift-gtk/src/flow/console/capabilities.rs`, `flow/why.rs`; docs/flow.md "Capabilities" under The Flow Console, docs/linux.md): the Flow Console's Capabilities, the census ranked with the quiet ones folded, ways grouped by `via` and paged by the engine, Why by `chains`; Make This the Standard, Also Allow Here, Stop Enforcing and Approve; the packages with Record in the Lock; a capability break's hover with `breaks:`, `why:` and `use:`; Why Is This a Capability? (`flow.why_capability`, naming a package's call too once the folder's packages are read: `flow.effects`) and Capabilities (`flow.capabilities`); with C5, Looks Like under a capability (Confirm, Dismiss) and Make This the Standard Way... (`flow.point_capability`: `drift-shell::lookalikes`, `flow/point.rs`). On a GitLab checkout (debug build) the census paints 0.41 s after the engine answers and a capability opens in 0.64 s |
| C8 | written; waits for a Mac make check (`CapabilitiesConsole` in DriftCore, with drift for Linux's tests; `FlowConsoleTab+Capabilities.swift`, `EditorWindowController+Capabilities.swift`): the Flow Console's Capabilities as on Linux, Why Is This a Capability? in a popover, Make This the Standard Way... (`flow.point_capability`), a capability break's hover and problem with `breaks:`, `why:` and `use:`, and under Assertions a requirement over a capability read with Show in Capabilities |
| C9 | done: docs/capabilities-proof.md. After the fixes, 22 of the 23 false sites no longer block, and none is refused as a new commit. The one left is `md2man.Render`, a certain but incidental `os.Getenv` in the package. The miss through type names is closed: such a commit is refused in Go, Python and TypeScript. The agent is refused and the sanctioned way passes in all six repositories |
| C10 | done in the engine (`drift_flow::families`; docs/flow.md "Families, read as capabilities"): `calls = "<family>"` is Only Allowed Here over the calls that carry the family's capability, by `arch.*`, `flow.census_*` and `drift gate init`; a break is known by the fingerprint the packs' list gave it (the rule's name kept per family and language, and every rule of a family that had several, `also`), so accepted debt stays accepted: a folder adopted with 0.1.60 has every break accepted and nothing new with no list in the packs (drift-gate/tests/families.rs); `drift gate init` leads with capabilities and takes a capability's name to `--choose`; `flow.census_*` answer in their old shape (with `capability`), so the windows read them unchanged. Read on flask, sqlmap, juice-shop and a gitlab checkout against 0.1.60: the families found by both are the same calls; what the lists found and effects do not is packages not installed there, Ruby's encrypted-attribute declarations and Devise, and libraries in the language itself; what effects find and the lists did not is right where read (other doors, other drivers), and Python's HMAC moves from `hash` to `token`. README and AGENTS.md say what drift is for |
