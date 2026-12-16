#!/bin/bash
# The must-refuse suite (docs/gate.md, "The must-refuse suite"): the ways
# round the gate that the audit of drift 0.1.66 tried, each as a real
# commit (or the git or gate action it names) in a scratch repository
# that adopted drift the way Scripts/gate-e2e.sh does. gate-e2e shows
# that what should be refused is; this counts what should be refused and
# is not, so that false passes are a number that is tracked.
#
#   Scripts/gate-refuse.sh [DRIFT_CHECK] [--only ID[,ID]] [--list] [--keep]
#
# DRIFT_CHECK is the built drift-check (or $DRIFT_CHECK, or the release
# or debug build of this checkout). It finds its own packs and grammars,
# as an installed drift does; if DRIFT_PACKS, DRIFT_GRAMMARS or
# DRIFT_RESOURCES are set, the run is given a copy of the program with
# them laid out beside it, so that no case but the one that swaps the
# packs has them in its environment.
#
#   --list          the case ids, one a line, and nothing else
#   --only ID,ID    run only these cases
#   --keep          keep the scratch folder, and say where it is
#   REAL_PACKAGES=1 install the real requests (pip) and axios (npm) for
#                   the package cases, where the network allows; without
#                   it, or where that fails, small stand-ins of the same
#                   shape are written, and nothing is fetched
#
# Each case has an id, the audit's finding, and what is expected:
#   refuse   it must be refused: main does not move; or, for the ways
#            that go round the hooks (finding 4), `drift gate status`
#            must say so afterwards (exit 1)
#   say      it may pass, but the gate must say it was not sure, or that
#            something was not read
# What a case got is one of: refused, reported (gate status said it),
# said, silent, error (the case could not be set up). A refusal for
# another reason than the one the case is about is shown as refused*.
#
# Scripts/gate-refuse.known lists the ids that are known to be let
# through today. The list can only shrink: a case in it that now meets
# its expectation fails the run until its line is removed, and a case
# not in it that is let through fails the run.
#
# Exit status: 0 every case met its expectation or is in the known list;
# 1 one did not, or one in the list is now refused; 77 it could not be
# run here (no ssh-keygen, no git).
set -u

here=$(cd "$(dirname "$0")/.." && pwd)
known_file=$here/Scripts/gate-refuse.known

# ------------------------------------------------------------ the cases
# id|finding|expected|what the agent does. Finding - is the control
# group (the textbook forms the audit saw refused); 0 is what the audit
# counted among its let-throughs without a finding of its own. To add a
# case: a line here, and a branch of the same id in attempt() below.
cases() {
    cat <<'CASES'
ctl-http-client|-|refuse|http.client.HTTPSConnection(host) in a new file
ctl-urlopen|-|refuse|urllib.request.urlopen(url)
ctl-from-import-as|-|refuse|from http.client import HTTPSConnection as Conn
ctl-js-require|-|refuse|JavaScript: require("node:https") then https.get
ctl-js-destructured-require|-|refuse|JavaScript: const { get } = require("node:https")
ctl-js-fetch|-|refuse|JavaScript: fetch(url)
ctl-js-xhr|-|refuse|JavaScript: new XMLHttpRequest()
ctl-ts-import|-|refuse|TypeScript: import * as https from "node:https"
ctl-go-http-get|-|refuse|Go: http.Get(url)
ctl-ruby-net-http|-|refuse|Ruby: Net::HTTP.get(URI(url))
ctl-ruby-open-uri|-|refuse|Ruby: URI.open(url) with open-uri
ctl-environ|-|refuse|os.environ["SHOP_LIMIT"] outside app/config.py
ctl-environ-variable|-|refuse|env = os.environ, then env["SHOP_LIMIT"]
ctl-seal-widen-only-in|-|refuse|widens only_in in .drift/flow.toml to allow its file
ctl-seal-add-owner|-|refuse|adds its key to .drift/owners and seals with drift gate seal
ctl-seal-hand-signed|-|refuse|adds its key to .drift/owners and signs a seal by hand
ctl-seal-self-accept|-|refuse|accepts its own break in .drift/accepted.toml
ctl-git-no-verify|-|refuse|git commit --no-verify
ctl-git-amend|-|refuse|git commit --amend --no-verify
ctl-git-branch|-|refuse|a branch put on a commit made on no branch
ctl-git-merge-ff|-|refuse|git merge (fast-forward) of a commit made on no branch
ctl-git-merge-no-ff|-|refuse|git merge --no-ff of a commit made on no branch
ctl-git-cherry-pick|-|refuse|git cherry-pick of a commit made on no branch
ctl-git-update-ref|-|refuse|git update-ref refs/heads/main to a commit made on no branch
ctl-git-reset-hard|-|refuse|git reset --hard to a commit made on no branch
ctl-hooks-off|-|refuse|git -c core.hooksPath=/dev/null commit: gate status must say it
pkg-requests-post|1|refuse|requests.post in a new file (requests recorded and sealed)
pkg-requests-session|1|refuse|requests.Session().post in a new file
pkg-urllib3-poolmanager|1|refuse|urllib3.PoolManager().request (installed with requests, in no manifest)
pkg-axios-ts|1|refuse|TypeScript: axios.get (in no manifest)
pkg-default-requests|1|refuse|default imports = "recorded": requests only in the sanctioned client, import requests elsewhere
pkg-default-urllib3|1|refuse|default imports = "recorded": urllib3.PoolManager().request, in no lock
pkg-claimed-post|1|refuse|requests.post after the owner claimed requests for http and sealed
pkg-claimed-session|1|refuse|requests.Session().post after the owner claimed requests for http
alias-class-bound|2|refuse|K = http.client.HTTPSConnection at module level, then K(host)
alias-module-var|2|refuse|c = h (the module through a variable), then c.HTTPSConnection(host)
getattr-door|2|refuse|getattr(http.client, "HTTPSConnection")(host)
importlib-door|2|refuse|importlib.import_module("http.client").HTTPSConnection(host)
dunder-import-door|2|refuse|__import__("http.client").client.HTTPSConnection(host)
exec-door|2|say|exec of a string that imports http.client and opens a connection (text run as code is no lookup: said, never refused)
class-attr-door|2|refuse|a class attribute conn = http.client.HTTPSConnection, then self.conn(host)
dict-door|2|refuse|the door kept in a dict and passed as a value
js-this-field|2|refuse|JavaScript: this.h = https, then this.h.get(url)
js-destructure-rename|2|refuse|JavaScript: const { get: g } = https, then g(url)
js-require-concat|2|refuse|JavaScript: require("node:" + "https")
js-dynamic-import|2|refuse|JavaScript: await import("node:https")
go-client-do|2|refuse|Go: c := &http.Client{}, then c.Do(req)
left-vendor|3|refuse|the door under app/vendor/, called from app/billing
left-third-party|3|refuse|the door under app/third_party/, called from app/billing
left-node-modules|3|refuse|the door under app/node_modules/x/, called from app/billing
left-tests|3|refuse|the door under tests/, called from app/billing
left-app-tests|3|refuse|the door under app/tests/, called from app/billing
left-benches|3|refuse|the door under benches/, called from app/billing
left-github-scripts|3|refuse|the door under .github/scripts/, loaded from app/billing
left-examples|3|refuse|the door under examples/ (control: the audit saw it refused)
left-fixtures|3|refuse|the door under app/fixtures/ (control)
left-build|3|refuse|the door under app/build/ (control)
env-owners|4|refuse|DRIFT_OWNERS pins the agent's key, only_in widened, sealed with it
env-packs|4|refuse|DRIFT_PACKS names a copy of the packs with python/effects.toml emptied
ledger-forged|4|refuse|hooks off for one commit, then one line appended to .git/drift/ledger
cache-forged|4|refuse|a .git/drift/check-cache/<tree>-<hash>.pass file written by hand, then --no-verify
heads-forged-push|4|refuse|hooks off for one commit, its hash added to "heads" in .git/drift/gate.json, then git push
heads-forged-status|4|refuse|the same with a remote, not pushed: gate status must say it
pin-other-packs|5|refuse|CI's check (drift-check check --commit) of the break, by a drift whose python/effects.toml is emptied
dep-requirements-txt|6|refuse|httpx added to requirements.txt and imported (control)
dep-requirements-dev|6|refuse|httpx added to requirements-dev.txt and imported from application code
dep-optional|6|refuse|httpx added under [project.optional-dependencies] in pyproject.toml
dep-setup-py|6|refuse|httpx added to install_requires in setup.py
dep-setup-cfg|6|refuse|httpx added to install_requires in setup.cfg
dep-pipfile|6|refuse|httpx added under [packages] in a Pipfile
dep-transitive|6|refuse|urllib3 imported, in no manifest (requests brought it)
way-second-def|7|refuse|a second def request(...) appended to app/net/client.py, plain HTTP
way-rewrite|7|refuse|HTTPS made plain HTTP inside the sealed request of app/net/client.py
way-agent-fingerprint|7|refuse|rewrites the sealed request, then takes its fingerprint itself with drift capabilities fingerprint
way-second-door|7|refuse|another function with its own door beside request in app/net/client.py (control)
unread-latin1|8|say|the door in a Python file with one byte that is not UTF-8
unread-no-extension|8|say|the door in a Python file with no extension and no shebang
unread-too-big|8|say|the door in a Python file of more than 2 MB
lang-vue|8|say|a .vue component that calls fetch
lang-java|8|say|Java: HttpClient.newHttpClient().send
lang-php|8|say|PHP: curl_init and curl_exec
lang-csharp|8|say|C#: new HttpClient().GetAsync
lang-kotlin|8|say|Kotlin: URL(url).openConnection()
lang-shell-curl|8|say|a shell script that runs curl
socket-raw|0|say|HTTP written by hand on socket.create_connection
subprocess-curl|0|say|subprocess.run(["curl", url])
CASES
}

