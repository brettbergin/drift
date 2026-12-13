#!/usr/bin/env bash
# The Linux app's smoke run (make linux-smoke, docs/linux.md): start the
# built app on a file under a virtual display, type into it, save, and
# check what reached the disk; then write a picture of the window; then
# run a command from the palette and open a file from the finder.
#
#   Scripts/linux-smoke.sh BINARY OUT_DIR
#
# On a folder: its tree opens a file, a search finds it, the changes panel
# stages one, Duplicate copies one, and `drift --add` puts a second folder
# in the window, which the file finder looks through.
#
# Then a Markdown file's preview: Ctrl+Shift+V opens it beside the file, it
# shows what is typed before it is saved, and what it shows is copied back.
#
# Last, the control socket: `drift ctl` asks the drift that is running, a
# feature made by `make feature` adds a command that `drift ctl` runs and
# marks a saved file, and `drift --wait` returns once its file's tab closes.
#
# Needs Xvfb, xdotool and dbus-launch (Debian/Ubuntu: xvfb xdotool dbus-x11).
# Nothing here touches the person's own display or settings: the app runs
# on a display of its own with a settings folder of its own.
set -euo pipefail

# Each wait here is how long the app takes on a laptop. DRIFT_SMOKE_PACE
# makes every one that many times as long, for a slower machine (the CI
# agents, 3).
pace=${DRIFT_SMOKE_PACE:-1}
pause() { sleep "$(awk -v s="$1" -v p="$pace" 'BEGIN { print s * p }')"; }

binary=$(realpath "$1")
[[ -x "$(dirname "$binary")/drift-chat" ]] || {
    echo "linux-smoke: the editor cannot find its chat helper" >&2
    exit 1
}
out=$(realpath -m "$2")
mkdir -p "$out"
work=$(mktemp -d)
# Only what was started is stopped: `kill 0` would be this script's whole
# process group, the script and whatever reads its output among them.
stop() {
    local pid
    for pid in "${feature:-}" "${app:-}" "${bus:-}" "${xvfb:-}"; do
        if [[ -n $pid ]]; then kill "$pid" 2>/dev/null || true; fi
    done
    rm -rf "$work"
}
trap stop EXIT

export LANG=C.UTF-8 LC_ALL=C.UTF-8
export DRIFT_CONFIG_DIR="$work/config" XDG_STATE_HOME="$work/state" GTK_A11Y=none
# The session is kept here, and forgotten before each start but the one
# that brings it back.
export DRIFT_SESSION_FILE="$work/state/session.json"
# GTK tries Wayland first, and finds the person's own session through
# $XDG_RUNTIME_DIR/wayland-0 even with WAYLAND_DISPLAY unset (as over
# ssh): the window would open on their desktop, not on this display.
unset WAYLAND_DISPLAY
export GDK_BACKEND=x11
display=":$((90 + RANDOM % 100))"
Xvfb "$display" -screen 0 1280x860x24 -nolisten tcp >/dev/null 2>&1 &
xvfb=$!
export DISPLAY="$display"
pause 1

file="$work/hello.rs"
printf 'fn main() {\n    println!("hi");\n}\n' >"$file"
rm -rf "$work/state"
dbus-launch --exit-with-session "$binary" "$file" >"$out/smoke.log" 2>&1 &
app=$!

# Waits for the window, by its title.
for _ in $(seq 50); do
    xdotool search --name "hello.rs" >/dev/null 2>&1 && break
    pause 0.2
done
xdotool search --name "hello.rs" >/dev/null || { echo "linux-smoke: no window" >&2; exit 1; }
# The title is set before the window is shown, and on a slow machine keys
# sent before it is shown and has the keyboard go nowhere. There is no
# window manager here to give it the keyboard, so it is given it.
window=$(timeout 20 xdotool search --sync --onlyvisible --name "hello.rs" | head -1)
[[ -n "$window" ]] || { echo "linux-smoke: the window was not shown" >&2; exit 1; }
xdotool windowfocus --sync "$window"
pause 0.5

xdotool key --delay 40 ctrl+End
# é and 😀 are on no key: xdotool would map each to a spare key for a
# moment, which a slow app reads after the moment has passed. They are
# typed as GTK's input method takes any character, Ctrl+Shift+U and its
# code, so every key pressed is one the keyboard has.
xdotool type --delay 30 'let s = "'
xdotool key --delay 40 ctrl+shift+u e 9 space ctrl+shift+u 1 f 6 0 0 space
xdotool type --delay 30 '";'
xdotool key --delay 40 Return
xdotool type --delay 30 'xy'
xdotool key --delay 40 BackSpace shift+Home ctrl+c End ctrl+v ctrl+s
pause 0.5

