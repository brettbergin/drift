//! Effects in JavaScript, TypeScript, TSX and Go: the fixture folders
//! under `tests/apps/effects`, read by the tables the packs really
//! have, against what each folder's `expected.txt` says.
//!
//! A line of `expected.txt` is `<file>:<line>:<effect>:<module>:<name>`,
//! a site drift must find and be sure of. `# not: <file>:<line>` is a
//! line with no sure site, `# maybe: <file>:<line>:<effect>:...` a
//! method of a value, which is no site or one that is not sure, and
//! `# later: ...` a site drift does not find yet.

mod common;

use common::{real, root, under};
use drift_flow::{EffectHow, EffectSite, File};

/// A fixture folder's files, read by the packs' own catalogs, and its
/// `expected.txt`.
fn folder(name: &str) -> (Vec<File>, String) {
    let folder = root()
        .join("engine/crates/drift-flow/tests/apps/effects")
        .join(name);
    let files = under(&folder);
    let expected = files
        .iter()
        .find(|(path, _)| path == "expected.txt")
        .map(|(_, text)| text.clone())
        .expect("the folder says what is expected");
    let sources: Vec<(&str, &str)> = files
        .iter()
        .filter(|(path, _)| {
            [".js", ".mjs", ".ts", ".tsx", ".go"]
                .iter()
                .any(|end| path.ends_with(end))
        })
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    assert!(!sources.is_empty(), "{name} has no files");
    (real(&sources), expected)
}

/// A module as a site and as an expectation say it, made one: a
/// built-in of Node's is the same door asked for as `node:fs` or as
/// `fs`.
fn bare(module: &str) -> &str {
    match module {
        "node:sqlite" => module,
        _ => module.strip_prefix("node:").unwrap_or(module),
    }
}

/// `<file>:<line>:<effect>:<module>:<name>` taken apart: the module
/// may have a colon in it, and may be empty.
fn apart(line: &str) -> (String, u32, String, String, String) {
    let mut parts = line.splitn(4, ':');
    let mut next = || parts.next().unwrap_or_else(|| panic!("{line} is short"));
    let (file, at, effect, rest) = (next(), next(), next(), next());
    let (module, name) = rest
        .rsplit_once(':')
        .unwrap_or_else(|| panic!("{line} has no name"));
    (
        file.to_string(),
        at.parse().unwrap_or_else(|_| panic!("{line} has no line")),
        effect.to_string(),
        bare(module).to_string(),
        name.to_string(),
    )
}

fn said(file: &str, site: &EffectSite) -> String {
    format!(
        "{file}:{}:{}:{}:{}",
        site.at.line + 1,
        site.effect,
        bare(&site.module),
        site.name
    )
}

/// Holds the folder `name` to its `expected.txt`: the sure sites are
/// those it lists and no others, in its order; no `# not:` line has
/// a sure site; and a `# maybe:` line has no site, or one that is not
/// sure and has the effect said.
fn holds(name: &str) {
    let (files, expected) = folder(name);
    let mut sure: Vec<String> = Vec::new();
    let mut unsure: Vec<(String, u32, String)> = Vec::new();
    for file in &files {
        for site in &file.facts.effects {
            if site.sure {
                assert_ne!(site.how, EffectHow::Name, "{site:#?}");
                sure.push(said(&file.path, site));
            } else {
                unsure.push((file.path.clone(), site.at.line + 1, site.effect.clone()));
            }
        }
    }
    let mut wanted: Vec<String> = Vec::new();
    for line in expected.lines().map(str::trim) {
        if let Some(not) = line.strip_prefix("# not: ") {
            let place = not.split(' ').next().unwrap_or(not);
            assert!(
                !sure
                    .iter()
                    .any(|site| site.starts_with(&format!("{place}:"))),
                "{name}: {place} must be no site: {sure:#?}"
            );
        } else if let Some(maybe) = line.strip_prefix("# maybe: ") {
            let place = maybe.split(' ').next().unwrap_or(maybe);
            let (file, at, effect, _, _) = apart(place);
            assert!(
                !sure
                    .iter()
                    .any(|site| site.starts_with(&format!("{file}:{at}:"))),
                "{name}: {file}:{at} must not be sure: {sure:#?}"
            );
            for (_, _, found) in unsure
                .iter()
                .filter(|(path, line, _)| *path == file && *line == at)
            {
                assert_eq!(*found, effect, "{name}: {file}:{at}");
            }
        } else if !line.is_empty() && !line.starts_with('#') {
            let (file, at, effect, module, name) = apart(line);
            wanted.push(format!("{file}:{at}:{effect}:{module}:{name}"));
        }
    }
    assert_eq!(sure, wanted, "{name}");
}

