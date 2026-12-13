#!/bin/bash
# make check builds debug for tests, then release for the app. The
# second build must leave the first engine intact for its own linker.
set -euo pipefail
cd "$(dirname "$0")/.."
for config in debug release; do
  cmp "engine/target/$config/libdrift.a" "build/engine/$config/libdrift.a"
done