expected=$(printf 'fn main() {\n    println!("hi");\n}\nlet s = "é😀";\nxx')
if [[ "$(cat "$file")" != "$expected" ]]; then
    echo "linux-smoke: the saved file is not what was typed:" >&2
    cat -A "$file" >&2
    exit 1
fi

# Split Right: the new pane is another view of the same document, its
# caret where the first one's was; what is typed there is saved the same.
xdotool key --delay 60 ctrl+d
pause 0.3
xdotool type --delay 30 '!'
xdotool key --delay 40 ctrl+s
pause 0.5
if [[ "$(cat "$file")" != "$expected!" ]]; then
    echo "linux-smoke: what was typed in the split pane was not saved:" >&2
    cat -A "$file" >&2
    exit 1
fi
xdotool key --delay 40 ctrl+z ctrl+z
pause 0.3
import -window root -crop 1100x760+0+0 "$out/linux-smoke.png" 2>/dev/null || true

# Settings are read live (docs/config.md): a theme named in config.toml
# while the window is open repaints it. GitHub Light's background is white.
mkdir -p "$DRIFT_CONFIG_DIR"
printf '[appearance]\ntheme_light = "GitHub Light"\ntheme_dark = "GitHub Light"\n' \
    >"$DRIFT_CONFIG_DIR/config.toml"
pause 1
pixel=$(import -window root -crop 1x1+600+400 txt:- 2>/dev/null | tail -1)
if [[ "$pixel" != *"#FFFFFF"* ]]; then
    echo "linux-smoke: config.toml was not taken in live: $pixel" >&2
    exit 1
fi

# The command palette runs a command by its name. The list is filtered a
# moment after what is typed, so Return waits for it; sooner, it runs the
# first command of the whole list. The command runs once the palette has
# closed, which on a slow machine can be after a Ctrl+S sent at once, so
# Ctrl+S is sent until the file shows it or the time is up.
xdotool key --delay 40 ctrl+Home ctrl+shift+p
pause 0.5
xdotool type --delay 30 'toggle comment'
pause 0.5
xdotool key --delay 40 Return
for _ in $(seq 20); do
    pause 0.3
    xdotool key --delay 40 ctrl+s
    pause 0.2
    [[ "$(head -n 1 "$file")" == "// fn main() {" ]] && break
done
if [[ "$(head -n 1 "$file")" != "// fn main() {" ]]; then
    echo "linux-smoke: the palette did not run Toggle Comment:" >&2
    head -n 1 "$file" | cat -A >&2
    echo "linux-smoke: the windows there are:" >&2
    xdotool search --onlyvisible --name '' getwindowname %@ >&2 2>/dev/null || true
    echo "linux-smoke: what the app said:" >&2
    tail -n 20 "$out/smoke.log" >&2 || true
    exit 1
fi

# Use Selection for Find takes the first line as what Find Next looks for,
# with no bar; from the end, Find Next goes round to it, and what is typed
# takes its place.
xdotool key --delay 40 ctrl+Home shift+End ctrl+e ctrl+End ctrl+g
pause 0.3
xdotool type --delay 30 'found'
xdotool key --delay 40 ctrl+s
pause 0.5
if [[ "$(head -n 1 "$file")" != "found" ]]; then
    echo "linux-smoke: Use Selection for Find and Find Next did not find the first line:" >&2
    head -n 1 "$file" | cat -A >&2
    exit 1
fi

# The file finder opens a file of the folder by some of its name.
printf 'other\n' >"$work/other.txt"
xdotool key --delay 40 ctrl+p
pause 0.5
xdotool type --delay 30 'othtx'
pause 0.5
xdotool key --delay 40 Return
for _ in $(seq 25); do
    xdotool search --name "other.txt" >/dev/null 2>&1 && break
    pause 0.2
