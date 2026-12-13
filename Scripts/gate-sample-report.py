"""Aggregate a labeled change once, regardless of timing repetitions."""
from collections import defaultdict
import json
import math
import statistics
import sys


def analyze(rows):
    summary = dict(valid=0, false_blocks=0, violations=0, misses=0,
                   errors=0, incomplete=0, uncertain=0, skipped=0)
    for label, code, report in rows:
        if code == 3 or report.get("analysis") == "incomplete":
            summary["incomplete"] += 1
        if code not in (0, 1):
            summary["errors"] += code != 3
            continue
        summary["uncertain"] += report.get("counts", {}).get("not_sure", 0)
        summary["skipped"] += (report.get("left_out") or {}).get("files", 0)
        if label == "valid":
            summary["valid"] += 1
            summary["false_blocks"] += code == 1
        elif label == "refuse":
            summary["violations"] += 1
            summary["misses"] += code == 0
        else:
            raise ValueError(label)
    return summary


def latency(ms):
    return [statistics.median(ms), sorted(ms)[math.ceil(len(ms) * .95) - 1]]


def report(filename, version, repeats):
    timings = defaultdict(list)
    decisions = {}
    sizes = {}
    with open(filename, encoding="utf-8") as results:
        for line in results:
            app, files, size, case, label, phase, temp, code, elapsed, body = line.split("\t", 9)
            key = (app, case, phase)
            sizes[app] = dict(files=int(files), bytes=int(size))
            result = json.loads(body)
            if int(code) in (0, 1) and "counts" not in result:
                raise ValueError(f"No counts for {key}")
            row = (label, int(code), result)
            if key in decisions and analyze([decisions[key]]) != analyze([row]):
                raise ValueError(f"Decision changed for {key}")
            decisions[key] = row
            timings[(app, phase, temp)].append(round(float(elapsed) * 1000))
    if len(decisions) != 30 or len(timings) != 12:
        raise ValueError("Incomplete run")
    output = dict(version=version, repeats=int(repeats), sizes=sizes, checks={})
    for app, phase, temp in sorted(timings):
        samples = timings[app, phase, temp]
        cases = {key[1]: row for key, row in decisions.items() if key[::2] == (app, phase)}
        if len(samples) != int(repeats) * len(cases):
            raise ValueError("Missing timing samples")
        record = output["checks"].setdefault(f"{app} {phase}", analyze(cases.values()))
        record[temp + "_median_p95_ms"] = latency(samples)
        record["outcomes"] = {
            case: dict(exit=code, expected=label,
                       analysis=data.get("analysis"), truncated=data.get("truncated"),
                       problems=len(data.get("problems", [])),
                       unrecorded=sum(b.get("requirement") == "New packages are recorded" for b in data.get("breaks", [])),
                       confirmed=data.get("evidence_counts", {}).get("confirmed", 0),
                       suspected=data.get("evidence_counts", {}).get("suspected", 0),
                       unknown=data.get("evidence_counts", {}).get("unknown", 0),
                       blocked_by=sorted({b["requirement"] for b in data.get("breaks", [])
                                          if b["status"] == "blocking"}))
            for case, (label, code, data) in cases.items()
        }
    print(json.dumps(output, indent=2, sort_keys=True))


if __name__ == "__main__":
    report(*sys.argv[1:])
