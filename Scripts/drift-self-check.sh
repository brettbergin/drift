#!/usr/bin/env bash
# drift held by its own gate, where CI is not GitHub's (berg-runner):
# what .github/actions/drift-check does, for the folders of this
# repository that have assertions (.drift, engine/.drift, linux/.drift;
# docs/gate.md, drift's own repository).
#
#   Scripts/drift-self-check.sh [BUILT_DRIFT_CHECK]
#
# Each folder is checked at HEAD by the drift-check of the release its
# seal records (docs/gate.md, The pin), downloaded and held to the
# release's SHA-256, against DRIFT_BASE (a commit or a ref; otherwise
# origin/main where the clone has it). A folder whose seal records no
# drift, which is every folder until an owner seals, is checked by
# BUILT_DRIFT_CHECK (or $DRIFT_CHECK): the one built from this tree.
# Not the other way round: a tree that changes packs/ is not the drift
# the owners sealed with, and would refuse to check.
#
# Exit status: the worst of the folders' (docs/gate.md, Exit status);
# 2 where a folder cannot be checked at all.
set -uo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
cd "$here" || exit 2
built=${1:-${DRIFT_CHECK:-}}
case $built in '' | /*) ;; *) built="$PWD/$built" ;; esac
repo=brettbergin/drift
folders=(. engine linux)

# Nothing of whoever runs this has a say, and nothing is kept.
unset DRIFT_OWNERS DRIFT_PACKS DRIFT_GRAMMARS DRIFT_RESOURCES
export DRIFT_FLOW_STORE=off

base=${DRIFT_BASE:-}
if [[ -z $base ]] && git rev-parse -q --verify 'origin/main^{commit}' >/dev/null 2>&1; then
    base=origin/main
fi
if [[ $(git rev-parse --is-shallow-repository 2>/dev/null) == true ]]; then
    echo "drift-self-check: this clone is shallow, so where HEAD left $base cannot be found: fetch its history (git fetch --unshallow)" >&2
    exit 2
fi

# release VERSION: the drift-check of that release for this machine, by
# its whole path; downloaded once, and held to the release's SHA-256.
release() {
    local version=$1 arch name url into
    arch=$(uname -m)
    [[ $arch == arm64 ]] && arch=aarch64
    if [[ $(uname -s) != Linux ]]; then
        echo "drift-self-check: a release has drift-check for Linux alone; this is $(uname -s). On a Mac the gate is the app's (drift check)." >&2
        return 2
    fi
    name="drift-check-$version-linux-$arch.tar.gz"
    url="https://github.com/$repo/releases/download/v$version"
    into="${DRIFT_SELF_CHECK_CACHE:-${TMPDIR:-/tmp}/drift-self-check}/$version"
    if [[ ! -x $into/drift-check/drift-check ]]; then
        rm -rf "$into"
        mkdir -p "$into" || return 2
        (
            cd "$into" || exit 2
            curl -fsSL --retry 3 -o "$name" "$url/$name" &&
                curl -fsSL --retry 3 -o "$name.sha256" "$url/$name.sha256" &&
                sha256sum -c "$name.sha256" >&2 &&
                tar -xzf "$name"
        ) || {
            echo "drift-self-check: drift-check $version could not be had from $url" >&2
            rm -rf "$into"
            return 2
        }
    fi
    printf '%s\n' "$into/drift-check/drift-check"
}

worst=0
for folder in "${folders[@]}"; do
    if [[ ! -f $folder/.drift/flow.toml ]]; then
        echo "drift-self-check: $folder has no .drift/flow.toml: nothing to hold"
        continue
    fi
    if ! version=$(.github/actions/drift-check/pinned-version.sh "$folder" HEAD); then
        worst=2
        continue
    fi
    from=()
    if [[ -n $version ]]; then
        echo "drift-self-check: $folder is sealed with drift $version: that release's drift-check checks it"
        if ! program=$(release "$version"); then
            worst=2
            continue
        fi
    elif [[ -n $built && -x $built ]]; then
        echo "drift-self-check: $folder/.drift/seal records no drift: the drift-check built from this tree checks it ($built)"
        program=$built
        # A build is not beside its packs as an installed drift is.
        from=(--packs "$here/packs" --grammars "$here/build/grammars")
    else
        echo "drift-self-check: $folder/.drift/seal records no drift, and no built drift-check was given" >&2
        worst=2
        continue
    fi
    options=(--commit HEAD)
    if [[ -n $base ]]; then
        options+=(--base "$base")
    fi
    echo "drift-check check $folder ${options[*]}"
    "$program" check "$folder" "${options[@]}" ${from[@]+"${from[@]}"}
    status=$?
    if [[ $status != 0 ]]; then
        echo "drift-self-check: $folder does not pass (exit $status)" >&2
        [[ $status -gt $worst ]] && worst=$status
    fi
done
exit "$worst"
