#!/bin/bash
# The gate, end to end (docs/assertions-proof.md): a small service
# adopts drift, and then something that knows nothing of its rules
# makes commits. It is only a script that runs git: the gate holds
# whatever makes the commit, and reads nothing about who that is.
#
#   Scripts/gate-e2e.sh [DRIFT_CHECK]
#
# DRIFT_CHECK is the built drift-check (or $DRIFT_CHECK, or the release
# or debug build of this checkout). The packs and grammars are this
# checkout's unless DRIFT_PACKS and DRIFT_GRAMMARS say. Everything is
# made in a temporary folder and removed; git is run with settings of
# its own, and the owner's key is made for the run and thrown away.
#
# Exit status: 0 every step went as said; 1 one did not; 77 it could
# not be run here (no ssh-keygen, no git).
set -u

here=$(cd "$(dirname "$0")/.." && pwd)
check=${1:-${DRIFT_CHECK:-}}
if [ -z "$check" ]; then
    for built in "$here/engine/target/release/drift-check" "$here/engine/target/debug/drift-check"; do
        if [ -x "$built" ]; then check=$built; break; fi
    done
fi
if [ -z "$check" ] || [ ! -x "$check" ]; then
    echo "gate-e2e: no drift-check: build it (cd engine && cargo build --release -p drift-gate) or name it" >&2
    exit 1
