//! Mentions of a door: under a requirement over a capability, a door
//! of the runtime's table that is named outside the places, and not
//! only one that is called there, breaks it (docs/capabilities.md,
//! "Mentions of a door"). What is a lookup blocks: a door handed on
//! as a value, the module that holds a capability's doors handed on,
//! a type whose methods are doors made, a door imported by name and
//! used nowhere, a module taken in by a call that names it. What is
//! not a lookup is said, and never blocks: text run as code, a module
//! taken in by a name worked out as the program runs, a class or a
//! value that holds doors handed to something. A type only named
//! (what a function is handed) is no mention.

mod common;

use common::{languages, real};
use drift_flow::{
    Bounds, Breaks, Broken, Capabilities, File, Holding, Left, MentionKind, Packages, Requirement,
    check_capabilities,
};

fn shipped() -> Capabilities {
    let (capabilities, problems) = Capabilities::load(languages().packs());
    assert_eq!(problems, Vec::<String>::new());
    capabilities
}

fn only(capability: &str, only_in: &[&str]) -> Requirement {
    Requirement {
        name: format!("one way: {capability}"),
        capability: Some(capability.to_string()),
        only_in: only_in.iter().map(|place| (*place).to_string()).collect(),
        ..Requirement::default()
    }
}

fn broken(files: &[File], requirement: &Requirement) -> Vec<Broken> {
    let checked = check_capabilities(
        files,
        std::slice::from_ref(requirement),
        &Holding {
            capabilities: &shipped(),
            packages: &Packages::default(),
            left: &Left::default(),
        },
        &Bounds::default(),
        &[],
    );
    assert_eq!(checked.problems, Vec::<String>::new());
    checked.broken
}

/// Each break as its line from 1, the door, what kind of mention it
/// is (`call` for a call), and whether it blocks.
fn said(found: &[Broken]) -> Vec<String> {
    found
        .iter()
        .map(|broken| {
            let Breaks::Capability(carrying) = &broken.breaks else {
                panic!("not a capability's break: {broken:?}");
            };
            let kind = carrying.mention.map_or("call", MentionKind::word);
            format!(
                "{}:{} {} {kind} {}",
                carrying.site.file,
                carrying.site.at.line + 1,
                carrying.door,
                if broken.uncertain {
                    "not sure"
                } else {
                    "blocks"
                },
            )
        })
        .collect()
}

const PY_CLIENT: &str = "\
import http.client


