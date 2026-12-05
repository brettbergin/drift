#!/usr/bin/env bash
# Build a release of drift into dist/: the app, notarized by Apple,
# zipped and signed with your release key, and the manifest that
# announces it. Only Apple's notary service sees the app; `make publish`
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
if [[ -z $DRIFT_SIGN_IDENTITY ]]; then
  echo "release: signed ad hoc, so not notarized" >&2
elif [[ ${DRIFT_NOTARIZE:-1} == 0 ]]; then
  echo "release: DRIFT_NOTARIZE=0, so not notarized" >&2
else
  if ! xcrun notarytool history --keychain-profile "$PROFILE" >/dev/null 2>&1; then
    echo "release: Apple's notary service does not take the Keychain profile $PROFILE" >&2
    echo "         (no such profile, or no network). To make it, run" >&2
    echo "         xcrun notarytool store-credentials $PROFILE --apple-id <your Apple ID> --team-id <your team>" >&2
    echo "         or set DRIFT_NOTARIZE=0 for a release that is not notarized" >&2
    exit 1
  fi
  SUBMISSION="$OUT/notarize.zip"
  ditto -c -k --keepParent "$OUT/drift.app" "$SUBMISSION"
  echo "Notarizing (Apple usually answers within a few minutes)..."
  RESULT="$(xcrun notarytool submit "$SUBMISSION" --keychain-profile "$PROFILE" \
    --wait --timeout 30m --output-format json)"
  rm -f "$SUBMISSION"
  ID="$(plutil -extract id raw - <<<"$RESULT" 2>/dev/null || true)"
  STATUS="$(plutil -extract status raw - <<<"$RESULT" 2>/dev/null || true)"
  if [[ $STATUS != Accepted ]]; then
    echo "release: notarization of submission ${ID:-?} ended ${STATUS:-without a status}; Apple's log:" >&2
    if [[ -n $ID ]]; then
      xcrun notarytool log "$ID" --keychain-profile "$PROFILE" >&2 || true
    else
      echo "$RESULT" >&2
    fi
    exit 1
  fi
  xcrun stapler staple "$OUT/drift.app"
  xcrun stapler validate "$OUT/drift.app"
  spctl --assess --type execute -vv "$OUT/drift.app"
fi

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
