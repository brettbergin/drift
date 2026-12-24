#!/bin/bash
# A self-contained checker, both sides of a policy decision and a hook upgrade.
set -euo pipefail
unset DRIFT_OWNERS DRIFT_RESOURCES DRIFT_PACKS DRIFT_GRAMMARS GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE
selector=$(cd "$(dirname "$0")/../.github/actions/drift-check" && pwd)/pinned-version.sh
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME="$work" GIT_CONFIG_NOSYSTEM=1 DRIFT_FLOW_STORE=off
export GIT_CONFIG_GLOBAL=/dev/null
mkdir "$work/shop"
source_dir=$(dirname "$1")
test -x "$source_dir/drift-check" && test -d "$source_dir/packs" && test -d "$source_dir/grammars" || exit 2
mkdir "$work/old"
cp -R "$source_dir/drift-check" "$source_dir/packs" "$source_dir/grammars" "$work/old/"
cp -R "$work/old" "$work/new"
check=$work/old/drift-check
cd "$work/shop"
git init -q -b main
"$check" --identity >"$work/identity"
grep -q 'github.com/brettbergin/drift' "$work/identity"
"$check" --demo
test ! -e .drift
git config user.name Example
git config user.email example@example.invalid
printf 'import os\n\ndef read(key):\n    return os.getenv(key)\n' >settings.py
printf 'import os\nlegacy = os.getenv("LEGACY")\n' >legacy.py
git add .
git commit -qm initial
"$check" --start >"$work/start"
grep -Fq 'config=settings.py::read --dry-run' "$work/start"
"$check" capabilities >"$work/census"
grep -q settings.py "$work/census"
test ! -e .drift
"$check" gate init --capability config=settings.py::read --dry-run
test ! -e .drift
"$check" gate init --capability config=settings.py::read
grep -q legacy.py .drift/accepted.toml
ssh-keygen -q -t ed25519 -N '' -C smoke -f "$work/owner"
"$check" gate seal --init --identity example@example.invalid --key "$work/owner" --yes
git add .drift
git commit -qm policy
base=$(git rev-parse HEAD)
pinned=$("$selector" . HEAD)
test -n "$pinned"
test "$("$check" --version)" = "drift check $pinned"
echo "pin: $pinned"
"$check" gate install
"$check" gate uninstall
check=$work/new/drift-check
"$check" gate install
rm -rf "$work/old"
printf 'import os\nregion = os.getenv("REGION")\n' >feature.py
git add feature.py
# Hold a candidate commit to the same base as the local index. The
# temporary commit is never put on a branch or pushed to a remote.
candidate=$(git commit-tree "$(git write-tree)" -p "$base" -m trial)
test "$("$selector" . "$candidate")" = "$pinned"
expect_block() {
    result=0
    "$check" check "$@" --base "$base" >"$work/out" 2>&1 || result=$?
    if [[ $result != 1 ]] || ! grep -q 'feature.py:2:10' "$work/out" || ! grep -q 'settings.py::read' "$work/out"; then
        cat "$work/out" >&2
        exit 1
    fi
}
expect_block --staged
expect_block --commit "$candidate"
echo "local and CI rejected the direct read"
if git commit -qm violation >"$work/refusal" 2>&1; then
    echo "hook missed direct read" >&2
    exit 1
fi
cat "$work/refusal"
grep -q feature.py "$work/refusal"
grep -q settings.py "$work/refusal"
printf 'from settings import read\nregion = read("REGION")\n' >feature.py
git add feature.py
"$check" check --staged --base "$base"
git commit -qm correction
test "$("$selector" . HEAD)" = "$pinned"
"$check" check --commit HEAD --base "$base"
git diff --exit-code "$base" HEAD -- .drift
echo "local and CI passed the correction"
"$check" gate uninstall
# Optional absolute destination for cross-platform verification. Only
# the example commits travel. HOME, keys and hooks stay in the scratch tree.
if [[ -n ${2:-} ]]; then git bundle create "$2" main; fi
echo "Standalone checker and hook upgrade passed"
