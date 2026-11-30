#!/bin/bash
# Build everything.
set -euo pipefail

NAME="drift"
count=3

build() {
  local target="$1"
  if [[ -z $target ]]; then
    echo "no target" >&2
    return 1
  fi
  for file in *.c; do
    cc -o "${file%.c}" "$file"
  done
}

build "$NAME" && echo done