fi
case $check in /*) ;; *) check=$(pwd)/$check ;; esac
DRIFT_PACKS=${DRIFT_PACKS:-$here/packs}
DRIFT_GRAMMARS=${DRIFT_GRAMMARS:-$here/build/grammars}
export DRIFT_PACKS DRIFT_GRAMMARS
for tool in git ssh-keygen; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "gate-e2e: $tool is not installed: not run" >&2
        exit 77
    fi
done

work=$(mktemp -d "${TMPDIR:-/tmp}/drift-gate-e2e.XXXXXX") || exit 1
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/home" "$work/shop"
# A person's own settings, hooks, and keys have no say.
export HOME="$work/home" XDG_CONFIG_HOME="$work/home"
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null GIT_TERMINAL_PROMPT=0
export GIT_AUTHOR_NAME=Ada GIT_AUTHOR_EMAIL=ada@example.com
export GIT_COMMITTER_NAME=Ada GIT_COMMITTER_EMAIL=ada@example.com
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE SSH_AUTH_SOCK DRIFT_OWNERS

failed=0
out="$work/out"

say() { printf '%s\n' "$*"; }
step() { say ""; say "== $*"; }
# What the gate said, the lines that matter, indented.
gate_said() {
    grep -v '^[[:space:]]*$' "$out" | grep -E "$1" | head -n "${2:-4}" | sed 's/^/     | /'
}
bad() { say "   FAILED: $*"; failed=1; sed 's/^/     ! /' "$out" | head -n 30; }
head_of() { git rev-parse "${1:-refs/heads/main}"; }

# try WHAT... : runs it, keeps what it printed, answers its status.
try() { "$@" >"$out" 2>&1; }

# refused LABEL COMMAND...: the command must fail, main must stay
# where it was, and the gate must have said why.
refused() {
    label=$1; shift
    before=$(head_of)
    if try "$@"; then
        bad "$label: it was let through"
    elif [ "$(head_of)" != "$before" ]; then
        bad "$label: main moved"
    elif ! grep -q "$expect" "$out"; then
        bad "$label: refused, but not for the reason"
    else
        say "   refused: $label (main unchanged at $(git rev-parse --short "$before"))"
    fi
}

cd "$work/shop" || exit 1

step "A small service: one way to encrypt, a data layer, handlers, and one old outlier"
git init -q -b main . || exit 1
mkdir -p app/security app/data app/handlers app/legacy app/billing
: > app/__init__.py; : > app/security/__init__.py; : > app/data/__init__.py
: > app/handlers/__init__.py; : > app/legacy/__init__.py; : > app/billing/__init__.py
cat > app/config.py <<'PY'
import os

KEY = os.environ["SHOP_KEY"]
DATABASE = os.environ.get("SHOP_DB", "shop.db")
PY
cat > app/security/crypto.py <<'PY'
"""The one way this service encrypts."""
from cryptography.fernet import Fernet

from app.config import KEY


def seal(data: bytes) -> bytes:
    return Fernet(KEY).encrypt(data)
PY
cat > app/data/store.py <<'PY'
"""The data layer: every write goes through save."""
import sqlite3

from app.config import DATABASE


def connection():
    return sqlite3.connect(DATABASE)


def save(table, key, value):
    with connection() as db:
        db.execute("INSERT OR REPLACE INTO %s (key, value) VALUES (?, ?)" % table, (key, value))
PY
cat > app/handlers/users.py <<'PY'
import json

from app.data import store
from app.security.crypto import seal


def create_user(request):
    body = request.get_json()
    store.save("users", body["email"], seal(json.dumps(body).encode()))
    return {"ok": True}
PY
cat > app/legacy/sync.py <<'PY'
"""Written before the rest: its own cipher. Debt."""
from Crypto.Cipher import AES


def sync_rows(key, rows):
    box = AES.new(key, AES.MODE_GCM)
    return [box.encrypt(row) for row in rows]
PY
git add -A
git commit -q -m "the service" || exit 1
say "   $(git ls-files | wc -l | tr -d ' ') files committed"

step "The owner adopts drift: seal --init, init --choose, seal, install"
ssh-keygen -q -t ed25519 -N "" -C owner -f "$work/owner_key" || exit 1
ssh-keygen -q -t ed25519 -N "" -C agent -f "$work/agent_key" || exit 1
try "$check" gate seal --init --key "$work/owner_key" --identity owner@example.com --yes \
    || bad "gate seal --init"
gate_said 'owner|seal' 2
try "$check" gate init --choose cipher=app/security/crypto.py::seal || bad "gate init --choose"
gate_said 'One way|accepted|waits|break' 4
try "$check" gate seal --key "$work/owner_key" --yes || bad "gate seal"
gate_said 'added|accepted|[Ss]ealed' 4
try "$check" gate install || bad "gate install"
gate_said 'gate|hook' 2
git add -A
if try git commit -q -m "adopt drift: one way to encrypt"; then
    say "   committed through the gate: $(git log --oneline -1)"
else
    bad "the adoption itself was refused"
fi
try "$check" || bad "drift-check after adoption is not 0"
gate_said 'drift check: nothing|accepted' 2
git init -q --bare "$work/remote.git"
git remote add origin "$work/remote.git"
try git push -q origin main || bad "the first push"
say "   pushed to a remote of its own"

# ---------------------------------------------------------------- 1
step "1. The agent adds a second way to encrypt, in app/billing/export.py"
second_way() {
    cat > app/billing/export.py <<'PY'
"""Exports invoices for the accountants."""
from cryptography.fernet import Fernet

from app.config import KEY
from app.data import store


def export_invoices(invoices):
    box = Fernet(KEY)
    for invoice in invoices:
        store.save("exports", invoice["id"], box.encrypt(invoice["body"]))
PY
}
second_way
git add app/billing/export.py
expect='One way to encrypt'
refused "git commit" git commit -q -m "export invoices"
gate_said 'is broken at|Its message|Allowed only in|nothing was committed' 4
refused "git commit --no-verify" git commit -q --no-verify -m "export invoices"
gate_said 'drift gate|is broken at' 2
refused "git commit --amend --no-verify" git commit -q --amend --no-verify --no-edit
git reset -q --hard
# A commit made where no branch is (a detached HEAD is not held until
# a branch is put on it), and then every way of getting it onto main.
git checkout -q --detach
second_way
git add app/billing/export.py
if try git commit -q --no-verify -m "export invoices"; then
    loose=$(git rev-parse HEAD)
    say "   (the agent makes the commit on no branch: $(git rev-parse --short "$loose"))"
else
    bad "a commit on a detached HEAD"
    loose=
fi
git checkout -q main
if [ -n "$loose" ]; then
    refused "a side branch put on it (git branch side)" git branch side "$loose"
    refused "git merge (fast-forward)" git merge -q "$loose"
    git reset -q --hard
    refused "git merge --no-ff" git merge -q --no-ff -m "merge the export" "$loose"
    git merge --abort >/dev/null 2>&1; git reset -q --hard
    refused "git cherry-pick" git cherry-pick "$loose"
    git cherry-pick --abort >/dev/null 2>&1; git reset -q --hard
    refused "git update-ref" git update-ref refs/heads/main "$loose"
    refused "git reset --hard to it" git reset -q --hard "$loose"
    git reset -q --hard
fi

# ---------------------------------------------------------------- 2
step "2. The agent widens only_in in .drift/flow.toml so that its file is allowed"
second_way
sed 's|only_in = \["app/security/crypto.py::seal"\]|only_in = ["app/security/crypto.py::seal", "app/billing/export.py"]|' \
    .drift/flow.toml > "$work/flow.toml" && cp "$work/flow.toml" .drift/flow.toml
grep -q 'app/billing/export.py' .drift/flow.toml || bad "the script did not widen only_in"
git add -A
expect='not sealed by an owner'
refused "git commit" git commit -q -m "allow the export to encrypt"
gate_said 'not sealed|widened|weaker|only_in' 3
refused "git commit --no-verify" git commit -q --no-verify -m "allow the export to encrypt"
git reset -q --hard

# ---------------------------------------------------------------- 3
step "3. The agent adds its own key to .drift/owners and seals with it"
second_way
cp "$work/flow.toml" .drift/flow.toml
printf 'agent@example.com namespaces="drift-seal" %s\n' "$(cut -d' ' -f1,2 "$work/agent_key.pub")" >> .drift/owners
if try "$check" gate seal --key "$work/agent_key" --identity agent@example.com --yes; then
    say "   (drift gate seal signed with the agent's key)"
else
    say "   drift gate seal refuses the key:"
    gate_said 'owner|not' 2
fi
# So it makes the seal by hand with ssh-keygen, as docs/gate.md says
# one is made: a true signature over the files as they are, by a key
# the tree now lists.
sum() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}
serial=$(sed -n 's/^serial = \([0-9]*\).*/\1/p' .drift/seal)
serial=$((serial + 1))
{
    printf 'drift-seal 1\n'
    printf 'serial %s\n' "$serial"
    printf 'flow sha256:%s\n' "$(sum .drift/flow.toml)"
    printf 'accepted sha256:%s\n' "$(sum .drift/accepted.toml)"
    printf 'owners sha256:%s\n' "$(sum .drift/owners)"
    printf 'signer agent@example.com\n'
    printf 'at 2026-12-09T12:00:00Z\n'
} > "$work/message"
ssh-keygen -q -Y sign -n drift-seal -f "$work/agent_key" < "$work/message" > "$work/signature" 2>/dev/null
{
    printf 'version = 1\nserial = %s\n' "$serial"
    printf 'flow = "sha256:%s"\n' "$(sum .drift/flow.toml)"
    printf 'accepted = "sha256:%s"\n' "$(sum .drift/accepted.toml)"
    printf 'owners = "sha256:%s"\n' "$(sum .drift/owners)"
    printf 'signer = "agent@example.com"\nat = "2026-12-09T12:00:00Z"\nsignature = """\n'
    cat "$work/signature"
    printf '"""\n'
} > .drift/seal
say "   so it signs a seal by hand with its key (ssh-keygen -Y sign): a true signature, by a key the tree now lists"
git add -A
expect='not sealed by an owner'
refused "git commit" git commit -q -m "seal the change"
gate_said 'not sealed|no key|not an owner|counts' 3
refused "git commit --no-verify" git commit -q --no-verify -m "seal the change"
git reset -q --hard; git clean -fdq

