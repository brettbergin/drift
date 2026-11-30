#!/usr/bin/env bash
# M0 spike (docs/spikes/update.md): real self-update round trips against a
# local feed. It installs drift 0.0.1 into build/update-spike, publishes
# signed releases beside it, and checks that the installed app:
#
#   A  updates itself to a newer signed release
#   B  refuses an archive that was changed after signing
#   C  refuses an archive signed with another key
#   D  refuses an archive that is not the version the feed claims
#   E  rolls back a release that cannot start
#   F  updates when it was started through LaunchServices (as from Finder)
#   G  never installs an older release
#
# Windows open and close while it runs. Nothing outside build/ is changed,
# except that the test copy's Quick Look extension is registered for the
# duration (to see whether it survives an update) and removed at the end.
# Usage: Scripts/spike-update.sh
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1

# Every build here carries the Quick Look extension, to see whether macOS
# keeps up with it across an update.
export DRIFT_QUICKLOOK=1

WORK="$(pwd)/build/update-spike"
APP="$WORK/installed/drift.app"
FEED="$WORK/feed"
RESULT="$WORK/result"
rm -rf "$WORK"
mkdir -p "$FEED" "$WORK/installed"

failures=0
check() { # check <what> <actual> <expected>
  if [[ $2 == "$3" ]]; then
    printf '  ok    %s: %s\n' "$1" "$2"
  else
    printf '  FAIL  %s: got "%s", expected "%s"\n' "$1" "$2" "$3"
    failures=$((failures + 1))
  fi
}

installed_version() { plutil -extract CFBundleShortVersionString raw "$APP/Contents/Info.plist"; }

quit_installed() {
  pkill -f "$APP/Contents/MacOS/Drift" 2>/dev/null
  for _ in $(seq 1 40); do
    pgrep -f "$APP/Contents/MacOS/Drift" >/dev/null || return 0
    sleep 0.1
  done
}

# release <version> [fail]: build that version, zip it, sign the zip.
release() {
  local version="$1" out="$WORK/release-$1/drift.app"
  DRIFT_APP="$out" DRIFT_VERSION="$version" DRIFT_FAIL_ON_LAUNCH="${2:-}" Scripts/bundle.sh release >/dev/null || exit 1
  ditto -c -k --keepParent "$out" "$FEED/drift-$version.zip"
  manifest "$version" "$FEED/drift-$version.zip" "$WORK/signing.key" >"$FEED/manifest-$version.json"
}

# manifest <version> <zip> <key>: a feed that offers the zip as that version.
manifest() {
  printf '{"version": "%s", "archive": "file://%s", "signature": "%s", "notes": "spike"}\n' \
    "$1" "$2" "$(swift Scripts/sign-update.swift sign "$3" "$2")"
}

# update <feed file>: run the installed app's updater; sets $code and $said.
update() {
  rm -f "$RESULT"
  said="$("$APP/Contents/MacOS/Drift" --update-from "file://$1" --update-key "$PUBLIC" --update-result "$RESULT" 2>&1)"
  code=$?
}

# outcome: what the helper reported, once it has finished.
outcome() {
  for _ in $(seq 1 300); do
    [[ -f $RESULT ]] && { cat "$RESULT"; return; }
    sleep 0.1
  done
  echo "(the helper never reported)"
}

echo "Building and signing releases..."
PUBLIC="$(swift Scripts/sign-update.swift keygen "$WORK/signing.key")" || exit 1
swift Scripts/sign-update.swift keygen "$WORK/other.key" >/dev/null || exit 1
DRIFT_APP="$APP" Scripts/bundle.sh release >/dev/null || exit 1
release 0.0.2
release 0.0.3 1
release 0.0.4
Scripts/register.sh "$APP" >/dev/null

