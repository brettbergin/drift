# Flow

Use **Flow > Find Flows** to trace possible paths from a source, such
as a request parameter, to a sink, such as a SQL query. Inspect each
step before deciding whether the data can actually reach the sink.
A path can remain visible even when a check on it satisfies a rule.

- [Walk and review a path](#in-a-window) or [compare with Git](#against-a-change).
- [Create a rule from an example](#the-flow-console) or [configure a folder](#folder-rules).
- [Understand call resolution](#what-a-path-is), [effect evidence](#effects)
  and [dependency analysis](#dependencies).
- To enforce a decision, choose a [standard implementation](capabilities.md)
  or [write an assertion](assertions.md). Use the [gate](gate.md) for
  the verdict on a specific change.

## In a window

![A selected path and its steps in the editor](images/flow.png)

1. Run **Find Flows** with a file from the project in front. The scan
   includes open buffers and follows the [workspace scope](workspaces.md#which-folder-does-a-command-use).
   Review the file count and any problems before interpreting an empty list.
2. Group paths by kind, sink or file, or choose **None**. Large result
   sets start folded. Expand a path with Return or Space. Use **Next
   Step** and **Previous Step** to walk it. The editor highlights each
   step and emphasizes the current one.
3. Open **Show Flow Graph** to see how paths connect. Select a function
   to open its definition or a line to inspect the call. Solid lines
   represent calls, dashed lines returns and dotted lines nesting.
4. Right-click a path to copy it, jump to an endpoint, review it or
   export the results. Use **Show Flows** to reopen the panel.
   [Settings](config.md#every-setting) control automatic rescans and
   initial grouping.

![Graph of connected functions](images/flow-graph.png)

### Asking about one function

Put the caret in a function. **What Reaches Here** uses that function
as the sink and keeps the catalog's sources. **Where Does This Go**
starts there and keeps the catalog's sinks. Neither writes policy.
These scans cannot also compare against a commit. Use **Show All
Flows** to restore the regular endpoints.

### Reviewed paths

Choose **Mark Path Reviewed, Fine** or **Mark Path Needs Fixing** and
optionally add a note. **Clear Path Review** returns it to the new
list. Commit `.drift/flow-reviews.toml` to share these decisions.
Reviewing a path does not [accept a gate violation](gate.md#drift-gate-accept).

```toml
[[path]]
fingerprint = "3f0c2a9b81d4e677"
title = "Flask request data to SQL execution"
verdict = "fine"              # or "fix"
note = "q is checked against a list first"
```

Review identity includes both endpoint rules and the sequence of files,
functions and hop types. Moving lines preserves it. Moving or renaming a
function can change it. Paths differing only by line positions inside
the same functions share a review. drift sorts entries by fingerprint
and refuses to overwrite an unreadable review file.

### Written out

**Write Out as a Report** creates a Markdown document with an excerpt
per step. **Write Out as SARIF** produces SARIF 2.1.0 with a result at
each sink, the path as a code flow and `driftFlow/v1` as a partial
fingerprint. A `fine` verdict adds an accepted external suppression
with the note as justification. A `fix` verdict leaves the result
visible. Both formats include source text. Review before sharing.

## Against a change

**Flows Touched by My Change** compares with HEAD. **Flows Changed
Since a Branch** compares with the common ancestor. The panel includes
paths with either of these labels. Exports include all paths.

| Label | Meaning |
| --- | --- |
| Touched | A step intersects a changed line. Untracked files count in full. For deletions, adjacent lines count. |
| New | No matching path fingerprint existed in the comparison tree under today's rules. |

The scan sees unsaved buffers, while Git's changed lines come from
disk. Rerun after staging or committing. If Git cannot resolve the
comparison, Flow reports the problem and lists every path.

### When a path came in

**When Did This Path Come In?** searches first-parent history for a
commit with the path whose parent lacks it. It compares endpoint rules
and function names in order, ignoring file moves. That can conflate
similarly named functions. Merged paths appear at the merge. A binary
search can find any introduction if a path disappeared and returned.
Historical scans lack live language server answers, so a path that
needs one can appear uncommitted or new.

## The Flow Console

Use **Flow > Flow Console** for the working folder. The [Project Rules
sidebar](rule-assistant.md) uses a committed snapshot instead.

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

**Override in This Folder** copies a pack rule for local editing.
**Reviews** shows prior path decisions. **Look** controls scan limits,
test inclusion and optional server resolution. Saving a configuration
change reruns an existing scan.

### Rules

**Commit Check Status** opens the Rules tab. Check the status, expand
**Details** for a refusal and select a violation to jump to it.
**Check Rules** refreshes immediately. Live findings also appear under
**Show Problems** as you edit. A saved change and an unsaved buffer
can produce different results.

| Editor term | Policy or CLI equivalent |
| --- | --- |
| Rule | [Assertion](assertions.md) in `[[require]]` |
| Violation | A reported break |
| Allowed exception | [Acceptance](gate.md#drift-gate-accept) |
| Commit check | [Gate and hooks](gate.md#the-gate) |
| Sign Off | [Owner seal](gate.md#the-seal) |
| Standardize | Census of existing implementations |

Use **Add a Rule** for a restriction and **Allowed Exceptions** to
review existing debt. **Standardize** starts from the calls the folder
already makes. Inspect the proposed scope and any exceptions before
saving. Changing signed rules requires fresh approval.

### Capabilities

Choose **Capabilities** to group implementations by operation. Open a
group to see callers and inspect the evidence. **Take It Again** repeats
the scan. **Why Is This a Capability?** traces the current line back to
the operation it reaches. Use **Make This the Standard Way** on a
function to inspect similar candidates and choose a recommendation.
Check the enforcement state separately. See [choosing a standard](capabilities.md#definition-choosing-the-way).

## Folder rules

`.drift/flow.toml` extends the [language catalogs](packs.md#what-flow-reads-flowtoml).
Put top-level keys before the first table. A project rule with a pack
rule's name replaces it. `disable` switches off that name across packs.

```toml
disable = ["Template rendering"]   # switch rules off, by name
ignore = ["thirdparty/**", "lib/generated", "!app/vendor/**"]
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

`symbols` matches the callee as written, ignoring spacing and optional
access syntax. `*.run_shell` requires a receiver. A query requires a
language and captures `@source`, `@sink` or `@mark`. A rule can use
both forms. Use **Mark This Definition** or add
`defined = { file = "store/db.py", line = 11 }` to target a particular
definition. Paths are folder-relative and definition lines start at zero.
Inspect whether the editor resolved the definition or marked only a name.

For sinks, `argument = 0` selects the first argument, useful for
separating SQL from bound values. Named or spread arguments can make
position ambiguous, in which case Flow examines all arguments.
`builds = true` keeps a builder like `Command::new("ping").arg(host)`
in scope even if its initial argument is literal.

`ignore` accepts [folder globs](assertions.md#only-here). A `!` entry
takes precedence and marks project code. Ignore patterns affect
capability discovery, summaries, package discovery and capability
checks. Ordinary path searches still follow calls into those files.
See [gate exclusions](gate.md#what-a-check-leaves-out) for reached
files and implicit directory exclusions.

The console preserves unrelated entries, comments and ordering.
`flow.config_edit` applies edits together and rejects invalid rules
or a changed version. Reload and review concurrent edits before retrying.

### Architecture rules

Use [`[[require]]`](assertions.md) to express a path, write or call
restriction. See [legacy families](assertions.md#legacy-families)
for older `calls` rules and [scoped policy](capabilities.md#which-rule-applies-to-a-file)
for inheritance.

### Tests are left out

Path scans skip files classified by the pack's [test patterns](packs.md#test-files).
Set `tests = true` to include them. Rust tests embedded in a source file
remain in path scans. Capability discovery normally excludes Rust
`#[cfg(test)]` items and test modules.

## Bounds

| `[look]` key | Default | Range | Limit |
| --- | ---: | --- | --- |
| `depth` | 8 | 0-32 | Total hops |
| `returns` | 1 | 0-32 | Return hops within the depth limit |
| `each` | 3 | 1-20 | Shortest paths per source and sink |
| `limit` | 500 | 1-5000 | Total retained paths |

An explicit `flow.start` option overrides the folder's `[look]` value.
A scan at a bound reports `truncated`. Requirements use the same bounds.
Review [unchecked files](gate.md#what-a-check-does-not-read) as well.

With `servers = true`, Flow first finds paths by name, then requests
definitions for candidate calls and repeats the scan. This can start
installed servers even when the window has them switched off. A server
answer replaces inferred targets. A target outside the folder ends that
hop. After 30 seconds unanswered calls fall back to the original resolution.

### Cache

The app and checker reuse file facts in `~/Library/Caches/drift/flow.sqlite`
on macOS and `~/.cache/drift/flow.sqlite` on Linux. Keys include content,
grammar, extraction queries and engine version. Symbol changes can
reuse parsed facts. New queries need a fresh parse. Entries expire
after 30 days of disuse and the oldest are trimmed above 1 GB.
Use `flow.store` to inspect the cache and `flow.store_clear` to clear it.

## What a path is

A path connects a source to a sink through calls, returns and enclosing
functions. Flow tracks names in source order. For example, after
`q = request.args.get("q")`, `find(q)` can continue the path and
`tidy()` cannot. A return hop can precede a downward call but cannot
carry data back up to unrelated callers after a descent.

Assignments, a receiver, a returned expression and names visible to an
inner function can carry the source forward. A callee can treat all
parameters as carrying it. A top-level name can be visible within
the same file. Identical names can merge unrelated values. Object
fields, globals assigned in another function and delayed callbacks can
lose the connection. There is no sanitizer model.

A literal-only argument normally ends a path. For SQL, a fixed query
with bound parameters differs from a dynamically built query. A variable
holding a constant can still look dynamic. A zero-argument method can
operate on its receiver.

### Resolving calls

| Evidence | Resolution |
| --- | --- |
| Server definition | Follow only the supplied target or targets. |
| Python and JavaScript family | Prefer import aliases and relative modules. Python checks module files and package initializers. JavaScript checks relative files and directory indexes. Build aliases and re-exports can fall back to names. |
| Go | Resolve named, aliased and dot imports through package paths and `go.mod`. Search bare names in the caller's package. Methods may fall back to names. |
| Ruby | Resolve constant receivers through the enclosing namespaces and reopened classes or modules. Inherited methods and dynamic receivers can fall back to names. |
| Rust | Follow module paths, `use` aliases, re-exports, globs, associated functions and local crate names. Value methods and macro-generated code can remain unresolved. |
| Name only | Prefer the calling file, then candidates in the language family. Skip names with more than four candidates. Respect nested local functions and built-in methods. |

Path trust multiplies hop weights. A server target starts at 0.95,
an import or same-package Go call at 0.9, a same-file name at 0.8,
and another name at 0.6. Multiple candidates divide the weight.
Nesting counts as 0.9. A return uses 0.7 times the corresponding call
weight. This ranks paths. [Gate confidence](gate.md#confidence-and-blocking)
is a separate decision.

## Effects

An effect describes an operation at a runtime boundary. The
[pack table](packs.md#its-runtimes-doors-effectstoml) names these
entry points, called doors. The same function can reach several.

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

The reader resolves imports, aliases and globals, checking for local
bindings that shadow them. Table conditions can distinguish arity,
open modes, writes and receiver types. A bare name, ambiguous import
or dynamic receiver may leave an uncertain result. See [language
controls and limitations](conformance.md) before relying on a match.

### Mentions

A runtime operation can be passed around without a direct call.
The engine tracks these references separately when the pack has a
`uses` query. Type annotations, comparisons and shadowed names alone
do not count. A typed parameter can still leave a method call
unresolved. See [the effect on a rule](capabilities.md#mentions-of-a-door).

| `kind` | What | Sure |
|---|---|---|
| `door` | The door as a value, or taken from its module by a key written out | yes, unless the door is one of the language's own names, or says `args`, `mode` or `typed` |
| `holder` | The module or class that holds doors, handed on (`holds` names them) | yes; in Ruby only where it is put in a name |
| `member` | A value of the module that a door is a method of (`http.DefaultClient`, `sys.stdout`) | never |
| `made` | A type whose methods are doors (`typed`), made (`@made`) | yes |
| `imported` | The door imported by name and used nowhere in the file's code | yes, unless the name is written again in a string or a comment |
| `loaded` | A loader (`[[load]]`) called with a module that holds doors, written out or joined from strings written out | yes |
| `hidden` | A loader handed a name worked out as the program runs, or a runner (`[[run]]`: `exec`, `eval`) | never; it has no effect and is said under every requirement over a capability |

### Effect summaries

A summary follows calls from a function or the file's top level to the
effects it reaches. It records distance, certainty and optionally the
chain. A certain chain needs a resolved site and a unique reliable
binding at each hop, such as a direct unshadowed local call, an
unambiguous import or a matching method on the caller's own class.
A cross-file name guess cannot make the chain certain. Shadowing
a package with a local module can also reduce confidence.

Depth and work limits can leave effects unfinished. See
[`flow.summary_poll`](commands.md#flowsummary_poll) for result fields.
The [implementation](../engine/crates/drift-flow/src/summary.rs)
distinguishes sites in a function from effects reached through helpers.

## Dependencies

Flow reads local package files without running package managers or
importing the code. It starts from names the project uses, follows
exports and calls, and records effects and their origins. A package's
overall reach can be broader than the effects of a particular name.
An internal read of the environment counts toward configuration
discovery when the package passes the result back to its caller.

Set extra roots by language in `.drift/flow.toml`. Paths are relative
to the checked folder.

```toml
[dependencies]
python = ["../venv", "vendor/site-packages"]
javascript = ["../vendor"]
```

| Reader | Search order and limitations |
| --- | --- |
| [Python](../engine/crates/drift-flow/src/packages_python.rs) | Top-level virtual environments with `pyvenv.cfg`, configured roots, then `VIRTUAL_ENV`. Use import names, e.g. `yaml` for PyYAML. |
| [JavaScript and TypeScript](../engine/crates/drift-flow/src/packages_javascript.rs) | Nearest `node_modules` up through ancestors, then configured roots. Includes scoped packages and subpaths. |
| [Ruby](../engine/crates/drift-flow/src/packages_ruby.rs) | Use `Gemfile.lock` and local bundle paths, configured gem roots and installed gems. Map constant receivers to classes or modules the gem defines. |
| [Go](../engine/crates/drift-flow/src/packages_go.rs) | Replacements, vendored modules, configured roots, then the module cache. Prefer the project's required version. |
| [Rust](../engine/crates/drift-flow/src/packages_rust.rs) | External path dependencies, vendored crates, configured roots, then Cargo's registry. Prefer the project's locked version. Git dependencies can remain unknown. |

Multiple versions may collapse to the project's version. Generated
methods, runtime dispatch, native code and build options can hide or
overstate effects. Package analysis is bounded at 200 packages,
4,000 files and 64 MiB per package, with calls followed up to 12 deep.
Inspect `cut`, `truncated` and unresolved names in
[`flow.packages_poll`](commands.md#flowpackages_poll).

## The effects lock

`.drift/effects.lock` makes dependency evidence portable. The lock
takes precedence over local installations, including stale entries.
An absent entry can be analyzed locally for discovery. A package absent
from both sources is unknown. See [dependency review](capabilities.md#dependency-review)
to refresh and confirm entries.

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

`how = "read"` records derived effects. `certain` describes resolution,
while `confirmed` records human review. A guessed effect remains a guess
even after confirmation. For a manual declaration, specify defaults
and optional overrides by name. Declarations survive synchronization.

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

For Python, `distributions` connects an import to the names in a
manifest. For example, the `yaml` entry can list `["PyYAML"]`. Multiple
distributions can share one namespace. The digest covers files read
and the names of compiled modules.

Layout 1 implicitly confirms certain effects. Rewriting it makes these
explicit in layout 2. Unknown versions are refused. Invalid entries
produce diagnostics and prevent overwriting the lock.

## New packages

The [manifest reader](../engine/crates/drift-flow/src/manifests.rs)
compares direct dependencies with the lock. It skips hidden directories,
vendored trees, tests, examples, fixtures and build output. The
[project's package settings](capabilities.md#imports-of-a-package)
decide whether a missing entry blocks.

| Language | Regular manifest inputs | Additional names checked against a base |
| --- | --- | --- |
| JavaScript | `package.json` dependencies and optional dependencies up to three directories deep | Development and peer dependencies |
| Python | Root `pyproject.toml` project and Poetry dependencies, `requirements*.txt` and `requirements/*.txt` | Extra and development groups, build requirements, literal setup declarations, Pipfile and nested manifests up to three levels deep |
| Go | Direct `go.mod` requirements up to three levels deep | Excludes indirect, tool and local modules |
| Rust | Root manifest, workspace members and local path crates, including build and target dependencies | Development dependencies, including target-specific ones |
| Ruby | Root `Gemfile` and `Gemfile.lock` direct dependencies | Development, test and optional groups |

### What a commit adds

For the last column, a change must introduce a previously absent
language and package name. Moving an entry or changing its version
alone adds no name. Computed dependency lists and transitive installs
may escape manifest checks.

### Imports of a package

Import restrictions use `imported_in` in the lock, with folder-relative
paths. They cover package names recognized by the language's locator.
Local modules, relative imports and runtime modules are separate.
See [import modes](capabilities.md#imports-of-a-package).

## The census

Older mark-based discovery groups direct call sites by
[family](assertions.md#legacy-families) and reports wrappers and
callers. `flow.census_start` and `flow.census_poll` retain this view.

### The census over capabilities

For [capability discovery](capabilities.md#find-implementations), the
engine groups sites by language, origin and package. One function can
appear in two groups if it uses two packages. A direct runtime site
can match multiple capabilities. For package sites, certain effects
take precedence and weight resolves competing classifications. A more
specific package claim can override this choice. Inspect
[`flow.capabilities_poll`](commands.md#flowcapabilities_poll) for
rankings, caller counts, mentions and missing approved implementations.

### Fingerprints and look-alikes

A shape fingerprint (`f1-`) normalizes identifiers and literals to
suggest similar functions. Similarity weights the body (55%), callees
(20%), shape (15%) and effects (10%), redistributing missing factors.
The usual minimum is 0.6 with body overlap of at least 0.3. Functions
with no calls and constructors have stricter thresholds. Review a
suggestion before confirming or dismissing it. For exact changes use
[protected implementations](capabilities.md#sealing-the-way-itself).

### Unclaimed packages

A package with only a generic network effect or no visible runtime
effect can still implement a capability. The census considers words in
called names and [constants in package files](packs.md#the-constants-of-algorithms-constantstoml).
These are suggestions for review. They cannot establish a violation.

## Commands

See the generated [Flow commands](commands.md#flow) and
[architecture checks](commands.md#arch) for request arguments,
events, pagination, cancellation and result fields.
