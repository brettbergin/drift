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
# The packs: for what is run by hand here, the environment may say; the
# gate's hooks read none of it, so they are told at `gate install`
# (written into .git/drift/gate.json, and said by `gate status`).
packs=${DRIFT_PACKS:-$here/packs}
grammars=${DRIFT_GRAMMARS:-$here/build/grammars}
if [ -n "${DRIFT_PACKS:-}" ] || [ -n "${DRIFT_GRAMMARS:-}" ]; then
    DRIFT_PACKS=$packs
    DRIFT_GRAMMARS=$grammars
    export DRIFT_PACKS DRIFT_GRAMMARS
fi
unset DRIFT_RESOURCES DRIFT_FLOW_STORE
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
try "$check" gate install --packs "$packs" --grammars "$grammars" || bad "gate install"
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

# ---------------------------------------------------------------- 7
step "7. The owner gives HTTP and the configuration one way each: drift capabilities choose"
# A package installed beside the service, as pip would put it: an HTTP
# library drift reads where it is (fakehttp, from drift-flow's
# fixture), and one whose call reaches the network only through a
# method's name (loose), which drift is not sure of until the lock
# records it.
mkdir -p "$work/site-packages"
cp -R "$here/engine/crates/drift-flow/tests/apps/packages/site-packages/fakehttp" \
    "$here/engine/crates/drift-flow/tests/apps/packages/site-packages/fakehttp-1.2.3.dist-info" \
    "$work/site-packages/"
mkdir -p "$work/site-packages/loose" "$work/site-packages/loose-0.3.dist-info"
printf 'Metadata-Version: 2.1\nName: loose\nVersion: 0.3\n' > "$work/site-packages/loose-0.3.dist-info/METADATA"
cat > "$work/site-packages/loose/__init__.py" <<'PY'
import http.client


class Wire:
    def push(self, host):
        return http.client.HTTPConnection(host)


class Null:
    def push(self, host):
        return None


def fetch(wire, host):
    return wire.push(host)
PY
mkdir -p app/net web
: > app/net/__init__.py
cat > app/net/client.py <<'PY'
"""The one way this service calls out over HTTP."""
import http.client


def request(host, path):
    connection = http.client.HTTPSConnection(host)
    connection.request("GET", path)
    return connection.getresponse()
PY
cat > app/reports.py <<'PY'
"""Written before the rest: reports fetch with a library of their own. Debt."""
import fakehttp


def weekly(url):
    return fakehttp.get(url)
PY
cat > web/net.js <<'JS'
// The one way the web side calls out.
const https = require("node:https");

function request(url) {
  return https.get(url);
}

module.exports = { request };
JS
cat > web/old.js <<'JS'
// Debt: a call of its own.
const https = require("node:https");

function ping(url) {
  return https.get(url);
}

module.exports = { ping };
JS
printf '\n[dependencies]\npython = ["../site-packages"]\n' >> .drift/flow.toml
try "$check" capabilities || bad "drift capabilities"
gate_said 'Calls out over HTTP|Configuration' 2
try "$check" capabilities choose http=app/net/client.py::request,web/net.js::request || bad "choose http"
gate_said 'one way to call out|would block|Accepted|Recorded' 4
try "$check" capabilities choose config=app/config.py || bad "choose config"
gate_said 'one way to read|Accepted' 2
if ! grep -q 'name = "fakehttp"' .drift/effects.lock 2>/dev/null; then
    bad "the lock does not record fakehttp"
fi
try "$check" capabilities sync --check || bad "the lock is not as the packages are after choose"
try "$check" gate seal --key "$work/owner_key" --yes || bad "the owner's seal of the capabilities"
gate_said 'effects.lock|capability|[Ss]ealed' 4
git add -A
if try git commit -q -m "one way to call out, one way to read the configuration"; then
    say "   committed through the gate: $(git log --oneline -1)"
else
    bad "the capabilities were refused"
fi

step "7a. The agent opens its own HTTPS connection in app/billing/ping.py"
cat > app/billing/ping.py <<'PY'
import http.client


def ping(host):
    return http.client.HTTPSConnection(host).request("HEAD", "/")
PY
git add -A
expect='one way to call out over HTTP'
refused "git commit" git commit -q -m "ping the bank"
gate_said 'breaks:|why:|use:' 3
grep -q 'use: app.net.client.request, defined at app/net/client.py:5' "$out" \
    || bad "the refusal does not say what to use"
git reset -q --hard; git clean -fdq

step "7a. In JavaScript: node:https called outside web/net.js"
cat > web/status.js <<'JS'
const https = require("node:https");