#[test]
fn javascripts_sites_are_what_its_folder_expects() {
    holds("javascript");
}

#[test]
fn typescripts_and_tsxs_sites_are_what_their_folder_expects() {
    holds("typescript");
}

#[test]
fn gos_sites_are_what_its_folder_expects() {
    holds("go");
}

/// A site as a line: the line it is on (from 1), the effect, the
/// door, how it was worked out, and whether drift is unsure of it.
fn line(site: &EffectSite) -> String {
    format!(
        "{} {} {}:{} {} {}{}",
        site.at.line + 1,
        site.effect,
        site.module,
        site.name,
        if site.call { "call" } else { "use" },
        site.how.word(),
        if site.sure { "" } else { " unsure" },
    )
}

/// What the packs' own tables find in `source`, a file called `path`.
fn found(path: &str, source: &str) -> Vec<String> {
    real(&[(path, source)])[0]
        .facts
        .effects
        .iter()
        .map(line)
        .collect()
}

// ---- What a function is handed ----

/// What a function is handed is its parameters' names: a door's
/// module named in a parameter's type or in the result's
/// (`func gitCmd() *exec.Cmd`, `(a: http.Agent): http.ClientRequest`)
/// is still the module in its body (docs/capabilities-proof.md, the
/// miss). A parameter of the module's name is the function's own.
#[test]
fn a_type_in_a_functions_header_is_not_a_name_it_is_handed() {
    let go = "\
package main

import (
	\"net/http\"
	\"os/exec\"
)

func gitCmd(dir string) *exec.Cmd {
	return exec.Command(\"git\", \"-C\", dir, \"status\")
}

func fetch(url string) (*http.Response, error) {
	return http.Get(url)
}

func (c *client) send(req *http.Request,
	cmd *exec.Cmd) (*http.Response, error) {
	return http.DefaultClient.Do(req)
}

func run(exec runner, http fake) {
	exec.Command(\"x\")
	http.Get(\"y\")
}

func (exec *runner) start() {
	exec.Command(\"x\")
}

var later = func(r *http.Request) *exec.Cmd { return exec.Command(\"z\") }
";
    let lines = found("main.go", go);
    let at: Vec<&str> = lines
        .iter()
        .map(|line| line.split(' ').next().unwrap_or(""))
        .collect();
    assert_eq!(at, ["9", "13", "18", "30"], "{lines:?}");

    let ts = "\
import * as http from \"node:http\";
import * as https from \"node:https\";

export function agent(a: http.Agent, b = https.globalAgent): http.ClientRequest {
  return https.get(\"https://example.com\");
}

export const call = async (url: string): Promise<https.Agent> => https.get(url);

export const own = (https: Fake) => https.get(\"y\");

class Client {
  constructor(private readonly https: Fake) {}
  send(a: http.Agent): void {
    https.get(\"z\");
  }
}
";
    let lines = found("main.ts", ts);
    let at: Vec<&str> = lines
        .iter()
        .map(|line| line.split(' ').next().unwrap_or(""))
        .collect();
    assert_eq!(at, ["5", "8", "15"], "{lines:?}");
}

// ---- JavaScript ----

#[test]
fn a_global_named_through_the_global_object_is_the_global() {
    let source = "\
function fetch(path) { return cache[path]; }
function ask(url) {
  fetch(url);
  globalThis.fetch(url);
  window.fetch(url);
  self.crypto.randomUUID();
  return window.process.env.HOME;
}
function mine(url) {
  const self = this;
  self.fetch(url);
  window.location.reload();
}
";
    assert_eq!(
        found("a.js", source),
        [
            "4 net.http :fetch call global",
            "5 net.http :fetch call global",
            "6 random.secure :crypto.randomUUID call global",
            "7 env :process.env use global",
        ]
    );
    let files = real(&[("a.js", source)]);
    let facts = &files[0].facts;
    let env = facts.effects.last().expect("it is found");
    assert_eq!(&facts.text[env.bytes.clone()], "window.process.env");
}

#[test]
fn a_module_called_or_constructed_is_its_default() {
    let source = "\
const Database = require(\"better-sqlite3\");
import Sqlite from \"better-sqlite3\";
const Client = require(\"pg-native\");
const pg = require(\"pg\");
const a = new Database(\"a.db\");
const b = new Sqlite(\"b.db\");
const c = Database(\"c.db\");
const e = new Client();
const f = new pg();
Database.prototype.close();
";
    assert_eq!(
        found("a.mjs", source),
        [
            "5 db better-sqlite3:default call import",
            "6 db better-sqlite3:default call import",
            "7 db better-sqlite3:default call import",
            "8 db pg-native:default call import",
        ]
    );
}

#[test]
fn a_date_reads_the_clock_only_when_it_is_handed_nothing() {
    let source = "\
const a = new Date();
const b = new Date;
const c = Date();
const d = new Date(0);
const e = new Date(a.getTime() + 1);
const f = new Date( );
const g: Date = new Date();
const h = new Map<string, Date>();
";
    assert_eq!(
        found("a.ts", source),
        [
            "1 clock :Date call global",
            "2 clock :Date call global",
            "3 clock :Date call global",
            "6 clock :Date call global",
            "7 clock :Date call global",
        ]
    );
}

#[test]
fn the_environment_written_is_told_from_the_environment_read() {
    let source = "\
const { env } = require(\"node:process\");
process.env.MODE = \"test\";
process.env[\"MODE\"] = \"test\";
delete process.env.MODE;
process.env.MODE ||= \"dev\";
env.MODE = \"x\";
if (process.env.MODE === \"test\") {}
const mode = process.env.MODE;
const all = { ...process.env };
";
    assert_eq!(
        found("a.js", source),
        [
            "2 env.write :process.env use global",
            "3 env.write :process.env use global",
            "4 env.write :process.env use global",
            "5 env.write :process.env use global",
            "6 env.write process:env use import",
            "7 env :process.env use global",
            "8 env :process.env use global",
            "9 env :process.env use global",
        ]
    );
}

#[test]
fn a_built_in_asked_for_with_node_is_the_same_door_and_sqlite_only_with_it() {
    let source = "\
import fs from \"node:fs\";
import * as plain from \"fs\";
import { DatabaseSync } from \"node:sqlite\";
import { DatabaseSync as Other } from \"sqlite\";
fs.readFileSync(path);
plain.readFileSync(path);
new DatabaseSync(path);
new Other(path);
require(\"node:fs\").writeFileSync(path, text);
require(\"child_process\").execSync(\"ls\");
require(\"./fs\").readFileSync(path);
";
    assert_eq!(
        found("a.mjs", source),
        [
            "5 fs.read fs:readFileSync call import",
            "6 fs.read fs:readFileSync call import",
            "7 db node:sqlite:DatabaseSync call import",
            "9 fs.write fs:writeFileSync call import",
            "10 proc child_process:execSync call import",
        ]
    );
}

#[test]
fn what_nodes_open_is_handed_says_whether_it_writes() {
    let source = "\
const fs = require(\"fs\");
const { open } = require(\"fs/promises\");
fs.openSync(path);
fs.openSync(path, \"w\");
fs.openSync(path, 'r');
fs.openSync(path, flags);
fs.open(path, (err, fd) => {});
fs.promises.open(path, \"a+\");
open(path, \"r+\");
";
    assert_eq!(
        found("a.js", source),
        [
            "3 fs.read fs:openSync call import",
            "4 fs.write fs:openSync call import",
            "5 fs.read fs:openSync call import",
            "6 fs.read fs:openSync call import unsure",
            "7 fs.read fs:open call import",
            "8 fs.write fs:promises.open call import",
            "9 fs.write fs/promises:open call import",
        ]
    );
}

#[test]
fn a_name_a_function_declares_is_its_own_and_one_it_requires_is_the_module() {
    let source = "\
const fs = require(\"fs\");
function fake(path) {
  const fs = memory();
  return fs.readFileSync(path);
}
function late(path) {
  const http = require(\"http\");
  return http.get(path);
}
function real(path) {
  return fs.readFileSync(path);
}
";
    assert_eq!(
        found("a.js", source),
        [
            "8 net.http http:get call import",
            "11 fs.read fs:readFileSync call import",
        ]
    );
}

// ---- Go ----

#[test]
fn a_go_file_knows_a_package_by_the_name_it_gives_it_or_the_last_of_its_path() {
    let source = "\
package main

import (
	\"fmt\"
	\"math/rand/v2\"
	\"net/http\"
	crand \"crypto/rand\"
	. \"os\"
	_ \"embed\"
	\"gopkg.in/yaml.v3\"
	\"github.com/mattn/go-sqlite3\"
)
import \"C\"
";
    let files = real(&[("a.go", source)]);
    let imports: Vec<(&str, &str)> = files[0]
        .facts
        .imports
        .iter()
        .map(|import| (import.local.as_str(), import.module.as_str()))
        .collect();
    assert_eq!(
        imports,
        [
            ("fmt", "fmt"),
            ("rand", "math/rand/v2"),
            ("http", "net/http"),
            ("crand", "crypto/rand"),
            (".", "os"),
            ("_", "embed"),
            ("yaml", "gopkg.in/yaml.v3"),
            ("sqlite3", "github.com/mattn/go-sqlite3"),
            ("C", "C"),
        ]
    );
    assert!(
        files[0]
            .facts
            .imports
            .iter()
            .all(|import| import.name.is_none())
    );
}

#[test]
fn a_method_of_a_type_is_said_by_its_name_and_is_never_sure() {
    let (files, _) = folder("go");
    let main = files
        .iter()
        .find(|file| file.path == "main.go")
        .expect("it is read");
    let unsure: Vec<String> = main
        .facts
        .effects
        .iter()
        .filter(|site| !site.sure)
        .map(line)
        .collect();
    assert_eq!(
        unsure,
        [
            "24 db database/sql:DB.Query call name unsure",
            "49 net.http net/http:Client.Do call name unsure",
            // resty's `Get`, in a file that imports net/http: by the
            // name alone it may be an `http.Client`'s.
            "55 net.http net/http:Client.Get call name unsure",
            "63 proc os/exec:Cmd.Run call name unsure",
        ]
    );
    // The same names in a file that does not import the module are
    // nothing: `s.Get` and `s.Open` in local.go.
    let local = files
        .iter()
        .find(|file| file.path == "local.go")
        .expect("it is read");
    assert!(local.facts.effects.iter().all(|site| site.sure));
}

#[test]
fn a_name_a_go_function_declares_or_is_handed_is_not_the_package() {
    let source = "\
package main

import (
	\"net/http\"
	\"os\"
	\"time\"
	rand \"math/rand/v2\"
)

func fake(url string) {
	http := client()
	http.Get(url)
	os, err := opener()
	os.Open(url)
}

func handed(time clock) {
	time.Now()
}

func real(url string) {
	http.Get(url)
	os.Open(url)
	time.Now()
	rand.IntN(6)
	if os := other(); os != nil {
		os.Remove(url)
	}
}
";
    assert_eq!(
        found("a.go", source),
        [
            "22 net.http net/http:Get call import",
            "23 fs.read os:Open call import",
            "24 clock time:Now call import",
            "25 random math/rand/v2:IntN call import",
        ]
    );
}