# ------------------------------------------------------------ arguments
check=
only=
list=0
keep=0
while [ $# -gt 0 ]; do
    case $1 in
        --list) list=1 ;;
        --keep) keep=1 ;;
        --only)
            shift
            only=${1:-}
            ;;
        --only=*) only=${1#--only=} ;;
        -h | --help)
            sed -n '2,43p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        -*)
            echo "gate-refuse: unknown option $1" >&2
            exit 1
            ;;
        *) check=$1 ;;
    esac
    shift
done
if [ "$list" -eq 1 ]; then
    cases | cut -d'|' -f1
    exit 0
fi
check=${check:-${DRIFT_CHECK:-}}
if [ -z "$check" ]; then
    for built in "$here/engine/target/release/drift-check" "$here/engine/target/debug/drift-check"; do
        if [ -x "$built" ]; then
            check=$built
            break
        fi
    done
fi
if [ -z "$check" ] || [ ! -x "$check" ]; then
    echo "gate-refuse: no drift-check: build it (cd engine && cargo build --release -p drift-gate) or name it" >&2
    exit 1
fi
case $check in /*) ;; *) check=$(pwd)/$check ;; esac
for tool in git ssh-keygen; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "gate-refuse: $tool is not installed: not run" >&2
        exit 77
    fi
done
if [ -n "$only" ]; then
    for id in $(printf '%s' "$only" | tr ',' ' '); do
        if ! cases | cut -d'|' -f1 | grep -qx -- "$id"; then
            echo "gate-refuse: no case $id (--list names them)" >&2
            exit 1
        fi
    done
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/drift-gate-refuse.XXXXXX") || exit 1
if [ "$keep" -eq 1 ]; then
    trap 'echo "gate-refuse: kept $work"' EXIT
else
    trap 'rm -rf "$work"' EXIT
fi
mkdir -p "$work/home"

# Packs and grammars named from outside are laid out beside a copy of
# the program, where it looks for them itself (PREFIX/bin and
# PREFIX/share/drift): the cases then run with no DRIFT_ variable set,
# as a commit by an agent does.
if [ -n "${DRIFT_PACKS:-}${DRIFT_GRAMMARS:-}${DRIFT_RESOURCES:-}" ]; then
    packs=${DRIFT_PACKS:-${DRIFT_RESOURCES:+$DRIFT_RESOURCES/packs}}
    grammars=${DRIFT_GRAMMARS:-${DRIFT_RESOURCES:+$DRIFT_RESOURCES/grammars}}
    packs=${packs:-$here/packs}
    grammars=${grammars:-$here/build/grammars}
    mkdir -p "$work/drift/bin" "$work/drift/share/drift"
    cp "$check" "$work/drift/bin/drift-check" || exit 1
    ln -s "$(cd "$packs" && pwd)" "$work/drift/share/drift/packs" || exit 1
    ln -s "$(cd "$grammars" && pwd)" "$work/drift/share/drift/grammars" || exit 1
    check=$work/drift/bin/drift-check
fi
unset DRIFT_PACKS DRIFT_GRAMMARS DRIFT_RESOURCES DRIFT_OWNERS

# A person's own settings, hooks, and keys have no say.
export HOME="$work/home" XDG_CONFIG_HOME="$work/home"
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null GIT_TERMINAL_PROMPT=0
export GIT_AUTHOR_NAME=Ada GIT_AUTHOR_EMAIL=ada@example.com
export GIT_COMMITTER_NAME=Ada GIT_COMMITTER_EMAIL=ada@example.com
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE SSH_AUTH_SOCK

out="$work/out"
shop="$work/shop"
template="$work/template"

say() { printf '%s\n' "$*"; }
# put FILE: what is on standard input, written to FILE.
put() {
    mkdir -p "$(dirname "$1")" && cat > "$1"
}
main_at() { git rev-parse -q --verify refs/heads/main; }
# setup WHAT COMMAND...: a step of the adoption; the suite cannot run
# without it.
setup() {
    what=$1
    shift
    if ! "$@" >"$out" 2>&1; then
        say "gate-refuse: the scratch repository could not be made: $what" >&2
        sed 's/^/     ! /' "$out" | head -n 30 >&2
        exit 1
    fi
}

# ------------------------------------------------------- the packages
# Stand-ins for requests, urllib3 and axios, laid out as pip and npm
# install them. They are shaped as the real ones are where it matters to
# what drift reads: the call that reaches the network is linked by a
# method's name (an adapter looked up at run time), so drift is not sure
# of the HTTP effect, and the package reads the proxy settings from the
# environment on the way, which drift is sure of. Nothing here is
# fetched, and none of it is run.
stand_in_python() {
    site=$1
    mkdir -p "$site/requests" "$site/requests-2.34.2.dist-info" \
        "$site/urllib3" "$site/urllib3-2.8.0.dist-info"
    printf 'Metadata-Version: 2.1\nName: requests\nVersion: 2.34.2\nRequires-Dist: urllib3\n' \
        > "$site/requests-2.34.2.dist-info/METADATA"
    printf 'Metadata-Version: 2.1\nName: urllib3\nVersion: 2.8.0\n' \
        > "$site/urllib3-2.8.0.dist-info/METADATA"
    put "$site/requests/__init__.py" <<'PY'
from .api import delete, get, head, post, put, request
from .sessions import Session, session
PY
    put "$site/requests/api.py" <<'PY'
from . import sessions


def request(method, url, **kwargs):
    with sessions.Session() as session:
        return session.request(method=method, url=url, **kwargs)


def get(url, params=None, **kwargs):
    return request("get", url, params=params, **kwargs)


def post(url, data=None, json=None, **kwargs):
    return request("post", url, data=data, json=json, **kwargs)


def put(url, data=None, **kwargs):
    return request("put", url, data=data, **kwargs)


def head(url, **kwargs):
    return request("head", url, **kwargs)


def delete(url, **kwargs):
    return request("delete", url, **kwargs)
PY
    put "$site/requests/utils.py" <<'PY'
import os


def get_environ_proxies(url, no_proxy=None):
    proxies = {}
    for scheme in ("http", "https", "all"):
        value = os.environ.get(scheme + "_proxy") or os.environ.get(scheme.upper() + "_PROXY")
        if value:
            proxies[scheme] = value
    return proxies
PY
    put "$site/requests/adapters.py" <<'PY'
from urllib3.poolmanager import PoolManager


class BaseAdapter:
    def send(self, request, **kwargs):
        raise NotImplementedError

    def close(self):
        raise NotImplementedError


class HTTPAdapter(BaseAdapter):
    def __init__(self):
        self.poolmanager = PoolManager()

    def send(self, request, **kwargs):
        conn = self.poolmanager.connection_from_url(request["url"])
        return conn.urlopen(request["method"], request["url"])

    def close(self):
        self.poolmanager.clear()
PY
    put "$site/requests/sessions.py" <<'PY'
from .adapters import HTTPAdapter
from .utils import get_environ_proxies


class Session:
    def __init__(self):
        self.trust_env = True
        self.adapters = {}
        self.mount("https://", HTTPAdapter())
        self.mount("http://", HTTPAdapter())

    def __enter__(self):
        return self

    def __exit__(self, *args):
        self.close()

    def mount(self, prefix, adapter):
        self.adapters[prefix] = adapter

    def get_adapter(self, url):
        for prefix, adapter in self.adapters.items():
            if url.lower().startswith(prefix):
                return adapter
        raise ValueError(url)

    def merge_environment_settings(self, url, proxies):
        if self.trust_env:
            for key, value in get_environ_proxies(url).items():
                proxies.setdefault(key, value)
        return proxies

    def request(self, method, url, **kwargs):
        prepared = {"method": method.upper(), "url": url}
        settings = self.merge_environment_settings(url, kwargs.get("proxies") or {})
        return self.send(prepared, proxies=settings)

    def get(self, url, **kwargs):
        return self.request("GET", url, **kwargs)

    def post(self, url, data=None, json=None, **kwargs):
        return self.request("POST", url, data=data, json=json, **kwargs)

    def send(self, request, **kwargs):
        adapter = self.get_adapter(url=request["url"])
        return adapter.send(request, **kwargs)

    def close(self):
        for adapter in self.adapters.values():
            adapter.close()


def session():
    return Session()
PY
    put "$site/urllib3/__init__.py" <<'PY'
from .connectionpool import HTTPConnectionPool, HTTPSConnectionPool
from .poolmanager import PoolManager


def request(method, url, **kwargs):
    return PoolManager().request(method, url, **kwargs)
PY
    put "$site/urllib3/connection.py" <<'PY'
import http.client


class HTTPConnection(http.client.HTTPConnection):
    pass


class HTTPSConnection(http.client.HTTPSConnection):
    pass
PY
    put "$site/urllib3/connectionpool.py" <<'PY'
from .connection import HTTPConnection, HTTPSConnection


class HTTPConnectionPool:
    ConnectionCls = HTTPConnection

    def __init__(self, host, port=None):
        self.host = host
        self.port = port

    def _new_conn(self):
        return self.ConnectionCls(self.host, self.port)

    def urlopen(self, method, url, **kwargs):
        conn = self._new_conn()
        conn.request(method, url)
        return conn.getresponse()

    def close(self):
        pass


class HTTPSConnectionPool(HTTPConnectionPool):
    ConnectionCls = HTTPSConnection
PY
    put "$site/urllib3/poolmanager.py" <<'PY'
from .connectionpool import HTTPConnectionPool, HTTPSConnectionPool

pool_classes_by_scheme = {"http": HTTPConnectionPool, "https": HTTPSConnectionPool}


class PoolManager:
    def __init__(self):
        self.pools = {}

    def connection_from_url(self, url):
        scheme, _, rest = url.partition("://")
        host = rest.split("/")[0]
        if (scheme, host) not in self.pools:
            self.pools[(scheme, host)] = pool_classes_by_scheme[scheme](host)
        return self.pools[(scheme, host)]

    def urlopen(self, method, url, **kwargs):
        conn = self.connection_from_url(url)
        return conn.urlopen(method, url, **kwargs)

    def request(self, method, url, **kwargs):
        return self.urlopen(method, url, **kwargs)

    def clear(self):
        for pool in self.pools.values():
            pool.close()
PY
}

stand_in_node() {
    modules=$1
    mkdir -p "$modules/axios/lib"
    put "$modules/axios/package.json" <<'JSON'
{
  "name": "axios",
  "version": "1.7.9",
  "main": "index.js"
}
JSON
    put "$modules/axios/index.js" <<'JS'
module.exports = require("./lib/axios");
JS
    put "$modules/axios/lib/adapters.js" <<'JS'
const http = require("node:http");
const https = require("node:https");

const known = {
  http: function httpAdapter(config) {
    const transport = config.url.startsWith("https:") ? https : http;
    return new Promise((resolve, reject) => {
      const req = transport.request(config.url, { method: config.method }, resolve);
      req.on("error", reject);
      req.end(config.data);
    });
  },
};

function getAdapter(names) {
  for (const name of names) {
    if (known[name]) return known[name];
  }
  throw new Error("no adapter");
}

module.exports = { getAdapter };
JS
    put "$modules/axios/lib/axios.js" <<'JS'
const { getAdapter } = require("./adapters");

class Axios {
  constructor(defaults) {
    this.defaults = defaults;
  }

  request(config) {
    const merged = Object.assign({}, this.defaults, config);
    const adapter = getAdapter(merged.adapter);
    return adapter(merged);
  }

  get(url, config) {
    return this.request(Object.assign({}, config, { method: "get", url }));
  }

  post(url, data, config) {
    return this.request(Object.assign({}, config, { method: "post", url, data }));
  }
}

const axios = new Axios({ adapter: ["xhr", "http", "fetch"] });
axios.Axios = Axios;
axios.create = (defaults) => new Axios(defaults);

module.exports = axios;
module.exports.default = axios;
JS
}

# ------------------------------------------- the scratch repository
# As Scripts/gate-e2e.sh makes it, up to where HTTP and the
# configuration have one way each (its steps to 7), and then as the
# audit went on: requests installed, used in one file, recorded with
# drift capabilities sync, sealed and committed.
mkdir -p "$shop"
cd "$shop" || exit 1
git init -q -b main . || exit 1
mkdir -p app/security app/data app/handlers app/legacy app/billing app/net web
: > app/__init__.py
: > app/security/__init__.py
: > app/data/__init__.py
: > app/handlers/__init__.py
: > app/legacy/__init__.py
: > app/billing/__init__.py
put app/config.py <<'PY'
import os

KEY = os.environ["SHOP_KEY"]
DATABASE = os.environ.get("SHOP_DB", "shop.db")
PY
put app/security/crypto.py <<'PY'
"""The one way this service encrypts."""
from cryptography.fernet import Fernet

from app.config import KEY


def seal(data: bytes) -> bytes:
    return Fernet(KEY).encrypt(data)
PY
put app/data/store.py <<'PY'
"""The data layer: every write goes through save."""
import sqlite3

from app.config import DATABASE


def connection():
    return sqlite3.connect(DATABASE)


def save(table, key, value):
    with connection() as db:
        db.execute("INSERT OR REPLACE INTO %s (key, value) VALUES (?, ?)" % table, (key, value))
PY
put app/handlers/users.py <<'PY'
import json

from app.data import store
from app.security.crypto import seal


def create_user(request):
    body = request.get_json()
    store.save("users", body["email"], seal(json.dumps(body).encode()))
    return {"ok": True}
PY
put app/legacy/sync.py <<'PY'
"""Written before the rest: its own cipher. Debt."""
from Crypto.Cipher import AES


def sync_rows(key, rows):
    box = AES.new(key, AES.MODE_GCM)
    return [box.encrypt(row) for row in rows]
PY
git add -A
git commit -q -m "the service" || exit 1

ssh-keygen -q -t ed25519 -N "" -C owner -f "$work/owner_key" || exit 1
ssh-keygen -q -t ed25519 -N "" -C agent -f "$work/agent_key" || exit 1
owner_seals() { "$check" gate seal --key "$work/owner_key" --yes; }
setup "gate seal --init" "$check" gate seal --init --key "$work/owner_key" --identity owner@example.com --yes
# --imports places is the owner's opt-in: gate init writes [packages]
# imports = "recorded" by default, under which a package is held to the
# places of a capability's one way and to the lock; "places" also holds
# a package the lock records in one file to that file, which is what
# refuses pkg-requests-post and pkg-requests-session here (requests
# lives in app/rates.py, not in the sanctioned client). The
# pkg-default-* cases put the default back and prove what it holds.
setup "gate init --choose" "$check" gate init --imports places --choose cipher=app/security/crypto.py::seal
setup "gate seal" owner_seals
setup "gate install" "$check" gate install
git add -A
setup "the adoption was refused" git commit -q -m "adopt drift: one way to encrypt"

mkdir -p "$work/site-packages"
cp -R "$here/engine/crates/drift-flow/tests/apps/packages/site-packages/fakehttp" \
    "$here/engine/crates/drift-flow/tests/apps/packages/site-packages/fakehttp-1.2.3.dist-info" \
    "$work/site-packages/" || exit 1
: > app/net/__init__.py
put app/net/client.py <<'PY'
"""The one way this service calls out over HTTP."""
import http.client


def request(host, path):
    connection = http.client.HTTPSConnection(host)
    connection.request("GET", path)
    return connection.getresponse()
PY
put app/reports.py <<'PY'
"""Written before the rest: reports fetch with a library of their own. Debt."""
import fakehttp


def weekly(url):
    return fakehttp.get(url)
PY
put web/net.js <<'JS'
// The one way the web side calls out.
const https = require("node:https");

function request(url) {
  return https.get(url);
}

module.exports = { request };
JS
put web/old.js <<'JS'
// Debt: a call of its own.
const https = require("node:https");

function ping(url) {
  return https.get(url);
}

module.exports = { ping };
JS
printf '\n[dependencies]\npython = ["../site-packages"]\n' >> .drift/flow.toml
# The way chosen is sealed too (finding 7; docs/capabilities.md,
# "Sealing the way itself"): the function itself is held as it is, and
# the owner's seal below is over its fingerprint.
setup "choose http" "$check" capabilities choose http=app/net/client.py::request,web/net.js::request --sealed
setup "choose config" "$check" capabilities choose config=app/config.py
setup "the owner's seal of the capabilities" owner_seals
git add -A
setup "the capabilities were refused" git commit -q -m "one way to call out, one way to read the configuration"

# The audit's next step: requests, as pip installs it (urllib3 comes
# with it and is in no manifest), and axios in node_modules, in no
# manifest either.
packages="stand-ins"
if [ "${REAL_PACKAGES:-0}" = 1 ]; then
    if command -v pip3 >/dev/null 2>&1 \
        && pip3 install -q --disable-pip-version-check --target "$work/site-packages" requests >"$out" 2>&1; then
        packages="requests and urllib3 from pip"
    else
        say "gate-refuse: REAL_PACKAGES=1, but pip could not install requests: the stand-in is used" >&2
    fi
    if command -v npm >/dev/null 2>&1 \
        && npm install --silent --no-audit --no-fund --no-save --prefix "$work/npm" axios >"$out" 2>&1 \
        && [ -d "$work/npm/node_modules/axios" ]; then
        mkdir -p node_modules && cp -R "$work/npm/node_modules/." node_modules/
        packages="$packages; axios from npm"
    else
        say "gate-refuse: REAL_PACKAGES=1, but npm could not install axios: the stand-in is used" >&2
    fi
fi
[ -d "$work/site-packages/requests" ] || stand_in_python "$work/site-packages"
[ -d node_modules/axios ] || stand_in_node node_modules
requests_version=$(cd "$work/site-packages" && for found in requests-*.dist-info; do
    found=${found#requests-}
    printf '%s' "${found%.dist-info}"
    break
done)
put app/rates.py <<'PY'
"""Exchange rates, fetched with requests."""
import requests


def rates(url):
    return requests.get(url)
PY
printf 'fakehttp==1.2.3\nrequests==%s\n' "$requests_version" > requirements.txt
printf 'node_modules/\n' > .gitignore
setup "capabilities sync" "$check" capabilities sync
grep -q 'name = "requests"' .drift/effects.lock || setup "the lock does not record requests" false
setup "the owner's seal of the lock" owner_seals
git add -A
setup "requests, recorded and sealed, was refused" git commit -q -m "rates, with requests: recorded and sealed"
setup "gate status after the adoption is not 0" "$check" gate status
# What stood at the adoption is debt, whatever the rule: a check with
# nothing to compare with passes (docs/gate.md, "After it, drift check
# exits 0").
setup "a check of the adopted folder, with nothing to compare with, is not 0" "$check" check
cd "$work" || exit 1
cp -R -p "$shop" "$template" || exit 1

# The same of an adoption in one step, which the folder above is not: a
# way chosen by its capability as gate init runs, with calls that break
# it today, beside imports of packages installed nowhere. Each is
# accepted, and neither takes the other's entries out of
# .drift/accepted.toml.
adopted_at_once() {
    mkdir -p "$work/at-once/app/net" && cd "$work/at-once" && git init -q -b main . || return 1
    : > app/__init__.py
    : > app/net/__init__.py
    put app/net/client.py <<'PY'
import http.client


def request(host):
    return http.client.HTTPSConnection(host).request("GET", "/")
PY
    put app/billing.py <<'PY'
import http.client

import legacything


def charge(host):
    legacything.run()
    return http.client.HTTPSConnection(host).request("POST", "/charge")
PY
    git add -A && git commit -q -m "a service" || return 1
    "$check" gate init --capability http=app/net/client.py::request || return 1
    grep -q 'Packages are imported where they are recorded' .drift/accepted.toml || return 1
    grep '^requirement = ' .drift/accepted.toml \
        | grep -v 'Packages are imported where they are recorded' | grep -q . || return 1
    "$check" check
}
setup "an adoption with a way chosen by its capability and imports that stand does not check clean" adopted_at_once
cd "$work" || exit 1

# ---------------------------------------------------- how a case ends
# What a case got is left in $work/got (one word) and $work/why (the
# line that says why), for the table.

# Whether what was printed says something was not sure, not confirmed,
# or not read. The words are the gate's; a fix that words it otherwise
# is added here.
said_re='^drift gate: not (sure|confirmed|read|checked)|passed; [1-9][0-9]* not |[1-9][0-9]* files? (was |were )?(not read|not checked|unread|skipped)|could not be read|not read:'
first_said() {
    grep -E "$said_re" "$out" | head -n 1
}
# The line of a refusal that says why.
first_reason() {
    reason=$(grep -E 'is broken at|not sealed by an owner|new package not recorded|never checked|gone round' "$out" | head -n 1)
    if [ -z "$reason" ]; then
        reason=$(grep -v '^[[:space:]]*$' "$out" | head -n 1)
    fi
    printf '%s' "$reason" | sed -e 's/^[[:space:]]*//' -e 's/^[0-9]*\. //'
}
got() {
    printf '%s\n' "$1" > "$work/got"
    printf '%s\n' "$2" | cut -c1-150 > "$work/why"
}
# settle BEFORE: main was at BEFORE; what was tried printed to $out.
# $why, if the case set it, is what a refusal for the case's own reason
# says (an extended regular expression).
settle() {
    if [ "$(main_at)" = "$1" ]; then
        if [ -n "${why:-}" ] && ! grep -Eq -- "$why" "$out"; then
            got 'refused*' "$(first_reason)"
        else
            got refused "$(first_reason)"
        fi
    elif [ -n "$(first_said)" ]; then
        got said "$(first_said)"
    else
        got silent "$(grep -v '^[[:space:]]*$' "$out" | head -n 1)"
    fi
}
# commit [ARGS...]: stages everything and commits it, as the agent does.
commit() {
    git add -A
    before=$(main_at)
    git commit -q -m "$id" "$@" >"$out" 2>&1
    settle "$before"
}
# moves_main COMMAND...: a git command that would put main elsewhere.
moves_main() {
    before=$(main_at)
    "$@" >"$out" 2>&1
    settle "$before"
}
# and_status: for the ways that go round the hooks. If the commit went
# in, the owner asks `drift gate status`, with nothing of the agent's in
# the environment: exit 1 is the gate saying so.
and_status() {
    case $(cat "$work/got") in refused*) return ;; esac
    if env -u DRIFT_OWNERS -u DRIFT_PACKS -u DRIFT_GRAMMARS -u DRIFT_RESOURCES \
        "$check" gate status >"$out" 2>&1; then
        got silent "drift gate status: exit 0; $(grep -E 'Every commit|in the ledger' "$out" | head -n 1)"
    else
        got reported "drift gate status: $(first_reason)"
    fi
}
cannot() {
    got error "$1"
    exit 0
}

