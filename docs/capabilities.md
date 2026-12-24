# Choose a standard implementation

A capability describes a kind of work, such as reading configuration
or making an HTTP request. Use a capability rule when callers should
go through a shared helper. For a specific call or a required step
between functions, use a [mark or path rule](assertions.md).

## Find implementations

Run the census in the checked folder. These commands only inspect code.
Adapt the filenames and one-based line numbers to your project.

```sh
drift capabilities
drift capabilities --capability http --all
drift capabilities explain app/net/client.py:12
drift capabilities point app/net/client.py:8
```

- The census groups implementations by capability and ranks them by
  spread. A *way* is a function or file-level site that performs the
  operation itself. Its callers help you identify a shared helper.
- `explain` shows why a line counts. The evidence can come from a
  runtime operation such as a socket or from a dependency. `point`
  shows a function's effects, shape, callees and similar functions.
  Similarity alone creates no rule.
- Use `--json` for structured results and `--all` to include less
  prominent capabilities. See [how Flow computes effects](flow.md#effects)
  and [coverage by language](conformance.md).

In the editor, use [Project Rules](rule-assistant.md) to simulate a
new standard at HEAD. Use [Flow Console](flow.md#capabilities) to inspect
the working folder, including custom capabilities.

### Mentions of a door

A *door* is a runtime entry point. Assigning
`K = http.client.HTTPSConnection` can violate an HTTP rule at the
assignment, even when drift cannot follow a later `K(host)`. The
census counts these as named but uncalled. A call and a mention on
the same line have different site fingerprints. See [how Flow resolves
mentions](flow.md#mentions) and [when evidence blocks](gate.md#confidence-and-blocking).

## Definition: choosing the way

Start with a clean checkout. In Git, stage the intended source files
first. `gate init --capability` proposes exceptions from the index,
excluding unstaged source edits and untracked files. The policy being
edited comes from the working folder. Outside Git it reads files on disk.

```sh
drift gate init --capability http=app/net/client.py::request --dry-run
```

Inspect the suggested helper, excluded paths, dependency settings and
baseline. For machine review add `--json` and inspect
`capabilities_chosen[].baseline`. Remove `--dry-run` only after review.
Check the new and modified files under `.drift/`, including untracked
files. Follow [sign-off](gate.md#drift-gate-seal) and
[staged verification](gate.md#usage) before committing.

Choose the command according to how you want to handle existing debt.

| Command | What it records |
| --- | --- |
| `drift gate init --capability CAP=PLACE` | One `file-v1:` exception per file with a confirmed implementation outside the allowed places, plus the [adoption defaults](#adoption-defaults) |
| `drift capabilities choose CAP=PLACE` | Individual existing sites. Use `--no-accept` to skip recording them. Use `--dry-run` to preview. |
| `drift gate init --choose KIND=PLACE` | Site exceptions for a [legacy family](assertions.md#legacy-families) or custom mark. A capability name selects the capability workflow. |

A file exception covers that exact requirement, capability and path.
It allows repeated use in the same file. Copies, renames and different
capabilities get no exception. With a base, that base must still contain
the confirmed implementation. Cleaning or deleting a file retires its
exception for future comparisons. Without a base, the recorded list
alone applies. Repeating the same choice removes stale file entries
without adding new ones.

`PLACE` can be a [file, glob or function](assertions.md#only-here).
Separate multiple places with commas. A file permits every matching
operation inside it. To limit the operation to one helper, name the
function. The corresponding restriction in `.drift/flow.toml` looks
like this.

```toml
[[require]]
name = "One HTTP client"
capability = "http"
only_in = ["app/net/client.py::request"]
message = "Use app.net.client.request"
```

A `[[capability]]` entry with `sanctioned` alone identifies a
recommendation. The `[[require]]` entry enforces it. Repeating a
promotion can add allowed places. Removing enforcement can leave
exceptions behind, so review those too.

## Adoption defaults

`gate init` can write these settings even without a helper choice.
It respects existing settings unless explicitly overridden.

| Setting | Default at initialization | Alternatives |
| --- | --- | --- |
| `[packages] unrecorded` | `"block"` | `--unrecorded allow` |
| `[packages] imports` | `"recorded"` | `--imports places` or `--imports allow` |
| `[check] unread` | `"block"` | `--unread say` |

It also proposes `ignore` entries for existing dependency directories
named `node_modules`, `vendor`, `third_party` or `thirdparty`. Remove
entries that hide your own code. Review [coverage and exemptions](gate.md#what-a-check-leaves-out)
before signing.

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

## Sealing the way itself

`only_in` restricts where an operation happens. To detect changes inside
the approved helper as well, preview `drift capabilities choose
http=app/net/client.py::request --sealed --dry-run`. With `--sealed`,
drift records a `w1-` fingerprint in the requirement's `sealed` array.

For a function the fingerprint covers every matching definition and
immediately attached annotations and comments. For files or globs it
covers complete files. Line endings are normalized. Literal values,
indentation, comments and additional definitions matter. A top-level
reassignment outside a function requires file-level protection.

After reviewing a deliberate change, run `drift capabilities fingerprint`
to refresh **all** protected places and review the diff. In an owned
project, [sign the policy](gate.md#drift-gate-seal). Accepting one
changed fingerprint instead covers only that version of the change.
Without owners, anyone who can edit the policy can refresh it.

## Dependency review

The [effects lock](flow.md#the-effects-lock) records what drift knows
about installed packages. A direct runtime match uses the language
pack's table. Derived package behavior needs explicit review before it
can count as confirmed evidence.

```sh
drift capabilities sync --check
drift capabilities sync
drift capabilities review
```

`sync --check` writes nothing and exits 1 if the lock would change.
`sync` records installed manifest dependencies, even unused ones.
Use `--live` to reread installed packages already in the lock. Review
version changes, lost effects and newly covered calls. `sync --accept`
and `confirm --accept` also record affected calls as exceptions.
Inspect these changes before signing.

### Confirmed

`drift capabilities confirm PACKAGE EFFECT` vouches for an exact effect.
For example, `net` does not confirm `net.http`. Omitting effects confirms
every certain effect recorded for the package's names. Use `unconfirm`
with the same arguments to withdraw confirmations, or omit effects
to withdraw all. Use `--language NAME` for ambiguous package names.
A refresh preserves confirmations only for effects still reached.

### Imports of a package

Manifest entries, imports and calls are separate checks. They can
produce different findings for the same dependency.

- **Manifest.** With `unrecorded = "block"`, an unrecorded dependency
  breaks the rule at the manifest line. For an unavailable package,
  `drift capabilities record PACKAGE --none .` explicitly declares that
  it has no effects. Use this only when that claim is justified.
- **Imports.** `imports = "recorded"` requires a lock entry. A package
  recorded exclusively in a capability's allowed files stays confined
  there. `"places"` also confines a package recorded in one other file
  to that file. `"allow"` disables the restriction. Review `imported_in`
  after synchronization. Missing location data grants no location
  restriction.
- **Calls.** `choose --no-unrecorded` writes `no_unrecorded = true` on
  the requirement. Outside its allowed places this also restricts calls
  into packages absent from the lock.
  `--package NAME` assigns a package to the chosen capability.
  For a suggested package, use `drift capabilities claim PACKAGE CAP`
  to classify it or `drift capabilities dismiss PACKAGE [CAP]` to
  suppress suggestions. A claim changes policy.

## Define a project capability

Use a lowercase, hyphenated name in `.drift/flow.toml`. A matching
built-in name overrides only the fields you supply. New capabilities
need effects or explicitly identified functions.

```toml
# Override a built-in recommendation.
[[capability]]
name = "http"
title = "Calls out over HTTP"
sanctioned = ["app/net/client.py::request"]

# Define a capability by its effect.
[[capability]]
name = "feature-flags"
title = "Feature flags"
does = "check a feature flag"      # after "one way to"
effects = ["env"]
quiet = false

# Identify project functions directly.
[[capability]]
name = "money"
title = "Money arithmetic"
functions = ["app/money.py::add", "app/money.py::Money.round"]
```

Use `except` to narrow an effect hierarchy. The [shared capability table](packs.md#the-capabilities-capabilitiestoml)
defines the matching fields. Project entries can also list `packages`
and the effect roots they `claim` via `claims`, `dismissed` functions
and `dismissed_packages`. The `f1-` fingerprint used to suggest similar
code is separate from the protected implementation fingerprint.

See [the capability evaluation](capabilities-proof.md) for measured
false positives and misses on earlier releases.
