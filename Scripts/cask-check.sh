#!/usr/bin/env bash
# Holds Scripts/cask.sh and Casks/drift.rb to what they say (make
# cask-check): a made-up disk image is written into a copy of the cask,
# and only its version and sha256 lines change; what is not a version, a
# disk image or a cask is refused and nothing is written. Where ruby is,
# the cask is checked as Ruby. The cask in the repository is not touched.
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
  echo "cask-check: $*" >&2
  exit 1
}

cask="$work/drift.rb"
cp "$here/Casks/drift.rb" "$cask"
printf 'not a disk image, but it has a sum' >"$work/drift-9.8.7.dmg"
if command -v sha256sum >/dev/null; then
  sum=$(sha256sum "$work/drift-9.8.7.dmg" | cut -d' ' -f1)
else
  sum=$(shasum -a 256 "$work/drift-9.8.7.dmg" | cut -d' ' -f1)
fi

"$here/Scripts/cask.sh" v9.8.7 "$work/drift-9.8.7.dmg" "$cask" >/dev/null
grep -qxF '  version "9.8.7"' "$cask" || fail "the version was not written"
grep -qxF "  sha256 \"$sum\"" "$cask" || fail "the sha256 was not written"
# Nothing else changed.
changed=$(diff "$here/Casks/drift.rb" "$cask" | grep -c '^>' || true)
[[ $changed == 2 ]] || fail "$changed lines changed, not the two"
# The address is made from the version, so it follows.
grep -qF 'releases/download/v#{version}/drift-#{version}.dmg' "$cask" || fail "the url does not follow the version"

# Again: nothing changes, and it says so.
cp "$cask" "$work/once.rb"
"$here/Scripts/cask.sh" 9.8.7 "$work/drift-9.8.7.dmg" "$cask" | grep -q already || fail "writing it again did not say it was there"
cmp -s "$cask" "$work/once.rb" || fail "writing it again changed it"

# Refused, and nothing written.
refused() { # refused STATUS ARGUMENTS...
  local wanted=$1 status=0
  shift
  "$here/Scripts/cask.sh" "$@" >/dev/null 2>&1 || status=$?
  [[ $status == "$wanted" ]] || fail "cask.sh $* exited $status, not $wanted"
  cmp -s "$cask" "$work/once.rb" || fail "cask.sh $* wrote the cask"
}
refused 64 latest "$work/drift-9.8.7.dmg" "$cask"
refused 64 '1.0"; system "true' "$work/drift-9.8.7.dmg" "$cask"
refused 66 9.8.8 "$work/none.dmg" "$cask"
refused 64 9.8.8
: >"$work/empty.dmg"
refused 66 9.8.8 "$work/empty.dmg" "$cask"
grep -v '^  sha256 ' "$cask" >"$work/broken.rb"
cp "$work/broken.rb" "$work/broken-once.rb"
status=0
"$here/Scripts/cask.sh" 9.8.8 "$work/drift-9.8.7.dmg" "$work/broken.rb" >/dev/null 2>&1 || status=$?
[[ $status == 65 ]] || fail "a cask without a sha256 line exited $status, not 65"
cmp -s "$work/broken.rb" "$work/broken-once.rb" || fail "a cask without a sha256 line was written"

# The cask in the repository: a version, a sum of the right length, and Ruby.
grep -qE '^  version "[0-9]+(\.[0-9]+)+"$' "$here/Casks/drift.rb" || fail "Casks/drift.rb has no version"
grep -qE '^  sha256 "[0-9a-f]{64}"$' "$here/Casks/drift.rb" || fail "Casks/drift.rb has no sha256"
# The `drift` command it links is where Scripts/bundle.sh puts the
# launcher in the app.
grep -qxF '  binary "#{appdir}/drift.app/Contents/Resources/drift"' "$here/Casks/drift.rb" ||
  fail "Casks/drift.rb does not link the drift command from Contents/Resources/drift"
# shellcheck disable=SC2016 # bundle.sh's own words, $APP and all
grep -qF 'Scripts/drift "$APP/Contents/Resources/drift"' "$here/Scripts/bundle.sh" ||
  fail "Scripts/bundle.sh does not put the drift command at Contents/Resources/drift"
if command -v ruby >/dev/null; then
  ruby -c "$here/Casks/drift.rb" >/dev/null || fail "Casks/drift.rb is not Ruby"
  ruby -c "$cask" >/dev/null || fail "the cask as written is not Ruby"
else
  echo "cask-check: no ruby here, so the cask was not checked as Ruby"
fi
echo "cask-check: ok"