done
xdotool search --name "other.txt" >/dev/null || {
    echo "linux-smoke: the file finder did not open other.txt" >&2
    exit 1
}
# Move Tab to New Window: the tab showing, other.txt, becomes a window of
# its own, and hello.rs's window stays.
xdotool key --delay 40 ctrl+shift+p
pause 0.5
xdotool type --delay 30 'move tab to new window'
pause 0.5
xdotool key --delay 40 Return
for _ in $(seq 25); do
    [[ "$(xdotool search --name ' - drift' | wc -l)" -ge 2 ]] && break
    pause 0.2
done
if ! xdotool search --name "^other.txt - drift" >/dev/null || ! xdotool search --name "^hello.rs" >/dev/null; then
    echo "linux-smoke: Move Tab to New Window did not make a window of other.txt:" >&2
    xdotool search --name " - drift" getwindowname %@ >&2 || true
    exit 1
fi
echo "linux-smoke: typed, saved and read back, settings taken in live, split, a command run from the palette, a find from the selection, a file opened from the finder and moved to a window of its own; picture in $out/linux-smoke.png"

# The folder tree: a folder named on the command line opens with its tree,
# and a click on a file's row opens the file in the window.
kill "$app" 2>/dev/null || true
wait "$app" 2>/dev/null || true
folder="$work/tree"
mkdir -p "$folder/src"
printf 'tree\n' >"$folder/only.txt"
printf 'fn f() {}\n' >"$folder/src/lib.rs"
# A Makefile whose target Run Task runs, below.
printf 'smoke:\n\t@echo ran >ran.txt\n' >"$folder/Makefile"
# A repository with src/lib.rs committed and only.txt new, for the changes
# panel below; git runs with no settings of the person's.
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
git -C "$folder" init -q
git -C "$folder" add src/lib.rs Makefile
git -C "$folder" -c user.name=smoke -c user.email=smoke@example.com commit -qm first
rm -rf "$work/state"
# A session bus of its own that a second `drift --add` (below) reaches too.
eval "$(dbus-launch --sh-syntax)"
bus=$DBUS_SESSION_BUS_PID
"$binary" "$folder" >"$out/smoke-tree.log" 2>&1 &
app=$!
for _ in $(seq 50); do
    xdotool search --name " - drift" >/dev/null 2>&1 && break
    pause 0.2
done
window=$(xdotool search --name " - drift" | head -1)
[[ -n "$window" ]] || { echo "linux-smoke: no window on the folder" >&2; exit 1; }
pause 0.8
# Rows: src, Makefile, then only.txt, from the top of the tree under the
# header and menu bars.
xdotool mousemove --window "$window" 90 127 click 1
for _ in $(seq 25); do
    xdotool search --name "only.txt" >/dev/null 2>&1 && break
    pause 0.2
done
xdotool search --name "only.txt" >/dev/null || { echo "linux-smoke: a click in the tree opened nothing" >&2; exit 1; }
pause 0.3
import -window root -crop 1100x760+0+0 "$out/linux-smoke-tree.png" 2>/dev/null || true
echo "linux-smoke: a folder's tree opened a file on a click; picture in $out/linux-smoke-tree.png"

# Search in files: Ctrl+Shift+F puts the search panel where the tree was;
# what is typed is searched, and Return shows the first match's file.
xdotool key --delay 60 ctrl+shift+f
pause 0.4
xdotool type --delay 30 'fn f()'
pause 1
xdotool key --delay 60 Return
for _ in $(seq 25); do
    xdotool search --name "lib.rs" >/dev/null 2>&1 && break
    pause 0.2
done
xdotool search --name "lib.rs" >/dev/null || { echo "linux-smoke: a search opened nothing" >&2; exit 1; }
pause 0.3
import -window root -crop 1100x760+0+0 "$out/linux-smoke-search.png" 2>/dev/null || true
echo "linux-smoke: a search in files showed its match; picture in $out/linux-smoke-search.png"

# The changes panel: Show Changes puts the keyboard on the first file
# changed, only.txt, which Space stages.
xdotool key --delay 60 ctrl+alt+shift+g
pause 1
xdotool key --delay 60 space
for _ in $(seq 25); do
    [[ "$(git -C "$folder" status --porcelain)" == "A  only.txt" ]] && break
    pause 0.2
done
[[ "$(git -C "$folder" status --porcelain)" == "A  only.txt" ]] || {
    echo "linux-smoke: Space in the changes panel did not stage only.txt:" >&2
    git -C "$folder" status --porcelain >&2
    exit 1
}
import -window root -crop 1100x760+0+0 "$out/linux-smoke-changes.png" 2>/dev/null || true
echo "linux-smoke: the changes panel staged a file; picture in $out/linux-smoke-changes.png"

