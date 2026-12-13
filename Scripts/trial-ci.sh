#!/bin/bash
# Exercise the adoption example using the Linux CI build or a Mac build.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp engine/target/release/drift-check "$work/"
Scripts/packs.sh "$work/packs"
mkdir "$work/grammars"
case $(uname -s) in
  Darwin) cp build/grammars/*.dylib "$work/grammars/" ;;
  Linux) cp build/grammars/*.so "$work/grammars/" ;;
  *) exit 2 ;;
esac
bash Scripts/checker-smoke.sh "$work/drift-check"
