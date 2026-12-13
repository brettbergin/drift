# What the language checks cover

The [matrix](language-matrix.md) reports observed behavior in disposable
Git repositories. It covers one capability (configuration reads) and
one secure coding policy (validation of dynamic writes). A yes is
limited to the fixture in that column. The examples are parsed as
source text. They need no application runtime or language server.
They do not test type checking, compilation or the correctness of a
validator.

| Column | What a yes requires |
| --- | --- |
| Parse | The editor recognizes the extension and finishes styling the sample with its pack. |
| Config adoption | Adoption accepts existing config debt and allows another call of the approved helper. |
| Frozen caller | A new caller of the old helper fails with a replacement named in the report. |
| New file | A staged direct config read in a new file produces a confirmed block in that file. An advisory result means only an uncertain finding there. |
| Shadow | A local name resembling the environment API does not cause a refusal. Warnings are allowed. |
| Validation | A guarded value passes. Old unguarded debt in an untouched file is reported. Editing only a blank line in the file blocks on confirmed evidence. |
| Positions | The staged and committed validation evidence agrees, including the expected sink file and one-based line and a positive column. |
| Incomplete | An invalid UTF-8 file in the language prevents a complete report. |

Unsupported means that the parser or enforcement tables are missing.
A gap means that the language has the necessary tables but did not
meet that fixture's requirements. Neither status is a pass. In
particular, coloring C++ snippets as C is insufficient for C++.

## Reproduce

Build the grammars with `make grammars` and populate Cargo's local
cache once. Run the following from the repository root, including
on a machine with networking disabled.

```sh
cargo test --offline --manifest-path engine/Cargo.toml -p drift-gate --test conformance
```

This test also runs in the engine workspace suite in CI. A changed
cell fails the comparison. After reviewing the observations in
`engine/crates/drift-gate/tests/conformance.rs`, set
`DRIFT_WRITE_MATRIX=1` on that command to regenerate the table.
Inspect the diff, explain changes in the PR and rerun without that
variable. Keep unsupported languages in the table until their tests
pass. The follow-up issues #287 through #296 cover language-specific
aliases, bindings and dispatch outside the common controls.

## Ruby

The Ruby control assigns a hash to ENV in a module. A bare lookup
inside that body uses the local constant. Explicit ::ENV and a
lookup outside the body still read the process environment. An
unknown initializer makes the lookup uncertain. These controls
cover direct assignments in a class or module body. Reopening a
class in another file and runtime constant mutation remain outside
the fixture. The effects_ruby and mentions tests also exercise a
local helper and public_send with a literal or variable method name.

## JavaScript, TypeScript and TSX

The script packs follow a local named export through an import
alias, including a call inside JSX. The staged gate compares calls
to the approved helper with new calls to the frozen export.
Conflicting exports and methods of an unknown receiver are uncertain.
An export with a source module does not count as a local alias. The
control does not claim to follow arbitrary re-export chains.

## Python

The configuration control covers module and function aliases,
parameter shadowing and a conditional import with two possible
providers. The last remains unknown in a staged check. The effects
suite also exercises comprehension target scope, rebinding print
inside a function and real versus in-memory standard output.
These checks do not follow arbitrary dynamic imports.

## Go

In a nested module a package alias calls that module's reader. A
parent package with a similar path and a harmless helper is the
control. When a parameter hides the import, matching the receiver's
method by name provides only uncertain evidence. The fixture does
not infer concrete interface implementations or evaluate build tags.

## Rust

The Rust fixture identifies environment reads by a crate path and
a use alias, with a separate alias for a harmless helper. A call
through a trait object with a matching method name remains uncertain.
This check does not specialize generics or expand macros.

## Swift

The Swift pack recognizes reads of the Foundation process environment,
including an explicit module prefix, a direct type alias, and a read
inside an extension. A local type or parameter named ProcessInfo
shadows the imported name. A protocol receiver with matching members
is uncertain. The pack uses the existing Swift grammar. A dictionary
subscript does not count as a function call. A secure write follows
the local parameter name after an external label.

These controls cover same-file declarations and direct reads. They
do not resolve aliases exported by other modules, chained type aliases,
conditional compilation, or the concrete type behind a protocol.
An environment table alone does not cover other capabilities.

## C and C++

A definition can return a pointer. An ordinary header declaration
alone does not define a helper. The fixtures read getenv from the
standard library, call the approved helper through its declaration,
and check a function pointer parameter with the same name. A local
pointer initialized from getenv and a macro naming it are uncertain.
The C++ pack uses its own pinned grammar. It checks std::getenv,
a direct namespace alias, a using declaration and a different
namespace with the same method name.

These checks do not run the preprocessor, expand arbitrary macros,
read system headers, or resolve function pointers across files. The
environment table covers this read only. The common controls and the
binding tests can be rerun together with the following command.

```sh
cargo test --offline --manifest-path engine/Cargo.toml -p drift-gate --test conformance --test language_bindings
```

## PHP

The PHP pack checks getenv, including a leading namespace separator
and a direct function import with an alias. A local function or an
import from another namespace can have the same name. Calling a
variable method bound to the string 'getenv' is uncertain. The
secure write control follows a parameter with its dollar sign.
These checks cover direct imports in one file and literal method
names. They do not reconstruct an autoloader, expand group imports
or resolve arbitrary names computed at runtime.

## C# and .NET

The C# fixture exercises Environment.GetEnvironmentVariable with
one and two arguments, an alias to System.Environment, a static
import and an extension method. A different imported type is local.
A call on a dynamic receiver with that method name is uncertain.
The gate reads the source file. It does not run MSBuild, resolve
assemblies, or attempt general overload selection.

## Java and Kotlin

The JVM packs check System.getenv with a name and with no arguments.
Java controls include a static import and a fully qualified call.
Kotlin controls include an imported type alias, a function alias
and a read inside an extension function. A matching method of an
unresolved receiver remains uncertain. A parameter or a different
import named System cannot establish a runtime call. These fixtures
do not resolve classpaths, wildcard imports or arbitrary overloads.

For each partial pack the table declares configuration coverage.
A policy for a different capability at that path reports an incomplete
check. A folder that blocks unsupported inputs still refuses it.
