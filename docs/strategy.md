# Product strategy

drift helps small engineering teams keep a shared design as people and
coding agents change their code. The first test of success is a team
that prevents a real regression, understands the reason and completes
the change the approved way, using the editor of its choice.

The [roadmap](roadmap.md) sets the order of delivery. The
[enforcement design](enforcement-architecture.md) describes the target.
For commands available in the current build, see the [gate](gate.md)
and the [command reference](commands.md).

## Adoption priorities

A team should be able to introduce one standard without first rewriting
the repository. Consider a project with an HTTP helper and three older
files that bypass it. The team can accept those files while preventing
a fourth from bypassing the helper. The [choice of baseline](capabilities.md#definition-choosing-the-way)
determines the scope of that exception.

A confirmed validation failure creates a different risk. Teams can
require remediation [when a file is touched](gate.md#whole-file-validation-on-edit)
without blocking on every untouched file. Both policies should give
the next person or agent a reason, a location and a working example.

Support teams using their own editor, CI or either native desktop.
Keep the [checker](standalone.md) usable offline without a drift account
or a model. [Shared policy research](policy-research.md) tests demand
for cross-repository tools. Hosting is outside this plan. See the
[license summary](../README.md#license) for distribution terms.

## How to judge progress

| Decision | Evidence to collect | What would change the plan |
|---|---|---|
| Enable a rule by default | Independently labeled changes, false blocks, missed violations, unknowns and a reproduction for each disagreement | Keep an unreliable detection advisory while improving the evidence |
| Recommend a workflow | Time from a clean install to the first correct refusal and correction, and help required at each step | Fix the largest source of setup friction before adding new steps |
| Expand an agent integration | Corrections accepted by the gate, retries, cancellations and escalations on the same tasks | Stop automatic retries on repetitive or ineffective edits |
| Keep the editor competitive | Save and undo fidelity, successful daily workflows and the [existing latency budgets](PLAN.md#8-performance-budgets) on both platforms | Fix data integrity failures before adding features |
| Expand distribution | [Pilot](pilot.md) retention, reasons for disabling checks and the burden of maintaining rules | Revisit the workflow if teams need constant intervention |

Collect results from fixtures and voluntary local reports. Record tool
versions, hardware and sample sizes. Keep source and credentials local.
Distinguish [observed results](README.md#evaluate-the-results) from
proposed measurements.
