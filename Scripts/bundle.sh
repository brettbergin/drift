#!/usr/bin/env bash
# Build drift (the Rust engine, then the Swift package) and assemble the app.
# Usage: Scripts/bundle.sh [debug|release]   (default: release)
#
#   DRIFT_APP=path        assemble there instead of build/drift.app
#   DRIFT_VERSION=x.y.z   stamp this version instead of the engine's
#                         (release tooling and update tests)
#   DRIFT_QUICKLOOK=1     include the Quick Look extension (see below)
#   DRIFT_SIGN_IDENTITY   codesign identity; ad hoc when unset
set -euo pipefail
cd "$(dirname "$0")/.."

CONFIG="${1:-release}"
make --no-print-directory engine CONFIG="$CONFIG"
swift build -c "$CONFIG"
BIN="$(swift build -c "$CONFIG" --show-bin-path)"

VERSION="${DRIFT_VERSION:-$(Scripts/version.sh)}"
# Build number: commits on this branch, so it only ever goes up.
BUILD="$(git rev-list --count HEAD 2>/dev/null || echo 1)"

APP="${DRIFT_APP:-build/drift.app}"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
stamp() { sed -e "s/__VERSION__/$VERSION/g" -e "s/__BUILD__/$BUILD/g" "$1" >"$2"; }
stamp Resources/Info.plist "$APP/Contents/Info.plist"
cp "$BIN/Drift" "$APP/Contents/MacOS/Drift"

# Update tests need a release that cannot start (docs/spikes/update.md).
if [[ ${DRIFT_FAIL_ON_LAUNCH:-} == 1 ]]; then
  plutil -insert DriftSpikeFailOnLaunch -bool true "$APP/Contents/Info.plist"
fi

# The helpers: one swaps the bundle during an update, one is what
# `drift --wait` runs.
mkdir -p "$APP/Contents/Helpers"
cp "$BIN/drift-updater" "$APP/Contents/Helpers/drift-updater"
cp "$BIN/drift-wait" "$APP/Contents/Helpers/drift-wait"

# Signing, inside out. Ad hoc ("-") by default: Apple Silicon runs nothing
# unsigned.
IDENTITY="${DRIFT_SIGN_IDENTITY:--}"

# The Quick Look preview extension: the SwiftPM executable wrapped in an
# .appex by hand, since SwiftPM has no app extension product. It carries
# its sandbox entitlements in its own signature, so the app is signed
# without --deep, which would strip them.
#
# Left out unless DRIFT_QUICKLOOK=1. macOS registers an app's extension as
# soon as the app runs, which would make every dev build this Mac's
# space-bar preview for source files, and until M6 the preview is a spike.
if [[ ${DRIFT_QUICKLOOK:-} == 1 ]]; then
  QL="$APP/Contents/PlugIns/DriftQuickLook.appex"
  mkdir -p "$QL/Contents/MacOS"
  stamp Resources/QuickLook/Info.plist "$QL/Contents/Info.plist"
  cp "$BIN/DriftQuickLook" "$QL/Contents/MacOS/DriftQuickLook"
  codesign --force --sign "$IDENTITY" --entitlements Resources/QuickLook/QuickLook.entitlements "$QL" >/dev/null
fi

codesign --force --sign "$IDENTITY" "$APP/Contents/Helpers/drift-updater" >/dev/null
codesign --force --sign "$IDENTITY" "$APP/Contents/Helpers/drift-wait" >/dev/null
codesign --force --sign "$IDENTITY" "$APP" >/dev/null
echo "Built $APP ($VERSION build $BUILD, $CONFIG)"
