#!/usr/bin/env bash
# Put the release that `make release` built on GitHub. Every installed
# drift offers it as an update within a day, so this is the step that
# cannot be taken back; it asks before it does anything.
#
# Usage: Scripts/publish.sh
set -euo pipefail
cd "$(dirname "$0")/.."

REPO="${DRIFT_REPO:-brettbergin/drift}"
VERSION="$(Scripts/version.sh)"
ZIP="dist/drift-$VERSION.zip"
DMG="dist/drift-$VERSION.dmg"
NOTES="docs/releases/$VERSION.md"

if [[ ! -f $ZIP || ! -f $DMG || ! -f dist/drift.json ]]; then
  echo "publish: there is no release of $VERSION in dist/; run make release first" >&2
  exit 1
fi
if [[ "$(plutil -extract CFBundleShortVersionString raw dist/drift.app/Contents/Info.plist)" != "$VERSION" ]]; then
  echo "publish: dist/drift.app is not $VERSION; run make release again" >&2
  exit 1
fi

printf 'Publish drift %s to %s as v%s? Installed copies will offer it. [y/N] ' "$VERSION" "$REPO" "$VERSION"
read -r answer
if [[ $answer != y && $answer != Y ]]; then
  echo "Nothing published."
  exit 1
fi

if [[ -f $NOTES ]]; then
  gh release create "v$VERSION" "$ZIP" "$DMG" dist/drift.json --repo "$REPO" --title "drift $VERSION" --notes-file "$NOTES"
else
  gh release create "v$VERSION" "$ZIP" "$DMG" dist/drift.json --repo "$REPO" --title "drift $VERSION" --notes "drift $VERSION"
fi
