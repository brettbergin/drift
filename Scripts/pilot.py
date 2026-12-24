"""Local, private five-team pilot. Only emit fixed categories and counts."""
import argparse
from collections import Counter
from datetime import date, timedelta
import json
import math
import os
from pathlib import Path
from statistics import median


DAYS = ("7", "14", "21", "30")
WORKFLOWS = ("rules", "visibility", "approvals", "reporting")
TIMES = ("useful_minutes", "ci_minutes", "help_minutes")
CHANGES = ("valid", "violations", "false_blocks", "misses", "unaudited", "incomplete")
STATES = ("required", "advisory", "disabled", "never_setup")
OUTCOMES = STATES + ("unknown", "withdrawn")
SLOTS = range(1, 6)


def blank():
    return dict(consent=False, independent=False, enrolled=None, review_on=None,
                rule="", problem="", useful_catch="", release="", platform="",
                **dict.fromkeys(TIMES), weeks=dict.fromkeys(DAYS),
                outcome=None, decided=None, reason="", interviews=dict.fromkeys(WORKFLOWS))


def private(path):
    if path.is_symlink() or path.stat().st_mode & 0o077 or path.stat().st_uid != os.getuid():
        raise ValueError("Use a private, owner-only folder and files without symlinks.")


def initialize(folder):
    if any((p / ".git").exists() or p.name == ".git" for p in folder.resolve().parents):
        raise ValueError("Choose a private folder outside a checkout.")
    folder.mkdir(mode=0o700)
    private(folder)

    def save(name, text):
        with os.fdopen(os.open(folder / name, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600),
                       "w", encoding="utf-8") as stream:
            stream.write(text)

    save("README.md", GUIDE)
    save("pilot.py", Path(__file__).read_text(encoding="utf-8"))
    for i in SLOTS:
        save(f"T{i}.json", json.dumps(blank(), indent=2) + "\n")


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def present(obj, *keys):
    return all(isinstance(obj.get(k), str) and obj[k].strip() for k in keys)


def number(v):
    return type(v) is int and v >= 0


def day(value):
    try:
        return date.fromisoformat(value)
    except (TypeError, ValueError):
        raise ValueError("Expected a calendar date in YYYY-MM-DD.") from None


def distribution(values):
    return dict(n=len(values), median=median(values) if values else None,
                p95=sorted(values)[math.ceil(len(values) * .95) - 1] if values else None)


def interview(row):
    require(isinstance(row, dict) and type(row.get("sufficient")) is bool and
            present(row, "workaround"), "Describe the workaround and whether it suffices.")
    if row["sufficient"]:
        return
    require(present(row, "example", "owner", "buyer", "workaround") and
            number(row.get("minutes")) and number(row.get("monthly")) and
            row.get("deployment") in ("local", "hosted", "either", "unknown") and
            row.get("export") in ("none", "counts", "other", "unknown") and
            row.get("commitment") in ("none", "trial", "funding"),
            "Incomplete interview. Use the workflow form.")
    if row["commitment"] != "none":
        require(present(row, "evidence"), "Record a concrete trial or funding commitment.")


def compare(teams):
    ranking = []
    for key in WORKFLOWS:
        rows = [t[key] for t in teams if t[key] is not None]
        gaps = [r for r in rows if not r["sufficient"]]
        recurring = [r for r in gaps if r["monthly"] and r["minutes"]]
        support = [r for r in recurring if r["commitment"] != "none" and
                   r["buyer"].strip().lower() != "unknown" and
                   r["deployment"] in ("local", "either") and r["export"] != "unknown"]
        ranking.append(dict(workflow=key, responses=len(rows),
                            sufficient=len(rows)-len(gaps), recurring=len(recurring),
                            monthly_tasks=sum(r["monthly"] for r in recurring),
                            monthly_minutes=sum(r["monthly"] * r["minutes"] for r in recurring),
                            local_only=sum(r["deployment"] == "local" or r["export"] == "none"
                                           for r in gaps),
                            supported=len(support),
                            funding=sum(r["commitment"] == "funding" for r in support)))

    def score(r):
        return tuple(r[k] for k in ("supported", "funding", "recurring", "monthly_minutes"))

    ranking.sort(key=score, reverse=True)
    best = ranking[0]
    complete = sum(all(row[k] is not None for k in WORKFLOWS) for row in teams)
    decision = "defer"
    if (complete >= 3 and complete == len(teams) and best["supported"] >= 2
            and score(best) > score(ranking[1])):
        decision = f"prototype {best['workflow']} locally"
    return dict(ranking=ranking, comparable_interviews=complete, decision=decision)


def validate(record, today):
    require(isinstance(record, dict) and record.keys() == blank().keys(), "Check the team fields.")
    if record == blank():
        return None
    require(record["consent"] is True and record["independent"] is True and
            present(record, "problem", "rule", "useful_catch"),
            "Confirm consent, independence, problem, rule and useful catch.")
    start = day(record["enrolled"])
    end = start + timedelta(days=30)
    require(start <= today and day(record["review_on"]) >= end, "Review needs 30 elapsed days.")
    for k in TIMES:
        require(record[k] is None or number(record[k]), "Use whole minutes or null.")
    outcome = record["outcome"]
    require(outcome is None or outcome in OUTCOMES, "Unknown outcome.")
    through = today
    if outcome is not None:
        through = day(record["decided"])
        require(start <= through <= today and (outcome == "withdrawn" or through >= end)
                and present(record, "reason"), "Check outcome date and reason.")
    else:
        require(record["decided"] is None, "An outcome is missing.")
    weeks = record["weeks"]
    require(isinstance(weeks, dict) and set(weeks) == set(DAYS), "Keep all four week slots.")
    previous = start
    for k in DAYS:
        w = weeks[k]
        if w is None:
            continue
        require(isinstance(w, dict) and w.get("state") in STATES and
                all(number(w.get(key)) for key in CHANGES), "Check weekly state and counts.")
        observed = day(w.get("observed"))
        require(max(previous, start + timedelta(days=int(k))) <= observed <= through,
                "Observation outside the window.")
        previous = observed
        require(w["false_blocks"] <= w["valid"] and w["misses"] <= w["violations"],
                "Reviewed errors exceed independent audits.")
        require(isinstance(w.get("duration_ms"), list) and all(map(number, w["duration_ms"])),
                "Use a list of check durations in milliseconds.")
    rows = record["interviews"]
    require(isinstance(rows, dict) and set(rows) == set(WORKFLOWS), "Keep all four workflows.")
    for row in rows.values():
        if row is not None:
            interview(row)
    return record