def request(host, path):
    conn = http.client.HTTPSConnection(host)
    conn.request(\"GET\", path)
    return conn.getresponse()
";

/// What `source`, written at `path` beside the sanctioned client,
/// breaks of HTTP's one way.
fn python(source: &str) -> Vec<String> {
    let files = real(&[
        ("app/net/client.py", PY_CLIENT),
        ("app/billing/a.py", source),
    ]);
    said(&broken(
        &files,
        &only("http", &["app/net/client.py::request"]),
    ))
}

#[test]
fn a_door_bound_to_a_name_blocks_where_it_is_named() {
    assert_eq!(
        python(
            "import http.client\n\nK = http.client.HTTPSConnection\n\n\ndef ping(host):\n    return K(host)\n"
        ),
        ["app/billing/a.py:3 http.client.HTTPSConnection door blocks"]
    );
}

#[test]
fn a_door_kept_on_a_class_in_a_dict_or_handed_to_a_call_blocks() {
    assert_eq!(
        python(
            "import http.client\n\n\nclass Pinger:\n    conn = http.client.HTTPSConnection\n\n    def ping(self, host):\n        return self.conn(host)\n"
        ),
        ["app/billing/a.py:5 http.client.HTTPSConnection door blocks"]
    );
    assert_eq!(
        python(
            "from http.client import HTTPSConnection as H\n\nWAYS = {\"https\": H}\n\n\ndef ping(host):\n    return run(WAYS[\"https\"], host)\n"
        ),
        ["app/billing/a.py:3 http.client.HTTPSConnection door blocks"]
    );
    assert_eq!(
        python(
            "import urllib.request\n\n\ndef ping(urls):\n    return map(urllib.request.urlopen, urls)\n"
        ),
        ["app/billing/a.py:5 urllib.request.urlopen door blocks"]
    );
}

#[test]
fn the_module_that_holds_the_doors_handed_on_blocks() {
    assert_eq!(
        python(
            "import http.client as h\n\nc = h\n\n\ndef ping(host):\n    return c.HTTPSConnection(host)\n"
        ),
        ["app/billing/a.py:3 http.client holder blocks"]
    );
    // Inside a function, under a name the import gave it.
    assert_eq!(
        python(
            "import http.client as h\n\n\ndef ping(host):\n    c = h\n    return c.HTTPSConnection(host)\n"
        ),
        ["app/billing/a.py:5 http.client holder blocks"]
    );
    // Stored on self, and handed to a call.
    assert_eq!(
        python(
            "import http.client\n\n\nclass P:\n    def __init__(self):\n        self.h = http.client\n\n\ndef ping(host):\n    return make(http.client, host)\n"
        ),
        [
            "app/billing/a.py:6 http.client holder blocks",
            "app/billing/a.py:10 http.client holder blocks"
        ]
    );
}

#[test]
fn a_name_looked_up_by_a_string_written_out_is_the_door() {
    assert_eq!(
        python(
            "import http.client\n\n\ndef ping(host):\n    return getattr(http.client, \"HTTPSConnection\")(host)\n"
        ),
        ["app/billing/a.py:5 http.client.HTTPSConnection door blocks"]
    );
    // By a name worked out as the program runs it is no lookup:
    // drift cannot say which name, and says that (`getattr(logging,
    // level)` is how a level is read).
    assert_eq!(
        python(
            "import http.client\n\n\ndef ping(host, name):\n    return getattr(http.client, name)(host)\n"
        ),
        ["app/billing/a.py:5 http.client holder not sure"]
    );
    // A name that is no door is nothing, and nor is asking whether
    // the module has one.
    assert_eq!(
        python(
            "import http.client\n\n\ndef port():\n    if hasattr(http.client, \"HTTPSConnection\"):\n        return getattr(http.client, \"HTTPS_PORT\")\n"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_module_taken_in_by_a_call_that_names_it_blocks_and_one_worked_out_is_said() {
    assert_eq!(
        python(
            "import importlib\n\n\ndef ping(host):\n    return importlib.import_module(\"http.client\").HTTPSConnection(host)\n"
        ),
        ["app/billing/a.py:5 http.client loaded blocks"]
    );
    assert_eq!(
        python(
            "def ping(host):\n    return __import__(\"http.client\").client.HTTPSConnection(host)\n"
        ),
        ["app/billing/a.py:2 http.client loaded blocks"]
    );
    // Two strings written out and joined are one string written out.
    assert_eq!(
        python("def ping(host):\n    return __import__(\"http.\" + \"client\")\n"),
        ["app/billing/a.py:2 http.client loaded blocks"]
    );
    // A module that holds no door of the capability is nothing.
    assert_eq!(
        python("import importlib\n\n\ndef load():\n    return importlib.import_module(\"json\")\n"),
        Vec::<String>::new()
    );
    // A name worked out as the program runs is no lookup: said.
    assert_eq!(
        python("import importlib\n\n\ndef load(name):\n    return importlib.import_module(name)\n"),
        ["app/billing/a.py:5 importlib.import_module hidden not sure"]
    );
}

#[test]
fn text_run_as_code_is_said_and_never_blocks() {
    assert_eq!(
        python(
            "def ping(host):\n    scope = {}\n    exec(\"import http.client as h\", scope)\n    return eval(\"h\", scope)\n"
        ),
        [
            "app/billing/a.py:3 exec hidden not sure",
            "app/billing/a.py:4 eval hidden not sure"
        ]
    );
}

#[test]
fn a_door_imported_by_name_and_used_nowhere_in_the_file_blocks() {
    assert_eq!(
        python(
            "\"\"\"What this package hands out.\"\"\"\nfrom http.client import HTTPSConnection\n"
        ),
        ["app/billing/a.py:2 http.client.HTTPSConnection imported blocks"]
    );
    // Named again only in a string (an annotation in quotes,
    // `__all__`), it may be a type or a name handed on: said, and not
    // blocking. PyJWT imports a key's type so.
    assert_eq!(
        python(
            "try:\n    from http.client import HTTPSConnection\nexcept ImportError:\n    pass\n\n\ndef close(conn: \"HTTPSConnection\"):\n    conn.close()\n"
        ),
        ["app/billing/a.py:2 http.client.HTTPSConnection imported not sure"]
    );
    assert_eq!(
        python("from http.client import HTTPSConnection\n\n__all__ = [\"HTTPSConnection\"]\n"),
        ["app/billing/a.py:1 http.client.HTTPSConnection imported not sure"]
    );
    // Named as a type in code, it is nothing.
    assert_eq!(
        python(
            "from http.client import HTTPSConnection\n\n\ndef close(conn: HTTPSConnection):\n    conn.close()\n"
        ),
        Vec::<String>::new()
    );
    // Called, the call is the one break.
    assert_eq!(
        python(
            "from http.client import HTTPSConnection\n\n\ndef ping(host):\n    return HTTPSConnection(host)\n"
        ),
        ["app/billing/a.py:5 http.client.HTTPSConnection call blocks"]
    );
}

#[test]
fn what_only_names_a_type_or_touches_no_door_is_no_mention() {
    // A harmless name of the module, and a module beside it.
    assert_eq!(
        python(
            "import http.client\nfrom http import HTTPStatus\n\n\ndef reason(code):\n    return http.client.responses[code], HTTPStatus.OK\n"
        ),
        Vec::<String>::new()
    );
    // What a function is handed, and what it asks of it.
    assert_eq!(
        python(
            "import http.client\nfrom http.client import HTTPSConnection\n\n\ndef close(conn: http.client.HTTPSConnection, other: \"HTTPSConnection\") -> None:\n    if isinstance(conn, http.client.HTTPSConnection):\n        conn.close()\n    pool: list[HTTPSConnection] = []\n    return pool\n"
        ),
        Vec::<String>::new()
    );
    // Imported for the type checker alone.
    assert_eq!(
        python(
            "from typing import TYPE_CHECKING\n\nif TYPE_CHECKING:\n    from http.client import HTTPSConnection\n\n\ndef close(conn: \"HTTPSConnection\"):\n    conn.close()\n"
        ),
        Vec::<String>::new()
    );
    // A module only asked about.
    assert_eq!(
        python(
            "try:\n    import http.client as h\nexcept ImportError:\n    h = None\n\n\ndef has():\n    if h is None:\n        return False\n    return h is not None\n"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_mention_inside_the_places_is_none() {
    let files = real(&[(
        "app/net/client.py",
        "import http.client\n\n\ndef request(host):\n    make = http.client.HTTPSConnection\n    return make(host)\n",
    )]);
    assert_eq!(
        said(&broken(
            &files,
            &only("http", &["app/net/client.py::request"])
        )),
        Vec::<String>::new()
    );
}

#[test]
fn a_mention_is_known_apart_from_a_call_of_the_same_door() {
    let files = real(&[(
        "app/billing/a.py",
        "import http.client\n\n\ndef ping(host):\n    make = http.client.HTTPSConnection\n    return http.client.HTTPSConnection(host)\n",
    )]);
    let found = broken(&files, &only("http", &["app/net/client.py::request"]));
    assert_eq!(found.len(), 2);
    assert_ne!(found[0].fingerprint, found[1].fingerprint);
    // The call is known as it was before there were mentions.
    let alone = real(&[(
        "app/billing/a.py",
        "import http.client\n\n\ndef ping(host):\n    return http.client.HTTPSConnection(host)\n",
    )]);
    let call = broken(&alone, &only("http", &["app/net/client.py::request"]));
    assert_eq!(call[0].fingerprint, found[1].fingerprint);
}

#[test]
fn a_mention_says_why_and_what_to_use() {
    let files = real(&[
        ("app/net/client.py", PY_CLIENT),
        (
            "app/billing/a.py",
            "import http.client\n\nK = http.client.HTTPSConnection\nc = http.client\n",
        ),
    ]);
    let found = broken(&files, &only("http", &["app/net/client.py::request"]));
    let Breaks::Capability(door) = &found[0].breaks else {
        unreachable!()
    };
    assert_eq!(door.mention, Some(MentionKind::Door));
    assert!(door.holds && door.sure);
    assert_eq!(door.effects, ["net.http"]);
    assert_eq!(
        door.why,
        "http.client.HTTPSConnection is named here and not called: a door of the runtime that \
         reaches net.http, handed on as a value where drift cannot follow it"
    );
    assert_eq!(door.sanctioned[0].said, "app.net.client.request");
    let Breaks::Capability(holder) = &found[1].breaks else {
        unreachable!()
    };
    assert_eq!(holder.mention, Some(MentionKind::Holder));
    assert_eq!(
        holder.why,
        "http.client is handed on here as a value: it holds the runtime's doors that reach \
         net.http (HTTPConnection, HTTPSConnection), and drift cannot follow where it goes"
    );
}

// ---- JavaScript and TypeScript ----

const JS_CLIENT: &str = "\
const https = require(\"node:https\");

function request(url) {
  return https.get(url);
}

module.exports = { request };
";

fn script(path: &str, source: &str) -> Vec<String> {
    let files = real(&[("web/net.js", JS_CLIENT), (path, source)]);
    said(&broken(&files, &only("http", &["web/net.js::request"])))
}

#[test]
fn javascript_a_module_stored_or_taken_apart_blocks() {
    assert_eq!(
        script(
            "web/a.js",
            "const https = require(\"node:https\");\nclass Pinger {\n  constructor() { this.h = https; }\n  ping(url) { return this.h.get(url); }\n}\n"
        ),
        ["web/a.js:3 https holder blocks"]
    );
    assert_eq!(
        script(
            "web/a.js",
            "const https = require(\"node:https\");\nconst { get: g } = https;\nfunction ping(url) { return g(url); }\n"
        ),
        ["web/a.js:2 https holder blocks"]
    );
    assert_eq!(
        script(
            "web/a.ts",
            "import * as h from \"node:https\";\nconst c = h;\nexport function ping(url: string) { return c.get(url); }\n"
        ),
        ["web/a.ts:2 https holder blocks"]
    );
}

#[test]
fn javascript_a_door_as_a_value_or_by_a_string_written_out_blocks() {
    assert_eq!(
        script(
            "web/a.js",
            "const https = require(\"node:https\");\nconst ways = { get: https.get };\nfunction ping(url) { return run(ways.get, url); }\n"
        ),
        ["web/a.js:2 https.get door blocks"]
    );
    assert_eq!(
        script(
            "web/a.js",
            "const https = require(\"node:https\");\nfunction ping(url) { return https[\"get\"](url); }\n"
        ),
        ["web/a.js:2 https.get door blocks"]
    );
}

#[test]
fn javascript_a_module_asked_for_by_a_call_blocks_and_one_worked_out_is_said() {
    assert_eq!(
        script(
            "web/a.js",
            "const h = require(\"node:\" + \"https\");\nfunction ping(url) { return h.get(url); }\n"
        ),
        ["web/a.js:1 https loaded blocks"]
    );
    assert_eq!(
        script(
            "web/a.mjs",
            "export async function ping(url) {\n  const h = await import(\"node:https\");\n  return h.get(url);\n}\n"
        ),
        ["web/a.mjs:2 https loaded blocks"]
    );
    assert_eq!(
        script(
            "web/a.js",
            "function ping(url, name) {\n  const h = require(name);\n  return h.get(url);\n}\n"
        ),
        ["web/a.js:2 require hidden not sure"]
    );
    assert_eq!(
        script(
            "web/a.js",
            "function ping(url) { return eval(\"require('node:https')\").get(url); }\n"
        ),
        ["web/a.js:1 eval hidden not sure"]
    );
    // A file of the folder's own asked for by a name put together is
    // the folder's.
    assert_eq!(
        script(
            "web/a.js",
            "function page(name) { return import(`./pages/${name}.js`); }\nconst x = require(\"./x\");\n"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn javascript_what_is_only_imported_or_only_a_type_is_no_mention() {
    // The import alone, and a name of the module that is no door.
    assert_eq!(
        script(
            "web/a.js",
            "const https = require(\"node:https\");\nfunction sockets() { return https.globalAgent.maxSockets; }\n"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        script(
            "web/a.ts",
            "import type { Agent } from \"node:https\";\nimport * as https from \"node:https\";\nexport function keep(agent: Agent, other: https.Agent): Agent { return agent; }\n"
        ),
        Vec::<String>::new()
    );
    // The sanctioned file's own import and call are as they were.
    assert_eq!(script("web/b.js", "const x = 1;\n"), Vec::<String>::new());
}

// ---- Go ----

const GO_CLIENT: &str = "\
package gonet

import \"net/http\"

func Request(url string) (*http.Response, error) {
\treturn http.Get(url)
}
";

fn go(source: &str) -> Vec<String> {
    let files = real(&[("gonet/client.go", GO_CLIENT), ("goapp/a.go", source)]);
    said(&broken(
        &files,
        &only("http", &["gonet/client.go::Request"]),
    ))
}

#[test]
fn go_a_type_whose_methods_are_doors_made_blocks() {
    // The literal blocks; the method called on it is still said, by
    // its name alone.
    assert_eq!(
        go(
            "package goapp\n\nimport \"net/http\"\n\nfunc Ping(req *http.Request) (*http.Response, error) {\n\tc := &http.Client{}\n\treturn c.Do(req)\n}\n"
        ),
        [
            "goapp/a.go:6 net/http.Client made blocks",
            "goapp/a.go:7 net/http.Client.Do call not sure"
        ]
    );
    assert_eq!(
        go(
            "package goapp\n\nimport \"net/http\"\n\nvar shared http.Client\n\nfunc Make() *http.Client {\n\treturn new(http.Client)\n}\n"
        ),
        [
            "goapp/a.go:5 net/http.Client made blocks",
            "goapp/a.go:8 net/http.Client made blocks"
        ]
    );
}

#[test]
fn go_a_door_as_a_value_blocks_and_what_holds_one_is_said() {
    assert_eq!(
        go(
            "package goapp\n\nimport \"net/http\"\n\nfunc Ping(url string) (*http.Response, error) {\n\tf := http.Get\n\treturn f(url)\n}\n"
        ),
        ["goapp/a.go:6 net/http.Get door blocks"]
    );
    assert_eq!(
        go(
            "package goapp\n\nimport \"net/http\"\n\nfunc Ping(url string) (*http.Response, error) {\n\tc := http.DefaultClient\n\treturn c.Get(url)\n}\n"
        ),
        [
            "goapp/a.go:6 net/http.DefaultClient member not sure",
            "goapp/a.go:7 net/http.Client.Get call not sure"
        ]
    );
}

#[test]
fn go_a_client_a_function_is_handed_is_no_mention_and_its_door_is_said() {
    // Receiving a client someone else made is not making a second
    // way: the types are no mention.
    assert_eq!(
        go(
            "package goapp\n\nimport \"net/http\"\n\ntype Service struct {\n\tclient *http.Client\n}\n\nfunc New(c *http.Client) *Service { return &Service{client: c} }\n\nfunc Ok(w http.ResponseWriter, r *http.Request) { w.WriteHeader(http.StatusOK) }\n"
        ),
        Vec::<String>::new()
    );
    // Using the door on it is said, as it was.
    assert_eq!(
        go(
            "package goapp\n\nimport \"net/http\"\n\nfunc Ping(c *http.Client, req *http.Request) (*http.Response, error) {\n\treturn c.Do(req)\n}\n"
        ),
        ["goapp/a.go:6 net/http.Client.Do call not sure"]
    );
}

// ---- Ruby ----

const RB_CLIENT: &str = "\
require \"net/http\"

module NetClient
  def self.request(uri)
    Net::HTTP.get(uri)
  end
end
";

fn ruby(source: &str) -> Vec<String> {
    let files = real(&[("lib/net_client.rb", RB_CLIENT), ("lib/a.rb", source)]);
    said(&broken(
        &files,
        &only("http", &["lib/net_client.rb::request"]),
    ))
}

#[test]
fn ruby_a_constant_that_holds_doors_put_in_a_name_blocks() {
    assert_eq!(
        ruby("require \"net/http\"\nK = Net::HTTP\ndef ping(uri)\n  K.get(uri)\nend\n"),
        ["lib/a.rb:2 Net::HTTP holder blocks"]
    );
    assert_eq!(
        ruby("class Pinger\n  def initialize\n    @http = Net::HTTP\n  end\nend\n"),
        ["lib/a.rb:3 Net::HTTP holder blocks"]
    );
}

#[test]
fn ruby_a_door_sent_by_a_symbol_written_out_blocks() {
    assert_eq!(
        ruby("def ping(uri)\n  Net::HTTP.send(:get, uri)\nend\n"),
        ["lib/a.rb:2 Net::HTTP.get door blocks"]
    );
    assert_eq!(
        ruby("def ping(uri)\n  Net::HTTP.method(:get).call(uri)\nend\n"),
        ["lib/a.rb:2 Net::HTTP.get door blocks"]
    );
    assert_eq!(
        ruby("def ping(uri)\n  Object.const_get(\"Net::HTTP\").get(uri)\nend\n"),
        ["lib/a.rb:2 Net::HTTP loaded blocks"]
    );
}

#[test]
fn ruby_what_is_no_lookup_is_said_and_a_type_asked_about_is_nothing() {
    assert_eq!(
        ruby("def ping(uri)\n  eval(\"Net::HTTP\").get(uri)\nend\n"),
        ["lib/a.rb:2 eval hidden not sure"]
    );
    // A class handed to a call may be only a type: said.
    assert_eq!(
        ruby("def ping(uri)\n  fetch_with(Net::HTTP, uri)\nend\n"),
        ["lib/a.rb:2 Net::HTTP holder not sure"]
    );
    assert_eq!(
        ruby(
            "def close(conn)\n  conn.finish if conn.is_a?(Net::HTTP)\nrescue Net::HTTPError\n  nil\nend\n"
        ),
        Vec::<String>::new()
    );
}

// ---- Rust ----

const RS_NET: &str = "\
use std::net::TcpStream;

pub fn dial(addr: &str) -> std::io::Result<TcpStream> {
    TcpStream::connect(addr)
}
";

fn rust(source: &str) -> Vec<String> {
    let files = real(&[("src/net.rs", RS_NET), ("src/a.rs", source)]);
    said(&broken(&files, &only("network", &["src/net.rs::dial"])))
}

#[test]
fn rust_a_door_as_a_value_blocks() {
    assert_eq!(
        rust(
            "use std::net::TcpStream;\npub fn ping(addr: &str) -> std::io::Result<TcpStream> {\n    let f = TcpStream::connect;\n    f(addr)\n}\n"
        ),
        ["src/a.rs:3 std::net.TcpStream::connect door blocks"]
    );
    assert_eq!(
        rust(
            "use std::net::TcpStream;\npub fn ping(addr: &str) -> std::io::Result<TcpStream> { run(TcpStream::connect, addr) }\n"
        ),
        ["src/a.rs:2 std::net.TcpStream::connect door blocks"]
    );
}

#[test]
fn rust_a_type_in_a_signature_is_no_mention() {
    assert_eq!(
        rust(
            "use std::net::TcpStream;\npub fn peer(stream: &TcpStream) -> bool { stream.peer_addr().is_ok() }\n"
        ),
        Vec::<String>::new()
    );
}

// ---- The census ----

#[test]
fn the_census_counts_the_places_a_capabilitys_doors_are_named() {
    use drift_flow::{Summaries, capability_census_of, summaries};
    let files = real(&[
        ("app/net/client.py", PY_CLIENT),
        (
            "app/billing/a.py",
            "import http.client\nimport sys\n\nK = http.client.HTTPSConnection\nc = http.client\nout = sys.stdout\n",
        ),
    ]);
    let all: Summaries = summaries(&files, &[], &Bounds::default());
    let census = capability_census_of(
        &files,
        &all,
        &shipped(),
        &Packages::default(),
        &Left::default(),
    );
    let http = census
        .capabilities
        .iter()
        .find(|one| one.name == "http")
        .expect("http has a way");
    assert_eq!((http.mentions, http.mentions_sure), (2, 2));
    let seen: Vec<String> = http
        .mentioned
        .iter()
        .map(|seen| {
            format!(
                "{}:{} {} {}",
                seen.file,
                seen.at.line + 1,
                seen.door,
                seen.kind.word()
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            "app/billing/a.py:4 http.client.HTTPSConnection door",
            "app/billing/a.py:5 http.client holder"
        ]
    );
    // A capability with no place that names its doors says nothing of
    // them, so that it reads as it did.
    let written = serde_json::to_value(http).expect("a census is JSON");
    assert_eq!(written["mentions"], 2);
    let other = census
        .capabilities
        .iter()
        .find(|one| one.mentions == 0)
        .map(|one| serde_json::to_value(one).expect("JSON"));
    if let Some(other) = other {
        assert!(other.get("mentions").is_none() && other.get("mentioned").is_none());
    }
}

// ---- Real code, read by hand ----

/// Every mention in the folder `DRIFT_MENTIONS_CORPUS` names, one a
/// line: for reading real code by hand for mentions that should not
/// block (docs/capabilities.md, "Mentions of a door"). Not run unless
/// asked: `DRIFT_MENTIONS_CORPUS=/path cargo test -p drift-flow --test
/// mentions real_code -- --ignored --nocapture`.
#[test]
#[ignore = "reads a folder named in the environment"]
fn real_code_says_its_mentions() {
    let Ok(folder) = std::env::var("DRIFT_MENTIONS_CORPUS") else {
        return;
    };
    let sources = common::under(std::path::Path::new(&folder));
    let pairs: Vec<(&str, &str)> = sources
        .iter()
        .map(|(path, source)| (path.as_str(), source.as_str()))
        .collect();
    let mut languages = languages();
    let (catalogs, _) = drift_flow::Catalogs::load(languages.packs());
    let mut readers = drift_flow::Readers::new(catalogs);
    let (mut files, mut sure, mut unsure, mut calls) = (0, 0, 0, 0);
    for (path, source) in pairs {
        let Some(file) = readers.read(&mut languages, path, source) else {
            continue;
        };
        files += 1;
        calls += file.facts.effects.iter().filter(|site| site.call).count();
        for mention in &file.facts.mentions {
            if mention.sure {
                sure += 1;
            } else {
                unsure += 1;
            }
            println!(
                "{} {:8} {:44} {}:{}  {}",
                if mention.sure { "BLOCK" } else { "said " },
                mention.kind.word(),
                format!("{} [{}]", mention.door(), mention.effects.join(",")),
                path,
                mention.at.line + 1,
                mention.text.trim()
            );
        }
    }
    println!(
        "{files} files, {calls} calls of doors, {sure} mentions that are lookups, {unsure} said"
    );
}

// ---- What real code showed (read by hand: `real_code_says_its_mentions`) ----

#[test]
fn a_name_a_function_makes_its_own_is_not_the_import() {
    // pytest: `import builtins as m` in one function, and `m` a loop's
    // own name in another; `import traceback` at the top, and a
    // function's own `traceback`.
    assert_eq!(
        python(
            "import http.client\n\n\ndef load():\n    import http.client as m\n    return m.responses\n\n\ndef marks(method):\n    return {m.name for m in method.marks}\n\n\ndef cut(excinfo):\n    http = excinfo.http\n    kept = http\n    return kept\n"
        ),
        ["app/billing/a.py:15 http holder not sure"]
    );
    // Go: `time := ...` declares a name where the package's was.
    let files = real(&[(
        "goapp/a.go",
        "package goapp\n\nimport \"time\"\n\nfunc took(start time.Time) int64 {\n\ttime := start.Unix()\n\tkept := time\n\treturn kept\n}\n",
    )]);
    assert_eq!(
        said(&broken(&files, &only("clock", &["goapp/clock.go"]))),
        Vec::<String>::new()
    );
}

#[test]
fn a_type_written_where_types_are_is_no_mention() {
    // PyJWT: `Union[...]` of key types, `cast(RSAPublicKey, key)`.
    assert_eq!(
        python(
            "from typing import Union, cast\nfrom http.client import HTTPConnection, HTTPSConnection\n\nEither = Union[HTTPConnection, HTTPSConnection]\n\n\ndef secure(conn):\n    return cast(HTTPSConnection, conn)\n"
        ),
        Vec::<String>::new()
    );
    // What `cast` is handed second is a value.
    assert_eq!(
        python(
            "from typing import Any, cast\nimport http.client\n\nK = cast(Any, http.client.HTTPSConnection)\n"
        ),
        ["app/billing/a.py:4 http.client.HTTPSConnection door blocks"]
    );
}

#[test]
fn a_name_only_set_asked_about_or_typed_at_the_start_of_a_line_is_no_mention() {
    let files = real(&[(
        "app/a.py",
        "import os\nimport sys\nimport dataclasses\nfrom time import time\n\n\n@dataclasses.dataclass\nclass Span:\n    time: float = 0.0\n\n\ndef capture(name, out):\n    setattr(sys, name, out)\n    return False if os.stat in os.supports_follow_symlinks else True\n",
    )]);
    assert_eq!(
        said(&broken(&files, &only("files-read", &["app/fs.py"]))),
        Vec::<String>::new()
    );
    assert_eq!(
        said(&broken(&files, &only("clock", &["app/clock.py"]))),
        Vec::<String>::new()
    );
    // `setattr(sys, name, out)`: by a name worked out, said.
    assert_eq!(
        said(&broken(&files, &only("logging", &["app/log.py"]))),
        ["app/a.py:13 sys holder not sure"]
    );
}

#[test]
fn a_comment_that_ends_in_a_stop_hides_no_name_after_it() {
    // A name on the line after a comment's full stop is not a part of
    // what the comment says.
    assert_eq!(
        python(
            "from http.client import HTTPSConnection\n\n\ndef ping(host):\n    # Best effort.\n    make = HTTPSConnection\n    return make(host)\n"
        ),
        ["app/billing/a.py:6 http.client.HTTPSConnection door blocks"]
    );
    let files = real(&[(
        "app/a.py",
        "import os\n\n\ndef key():\n    # The key, as it is set.\n    return os.environ[\"KEY\"]\n",
    )]);
    assert_eq!(
        said(&broken(&files, &only("config", &["app/config.py"]))),
        ["app/a.py:6 os.environ call blocks"]
    );
}

#[test]
fn what_a_function_is_looked_for_among_is_only_asked_about() {
    // pip and pytest: `if func in (os.unlink, os.remove, os.rmdir):`.
    let files = real(&[(
        "app/a.py",
        "import os\n\n\ndef onerror(func, path):\n    if func in (os.unlink, os.remove, os.rmdir):\n        return True\n    return func not in (os.open,)\n",
    )]);
    assert_eq!(
        said(&broken(&files, &only("files-write", &["app/fs.py"]))),
        Vec::<String>::new()
    );
}

#[test]
fn ruby_a_constant_that_starts_a_longer_name_is_not_handed_on() {
    // Bundler: `checksum = ::Digest::SHA512.file(path).hexdigest`.
    let files = real(&[(
        "lib/a.rb",
        "def sum(path)\n  checksum = ::Digest::SHA512.file(path).hexdigest\n  level = $DEBUG ? ::Logger::DEBUG : ::Logger::WARN\n  [checksum, level]\nend\n",
    )]);
    let found = said(&broken(&files, &only("logging", &["lib/log.rb"])));
    assert_eq!(found, Vec::<String>::new());
    // Said from the top, the constant is the constant.
    assert_eq!(
        ruby("K = ::Net::HTTP\n"),
        ["lib/a.rb:1 Net::HTTP holder blocks"]
    );
}

#[test]
fn ruby_a_class_compared_is_only_asked_about() {
    let files = real(&[(
        "lib/a.rb",
        "def time?(object)\n  object.class == ::Time || object.class == Time\nend\n",
    )]);
    assert_eq!(
        said(&broken(&files, &only("clock", &["lib/clock.rb"]))),
        Vec::<String>::new()
    );
}

#[test]
fn ruby_a_door_said_from_the_top_is_one_place() {
    let files = real(&[("lib/a.rb", "def key\n  ::ENV[\"KEY\"]\nend\n")]);
    assert_eq!(
        said(&broken(&files, &only("config", &["lib/config.rb"]))),
        ["lib/a.rb:2 ENV call blocks"]
    );
}

#[test]
fn dispatch_by_a_variable_names_no_definite_ruby_method() {
    assert_eq!(
        ruby("def load(uri, method)\n  Net::HTTP.public_send(method, uri)\nend\n"),
        ["lib/a.rb:2 Net::HTTP holder not sure"]
    );
    assert_eq!(
        ruby("def load(uri)\n  Net::HTTP.public_send(:get, uri)\nend\n"),
        ["lib/a.rb:2 Net::HTTP.get door blocks"]
    );
    assert!(ruby("def load(client, uri)\n  client.public_send(:get, uri)\nend\n").is_empty());
}
