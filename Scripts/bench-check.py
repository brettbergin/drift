#!/usr/bin/env python3
"""Compare an editor benchmark report with the limits and fail on a miss.

Usage: Scripts/bench-check.py <report.json> [--no-limits]

The limits are for the machine drift is developed on (an M5 Max at 120 Hz)
and sit well above what it measures, so a regression fails the check but
ordinary noise does not. They are not the product budgets, which are in
docs/PLAN.md section 8; they are tripwires on the way to them. On a slower
Mac, run with --no-limits to see the numbers without failing.
"""

import json
import sys

# (label, how to read it from the report, limit in ms or count)
# The space-bar preview: section 8's budget for a file of up to a megabyte,
# the first time in a process and after.
PREVIEW_LIMITS = [
    ("preview: the first, all to load", lambda r: r["firstMs"], 100.0),
    ("preview: again, p50", lambda r: r["again"]["p50"], 100.0),
    ("preview: again, worst", lambda r: r["again"]["max"], 100.0),
]

LIMITS = [
    ("open the file", lambda r: r["openMs"], 150.0),
    ("first frame after opening", lambda r: r["firstDrawMs"], 400.0),
    ("scroll: draw p99", lambda r: r["scroll"]["drawMs"]["p99"], 3.0),
    ("scroll: frames dropped", lambda r: r["scroll"]["droppedFrames"], 6),
    ("jump: draw p99", lambda r: r["jump"]["drawMs"]["p99"], 14.0),
    ("typing: key to drawn p99", lambda r: r["keyToDrawMs"]["p99"], 4.0),
]


def main() -> int:
    arguments = [a for a in sys.argv[1:] if not a.startswith("--")]
    enforce = "--no-limits" not in sys.argv[1:]
    if len(arguments) != 1:
        print(__doc__, file=sys.stderr)
        return 64
    with open(arguments[0], encoding="utf-8") as handle:
        report = json.load(handle)

    if report.get("kind") == "preview":
        print(f"{report['file']}: {report['bytes']:,} bytes, previewed as {report.get('language') or 'plain text'}")
        missed = 0
        for label, read, limit in PREVIEW_LIMITS:
            value = read(report)
            over = value > limit
            missed += over
            print(f"  {label:32s} {value:8.2f} ms   limit {limit} ms{'   MISSED' if over else ''}")
        if missed and enforce:
            print(f"{missed} limit(s) missed", file=sys.stderr)
            return 1
        return 0

    print(
        f"{report['file']}: {report['bytes']:,} bytes, {report['lines']:,} lines, "
        f"{report['refreshHz']} Hz (frame {report['frameBudgetMs']:.2f} ms)"
    )
    missed = 0
    for label, read, limit in LIMITS:
        value = read(report)
        over = value > limit
        missed += over
        unit = "" if isinstance(limit, int) else " ms"
        shown = f"{value}" if isinstance(limit, int) else f"{value:.2f}"
        print(f"  {label:28s} {shown:>8s}{unit}   limit {limit}{unit}{'   MISSED' if over else ''}")
    scroll, jump, key = report["scroll"], report["jump"], report["keyToDrawMs"]
    print(
        f"  (scroll {scroll['frames']} frames, draw p50 {scroll['drawMs']['p50']:.2f} ms; "
        f"jump p50 {jump['drawMs']['p50']:.2f} ms, {jump['drawsOverBudget']} of {jump['frames']} draws over a frame; "
        f"typing p50 {key['p50']:.2f} ms, max {key['max']:.2f} ms)"
    )
    if missed and enforce:
        print(f"{missed} limit(s) missed", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
