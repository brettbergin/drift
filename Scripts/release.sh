#!/usr/bin/env bash
# Build a release of drift into dist/: the app, notarized by Apple,
# zipped and signed with your release key, the manifest that announces
# it, and a disk image of the same app for a person to download. Only Apple's notary service sees the app; `make publish`
# is what puts a release on GitHub.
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
DMG="$OUT/drift-$VERSION.dmg"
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

# Notarized and stapled, so Gatekeeper opens a downloaded drift without
# asking, offline too: the ticket travels inside the app. Apple checks a
# zip of the signed app; the ticket is then stapled to the app itself,
# and the zip that ships is made after, so it carries the ticket.
#
# Needs the notary credentials in your Keychain, once:
#   xcrun notarytool store-credentials drift-notary \
#     --apple-id <your Apple ID> --team-id <your team>
# DRIFT_NOTARY_PROFILE names another profile; DRIFT_NOTARIZE=0 skips
# this, for a release nobody outside this Mac will run. An ad hoc
# release cannot be notarized and is not.
PROFILE="${DRIFT_NOTARY_PROFILE:-drift-notary}"
NOTARIZE=1
if [[ -z $DRIFT_SIGN_IDENTITY ]]; then
  echo "release: signed ad hoc, so not notarized" >&2
  NOTARIZE=0
elif [[ ${DRIFT_NOTARIZE:-1} == 0 ]]; then
  echo "release: DRIFT_NOTARIZE=0, so not notarized" >&2
  NOTARIZE=0
elif ! xcrun notarytool history --keychain-profile "$PROFILE" >/dev/null 2>&1; then
  echo "release: Apple's notary service does not take the Keychain profile $PROFILE" >&2
  echo "         (no such profile, or no network). To make it, run" >&2
  echo "         xcrun notarytool store-credentials $PROFILE --apple-id <your Apple ID> --team-id <your team>" >&2
  echo "         or set DRIFT_NOTARIZE=0 for a release that is not notarized" >&2
  exit 1
fi

# Sends one file (a zip of the app, or the disk image) to Apple's notary
# service and stops the release unless Apple accepts it.
notarize() {
  local result id status
  echo "Notarizing $(basename "$1") (Apple usually answers within a few minutes)..."
  result="$(xcrun notarytool submit "$1" --keychain-profile "$PROFILE" \
    --wait --timeout 30m --output-format json)"
  id="$(plutil -extract id raw - <<<"$result" 2>/dev/null || true)"
  status="$(plutil -extract status raw - <<<"$result" 2>/dev/null || true)"
  if [[ $status != Accepted ]]; then
    echo "release: notarization of submission ${id:-?} ended ${status:-without a status}; Apple's log:" >&2
    if [[ -n $id ]]; then
      xcrun notarytool log "$id" --keychain-profile "$PROFILE" >&2 || true
    else
      echo "$result" >&2
    fi
    exit 1
  fi
}

if [[ $NOTARIZE == 1 ]]; then
  SUBMISSION="$OUT/notarize.zip"
  ditto -c -k --keepParent "$OUT/drift.app" "$SUBMISSION"
  notarize "$SUBMISSION"
  rm -f "$SUBMISSION"
  xcrun stapler staple "$OUT/drift.app"
  xcrun stapler validate "$OUT/drift.app"
  spctl --assess --type execute -vv "$OUT/drift.app"
fi

ditto -c -k --keepParent "$OUT/drift.app" "$ZIP"
# The zip that ships carries the packs Linux and the gate's tarball do,
# or a seal made on one would be refused by the other (docs/gate.md, The
# pin): read with the app's own drift-check.
Scripts/pack-check.sh "$OUT/drift.app/Contents/Helpers/drift-check" "$ZIP"
SIGNATURE="$(swift Scripts/sign-update.swift keychain-sign "$ZIP")"
ARCHIVE="https://github.com/$REPO/releases/download/v$VERSION/drift-$VERSION.zip"
if [[ -f $NOTES ]]; then
  swift Scripts/sign-update.swift manifest "$VERSION" "$ARCHIVE" "$SIGNATURE" "$NOTES" >"$OUT/drift.json"
else
  swift Scripts/sign-update.swift manifest "$VERSION" "$ARCHIVE" "$SIGNATURE" >"$OUT/drift.json"
fi

# The CLI gets an independent signature over its exact archive bytes.
CHECKER="$OUT/drift-check-$VERSION-macos-arm64.zip"
bash Scripts/mac-checker.sh "$OUT/drift.app" "$CHECKER"
Scripts/pack-check.sh "$OUT/drift.app/Contents/Helpers/drift-check" "$CHECKER"
if [[ $NOTARIZE == 1 ]]; then
  notarize "$CHECKER"
fi
swift Scripts/sign-update.swift keychain-sign "$CHECKER" >"$CHECKER.sig"
swift Scripts/verify-checker.swift Resources/update-key.txt "$CHECKER"

# The disk image is for a person: drift.app beside a link to
# /Applications, to drag one onto the other. Updates never use it; they
# take the zip the manifest names. It holds the stapled app, and is
# itself signed, notarized, and stapled, so the first open of a
# downloaded drift asks nothing, offline too.
STAGE="$OUT/dmg"
mkdir -p "$STAGE"
ditto "$OUT/drift.app" "$STAGE/drift.app"
ln -s /Applications "$STAGE/Applications"
hdiutil create -quiet -volname "drift $VERSION" -srcfolder "$STAGE" \
  -fs HFS+ -format UDZO -ov "$DMG"
rm -rf "$STAGE"
if [[ -n $DRIFT_SIGN_IDENTITY ]]; then
  codesign --force --timestamp --sign "$DRIFT_SIGN_IDENTITY" "$DMG"
fi
if [[ $NOTARIZE == 1 ]]; then
  notarize "$DMG"
  xcrun stapler staple "$DMG"
  xcrun stapler validate "$DMG"
  spctl --assess --type open --context context:primary-signature -vv "$DMG"
fi

echo "Built drift $VERSION:"
echo "  $ZIP"
echo "  $DMG"
echo "  $CHECKER and $CHECKER.sig"
echo "  $OUT/drift.json"
echo "Nothing has been published. make publish puts it on GitHub as v$VERSION."
