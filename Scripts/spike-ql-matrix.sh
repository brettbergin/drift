#!/usr/bin/env bash
# M0 spike helper: preview each file with qlmanage and report whether drift's
# Quick Look extension was the one asked to draw it. The extension posts a
# probe message each time macOS hands it a file (Scripts/spike-listen.swift
# prints them); no message means macOS gave the file to something else.
# Needs the extension registered first (make register); undo it afterwards
# (make unregister).
# Usage: Scripts/spike-ql-matrix.sh <file>...     (QL_WAIT=seconds per file)
set -euo pipefail
cd "$(dirname "$0")/.."

WAIT="${QL_WAIT:-3}"
OUT="build/tmp/ql-events.log"
mkdir -p build/tmp

swift Scripts/spike-listen.swift $(($# * (WAIT + 1) + 15)) >"$OUT" 2>&1 &
listener=$!
# The listener is compiled on the fly; wait until it says it is ready.
for _ in $(seq 1 60); do
  grep -q "listening" "$OUT" 2>/dev/null && break
  sleep 0.5
done

for file in "$@"; do
  before="$(wc -l <"$OUT")"
  qlmanage -p "$file" >/dev/null 2>&1 &
  pid=$!
  sleep "$WAIT"
  kill "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  line="$(tail -n +"$((before + 1))" "$OUT" | grep -F "ql preview" | tail -1 || true)"
  if [[ -n $line ]]; then
    result="drift   ${line##*ql preview }"
  else
    result="system  (drift was not asked)"
  fi
  printf '%-16s %s\n' "$(basename "$file")" "$result"
done

kill "$listener" 2>/dev/null || true
wait "$listener" 2>/dev/null || true