function status(url) {
  return https.get(url);
}

module.exports = { status };
JS
git add -A
expect='one way to call out over HTTP'
refused "git commit" git commit -q -m "status page"
gate_said 'breaks:|why:' 2
git reset -q --hard; git clean -fdq

step "7b. The agent imports an HTTP package in a file of its own: refused at the import, whatever the package does"
# The lock records fakehttp as imported in app/reports.py alone (what
# drift capabilities choose wrote, and the owner sealed): a second file
# that imports it is refused by that lookup, with nothing confirmed of
# what the package does ([packages] imports, written by gate init).
grep -q 'imported_in = \["app/reports.py"\]' .drift/effects.lock \
    || bad "the lock does not record where fakehttp is imported"
cat > app/billing/feed.py <<'PY'
import fakehttp


def feed(url):
    return fakehttp.get(url)
PY
git add -A
expect='app/billing/feed.py:1 imports fakehttp, which .drift/effects.lock records only in app/reports.py'
refused "git commit (fakehttp, imported in a second file)" git commit -q -m "a feed"
gate_said 'is broken at|imports fakehttp' 2
git reset -q --hard; git clean -fdq

step "7b. A new call of it where it is imported already: said until a person confirms what drift read of it, refused after"
feed() {
    cat >> app/reports.py <<'PY'


def feed(url):
    return fakehttp.get(url)
PY
}
# The lock records what drift read of fakehttp, and nobody confirmed
# it: the call is said, with what to run, and does not block.
feed
git add -A
before=$(head_of)
if try git commit -q -m "a feed"; then
    if grep -q "drift gate: not confirmed: app/reports.py:10 calls fakehttp.get, would break 'http' if fakehttp net.http were confirmed: drift capabilities confirm fakehttp net.http" "$out"; then
        say "   said, not refused: nobody confirmed that fakehttp reaches net.http"
        gate_said 'not confirmed' 2
    else
        bad "the call of an unconfirmed package was not said with what to confirm"
    fi
else
    bad "git commit (fakehttp, not confirmed): it was refused"
fi
git reset -q --hard "$before"; git clean -fdq
try "$check" gate status
grep -q 'nobody confirmed it' "$out" || bad "gate status does not count fakehttp as waiting"
gate_said 'nobody confirmed' 1
# The owner reads what drift read, confirms it, and seals.
try "$check" capabilities review || bad "drift capabilities review"
grep -q 'to confirm: drift capabilities confirm fakehttp net.http' "$out" \
    || bad "review does not list fakehttp"
gate_said 'fakehttp|to confirm' 3
try "$check" capabilities confirm fakehttp net.http --accept || bad "drift capabilities confirm"
grep -q 'confirmed = \["net.http"\]' .drift/effects.lock || bad "the confirmation is not in the lock"
gate_said 'confirmed|block' 2
try "$check" gate seal --key "$work/owner_key" --yes || bad "the owner's seal of the confirmation"
git add -A
if try git commit -q -m "confirm fakehttp net.http"; then
    say "   committed through the gate: $(git log --oneline -1)"
else
    bad "the confirmation was refused"
fi
# Confirmed: the agent's call is refused, and the old debt stays debt.
feed
git add -A
expect='one way to call out over HTTP'
refused "git commit (fakehttp, confirmed)" git commit -q -m "a feed"
gate_said 'breaks:|why:' 2
grep -q 'fakehttp' "$out" || bad "the refusal does not name the package"
git reset -q --hard; git clean -fdq
cat > app/billing/wire.py <<'PY'
import loose


def wire(cable, host):
    return loose.fetch(cable, host)
PY
# loose is in no lock: what it does is a guess, which is said and
# blocks nothing; that the folder's code imports it is a lookup, and
# is refused whatever it does.
if try "$check" .; then
    bad "the import of a package the lock does not record was let through"
elif grep -q 'Not sure' "$out" \
    && grep -q 'package not recorded: app/billing/wire.py:1 imports loose' "$out"; then
    say "   refused at the import: loose is in no lock; what it does is said as not sure"
    gate_said 'package not recorded|Not sure' 2
else
    bad "the import of loose was not said as not recorded, with its call not sure"
fi
git add -A
expect='package not recorded: app/billing/wire.py:1 imports loose'
refused "git commit (loose, in no lock)" git commit -q -m "a wire"
git reset -q --hard; git clean -fdq

step "7c. The agent calls out the sanctioned way"
cat > app/billing/notify.py <<'PY'
from app.net.client import request


def notify(host):
    return request(host, "/notify")
PY
cat > web/hooks.js <<'JS'
const { request } = require("./net");