def aggregate(folder, today):
    private(folder)
    teams = []
    for i in SLOTS:
        path = folder / f"T{i}.json"
        private(path)
        require(path.is_file() and path.stat().st_nlink == 1, "Use regular intake files.")
        try:
            row = validate(json.loads(path.read_text(encoding="utf-8")), today)
        except ValueError as error:
            raise ValueError(f"T{i}: {error}") from None
        if row:
            teams.append(row)
    retained = [t for t in teams if t["outcome"] != "withdrawn"]
    weeks = [w for t in retained for w in t["weeks"].values() if w is not None]
    outcomes = Counter(t["outcome"] or "pending" for t in teams)
    totals = {k: sum(w[k] for w in weeks) for k in CHANGES}
    totals["audited"] = totals["valid"] + totals["violations"]
    complete = (len(teams) == len(SLOTS) and bool(retained) and len(weeks) == len(retained) * len(DAYS)
                and not outcomes["pending"] and not outcomes["unknown"]
                and all(day(t["enrolled"]) + timedelta(days=30) <= today for t in teams))
    return dict(complete=complete, target=len(SLOTS), enrolled=len(teams),
                outcomes={k: outcomes[k] for k in OUTCOMES + ("pending",)},
                weeks_recorded={k: sum(t["weeks"][k] is not None for t in retained)
                                for k in DAYS}, changes=totals,
                duration_ms=distribution([v for w in weeks for v in w["duration_ms"]]),
                **{k: distribution([t[k] for t in retained if t[k] is not None]) for k in TIMES},
                demand=compare([t["interviews"] for t in retained]))


GUIDE = """# Drift private pilot

Keep this folder private. Use T1 through T5 for independent teams with existing
projects and coding agents. Keep real names and contact details elsewhere.
Do not enter source, repository names or raw logs. Never commit this folder.
The script works offline. From this folder, run

    python3 pilot.py report .

## Enrollment

Ask a maintainer and contributor about their recurring problem. Agree on one
rule and a useful catch. Explain the 30 days, optional CI enforcement, private
records, anonymous counts and right to leave. Record only with consent.
Set consent and independent to true. Enter enrolled and review_on as YYYY-MM-DD
at least 30 days apart. Enter the problem, rule, useful_catch, release and platform.
Keep missing times null. Record whole minutes to first useful result, CI and help.
Use one slot per team and never replace one that leaves.

## Check-ins

On days 7, 14, 21 and 30 replace the appropriate null in weeks with this form.
Enter real numbers, including zeros. Use one interval per entry. Keep null for
missing weeks. Use required, advisory, disabled or never_setup for state.

    {"observed":"YYYY-MM-DD","state":"advisory","valid":null,"violations":null,
     "false_blocks":null,"misses":null,"unaudited":null,"incomplete":null,
     "duration_ms":[],"review_work":"","decision_reason":""}

Count unique changes. Independently review a sample of passes and each block
before comparing results. Count valid and violations only for completed audits.
False blocks are a subset of valid changes and misses a subset of violations.
Separate unaudited changes with decisions from incomplete checks. Record one
duration per check in milliseconds. Note time saved or spent and why CI changed.

At day 30, set outcome, decided and reason. Use the same states or unknown for
missing follow-up. For early withdrawal use withdrawn and the actual date.
Clear interviews, weeks and timings if consent is withdrawn. Keep the slot.
Review aggregate counts manually for privacy before sharing. No automatic upload.

## Interview

Ask about a recent task in each area. How are rules and exceptions propagated?
How do people see adoption and gaps? Who approves a policy or baseline change?
What decision would a recurring report inform? Ask for the actual workaround,
role, cost, buyer, data restrictions and a specific next step. Fill each of
rules, visibility, approvals and reporting. Use roles only. If current tools work,
use {"sufficient":true,"workaround":"describe the existing solution"}. Otherwise

    {"sufficient":false,"example":"","workaround":"","owner":"","monthly":null,
     "minutes":null,"buyer":"unknown","deployment":"unknown","export":"unknown",
     "commitment":"none","evidence":""}

Monthly is occurrences per month and minutes is cost per occurrence. Deployment
is local, hosted, either or unknown. Export is none, counts, other or unknown.
Commitment is none, trial or funding. For trial or funding record concrete
evidence. Keep an unanswered workflow null. A local experiment needs at least
three comparable interviews, two independent commitments and a unique leader.
Keep checks local and signing under owner control. No hosting decision follows.
"""


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("init", "report"))
    parser.add_argument("folder", type=Path)
    args = parser.parse_args()
    try:
        if args.command == "init":
            initialize(args.folder)
        else:
            print(json.dumps(aggregate(args.folder, date.today()), indent=2))
    except (ValueError, OSError) as error:
        parser.error(str(error))
