#!/usr/bin/env bash
# Tell macOS about the built app and its Quick Look extension, or make it
# forget them. Registering makes drift the space-bar preview for the file
# types it claims, on this Mac, until it is removed. A dev build is replaced
# on every bundle, and the system keeps using its old record of the
# extension until it is registered again.
# Usage: Scripts/register.sh [--remove] [path/to/drift.app]   (default: build/drift.app)
set -euo pipefail
cd "$(dirname "$0")/.."

REMOVE=0
if [[ ${1:-} == "--remove" ]]; then
  REMOVE=1
  shift
fi
APP="${1:-build/drift.app}"
QL="$APP/Contents/PlugIns/DriftQuickLook.appex"
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Versions/A/Frameworks/LaunchServices.framework/Versions/A/Support/lsregister

if ((REMOVE)); then
  # Remove every copy macOS knows of, not only this one: a build that has
  # been moved or rebuilt can leave its own record behind.
  pluginkit -m -v -i com.brettbergin.drift.quicklook | awk -F'\t' '/\.appex$/ {print $NF}' | while read -r known; do
    pluginkit -r "$known" || true
    "$LSREGISTER" -u "${known%/Contents/PlugIns/*}" || true
  done
  pluginkit -r "$QL" 2>/dev/null || true
  "$LSREGISTER" -u "$APP" 2>/dev/null || true
  if pluginkit -m -i com.brettbergin.drift.quicklook | grep -q drift; then
    echo "register.sh: the extension is still registered (another copy of the app?):" >&2
    pluginkit -m -v -i com.brettbergin.drift.quicklook >&2
    exit 1
  fi
  echo "Unregistered $APP"
else
  if [[ ! -d $QL ]]; then
    echo "register.sh: $APP has no Quick Look extension; build it with DRIFT_QUICKLOOK=1 (make register does)" >&2
    exit 1
  fi
  "$LSREGISTER" -f -R "$APP"
  pluginkit -a "$QL"
  pluginkit -m -v -i com.brettbergin.drift.quicklook
fi
