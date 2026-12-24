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

## Private intake

Use Python 3.9 or newer. Choose a new local folder outside any checkout.

```sh
python3 Scripts/pilot.py init "$HOME/Drift Pilot"
cd "$HOME/Drift Pilot"
python3 pilot.py report .
```

The private folder holds five blank records, a guide and a standalone
copy of the reporting script. There is no upload step. Keep the files
owner-only. Review the fixed-category counts for disclosure risk before
sharing anything. The records contain no required identity fields.

Missing times have no sample. A zero is a measured value. Check duration
uses milliseconds and nearest-rank p95. Time to first result, CI setup
and help use minutes. Withdrawals stay in the enrollment denominator
and contribute no timings, audits or interviews. The complete flag
requires five enrollments past day 30, a known outcome or withdrawal
for each, and all four observations for every remaining team. Missing
follow-up stays explicit. Report reasons and caveats separately by hand.

## Interviews

The guide covers rule distribution, visibility across projects, approvals
and reporting. Record cases where existing tools suffice. A recurring gap
needs positive monthly frequency and time cost. Rank by independent teams
with concrete trial or funding evidence, then funding count, teams with
recurring gaps and total estimated monthly minutes. Supporting teams need
an identified buyer, known data limits and deployment compatible with local
checking. A tie, fewer than three complete interviews, partial responses or
fewer than two supporting teams defer an experiment. These are exploratory
thresholds. No amount of interview evidence grants policy signing authority
or authorizes sending private material to a service.
