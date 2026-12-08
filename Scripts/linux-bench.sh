#!/usr/bin/env bash
# Measure drift for Linux against its limits and fail if it misses one
# (make linux-bench, docs/linux.md): the Mac's make bench for the GTK app.
# The editor on a 100,000-line file: a window scrolls, jumps and types by
# itself, then another does the same with soft wrap on, in a window narrow
# enough that most lines take two rows or more. Then the Markdown preview
# of a megabyte, made twenty-one times; then, with no window, the file
# finder over half a million paths, the search of a folder of a gigabyte,
# the index of what twenty thousand files define, and a look for flows
# over twelve thousand (the first run writes those folders under
# build/bench, about 1.4 GB, and needs the grammars: make grammars). The
# limits are in linux/crates/drift-shell/src/bench.rs, for a release
# build under the virtual display this runs on; other load shows up in
# the numbers.
#
#   Scripts/linux-bench.sh BINARY [--no-limits]
#
# Needs Xvfb and dbus-launch (Debian/Ubuntu: xvfb dbus-x11). Nothing here
# touches the person's own display or settings.
set -euo pipefail
cd "$(dirname "$0")/.."

binary=$(realpath "$1")
shift
files="build/bench"
if [[ ! -f $files/source-100k.py ]]; then
    python3 Scripts/bench-files.py "$files" >/dev/null
fi
work=$(mktemp -d)
trap 'kill "${xvfb:-0}" 2>/dev/null || true; rm -rf "$work"' EXIT

export LANG=C.UTF-8 LC_ALL=C.UTF-8 GTK_A11Y=none
# Its own display, even from a desktop session: X11, never Wayland.
export GDK_BACKEND=x11
unset WAYLAND_DISPLAY
export DRIFT_CONFIG_DIR="$work/config" XDG_STATE_HOME="$work/state"
export DRIFT_SESSION_FILE="$work/state/session.json"
display=":$((90 + RANDOM % 100))"
Xvfb "$display" -screen 0 1600x1000x24 -nolisten tcp >/dev/null 2>&1 &
xvfb=$!
export DISPLAY="$display"
sleep 1

status=0
dbus-launch --exit-with-session "$binary" --benchmark "$files/source-100k.py" \
    --report "$files/linux-report.json" "$@" || status=1
echo "with soft wrap:"
dbus-launch --exit-with-session "$binary" --benchmark "$files/source-100k.py" \
    --report "$files/linux-report-wrap.json" --wrap "$@" || status=1
echo "the Markdown preview:"
dbus-launch --exit-with-session "$binary" --benchmark-preview "$files/preview-1mb.md" \
    --report "$files/linux-report-preview.json" "$@" || status=1
echo "the finder, the search, the index and flows:"
"$binary" --benchmark-folders "$files" "$@" || status=1
exit "$status"
