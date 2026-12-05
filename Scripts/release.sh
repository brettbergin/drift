#!/usr/bin/env bash
# Build a release of drift into dist/: the app, zipped and signed with
# your release key, and the manifest that announces it. Nothing leaves
# this Mac; `make publish` is what puts a release on GitHub.
#
# Usage: Scripts/release.sh
#
# The version is the one in engine/Cargo.toml. Notes for it, if any, are
# docs/releases/<version>.md.
#
# Needs the release key (`make release-key`, once): its private half in
# your Keychain, its public half in Resources/update-key.txt, which every
# release build carries and checks updates against.
set -euo pipefail
cd "$(dirname "$0")/.."

REPO="${DRIFT_REPO:-brettbergin/drift}"
VERSION="$(Scripts/version.sh)"
OUT=dist
ZIP="$OUT/drift-$VERSION.zip"
NOTES="docs/releases/$VERSION.md"

if [[ -n "$(git status --porcelain)" ]]; then
  echo "release: the working tree has changes; a release is built from a commit" >&2
  exit 1
fi
if [[ ! -s Resources/update-key.txt ]]; then
  echo "release: there is no Resources/update-key.txt; run make release-key first" >&2
  exit 1
fi
PUBLIC="$(swift Scripts/sign-update.swift keychain-public)"
if [[ $PUBLIC != "$(tr -d '[:space:]' <Resources/update-key.txt)" ]]; then
  echo "release: the key in your Keychain is not the one in Resources/update-key.txt;" >&2
  echo "         a drift built from this repository would refuse this release" >&2
  exit 1
fi

# A release is signed with the owner's Developer ID when this Mac has
# one, so its signature names the same team in every release: macOS then
# knows each update as the same app, and a Keychain item drift was
# allowed to read stays allowed. DRIFT_SIGN_IDENTITY chooses another;
# with neither, the release is signed ad hoc, as a build is.
if [[ -z ${DRIFT_SIGN_IDENTITY:-} ]]; then
  DRIFT_SIGN_IDENTITY="$(security find-identity -v -p codesigning \
    | awk -F'"' '/"Developer ID Application: /{print $2; exit}')"
  if [[ -z $DRIFT_SIGN_IDENTITY ]]; then
    echo "release: no Developer ID Application identity on this Mac; signing ad hoc" >&2
  fi
fi
export DRIFT_SIGN_IDENTITY

rm -rf "$OUT"
mkdir -p "$OUT"
# A release is part of Finder: it carries the Quick Look extension.
DRIFT_QUICKLOOK=1 DRIFT_APP="$OUT/drift.app" Scripts/bundle.sh release
ditto -c -k --keepParent "$OUT/drift.app" "$ZIP"
SIGNATURE="$(swift Scripts/sign-update.swift keychain-sign "$ZIP")"
ARCHIVE="https://github.com/$REPO/releases/download/v$VERSION/drift-$VERSION.zip"
if [[ -f $NOTES ]]; then
  swift Scripts/sign-update.swift manifest "$VERSION" "$ARCHIVE" "$SIGNATURE" "$NOTES" >"$OUT/drift.json"
else
  swift Scripts/sign-update.swift manifest "$VERSION" "$ARCHIVE" "$SIGNATURE" >"$OUT/drift.json"
fi

echo "Built drift $VERSION:"
echo "  $ZIP"
echo "  $OUT/drift.json"
echo "Nothing has been published. make publish puts it on GitHub as v$VERSION."
