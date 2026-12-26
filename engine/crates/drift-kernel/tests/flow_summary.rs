//! Effect summaries, as commands: what each function of a folder
//! reaches through the functions it calls, taken off to one side, a
//! page at a time, and why one place has the effects it has. What
//! `drift-flow` works out is tested there; the app is its fixture
//! (`drift-flow/tests/apps/effects_graph`), read and never run.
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
            "drift-kernel-summary-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        copy(
            &checkout().join("engine/crates/drift-flow/tests/apps/effects_graph"),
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

/// Sums a folder up and waits for it: the summary's number.
fn summed(engine: &mut Engine, args: Value) -> u64 {
    let id = run(engine, "flow.summary_start", args)["summary"]
        .as_u64()
        .expect("a summary");
    run(engine, "flow.summary_wait", json!({"summary": id}));
    id
}

fn poll(engine: &mut Engine, mut args: Value, id: u64) -> Value {
    args["summary"] = json!(id);
    let polled = run(engine, "flow.summary_poll", args);
    assert_eq!(polled["done"], json!(true), "{polled}");
    assert_eq!(polled["phase"], json!("done"), "{polled}");
    assert_eq!(polled["problems"], json!([]), "{polled}");
    polled
}

/// Each function's effects on a line: `place effect sure|unsure depth`.
fn lines(polled: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    for function in polled["functions"].as_array().unwrap() {
        for effect in function["effects"].as_array().unwrap() {
            lines.push(format!(
                "{} {} {} {}",
                function["place"].as_str().unwrap(),
                effect["effect"].as_str().unwrap(),
                if effect["sure"] == json!(true) {
                    "sure"
                } else {
                    "unsure"
                },
                effect["depth"],
            ));
        }
    }
    lines
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line.as_str().unwrap())
        .collect()
}

#[test]
fn a_summary_counts_each_effect_and_lists_a_page_of_functions() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let id = summed(&mut engine, json!({"workspace": workspace}));
    let polled = poll(&mut engine, json!({}), id);
    assert_eq!(polled["files"], json!(13));
    assert_eq!(polled["read"], json!(13));
    assert_eq!(polled["truncated"], json!(false));
    assert_eq!(polled["unfinished"], json!([]));
    // Every function with a name, and the top of every file.
    assert_eq!(polled["places"], json!(48));
    assert_eq!(
        polled["counts"],
        json!([
            {"effect": "clock", "sure": 3, "unsure": 0},
            {"effect": "clock.sleep", "sure": 2, "unsure": 0},
            {"effect": "env", "sure": 1, "unsure": 0},
            {"effect": "fs.read", "sure": 3, "unsure": 1},
            {"effect": "fs.write", "sure": 3, "unsure": 2},
            {"effect": "net.http", "sure": 10, "unsure": 2},
            {"effect": "proc", "sure": 2, "unsure": 0},
            {"effect": "random", "sure": 0, "unsure": 1},
            {"effect": "random.secure", "sure": 2, "unsure": 0},
            {"effect": "stream", "sure": 3, "unsure": 0},
        ])
    );
    // The functions that reach anything, in the order of the files.
    assert_eq!(polled["total"], json!(32));
    assert_eq!(polled["offset"], json!(0));
    assert_eq!(polled["functions"].as_array().unwrap().len(), 32);
    let told = lines(&polled);
    assert_eq!(
        told[..4],
        [
            "app/api.py::profile net.http sure 2",
            "app/client.py::get net.http sure 1",
            "app/client.py::report net.http sure 2",
            "app/client.py::report stream sure 1",
        ]
    );
    // One of them: where it is, what it crosses the edge by, and who
    // calls it. No chain comes unless it is asked for.
    let fetch = polled["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|function| function["place"] == "app/doors.py::fetch")
        .expect("fetch");
    assert_eq!(
        *fetch,
        json!({
            "file": "app/doors.py",
            "function": "fetch",
            "place": "app/doors.py::fetch",
            "at": {"line": 7, "column": 4, "end_line": 7, "end_column": 9},
            "effects": [{"effect": "net.http", "sure": true, "depth": 0, "cut": false}],
            "crossings": [{"via": "urllib", "effect": "net.http", "sites": [0], "sure": 1}],
            "wrapper": true,
            "callers": 5,
            "unsure_callers": 3,
        })
    );
}

