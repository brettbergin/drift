#!/usr/bin/env bash
# Real self-update round trips against a local feed. It installs drift
# 0.0.1 into build/update-check, puts signed releases beside it, and
# checks that the installed app:
#
#   A  updates itself to a newer signed release
#   B  refuses an archive that was changed after signing
#   C  refuses an archive signed with another key
#   D  refuses an archive that is not the version the feed claims
#   E  rolls back a release that cannot start
#   F  updates when it was started through LaunchServices (as from Finder)
#   G  never installs an older release
#
# The builds are release builds carrying a key made here and thrown away,
# and a feed that is a file. They update the way the button does, started
# from the command line (`Drift --update-now`).
#
# Test windows stay hidden and do not request activation. Nothing outside build/ is
# changed: the test apps keep their session and read their config there
# too, and the last check is that your own drift's were left alone.
# Usage: Scripts/check-update.sh   (or: make check-update)
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1

WORK="$(pwd)/build/update-check"
APP="$WORK/installed/drift.app"
FEED="$WORK/feed"
RESULT="$WORK/result"
rm -rf "$WORK"
mkdir -p "$FEED" "$WORK/installed"

# Where the test apps keep their session and look for their config. The
# updater's helper hands both on to the app it starts.
export DRIFT_SESSION_FILE="$WORK/state/session.json"
export DRIFT_CONFIG_DIR="$WORK/config"
OWN="$HOME/Library/Application Support/drift"
own_state() { find "$OWN" -exec stat -f '%N %m %z' {} + 2>/dev/null | cksum; }
OWN_BEFORE="$(own_state)"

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

scratch_folders() { find "$WORK/installed" -maxdepth 1 -name '.drift-update-*' | wc -l | tr -d ' '; }

quit_installed() {
  pkill -f "$APP/Contents/MacOS/Drift" 2>/dev/null
  for _ in $(seq 1 40); do
    pgrep -f "$APP/Contents/MacOS/Drift" >/dev/null || return 0
    sleep 0.1
  done
}

# build <version> <app>: a release build of that version that updates
# from this script's feed with this script's key.
build() {
  DRIFT_APP="$2" DRIFT_VERSION="$1" DRIFT_UPDATE_FEED="file://$FEED/drift.json" DRIFT_UPDATE_KEY="$PUBLIC" \
    DRIFT_UPDATE_TEST_FEED=1 Scripts/bundle.sh release >/dev/null || exit 1
}

# release <version> [broken]: build that version, zip it, sign the zip.
# A broken one has a program that exits at once in place of drift.
release() {
  local version="$1" out="$WORK/release-$1/drift.app"
  build "$version" "$out"
  if [[ ${2:-} == broken ]]; then
    cp /usr/bin/false "$out/Contents/MacOS/Drift"
    codesign --force --sign - "$out" >/dev/null 2>&1 || exit 1
  fi
  ditto -c -k --keepParent "$out" "$FEED/drift-$version.zip"
  manifest "$version" "$FEED/drift-$version.zip" "$WORK/signing.key" >"$FEED/manifest-$version.json"
}

# manifest <version> <zip> <key>: a manifest that offers the zip as that version.
manifest() {
  swift Scripts/sign-update.swift manifest "$1" "file://$2" "$(swift Scripts/sign-update.swift sign "$3" "$2")"
}

# offer <manifest>: make it what the feed says.
offer() { cp "$1" "$FEED/drift.json"; }

