//! The census over capabilities, as commands: every way a folder does
//! each capability, ranked by spread, a page of ways at a time. What
//! `drift-flow` works out is tested there; the app is its fixture
//! (`drift-flow/tests/apps/capabilities`), read and never run.
//!
//! These need the packs' grammars built: `make grammars`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_kernel::Engine;
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

fn refused(engine: &mut Engine, name: &str, args: Value) -> String {
    match engine.run(name, args) {
        Ok(answer) => panic!("{name} answered: {answer}"),
        Err(error) => error.code.to_string(),
    }
}

fn checkout() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A copy of the fixture app, gone when this is dropped.
struct Tree(PathBuf);

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let (path, target) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            copy(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

impl Tree {
    fn app() -> Self {
        let root = std::env::temp_dir().join(format!(
            "drift-kernel-capabilities-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        copy(
            &checkout().join("engine/crates/drift-flow/tests/apps/capabilities"),
            &root,
        );
        Self(drift_buffer::file::real_path(&root).unwrap())
    }

    fn write(&self, path: &str, text: &str) {
        let whole = self.0.join(path);
        fs::create_dir_all(whole.parent().unwrap()).unwrap();
        fs::write(whole, text).unwrap();
    }

    fn open(&self) -> (Engine, u64) {
        let root = checkout();
        let mut engine = Engine::new();
        run(
            &mut engine,
            "syntax.configure",
            json!({"packs": root.join("packs"), "grammars": root.join("build/grammars")}),
        );
        let opened = run(&mut engine, "workspace.open", json!({"path": self.0}));
        let id = opened["id"].as_u64().expect("an id");
        run(&mut engine, "workspace.wait", json!({"workspace": id}));
        (engine, id)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Takes the census and waits for it: its number.
fn counted(engine: &mut Engine, args: Value) -> u64 {
    let id = run(engine, "flow.capabilities_start", args)["capabilities"]
        .as_u64()
        .expect("a census");
    run(
        engine,
        "flow.capabilities_wait",
        json!({"capabilities": id}),
    );
    id
}

fn poll(engine: &mut Engine, mut args: Value, id: u64) -> Value {
    args["capabilities"] = json!(id);
    let polled = run(engine, "flow.capabilities_poll", args);
    assert_eq!(polled["done"], json!(true), "{polled}");
    assert_eq!(polled["phase"], json!("done"), "{polled}");
    polled
}

fn capability<'a>(polled: &'a Value, name: &str) -> &'a Value {
    polled["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|found| found["name"] == name)
        .unwrap_or_else(|| panic!("no {name} in {polled}"))
}

/// The places of the ways a capability is answered with, in order.
fn places(found: &Value) -> Vec<String> {
    found["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| group["ways"].as_array().unwrap())
        .map(|way| way["place"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn the_census_ranks_the_capabilities_and_says_each_ones_ways_by_what_they_go_through() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let started = run(
        &mut engine,
        "flow.capabilities_start",
        json!({"workspace": workspace}),
    );
    assert_eq!(started["listing"], json!(false));
    let id = started["capabilities"].as_u64().expect("a number");
    run(
        &mut engine,
        "flow.capabilities_wait",
        json!({"capabilities": id}),
    );
    let polled = poll(&mut engine, json!({}), id);
    assert_eq!(polled["cancelled"], json!(false));
    assert_eq!(polled["problems"], json!([]));
    assert_eq!(polled["files"], json!(13));
    assert_eq!(polled["read"], json!(13));
    assert_eq!(polled["tests_left_out"], json!(0));
    assert_eq!(polled["truncated"], json!(false));
    assert_eq!(polled["total"], json!(8));
    let names: Vec<&str> = polled["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| found["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "http",
            "config",
            "network",
            "money",
            "files-write",
            "logging",
            "files-read",
            "clock"
        ]
    );
    let http = capability(&polled, "http");
    let mut said = http.clone();
    said.as_object_mut().unwrap().remove("groups");
    assert_eq!(
        said,
        json!({
            "name": "http",
            "title": "Calls out over HTTP",
            "does": "call out over HTTP",
            "effects": ["net.http"],
            "except": [],
            "quiet": false,
            "folder": true,
            "ways_total": 5,
            "ways_sure": 5,
            "vias": 4,
            "files": 5,
            "sanctioned": ["app/net/client.py::request"],
            "sanctioned_missing": [],
            "offset": 0,
            "more": 0,
        })
    );
    let groups = http["groups"].as_array().unwrap();
    let vias: Vec<String> = groups
        .iter()
        .map(|group| {
            format!(
                "{}:{}:{} {}",
                group["from"].as_str().unwrap(),
                group["language"].as_str().unwrap(),
                group["via"].as_str().unwrap(),
                group["total"]
            )
        })
        .collect();
    assert_eq!(
        vias,
        [
            "runtime:python:urllib 2",
            "runtime:python:http 1",
            "runtime:javascript:http 1",
            "own:javascript: 1"
        ]
    );
    // One way, whole. No chain comes unless it is asked for.
    assert_eq!(
        groups[0]["ways"][0],
        json!({
            "kind": "wrapper",
            "function": "request",
            "file": "app/net/client.py",
            "place": "app/net/client.py::request",
            "at": {"line": 4, "column": 4, "end_line": 4, "end_column": 11},
            "via": "urllib",
            "language": "python",
            "from": "runtime",
            "effects": ["net.http"],
            "sites": 1,
            "sure_sites": 1,
            "sure": true,
            "shown": [{
                "effect": "net.http",
                "module": "urllib.request",
                "name": "urlopen",
                "at": {"line": 5, "column": 11, "end_line": 5, "end_column": 33},
                "text": "return urllib.request.urlopen(url)",
                "indent": 4,
                "call": true,
                "native": false,
                "sure": true,
            }],
            "callers": 4,
            "unsure_callers": 1,
            "caller_files": 3,
            "users": 5,
            "unsure_users": 1,
            "user_files": 4,
            "sanctioned": true,
            "pointed": false,
        })
    );
    assert_eq!(capability(&polled, "logging")["quiet"], json!(true));
    assert_eq!(
        places(capability(&polled, "money")),
        ["app/money.py::add", "app/money.py::Money.round"]
    );
}

#[test]
fn ways_are_capped_for_each_capability_and_the_rest_come_a_page_at_a_time() {
    let tree = Tree::app();
    // Fourteen more functions that each read the environment.
    let mut more = String::from("import os\n");
    for index in 0..14 {
        more.push_str(&format!(
            "\n\ndef setting_{index:02}():\n    return os.environ[\"S{index}\"]\n"
        ));
    }
    tree.write("app/more.py", &more);
    let (mut engine, workspace) = tree.open();
    let id = counted(&mut engine, json!({"workspace": workspace}));
    let polled = poll(&mut engine, json!({}), id);
    // Seventeen ways now, more than HTTP's five: config comes first.
    assert_eq!(polled["capabilities"][0]["name"], json!("config"));
    let config = capability(&polled, "config");
    assert_eq!(config["ways_total"], json!(17));
    assert_eq!(config["offset"], json!(0));
    assert_eq!(config["more"], json!(7));
    assert_eq!(places(config).len(), 10);
    // A group says how many go through it in all.
    assert_eq!(config["groups"][0]["via"], json!("os"));
    assert_eq!(config["groups"][0]["total"], json!(16));
    // The rest of one capability, from where the first page ended.
    let rest = poll(
        &mut engine,
        json!({"capability": "config", "offset": 10}),
        id,
    );
    assert_eq!(rest["total"], json!(1));
    assert_eq!(rest["capabilities"].as_array().unwrap().len(), 1);
    let config = capability(&rest, "config");
    assert_eq!(config["offset"], json!(10));
    assert_eq!(config["more"], json!(0));
    let last = places(config);
    assert_eq!(last.len(), 7);
    assert_eq!(last[6], "app/more.py::setting_13");
    // A page as long as is asked.
    let three = poll(
        &mut engine,
        json!({"capability": "config", "offset": 2, "limit": 3}),
        id,
    );
    let config = capability(&three, "config");
    assert_eq!(config["more"], json!(12));
    assert_eq!(
        places(config),
        [
            "web/server.js::port",
            "app/more.py::setting_00",
            "app/more.py::setting_01"
        ]
    );
    // `limit` alone is how many ways each capability comes with.
    let one = poll(&mut engine, json!({"limit": 1}), id);
    assert_eq!(places(capability(&one, "config")).len(), 1);
    assert_eq!(capability(&one, "http")["more"], json!(4));
    assert_eq!(
        refused(
            &mut engine,
            "flow.capabilities_poll",
            json!({"capabilities": id, "capability": "teleport"}),
        ),
        "no_such_capability"
    );
}

#[test]
fn a_ways_chain_comes_only_when_it_is_asked_for() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let id = counted(&mut engine, json!({"workspace": workspace}));
    let plain = poll(&mut engine, json!({"capability": "http"}), id);
    let way = &capability(&plain, "http")["groups"][0]["ways"][0];
    assert!(way.get("chains").is_none(), "{way}");
    let chained = poll(
        &mut engine,
        json!({"capability": "http", "chains": true}),
        id,
    );
    let way = &capability(&chained, "http")["groups"][0]["ways"][0];
    let chains = way["chains"].as_array().expect("chains");
    assert_eq!(chains.len(), 1);
    assert_eq!(chains[0]["effect"], json!("net.http"));
    assert_eq!(chains[0]["sure"], json!(true));
    assert_eq!(chains[0]["depth"], json!(0));
    assert_eq!(
        chains[0]["lines"],
        json!(["app/net/client.py:6  request reaches urllib.request.urlopen: net.http"])
    );
    // A function pointed at has no effect, and no chain.
    let money = poll(
        &mut engine,
        json!({"capability": "money", "chains": true}),
        id,
    );
    assert_eq!(
        capability(&money, "money")["groups"][0]["ways"][0]["chains"],
        json!([])
    );
}

#[test]
fn a_census_takes_a_summary_that_is_done_and_reads_nothing_again() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let summary = run(
        &mut engine,
        "flow.summary_start",
        json!({"workspace": workspace}),
    )["summary"]
        .as_u64()
        .unwrap();
    run(
        &mut engine,
        "flow.summary_wait",
        json!({"summary": summary}),
    );
    // What the folder holds changes after the summary: a census of the
    // summary does not see it, and one of its own does.
    tree.write(
        "app/late.py",
        "import urllib.request\n\n\ndef late():\n    return urllib.request.urlopen(\"x\")\n",
    );
    run(
        &mut engine,
        "workspace.refresh",
        json!({"workspace": workspace}),
    );
    run(
        &mut engine,
        "workspace.wait",
        json!({"workspace": workspace}),
    );
    let of_summary = counted(
        &mut engine,
        json!({"workspace": workspace, "summary": summary}),
    );
    let polled = poll(&mut engine, json!({}), of_summary);
    assert_eq!(polled["files"], json!(13));
    assert_eq!(polled["read"], json!(13));
    assert_eq!(capability(&polled, "http")["ways_total"], json!(5));
    // The summary is still there to ask.
    let still = run(
        &mut engine,
        "flow.summary_poll",
        json!({"summary": summary, "limit": 1}),
    );
    assert_eq!(still["done"], json!(true));
    let own = counted(&mut engine, json!({"workspace": workspace}));
    let polled = poll(&mut engine, json!({}), own);
    assert_eq!(polled["files"], json!(14));
    assert_eq!(capability(&polled, "http")["ways_total"], json!(6));
    // A summary that is not there, or is another folder's.
    assert_eq!(
        refused(
            &mut engine,
            "flow.capabilities_start",
            json!({"workspace": workspace, "summary": 999_999}),
        ),
        "no_such_summary"
    );
    let other = Tree::app();
    let opened = run(&mut engine, "workspace.open", json!({"path": other.0}));
    let second = opened["id"].as_u64().unwrap();
    run(&mut engine, "workspace.wait", json!({"workspace": second}));
    assert_eq!(
        refused(
            &mut engine,
            "flow.capabilities_start",
            json!({"workspace": second, "summary": summary}),
        ),
        "bad_arguments"
    );
}

#[test]
fn tests_are_left_out_as_a_look_leaves_them() {
    let tree = Tree::app();
    tree.write(
        "tests/test_client.py",
        "import urllib.request\n\n\ndef test_it():\n    urllib.request.urlopen(\"x\")\n",
    );
    let (mut engine, workspace) = tree.open();
    let id = counted(&mut engine, json!({"workspace": workspace}));
    let polled = poll(&mut engine, json!({}), id);
    assert_eq!(polled["tests_left_out"], json!(1));
    assert_eq!(capability(&polled, "http")["ways_total"], json!(5));
    // Unless the folder says its tests are looked through.
    let rules = fs::read_to_string(tree.0.join(".drift/flow.toml")).unwrap();
    tree.write(".drift/flow.toml", &format!("tests = true\n{rules}"));
    let id = counted(&mut engine, json!({"workspace": workspace}));
    let polled = poll(&mut engine, json!({}), id);
    assert_eq!(polled["tests_left_out"], json!(0));
    assert_eq!(capability(&polled, "http")["ways_total"], json!(6));
}

#[test]
fn what_is_wrong_with_the_folders_capabilities_is_said_and_the_shipped_ones_stand() {
    let tree = Tree::app();
    tree.write(
        ".drift/flow.toml",
        "[[capability]]\nname = \"money\"\nfunctions = [\"app/money.py::subtract\"]\n\n\
         [[capability]]\nname = \"validation\"\n",
    );
    let (mut engine, workspace) = tree.open();
    let id = counted(&mut engine, json!({"workspace": workspace}));
    let polled = poll(&mut engine, json!({}), id);
    let problems: Vec<&str> = polled["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|problem| problem.as_str().unwrap())
        .collect();
    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert!(problems[0].starts_with(".drift/flow.toml: the capability \"validation\""));
    assert!(problems[1].contains("app/money.py::subtract"));
    assert_eq!(capability(&polled, "http")["title"], json!("HTTP calls"));
    // A file that cannot be read at all: said, and drift's stand.
    tree.write(".drift/flow.toml", "[[capability]]\nname = \"Loud\"\n");
    let id = counted(&mut engine, json!({"workspace": workspace}));
    let polled = poll(&mut engine, json!({}), id);
    let problems = polled["problems"].as_array().unwrap();
    assert!(
        problems
            .iter()
            .any(|problem| problem.as_str().unwrap().contains("Loud")),
        "{problems:#?}"
    );
    assert_eq!(polled["total"], json!(7));
}

#[test]
fn a_way_chosen_through_the_configuration_is_sanctioned_in_the_next_census() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let edited = run(
        &mut engine,
        "flow.config_edit",
        json!({"workspace": workspace, "edits": [
            {"op": "sanction", "capability": "config", "places": ["app/settings.py::setting"]},
        ]}),
    );
    assert_eq!(edited["changed"], json!(true));
    let written = fs::read_to_string(tree.0.join(".drift/flow.toml")).unwrap();
    assert!(
        written.ends_with(
            "\n[[capability]]\nname = \"config\"\nsanctioned = [\"app/settings.py::setting\"]\n"
        ),
        "{written}"
    );
    assert!(written.starts_with("# This folder's own capabilities.\n"));
    let id = counted(&mut engine, json!({"workspace": workspace}));
    let polled = poll(&mut engine, json!({"capability": "config"}), id);
    let config = capability(&polled, "config");
    assert_eq!(config["sanctioned"], json!(["app/settings.py::setting"]));
    assert_eq!(config["folder"], json!(true));
    assert_eq!(config["groups"][0]["ways"][0]["sanctioned"], json!(true));
    // And the configuration says the capabilities as they now are.
    let config = run(&mut engine, "flow.config", json!({"workspace": workspace}));
    let capabilities = config["capabilities"].as_array().expect("capabilities");
    assert_eq!(capabilities.len(), 14);
    assert_eq!(
        capabilities[0],
        json!({
            "name": "http",
            "title": "Calls out over HTTP",
            "does": "call out over HTTP",
            "effects": ["net.http"],
            "except": [],
            "quiet": false,
            "functions": [],
            "sanctioned": ["app/net/client.py::request"],
            "folder": true,
            "weight": 100,
            "may_be": ["net.raw", "proc"],
        })
    );
}

#[test]
fn a_census_is_known_by_its_number_and_a_folder_has_one_at_a_time() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let first = counted(&mut engine, json!({"workspace": workspace}));
    let second = counted(&mut engine, json!({"workspace": workspace}));
    for command in ["flow.capabilities_poll", "flow.capabilities_wait"] {
        assert_eq!(
            refused(&mut engine, command, json!({"capabilities": first})),
            "no_such_capabilities"
        );
    }
    run(
        &mut engine,
        "flow.capabilities_cancel",
        json!({"capabilities": second}),
    );
    assert_eq!(
        refused(
            &mut engine,
            "flow.capabilities_cancel",
            json!({"capabilities": second}),
        ),
        "no_such_capabilities"
    );
    // The family census is as it was: its own commands, its own answer.
    let census = run(
        &mut engine,
        "flow.census_start",
        json!({"workspace": workspace}),
    )["census"]
        .as_u64()
        .unwrap();
    run(&mut engine, "flow.census_wait", json!({"census": census}));
    let polled = run(&mut engine, "flow.census_poll", json!({"census": census}));
    assert_eq!(polled["phase"], json!("done"));
    assert!(polled["families"].is_array());
    assert!(polled.get("capabilities").is_none());
}

const CLIENT: &str = "app/net/client.py::request";

fn checked(engine: &mut Engine, workspace: u64) -> Value {
    let check = run(engine, "arch.start", json!({"workspace": workspace}))["check"]
        .as_u64()
        .expect("a number");
    run(engine, "arch.wait", json!({"check": check}));
    run(engine, "arch.poll", json!({"check": check}))
}

/// Each break as where it is and whether it was accepted.
fn breaks(found: &Value) -> Vec<String> {
    found["broken"]
        .as_array()
        .unwrap_or_else(|| panic!("broken: {found}"))
        .iter()
        .map(|broken| {
            format!(
                "{}:{} {}{}",
                broken["file"].as_str().unwrap(),
                broken["at"]["line"],
                broken["requirement"].as_str().unwrap(),
                if broken["accepted"] == json!(true) {
                    " (accepted)"
                } else {
                    ""
                }
            )
        })
        .collect()
}

fn wheres(found: &Value, key: &str) -> Vec<String> {
    found[key]
        .as_array()
        .unwrap_or_else(|| panic!("{key}: {found}"))
        .iter()
        .map(|broken| broken["where"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn choosing_one_way_says_what_it_would_write_and_break_and_writes_nothing() {
    let tree = Tree::app();
    let rules = fs::read_to_string(tree.0.join(".drift/flow.toml")).unwrap();
    let (mut engine, workspace) = tree.open();
    let id = counted(&mut engine, json!({"workspace": workspace}));
    let proposed = run(
        &mut engine,
        "flow.capabilities_propose",
        json!({"capabilities": id, "capability": "http", "sanctioned": [CLIENT]}),
    );
    assert_eq!(
        fs::read_to_string(tree.0.join(".drift/flow.toml")).unwrap(),
        rules,
        "it wrote"
    );
    assert!(!tree.0.join(".drift/accepted.toml").exists(), "it wrote");
    assert_eq!(proposed["capability"], json!("http"));
    assert_eq!(proposed["entry"]["sanctioned"], json!([CLIENT]));
    assert_eq!(
        proposed["requirement"]["name"],
        json!("one way to call out over HTTP")
    );
    assert_eq!(proposed["requirement"]["capability"], json!("http"));
    assert_eq!(proposed["requirement"]["only_in"], json!([CLIENT]));
    assert_eq!(
        proposed["requirement"]["message"],
        json!("Call out over HTTP with app.net.client.request")
    );
    assert_eq!(
        proposed["written"],
        json!(
            "[[capability]]\nname = \"http\"\ntitle = \"Calls out over HTTP\"\nsanctioned = [\"app/net/client.py::request\"]\n\n\
             [[require]]\nname = \"one way to call out over HTTP\"\ncapability = \"http\"\nonly_in = [\"app/net/client.py::request\"]\n\
             message = \"Call out over HTTP with app.net.client.request\"\n"
        )
    );
    assert_eq!(proposed["allowed"], json!(1));
    assert_eq!(
        wheres(&proposed, "blocking"),
        [
            "app/net/legacy.py:6",
            "app/sync.py:4",
            "web/api.js:2",
            "web/server.js:4"
        ]
    );
    assert_eq!(proposed["not_sure"], json!([]));
    let legacy = &proposed["blocking"][0];
    assert_eq!(legacy["function"], json!("fetch"));
    assert_eq!(legacy["door"], json!("http.client.HTTPSConnection"));
    assert_eq!(
        legacy["why"],
        json!("http.client.HTTPSConnection reaches net.http (a door of the runtime)")
    );
    assert_eq!(legacy["holds"], json!(true));
    assert_eq!(
        proposed["files"][0],
        json!({"file": "app/net/legacy.py", "blocking": 1, "not_sure": 0})
    );
    assert_eq!(proposed["lock"], json!([]));
    assert_eq!(proposed["already"], json!(null));
    // A place where nothing calls out is no way to choose.
    assert_eq!(
        refused(
            &mut engine,
            "flow.capabilities_propose",
            json!({"capabilities": id, "capability": "http", "sanctioned": ["app/settings.py::setting"]}),
        ),
        "bad_choice"
    );
    assert_eq!(
        refused(
            &mut engine,
            "flow.capabilities_propose",
            json!({"capabilities": id, "capability": "teleport", "sanctioned": [CLIENT]}),
        ),
        "no_such_capability"
    );
    // Proposing accepts nothing.
    assert_eq!(
        refused(
            &mut engine,
            "flow.capabilities_propose",
            json!({"capabilities": id, "capability": "http", "sanctioned": [CLIENT], "accept": true}),
        ),
        "bad_arguments"
    );
}

#[test]
fn promoting_writes_the_way_and_accepts_what_is_there_so_only_what_is_new_breaks() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let id = counted(&mut engine, json!({"workspace": workspace}));
    let promoted = run(
        &mut engine,
        "flow.capabilities_promote",
        json!({"capabilities": id, "capability": "http", "sanctioned": [CLIENT]}),
    );
    assert_eq!(promoted["wrote"]["flow"], json!(true));
    assert_eq!(promoted["wrote"]["lock"], json!(false));
    assert_eq!(promoted["wrote"]["accepted"], json!(4));
    assert_eq!(promoted["waits_for_seal"], json!(false));
    let rules = fs::read_to_string(tree.0.join(".drift/flow.toml")).unwrap();
    assert!(
        rules.contains(
            "[[require]]\nname = \"one way to call out over HTTP\"\ncapability = \"http\"\n"
        ),
        "{rules}"
    );
    let accepted = fs::read_to_string(tree.0.join(".drift/accepted.toml")).unwrap();
    assert_eq!(accepted.matches("[[accepted]]").count(), 4, "{accepted}");
    assert!(
        accepted.contains("why = \"there when http was given one way\""),
        "{accepted}"
    );
    assert!(
        accepted.contains("by = \"drift capabilities\""),
        "{accepted}"
    );
    // What was there is debt; what is new breaks it, and says why.
    let found = checked(&mut engine, workspace);
    assert_eq!(found["problems"], json!([]), "{found}");
    assert_eq!(
        breaks(&found),
        [
            "app/net/legacy.py:5 one way to call out over HTTP (accepted)",
            "app/sync.py:3 one way to call out over HTTP (accepted)",
            "web/api.js:1 one way to call out over HTTP (accepted)",
            "web/server.js:3 one way to call out over HTTP (accepted)",
            // A socket whose door names no protocol may speak HTTP:
            // said as not sure, never as what breaks; one that says
            // its protocol (smtplib, in app/mail.py) is not said
            // (docs/capabilities.md, What may carry another).
            "app/net/raw.py:4 one way to call out over HTTP"
        ]
    );
    for broken in found["broken"].as_array().unwrap() {
        let may = broken["file"] == json!("app/net/raw.py");
        assert_eq!(broken["uncertain"], json!(may), "{broken}");
    }
    tree.write(
        "app/later.py",
        "import urllib.request\n\n\ndef later(url):\n    return urllib.request.urlopen(url)\n",
    );
    let (mut engine, workspace) = tree.open();
    let original = run(&mut engine, "arch.start", json!({"workspace":workspace}));
    let query = json!({"check":original["check"]});
    run(&mut engine, "arch.wait", query.clone());
    let found = run(&mut engine, "arch.poll", query.clone());
    let new: Vec<&Value> = found["broken"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|broken| broken.get("accepted").is_none())
        // What may carry it is said, and is no break.
        .filter(|broken| broken["uncertain"] != json!(true))
        .collect();
    assert_eq!(new.len(), 1, "{found}");
    assert_eq!(new[0]["file"], json!("app/later.py"));
    assert_eq!(new[0]["callee"], json!("urllib.request.urlopen"));
    assert_eq!(new[0]["capability"]["capability"], json!("http"));
    assert_eq!(
        new[0]["capability"]["why"],
        json!("urllib.request.urlopen reaches net.http (a door of the runtime)")
    );
    assert_eq!(new[0]["capability"]["use"][0]["place"], json!(CLIENT));
    let preview = run(
        &mut engine,
        "arch.start",
        json!({"workspace":workspace,"preview":new[0]["fingerprint"]}),
    );
    assert_eq!(preview["preview"]["file"], "app/later.py");
    assert_eq!(
        preview["preview"]["before"],
        "    return urllib.request.urlopen(url)"
    );
    assert_eq!(
        preview["preview"]["after"],
        "    return app.net.client.request(url)"
    );
    let request = json!({"check":preview["check"]});
    run(&mut engine, "arch.wait", request.clone());
    let simulated = run(&mut engine, "arch.poll", request);
    assert_eq!(simulated["verification"], "cleared", "{simulated}");
    assert_eq!(run(&mut engine, "arch.poll", query), found);
    let source = std::fs::read_to_string(tree.0.join("app/later.py")).unwrap();
    tree.write(
        "app/later.py",
        &source.replace("urlopen(url)", "urlopen(other)"),
    );
    assert_eq!(
        refused(
            &mut engine,
            "arch.start",
            json!({"workspace":workspace,"preview":new[0]["fingerprint"]})
        ),
        "stale_finding"
    );
    tree.write("app/later.py", &source);
    assert!(
        !simulated["broken"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["file"] == "app/later.py")
    );
    assert!(
        std::fs::read_to_string(tree.0.join("app/later.py"))
            .unwrap()
            .contains("urllib.request.urlopen(url)")
    );
    assert!(
        checked(&mut engine, workspace)["broken"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["file"] == "app/later.py")
    );

    assert_eq!(
        found["requirements"][0]["capability"],
        json!("http"),
        "{found}"
    );
    // The configuration says it is over a capability, so a window does
    // not take it for a requirement of paths.
    let config = run(&mut engine, "flow.config", json!({"workspace": workspace}));
    assert_eq!(config["requirements"][0]["capability"], json!("http"));
    assert_eq!(config["requirements"][0]["no_unrecorded"], json!(false));
    assert_eq!(config["requirements"][0]["only_in"], json!([CLIENT]));
    // Choosing again adds a place to the one requirement.
    let id = counted(&mut engine, json!({"workspace": workspace}));
    let again = run(
        &mut engine,
        "flow.capabilities_promote",
        json!({"capabilities": id, "capability": "http", "sanctioned": ["web/**"]}),
    );
    assert_eq!(again["already"], json!("one way to call out over HTTP"));
    assert_eq!(again["requirement"]["only_in"], json!([CLIENT, "web/**"]));
    let rules = fs::read_to_string(tree.0.join(".drift/flow.toml")).unwrap();
    assert_eq!(rules.matches("[[require]]").count(), 1, "{rules}");
    assert_eq!(rules.matches("name = \"http\"").count(), 1, "{rules}");
}

#[test]
fn demoting_takes_the_requirement_out_and_says_its_debt_is_orphaned() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let id = counted(&mut engine, json!({"workspace": workspace}));
    run(
        &mut engine,
        "flow.capabilities_promote",
        json!({"capabilities": id, "capability": "http", "sanctioned": [CLIENT]}),
    );
    let demoted = run(
        &mut engine,
        "flow.capabilities_demote",
        json!({"workspace": workspace, "capability": "http"}),
    );
    assert_eq!(demoted["removed"], json!(["one way to call out over HTTP"]));
    assert_eq!(
        demoted["orphaned"].as_array().unwrap().len(),
        4,
        "{demoted}"
    );
    let rules = fs::read_to_string(tree.0.join(".drift/flow.toml")).unwrap();
    assert!(!rules.contains("[[require]]"), "{rules}");
    assert!(
        rules.contains("sanctioned = [\"app/net/client.py::request\"]"),
        "{rules}"
    );
    let found = checked(&mut engine, workspace);
    assert_eq!(found["broken"], json!([]), "{found}");
    assert_eq!(
        refused(
            &mut engine,
            "flow.capabilities_demote",
            json!({"workspace": workspace, "capability": "http"}),
        ),
        "no_requirement"
    );
}

#[test]
fn the_console_can_preview_and_freeze_callers_and_an_ambiguous_call_is_separate() {
    let tree = Tree::app();
    tree.write("shop/__init__.py", "");
    tree.write(
        "shop/config.py",
        "import os\ndef read_setting(key):\n    return os.environ.get(key)\n",
    );
    tree.write(
        "shop/legacy.py",
        "import os\ndef get_old_setting(key):\n    return os.getenv(key)\n",
    );
    tree.write(
        "shop/lookalike.py",
        "def get_old_setting(key):\n    return key\n",
    );
    tree.write(
        "shop/unclear.py",
        "def f():\n    return get_old_setting('A')\n",
    );
    let before =
        "from shop.legacy import get_old_setting\ndef job():\n    return get_old_setting('A')\n";
    tree.write("shop/jobs.py", before);
    let (mut engine, workspace) = tree.open();
    let census = counted(&mut engine, json!({"workspace":workspace}));
    let helper = "shop/legacy.py::get_old_setting";
    let mut args = json!({"capabilities":census,"capability":"config","sanctioned":["shop/config.py::read_setting"]});
    let proposal = run(&mut engine, "flow.capabilities_propose", args.clone());
    let option = proposal["legacy"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["helper"] == helper)
        .unwrap();
    assert_eq!(option["callers"], json!(["shop/jobs.py:3"]));
    assert_eq!(option["ambiguous"], json!(["shop/unclear.py:2"]));
    assert!(!tree.0.join(".drift/accepted.toml").exists());
    args["freeze"] = json!([helper]);
    let promoted = run(&mut engine, "flow.capabilities_promote", args);
    assert_eq!(promoted["wrote"]["flow"], true);
    tree.write(
        "shop/jobs.py",
        &before.replace(
            "return get_old_setting",
            "get_old_setting('B')\n    return get_old_setting",
        ),
    );
    let report = checked(&mut engine, workspace);
    let breaks = report["broken"].as_array().unwrap();
    assert_eq!(
        breaks
            .iter()
            .filter(|b| b["file"] == "shop/jobs.py" && b["would_block"] == true)
            .count(),
        1,
        "{breaks:?}"
    );
    assert!(
        breaks
            .iter()
            .any(|b| b["file"] == "shop/unclear.py" && b["uncertain"] == true),
        "{breaks:?}"
    );
}