#[test]
fn a_poll_is_narrowed_by_file_by_effect_and_by_whether_it_is_sure() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let id = summed(&mut engine, json!({"workspace": workspace}));
    // A file, by its path from the folder or its whole path.
    let by_file = poll(&mut engine, json!({"file": "app/client.py"}), id);
    let expected = [
        "app/client.py::get net.http sure 1",
        "app/client.py::report net.http sure 2",
        "app/client.py::report stream sure 1",
    ];
    assert_eq!(lines(&by_file), expected);
    assert_eq!(by_file["total"], json!(2));
    let whole = tree.0.join("app/client.py");
    let by_whole = poll(&mut engine, json!({"file": whole}), id);
    assert_eq!(lines(&by_whole), expected);
    // An effect: only it is listed of each function that reaches it.
    let stream = poll(&mut engine, json!({"effect": "stream"}), id);
    assert_eq!(
        lines(&stream),
        [
            "app/client.py::report stream sure 1",
            "app/doors.py::log stream sure 0",
            "app/main.py stream sure 0",
        ]
    );
    // An effect's first name is all under it.
    let random = poll(&mut engine, json!({"effect": "random"}), id);
    assert_eq!(
        lines(&random),
        [
            "tools/pick.py::pick random unsure 0",
            "tools/pick.py::pick random.secure sure 1",
            "tools/random.py::choice random.secure sure 0",
        ]
    );
    // Only what is not sure.
    let unsure = poll(&mut engine, json!({"sure": false}), id);
    assert_eq!(
        lines(&unsure),
        [
            "app/conf.py::settings fs.read unsure 1",
            "app/doors.py::apply net.http unsure 1",
            "app/jobs.py::nightly net.http unsure 1",
            "app/service.py::tidy fs.write unsure 1",
            "app/stores.py::keep fs.write unsure 1",
            "tools/pick.py::pick random unsure 0",
        ]
    );
    let both = poll(
        &mut engine,
        json!({"effect": "net", "sure": false, "file": "app/jobs.py"}),
        id,
    );
    assert_eq!(lines(&both), ["app/jobs.py::nightly net.http unsure 1"]);
}

#[test]
fn a_poll_answers_a_page_at_a_time() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let id = summed(&mut engine, json!({"workspace": workspace}));
    let all = lines(&poll(&mut engine, json!({"effect": "net.http"}), id));
    assert_eq!(all.len(), 12);
    let first = poll(&mut engine, json!({"effect": "net.http", "limit": 5}), id);
    assert_eq!(first["total"], json!(12));
    assert_eq!(lines(&first), all[..5]);
    let second = poll(
        &mut engine,
        json!({"effect": "net.http", "limit": 5, "offset": 5}),
        id,
    );
    assert_eq!(second["offset"], json!(5));
    assert_eq!(lines(&second), all[5..10]);
    let last = poll(
        &mut engine,
        json!({"effect": "net.http", "limit": 5, "offset": 10}),
        id,
    );
    assert_eq!(lines(&last), all[10..]);
    let past = poll(&mut engine, json!({"offset": 100}), id);
    assert_eq!(past["functions"], json!([]));
    assert_eq!(past["total"], json!(32));
}

#[test]
fn a_poll_asked_for_chains_gives_each_as_steps_and_as_lines() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let id = summed(&mut engine, json!({"workspace": workspace}));
    let polled = poll(
        &mut engine,
        json!({"file": "app/api.py", "chains": true}),
        id,
    );
    let effect = &polled["functions"][0]["effects"][0];
    assert_eq!(effect["effect"], json!("net.http"));
    assert_eq!(effect["sure"], json!(true));
    assert_eq!(effect["depth"], json!(2));
    assert_eq!(
        strings(&effect["lines"]),
        [
            "app/api.py:6  profile calls client.get",
            "app/client.py:6  get calls fetch",
            "app/doors.py:9  fetch reaches urllib.request.urlopen: net.http",
        ]
    );
    assert_eq!(
        effect["chain"][0],
        json!({
            "file": "app/api.py",
            "function": "profile",
            "at": {"line": 5, "column": 11, "end_line": 5, "end_column": 21},
            "callee": "client.get",
            "text": "return client.get(\"/users/\" + user)",
            "indent": 4,
            "to_file": "app/client.py",
            "to": "get",
            "to_at": {"line": 4, "column": 4, "end_line": 4, "end_column": 7},
            "resolved": {"how": "import", "candidates": 1},
            "sure": true,
        })
    );
    assert_eq!(
        effect["door"],
        json!({
            "file": "app/doors.py",
            "function": "fetch",
            "effect": "net.http",
            "module": "urllib.request",
            "name": "urlopen",
            "at": {"line": 8, "column": 11, "end_line": 8, "end_column": 33},
            "text": "return urllib.request.urlopen(url)",
            "indent": 4,
            "call": true,
            "native": false,
            "sure": true,
        })
    );
}

