#!/usr/bin/env bash
# The drift-check an app carries works from where the app put it: it
# says drift's version, finds the packs and grammars in the bundle, and
# holds a small folder to its assertion, refusing the folder that
# breaks it and passing the one that keeps it (docs/gate.md).
#
# Usage: Scripts/check-smoke.sh [APP]   (default: build/drift.app)
set -euo pipefail
cd "$(dirname "$0")/.."

APP="${1:-build/drift.app}"
CHECK="$(cd "$APP" && pwd)/Contents/Helpers/drift-check"
VERSION="$(Scripts/version.sh)"
# Only the bundle's packs and grammars are to be found.
unset DRIFT_PACKS DRIFT_GRAMMARS DRIFT_RESOURCES DRIFT_OWNERS

fail() {
  echo "drift-check smoke: $*" >&2
  exit 1
}

[[ -x $CHECK ]] || fail "$CHECK is not there"
said="$("$CHECK" --version)"
[[ $said == *"$VERSION"* ]] || fail "--version said \"$said\", not $VERSION"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# The Settings button opens this resource in Terminal. Use a disposable
# home and a stand-in CLI, never the developer's account or installation.
login="$APP/Contents/Resources/copilot-login.command"
[[ -x "$login" ]] || fail "Missing Copilot sign-in command"
mkdir -p "$WORK/home/.local/bin"
cat >"$WORK/home/.local/bin/copilot" <<'SH'
#!/bin/bash
set -eu
[[ $PWD == "$HOME" && $# == 1 && $1 == login ]]
[[ -z ${GH_TOKEN-}${GITHUB_TOKEN-}${COPILOT_GITHUB_TOKEN-} ]]
touch "$HOME/started"
SH
chmod +x "$WORK/home/.local/bin/copilot"
env -i HOME="$WORK/home" GH_TOKEN=fixture GITHUB_TOKEN=fixture COPILOT_GITHUB_TOKEN=fixture "$login" >/dev/null
[[ -f $WORK/home/started ]] || fail "Copilot sign-in did not reach the CLI"

folder() { # folder <name> <whether the handler checks the login>
  local dir="$WORK/$1"
  mkdir -p "$dir/.drift"
  cat >"$dir/.drift/flow.toml" <<'TOML'
[[mark]]
name = "Login check"
kind = "auth"
symbols = ["require_login"]
defined = { file = "auth.py", line = 0 }

[[require]]
name = "Logins are checked"
from = "request"
to = "sql"
through = "auth"
message = "call require_login first"
TOML
  printf 'def require_login():\n    pass\n' >"$dir/auth.py"
  printf 'def run_query(q):\n    cursor.execute(q)\n' >"$dir/db.py"
  {
    printf 'from flask import request\n\nimport db\nfrom auth import require_login\n\n\ndef search():\n'
    [[ $2 == checked ]] && printf '    require_login()\n'
    printf "    q = request.args.get('q')\n    return db.run_query(q)\n"
  } >"$dir/app.py"
  printf '%s' "$dir"
}

status=0
said="$(cd "$WORK" && "$CHECK" check "$(folder broken unchecked)" 2>&1)" || status=$?
((status == 1)) || fail "a folder that breaks its assertion exited $status, not 1: $said"
[[ $said == *"Logins are checked"* ]] || fail "the break was not said: $said"

status=0
said="$(cd "$WORK" && "$CHECK" check "$(folder kept checked)" 2>&1)" || status=$?
((status == 0)) || fail "a folder that keeps its assertion exited $status, not 0: $said"

echo "drift-check smoke: $VERSION, refuses a break and passes what keeps the assertion"
