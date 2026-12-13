#!/bin/bash
# Usage and interpretation in docs/gate-sample.md.
set -euo pipefail
base=$(cd "$(dirname "$0")/.." && pwd)
check=${DRIFT_CHECK:-"$base/engine/target/release/drift-check"}
pins=$(cd "${1:?supply the directory of pinned repositories}" && pwd)
repeats=${2:-5}
[[ $repeats =~ ^[1-9][0-9]*$ && $check == /* && -x $check ]] || exit 2
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export HOME="$tmp/home" XDG_CONFIG_HOME="$tmp/home" XDG_CACHE_HOME="$tmp/cache"
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null GIT_TERMINAL_PROMPT=0
export GIT_AUTHOR_NAME=Sample GIT_AUTHOR_EMAIL=sample@example.invalid
export GIT_COMMITTER_NAME=Sample GIT_COMMITTER_EMAIL=sample@example.invalid
export GIT_AUTHOR_DATE=2026-01-01T00:00:00Z GIT_COMMITTER_DATE=2026-01-01T00:00:00Z
export DRIFT_PACKS="$base/packs" DRIFT_GRAMMARS="$base/build/grammars"
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE GIT_COMMON_DIR DRIFT_OWNERS DRIFT_RESOURCES
mkdir "$HOME"
version=$("$check" --version)
export TIMEFORMAT='%3R' LC_ALL=C

measure() {
    local phase=$1 code=0
    shift
    { time "$check" check --json "$@" >"$tmp/report" 2>"$tmp/err"; } 2>"$tmp/time" || code=$?
    if [[ $code -ge 2 ]]; then cat "$tmp/err" >&2; fi
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t' \
        "$app" "$files" "$bytes" "$case_id" "$label" "$phase" "$temperature" "$code" "$(cat "$tmp/time")" >>"$tmp/results"
    if [[ -s $tmp/report ]]; then tr -d '\n' <"$tmp/report" >>"$tmp/results"; else printf '{}' >>"$tmp/results"; fi
    printf '\n' >>"$tmp/results"
}

pair() {
    local trial
    for ((trial=0; trial<repeats; trial++)); do
        HOME=$(mktemp -d "$tmp/home.XXXXXX")
        export XDG_CACHE_HOME="$HOME/cache" XDG_CONFIG_HOME="$HOME"
        rm -rf .git/drift/check-cache
        for temperature in cold warm; do measure "$@"; done
    done
}

for app in flask requests; do
    case "$app" in
        flask) sha=49943b5a94413a530761350f04e896f76e8d620e; module=src/flask/helpers.py ;;
        requests) sha=b25c87d7cb8d6a18a37fa12442b5f883f9e41741; module=src/requests/utils.py ;;
    esac
    echo "Preparing $app" >&2
    tree=$tmp/$app
    mkdir "$tree"
    cd "$tree"
    git -C "$pins/$app" archive "$sha" | tar -xf -
    files=$(find . -type f | wc -l | tr -d ' ')
    bytes=$(find . -type f -exec wc -c {} \; | awk '{s+=$1}END{print s}')
    git init -qb main
    mkdir pilot
    touch pilot/__init__.py
    printf 'import os\ndef setting(key):\n    return os.environ.get(key)\n' >pilot/settings.py
    printf 'import os\ndef old_setting(key):\n    return os.getenv(key)\n' >pilot/legacy.py
    printf "from pilot.legacy import old_setting\ndef region():\n    return old_setting('REGION')\n" >pilot/job.py
    printf '\nsite-packages/\n' >>.gitignore
    mkdir -p .drift site-packages/pilotclean-1.0.dist-info site-packages/pilotclean
    printf '[look]\ndepth = 32\n[dependencies]\npython = ["site-packages"]\n' >.drift/flow.toml
    printf 'Name: pilotclean\nVersion: 1.0\n\n' >site-packages/pilotclean-1.0.dist-info/METADATA
    printf 'pilotclean\n' >site-packages/pilotclean-1.0.dist-info/top_level.txt
    printf 'def clean(value):\n    return value.strip()\n' >site-packages/pilotclean/__init__.py
    printf 'pilotclean==1.0\n' >>requirements.txt
    git add -f . ':!site-packages'
    git commit -qm base
    "$check" gate init --capability config=pilot/settings.py::setting --freeze config=pilot/legacy.py::old_setting >"$tmp/init"
    "$check" capabilities sync >"$tmp/sync"
    grep -qi pilotclean .drift/effects.lock
    git add -f .drift
    git commit -qm policy
    case_id=adoption
    label=valid
    pair scan
    while read -r label case_id; do
        cd "$tree"
        cp -R "$tree" "$tmp/change-$app-$case_id"
        cd "$tmp/change-$app-$case_id"
        case "$case_id" in
            approved) printf "from pilot.settings import setting\ndef locale():\n    return setting('LOCALE')\n" >pilot/locale.py ;;
            refactor) sed 's/    return old_setting/    value = old_setting/' pilot/job.py >pilot/new
                      printf '    return value\n' >>pilot/new; mv pilot/new pilot/job.py ;;
            upstream) printf '\n\ndef normalized_label(value):\n    return value.strip().lower()\n' >>"$module" ;;
            installed) printf 'from pilotclean import clean\ndef label(text):\n    return clean(text)\n' >pilot/label.py ;;
            direct) printf "\n\nimport os\ndef locale_override():\n    return os.getenv('LOCALE')\n" >>pilot/job.py ;;
            legacy) printf "\n\ndef currency():\n    return old_setting('CURRENCY')\n" >>pilot/job.py ;;
            unknown) printf 'pilotmissing==1.0\n' >>requirements.txt ;;
            *) exit 2 ;;
        esac
        git add -A
        git diff --cached --quiet && exit 2
        pair staged --staged --base HEAD
        git commit -qm "$case_id"
        pair ci --commit HEAD --base HEAD^
    done <<'CHANGES'
valid approved
valid refactor
valid upstream
valid installed
refuse direct
refuse legacy
refuse unknown
CHANGES
done
python3 -I "$base/Scripts/gate-sample-report.py" "$tmp/results" "$version" "$repeats"
