# Do teams need shared policy tooling?

Use this private interview guide after [the pilot](pilot.md).
[Issue 221](https://github.com/brettbergin/drift/issues/221) stays open
until there is evidence from independent teams. Keep notes outside
the repository. Publish anonymous aggregates only.

## Start from recent work

Ask for the last concrete occurrence of each task. Who did it, for
which decision, how often, with what commands, and how much time did
it take? Ask for the failure cost, the current workaround and where
CLI and CI already suffice. A task that never happened is useful data.

| Task | Follow-up |
|---|---|
| Distribute a rule | How did a new version reach each repository? How were local exceptions preserved? |
| See coverage | Who noticed a repository with stale rules, incomplete checks or growing exceptions? |
| Approve changes | What evidence did an owner need to review a change to a rule or an accepted file? |
| Report outcomes | Who acted on the last report and what would they have done without it? |

Ask the buyer and the operator separately what may leave a repository,
what must run offline, where keys live, which deployment options they
permit and what approval is needed to start a trial. Record a concrete
next step, named role, date and budget if offered. Do not treat a
positive opinion as a purchase commitment.

## Compare on the same basis

For every workflow collect independent teams affected, observed
events per month, minutes per event, estimated monthly hours and
consequences of errors. Separate measured values from estimates.
Record demand as no action, agreed trial with owner and date, or a
funded commitment. Leave unknowns blank. Count teams satisfied by
existing tools alongside teams requesting change.

Order feasible options by the number of concrete commitments, then
monthly hours supported by evidence, then recurrence across teams.
Flag any result driven by one participant. Record deployment blockers
alongside the ranking. Do not aggregate data a team has not authorized
for sharing.

## Current decision

Defer a hosted service pending interviews. If teams repeatedly need
visibility and commit to testing it, start with a local read-only
summary of user-selected check reports. Measure time to answer a real
coverage question against today's commands. Keep checking offline
and signing under repository-owner control. Stop if existing commands
suffice or the experiment requires exporting unapproved information.
