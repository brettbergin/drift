# Enforcement design and review criteria

Use these criteria when changing the [engine](PLAN.md#6-policy-boundary)
or adding a client. They describe the target behavior. For current
decisions and limitations, see [what blocks](gate.md#what-blocks)
and [conformance](conformance.md).

## Make decisions reproducible

| Stage | Inputs | Result and invariant |
|---|---|---|
| Select the revision | Trusted base, staged tree or candidate commit, pinned checker and pack digest | Identify exactly what is checked. Isolate staged source and report [fallback policy reads](gate.md#usage). |
| Resolve policy | Versioned repository files, trusted owners and approvals | An effective rule per path, including new paths. Report its origin and authority. |
| Collect evidence | Parsed code, bindings, effects and local dependency information | Stable evidence locations, confidence and limitations. A possible call path alone cannot prove a violation. |
| Compare | Effective rules, baseline, changed files and current findings | Classify new implementation exceptions and whole-file secure coding debt independently. |
| Explain | Rule, evidence, change and known example | A reproducible decision and actionable correction for people and tools. Keep operational failures explicit. |

Use deterministic ordering for machine results and stable identifiers
for the policy, checker, packs, revision and findings. Exclude timestamps,
temporary paths and model output from decisions. Run the same fixtures in
two clean offline workspaces. Fetch any pinned checker during CI setup,
before evaluating the code.

## Test the boundary of a rule

| Area | Regression cases to include |
| --- | --- |
| [Implementation policy](capabilities.md) | Repeat an accepted operation, add it in a new file, move or copy a file and freeze an existing caller. Verify the baseline stays unchanged. |
| [Validation](assertions.md#validate-every-write) | Compare an untouched violation with an unrelated edit in the same file. Include a discarded validator result, a safe value and a shadowed function. |
| [Scope](capabilities.md#which-rule-applies-to-a-file) | Add a new path under overlapping roots, weaken a parent, introduce a tie and remove all evidence. Preserve the difference between policy and inference. |
| [Authority](gate.md#review-authority-for-a-capability) | Use disposable identities to test rotation, revocation, duplicate signatures, self-approval and attempts to combine changes that require separate review. |
| [Coverage](conformance.md) | Run positive and negative controls, aliases and unresolved inputs in each language. Test both members of a paired language group. Publish results by capability. |
| [Failure handling](gate.md#exit-status) | Include corrupt rules, unreadable files, truncated scans, missing dependencies and partial staging. Keep errors distinct from clean results. |

Introduce schema changes explicitly. Include a migration, reviewable
diff and rollback procedure. Leave changes to sealed policy to the owners.

## Keep clients within the same permissions

- Compare [CLI, generated guidance, MCP and hook evidence](agent.md)
  for the same workspace and revision. Preserve hand-written instructions
  and invalidate stale results. Include an edit outside hook coverage.
- Test [team restrictions](agent.md#team-permissions-and-personal-profiles)
  through every interface. Recheck scope and revision before acting.
  Request approval for destructive operations, external access and
  exception requests. Preserve the separate owner decision on exceptions.
- Exercise [desktop modes](chat.md#compatibility-and-verification) on
  both platforms with scripted streams, cancellation, credential
  revocation and unavailable services. Keep credentials out of logs and
  model context. Verify the gate still runs offline.
- Check [repair limits](agent.md#bounded-repair) with repeated proposals,
  a changed base and an unresolved refusal. Show remaining work and
  preserve recoverable local edits.