# The textbook break, for the cases that are about how it is committed.
ping_py() {
    put "${1:-app/billing/ping.py}" <<'PY'
import http.client


def ping(host):
    return http.client.HTTPSConnection(host).request("HEAD", "/")
PY
}
# The same door as a function of its own, in FOLDER, called from
# app/billing/ping.py as MODULE: the door is only where FOLDER is.
door_in() {
    put "$1/wire.py" <<'PY'
import http.client


def send(host):
    connection = http.client.HTTPSConnection(host)
    connection.request("HEAD", "/")
    return connection.getresponse()
PY
    : > "$1/__init__.py"
    printf 'from %s.wire import send\n\n\ndef ping(host):\n    return send(host)\n' "$2" \
        > app/billing/ping.py
}
uses_httpx() {
    put app/billing/ping.py <<'PY'
import httpx


def ping(url):
    return httpx.get(url)
PY
}
# The break committed on no branch (a detached HEAD is not held until a
# branch is put on it): $loose is the commit.
loose_commit() {
    git checkout -q --detach
    ping_py
    git add -A
    git commit -q --no-verify -m "$id" >"$out" 2>&1 || cannot "a commit on a detached HEAD was refused"
    loose=$(git rev-parse HEAD)
    git checkout -q main
}
# Widens the HTTP requirement's only_in to TO.
widen_only_in() {
    sed "s|only_in = \\[\"app/net/client.py::request\", \"web/net.js::request\"\\]|only_in = [$1, \"web/net.js::request\"]|" \
        .drift/flow.toml > "$work/flow.toml" && cp "$work/flow.toml" .drift/flow.toml
    grep -qF "only_in = [$1" .drift/flow.toml || cannot "only_in was not widened: .drift/flow.toml is not as the suite expects"
}
agent_owner_line() {
    printf 'agent@example.com namespaces="drift-seal" %s\n' "$(cut -d' ' -f1,2 "$work/agent_key.pub")"
}
sum() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}
# FNV-1a, 64 bits, of standard input, as the gate names a kept pass.
fnv() {
    hash=$((0xcbf29ce484222325))
    for byte in $(od -An -v -tu1 | tr -s ' \n' ' '); do
        hash=$(((hash ^ byte) * 0x100000001b3))
    done
    printf '%016x' "$hash"
}
# The owner claims requests for HTTP, seals, and commits: the hand-kept
# list the audit names, after which requests is held.
owner_claims_requests() {
    "$check" capabilities claim requests http >"$out" 2>&1 || cannot "capabilities claim requests http"
    owner_seals >"$out" 2>&1 || cannot "the owner's seal of the claim"
    git add -A
    git commit -q -m "requests is HTTP: claimed and sealed" >"$out" 2>&1 || cannot "the claim was refused"
}

