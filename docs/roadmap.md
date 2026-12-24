# Delivery roadmap

Resolve every open P0 and P1 before starting new features. Then develop
enforcement, agent integrations, native chat, editor maturity and
distribution in that order. P2 and P3 fixes can run alongside those
milestones. A new P0 or P1 takes precedence.

The [product strategy](strategy.md) explains why. The [architecture
design](enforcement-architecture.md) defines policy and agent behavior.
[GitHub milestones](https://github.com/brettbergin/drift/milestones)
are the live record of status and acceptance criteria. The lists below
are a delivery plan, including work already completed along the way.
Numbers express sequence, not release dates.

## Reliability and accessible editing

[Milestone 11](https://github.com/brettbergin/drift/milestone/11) follows
the technical and usability assessment of 0.1.105. Each phase has a
failure case to check before release.

1. **Protect files during review** (#503, #504, #513, #514). Change a
   file between review and confirmation, including an untracked binary.
   Discard and language-server refactors must leave the new bytes intact.
2. **Preserve recovery state** (#487, #488, #497, #505). Exercise an
   in-place external save, metadata copy failure, a dirty tab during
   Replace undo and a failed Linux draft or session write.
3. **Make checks trustworthy** (#491, #492, #494, #506, #507, #508).
   Inspect the policy job's three folder results on a live PR. Exercise
   skipped Make recipes, ambiguous rule examples and incomplete scans.
4. **Make Agent review and recovery reliable** (#489, #493, #500, #501,
   #502, #515, #516). Review distant hunks, line endings and scoped
   listings. Undo a move with the original tab open and recover an
   interrupted checkpoint before starting another task.
5. **Make the Mac editor navigable** (#509, #510, #511, #512). Read,
   select and replace text in a split view, navigate the file tree,
   and select, drag and close documents with forty tabs open.
6. **Protect chat continuity** (#490, #495, #496, #498, #499). Switch
   sessions with a draft, restore an archived conversation, find accented
   terms and check what the next request contains after a partial reply.

## Agent and Enforcement Maturity

[Milestone 10](https://github.com/brettbergin/drift/milestone/10) covers
how people set up Agent, follow its work and teach Flow a rule.

1. Filter credential paths, use the Mac Keychain directly and sign the
   three project policies (#437, #438, #212). The owner closed #213
   without changing branch protection.
2. Preserve drafts, refresh Git and saved files, and distinguish provider
   errors from truncated replies (#475, #476, #477, #479, #439, #440).
3. Report actual Agent activity while a model generates changes (#478).
4. Give the conversation more room in the editor sidebar (#481, #484).
5. Start Flow rules from examples, explain empty scans and document
   Claude Code hook boundaries (#480, #483, #436).
6. Keep background checks out of the foreground (#482).

## Workspace integrity

[Milestone 9](https://github.com/brettbergin/drift/milestone/9) covers
the file identity shared by the engine and both desktop clients.

1. Bind Git changes to reviewed content and contain bulk writes (#467, #468).
2. Reconcile Agent results and scope attachments to the open folder (#469, #470).
3. Convert validated workspace and checkout paths explicitly (#471).
4. Keep the original owner during navigation and Git refresh (#472).
5. Release shared workspaces on final close (#473).
6. Run ownership regressions in the shared and native gates (#474).

See [workspace contracts](workspaces.md#ownership-contracts).

## 06 - Agent-assisted rules

[Project Rules](rule-assistant.md) brings the following work together on
both desktops. The model may recommend a choice. Deterministic checks
and human approval govern every change to enforcement.

| Issue | Outcome |
| --- | --- |
| [#445](https://github.com/brettbergin/drift/issues/445) | Project Rules sidebar, scope, inheritance, history and management |
| [#446](https://github.com/brettbergin/drift/issues/446) | Evidence from a local scan with optional provider comparison |
| [#447](https://github.com/brettbergin/drift/issues/447) | Structured, reviewed proposals from a natural-language goal |
| [#448](https://github.com/brettbergin/drift/issues/448) | Simulate impact and compare against the working folder |
| [#449](https://github.com/brettbergin/drift/issues/449) | Agent guidance, approved alternatives and checked repairs |

## How to use the plan

- Start a feature when its milestone is active and its dependencies
  are resolved. Dependencies in the tables name the direct prerequisites.
- Reproduce defects in disposable fixtures before changing the code.
  Keep regression tests and record the result on the pull request.
- For each release check both shells, the updater and the signed artifacts.
  Close work against evidence from the merged revision.
- Review missing language coverage and failed controls at each milestone.
  A test of a parser alone is insufficient to declare a rule supported.

## [00 - Resolve P0 and P1 issues](https://github.com/brettbergin/drift/milestone/1)

The initial seven blockers cover file identity, preservation of user
metadata, replacement selection, Go modules, CI examples and licensing.
Exit when the release contains the fixes and terms, the update path has
been exercised, and no P0 or P1 remains open.

| Issue | Deliverable | Depends on |
|---|---|---|
| [#120](https://github.com/brettbergin/drift/issues/120) | Start gopls at the nearest go.mod when the folder root has none | - |
| [#210](https://github.com/brettbergin/drift/issues/210) | Update GitHub Actions examples to honor the release pinned in the seal | - |
| [#215](https://github.com/brettbergin/drift/issues/215) | Choose and publish license terms for the engine, CLI and desktop apps | - |
| [#228](https://github.com/brettbergin/drift/issues/228) | Saving or replacing a file drops its macOS extended attributes | - |
| [#230](https://github.com/brettbergin/drift/issues/230) | Replace and undo lose track of open documents reached via a symlink | - |
| [#250](https://github.com/brettbergin/drift/issues/250) | Replace preview lists a file twice through a symlink and can change an excluded target | - |
| [#279](https://github.com/brettbergin/drift/issues/279) | Find and Replace skips the next match when the replacement contains CRLF | - |

## [01 - Deterministic enforcement](https://github.com/brettbergin/drift/milestone/2)

Start with the file baseline and evidence model. Run the same rules
offline in the editor, at commit time and in CI. Confirm the authority
model in throwaway repositories before applying any owner-approved
changes to drift itself. Exit with reproducible outcomes, measured
false blocks and misses, and a public matrix for all ten language groups.

| Issue | Deliverable | Depends on |
|---|---|---|
| [#119](https://github.com/brettbergin/drift/issues/119) | Add Ruby sources and sinks to Flow | - |
| [#211](https://github.com/brettbergin/drift/issues/211) | Let teams prevent new callers of a legacy helper when choosing a standard | #281 |
| [#212](https://github.com/brettbergin/drift/issues/212) | Review and sign the policies in drift's root, engine and linux directories | #210 |
| [#213](https://github.com/brettbergin/drift/issues/213) | Require drift-check and gate-suites on main without breaking release automation | #212 |
| [#219](https://github.com/brettbergin/drift/issues/219) | Measure false blocks, missed violations and gate latency on realistic changes | #284 |
| [#247](https://github.com/brettbergin/drift/issues/247) | Python capability census counts a comprehension variable as the built-in print function | - |
| [#248](https://github.com/brettbergin/drift/issues/248) | Python census reports sure standard output for in-memory print and promptless input | - |
| [#281](https://github.com/brettbergin/drift/issues/281) | Baseline existing implementations by capability and file at adoption | #120, #210, #215, #228, #230, #250, #279 |
| [#282](https://github.com/brettbergin/drift/issues/282) | Resolve organization, repository, module and directory rules from local files | #281 |
| [#283](https://github.com/brettbergin/drift/issues/283) | Enforce per-policy delegation, approval counts and separation of changes | #282 |
| [#284](https://github.com/brettbergin/drift/issues/284) | Give every enforcement decision reproducible evidence and a confidence level | #281 |
| [#285](https://github.com/brettbergin/drift/issues/285) | Require remediation of confirmed secure coding findings across a modified file | #284, #282 |
| [#286](https://github.com/brettbergin/drift/issues/286) | Publish a common language conformance suite and coverage matrix | #285 |
| [#287](https://github.com/brettbergin/drift/issues/287) | Prove the enforcement baseline for TypeScript and JavaScript | #286 |
| [#288](https://github.com/brettbergin/drift/issues/288) | Prove the enforcement baseline for Python | #286, #247, #248 |
| [#289](https://github.com/brettbergin/drift/issues/289) | Prove the enforcement baseline for Go | #286 |
| [#290](https://github.com/brettbergin/drift/issues/290) | Prove the enforcement baseline for Rust | #286 |
| [#291](https://github.com/brettbergin/drift/issues/291) | Prove the enforcement baseline for Java and Kotlin | #286 |
| [#292](https://github.com/brettbergin/drift/issues/292) | Prove the enforcement baseline for C# and .NET | #286 |
| [#293](https://github.com/brettbergin/drift/issues/293) | Prove the enforcement baseline for Ruby | #286, #119 |
| [#294](https://github.com/brettbergin/drift/issues/294) | Prove the enforcement baseline for PHP | #286 |
| [#295](https://github.com/brettbergin/drift/issues/295) | Prove the enforcement baseline for Swift | #286 |
| [#296](https://github.com/brettbergin/drift/issues/296) | Prove the enforcement baseline for C and C++ | #286 |

## [02 - Agent integrations](https://github.com/brettbergin/drift/milestone/3)

Use a shared read-only rule interface. Exit when a scripted agent can
discover a sanctioned example, be refused, correct its change and pass
the same gate, or stop safely at its retry limit.

| Issue | Deliverable | Depends on |
|---|---|---|
| [#297](https://github.com/brettbergin/drift/issues/297) | Expose one read-only policy and evidence interface to agent tools | #283, #286 |
| [#298](https://github.com/brettbergin/drift/issues/298) | Generate and refresh AGENTS.md and CLAUDE.md from local policy | #297 |
| [#299](https://github.com/brettbergin/drift/issues/299) | Serve local rule explanations and approved examples over MCP | #297 |
| [#300](https://github.com/brettbergin/drift/issues/300) | Enforce team permission ceilings and configurable agent profiles | #283 |
| [#301](https://github.com/brettbergin/drift/issues/301) | Connect agent edit hooks to the same local gate used by CI | #297, #300 |
| [#302](https://github.com/brettbergin/drift/issues/302) | Bound agent repair attempts and escalate unresolved violations | #301 |

## [03 - Native AI assistance](https://github.com/brettbergin/drift/milestone/4)

Build on the agent permissions and evidence interface. Exit with four
modes on both platforms and an explicit compatibility and test record for
Copilot, Anthropic and OpenAI. Report unavailable provider capabilities.

| Issue | Deliverable | Depends on |
|---|---|---|
| [#303](https://github.com/brettbergin/drift/issues/303) | Define a provider interface for native chat on macOS and Linux | #297, #300 |
| [#304](https://github.com/brettbergin/drift/issues/304) | Connect native chat to GitHub Copilot | #303 |
| [#305](https://github.com/brettbergin/drift/issues/305) | Connect native chat to Anthropic | #303 |
| [#306](https://github.com/brettbergin/drift/issues/306) | Connect native chat to OpenAI | #303 |
| [#307](https://github.com/brettbergin/drift/issues/307) | Build a native Ask panel with scoped context and file references | #303 |
| [#308](https://github.com/brettbergin/drift/issues/308) | Create reviewable implementation plans grounded in repository rules | #307 |
| [#309](https://github.com/brettbergin/drift/issues/309) | Review and apply multi-file AI edits without overwriting user changes | #307, #300 |
| [#310](https://github.com/brettbergin/drift/issues/310) | Run cancellable agent tasks under the active repository permissions | #309, #308, #302 |
| [#311](https://github.com/brettbergin/drift/issues/311) | Exercise Ask, Edit, Agent and Plan across the provider and platform matrix | #310, #304, #305, #306 |

## [04 - Editor maturity](https://github.com/brettbergin/drift/milestone/5)

Keep the native editors dependable independent of model availability.
Reproduce #229 and #243 against the latest build before adding more fixes.
Exit when repeatable daily workflows, data integrity checks and the
performance budgets pass on both platforms.

| Issue | Deliverable | Depends on |
|---|---|---|
| [#118](https://github.com/brettbergin/drift/issues/118) | When Did This Path Come In? says "not yet committed" for committed paths | - |
| [#229](https://github.com/brettbergin/drift/issues/229) | Save and Replace in Files fail on valid 250-character basenames | - |
| [#234](https://github.com/brettbergin/drift/issues/234) | Replace All reports success while the document is still loading and read-only | - |
| [#236](https://github.com/brettbergin/drift/issues/236) | Quick Open misses exact Unicode filenames and matches bytes from unrelated characters | - |
| [#237](https://github.com/brettbergin/drift/issues/237) | Whole-word search treats Unicode punctuation as part of a word | - |
| [#243](https://github.com/brettbergin/drift/issues/243) | Four macOS UI tests depend on which editor font is installed | - |
| [#244](https://github.com/brettbergin/drift/issues/244) | Launcher path assertion fails for equivalent /tmp and /private/tmp checkout paths | - |
| [#246](https://github.com/brettbergin/drift/issues/246) | Tree rename reports success when both hard-link names remain in place | - |
| [#251](https://github.com/brettbergin/drift/issues/251) | Replacing text with itself dirties clean documents and rewrites identical files | - |
| [#252](https://github.com/brettbergin/drift/issues/252) | Search reports undisplayed results when the match count equals the limit exactly | - |
| [#254](https://github.com/brettbergin/drift/issues/254) | Workspace search time grows quadratically with repeated matches on one long line | - |
| [#255](https://github.com/brettbergin/drift/issues/255) | Make hard-link behavior explicit before saving or replacing a multiply linked file | - |
| [#256](https://github.com/brettbergin/drift/issues/256) | Linux update manifest accepts malformed versions as newer releases | - |
| [#257](https://github.com/brettbergin/drift/issues/257) | Workspace labels still collide when roots share both folder and parent names | - |
| [#258](https://github.com/brettbergin/drift/issues/258) | Linux search leaves the file row included when every individual match is excluded | - |
| [#260](https://github.com/brettbergin/drift/issues/260) | Clear Swift 6.4 source diagnostics and restore warning-clean test compilation | - |
| [#262](https://github.com/brettbergin/drift/issues/262) | Standardize describes an arbitrary tied call as the one used "mostly" | - |
| [#312](https://github.com/brettbergin/drift/issues/312) | Exercise file safety and editor responsiveness on both desktop shells | #229, #234, #236, #237, #243, #246, #251, #254, #255, #256, #258 |

## [05 - Distribution and adoption](https://github.com/brettbergin/drift/milestone/6)

Prove that a team can reach its first useful decision with a standalone
checker. Evaluate the experience over 30 days with five teams. Research
into cross-repository workflows does not change the local policy model.

| Issue | Deliverable | Depends on |
|---|---|---|
| [#214](https://github.com/brettbergin/drift/issues/214) | Decide how to distinguish drift from the other Drift CLI before wider distribution | - |
| [#216](https://github.com/brettbergin/drift/issues/216) | Make drift-check installable without the desktop app on macOS and Linux | - |
| [#217](https://github.com/brettbergin/drift/issues/217) | Lead the README and repository description with a working CLI and CI example | #216, #210 |
| [#218](https://github.com/brettbergin/drift/issues/218) | Show a coding agent introducing and correcting an architecture violation | #302 |
| [#220](https://github.com/brettbergin/drift/issues/220) | Run a 30-day adoption pilot with five independent engineering teams | #313 |
| [#221](https://github.com/brettbergin/drift/issues/221) | Find out which cross-repository policy workflows teams would adopt and pay for | #220 |
| [#313](https://github.com/brettbergin/drift/issues/313) | Prove a new team can adopt the gate from an existing editor and CI | #216, #217, #219 |
