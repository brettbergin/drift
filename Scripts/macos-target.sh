#!/usr/bin/env bash
# The oldest macOS drift runs on, as macOS writes it (14.0): read from
# Package.swift's platforms, the one place it is written. The Makefile
# builds the engine and the grammars for it (MACOSX_DEPLOYMENT_TARGET),
# Scripts/bundle.sh stamps it into the app's Info.plist, and
# Scripts/minos-check.sh holds every binary the app carries to it.
#
# Usage: Scripts/macos-target.sh
set -euo pipefail
cd "$(dirname "$0")/.."

# .macOS(.v14) is 14.0, .macOS(.v14_5) is 14.5.
target="$(sed -nE 's/.*\.macOS\(\.v([0-9]+)(_([0-9]+))?\).*/\1.\3/p' Package.swift | head -n 1)"
if [[ -z $target ]]; then
  echo "macos-target: Package.swift names no .macOS(.vN) platform" >&2
  exit 1
fi
[[ $target == *. ]] && target="${target}0"
echo "$target"
