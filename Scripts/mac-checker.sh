#!/bin/bash
# Reuse the signed executable and grammars verbatim. The standalone layout
# is the same as drift-check on Linux.
set -euo pipefail
app=$1/Contents
zip=$2
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root=$work/drift-check
mkdir "$root"
cp "$app/Helpers/drift-check" "$root/"
lipo -verify_arch arm64 "$root/drift-check"
cp -R "$app/Resources/packs" "$app/Frameworks/grammars" "$root/"
cp "$app/Resources/LICENSE" "$app/Resources/THIRD_PARTY_NOTICES.txt" "$root/"
ditto -c -k --norsrc --keepParent "$root" "$work/archive.zip"
mv "$work/archive.zip" "$zip"