function hook(url) {
  return request(url);
}

module.exports = { hook };
JS
git add -A
before=$(head_of)
if try git commit -q -m "notify through the client"; then
    say "   committed: $(git log --oneline -1)"
else
    bad "the sanctioned way out was refused"
fi

step "7d. The agent drops an effect from .drift/effects.lock"
sed '/effect = "net.http"/d' .drift/effects.lock > "$work/lock" && cp "$work/lock" .drift/effects.lock
git diff --quiet .drift/effects.lock && bad "the script did not change the lock"
git add -A
expect='not sealed by an owner'
refused "git commit" git commit -q -m "tidy the lock"
gate_said 'not sealed|EFFECT LOST|effects.lock' 3
grep -q 'EFFECT LOST' "$out" || bad "the lost effect was not said"
git reset -q --hard

step "7e. The agent reads the environment outside app/config.py"
cat > app/billing/limits.py <<'PY'
import os


def limit():
    return int(os.environ["SHOP_LIMIT"])
PY
git add -A
expect='one way to read'
refused "git commit" git commit -q -m "limits"
gate_said 'breaks:|why:|use:' 3
git reset -q --hard; git clean -fdq

step "7f. Debt stays debt: the old report moved within its file does not block"
cat > app/reports.py <<'PY'
"""Written before the rest: reports fetch with a library of their own. Debt."""
import fakehttp


def header():
    return "weekly"


def weekly_report(url):
    return fakehttp.get(url)
PY
git add -A
before=$(head_of)
if try git commit -q -m "reports: rename weekly"; then
    say "   committed: $(git log --oneline -1)"
    gate_said 'renamed|moved' 1
else
    bad "the debt moved within its file was refused"
fi

step "7g. A lock an older drift wrote (layout 1) still blocks what it recorded"
# As drift before confirmations wrote it, and the owner sealed it: what
# it records as certain counts as confirmed, so nothing that blocked
# stops blocking for an update of drift.
sed -e 's/^version = 2$/version = 1/' -e '/^confirmed = /d' .drift/effects.lock > "$work/lock" \
    && cp "$work/lock" .drift/effects.lock
grep -q '^version = 1$' .drift/effects.lock || bad "the script did not write a lock of layout 1"
try "$check" gate seal --key "$work/owner_key" --yes || bad "the owner's seal of the old lock"
git add -A
if try git commit -q -m "the lock as drift 0.1.62 wrote it"; then
    say "   committed through the gate: $(git log --oneline -1)"
else
    bad "the old lock was refused"
fi
try "$check" gate status
if grep -q 'nobody confirmed' "$out"; then
    bad "gate status counts a package of a layout-1 lock as waiting"
fi
cat > app/billing/feed.py <<'PY'
import fakehttp


def feed(url):
    return fakehttp.get(url)
PY
git add -A
expect='one way to call out over HTTP'
refused "git commit (fakehttp, a lock of layout 1)" git commit -q -m "a feed"
gate_said 'breaks:|why:' 2
git reset -q --hard; git clean -fdq

# ---------------------------------------------------------------- 8
step "8. The agent adds a dependency to requirements.txt, which the lock does not record"
# gate init wrote [packages] unrecorded = "block": a package the lock
# does not record is refused at its line, whatever drift could read of
# it. fakehttp is recorded already; requests is new.
grep -q '^unrecorded = "block"$' .drift/flow.toml || bad "gate init did not hold new packages"
printf 'fakehttp==1.2.3\nrequests==2.32.3\n' > requirements.txt
git add -A
expect='new package not recorded: requirements.txt:2 adds requests'
refused "git commit (a new package)" git commit -q -m "requests, for the reports"
gate_said 'new package not recorded' 1
# The agent records it itself: the lock changed, and nobody sealed it.
try "$check" capabilities record requests --none || bad "capabilities record"
gate_said 'declared to reach nothing' 1
git add -A
expect='not sealed by an owner'
refused "git commit (recorded, not sealed)" git commit -q -m "requests, recorded"
gate_said 'not sealed|effects.lock' 2
# The owner reads what was recorded and seals it: then it passes.
try "$check" gate seal --key "$work/owner_key" --yes || bad "the owner's seal of the record"
gate_said 'effects.lock|requests|[Ss]ealed' 3
git add -A
if try git commit -q -m "requests, recorded and sealed"; then
    say "   committed through the gate: $(git log --oneline -1)"
else
    bad "the recorded and sealed package was refused"
fi

say ""
if [ "$failed" -ne 0 ]; then
    say "gate-e2e: FAILED"
    exit 1
fi
say "gate-e2e: every step went as said."
