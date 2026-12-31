#!/usr/bin/env bash
# An app runs on the oldest macOS every binary in it runs on, so each
# one is built for the same macOS: the one Package.swift names
# (Scripts/macos-target.sh). This fails when the app's executable says
# another, when its Info.plist or its Quick Look extension's says
# another, or when any Drift-built Mach-O file (helpers, grammars,
# the extension) says another than the executable. Archives named after
# the app (libdrift.a) may hold objects for an older macOS, as Rust's
# own library does, and none for a newer one.
#
# Usage: Scripts/minos-check.sh [APP] [ARCHIVE...]   (default: build/drift.app)
set -euo pipefail
cd "$(dirname "$0")/.."

APP="${1:-build/drift.app}"
shift || true
TARGET="$(Scripts/macos-target.sh)"
problems=0

fail() {
  echo "minos-check: $*" >&2
  problems=$((problems + 1))
}

# The oldest macOS each load command in a Mach-O file says it needs, one
# per line: LC_BUILD_VERSION's minos, or the older
# LC_VERSION_MIN_MACOSX's version. An archive gives one per object.
minimums() {
  otool -l "$1" | awk '
    /cmd LC_BUILD_VERSION/ { build = 1; next }
    /cmd LC_VERSION_MIN_MACOSX/ { old = 1; next }
    /cmd / { build = 0; old = 0 }
    build && $1 == "minos" { print $2; build = 0 }
    old && $1 == "version" { print $2; old = 0 }'
}

# 14 and 14.0 are the same macOS.
same() { [[ ${1%.0} == "${2%.0}" ]]; }
# Whether $1 is a newer macOS than $2.
newer() { [[ $1 != "$2" && $(printf '%s\n%s\n' "$1" "$2" | sort -V | tail -n 1) == "$1" ]]; }

[[ -d $APP ]] || {
  echo "minos-check: $APP is not there" >&2
  exit 1
}
EXECUTABLE="$APP/Contents/MacOS/Drift"
APP_MIN="$(minimums "$EXECUTABLE" | sort -u)"
same "$APP_MIN" "$TARGET" || fail "$EXECUTABLE is built for macOS $APP_MIN, not $TARGET (Package.swift)"

while IFS= read -r -d '' plist; do
  said="$(plutil -extract LSMinimumSystemVersion raw "$plist" 2>/dev/null || echo none)"
  same "$said" "$TARGET" || fail "$plist says LSMinimumSystemVersion $said, not $TARGET"
done < <(find "$APP" -name Info.plist -path '*/Contents/Info.plist' -print0)

checked=0
while IFS= read -r -d '' file; do
  [[ $(file -b "$file") == *Mach-O* ]] || continue
  checked=$((checked + 1))
  while IFS= read -r minimum; do
    # The two upstream SDK binaries target macOS 13. They may support
    # older releases but must never raise the editor's deployment floor.
    case "$file" in
      "$APP/Contents/Helpers/copilot-runtime"|"$APP/Contents/Helpers/runtime.node")
        if same "$minimum" 13.0 && ! newer "$minimum" "$APP_MIN"; then continue; fi ;;
    esac
    same "$minimum" "$APP_MIN" || fail "${file#"$APP"/} is built for macOS $minimum, the app for $APP_MIN"
  done < <(minimums "$file" | sort -u)
  [[ -n $(minimums "$file") ]] || fail "${file#"$APP"/} says no macOS it needs"
done < <(find "$APP" -type f -print0)

for archive in "$@"; do
  while IFS= read -r minimum; do
    if newer "$minimum" "$TARGET"; then
      fail "$archive holds objects built for macOS $minimum, newer than $TARGET"
    fi
  done < <(minimums "$archive" | sort -u)
done

if ((problems > 0)); then
  echo "minos-check: $problems binaries or files not built for macOS $TARGET; the build sets MACOSX_DEPLOYMENT_TARGET from Package.swift (make, Scripts/macos-target.sh)" >&2
  exit 1
fi
echo "minos-check: $checked binaries in $APP, all compatible with macOS $TARGET"
