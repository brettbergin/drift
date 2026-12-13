# Product strategy

drift helps small engineering teams keep a shared design as people and
coding agents change their code. The first test of success is a team
that prevents a real regression, understands the reason and completes
the change the approved way, using the editor of its choice.

The [roadmap](roadmap.md) sets the order of delivery. The
[enforcement design](enforcement-architecture.md) describes the target.
For commands available in the current build, see the [gate](gate.md)
and the [command reference](commands.md).

## The first team's week

On Monday a team opens a repository where most HTTP calls go through
one client. Three older files call the network directly. The team
captures the existing state, reviews the proposed standard and checks
the baseline into Git. It can keep shipping with those three files.

On Tuesday a coding agent tries a direct call in a fourth file. drift
shows the rule, the relevant code and a working use of the client. The
agent can try a correction. The same local check evaluates each attempt
and the final pull request, even when the model is unavailable.

On Wednesday the team edits an old file with a confirmed secure coding
violation. The edit is unrelated to the violation. The team must still
fix the violation before the file passes. An untouched file with old
findings does not prevent adoption. This distinction is intentional.

## Product commitments

1. **Prevent.** Keep exceptions to implementation standards from spreading.
   Apply file-wide remediation for confirmed secure coding violations.
2. **Guide.** Give a person or an agent a location, a clear reason and a
   sanctioned example before they repeat the problem. Show what remains
   unknown.
3. **Standardize.** Help owners pick a shared approach, record decisions
   and reduce exceptions over time. Keep discovery available as the way
   to understand the current code.
4. **Stay independent.** A clean checkout with the pinned tools and packs
   must support local enforcement offline. A team can stay in its current
   editor, use CI, or choose drift's Mac and Linux editors. Both native
   editors are first-class products.

A model may propose a change and explain a check. The model has no role
in deciding policy, finding evidence for a blocking verdict or granting
an exception. Policy files and owner approvals travel with the project.

## How to judge progress

| Decision | Evidence to collect | What would change the plan |
|---|---|---|
| Enable a rule by default | Independently labeled changes, false blocks, missed violations, unknowns and a reproduction for each disagreement | Keep an unreliable detection advisory while improving the evidence |
| Recommend a workflow | Time from a clean install to the first correct refusal and correction, and help required at each step | Fix the largest source of setup friction before adding new steps |
| Expand an agent integration | Corrections accepted by the gate, retries, cancellations and escalations on the same tasks | Stop automatic retries on repetitive or ineffective edits |
| Keep the editor competitive | Save and undo fidelity, successful daily workflows and the [existing latency budgets](PLAN.md#8-performance-budgets) on both platforms | Fix data integrity failures before adding features |
| Expand distribution | Five independent teams over 30 days, weekly use, reasons for disabling checks and the burden of maintaining rules | Revisit the workflow if teams need constant intervention |

Collect results from fixtures and voluntary local reports. Record tool
versions, hardware and sample sizes. Keep source and credentials local.
These are proposed measurements. [The existing evaluation](capabilities-proof.md)
records the narrower evidence available today.

## Distribution and community

Keep the implementation visible and accept community contributions.
Personal and internal business use, including CI on a commercial product,
are free under the [license](../LICENSE). Resale, commercial embedding and offering drift as a paid
hosted service require a separate agreement. Describe this model as
source-available. Third-party software retains its own terms.

The first adoption path is a repository and a local checker. Central
policy hosting, a subscription for model usage and a required drift
account are outside this plan. Research about shared policies is a
question for pilot teams, not a commitment to build a hosted control plane.
