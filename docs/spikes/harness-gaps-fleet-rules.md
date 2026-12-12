# drift harness-gaps fleet: rules every agent follows

You are one agent of a fleet closing the gaps found by an audit of drift
(repo brettbergin/drift). The full audit text is docs/spikes/harness-gaps-audit.txt: read
your finding there in full, and the "Suggested order of work" section. Read
AGENTS.md, docs/capabilities.md, docs/assertions.md and the parts of
docs/gate.md and docs/flow.md that bear on your gap before changing code.

## The goal and the hard rules (from the owner, Bergs)

- drift is a deterministic harness that stops agents adding a second way of
  doing a common thing. NO AI in drift: no model calls anywhere.
- Only runtime-table lookups and human declarations (the sanctioned function,
  claims, the lock file, sealed .drift files) may BLOCK. Inference (drift's
  static reasoning about library internals, guesses) may only SUGGEST / report.
- No hardcoded library-name lists ("hardcoded greps") as the mechanism.
- Do not fit fixes to any one repository (not GitLab, not the e2e fixture).
  The bar is zero false blocks on real apps (flask, Django, Mastodon, GitLab,
  juice-shop, NestJS, cli/cli, Gitea, ripgrep, Lemmy). Anything stricter than
  today must be something an owner can open under seal (accepted.toml, a
  sealed setting), and existing code at adoption must not start blocking
  untouched commits: new strictness applies to what a commit ADDS, or is
  opt-in via sealed .drift settings that `gate init` writes for new adopters.
- Old sealed .drift folders must keep working (note: flow.toml uses
  deny_unknown_fields, so an old drift refuses new keys; that is accepted).

## Working rules

- Work ONLY in your worktree (given in your task; on the Mac, a git worktree you are told). Do not touch
  /home/user/drift or other worktrees. Do not push, do not open PRs, do not
  use the network beyond cargo. Commit on your worktree's branch with clear
  messages; several commits are fine. Do NOT bump the version in
  engine/Cargo.toml and do not edit Casks/.
- Always: export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
  CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2. The worktree has build/grammars
  and a warmed engine/target. Other agents build at the same time on a
  4-core box: run only the tests of crates you touched
  (cargo test -p drift-flow, -p drift-gate ...), not the whole workspace,
  until your final check.
- Tests first (AGENTS.md): write the contract test, watch it fail, then
  implement. Never change an expectation just to get green; if an existing
  expectation must change because behaviour is deliberately stricter, say so
  in your report.
- Final check before you report: in engine/, `cargo fmt --check`,
  `cargo clippy -p <crates you touched> --all-targets -- -D warnings -A clippy::large_enum_variant`,
  `cargo test -p drift-flow -p drift-gate` (plus other touched crates), and
  `Scripts/gate-e2e.sh` against a release build
  (cd engine && cargo build --release -p drift-gate; needs ssh-keygen, which
  is installed). shellcheck any script you add or change.
- Swift cannot be built here. Do not edit Sources/ or Tests/ (Swift) unless
  unavoidable. If you add an engine COMMAND (kernel command id), it must also
  go in the hand-written mirror enum in Sources/DriftCore/EngineSession.swift
  (sorted by name) and docs/commands.md: prefer not adding commands. If any
  engine output that Swift tests read changes (flow.* JSON shapes, labels),
  list it in your report.
- The Linux shell (linux/) reads engine output too: if you change JSON
  shapes or text it shows, grep linux/ and fix it; say so in the report.
- Docs are plain ASCII, conclusion first. Update docs/gate.md,
  docs/capabilities.md, docs/flow.md, docs/assertions.md where your change
  alters what they say (including "What it does not keep out" / "What gets
  round it" / "does not do yet" sections).
- Must-refuse suite: a sibling agent is writing Scripts/gate-refuse.sh (the
  audit's evasions as real commits that must be refused). You do NOT edit
  that file. Prove your fix with Rust tests (unit + integration in the
  crate's tests/), and ALSO reproduce the audit's attempts for your finding
  by hand against a release drift-check in a scratch repo (reuse the setup in
  Scripts/gate-e2e.sh) and report refused/let-through for each.
- Do not spawn sub-agents.

## Your final report (your last message; it is all the integrator sees)

1. What you changed (files, the rule in one paragraph, any new .drift keys,
   CLI flags, JSON fields, exit codes).
2. Each audit attempt for your finding: refused or still let through, why.
3. False-block risk: what real code could now block that should not, and how
   an owner opens it.
4. Tests added, and the exact final-check results (counts, failures).
5. Anything Swift/Linux shells must change. Anything you left undone.
6. Branch name and commit hashes.
