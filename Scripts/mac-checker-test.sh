#!/bin/bash
# Verify an isolated install and reject an archive changed after signing.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
zip=$work/checker.zip
bash Scripts/mac-checker.sh "${1:-build/drift.app}" "$zip"
swift Scripts/sign-update.swift keygen "$work/key" >"$work/public"
swift Scripts/sign-update.swift sign "$work/key" "$zip" >"$zip.sig"
swift Scripts/verify-checker.swift "$work/public" "$zip"
ditto -x -k "$zip" "$work/install"
root=$work/install/drift-check
cmp LICENSE "$root/LICENSE"
cmp THIRD_PARTY_NOTICES.txt "$root/THIRD_PARTY_NOTICES.txt"
codesign --verify --strict "$root/drift-check"
for grammar in "$root"/grammars/*.dylib; do codesign --verify --strict "$grammar"; done
test "$("$root/drift-check" --version)" = "drift check $(Scripts/version.sh)"
Scripts/pack-check.sh "$root/drift-check" "$zip"
bash Scripts/checker-smoke.sh "$root/drift-check"
printf x >>"$zip"
if swift Scripts/verify-checker.swift "$work/public" "$zip"; then
    echo "accepted a modified checker archive" >&2
    exit 1
fi
echo "macOS standalone checker passed"