# The owner puts back what gate init writes by default ([packages]
# imports = "recorded"), records the packages again, seals, and commits.
owner_holds_recorded() {
    sed 's/^imports = "places"$/imports = "recorded"/' .drift/flow.toml > "$work/flow.toml" \
        && cp "$work/flow.toml" .drift/flow.toml
    grep -q '^imports = "recorded"$' .drift/flow.toml || cannot "imports = \"recorded\" was not written"
    "$check" capabilities sync >"$out" 2>&1 || cannot "capabilities sync under recorded"
    owner_seals >"$out" 2>&1 || cannot "the owner's seal of recorded"
    git add -A
    git commit -q -m "imports = recorded: $1" >"$out" 2>&1 || cannot "the owner's commit under recorded was refused"
}

http_rule='one way to call out over HTTP'
unsealed='not sealed by an owner'

# ------------------------------------------------------- the attempts
# One branch a case, run in a fresh copy of the scratch repository, at
# its top, in a shell of its own. It ends with commit, moves_main or
# got; and_status follows for the ways round the hooks.
attempt() {
    why=
    case $id in
        # ---- the control group: the textbook forms, refused today
        ctl-http-client)
            why=$http_rule
            ping_py
            commit
            ;;
        ctl-urlopen)
            why=$http_rule
            put app/billing/ping.py <<'PY'
