#!/usr/bin/env bash
# Build drift (the Rust engine, then the Swift package) and assemble the app.
# Usage: Scripts/bundle.sh [debug|release]   (default: release)
#
#   DRIFT_APP=path        assemble there instead of build/drift.app
#   DRIFT_VERSION=x.y.z   stamp this version instead of the engine's
#                         (release tooling and update tests)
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
sed -e "s/__VERSION__/$VERSION/g" -e "s/__BUILD__/$BUILD/g" Resources/Info.plist >"$APP/Contents/Info.plist"
cp "$BIN/Drift" "$APP/Contents/MacOS/Drift"

# Ad-hoc signature: Apple Silicon runs nothing unsigned, and the bundle has
# to be consistent for Gatekeeper.
codesign --force --sign - "$APP" >/dev/null
echo "Built $APP ($VERSION build $BUILD, $CONFIG)"