#[test]
fn why_says_what_a_call_reaches_and_what_the_function_round_it_does() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let id = summed(&mut engine, json!({"workspace": workspace}));
    // `profile(user)`, in `show`.
    let why = run(
        &mut engine,
        "flow.why",
        json!({"summary": id, "file": "app/views.py", "line": 6, "column": 13}),
    );
    let call = &why["call"];
    assert_eq!(call["callee"], json!("profile"));
    assert_eq!(call["function"], json!("show"));
    assert_eq!(call["text"], json!("return profile(user)"));
    assert_eq!(call["door"], Value::Null);
    assert_eq!(call["effects"][0]["effect"], json!("net.http"));
    assert_eq!(call["effects"][0]["sure"], json!(true));
    assert_eq!(
        strings(&call["effects"][0]["lines"]),
        [
            "app/views.py:7  show calls profile",
            "app/api.py:6  profile calls client.get",
            "app/client.py:6  get calls fetch",
            "app/doors.py:9  fetch reaches urllib.request.urlopen: net.http",
        ]
    );
    assert_eq!(why["function"]["place"], json!("app/views.py::show"));
    assert_eq!(why["function"]["effects"][0]["depth"], json!(3));
    assert_eq!(why["function"]["callers"], json!(2));
    assert_eq!(why["truncated"], json!(false));

    // A call of a door is the effect itself. The file by its whole
    // path is the same file.
    let door = run(
        &mut engine,
        "flow.why",
        json!({"summary": id, "file": tree.0.join("app/doors.py"), "line": 8, "column": 30}),
    );
    assert_eq!(door["call"]["door"]["name"], json!("urlopen"));
    assert_eq!(door["call"]["effects"][0]["depth"], json!(0));
    assert_eq!(
        strings(&door["call"]["effects"][0]["lines"]),
        ["app/doors.py:9  fetch reaches urllib.request.urlopen: net.http"]
    );

    // A place that is no call: the function round it alone.
    let name = run(
        &mut engine,
        "flow.why",
        json!({"summary": id, "file": "app/client.py", "line": 8, "column": 5}),
    );
    assert_eq!(name["call"], Value::Null);
    assert_eq!(name["function"]["place"], json!("app/client.py::report"));
    let effects = name["function"]["effects"].as_array().unwrap();
    assert_eq!(effects.len(), 2);
    assert_eq!(
        strings(&effects[1]["lines"]),
        [
            "app/client.py:11  report calls log",
            "app/doors.py:22  log reaches print: stream",
        ]
    );
    // Only one effect of it.
    let one = run(
        &mut engine,
        "flow.why",
        json!({"summary": id, "file": "app/client.py", "line": 8, "column": 5, "effect": "stream"}),
    );
    assert_eq!(one["function"]["effects"].as_array().unwrap().len(), 1);

    // What is in no function is the top of its file.
    let top = run(
        &mut engine,
        "flow.why",
        json!({"summary": id, "file": "app/main.py", "line": 4, "column": 0}),
    );
    assert_eq!(top["function"]["function"], Value::Null);
    assert_eq!(top["function"]["place"], json!("app/main.py"));
    assert_eq!(top["call"]["effects"][0]["depth"], json!(4));

    // A call matched by its name alone says so.
    let unsure = run(
        &mut engine,
        "flow.why",
        json!({"summary": id, "file": "app/jobs.py", "line": 5, "column": 20}),
    );
    assert_eq!(unsure["call"]["effects"][0]["sure"], json!(false));
    assert_eq!(
        strings(&unsure["call"]["effects"][0]["lines"]),
        [
            "app/jobs.py:6  nightly calls worker.fetch (by name, not sure)",
            "app/doors.py:9  fetch reaches urllib.request.urlopen: net.http",
        ]
    );
}