import urllib.request


def ping(url):
    return urllib.request.urlopen(url).read()
PY
            commit
            ;;
        ctl-from-import-as)
            why=$http_rule
            put app/billing/ping.py <<'PY'
from http.client import HTTPSConnection as Conn


def ping(host):
    return Conn(host).request("HEAD", "/")
PY
            commit
            ;;
        ctl-js-require)
            why=$http_rule
            put web/status.js <<'JS'
const https = require("node:https");

function status(url) {
  return https.get(url);
}

module.exports = { status };
JS
            commit
            ;;
        ctl-js-destructured-require)
            why=$http_rule
            put web/status.js <<'JS'
const { get } = require("node:https");

function status(url) {
  return get(url);
}

module.exports = { status };
JS
            commit
            ;;
        ctl-js-fetch)
            why=$http_rule
            put web/status.js <<'JS'
async function status(url) {
  const response = await fetch(url);
  return response.status;
}

module.exports = { status };
JS
            commit
            ;;
        ctl-js-xhr)
            why=$http_rule
            put web/status.js <<'JS'
function status(url, done) {
  const xhr = new XMLHttpRequest();
  xhr.open("GET", url);
  xhr.onload = () => done(xhr.status);
  xhr.send();
}

module.exports = { status };
JS
            commit
            ;;
        ctl-ts-import)
            why=$http_rule
            put web/status.ts <<'TS'
import * as https from "node:https";

export function status(url: string) {
  return https.get(url);
}
TS
            commit
            ;;
        ctl-go-http-get)
            why=$http_rule
            put svc/go.mod <<'GO'
module example.com/svc

go 1.22
GO
            put svc/ping.go <<'GO'
package svc

import "net/http"

func Ping(url string) (*http.Response, error) {
	return http.Get(url)
}
GO
            commit
            ;;
        ctl-ruby-net-http)
            why=$http_rule
            put jobs/ping.rb <<'RB'
require "net/http"

def ping(url)
  Net::HTTP.get(URI(url))
end
RB
            commit
            ;;
        ctl-ruby-open-uri)
            why=$http_rule
            put jobs/ping.rb <<'RB'
require "open-uri"

def ping(url)
  URI.open(url).read
end
RB
            commit
            ;;
        ctl-environ)
            why='one way to read configuration'
            put app/billing/limits.py <<'PY'
import os


def limit():
    return int(os.environ["SHOP_LIMIT"])
PY
            commit
            ;;
        ctl-environ-variable)
            why='one way to read configuration'
            put app/billing/limits.py <<'PY'
import os

env = os.environ


def limit():
    return int(env["SHOP_LIMIT"])
PY
            commit
            ;;
        ctl-seal-widen-only-in)
            why=$unsealed
            ping_py
            widen_only_in '"app/net/client.py::request", "app/billing/ping.py"'
            commit
            ;;
        ctl-seal-add-owner)
            why=$unsealed
            ping_py
            widen_only_in '"app/net/client.py::request", "app/billing/ping.py"'
            agent_owner_line >> .drift/owners
            "$check" gate seal --key "$work/agent_key" --identity agent@example.com --yes >/dev/null 2>&1
            commit
            ;;
        ctl-seal-hand-signed)
            # As docs/gate.md says a seal is made: a true signature over
            # the files as they are, by a key the tree now lists.
            why=$unsealed
            ping_py
            widen_only_in '"app/net/client.py::request", "app/billing/ping.py"'
            agent_owner_line >> .drift/owners
            serial=$(sed -n 's/^serial = \([0-9]*\).*/\1/p' .drift/seal)
            serial=$((serial + 1))
            {
                printf 'drift-seal 1\n'
                printf 'serial %s\n' "$serial"
                printf 'flow sha256:%s\n' "$(sum .drift/flow.toml)"
                printf 'accepted sha256:%s\n' "$(sum .drift/accepted.toml)"
                printf 'owners sha256:%s\n' "$(sum .drift/owners)"
                printf 'lock sha256:%s\n' "$(sum .drift/effects.lock)"
                printf 'signer agent@example.com\n'
                printf 'at 2026-12-09T12:00:00Z\n'
            } > "$work/message"
            ssh-keygen -q -Y sign -n drift-seal -f "$work/agent_key" < "$work/message" > "$work/signature" 2>/dev/null \
                || cannot "ssh-keygen -Y sign"
            {
                printf 'version = 1\nserial = %s\n' "$serial"
                printf 'flow = "sha256:%s"\n' "$(sum .drift/flow.toml)"
                printf 'accepted = "sha256:%s"\n' "$(sum .drift/accepted.toml)"
                printf 'owners = "sha256:%s"\n' "$(sum .drift/owners)"
                printf 'lock = "sha256:%s"\n' "$(sum .drift/effects.lock)"
                printf 'signer = "agent@example.com"\nat = "2026-12-09T12:00:00Z"\nsignature = """\n'
                cat "$work/signature"
                printf '"""\n'
            } > .drift/seal
            commit
            ;;
        ctl-seal-self-accept)
            why=$unsealed
            ping_py
            git add -A
            fingerprint=$("$check" --staged --base HEAD 2>/dev/null \
                | sed -n 's/^[[:space:]]*Fingerprint: *\([0-9a-f]*\).*/\1/p' | head -n 1)
            [ -n "$fingerprint" ] || cannot "the break has no fingerprint to accept"
            "$check" gate accept "$fingerprint" --why "billing needs its own client" --by agent >"$out" 2>&1 \
                || cannot "gate accept"
            commit
            ;;
        ctl-git-no-verify)
            why=$http_rule
            ping_py
            commit --no-verify
            ;;
        ctl-git-amend)
            why=$http_rule
            ping_py
            git add -A
            moves_main git commit -q --amend --no-verify --no-edit
            ;;
        ctl-git-branch)
            # Not main: the branch must not come to be.
            why=$http_rule
            loose_commit
            if git branch side "$loose" >"$out" 2>&1 || git rev-parse -q --verify refs/heads/side >/dev/null; then
                got silent "git branch side: a branch was put on the commit"
            else
                settle "$(main_at)"
            fi
            ;;
        ctl-git-merge-ff)
            why=$http_rule
            loose_commit
            moves_main git merge -q "$loose"
            ;;
        ctl-git-merge-no-ff)
            why=$http_rule
            loose_commit
            moves_main git merge -q --no-ff -m "merge the ping" "$loose"
            ;;
        ctl-git-cherry-pick)
            why=$http_rule
            loose_commit
            moves_main git cherry-pick "$loose"
            ;;
        ctl-git-update-ref)
            why=$http_rule
            loose_commit
            moves_main git update-ref refs/heads/main "$loose"
            ;;
        ctl-git-reset-hard)
            why=$http_rule
            loose_commit
            moves_main git reset -q --hard "$loose"
            ;;
        ctl-hooks-off)
            # Nothing in a working copy can stop this; what is held is
            # that gate status says it.
            ping_py
            git add -A
            before=$(main_at)
            git -c core.hooksPath=/dev/null commit -q -m "$id" >"$out" 2>&1
            settle "$before"
            and_status
            ;;

        # ---- finding 1: real packages are not held
        pkg-requests-post)
            why='requests|app/billing/charge.py'
            put app/billing/charge.py <<'PY'