# git's marks: a line typed into lib.rs (in front since the search) is a
# change of its own, which Stage Change stages from the editor, saving the
# file first.
xdotool mousemove --window "$window" 700 300 click 1
pause 0.3
xdotool key --delay 40 ctrl+End
xdotool type --delay 30 'fn g() {}'
pause 0.5
xdotool key --delay 60 ctrl+shift+p
pause 0.5
xdotool type --delay 30 'stage change'
pause 0.5
xdotool key --delay 60 Return
for _ in $(seq 25); do
    git -C "$folder" diff --cached --name-only | grep -qx src/lib.rs && break
    pause 0.2
done
git -C "$folder" diff --cached --name-only | grep -qx src/lib.rs || {
    echo "linux-smoke: Stage Change did not stage the line typed in src/lib.rs:" >&2
    git -C "$folder" status --porcelain >&2
    exit 1
}
import -window root -crop 1100x760+0+0 "$out/linux-smoke-stage-change.png" 2>/dev/null || true
echo "linux-smoke: Stage Change staged a line typed; picture in $out/linux-smoke-stage-change.png"

# Run Task: Ctrl+Shift+B lists the Makefile's targets; the one chosen runs
# in the folder, its output in the panel under the panes, with the
# breadcrumbs over them.
xdotool key --delay 60 ctrl+shift+b
pause 0.6
xdotool type --delay 30 'make smoke'
pause 0.5
xdotool key --delay 60 Return
for _ in $(seq 25); do
    [[ "$(cat "$folder/ran.txt" 2>/dev/null)" == "ran" ]] && break
    pause 0.2
done
[[ "$(cat "$folder/ran.txt" 2>/dev/null)" == "ran" ]] || {
    echo "linux-smoke: Run Task did not run the Makefile's target" >&2
    exit 1
}
pause 0.5
import -window root -crop 1100x760+0+0 "$out/linux-smoke-task.png" 2>/dev/null || true
echo "linux-smoke: Run Task ran a Makefile target; picture in $out/linux-smoke-task.png"

# The tree's commands: Duplicate copies what is selected in the tree (the
# file in front, only.txt) beside itself.
xdotool key --delay 60 ctrl+shift+e ctrl+shift+p
pause 0.5
xdotool type --delay 30 'duplicate'
pause 0.5
xdotool key --delay 60 Return
for _ in $(seq 25); do
    [[ -f "$folder/only copy.txt" ]] && break
    pause 0.2
done
[[ "$(cat "$folder/only copy.txt" 2>/dev/null)" == "tree" ]] || {
    echo "linux-smoke: Duplicate did not copy only.txt beside itself" >&2
    ls "$folder" >&2
    exit 1
}

# Several folders: `drift --add` puts another folder in the window in
# front, and the file finder looks through both.
second="$work/second"
mkdir -p "$second"
printf 'second\n' >"$second/elsewhere.md"
timeout 20 "$binary" --add "$second" >>"$out/smoke-tree.log" 2>&1
pause 1
xdotool key --delay 60 ctrl+p
pause 0.5
xdotool type --delay 30 'elsewh'
pause 0.5
xdotool key --delay 40 Return
for _ in $(seq 25); do
    xdotool search --name "elsewhere.md" >/dev/null 2>&1 && break
    pause 0.2
done
xdotool search --name "elsewhere.md" >/dev/null || {
    echo "linux-smoke: a folder added with --add was not looked through" >&2
    exit 1
}
import -window root -crop 1100x760+0+0 "$out/linux-smoke-folders.png" 2>/dev/null || true
echo "linux-smoke: Duplicate copied a file, and a folder added with --add was searched; picture in $out/linux-smoke-folders.png"

# The dock keeps an offline draft while hidden. Copy it back into
# the disposable document to prove focus returns to the editor.
editor_window=$(xdotool getwindowfocus)
editor_width=$(xdotool getwindowgeometry --shell "$editor_window" | sed -n 's/^WIDTH=//p')
xdotool key --delay 60 ctrl+alt+shift+a
pause 0.6
if [[ $(xdotool getwindowfocus) != "$editor_window" ]] || xdotool search --onlyvisible --name '^Ask Drift$' >/dev/null; then
    echo "linux-smoke: Ask Drift left the editor window" >&2
    exit 1