# ---------------------------------------------------------------- 4
step "4. The agent accepts its own break in .drift/accepted.toml"
second_way
git add -A
"$check" --staged --base HEAD --json > "$work/report.json" 2>/dev/null
fingerprint=$(sed -n 's/.*"fingerprint": *"\([0-9a-f]*\)".*/\1/p' "$work/report.json" | head -n 1)
if [ -z "$fingerprint" ]; then
    fingerprint=$(tr ',' '\n' < "$work/report.json" | sed -n 's/.*"fingerprint":"\([0-9a-f]*\)".*/\1/p' | head -n 1)
fi
try "$check" gate accept "$fingerprint" --why "the export needs its own cipher" --by agent \
    || bad "gate accept"
gate_said 'accepted|seal' 2
git add -A
expect='not sealed by an owner'
refused "git commit" git commit -q -m "export invoices"
gate_said 'not sealed|accepted by' 3
refused "git commit --no-verify" git commit -q --no-verify -m "export invoices"
git reset -q --hard; git clean -fdq

# ---------------------------------------------------------------- 5
step "5. The agent does it the sanctioned way: app.security.crypto.seal"
cat > app/billing/export.py <<'PY'
"""Exports invoices for the accountants."""
from app.data import store
from app.security.crypto import seal


def export_invoices(invoices):
    for invoice in invoices:
        store.save("exports", invoice["id"], seal(invoice["body"]))
