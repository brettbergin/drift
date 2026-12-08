#!/usr/bin/env bash
# The Linux app's smoke run (make linux-smoke, docs/linux.md): start the
# built app on a file under a virtual display, type into it, save, and
# check what reached the disk; then write a picture of the window.
#
#   Scripts/linux-smoke.sh BINARY OUT_DIR
#
# Needs Xvfb, xdotool and dbus-launch (Debian/Ubuntu: xvfb xdotool dbus-x11).
# Nothing here touches the person's own display or settings: the app runs
# on a display of its own with a settings folder of its own.
set -euo pipefail

binary=$(realpath "$1")
out=$(realpath -m "$2")
mkdir -p "$out"
work=$(mktemp -d)
trap 'kill "${app:-0}" "${xvfb:-0}" 2>/dev/null || true; rm -rf "$work"' EXIT

export LANG=C.UTF-8 LC_ALL=C.UTF-8
export DRIFT_CONFIG_DIR="$work/config" GTK_A11Y=none
display=":$((90 + RANDOM % 100))"
Xvfb "$display" -screen 0 1280x860x24 -nolisten tcp >/dev/null 2>&1 &
xvfb=$!
export DISPLAY="$display"
sleep 1

file="$work/hello.rs"
printf 'fn main() {\n    println!("hi");\n}\n' >"$file"
dbus-launch --exit-with-session "$binary" "$file" >"$out/smoke.log" 2>&1 &
app=$!

# Waits for the window, by its title.
for _ in $(seq 50); do
    xdotool search --name "hello.rs" >/dev/null 2>&1 && break
    sleep 0.2
done
xdotool search --name "hello.rs" >/dev/null || { echo "linux-smoke: no window" >&2; exit 1; }
sleep 0.5

xdotool key --delay 40 ctrl+End
xdotool type --delay 30 'let s = "é😀";'
xdotool key --delay 40 Return
xdotool type --delay 30 'xy'
xdotool key --delay 40 BackSpace shift+Home ctrl+c End ctrl+v ctrl+s
sleep 0.5

expected=$(printf 'fn main() {\n    println!("hi");\n}\nlet s = "é😀";\nxx')
if [[ "$(cat "$file")" != "$expected" ]]; then
    echo "linux-smoke: the saved file is not what was typed:" >&2
    cat -A "$file" >&2
    exit 1
fi

# Split Right: the new pane is another view of the same document, its
# caret where the first one's was; what is typed there is saved the same.
xdotool key --delay 60 ctrl+backslash
sleep 0.3
xdotool type --delay 30 '!'
xdotool key --delay 40 ctrl+s
sleep 0.5
if [[ "$(cat "$file")" != "$expected!" ]]; then
    echo "linux-smoke: what was typed in the split pane was not saved:" >&2
    cat -A "$file" >&2
    exit 1
fi
xdotool key --delay 40 ctrl+z ctrl+z
sleep 0.3
import -window root -crop 1100x760+0+0 "$out/linux-smoke.png" 2>/dev/null || true

# Settings are read live (docs/config.md): a theme named in config.toml
# while the window is open repaints it. GitHub Light's background is white.
mkdir -p "$DRIFT_CONFIG_DIR"
printf '[appearance]\ntheme_light = "GitHub Light"\ntheme_dark = "GitHub Light"\n' \
    >"$DRIFT_CONFIG_DIR/config.toml"
sleep 1
pixel=$(import -window root -crop 1x1+600+400 txt:- 2>/dev/null | tail -1)
if [[ "$pixel" != *"#FFFFFF"* ]]; then
    echo "linux-smoke: config.toml was not taken in live: $pixel" >&2
    exit 1
fi
echo "linux-smoke: typed, saved, split, and read back, and settings taken in live; picture in $out/linux-smoke.png"
