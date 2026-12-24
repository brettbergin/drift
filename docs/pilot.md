# Five-team adoption pilot

[Tracking issue](https://github.com/brettbergin/drift/issues/220).
This is a study plan. No participant results are asserted.

## Enrollment

Recruit five independent engineering teams already using coding agents
in existing repositories. Ask a maintainer and an active contributor
from each team whether they want to participate for 30 days. Explain
the time commitment, local records and publication of anonymous counts.
Record consent and a review date privately. A team may leave at any
time. Do not replace a team that drops out after enrolling.

Ask each team for one architecture problem it has encountered recently
and an example of a change it would value catching. Agree on the one
rule to try and what the team considers a correct refusal before looking
at results. Exclude toy repositories and the drift project itself.

## Day 1

Follow [the installation and trial](../README.md#try-the-checker) in the team's normal
editor. Time the first independently judged useful result and first
working CI check separately. Keep an advisory job outside required
branch checks. Let only the team decide whether to require it. Record
a pause or refusal as an observation, including the stage, reason and
maintainer help. Leave disabled rules disabled unless the team opts in.

## Days 7, 14, 21 and 30

Use the [per-change record and definitions](gate-sample.md#local-pilot-report). Ask a
reviewer to label each audited change independently before matching it
to the tool result. Include a selection of changes the gate allowed.
Inspect every reported block where the team can do so. Keep findings
that could not be evaluated separate. Record one example of review
work saved or added each week, if there is one. Do not infer a miss
rate across unaudited changes.

Copy this form to a private local file per team. Do not commit the
form, send repository data, or attach raw logs to the public issue.

```text
Anonymous study ID, consent date, review date, platform and release
Recurring problem, rule, intended catch and scope
Minutes to useful decision, minutes to CI, minutes of help
Week and check state, change of state, who chose and why
Changes checked, audited, unaudited, incomplete and unknown
Reviewed blocks, confirmed correct, false blocks, unresolved
Reviewed passes, known misses and evidence for each known miss
Check duration, sample count, median and p95
Review task avoided or added, estimated minutes and how estimated
Day 30 outcome and reason, what would change the decision
```

## Decision record

Use all five enrolled teams as the denominator. Report required,
advisory, disabled and never completed separately, with missing
follow-up explicit. Count a silent participant as unknown. Report
sample size beside every timing and reviewed error rate. Keep reasons
anonymous and remove identifying examples. Summarize the largest
repeated obstacle and prioritize a fix by impact and frequency.
Five teams can reveal obstacles. They cannot estimate market share.