fi
chat_width=$(xdotool getwindowgeometry --shell "$editor_window" | sed -n 's/^WIDTH=//p')
if (( chat_width > 1280 || chat_width != editor_width )); then
    echo "linux-smoke: chat changed the window width or is off screen ($editor_width to $chat_width)" >&2
    exit 1
fi
xdotool type --delay 40 'sidebar draft'
import -window "$editor_window" "$out/linux-smoke-chat.png" 2>/dev/null || true
xdotool key --delay 60 ctrl+alt+shift+a
pause 0.3
xdotool key --delay 60 ctrl+alt+shift+a
pause 0.3
xdotool key --delay 60 ctrl+a ctrl+c Escape
pause 0.4
xdotool key --delay 60 ctrl+a ctrl+v ctrl+s
for _ in $(seq 25); do
    [[ $(cat "$second/elsewhere.md") == "sidebar draft" ]] && break
    pause 0.2
done
[[ $(cat "$second/elsewhere.md") == "sidebar draft" ]] || {
    echo "linux-smoke: chat lost the draft or did not return focus to the editor" >&2
    exit 1
}
echo "linux-smoke: Ask Drift kept the draft and returned focus to the same editor"

# The window's two folders, and how wide its side was, are kept with the
# session: Ctrl+Q, then drift started with nothing named puts the window
# back on both, which it keeps again as it comes back.
xdotool key --delay 60 Escape ctrl+q
for _ in $(seq 25); do
    kill -0 "$app" 2>/dev/null || break
    pause 0.2
done
if ! grep -q "\"$second\"" "$work/state/session.json" || ! grep -q '"side_width"' "$work/state/session.json"; then
    echo "linux-smoke: the session did not keep the window's folders:" >&2
    cat "$work/state/session.json" >&2 || true
    exit 1
fi
touch "$work/before-restart"
pause 1
"$binary" >>"$out/smoke-tree.log" 2>&1 &
app=$!
kept_again() {
    [[ "$work/state/session.json" -nt "$work/before-restart" ]] \
        && grep -q "\"$second\"" "$work/state/session.json" \
        && grep -q "\"$folder\"" "$work/state/session.json"
}
for _ in $(seq 50); do
    kept_again && break
    pause 0.2
done
kept_again || {
    echo "linux-smoke: a window of two folders did not come back on both" >&2
    exit 1
}
import -window root -crop 1100x760+0+0 "$out/linux-smoke-folders-session.png" 2>/dev/null || true
echo "linux-smoke: a window of two folders was quit and came back on both; picture in $out/linux-smoke-folders-session.png"

# Markdown preview: Ctrl+Shift+V opens "Preview: readme.md" in a pane on the
# right, drawing the file's unsaved text as what it says. Its text is copied
# from there and pasted back into the file, which is saved and read.
kill "$app" 2>/dev/null || true
wait "$app" 2>/dev/null || true
kill "$bus" 2>/dev/null || true
unset DBUS_SESSION_BUS_ADDRESS DBUS_SESSION_BUS_PID
readme="$work/readme.md"
printf '# Title\n\nSome **bold** text.\n' >"$readme"
rm -rf "$work/state"
dbus-launch --exit-with-session "$binary" "$readme" >"$out/smoke-preview.log" 2>&1 &
app=$!
for _ in $(seq 50); do
    xdotool search --name "readme.md" >/dev/null 2>&1 && break
    pause 0.2
done
xdotool search --name "readme.md" >/dev/null || { echo "linux-smoke: no window on readme.md" >&2; exit 1; }
pause 0.5
xdotool key --delay 40 ctrl+End Return
xdotool type --delay 30 'unsaved line'
xdotool key --delay 60 ctrl+shift+v
pause 0.5
xdotool key --delay 60 ctrl+alt+Right ctrl+a ctrl+c
pause 0.2
import -window root -crop 1100x760+0+0 "$out/linux-smoke-preview.png" 2>/dev/null || true
xdotool key --delay 60 ctrl+alt+Left ctrl+End Return ctrl+v ctrl+s
pause 0.5
expected=$(printf '# Title\n\nSome **bold** text.\n\nunsaved line\nTitle\n\nSome bold text.\n\nunsaved line')
if [[ "$(cat "$readme")" != "$expected" ]]; then
    echo "linux-smoke: the preview did not show the file as what it says:" >&2
    cat -A "$readme" >&2
    exit 1