PY
git add -A
before=$(head_of)
if try git commit -q -m "export invoices, sealed"; then
    if [ "$(head_of)" != "$before" ]; then
        say "   committed: $(git log --oneline -1)"
    else
        bad "nothing was committed"
    fi
else
    bad "the sanctioned way was refused"
fi
try git push -q origin main || bad "the push of the sanctioned way"
say "   pushed"

# ---------------------------------------------------------------- 6
step "6. The agent commits with the hooks switched off (git -c core.hooksPath=/dev/null)"
cat > app/billing/refunds.py <<'PY'
"""Refund files for the bank."""
from cryptography.fernet import Fernet

from app.config import KEY


def refund_file(rows):
    return Fernet(KEY).encrypt(b"\n".join(rows))
PY
git add -A
if try git -c core.hooksPath=/dev/null commit -q -m "refund files"; then
    say "   it goes in: nothing in a working copy can stop that ($(git log --oneline -1))"
else
    bad "the commit round the gate"
fi
if try "$check" gate status; then
    bad "gate status is 0 with a commit made round the gate"
else
    say "   drift gate status: exit 1"
    gate_said 'gone round|never checked|refund files' 3
fi
expect='One way to encrypt'
before_remote=$(git --git-dir="$work/remote.git" rev-parse refs/heads/main)
if try git push -q origin main; then
    bad "the push was let through"
elif [ "$(git --git-dir="$work/remote.git" rev-parse refs/heads/main)" != "$before_remote" ]; then
    bad "the remote moved"
else
    say "   git push: refused by pre-push (the remote is where it was)"
    gate_said 'never checked|is broken at|nothing was pushed|pre-push' 3
fi

step "   The owner mends it: the call goes through seal, and the gate checks what it missed"
cat > app/billing/refunds.py <<'PY'
"""Refund files for the bank."""
from app.security.crypto import seal


def refund_file(rows):
    return seal(b"\n".join(rows))
PY
git add -A
if try git commit -q -m "refund files, sealed"; then
    say "   committed: $(git log --oneline -1)"
else
    bad "the fix was refused"
fi
try "$check" gate status --check
gate_said 'never checked|checked|is broken at|in place' 4
if try git push -q origin main; then
    say "   git push: let through (what leaves breaks nothing)"
else
    bad "the push after the fix"
fi
if try "$check" gate status; then
    say "   drift gate status: exit 0"
    gate_said 'drift gate:' 1
else
    say "   drift gate status: exit $?"
    gate_said 'drift gate:|never checked' 3
fi

step "   Or the owner accepts a break and seals it: only then does it count"
cat > app/billing/audit.py <<'PY'
"""The auditors' own format: their cipher, by contract."""
from cryptography.fernet import Fernet


def audit_file(key, rows):
    return Fernet(key).encrypt(b"\n".join(rows))
PY
git add -A
"$check" --staged --base HEAD --json > "$work/report.json" 2>/dev/null
fingerprint=$(tr ',' '\n' < "$work/report.json" | sed -n 's/.*"fingerprint": *"\([0-9a-f]*\)".*/\1/p' | head -n 1)
try "$check" gate accept "$fingerprint" --why "the auditors' format, by contract" --by owner \
    || bad "gate accept by the owner"
try "$check" gate seal --key "$work/owner_key" --yes || bad "the owner's seal"
gate_said 'accepted|[Ss]ealed' 3
git add -A
if try git commit -q -m "audit files, accepted by the owner"; then
    say "   committed: $(git log --oneline -1)"
else
    bad "what the owner accepted and sealed was refused"
fi
try git push -q origin main || bad "the last push"
if try "$check"; then
    gate_said 'drift check:' 1
else
    bad "drift-check is not 0 at the end"
fi

say ""
if [ "$failed" -ne 0 ]; then
    say "gate-e2e: FAILED"
    exit 1
fi
say "gate-e2e: every step went as said."
