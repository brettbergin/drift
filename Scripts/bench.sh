#!/usr/bin/env bash
# Measure the editor on a 100,000-line file and fail if it misses a limit
# (Scripts/bench-check.py). Part of `make check`.
#
# A window opens and scrolls by itself for about five seconds, and then
# another does the same with soft wrap on, in a window narrow enough that
# most lines take two rows or more. Leave the Mac alone while they run:
# other load shows up in the numbers. Needs the app to be built already
# (`make app`).
# Usage: Scripts/bench.sh [--no-limits]
set -euo pipefail
cd "$(dirname "$0")/.."

BIN="build/drift.app/Contents/MacOS/Drift"
FILES="build/bench"
if [[ ! -f $FILES/source-100k.py ]]; then
  python3 Scripts/bench-files.py "$FILES" >/dev/null
fi
"$BIN" --benchmark "$FILES/source-100k.py" --report "$FILES/report.json" >/dev/null
python3 Scripts/bench-check.py "$FILES/report.json" "$@"

echo "with soft wrap:"
"$BIN" --benchmark "$FILES/source-100k.py" --report "$FILES/report-wrap.json" --wrap >/dev/null
python3 Scripts/bench-check.py "$FILES/report-wrap.json" "$@"
