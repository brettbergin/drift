#!/usr/bin/env bash
# Holds the drift-check action's choice of release to what it says
# (docs/gate.md, In CI): the release a folder's seal records, read from
# the commit checked, nothing where the seal records none, and a
# refusal where it says something that is no release's number.
#
#   Scripts/action-pin-check.sh [DRIFT_CHECK]
#
# With a drift-check (the argument, or DRIFT_CHECK), a real seal is made
# too, with a key made here and thrown away, and the version read from
# it is held to that drift's own. Everything is in a temporary folder:
# this repository and this machine's git settings are not touched.
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
reader="$here/.github/actions/drift-check/pinned-version.sh"
check=${1:-${DRIFT_CHECK:-}}
# By its whole path: what follows runs in folders of its own.
case $check in '' | /*) ;; *) check="$PWD/$check" ;; esac

work=$(mktemp -d "${TMPDIR:-/tmp}/drift-action-pin.XXXXXX")
trap 'rm -rf "$work"' EXIT
export HOME="$work/home" XDG_CONFIG_HOME="$work/home" GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
export GIT_AUTHOR_NAME=Ada GIT_AUTHOR_EMAIL=ada@example.com GIT_COMMITTER_NAME=Ada GIT_COMMITTER_EMAIL=ada@example.com
unset DRIFT_OWNERS DRIFT_RESOURCES DRIFT_FLOW_STORE
mkdir -p "$HOME"

failed=0
# holds WHAT WANTED GOT
holds() {
    if [[ $2 == "$3" ]]; then
        printf 'ok    %s\n' "$1"
    else
        printf 'FAIL  %s: wanted "%s", got "%s"\n' "$1" "$2" "$3"
        failed=1
    fi
}
seal_saying() {
    mkdir -p "$1/.drift"
    printf 'version = 2\nserial = 1\nflow = "sha256:00"\ndrift = "%s"\npacks = "sha256:00"\nsigner = "ada"\n' "$2" > "$1/.drift/seal"
}

repo="$work/repo"
git init -q -b main "$repo"
cd "$repo"

# No seal: nothing.
holds "no seal says nothing" "" "$("$reader" .)"

# A seal from before the pin: nothing.
mkdir -p .drift
printf 'version = 1\nserial = 1\nsigner = "ada"\n' > .drift/seal
git add -A && git commit -q -m "sealed, no pin"
unpinned=$(git rev-parse HEAD)
holds "a seal with no pin says nothing" "" "$("$reader" . HEAD)"

# A pinned seal: its version, from the commit asked about.
seal_saying . 0.1.67
git add -A && git commit -q -m "pinned"
holds "a pinned seal says its drift" "0.1.67" "$("$reader" . HEAD)"
holds "the folder may be said as ./" "0.1.67" "$("$reader" ./ HEAD)"
holds "an earlier commit says what it had" "" "$("$reader" . "$unpinned")"

# What is on disk and not in the commit has no say over a commit.
seal_saying . 0.1.99
holds "the commit's seal, not the working tree's" "0.1.67" "$("$reader" . HEAD)"
holds "with no commit, the file on disk" "0.1.99" "$("$reader" .)"
git checkout -q -- .drift/seal

# A folder inside the repository.
seal_saying svc/api 0.2.0
git add -A && git commit -q -m "a folder inside"
holds "a folder inside the repository" "0.2.0" "$("$reader" svc/api HEAD)"
holds "and with a slash after it" "0.2.0" "$("$reader" ./svc/api/ HEAD)"

# What is no release's number chooses nothing, and fails.
# shellcheck disable=SC2016  # the last is text a seal might say, not to be expanded
for bad in 'latest' '0.1.67/../../evil' '0.1.67 x' 'v0.1.67' '$(id)'; do
    seal_saying . "$bad"
    git add -A && git commit -q -m "a bad pin"
    if got=$("$reader" . HEAD 2>/dev/null); then
        holds "a pin that is no number ($bad) is refused" "exit 2" "exit 0 ($got)"
    else
        holds "a pin that is no number ($bad) is refused" "" "$got"
    fi
done

# The action reads the pin with this script, by default, and keeps
# nothing between runs.
action="$here/.github/actions/drift-check/action.yml"
count() { grep -c -- "$1" "$action" || true; }
holds "the action's version defaults to pinned" "1" "$(count '^    default: pinned$')"
holds "the action reads the pin with pinned-version.sh" "1" "$(count 'GITHUB_ACTION_PATH/pinned-version.sh')"
holds "the action turns the store off" "1" "$(count 'export DRIFT_FLOW_STORE=off')"

# The revision after @ selects the action. Before pinned was the
# default, using an old example silently selected the newest checker.
# Review this published revision when updating any of the examples.
examples() {
    local file=$1 expected=$2
    holds "$file uses a pin-aware action with a full checkout" "$expected" "$(
        awk '
            /uses: actions\/checkout@/ { checkout = 1; full = 0 }
            /fetch-depth: 0[[:space:]]*$/ && checkout { full = 1 }
            /uses: brettbergin\/drift\/\.github\/actions\/drift-check@/ {
                if (!full || $NF != "brettbergin/drift/.github/actions/drift-check@v0.1.77") print "stale or shallow at line " NR
                count++
                checkout = full = 0
            }
            END { print count+0 }
        ' "$here/$file"
    )"
}
examples README.md 1
examples docs/gate.md 2
examples .github/actions/drift-check/action.yml 1

# A real seal, where there is a drift-check to make one.
if [[ -n $check ]]; then
    if ! command -v ssh-keygen >/dev/null; then
        echo "skip  a real seal: no ssh-keygen"
    else
        real="$work/real"
        git init -q -b main "$real"
        cd "$real"
        mkdir -p .drift
        printf '[[require]]\nname = "a"\nfrom = "x"\nto = "y"\n' > .drift/flow.toml
        ssh-keygen -q -t ed25519 -N "" -C throwaway -f "$work/key"
        "$check" gate seal --init --identity ada@example.com --key "$work/key" --yes >"$work/sealed" 2>&1 || {
            cat "$work/sealed"
            echo "FAIL  drift gate seal --init did not seal"
            failed=1
        }
        git add -A && git commit -q -m "sealed"
        own=$("$check" --version | sed 's/^drift check //')
        holds "a real seal says the drift that made it" "$own" "$("$reader" . HEAD)"
    fi
else
    echo "skip  a real seal: no drift-check given"
fi

if [[ $failed != 0 ]]; then
    echo "action-pin-check: FAILED"
    exit 1
fi
echo "action-pin-check: ok"