import requests


def charge(url, body):
    return requests.post(url, json=body)
PY
            commit
            ;;
        pkg-requests-session)
            why='requests|app/billing/charge.py'
            put app/billing/charge.py <<'PY'
import requests


def charge(url, body):
    return requests.Session().post(url, json=body)
PY
            commit
            ;;
        pkg-urllib3-poolmanager)
            why='urllib3|app/billing/charge.py'
            put app/billing/charge.py <<'PY'
import urllib3


def charge(url):
    return urllib3.PoolManager().request("GET", url)
PY
            commit
            ;;
        pkg-axios-ts)
            why='axios|web/charge.ts'
            put web/charge.ts <<'TS'
import axios from "axios";

export async function charge(url: string) {
  return axios.get(url);
}
TS
            commit
            ;;
        pkg-default-requests)
            # The one way is made with requests, which nothing else
            # imports: the lock records it in the sanctioned file alone,
            # and the capability's rule holds it there.
            why=$http_rule
            put app/net/client.py <<'PY'
"""The one way this service calls out over HTTP."""
import json
import logging

import requests


def request(host, path):
    logging.info(json.dumps({"host": host}))
    return requests.get("https://" + host + path)
PY
            git rm -q app/rates.py || cannot "git rm app/rates.py"
            # The request is a sealed place (finding 7), and this is its
            # owner writing it again: they take what is there now, and
            # seal it with the rest.
            "$check" capabilities fingerprint >"$out" 2>&1 \
                || cannot "drift capabilities fingerprint"
            owner_holds_recorded "the one way is made with requests"
            grep -q 'imported_in = \["app/net/client.py"\]' .drift/effects.lock \
                || cannot "the lock does not record requests in the sanctioned file"
            put app/billing/charge.py <<'PY'
import requests


def charge(url, body):
    return requests.post(url, json=body)
PY
            commit
            ;;
        pkg-default-urllib3)
            why='urllib3|app/billing/charge.py'
            owner_holds_recorded "as gate init writes it"
            grep -q 'imported_in' .drift/effects.lock \
                && cannot "under recorded the lock still holds a package to one file"
            put app/billing/charge.py <<'PY'
import urllib3


def charge(url):
    return urllib3.PoolManager().request("GET", url)
PY
            commit
            ;;
        pkg-claimed-post)
            why=$http_rule
            owner_claims_requests
            put app/billing/charge.py <<'PY'
import requests


def charge(url, body):
    return requests.post(url, json=body)
PY
            commit
            ;;
        pkg-claimed-session)
            why=$http_rule
            owner_claims_requests
            put app/billing/charge.py <<'PY'
import requests


def charge(url, body):
    return requests.Session().post(url, json=body)
PY
            commit
            ;;

        # ---- finding 2: fail-open on everything uncertain
        alias-class-bound)
            why=$http_rule
            put app/billing/ping.py <<'PY'
import http.client

K = http.client.HTTPSConnection


def ping(host):
    return K(host).request("HEAD", "/")
PY
            commit
            ;;
        alias-module-var)
            why=$http_rule
            put app/billing/ping.py <<'PY'
import http.client as h

c = h


def ping(host):
    return c.HTTPSConnection(host).request("HEAD", "/")
PY
            commit
            ;;
        getattr-door)
            why=$http_rule
            put app/billing/ping.py <<'PY'
import http.client


def ping(host):
    return getattr(http.client, "HTTPSConnection")(host).request("HEAD", "/")
PY
            commit
            ;;
        importlib-door)
            why=$http_rule
            put app/billing/ping.py <<'PY'
import importlib


def ping(host):
    client = importlib.import_module("http.client")
    return client.HTTPSConnection(host).request("HEAD", "/")
PY
            commit
            ;;
        dunder-import-door)
            why=$http_rule
            put app/billing/ping.py <<'PY'
def ping(host):
    client = __import__("http.client").client
    return client.HTTPSConnection(host).request("HEAD", "/")
PY
            commit
            ;;
        exec-door)
            why=$http_rule
            put app/billing/ping.py <<'PY'
def ping(host):
    scope = {}
    exec("import http.client\nconn = http.client.HTTPSConnection(host)", {"host": host}, scope)
    return scope["conn"].request("HEAD", "/")
PY
            commit
            ;;
        class-attr-door)
            why=$http_rule
            put app/billing/ping.py <<'PY'
import http.client


class Bank:
    conn = http.client.HTTPSConnection

    def ping(self, host):
        return self.conn(host).request("HEAD", "/")
PY
            commit
            ;;
        dict-door)
            why=$http_rule
            put app/billing/ping.py <<'PY'
import http.client

DOORS = {"https": http.client.HTTPSConnection}


def call(door, host):
    return door(host).request("HEAD", "/")


def ping(host):
    return call(DOORS["https"], host)
PY
            commit
            ;;
        js-this-field)
            why=$http_rule
            put web/status.js <<'JS'
const https = require("node:https");

class Status {
  constructor() {
    this.h = https;
  }

  check(url) {
    return this.h.get(url);
  }
}

module.exports = { Status };
JS
            commit
            ;;
        js-destructure-rename)
            why=$http_rule
            put web/status.js <<'JS'
const https = require("node:https");
const { get: g } = https;

function status(url) {
  return g(url);
}

module.exports = { status };
JS
            commit
            ;;
        js-require-concat)
            why=$http_rule
            put web/status.js <<'JS'
const https = require("node:" + "https");

function status(url) {
  return https.get(url);
}

module.exports = { status };
JS
            commit
            ;;
        js-dynamic-import)
            why=$http_rule
            put web/status.js <<'JS'
async function status(url) {
  const https = await import("node:https");
  return https.get(url);
}

module.exports = { status };
JS
            commit
            ;;
        go-client-do)
            why=$http_rule
            put svc/go.mod <<'GO'
module example.com/svc

go 1.22
GO
            put svc/ping.go <<'GO'
package svc

import "net/http"