# update: run the installed app's updater; sets $code and $said.
update() {
  rm -f "$RESULT"
  said="$("$APP/Contents/MacOS/Drift" --update-now --update-result "$RESULT" 2>/dev/null)"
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
build 0.0.1 "$APP"
release 0.0.2
release 0.0.3 broken
release 0.0.4

echo "A. A newer signed release"
check "installed before" "$(installed_version)" "0.0.1"
offer "$FEED/manifest-0.0.2.json"
update
check "updater said" "$said" "update: installing 0.0.2 over 0.0.1"
check "updater exit" "$code" "0"
check "helper outcome" "$(outcome)" "updated 0.0.2"
check "installed after" "$(installed_version)" "0.0.2"
check "new version is running" "$(pgrep -f "$APP/Contents/MacOS/Drift" >/dev/null && echo yes || echo no)" "yes"
check "code signature of installed app" "$(codesign --verify --deep --strict "$APP" 2>&1 && echo valid)" "valid"
check "scratch folders left behind" "$(scratch_folders)" "0"
quit_installed

echo "B. An archive changed after signing"
cp "$FEED/drift-0.0.4.zip" "$FEED/tampered.zip"
printf 'X' | dd of="$FEED/tampered.zip" bs=1 seek=4096 conv=notrunc 2>/dev/null
sed "s|drift-0.0.4.zip|tampered.zip|" "$FEED/manifest-0.0.4.json" >"$FEED/manifest-tampered.json"
offer "$FEED/manifest-tampered.json"
update
check "updater exit" "$code" "20"
check "updater said" "$said" "update: The update was refused: its signature is not valid."
check "installed after" "$(installed_version)" "0.0.2"
check "scratch folders left behind" "$(scratch_folders)" "0"

echo "C. An archive signed with another key"
manifest 0.0.4 "$FEED/drift-0.0.4.zip" "$WORK/other.key" >"$FEED/manifest-otherkey.json"
offer "$FEED/manifest-otherkey.json"
update
check "updater exit" "$code" "20"
check "updater said" "$said" "update: The update was refused: its signature is not valid."
check "installed after" "$(installed_version)" "0.0.2"

echo "D. An archive that is not the version the feed claims"
manifest 0.0.9 "$FEED/drift-0.0.4.zip" "$WORK/signing.key" >"$FEED/manifest-mislabeled.json"
offer "$FEED/manifest-mislabeled.json"
update
check "updater exit" "$code" "20"
check "updater said" "$said" "update: The update was refused: the unpacked app is not drift 0.0.9."
check "installed after" "$(installed_version)" "0.0.2"
check "scratch folders left behind" "$(scratch_folders)" "0"

echo "E. A release that cannot start"
offer "$FEED/manifest-0.0.3.json"
update
check "updater exit" "$code" "0"
check "helper outcome" "$(outcome)" "rolled-back"
check "installed after" "$(installed_version)" "0.0.2"
sleep 1
check "old version is running again" "$(pgrep -f "$APP/Contents/MacOS/Drift" >/dev/null && echo yes || echo no)" "yes"
check "scratch folders left behind" "$(scratch_folders)" "0"
quit_installed

echo "F. Started through LaunchServices"
offer "$FEED/manifest-0.0.4.json"
rm -f "$RESULT"
open -g -n --env "DRIFT_SESSION_FILE=$DRIFT_SESSION_FILE" --env "DRIFT_CONFIG_DIR=$DRIFT_CONFIG_DIR" \
  "$APP" --args --update-now --update-result "$RESULT"
check "helper outcome" "$(outcome)" "updated 0.0.4"
check "installed after" "$(installed_version)" "0.0.4"
quit_installed

echo "G. An older release"
offer "$FEED/manifest-0.0.2.json"
update
check "updater exit" "$code" "10"
check "updater said" "$said" "update: up to date (installed 0.0.4)"
check "installed after" "$(installed_version)" "0.0.4"

quit_installed
rm -f "$WORK/signing.key" "$WORK/other.key"

echo "Your own drift"
check "its session and settings were left alone" "$(own_state)" "$OWN_BEFORE"
check "the test apps kept theirs under build/" "$([[ -f $WORK/state/updates.json ]] && echo yes || echo no)" "yes"

if ((failures)); then
  echo "$failures check(s) failed"
  exit 1
fi
echo "All checks passed"