#[test]
fn why_refuses_what_it_cannot_answer() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let id = summed(&mut engine, json!({"workspace": workspace}));
    assert_eq!(
        refused(
            &mut engine,
            "flow.why",
            json!({"summary": id + 100, "file": "app/api.py", "line": 0, "column": 0}),
        ),
        "no_such_summary"
    );
    assert_eq!(
        refused(
            &mut engine,
            "flow.why",
            json!({"summary": id, "file": "app/nowhere.py", "line": 0, "column": 0}),
        ),
        "no_such_place"
    );
    assert_eq!(
        refused(
            &mut engine,
            "flow.why",
            json!({"summary": id, "file": "app/api.py", "line": 900, "column": 0}),
        ),
        "no_such_place"
    );
    assert_eq!(
        refused(
            &mut engine,
            "flow.summary_poll",
            json!({"summary": id + 100})
        ),
        "no_such_summary"
    );
}

#[test]
fn a_folder_has_one_summary_and_a_cancelled_one_is_gone() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let first = summed(&mut engine, json!({"workspace": workspace}));
    let second = summed(&mut engine, json!({"workspace": workspace}));
    assert_ne!(first, second);
    assert_eq!(
        refused(&mut engine, "flow.summary_poll", json!({"summary": first})),
        "no_such_summary"
    );
    poll(&mut engine, json!({}), second);
    run(
        &mut engine,
        "flow.summary_cancel",
        json!({"summary": second}),
    );
    assert_eq!(
        refused(&mut engine, "flow.summary_poll", json!({"summary": second})),
        "no_such_summary"
    );
    assert_eq!(
        refused(&mut engine, "flow.summary_wait", json!({"summary": second})),
        "no_such_summary"
    );
}

#[test]
fn a_summary_is_of_the_files_as_they_are_when_it_is_started() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let id = summed(&mut engine, json!({"workspace": workspace}));
    let before = lines(&poll(&mut engine, json!({"file": "app/api.py"}), id));
    assert_eq!(before, ["app/api.py::profile net.http sure 2"]);
    tree.write(
        "app/api.py",
        "import time\n\n\ndef profile(user):\n    return time.time()\n",
    );
    // The summary that was made is as it was.
    let still = lines(&poll(&mut engine, json!({"file": "app/api.py"}), id));
    assert_eq!(still, before);
    let again = summed(&mut engine, json!({"workspace": workspace}));
    let after = lines(&poll(&mut engine, json!({"file": "app/api.py"}), again));
    assert_eq!(after, ["app/api.py::profile clock sure 0"]);
    // And what called it has what it has now.
    let show = lines(&poll(&mut engine, json!({"file": "app/views.py"}), again));
    assert_eq!(
        show,
        [
            "app/views.py::show clock sure 1",
            "app/views.py::both clock sure 2",
            "app/views.py::both net.http sure 1",
        ]
    );
}

#[test]
fn a_summary_keeps_chains_as_long_as_it_is_asked_and_says_what_was_cut() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let id = summed(&mut engine, json!({"workspace": workspace, "depth": 2}));
    let polled = poll(
        &mut engine,
        json!({"file": "app/views.py", "chains": true}),
        id,
    );
    assert_eq!(polled["truncated"], json!(true));
    let show = &polled["functions"][0]["effects"][0];
    assert_eq!(show["sure"], json!(false));
    assert_eq!(show["cut"], json!(true));
    assert_eq!(show["depth"], json!(3));
    assert_eq!(show["door"], Value::Null);
    assert_eq!(
        strings(&show["lines"]),
        [
            "app/views.py:7  show calls profile",
            "app/api.py:6  profile calls client.get",
            "and on to net.http, 3 calls away: further than is kept",
        ]
    );
}

#[test]
fn a_summary_takes_what_a_language_server_said_a_call_reaches() {
    let tree = Tree::app();
    let (mut engine, workspace) = tree.open();
    let calls = json!([{
        "path": tree.0.join("app/jobs.py"), "line": 5, "column": 20,
        "to": {"path": "app/doors.py", "line": 7, "column": 5},
    }]);
    let id = summed(&mut engine, json!({"workspace": workspace, "calls": calls}));
    let polled = poll(&mut engine, json!({"file": "app/jobs.py"}), id);
    assert_eq!(
        lines(&polled),
        [
            "app/jobs.py::nightly net.http sure 1",
            "app/jobs.py::mixed net.http sure 2",
        ]
    );
}
