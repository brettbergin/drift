# Delivery roadmap

Resolve open P0 and P1 issues before feature work. A new blocker takes
priority at any stage. P2 and P3 fixes can proceed alongside milestones.
Use [GitHub milestones](https://github.com/brettbergin/drift/milestones)
for current status, issue descriptions and acceptance criteria. This
plan records sequencing and dependencies, including completed work.

## Milestone outcomes

| Stage | Evidence to close the milestone |
| --- | --- |
| [00 - Blockers](https://github.com/brettbergin/drift/milestone/1) | Ship file identity, metadata, replacement, Go module and CI fixes with license terms. Exercise the updater and check that no P0 or P1 remains open. |
| [01 - Enforcement](https://github.com/brettbergin/drift/milestone/2) | Reproduce decisions offline, verify authority in disposable repositories, measure [false blocks and misses](gate-sample.md) and publish [coverage](conformance.md) across ten language groups. |
| [02 - Agent integrations](https://github.com/brettbergin/drift/milestone/3) | A scripted [agent](agent.md) finds an approved example, corrects a refused change and passes the same gate, or stops safely at its retry limit. |
| [03 - Native assistance](https://github.com/brettbergin/drift/milestone/4) | Exercise [all four modes](chat.md#compatibility-and-verification) on both desktops and record provider limitations. |
| [04 - Editor maturity](https://github.com/brettbergin/drift/milestone/5) | Reproduce #229 and #243 on the latest build. Verify [daily workflows and file safety](editor-validation.md) and [latency budgets](PLAN.md#8-performance-budgets) on both platforms. |
| [05 - Distribution](https://github.com/brettbergin/drift/milestone/6) | Prove [standalone adoption](adoption.md) from an existing editor and CI, then evaluate the [team pilot](pilot.md). |
| 06 - [Agent-assisted rules](rule-assistant.md) | Scan locally, review a proposal and simulate the impact before approval. Test guidance and repair on both desktops (#445-449). |
| [Workspace integrity](https://github.com/brettbergin/drift/milestone/9) | Exercise [ownership contracts](workspaces.md#ownership-contracts) in the shared and native tests, including approved Git writes, Agent scope, navigation and final close (#467-474). |
| [Agent and enforcement maturity](https://github.com/brettbergin/drift/milestone/10) | Validate credentials, policy signatures, draft recovery, progress, provider errors, rule discovery and unobtrusive checks (#212, #436-440, #475-484). |
| [Reliability and accessible editing](https://github.com/brettbergin/drift/milestone/11) | Verify file safety, recovery, checks, Agent review, accessibility and chat continuity in the [release scenarios](#reliability-and-accessible-editing). |
| [Product maturity and adoption](https://github.com/brettbergin/drift/milestone/12) | Try the installed checker, verify Agent under load and gather independent evidence of adoption. |

## Product maturity and adoption

1. Keep the name and document [installation identity](standalone.md#identify-the-tool) and coexistence (#214, #521).
2. Run [the trial](../README.md#try-the-checker) and preview a project rule (#522, #523). In Git, `--start` uses the index, just like adoption. Review proposed places and existing exceptions. No hook or rule is installed by the preview.
3. Exercise [scoped search and multi-file review](chat.md#agent-in-a-workspace), including repeated failed repairs (#524-526).
4. Run `make maturity-check` on a Mac (#527). It uses a loopback fixture with over 1,100 files, interruption and recovery, 1,000 edit cycles with ten reopen checks, accessibility contracts and private study fixtures. Run both full desktop and updater checks for release. Report trial time separately from installation and user setup. Use [manual checks](editor-validation.md) for real assistive technology and provider behavior.
5. Use [private intake](pilot.md#private-intake) for the five-team study (#528). Keep #220 open until real follow-up and an anonymous decision record.
6. Compare evidence across [four workflows](pilot.md#interviews) (#529). Decide on #221 only after interviews.

## Reliability and accessible editing

Use the 0.1.105 assessment to check these failure cases before release.

- **File review** (#503, #504, #513, #514). Change a file between review
  and confirmation, including an untracked binary. Git Discard and
  language-server refactors must preserve the new bytes.
- **Recovery** (#487, #488, #497, #505). Test external saves in place,
  metadata copy failures, Replace undo with a dirty tab and failed
  Linux draft or session writes.
- **Checks** (#491, #492, #494, #506-508). Verify [all three policy
  results](gate.md#drifts-own-repository) on a PR. Try skipped Make
  recipes, ambiguous examples and incomplete scans.
- **Agent** (#489, #493, #500-502, #515, #516). Review distant hunks,
  line endings and scoped listings. Undo a move with its tab open
  and recover an interrupted checkpoint before starting another task.
- **Mac accessibility** (#509-512). Read, select and replace in a split
  view. Navigate the tree and select, drag and close files with 40 tabs.
- **Chat** (#490, #495, #496, #498, #499). Switch sessions with a
  draft, restore an archived chat, find accented terms and preview
  the next request after a partial reply.

## Direct prerequisites

Start work when the milestone is active and its prerequisites are
resolved. The numbers below refer to [issues](https://github.com/brettbergin/drift/issues).
Each row groups issues with the same prerequisites. The owner closed
#213 without changing branch protection.

| Issues | Requires |
| --- | --- |
| [#211](https://github.com/brettbergin/drift/issues/211), [#282](https://github.com/brettbergin/drift/issues/282), [#284](https://github.com/brettbergin/drift/issues/284) | #281 |
| [#212](https://github.com/brettbergin/drift/issues/212) | #210 |
| [#213](https://github.com/brettbergin/drift/issues/213) | #212 |
| [#219](https://github.com/brettbergin/drift/issues/219) | #284 |
| [#281](https://github.com/brettbergin/drift/issues/281) | #120, #210, #215, #228, #230, #250, #279 |
| [#283](https://github.com/brettbergin/drift/issues/283) | #282 |
| [#285](https://github.com/brettbergin/drift/issues/285) | #284, #282 |
| [#286](https://github.com/brettbergin/drift/issues/286) | #285 |
| [#287](https://github.com/brettbergin/drift/issues/287), [#289](https://github.com/brettbergin/drift/issues/289), [#290](https://github.com/brettbergin/drift/issues/290), [#291](https://github.com/brettbergin/drift/issues/291), [#292](https://github.com/brettbergin/drift/issues/292), [#294](https://github.com/brettbergin/drift/issues/294), [#295](https://github.com/brettbergin/drift/issues/295), [#296](https://github.com/brettbergin/drift/issues/296) | #286 |
| [#288](https://github.com/brettbergin/drift/issues/288) | #286, #247, #248 |
| [#293](https://github.com/brettbergin/drift/issues/293) | #286, #119 |
| [#297](https://github.com/brettbergin/drift/issues/297) | #283, #286 |
| [#298](https://github.com/brettbergin/drift/issues/298), [#299](https://github.com/brettbergin/drift/issues/299) | #297 |
| [#300](https://github.com/brettbergin/drift/issues/300) | #283 |
| [#301](https://github.com/brettbergin/drift/issues/301), [#303](https://github.com/brettbergin/drift/issues/303) | #297, #300 |
| [#302](https://github.com/brettbergin/drift/issues/302) | #301 |
| [#304](https://github.com/brettbergin/drift/issues/304), [#305](https://github.com/brettbergin/drift/issues/305), [#306](https://github.com/brettbergin/drift/issues/306), [#307](https://github.com/brettbergin/drift/issues/307) | #303 |
| [#308](https://github.com/brettbergin/drift/issues/308) | #307 |
| [#309](https://github.com/brettbergin/drift/issues/309) | #307, #300 |
| [#310](https://github.com/brettbergin/drift/issues/310) | #309, #308, #302 |
| [#311](https://github.com/brettbergin/drift/issues/311) | #310, #304, #305, #306 |
| [#312](https://github.com/brettbergin/drift/issues/312) | #229, #234, #236, #237, #243, #246, #251, #254, #255, #256, #258 |
| [#217](https://github.com/brettbergin/drift/issues/217) | #216, #210 |
| [#218](https://github.com/brettbergin/drift/issues/218) | #302 |
| [#220](https://github.com/brettbergin/drift/issues/220) | #313 |
| [#221](https://github.com/brettbergin/drift/issues/221) | #220 |
| [#313](https://github.com/brettbergin/drift/issues/313) | #216, #217, #219 |

Reproduce defects in disposable fixtures and retain regression tests.
Record results on the pull request and close work against the merged
revision. Review [failed controls](enforcement-architecture.md) at each
milestone and verify both shells and updaters [before release](releasing.md#each-release).
