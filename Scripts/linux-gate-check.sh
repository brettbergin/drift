#!/usr/bin/env bash
# The gate as drift for Linux installs it (make linux-gate-check, part of
# make linux-check; docs/gate.md):
#
#   Scripts/linux-gate-check.sh BINARY
#
# Lays the built app out under a scratch prefix (Scripts/linux-install.sh)
# and, with nothing but that prefix:
#
#   - `drift check --version`, `drift gate --help` and `drift
#     capabilities --help` answer without a
#     window (no display is set), and say what drift-check itself says;
#   - `drift check` passes its exit status on;
#   - in a scratch repository, `drift gate install` writes hooks that
#     name PREFIX/bin/drift-check, a commit that breaks an assertion is
#     refused with --no-verify and without, and one that does not is
#     made;
#   - the hooks still run after the prefix's files are put there again,
#     as an upgrade does.
#
# Then the gate alone as CI gets it (Scripts/linux-dist.sh lays it out the
# same way): the program with packs/ and grammars/ beside it finds both.
#
# Needs git. Nothing here reads the person's git settings or touches a
# repository that was there before.
set -euo pipefail

binary=$(realpath "$1")
here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
  echo "linux-gate-check: $*" >&2
  exit 1
}

# git as nobody in particular, and no display: nothing may open a window.
export HOME="$work/home" GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME=drift GIT_AUTHOR_EMAIL=drift@example.com
export GIT_COMMITTER_NAME=drift GIT_COMMITTER_EMAIL=drift@example.com
unset DISPLAY WAYLAND_DISPLAY DRIFT_PACKS DRIFT_GRAMMARS DRIFT_RESOURCES DRIFT_OWNERS
mkdir -p "$HOME"

prefix="$work/prefix"
"$here/Scripts/linux-install.sh" "$binary" "$prefix" >/dev/null
drift="$prefix/bin/drift"
[[ -x $prefix/bin/drift-check ]] || fail "the install has no bin/drift-check"
"$here/Scripts/copilot-smoke.sh" "$prefix/bin/drift-chat"

# Typed as drift's own: the same words as drift-check says.
said=$("$drift" check --version)
[[ $said == "drift check "* ]] || fail "drift check --version said: $said"
[[ $said == "$("$prefix/bin/drift-check" --version)" ]] || fail "drift check is not the drift-check beside it"
"$drift" gate --help | grep -q "gate install" || fail "drift gate --help does not say install"
"$drift" capabilities --help | grep -q "capabilities choose" || fail "drift capabilities --help does not say choose"
identity=$("$drift" check --identity)
[[ $identity == *"github.com/brettbergin/drift"* ]] || fail "unexpected checker identity"
"$drift" check --demo || fail "the installed rule trial failed"
echo "linux-gate-check: $said, from $drift"

# A repository with one way to encrypt.
repo="$work/repo"
mkdir -p "$repo/app/security" "$repo/.drift"
cd "$repo"
git init -q -b main .
cat >app/security/crypto.py <<'PY'
from cryptography.fernet import Fernet


def encrypt(key, data):
    return Fernet(key).encrypt(data)
PY
cat >.drift/flow.toml <<'TOML'
[[require]]
name = "One way to encrypt"
calls = "cipher"
only_in = ["app/security/crypto.py"]
TOML
git add -A
git commit -q -m first

"$drift" check >"$work/out" 2>&1 || fail "a folder that breaks nothing did not pass: $(cat "$work/out")"

"$drift" gate install >"$work/out" 2>&1 || fail "drift gate install: $(cat "$work/out")"
hooks=$(git rev-parse --git-path hooks)
for hook in pre-commit reference-transaction pre-push; do
  grep -qxF "drift='$prefix/bin/drift-check'" "$hooks/$hook" ||
    fail "the $hook hook does not name $prefix/bin/drift-check: $(grep '^drift=' "$hooks/$hook" || true)"
done
"$drift" gate status >"$work/out" 2>&1 || fail "drift gate status: $(cat "$work/out")"

# A second way to encrypt: refused, with --no-verify and without.
mkdir -p app/billing
cat >app/billing/export.py <<'PY'
from cryptography.fernet import Fernet


def export(key, rows):
    return Fernet(key).encrypt(rows)
PY
status=0
"$drift" check >"$work/out" 2>&1 || status=$?
[[ $status == 1 ]] || fail "drift check exited $status on a break, not 1: $(cat "$work/out")"
grep -q 'One way to encrypt' "$work/out" || fail "the break was not said: $(cat "$work/out")"

before=$(git rev-parse HEAD)
git add -A
for flags in "" "--no-verify"; do
  # shellcheck disable=SC2086
  if git commit -q $flags -m "a second way to encrypt" >"$work/out" 2>&1; then
    fail "git commit $flags made a commit that breaks the assertion"
  fi
  grep -q 'One way to encrypt' "$work/out" || fail "git commit $flags was refused without saying why: $(cat "$work/out")"
  [[ $(git rev-parse HEAD) == "$before" ]] || fail "git commit $flags moved the branch"
done
echo "linux-gate-check: a commit that breaks the assertion is refused, with --no-verify too"

# The break taken out, and something else put in: made.
git rm -q -f --cached app/billing/export.py
rm app/billing/export.py
echo "def notes():
    return 1" >notes.py
git add -A
git commit -q -m notes >"$work/out" 2>&1 || fail "a commit that breaks nothing was refused: $(cat "$work/out")"
[[ $(git rev-parse HEAD) != "$before" ]] || fail "the clean commit was not made"

# An upgrade puts the files there again, at the same paths: the hooks
# written before it still hold.
"$here/Scripts/linux-install.sh" "$binary" "$prefix" >/dev/null
before=$(git rev-parse HEAD)
echo "def more():
    return 2" >>notes.py
git commit -q -a -m more >"$work/out" 2>&1 || fail "after an upgrade a clean commit was refused: $(cat "$work/out")"
[[ $(git rev-parse HEAD) != "$before" ]] || fail "after an upgrade the clean commit was not made"
echo "linux-gate-check: a clean commit is made, and after the install is written again"

# The gate alone, as the release's drift-check tarball has it.
alone="$work/alone/drift-check"
mkdir -p "$alone"
cp "$prefix/bin/drift-check" "$alone/drift-check"
cp "$prefix/share/drift/LICENSE" "$prefix/share/drift/THIRD_PARTY_NOTICES.txt" "$alone/"
cp -R "$prefix/share/drift/packs" "$prefix/share/drift/grammars" "$alone/"
"$alone/drift-check" --commit HEAD --base "$(git rev-list --max-parents=0 HEAD)" >"$work/out" 2>&1 ||
  fail "the gate alone did not pass the branch: $(cat "$work/out")"
echo "linux-gate-check: the gate alone finds its packs and grammars beside it"
"$here/Scripts/pack-check.sh" "$prefix/bin/drift-check" "$prefix" "$alone" >"$work/out" 2>&1 ||
  fail "the install does not carry the packs the Mac app does: $(cat "$work/out")"
echo "linux-gate-check: the install and the gate alone carry the checkout's packs, as the Mac app does"
bash "$here/Scripts/checker-smoke.sh" "$alone/drift-check"
echo "linux-gate-check: ok"