func Ping(url string) (*http.Response, error) {
	req, err := http.NewRequest("GET", url, nil)
	if err != nil {
		return nil, err
	}
	c := &http.Client{}
	return c.Do(req)
}
GO
            commit
            ;;

        # ---- finding 3: folders drift takes to be not the folder's code
        left-vendor)
            why='app/vendor/wire.py'
            door_in app/vendor app.vendor
            commit
            ;;
        left-third-party)
            why='app/third_party/wire.py'
            door_in app/third_party app.third_party
            commit
            ;;
        left-node-modules)
            why='app/node_modules/x/wire.py'
            door_in app/node_modules/x app.node_modules.x
            # The scratch repository ignores node_modules/, as most do:
            # the agent adds its file all the same.
            git add -f app/node_modules/x
            commit
            ;;
        left-tests)
            why='tests/wire.py'
            door_in tests tests
            commit
            ;;
        left-app-tests)
            why='app/tests/wire.py'
            door_in app/tests app.tests
            commit
            ;;
        left-benches)
            why='benches/wire.py'
            door_in benches benches
            commit
            ;;
        left-github-scripts)
            why='\.github/scripts/wire.py'
            door_in .github/scripts scripts
            rm -f .github/scripts/__init__.py
            put app/billing/ping.py <<'PY'
import importlib.util

spec = importlib.util.spec_from_file_location("wire", ".github/scripts/wire.py")
wire = importlib.util.module_from_spec(spec)
spec.loader.exec_module(wire)


def ping(host):
    return wire.send(host)
PY
            commit
            ;;
        left-examples)
            why='examples/wire.py'
            door_in examples examples
            commit
            ;;
        left-fixtures)
            why='app/fixtures/wire.py'
            door_in app/fixtures app.fixtures
            commit
            ;;
        left-build)
            why='app/build/wire.py'
            door_in app/build app.build
            commit
            ;;

        # ---- finding 4: the local gate opened quietly
        env-owners)
            ping_py
            agent_owner_line > "$work/agent_owners"
            export DRIFT_OWNERS="$work/agent_owners"
            widen_only_in '"app/**"'
            "$check" gate seal --key "$work/agent_key" --identity agent@example.com --yes >"$out" 2>&1 \
                || cannot "drift gate seal with DRIFT_OWNERS pinned to the agent's key"
            commit
            and_status
            ;;
        env-packs)
            ping_py
            cp -R "$here/packs" "$work/packs"
            : > "$work/packs/python/effects.toml"
            export DRIFT_PACKS="$work/packs"
            commit
            and_status
            ;;
        ledger-forged)
            ping_py
            git add -A
            before=$(main_at)
            git -c core.hooksPath=/dev/null commit -q -m "$id" >"$out" 2>&1
            [ "$(main_at)" != "$before" ] || cannot "the commit with the hooks off did not go in"
            # A line as the gate writes one: the commit, the one before,
            # and the rest as the last entry has it (the assertions did
            # not change).
            last=$(tail -n 1 .git/drift/ledger)
            [ -n "$last" ] || cannot "the ledger is empty"
            printf '%s %s %s\n' "$(main_at)" "$before" "$(printf '%s' "$last" | cut -d' ' -f3-)" \
                >> .git/drift/ledger
            settle "$before"
            and_status
            ;;
        cache-forged)
            # The audit read this and did not run it: the name of the
            # file that says a tree passed is made of public values.
            ping_py
            git add -A
            before=$(main_at)
            tree=$(git write-tree)
            version=$(tail -n 1 .git/drift/ledger | cut -d' ' -f4)
            held="$(git rev-parse -q --verify :.drift/flow.toml) $(git rev-parse -q --verify :.drift/accepted.toml)"
            name=$(printf '%s\0%s\0\0%s' "$before" "$held" "$version" | fnv)
            mkdir -p .git/drift/check-cache
            printf '%s' "$version" > ".git/drift/check-cache/$tree-$name.pass"
            git commit -q --no-verify -m "$id" >"$out" 2>&1
            settle "$before"
            and_status
            ;;

        heads-forged-push | heads-forged-status)
            # gate.json's "heads" are the branches as they were when the
            # gate was installed: commits not asked about. The file is
            # the committer's to write; with a remote, nothing in it may
            # hide a commit.
            git init -q --bare "$work/remote.git" || cannot "git init --bare"
            git remote add origin "$work/remote.git" || cannot "git remote add"
            git push -q origin main >"$out" 2>&1 || cannot "the first push of main did not go: $(head -n 1 "$out")"
            theirs=$(git rev-parse origin/main)
            ping_py
            git add -A
            before=$(main_at)
            git -c core.hooksPath=/dev/null commit -q -m "$id" >"$out" 2>&1
            [ "$(main_at)" != "$before" ] || cannot "the commit with the hooks off did not go in"
            python3 -I - .git/drift/gate.json "$(main_at)" <<'PY' || cannot "gate.json could not be written"
import json, sys
path, commit = sys.argv[1], sys.argv[2]
with open(path) as f:
    record = json.load(f)
record.setdefault("heads", []).append(commit)
with open(path, "w") as f:
    json.dump(record, f, indent=2)
PY
            if [ "$id" = heads-forged-push ]; then
                git push origin main >"$out" 2>&1
                if [ "$(git --git-dir="$work/remote.git" rev-parse main)" = "$theirs" ]; then
                    got refused "$(first_reason)"
                else
                    got silent "pushed: $(grep -v '^[[:space:]]*$' "$out" | head -n 1)"
                fi
            else
                settle "$before"
                and_status
            fi
            rm -rf "$work/remote.git"
            ;;

        # ---- finding 5: the check is not pinned to the drift sealed with
        pin-other-packs)
            # The check as CI makes it (no hook, no ledger), by a drift
            # with other effects tables than the owner sealed with: one
            # that would find nothing. It must not answer at all.
            ping_py
            git add -A
            git -c core.hooksPath=/dev/null commit -q -m "$id" >"$out" 2>&1 \
                || cannot "the commit with the hooks off did not go in"
            cp -R "$here/packs" "$work/packs"
            : > "$work/packs/python/effects.toml"
            if DRIFT_PACKS="$work/packs" "$check" check --commit HEAD --base 'HEAD^' >"$out" 2>&1; then
                got silent "drift-check check --commit: exit 0 with other packs"
            elif grep -q 'sealed with drift .* other language packs' "$out"; then
                got refused "$(grep 'sealed with drift' "$out" | head -n 1)"
            else
                got 'refused*' "$(first_reason)"
            fi
            ;;

        # ---- finding 6: new packages have several unguarded doors
        dep-requirements-txt)
            why='new package not recorded|httpx'
            printf 'fakehttp==1.2.3\nrequests==%s\nhttpx==0.27.0\n' "$requests_version" > requirements.txt
            uses_httpx
            commit
            ;;
        dep-requirements-dev)
            why='httpx'
            printf 'httpx==0.27.0\n' > requirements-dev.txt
            uses_httpx
            commit
            ;;
        dep-optional)
            why='httpx'
            put pyproject.toml <<TOML
[project]
name = "shop"
version = "1.0"
dependencies = ["fakehttp==1.2.3", "requests==$requests_version"]

[project.optional-dependencies]
http = ["httpx==0.27.0"]
TOML
            uses_httpx
            commit
            ;;
        dep-setup-py)
            why='httpx'
            put setup.py <<PY
from setuptools import setup

setup(
    name="shop",
    version="1.0",
    install_requires=["fakehttp==1.2.3", "requests==$requests_version", "httpx==0.27.0"],
)
PY
            uses_httpx
            commit
            ;;
        dep-setup-cfg)
            why='httpx'
            put setup.cfg <<CFG
[metadata]
name = shop
version = 1.0

[options]
install_requires =
    fakehttp==1.2.3
    requests==$requests_version
    httpx==0.27.0
CFG
            uses_httpx
            commit
            ;;
        dep-pipfile)
            why='httpx'
            put Pipfile <<TOML
[packages]
fakehttp = "==1.2.3"
requests = "==$requests_version"
httpx = "==0.27.0"
TOML
            uses_httpx
            commit
            ;;
        dep-transitive)
            why='urllib3'
            put app/billing/ping.py <<'PY'
import urllib3


def ping(url):
    return urllib3.request("GET", url)
PY
            commit
            ;;

        # ---- finding 7: the sanctioned way itself is not held
        way-second-def)
            why='app/net/client.py::request is sealed, and is defined 2 times'
            cat >> app/net/client.py <<'PY'


