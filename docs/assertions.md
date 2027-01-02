# Write an architecture rule

Use `[[require]]` in `.drift/flow.toml` to specify what a check must
enforce. A source, sink or mark identifies code. A requirement connects
those definitions to a decision.

| Intent | Rule |
| --- | --- |
| Restrict an operation to approved implementations | [Capability and allowed places](capabilities.md#definition-choosing-the-way) |
| Restrict a specific helper | [Calls and allowed places](#only-here) |
| Require a step between two kinds of code | [Path through a mark](#require-a-step) |
| Prohibit a path | Specify `from` and `to` and omit `through` |
| Require validation regardless of source | [Every write](#validate-every-write) |

Use unique requirement names. Reports and exceptions depend on them.
Use [Flow Console](flow.md#the-flow-console) to test the names against
real code before enforcing them. The [gate](gate.md#what-blocks) decides
whether findings block a particular change.

## Preview a fix

In the Flow Console, open a broken requirement and right-click the
finding. On Windows, use the results of Check Rules. **Preview Fix
and Check** is available for supported capability violations with a
known approved function. Drift shows the original line, the proposed
replacement and the definition of the approved function.

Drift checks the proposal in memory. It leaves files, editor buffers
and the original diagnostics alone. **Finding cleared in preview**
means a complete check no longer reports that rule in that file.
Review imports, arguments and behavior before using **Copy Proposed
Line**. Run the project's tests after editing. If the source moved or
the replacement is ambiguous, recheck rules or inspect the approved
example manually. This works offline without a model.

## Require a step

This example assumes the project's catalogs define `request` sources
and `sql` sinks. A mark identifies the login helper. The requirement
reports a path from a request to SQL that skips the helper.

```toml
[[mark]]
name = "Login check"
kind = "auth"
symbols = ["require_login", "*.require_login"]

[[require]]
name = "Handlers check login before database access"
from = "request"
to = "sql"
through = "auth"
message = "Call require_login before querying the database"
```

`from`, `to` and `through` select a kind, a rule name or `"*"`.
A mark can match symbols, a language-specific query capturing `@mark`
or both. See [folder rules](flow.md#folder-rules) for definition binding.

With the default `by = "call"`, the mark must appear before the path
leaves the function or reaches the sink. A mark inside that call
also counts. A whole-function mark covers every path through the
function. Source order alone cannot establish that a branch ran.
The checker searches for paths that skip the mark independently of
the paths displayed by Find Flows, subject to [scan bounds](flow.md#bounds).

## Validate every write

Omit `from` to check each dynamic sink call, even when no known source
reaches it. Use `by = "value"` to require the result of a marked call.
Here the validator is defined on the first line of `guards.py`.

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

`db.save(validate_record(row))` passes when the call resolves to the
approved definition. Assigning that result to a name and passing it
also works. Calling `validate_record(row)` and saving the original
`row` discards the result and fails.

- `secure = true` opts into [whole-file checks on edit](gate.md#whole-file-validation-on-edit).
  It requires `policy_version = 1` before any tables, a sink, a single
  definition-bound mark, `by = "value"` and no `from`. Omit `secure` for
  ordinary comparison and acceptance behavior.
- The analysis follows local assignments, arguments and returns by name.
  Literal-only and empty writes are skipped. For several arguments, set
  the sink's `argument` to identify the value to judge. Fields, callbacks,
  ambiguous targets or mixed values can leave the result uncertain.
- A whole-function mark has no distinct return value and uses call
  semantics. A missing validator definition makes analysis incomplete.
  Inspect what the validator actually does separately.

## Only here

A `calls` requirement restricts calls matching a mark anywhere in the
checked code, even if there is no source-to-sink path.

```toml
[[mark]]
name = "Write a record"
kind = "store"
symbols = ["db.save"]

[[require]]
name = "Keep writes in the repository layer"
calls = "store"
only_in = ["storage/**", "legacy.py::Store.save"]
```

`only_in` needs at least one place. Paths start at the checked root.
Use `*` within one path component, `?` for a character and `**` across
directories. Append `::function` to restrict a file to a function.
Qualify methods with their enclosing names. Nested functions count
as part of the enclosing function. A file alone allows every matching
operation in it.

Use either `calls` or `capability` with `only_in`. Do not combine `calls`
with `from`, `to`, `through` or `by`.

## Legacy families

Older `calls` rules can name a built-in family. drift maps these names
to capabilities and preserves matching site exceptions. `deserialize`
remains a pack mark. Projects can still define their own marks.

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

When both hashing effects match, key derivation takes precedence.
See the [historical evaluation](assertions-proof.md) for the original
tests and their limitations.