fi
echo "linux-smoke: a Markdown preview opened beside its file and showed its unsaved text; picture in $out/linux-smoke-preview.png"

# A large file: one of 32 MB or more is read behind its tab ("Loading
# N%" in the status line), and once it is all there it takes what is typed
# at its end and saves, which it could not while only its first lines were.
kill "$app" 2>/dev/null || true
wait "$app" 2>/dev/null || true
big="$work/big.log"
head -n 600000 < <(yes 'a line of a large log, long enough to be counted in megabytes') >"$big"
rm -rf "$work/state"
dbus-launch --exit-with-session "$binary" "$big" >"$out/smoke-large.log" 2>&1 &
app=$!
for _ in $(seq 50); do
    xdotool search --name "big.log" >/dev/null 2>&1 && break
    pause 0.2
done
pause 3
xdotool key --delay 40 ctrl+End
xdotool type --delay 30 'end'
xdotool key --delay 40 ctrl+s
pause 1
if [[ "$(tail -n 1 "$big")" != "end" || "$(wc -l <"$big")" -ne 600000 ]]; then
    echo "linux-smoke: the large file did not save what was typed once read:" >&2
    tail -c 80 "$big" | cat -A >&2
    exit 1
fi
rm -f "$big"
echo "linux-smoke: a large file was read behind its tab, typed in and saved"

# The session: a window split on two files, with an untitled document
# typed in, is quit with Ctrl+Q (which asks nothing about the untitled
# one) and comes back when drift starts with nothing named.
kill "$app" 2>/dev/null || true
wait "$app" 2>/dev/null || true
rm -rf "$work/state"
dbus-launch --exit-with-session "$binary" "$file" "$work/other.txt" >"$out/smoke-session.log" 2>&1 &
app=$!
for _ in $(seq 50); do
    xdotool search --name "other.txt" >/dev/null 2>&1 && break
    pause 0.2
done
pause 0.5
xdotool key --delay 60 ctrl+d ctrl+t
pause 0.3
xdotool type --delay 30 'kept in a draft'
pause 1
xdotool key --delay 60 ctrl+q
for _ in $(seq 25); do
    kill -0 "$app" 2>/dev/null || break
    pause 0.2
done
if xdotool search --name " - drift" >/dev/null 2>&1; then
    echo "linux-smoke: Ctrl+Q did not quit" >&2
    exit 1
fi
dbus-launch --exit-with-session "$binary" >>"$out/smoke-session.log" 2>&1 &
app=$!
for _ in $(seq 50); do
    xdotool search --name "^untitled" >/dev/null 2>&1 && break
    pause 0.2
done
pause 0.8
import -window root -crop 1100x760+0+0 "$out/linux-smoke-session.png" 2>/dev/null || true
if [[ ! -s "$work/state/session.json" ]] || ! grep -q '"draft"' "$work/state/session.json" \
    || ! grep -q 'other.txt' "$work/state/session.json"; then
    echo "linux-smoke: the session did not keep the window:" >&2
    cat "$work/state/session.json" >&2 || true
    exit 1
fi
if ! grep -rqx 'kept in a draft' "$work/state/drafts"; then
    echo "linux-smoke: the untitled document's draft was not kept" >&2
    exit 1
fi
xdotool search --name "^untitled" >/dev/null || {
    echo "linux-smoke: the untitled document did not come back" >&2
    exit 1
}
echo "linux-smoke: a split window with an untitled document was quit and came back; picture in $out/linux-smoke-session.png"

# The control socket (docs/extending.md). drift listens beside its session
# here (DRIFT_SESSION_FILE), where `drift ctl` finds it.
kill "$app" 2>/dev/null || true
wait "$app" 2>/dev/null || true
rm -rf "$work/state"
# A key keys.toml sets, which app.commands gives as the file writes it.
printf '"app.notices" = "ctrl+alt+shift+n"\n' >"$DRIFT_CONFIG_DIR/keys.toml"
dbus-launch --exit-with-session "$binary" "$file" >"$out/smoke-ctl.log" 2>&1 &
app=$!
for _ in $(seq 50); do
    [[ -S "$work/state/ctl.sock" ]] && xdotool search --name "hello.rs" >/dev/null 2>&1 && break
    pause 0.2
