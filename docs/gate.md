# Check changes with drift

Run `drift check --staged --base HEAD` before committing. It compares the
Git index with HEAD and prints the rule, location and suggested correction
for each new violation. Use `drift-check` in place of `drift` with the
[standalone installation](standalone.md).

- [Adopt a standard](capabilities.md) or [write a path rule](assertions.md).
- [Interpret a refusal](#what-blocks), [review coverage](#what-a-check-leaves-out)
  or [parse the report](#json).
- [Sign policy](#the-seal), [enable hooks](#the-gate) or [run in CI](#in-ci).

## Usage

Run from a repository or supply a folder after `check`. The default
root is the repository top level, falling back to the current directory.
Each root has its own `.drift/flow.toml`. Use `drift check --help` for
the full option list.

| Question | Command | Input |
| --- | --- | --- |
| What currently breaks? | `drift check` | Files on disk, including untracked files except ignored ones |
| What changed locally? | `drift check --base HEAD` | Working tree compared with the last commit |
| What am I about to commit? | `drift check --staged --base HEAD` | Index, including tracked files matched by ignore rules |
| What did one commit introduce? | `drift check --commit REV` | Commit against its first parent, or everything for a root commit |
| What would this branch add? | `drift check --commit HEAD --base origin/main` | Commit against its merge base with the target branch |
| What breaks anywhere in that commit? | `drift check --commit REV --no-base` | Commit without a comparison |

Stage policy along with source. If `flow.toml` or `accepted.toml` exists
only on disk and is absent from the index, a staged check can use that
file and reports the fallback. A commit check reads policy from Git.
A comparison applies the candidate requirements to both trees, so
introducing a rule does not by itself make an old violation new.

Use `--files a.py b.py` for feedback on findings whose location or path
touches either file. A filtered pass cannot stand in for a whole commit
check. `--whole` forces a full scan instead of incremental reuse.

In the editor, the header checks saved files against HEAD. Click the
indicator to see refusals, rerun the check or inspect hook status.
The live [Rules view](flow.md#rules) can also see unsaved buffers.
For a read-only view at a commit, use [agent inspection](agent.md).

## What blocks

A passing check means the selected policy found no blocking change.
Review omissions and incomplete analysis even on exit 0.

| Result | How to respond |
| --- | --- |
| New confirmed violation | Follow the approved example or fix the [assertion](assertions.md) violation. |
| Existing violation | It also occurs in the base. See the [whole-file exception](#whole-file-validation-on-edit). |
| Accepted | Inspect the [recorded exception](#drift-gate-accept) or [file baseline](capabilities.md#definition-choosing-the-way). |
| Package or import refusal | Review [dependency policy](capabilities.md#imports-of-a-package) before changing the lock. |
| Edited protected implementation | Review the [implementation fingerprint](capabilities.md#sealing-the-way-itself). |
| Invalid sign-off or pack mismatch | Check [authority](#whose-keys-count) and the [pack pin](#the-pin-which-drift-checks). |

Findings have stable fingerprints. Moving lines leaves a fingerprint
unchanged. For ordinary call restrictions, if a call disappears in the
base comparison, one replacement with the same rule, file and callee
can count as existing even after renaming the enclosing function.
A second call or a move across files counts as new.

### Confidence and blocking

Confirmed findings can block. Suspected findings (for example, one
of several possible targets) warn by default. Set `suspected = "block"`
in `[check]` to block new suspicions without changing their confidence.
An uncertain finding that becomes confirmed counts as new. Unknown
bindings never block on their own. A structural match establishes only
the relationship the rule tests.

## Whole-file validation on edit

A [secure rule](assertions.md#validate-every-write) requires all confirmed
violations at sinks in a changed file to be fixed, even outside the edited
lines. New and renamed files count in full. An unchanged finding in an
untouched file stays existing against a base. Without a base, every
confirmed secure violation blocks. Fingerprint and file exceptions cannot
waive these findings.

## What a check leaves out

For capability rules, `left_out` distinguishes three exclusions.

| Reason | Excluded files |
| --- | --- |
| `ignore` | Explicit [folder patterns](flow.md#folder-rules), even for code reached from the project |
| `name` | Files under `node_modules`, `vendor`, `third_party`, `thirdparty`, `.github`, `benches` or `benchsuite` |
| `tests` | Files classified as tests by the pack unless `tests = true` |

For `name` and `tests`, a resolved import or load from project code
can bring the target back into the capability check. See `left_out.judged`
for the referring file. A new import can expose an old violation. This
includes literal module and file loads recognized by a pack, local Go
imports, Rust modules and literal includes. Computed paths, name-only
guesses and ordinary file reads do not establish that relationship.
Installed dependency code has its own [analysis](flow.md#dependencies).
Path and custom mark rules exclude tests but do not use the capability
`name` and `ignore` exclusions.

## What a check does not read

An unchecked file has no verdict. Use the following optional settings
in `.drift/flow.toml` to tighten coverage. Each accepts `"say"` or
`"block"`. Review the [initialization defaults](capabilities.md#adoption-defaults).

```toml
[check]
unread = "block"
unsupported = "say"
truncated = "block"
```

- `unread` covers invalid UTF-8 (`encoding`) and files over 2 MB (`size`)
  in languages drift reads.
- `unsupported` covers missing or insufficient effect tables (`language`)
  and unrecognized text (`unknown`). This can include prose and templates.
  Known data and markup formats, binaries, empty files, recognized
  manifests, policy files and explicitly ignored files are excluded
  from these counts. Check [language coverage](conformance.md).
- The file settings apply to added or changed files, including all
  files of an initial commit. A working tree check without a base
  reports coverage without enforcing those change-based restrictions.
- `truncated` covers a scan that hit a [bound](flow.md#bounds) in
  either tree. `--strict` also enforces truncation and checks the
  working tree's sign-off.

## Exit status

| Code | Meaning |
| --- | --- |
| 0 | No blocking result. A folder with no rules can pass. |
| 1 | Blocking finding, refused policy change or blocked unchecked file |
| 2 | Invalid request, unreadable inputs, unavailable tools or pack mismatch |
| 3 | Enforced truncation with no other block. A blocking result takes precedence. |

## The seal

A project opts into signed policy with `.drift/owners`. Owners review
`.drift/flow.toml`, `.drift/accepted.toml`, the owner list and
`.drift/effects.lock` when present. An SSH signature in `.drift/seal`
covers those inputs. It does not sign application code.

### drift gate seal

An authorized owner initializes signing once. Keep the private key
outside the checkout and require human approval to use it.

```sh
drift gate seal --init --identity ada@example.com --key ~/.ssh/id_ed25519
drift gate seal --status
```

For subsequent changes, inspect the diff and run `drift gate seal --status`.
Check removed requirements, widened paths, new exceptions, weaker checks
and lost package effects. Review changes labeled `other` too. Run
`drift gate seal` after approval, stage the seal with its inputs and
check the staged result. Anyone can answer a prompt or pass `--yes`.
Control access to the key itself.

The signing key comes from `--key` (a private key or an agent-backed
public key), Git's `drift.sealkey`, `user.signingkey` with SSH signing,
or the first identity from `ssh-add -L`, in that order. The default
identity is Git's `user.email`. Use `--status --json` for automation,
or `--status --commit REV` to verify a commit against its first parent
(`--before REV` selects another trust anchor).

### Whose keys count

| What is checked | The owners that count are those of |
|---|---|
| the working tree, `--staged` | `HEAD` |
| `--base REV` | `REV` itself (not where the branch left it) |
| a commit (`--commit REV`, `gate seal --status --commit`) | its first parent |
| a commit a branch moves to (the hooks; `--commit REV --base B`) | where the branch was (`B`), moved on by each commit on the way that changed `.drift/owners` and was sealed by the owners before it |
| any, with `--owners FILE` or `DRIFT_OWNERS` | `FILE`, a file outside the repository: it wins |

On first use, drift trusts the proposed owner list. Pin an independently
reviewed allowed-signers file with `--owners FILE` to avoid that trust
decision. A previous owner's signature must authorize owner changes.
Use `--add-owner NEW.pub --identity NEW` and later `--remove-owner OLD`
in separate signed changes. Removing the owners file itself also needs
authorization. A lower or repeated serial cannot replace a newer seal
with different inputs.

`seal.state` distinguishes `sealed`, `stale` (changed inputs or replay),
`unsealed` (missing or unreadable signature), `not_owner` (signature or
authority failed) and `none` (no ownership established). A failed
sign-off blocks staged and commit checks and warns in a working tree
unless strict. `--require-seal` also refuses unsigned rules or
acceptances where signing was never adopted. Protect the policy files
and workflow against deletion separately.

### The pin: which drift checks

Version 2 seals record the checker release and a digest of the language
packs. `drift check --packs-digest` shows the local digest. Seals and the
digest read line ends as LF, so a CRLF checkout changes neither. A mismatch
with a valid pin stops the check before analysis, even for a locally
built checker. Matching packs can work across releases. The digest does
not authenticate the binary or compiled grammars.

Install the matching [standalone release](standalone.md) when available.
For an intentional upgrade, review the new pack contents and findings,
then have an owner sign with the reviewed release. `--pin` forces a
refresh even without another policy change. `--no-pin` produces an
unpinned version 1 seal. Older Mac builds before 0.1.73 could package
a different set of packs. See [the packaging filter](../Scripts/packs.sh)
and [seal serialization](../engine/crates/drift-gate/src/seal.rs).

### drift gate accept

Use `drift gate accept FINGERPRINT --why "reason"` for a reviewed
exception to an ordinary finding. Supply multiple
fingerprints to share the same reason. `--by` overrides the Git author
and `--folder DIR` selects a policy root.
The command appends to `.drift/accepted.toml`, skips duplicates and
checks each fingerprint against current findings unless given `--force`.
`--all-current` accepts all current blocking findings eligible for
acceptance. Review the scope before signing.

```toml
[[accepted]]
fingerprint = "b81bfec2f09159ff"     # the only word needed
requirement = "Logins are checked"   # for a person reading it
by = "Ada"
at = 2026-12-09T10:00:00Z            # RFC 3339, bare or in quotes
why = "search is public"
where = "db.py:2"                    # for a person reading it
```

Only the quoted fingerprint is required. Keep a reason and review
metadata so another owner can retire the exception later.

### Review authority for a capability

A team can require more than one signature on a change or let a
named delegate amend a single local exception. This is opt-in.
Ordinary seals still work. Upgrade every enforcing client and CI
runner before using this feature. Older clients cannot verify these
requirements. Keep a trusted base in CI and protect the branch that
supplies it. A check accepts an unchanged, already admitted seal
against that base. It does not audit every historical approval.

Establish owners with an ordinary seal first. Commit it, add any
other owners and commit those grants before requiring their votes.
Then opt in with `policy_version = 1` at the top of
`.drift/flow.toml`. Replace the example delegate key with the type and
base64 fields from a real public key. Leave out its trailing comment.

```toml
policy_version = 1

[[require]]
name = "Company configuration"
capability = "config"
scope = "organization"
only_in = ["shared.py"]
authority = { mode = "overridable", approvals = 2, separate = true }

[[require]]
name = "Service configuration"
capability = "config"
scope = "directory"
root = "app"
only_in = ["shared.py", "app/local.py"]
authority = { mode = "delegable", delegates = ["dev@example.org ssh-ed25519 REPLACE_WITH_PUBLIC_KEY"] }
```

- `mandatory` is the default inheritance rule. Children may restrict
  it further. `overridable` permits a child to list different places
  in `only_in`. Restrictions on unrecorded packages, frozen callers
  and sealed implementations still apply.
- An ordinary child inherits the parent's review requirements. The
  example gives an explicit exception to that process. A delegate
  can change only the existing service rule's `only_in` list. Each
  added or removed place must name a literal file under `app/`,
  optionally with a function. The delegate cannot remove
  `shared.py`, add globs, change any other rule or change the release
  pin. A delegated revision uses that rule's own approval and
  separation settings. An external owners pin disables delegation.
- `approvals` defaults to 1 and accepts 1 through 32. Each vote
  requires a different literal identity and a different signing key.
  The first signature counts. Additional signatures cover that seal,
  the base seal and the approver's identity. Edits after signing or
  a changed base seal require fresh review.
- Changing who has authority, changing scopes, adding or removing
  rules, changing owners, the pack pin, acceptances, the effects lock
  or shared policy settings uses the strongest requirements before
  and after the edit. Only previously authorized owners may approve.
  The working policy and its chain are visible with
  `drift capabilities policy app/new.py --capability config --json`.

Review the diff on top of the trusted commit. The first owner runs
`drift gate seal`. Give the next reviewer the same uncommitted policy
and seal with the same trusted HEAD. They review the changes and run
`drift gate seal --approve` with their own key. Repeat as needed.
Stage the assertions and seal together and run
`drift check --staged --base HEAD`. A pending seal alone is insufficient.
If `separate = true`, submit just the assertions and seal, merge them,
then base the implementation on that commit. A combined diff still
fails when CI checks the two commits against the same earlier base.

To revoke a delegate, remove the grant and obtain the required owner
signatures. When [rotating keys](#whose-keys-count), use a remaining owner
as the primary signer. Keep enough independent recovery keys
to meet the threshold. To roll back, restore compatible rules, remove
the authority settings and obtain a new seal under the old threshold.
If too few keys remain, recover the authorized keys from backup or
use the organization's independently authenticated owner recovery
process with a trusted external owners file. Verify the new owner
list and re-seal with those owners before removing the external pin.
Editing the proposed owners file cannot supply missing votes.

## Where the packs are

Direct checks use the following lookup order.

1. `--packs DIR` and `--grammars DIR`.
2. `DRIFT_PACKS` and `DRIFT_GRAMMARS`, then `DRIFT_RESOURCES`.
3. Bundled resources on macOS, `PREFIX/share/drift` on Linux or
   `packs/` and `grammars/` beside the standalone executable.
4. In a source checkout, `packs/` and `build/grammars/`.

## What is kept between checks

The [Flow cache](flow.md#cache) reuses analysis by file content.
`DRIFT_FLOW_STORE=off` disables that store. Separately,
`.git/drift/check-cache/` keeps tree comparisons keyed by policy,
lock, root, tool and pack inputs. A cached base can permit an incremental
scan for simple call restrictions. Path and capability rules require
broader analysis. The staged pass cache lets the branch hook reuse an
identical successful check. Neither cache can establish trust on a
machine controlled by the committer.

## JSON

Use `analysis` to distinguish a complete check from an incomplete
one. When language packs or grammars are missing,
drift exits 2 and returns `analysis = "error"` with the reason in
`error`. Other startup failures, including a mismatch with a sealed
pin, keep standard output empty and explain the error on standard
error. An incomplete scan can still report useful findings.
`evidence_counts` splits the listed findings into `confirmed`,
`suspected` and `unknown`. The top-level `suspected` field gives
the selected policy threshold.

The gate, SARIF result properties and editor command `arch.poll`
share an `evidence` object. Its `rule_id` is the unique requirement
name used in SARIF. Renaming that requirement changes its identity.
`scope` and `root` identify the effective rule. `locations` gives
repository-relative, one-based positions along the path. The other
fields are `capability`, `confidence`, `reason` and `example`.
The capability and example can be null when a rule names neither.
Compare these objects in file and position order across checkouts.
The editor's `would_block` applies the local threshold and acceptances.
The gate additionally compares the selected revision with the base.

`--format json` (or `--json`) writes one object to standard output.
Schema 1 permits additive changes. Lines and columns start at 1,
with columns measured in UTF-16 units.

| Field | Interpretation |
| --- | --- |
| `mode`, `commit`, `base` | `worktree`, `staged` or `commit`, selected revision and comparison. `base.kept` indicates a cached result. |
| `requirements` | Rules and counts, with the relevant source, sink, mark, place or capability |
| `counts` | Totals, reported after `--files`, blocking, existing, accepted, uncertain and awaiting confirmation |
| `breaks` | Findings with `status` of `blocking`, `existing` or `accepted`. Includes suspicions that policy blocks. |
| `not_sure` | Unresolved findings, including effects awaiting confirmation |
| `left_out` | `of` identifies changed files or the folder. `by_rule` counts reasons, `listed` names files, `judged` lists reached exclusions and `blocking` gives refusals. |
| `seal` | State, signer, serial, changes, whether it blocks, external owner pin and recorded release and packs |
| `packs` | Resource path, origin, digest and whether overridden |
| `check`, `truncated`, `problems`, `notes`, `exit` | Active coverage settings, limits, diagnostics and final status |

Each finding includes its requirement, message, fingerprint, location
and steps. Steps can be `source`, `calls`, `returns`, `encloses`,
`sink`, `origin` or a single `site`. Treat report excerpts as source
code. Depending on the rule, inspect `sanctioned` for a bound helper,
`only_here` for allowed places, `capability.use` for approved alternatives,
`capability.unconfirmed` for pending review, `way` for a changed
implementation, `package` for a dependency or import and `accepted` for
the exception record. See [the report writer](../engine/crates/drift-gate/src/output.rs)
for serialization.

## SARIF

`--format sarif` (or `--sarif`) emits SARIF 2.1.0. Results use the requirement name
as `ruleId`, paths relative to `SRCROOT`, steps as a code flow and
`partialFingerprints.driftGate/v1` for matching. With a base, look for
`baselineState`. Accepted findings carry an external suppression with
the recorded justification. Sign-off failures use `drift/seal`.
Use the command's exit status to decide whether to fail CI.

## What the text says

Compared with a base, text emphasizes new violations and new uncertain
findings. `--all` expands the counts for existing and accepted results.
JSON and SARIF include the full result within the selected scope.
`--verbose` writes timings to standard error. See [a refusal and
correction](demo/README.md#transcript).

## The gate

Local hooks give early feedback. Use an independent [CI check](#in-ci)
for merge decisions because anyone with write access to the checkout
can change its hooks, configuration, ledger or cache.

### install, uninstall

Inspect existing hooks with `drift gate status`, review the policy and
install from a stable executable path in a working checkout.

```sh
drift gate install
drift gate status
```

drift uses Git's hook directory (`git rev-parse --git-path hooks`).
Worktrees normally share it. Check `core.hooksPath` first, especially
when several repositories use the same directory. Existing hooks move
to `<name>.drift-chained` and run first with their original arguments
and input. A refusal stops the operation. Reinstall to refresh stale
hooks. `drift gate uninstall` restores chained hooks and leaves policy
and the ledger in place.

- `--program FILE` sets the executable. If it disappears, hooks look
  for `drift-check` on PATH and otherwise refuse unless installed with
  `--if-missing allow`. A present launcher whose app is missing still
  fails. See [upgrading a standalone install](standalone.md#hooks-upgrades-and-removal).
  The Flow Console asks the program whether it runs the gate: it passes
  over a `drift` command from before the gate when it installs the hooks,
  and says so when they already name one.
- `--packs DIR` and `--grammars DIR` persist absolute resource paths in
  `.git/drift/gate.json`. Reinstalling without the flags preserves
  them. Uninstalling clears them.
- Hooks and status ignore ambient `DRIFT_OWNERS`, `DRIFT_PACKS`,
  `DRIFT_GRAMMARS` and `DRIFT_RESOURCES`. Only `off` is honored for
  `DRIFT_FLOW_STORE`. Configure external owner pins in CI.

### What each hook does

| Hook | Input and decision |
| --- | --- |
| `pre-commit` | Checks the staged tree against HEAD before the commit message. |
| `reference-transaction` | Checks proposed branch tips while references are locked, including commits made with `--no-verify`. A refusal aborts the transaction. |
| `pre-push` | Rechecks each outgoing tip against remote history as one change, independently of cached passes and the ledger. |

The branch hook runs during Git's `prepared` phase. It skips rewinds
and new names for existing branch history. For an amend or rebase it
compares with the common ancestor. A branch check can reuse an eligible
pass but still checks sign-off. The push check can miss a change that
was undone before the tip. To check intermediate commits in CI, enable
`every-commit`.

### After a refusal

A refused commit normally leaves the changes staged. A refused merge,
cherry-pick or rebase can leave the operation in progress. Check
`git status` and review the index and local files before continuing
or using the corresponding Git abort command. A fast-forward can
already have updated files even if the branch reference did not move.

### The ledger

`.git/drift/ledger` appends successful whole-commit checks. Each line
records the commit, comparison base, policy and pack identifiers,
checker version, UTC time and result. Entries under externally pinned
owners or different packs do not satisfy the hooks. A pass covers the
range through the checked tip. A staged tree alone gets no ledger entry.

### Gate status

`drift gate status` checks hook identity, executable availability,
resource paths and unverified commits. By default it also rechecks
unpushed changes from scratch against the last pushed point, or the
installation point when there is no remote. A disagreement with the
ledger is a reason to inspect local state.

| Option | Use |
| --- | --- |
| `--no-recheck` | Inspect local records only |
| `--check` or `gate check-unchecked` | Check each unchecked commit oldest first and record passes |
| `--json` | Read hook states, resources, ignored overrides, ledger counts, unchecked commits, recheck result and dependency warnings |

Status exits 0 for a healthy installation with no outstanding failures,
1 for a problem and 2 without a checkout. Dependency review reminders
do not affect this status.

### The must-refuse suite

`make gate-refuse` runs [regression cases](../Scripts/gate-refuse.sh)
in disposable repositories. A new miss fails the suite. A fixed miss
also fails until its entry is removed from the [known cases](../Scripts/gate-refuse.known).
Use `--list` to see cases and `--only ID,ID` to isolate a failure.
`--keep` preserves the scratch directory for inspection.
[Historical results](assertions-proof.md#false-passes-the-must-refuse-suite)
give context for the original cases.

## On Linux

The desktop launcher delegates checks to `drift-check` beside `drift`.
Apt and tarball upgrades keep that path stable. Flatpak can run checks
inside its sandbox. Host Git cannot use a sandbox-only executable, so
hook installation there requires `--program FILE` naming a host checker.

## In CI

Start with the [minimal pull request workflow](../README.md#check-pull-requests).
The Linux action needs full history, glibc 2.39+, Git, curl, jq, tar
and SSH signing tools on x86-64 or arm64. Require the job on the target
branch after reviewing its results.

### GitHub Actions

The revision after `@` selects action code. The action selects the checker
separately. The default `version: pinned` reads the candidate seal before
verification and falls back to the latest compatible release when no
release is recorded. `version: latest` overrides the selection. An explicit
version can also pin the download with `sha256`. Inspect `version` and
`version-from` (`seal`, `latest` or `input`) in the job outputs.

The action checks the pull request head against its base with the Flow
store disabled. It checks ownership changes along the history, so
changing the owner list in one commit cannot authorize the next change
without an existing owner's signature. A trusted external owner file
can override the historical list.

**Check independent roots.** For a repository with a second policy in
`services/api`, use a job matrix. Adapt the paths to your checkout.

```yaml
jobs:
  architecture:
    runs-on: ubuntu-24.04
    strategy:
      matrix:
        root: [".", "services/api"]
    steps:
      - uses: actions/checkout@v5
        with:
          fetch-depth: 0
      - uses: brettbergin/drift/.github/actions/drift-check@v0.1.77
        with:
          path: ${{ matrix.root }}
          strict: true
```

**Use external owners and upload SARIF.** This job fragment needs a
trusted owner secret and write permission for code scanning. Fork pull
requests generally lack both. Keep owner files outside the checkout.

```yaml
    permissions:
      contents: read
      security-events: write
    steps:
      - uses: actions/checkout@v5
        with:
          fetch-depth: 0
      - name: The owners whose seal counts
        env:
          OWNERS: ${{ secrets.DRIFT_OWNERS }}
        run: printf '%s\n' "$OWNERS" >"$RUNNER_TEMP/owners"
      - uses: brettbergin/drift/.github/actions/drift-check@v0.1.77
        with:
          owners: ${{ runner.temp }}/owners
          sarif-upload: true
```

Review the [action definition](../.github/actions/drift-check/action.yml)
at the revision you use for available inputs and outputs. For example,
`require-seal` needs a newer action than the examples and a checker
from 0.1.100 or later. Protect the workflow itself. A pull request can
otherwise replace its own check. Keep untrusted code out of privileged
jobs and restrict who can change workflow and owner files.

### Any other CI

Use a [verified standalone installation](standalone.md) outside the
checkout. Set `checker` to its absolute path, `head` to the candidate
commit and `base` to the target revision. Fetch both histories. Capture
the report even on refusal and propagate the checker's exit code.

```sh
export DRIFT_FLOW_STORE=off
unset DRIFT_OWNERS DRIFT_PACKS DRIFT_GRAMMARS DRIFT_RESOURCES
result=0
"$checker" check --commit "$head" --base "$base" --format sarif >drift-check.sarif || result=$?
exit "$result"
```

## drift's own repository

The [root policy](../.drift/flow.toml) covers project-wide operations.
The [engine](../engine/.drift/flow.toml) and [Linux](../linux/.drift/flow.toml)
policies each see their own Cargo manifest. Root hooks cover only the
first policy. The [repository workflow](../.github/workflows/drift-check.yml)
checks all three using a released checker selected by each seal.

A read-only `pull_request` job reports on the proposed head. Its workflow
can change in the pull request. After [gate suites](../.github/workflows/gate-suites.yml)
exercise the candidate code, a separate `workflow_run` job from main
checks that head independently. Both policy jobs pin the action by
commit and consume no artifacts from the proposed build. Verify required
checks in **Settings > Rules** or run
`gh api repos/brettbergin/drift/rules/branches/main`.

The initial review in [#212](https://github.com/brettbergin/drift/issues/212)
excluded deliberately invalid fixtures and retained specific subprocess
exceptions for SSH identities, Git benchmarks, GTK status and launcher
operations and updater restart. Revisit those [exceptions](../.drift/accepted.toml)
at renewal. Verify the committed change in a clean checkout with
`drift check PATH --commit HEAD --base BASE --require-seal` for each
affected root. Only owners sign.
