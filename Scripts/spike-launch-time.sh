#!/usr/bin/env bash
# M0 spike helper: how long the app takes from exec to a visible, checked
# window (its --smoke run), over several launches.
# Usage: Scripts/spike-launch-time.sh [runs]   (default 10; uses build/drift.app)
set -euo pipefail
cd "$(dirname "$0")/.."

RUNS="${1:-10}"
BIN="build/drift.app/Contents/MacOS/Drift"
times=()
for _ in $(seq 1 "$RUNS"); do
  start="$(python3 -c 'import time; print(time.monotonic_ns())')"
  "$BIN" --smoke >/dev/null
  end="$(python3 -c 'import time; print(time.monotonic_ns())')"
  times+=("$(((end - start) / 1000000))")
done
sorted="$(printf '%s\n' "${times[@]}" | sort -n)"
echo "launch-to-window ms over $RUNS runs: $(echo "$sorted" | tr '\n' ' ')"
echo "min $(echo "$sorted" | head -1) ms, median $(echo "$sorted" | sed -n "$(((RUNS + 1) / 2))p") ms, max $(echo "$sorted" | tail -1) ms"
echo "(each figure includes about 10 ms of overhead from reading the clock)"