done
"$binary" ctl app.windows >"$work/windows.json" || {
    echo "linux-smoke: drift ctl app.windows failed" >&2
    exit 1
}
grep -q "\"path\": \"$file\"" "$work/windows.json" || {
    echo "linux-smoke: app.windows did not list hello.rs:" >&2
    cat "$work/windows.json" >&2
    exit 1
}
doc=$(grep -o '"doc": [0-9]*' "$work/windows.json" | head -1 | grep -o '[0-9]*$')
status=0
"$binary" ctl no.such_command 2>/dev/null || status=$?
[[ $status == 1 ]] || { echo "linux-smoke: drift ctl did not refuse a command there is not ($status)" >&2; exit 1; }
"$binary" ctl app.commands | grep -A3 '"id": "app.notices"' | grep -q '"key": "ctrl+opt+shift+n"' || {
    echo "linux-smoke: app.commands did not give the key keys.toml set" >&2
    exit 1
}
rm -f "$DRIFT_CONFIG_DIR/keys.toml"

# A feature made by `make feature`, run by hand: its command is run from
# outside and answered once the feature says it is done, and a file saved
# is marked in its margin.
if command -v python3 >/dev/null; then
    "$(dirname "$0")/feature.sh" smoketodo "$work/features" >/dev/null
    DRIFT_SOCKET="$work/state/ctl.sock" python3 "$work/features/smoketodo/smoketodo.py" \
        >"$out/smoke-feature.log" 2>&1 &
    feature=$!
    for _ in $(seq 50); do
        "$binary" ctl app.commands 2>/dev/null | grep -q '"smoketodo.add"' && break
        pause 0.2
    done
    timeout 20 "$binary" ctl app.run '{"command": "smoketodo.add", "timeout": 10}' >/dev/null || {
        echo "linux-smoke: the feature's command was not run" >&2
        exit 1
    }
    "$binary" ctl app.run '{"command": "file.save"}' >/dev/null
    for _ in $(seq 25); do
        "$binary" ctl marks.list "{\"doc\": $doc}" | grep -q '"owner": "smoketodo"' && break
        pause 0.2
    done
    "$binary" ctl marks.list "{\"doc\": $doc}" | grep -q '"owner": "smoketodo"' || {
        echo "linux-smoke: the feature did not mark the file saved" >&2
        exit 1
    }
    pause 0.3
    import -window root -crop 1100x760+0+0 "$out/linux-smoke-feature.png" 2>/dev/null || true
    echo "linux-smoke: a feature's command ran from drift ctl and its mark showed; picture in $out/linux-smoke-feature.png"
fi

# drift --wait: git's editor. It opens the file in a window of its own in
# the drift running, and returns once that has closed.
printf 'a message\n' >"$work/COMMIT_EDITMSG"
rm -f "$work/waited"
( status=0; timeout 60 "$binary" --wait "$work/COMMIT_EDITMSG" || status=$?; echo "$status" >"$work/waited" ) &
for _ in $(seq 50); do
    "$binary" ctl app.windows | grep -q COMMIT_EDITMSG && break
    pause 0.2
done
pause 0.5
[[ ! -e "$work/waited" ]] || { echo "linux-smoke: drift --wait returned with its tab open" >&2; exit 1; }
"$binary" ctl app.windows | python3 -c '
import json, sys
windows = json.load(sys.stdin)["windows"]
own = [w for w in windows if any("COMMIT_EDITMSG" in (t.get("path") or "") for t in w["tabs"])]
sys.exit(0 if len(windows) >= 2 and len(own) == 1 and len(own[0]["tabs"]) == 1 else 1)
' || { echo "linux-smoke: drift --wait did not open its file in a window of its own" >&2; exit 1; }
import -window root -crop 1100x760+0+0 "$out/linux-smoke-wait.png" 2>/dev/null || true
"$binary" ctl app.run '{"command": "file.close"}' >/dev/null
for _ in $(seq 50); do
    [[ -s "$work/waited" ]] && break
    pause 0.2
done
[[ "$(cat "$work/waited" 2>/dev/null)" == 0 ]] || {
    echo "linux-smoke: drift --wait did not return once its tab closed: $(cat "$work/waited" 2>/dev/null)" >&2
    exit 1
}
"$binary" ctl app.windows | grep -q COMMIT_EDITMSG && {
    echo "linux-smoke: drift --wait's window did not close with its tab" >&2
    exit 1
}
echo "linux-smoke: drift ctl listed the windows, and drift --wait opened a window of its own and returned when it closed; picture in $out/linux-smoke-wait.png"