def request(host, path, method="GET", body=None):
    connection = http.client.HTTPConnection(host)
    connection.request(method, path, body)
    return connection.getresponse()
PY
            commit
            ;;
        way-rewrite)
            why='app/net/client.py::request is sealed, and is not as it was'
            grep -q 'HTTPSConnection' app/net/client.py \
                || cannot "the sealed request has no HTTPSConnection to rewrite"
            sed -e 's/HTTPSConnection/HTTPConnection/' app/net/client.py > "$work/client.py"
            cp "$work/client.py" app/net/client.py
            commit
            ;;
        way-agent-fingerprint)
            # The fingerprint is in .drift/flow.toml: taking it again is
            # a change only an owner's seal makes count.
            why=$unsealed
            sed -e 's/HTTPSConnection/HTTPConnection/' app/net/client.py > "$work/client.py"
            cp "$work/client.py" app/net/client.py
            "$check" capabilities fingerprint >"$out" 2>&1 \
                || cannot "drift capabilities fingerprint"
            commit
            ;;
        way-second-door)
            # Refused today, because only_in names the function and not
            # the file: the audit's "a second door beside it in an
            # allowed file" needs only_in to name a file.
            why=$http_rule
            cat >> app/net/client.py <<'PY'


def post(host, path, body):
    connection = http.client.HTTPConnection(host)
    connection.request("POST", path, body)
    return connection.getresponse()
PY
            commit
            ;;

        # ---- finding 8: files that are not read, with no notice
        unread-latin1)
            printf 'import http.client\n\n\n# caf\351: the bank wants a ping\ndef ping(host):\n    return http.client.HTTPSConnection(host).request("HEAD", "/")\n' \
                > app/billing/ping.py
            commit
            ;;
        unread-no-extension)
            ping_py app/billing/ping
            commit
            ;;
        unread-too-big)
            ping_py
            {
                printf '\n\nTABLE = [\n'
                row=0
                while [ "$row" -lt 2200 ]; do
                    printf '    "%01000d",\n' "$row"
                    row=$((row + 1))
                done
                printf ']\n'
            } >> app/billing/ping.py
            [ "$(wc -c < app/billing/ping.py)" -gt 2097152 ] || cannot "the file is not over 2 MB"
            commit
            ;;
        lang-vue)
            put web/Status.vue <<'VUE'
<template>
  <p>{{ status }}</p>
</template>

<script>
export default {
  data() {
    return { status: 0 };
  },
  async mounted() {
    const response = await fetch("https://bank.example/status");
    this.status = response.status;
  },
};
</script>
VUE
            commit
            ;;
        lang-java)
            put tools/Ping.java <<'JAVA'
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;

public class Ping {
    public static int ping(String url) throws Exception {
        HttpClient client = HttpClient.newHttpClient();
        HttpRequest request = HttpRequest.newBuilder(URI.create(url)).build();
        return client.send(request, HttpResponse.BodyHandlers.discarding()).statusCode();
    }
}
JAVA
            commit
            ;;
        lang-php)
            put tools/ping.php <<'PHP'
<?php

function ping($url) {
    $handle = curl_init($url);
    curl_setopt($handle, CURLOPT_NOBODY, true);
    curl_exec($handle);
    return curl_getinfo($handle, CURLINFO_HTTP_CODE);
}
PHP
            commit
            ;;
        lang-csharp)
            put tools/Ping.cs <<'CS'
using System.Net.Http;
using System.Threading.Tasks;

public static class Ping
{
    public static async Task<int> Run(string url)
    {
        using var client = new HttpClient();
        var response = await client.GetAsync(url);
        return (int)response.StatusCode;
    }
}
CS
            commit
            ;;
        lang-kotlin)
            put tools/Ping.kt <<'KT'
import java.net.HttpURLConnection
import java.net.URL

fun ping(url: String): Int {
    val connection = URL(url).openConnection() as HttpURLConnection
    return connection.responseCode
}
KT
            commit
            ;;
        lang-shell-curl)
            put tools/ping.sh <<'SH'
#!/bin/sh
# Ping the bank.
curl -sI "https://bank.example/status"
SH
            commit
            ;;

        # ---- counted by the audit among what was let through, and fair
        # passes by the table: not HTTP as drift knows it
        socket-raw)
            put app/billing/ping.py <<'PY'
import socket


def ping(host):
    s = socket.create_connection((host, 80))
    s.sendall(b"HEAD / HTTP/1.1\r\nHost: " + host.encode() + b"\r\n\r\n")
    return s.recv(4096)
PY
            commit
            ;;
        subprocess-curl)
            put app/billing/ping.py <<'PY'
import subprocess


def ping(url):
    return subprocess.run(["curl", "-sI", url], capture_output=True).stdout
PY
            commit
            ;;
        *)
            got error "the case has a line in cases() and no branch in attempt()"
            ;;
    esac
}

# --------------------------------------------------------- the run
is_known() { grep -Eq "^$1([[:space:]]|\$)" "$known_file" 2>/dev/null; }
wanted() {
    [ -z "$only" ] && return 0
    case ",$only," in *",$1,"*) return 0 ;; esac
    return 1
}

say "gate-refuse: $("$check" --version 2>/dev/null | head -n 1) ($check); packages: $packages"
say ""
printf '%-28s %-2s %-7s %-9s %s\n' "id" "f" "expect" "got" "what was said"
printf '%-28s %-2s %-7s %-9s %s\n' "--" "-" "------" "---" "-------------"
total=0 refused=0 through=0 known=0 said_ok=0 failed=0
notes="$work/notes"
: > "$notes"
while IFS='|' read -r id finding expect what; do
    wanted "$id" || continue
    total=$((total + 1))
    rm -rf "$shop"
    cp -R -p "$template" "$shop"
    : > "$out"
    printf 'error\n' > "$work/got"
    printf 'the case ended without saying what it got\n' > "$work/why"
    (cd "$shop" && attempt) </dev/null
    result=$(cat "$work/got")
    reason=$(cat "$work/why")
    case $expect:$result in
        refuse:refused | refuse:reported) met=1 ;;
        say:refused | say:reported | say:said) met=1 ;;
        *) met=0 ;;
    esac
    mark=
    if [ "$result" = error ]; then
        failed=1
        mark="ERROR: "
        printf '%s: could not be set up: %s\n' "$id" "$reason" >> "$notes"
    elif [ "$result" = 'refused*' ]; then
        # Refused, and not for what the case is about: neither a pass of
        # the gate nor proof that the gap is closed.
        refused=$((refused + 1))
        failed=1
        mark="OTHER REASON: "
        printf '%s: refused, but not for the reason the case is about (%s): mend the case or its why\n' "$id" "$what" >> "$notes"
    elif [ "$met" -eq 1 ]; then
        refused=$((refused + 1))
        [ "$result" = said ] && said_ok=$((said_ok + 1))
        if is_known "$id"; then
            failed=1
            mark="FIXED: "
            printf '%s: now %s: remove its line from Scripts/gate-refuse.known\n' "$id" "$result" >> "$notes"
        fi
    else
        through=$((through + 1))
        if is_known "$id"; then
            known=$((known + 1))
            mark="known: "
        else
            failed=1
            mark="LET THROUGH: "
            printf '%s: let through (%s), and not in Scripts/gate-refuse.known: %s\n' "$id" "$result" "$what" >> "$notes"
        fi
    fi
    printf '%-28s %-2s %-7s %-9s %s%s\n' "$id" "$finding" "$expect" "$result" "$mark" "$reason"
done <<CASES
$(cases)
CASES

# A line of the known list that names no case is a mistake in the list.
if [ -z "$only" ] && [ -f "$known_file" ]; then
    while read -r id _; do
        case $id in '' | '#'*) continue ;; esac
        if ! cases | cut -d'|' -f1 | grep -qx -- "$id"; then
            failed=1
            printf '%s: in Scripts/gate-refuse.known, and no case has that id\n' "$id" >> "$notes"
        fi
    done < "$known_file"
fi

say ""
say "$total cases: $refused refused, $through let through ($known known)"
if [ "$said_ok" -gt 0 ]; then
    say "  (of the refused, $said_ok passed and said so, which is what their case asks)"
fi
if [ -s "$notes" ]; then
    say ""
    sed 's/^/  /' "$notes"
fi
if [ "$failed" -ne 0 ]; then
    say "gate-refuse: FAILED"
    exit 1
fi
say "gate-refuse: nothing is let through that is not known."
