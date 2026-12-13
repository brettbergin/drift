# Enforcement and assistant architecture

One deterministic engine decides whether a change passes. The CLI, CI,
the native editors and agent integrations should report that same decision
for the same inputs. This is a target design. Items linked in the
[roadmap](roadmap.md) identify work still to ship.

## Start from the existing engine

The Rust engine already supports [capabilities](capabilities.md),
[assertions](assertions.md), a [commit gate](gate.md) and an
[extension interface](extending.md). Keep parsing and evidence in the
language packs and engine, policy checking behind the existing gate
and shared commands, and UI state in Swift/AppKit and GTK. Extend the
command descriptions with each new machine interface.

| Stage | Inputs | Result and invariant |
|---|---|---|
| Select the revision | Trusted base, staged tree or candidate commit, pinned checker and pack digest | Identify exactly what is checked. Unstaged work cannot affect a staged verdict. |
| Resolve policy | Versioned repository files, trusted owners and approvals | An effective rule per path, including new paths. Report its origin and authority. |
| Collect evidence | Parsed code, bindings, effects and local dependency information | Stable evidence locations, confidence and limitations. A possible call path alone cannot prove a violation. |
| Compare | Effective rules, baseline, changed files and current findings | Classify new implementation exceptions and whole-file secure coding debt independently. |
| Explain | Rule, evidence, change and known example | A reproducible decision and actionable correction for people and tools. Keep operational failures explicit. |

Use deterministic ordering for machine results and stable identifiers
for the policy, checker, packs, revision and findings. Exclude timestamps,
temporary paths and model output from decisions. Run the same fixtures in
two clean offline workspaces. Fetching a pinned checker during CI setup is
separate from evaluating the code.

## Adopt without hiding new debt

Capture existing implementation exceptions by file and capability. Show
the initial baseline for review. Do not automatically refresh it during
a check. Keep the optional stricter new-caller rule in
[#211](https://github.com/brettbergin/drift/issues/211) separate.

| Change | Default decision |
|---|---|
| Existing file repeats an approach already accepted in that file | Allow for implementation consistency |
| Previously compliant file adopts that approach | Refuse on confirmed evidence |
| New file copies an existing exception | Evaluate as new, with the effective rules for its path |
| Old secure coding violation in an untouched file | Report existing debt without blocking adoption |
| Any edit in a file with a confirmed secure coding violation | Require all confirmed secure coding violations in that file to be resolved, even outside the changed lines |
| Suspected violation or unresolved binding | Warn on suspected violations and list unknowns separately |
| Corrupt rules, invalid authorization or analysis that could not complete | Report a distinct error or incomplete result. Do not claim a clean check. |

Confidence thresholds are team policy. They apply to deterministic
evidence. Preserve the distinction between uncertainty and a confirmed
finding at every threshold. Include positive and negative controls for
each rule. Changing a path or copying code must never silently authorize
an exception. Test deletions, moves, aliases and partially staged edits.

## Local policy and authority

An organization-wide standard can be represented in each repository.
No central service or external policy checkout is necessary. Resolve
organization, repository, module and directory rules in that order.
Use locally inferred conventions only for gaps in explicit rules. Expose
conflicting definitions and uncertain inferences. A frequency tie alone
does not choose a standard.

A child scope can tighten a rule. Weakening it requires authority granted
by its parent. Let each rule specify mandatory inheritance, permitted
overrides or named delegation. Support configurable owner signatures,
approval counts and separation of policy and implementation changes.
Validate against the trusted base so a proposed change cannot grant
itself permission. Count distinct authorized signers. Test rotation,
revocation and failed validation using disposable identities.

Keep the existing format readable. Introduce any new schema explicitly
with migration, a reviewable diff and a rollback path. An actual change
to a repository's sealed policy belongs to its owners.

## Language coverage

Apply one common suite before pursuing deeper analysis in any language.
Each adapter has to demonstrate approved calls, aliases and shadowing,
new violations, inherited exceptions, secure coding checks and unresolved
inputs. Publish results by capability. Editing and syntax highlighting
alone do not establish enforcement coverage.

The ten groups are TypeScript and JavaScript, Python, Go, Rust, Java and
Kotlin, C# and .NET, Ruby, PHP, Swift, and C and C++. Test both members
of paired groups. The [roadmap](roadmap.md) tracks each separately.

## Agent integrations

Expose a read-only projection of the engine's decisions for the selected
workspace and revision. Scope every query and bound its response.
Include the rule, reason, location, confidence and sanctioned example
when available. Invalidate stale answers when policy or source changes.

- Generate reviewable sections in AGENTS.md and CLAUDE.md. Preserve
  hand-written instructions. Generated guidance cannot change policy.
- Provide the same facts over local MCP and through agent hooks. A hook
  should say which operations it can observe. External tools may operate
  outside it. The independent commit and CI checks remain necessary.
- Give a refused edit and its evidence back to the agent. Recheck each
  correction. Stop at the configured limit, on cancellation, on a
  repeated change or when the base changes. Show unresolved work to a
  human. A model cannot waive a refusal.

## Native chat and permission boundaries

Give both desktop shells the same four modes. Ask cites read-only
context. Plan produces reviewable steps without executing them. Edit
offers a multi-file diff and verifies current buffers before applying
the accepted parts. Agent can perform approved work, run checks and
propose corrections. It must show progress, allow cancellation and
preserve recoverable edits.

Team restrictions cap personal profiles. The default allows routine
commands and workspace edits. Require explicit approval for destructive
operations, external access and requests for policy exceptions. Approval
of a request does not itself grant an exception. Recheck the operation,
scope and revision immediately before acting. Never allow the assistant
or user to exceed the team ceiling through a different interface.

Target GitHub Copilot through a supported integration and Anthropic and
OpenAI through user-supplied keys. Verify entitlement and capabilities
before promising support. Keep credentials outside the repository,
model context and logs. Show the provider and context before sending
data. Test streams, cancellations, unavailable providers and revocation
using local scripted responses. No provider is a dependency of the gate.