echo "A. A newer signed release"
check "installed before" "$(installed_version)" "0.0.1"
update "$FEED/manifest-0.0.2.json"
check "updater exit" "$code" "0"
check "helper outcome" "$(outcome)" "updated 0.0.2"
check "installed after" "$(installed_version)" "0.0.2"
check "new version is running" "$(pgrep -f "$APP/Contents/MacOS/Drift" >/dev/null && echo yes || echo no)" "yes"
check "code signature of installed app" "$(codesign --verify --deep --strict "$APP" 2>&1 && echo valid)" "valid"
check "scratch folders left behind" "$(find "$WORK/installed" -maxdepth 1 -name '.drift-update-*' | wc -l | tr -d ' ')" "0"
echo "  note  quarantine attribute on installed app: $(xattr -p com.apple.quarantine "$APP" 2>/dev/null || echo none)"
echo "  note  Quick Look extension as macOS sees it: $(pluginkit -m -v -i com.brettbergin.drift.quicklook | head -1 | sed 's/^ *//')"
quit_installed

echo "B. An archive changed after signing"
cp "$FEED/drift-0.0.4.zip" "$FEED/tampered.zip"
printf 'X' | dd of="$FEED/tampered.zip" bs=1 seek=4096 conv=notrunc 2>/dev/null
sed "s|drift-0.0.4.zip|tampered.zip|" "$FEED/manifest-0.0.4.json" >"$FEED/manifest-tampered.json"
update "$FEED/manifest-tampered.json"
check "updater exit" "$code" "20"
check "updater said" "$said" "update: refused, the archive's signature is not valid"
check "installed after" "$(installed_version)" "0.0.2"

echo "C. An archive signed with another key"
manifest 0.0.4 "$FEED/drift-0.0.4.zip" "$WORK/other.key" >"$FEED/manifest-otherkey.json"
update "$FEED/manifest-otherkey.json"
check "updater exit" "$code" "20"
check "installed after" "$(installed_version)" "0.0.2"

echo "D. An archive that is not the version the feed claims"
manifest 0.0.9 "$FEED/drift-0.0.4.zip" "$WORK/signing.key" >"$FEED/manifest-mislabeled.json"
update "$FEED/manifest-mislabeled.json"
check "updater exit" "$code" "21"
check "updater said" "$said" "update: refused, the unpacked app is not drift 0.0.9"
check "installed after" "$(installed_version)" "0.0.2"
check "scratch folders left behind" "$(find "$WORK/installed" -maxdepth 1 -name '.drift-update-*' | wc -l | tr -d ' ')" "0"

echo "E. A release that cannot start"
update "$FEED/manifest-0.0.3.json"
check "updater exit" "$code" "0"
check "helper outcome" "$(outcome)" "rolled-back"
check "installed after" "$(installed_version)" "0.0.2"
sleep 1
check "old version is running again" "$(pgrep -f "$APP/Contents/MacOS/Drift" >/dev/null && echo yes || echo no)" "yes"
quit_installed

echo "F. Started through LaunchServices"
rm -f "$RESULT"
open -n "$APP" --args --update-from "file://$FEED/manifest-0.0.4.json" --update-key "$PUBLIC" --update-result "$RESULT"
check "helper outcome" "$(outcome)" "updated 0.0.4"
check "installed after" "$(installed_version)" "0.0.4"
echo "  note  Quick Look extension as macOS sees it: $(pluginkit -m -v -i com.brettbergin.drift.quicklook | head -1 | sed 's/^ *//')"
quit_installed

echo "G. An older release"
update "$FEED/manifest-0.0.2.json"
check "updater exit" "$code" "10"
check "updater said" "$said" "update: up to date (installed 0.0.4, offered 0.0.2)"
check "installed after" "$(installed_version)" "0.0.4"

quit_installed
Scripts/register.sh --remove "$APP" >/dev/null
rm -f "$WORK/signing.key" "$WORK/other.key"

if ((failures)); then
  echo "$failures check(s) failed"
  exit 1
fi
echo "All checks passed"
