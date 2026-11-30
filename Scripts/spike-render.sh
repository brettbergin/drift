#!/usr/bin/env bash
# M0 spike helper: run the render benchmark on both spike files with the
# release build and print the figures the report uses. A window opens and
# scrolls by itself for about 15 seconds per file; leave the Mac alone
# while it runs.
# Usage: Scripts/spike-render.sh    (needs `make app` and Scripts/spike-gen-files.py first)
set -euo pipefail
cd "$(dirname "$0")/.."

BIN="build/drift.app/Contents/MacOS/Drift"
mkdir -p build/tmp
for file in source-100k.py log-1g.log; do
  report="build/tmp/render-${file%%.*}.json"
  "$BIN" --spike-render "build/spike-files/$file" --report "$report" >/dev/null
  python3 - "$report" <<'EOF'
import json
import sys

r = json.load(open(sys.argv[1]))
print(f"{r['file']}: {r['bytes']:,} bytes, {r['lines']:,} lines, {r['refreshHz']} Hz "
      f"(budget {r['frameBudgetMs']:.2f} ms), {r['linesPerScreen']} lines per screen")
print(f"  open {r['openMs']:.2f} ms, first draw {r['firstDrawMs']:.1f} ms, indexed {r['indexMs']:.1f} ms")
for key, label in (("scrollSlow", "scroll slow"), ("scrollFast", "scroll fast"), ("jump", "jump")):
    p = r[key]
    d, i = p["drawMs"], p["frameIntervalMs"]
    print(f"  {label:11s} frames {p['frames']:4d} dropped {p['droppedFrames']:2d} late {p['drawsOverBudget']:2d}  "
          f"draw ms p50 {d['p50']:.2f} p99 {d['p99']:.2f} max {d['max']:.2f}  "
          f"interval ms p50 {i['p50']:.2f} p99 {i['p99']:.2f} max {i['max']:.2f}  "
          f"shaped/frame {p['shapedLinesPerFrame']:.1f}")
k = r["keyToDrawMs"]
print(f"  key to draw ms p50 {k['p50']:.2f} p95 {k['p95']:.2f} p99 {k['p99']:.2f} max {k['max']:.2f} (n={k['count']})")
EOF
done
