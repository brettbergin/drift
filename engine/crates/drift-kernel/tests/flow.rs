//! Flow, as commands: a folder is looked through for the ways from a
//! source to a sink, off to one side, and asked how it is getting on.
//! What `drift-flow` finds is tested there; here, that the commands
//! read a folder as it is (with what is open and not saved as it is in
//! the editor, and the folder's own rules over the packs'), and hand
//! over and write out what was found.
//!
//! These need the packs' grammars built: `make grammars`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use drift_kernel::Engine;
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

/// The code a command refuses with.
fn refused(engine: &mut Engine, name: &str, args: Value) -> String {
    match engine.run(name, args) {
        Ok(answer) => panic!("{name} answered: {answer}"),
        Err(error) => error.code.to_string(),
    }
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A folder of files, gone when this is dropped.
struct Tree(PathBuf);

impl Tree {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "drift-kernel-flow-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let tree = Self(drift_buffer::file::real_path(&root).unwrap());
        for (path, text) in files {
            tree.write(path, text);
        }
        tree
    }

    fn write(&self, path: &str, text: &str) {
        let whole = self.0.join(path);
        fs::create_dir_all(whole.parent().unwrap()).unwrap();
        fs::write(whole, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap_or_default()
    }

    fn path(&self, path: &str) -> String {
        self.0
            .join(path.replace('/', std::path::MAIN_SEPARATOR_STR))
            .to_string_lossy()
            .into_owned()
    }

    /// Opens the folder in an engine that knows the packs, and waits
    /// for its files to be listed.
    fn open(&self) -> (Engine, u64) {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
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

const APP: &str = "\
from flask import request

import db


def search():
    q = request.args.get('q')
    return db.run_query(q)
";
const DB: &str = "\
def run_query(q):
    cursor.execute(q)
";

fn app() -> Tree {
    Tree::new(&[
        ("app.py", APP),
        ("store/db.py", DB),
        (
            "README.md",
            "# An app\n\nrequest.args and cursor.execute are words here.\n",
        ),
        ("build.zig", "pub fn main() void { execute(); }\n"),
    ])
}

/// Looks through the folder, waits, and gives what was found.
fn looked(engine: &mut Engine, workspace: u64, more: Value) -> Value {
    let mut args = json!({"workspace": workspace});
    for (key, value) in more.as_object().into_iter().flatten() {
        args[key] = value.clone();
    }
    let flow = run(engine, "flow.start", args)["flow"]
        .as_u64()
        .expect("a number");
    run(engine, "flow.wait", json!({"flow": flow}));
    let mut found = run(engine, "flow.poll", json!({"flow": flow}));
    found["flow"] = json!(flow);
    found
}

/// Each path found, as where it starts, each hop, and where it ends.
fn told(found: &Value) -> Vec<Vec<String>> {
    found["paths"]
        .as_array()
        .unwrap_or_else(|| panic!("paths: {found}"))
        .iter()
        .map(|path| {
            let end = |end: &Value| {
                format!(
                    "{}:{} {}",
                    end["file"].as_str().unwrap(),
                    end["at"]["line"],
                    end["rule"].as_str().unwrap()
                )
            };
            let mut lines = vec![end(&path["source"])];
            for hop in path["hops"].as_array().unwrap() {
                lines.push(format!(
                    "{} {} at {}:{}",
                    hop["kind"].as_str().unwrap(),
                    hop["to"].as_str().unwrap_or("-"),
                    hop["file"].as_str().unwrap(),
                    hop["at"]["line"]
                ));
            }
            lines.push(end(&path["sink"]));
            lines
        })
        .collect()
}

#[test]
fn a_folder_is_looked_through_and_what_is_found_is_handed_over_whole() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let found = looked(&mut engine, workspace, json!({}));
    assert_eq!(found["done"], true);
    assert_eq!(found["cancelled"], false);
    assert_eq!(found["truncated"], false);
    assert_eq!(found["problems"], json!([]));
    assert_eq!(
        found["files"], 2,
        "the two a catalog can read: excluding the Markdown and Zig files"
    );
    assert_eq!(found["read"], 2);
    assert_eq!(
        told(&found),
        [[
            "app.py:6 Flask request data",
            "calls run_query at app.py:7",
            "store/db.py:1 SQL execution"
        ]]
    );
    // All of a path: each end, each hop, how each was worked out, and
    // the line of each to show.
    let path = &found["paths"][0];
    assert_eq!(path["source"]["kind"], "request");
    assert_eq!(path["source"]["function"], "search");
    assert_eq!(path["source"]["function_at"]["line"], 5);
    assert_eq!(
        path["sink"]["function_at"],
        json!({"line": 0, "column": 4, "end_line": 0, "end_column": 13})
    );
    assert_eq!(path["source"]["text"], "q = request.args.get('q')");
    assert_eq!(
        path["source"]["at"],
        json!({"line": 6, "column": 8, "end_line": 6, "end_column": 20})
    );
    let hop = &path["hops"][0];
    assert_eq!(
        hop["text"], "return db.run_query(q)",
        "the line of the call, read from the file"
    );
    assert_eq!(
        (&hop["from"], &hop["to"], &hop["to_file"]),
        (&json!("search"), &json!("run_query"), &json!("store/db.py"))
    );
    assert_eq!(hop["resolved"], json!({"how": "import", "candidates": 1}));
    assert_eq!(hop["to_at"]["line"], 0);
    assert_eq!(path["sink"]["text"], "cursor.execute(q)");
    let trust = path["confidence"].as_f64().expect("a number");
    assert!((trust - 0.9).abs() < 0.001, "{trust}");
}

#[test]
fn while_it_is_looking_it_says_so_and_has_no_paths_yet_to_hand_over() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let flow = run(&mut engine, "flow.start", json!({"workspace": workspace}))["flow"]
        .as_u64()
        .expect("a number");
    // Whether it has finished by now or not, what it says holds together.
    let first = run(&mut engine, "flow.poll", json!({"flow": flow}));
    if first["done"] == false {
        assert_eq!(first["paths"], json!([]));
    }
    run(&mut engine, "flow.wait", json!({"flow": flow}));
    let last = run(&mut engine, "flow.poll", json!({"flow": flow}));
    assert_eq!(last["done"], true);
    assert_eq!(last["paths"].as_array().map(Vec::len), Some(1));
    // Asked again, it says the same: what was found is kept.
    assert_eq!(run(&mut engine, "flow.poll", json!({"flow": flow})), last);
}

#[test]
fn how_far_to_look_is_as_asked() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    assert!(told(&looked(&mut engine, workspace, json!({"depth": 0}))).is_empty());
    assert_eq!(
        told(&looked(&mut engine, workspace, json!({"depth": 1}))).len(),
        1
    );
    tree.write(
        "more.py",
        "def a():\n    eval(request.args['a'])\n    exec(request.args['b'])\n",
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
    let all = looked(&mut engine, workspace, json!({}));
    assert_eq!(told(&all).len(), 4);
    assert_eq!(all["truncated"], false);
    let some = looked(&mut engine, workspace, json!({"limit": 2}));
    assert_eq!(told(&some).len(), 2);
    assert_eq!(some["truncated"], true);
}

#[test]
fn what_is_open_and_not_saved_is_read_as_it_is_in_the_editor() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let opened = run(
        &mut engine,
        "doc.open",
        json!({"path": tree.path("app.py")}),
    );
    let doc = opened["id"].as_u64().expect("an id");
    // The call is taken out, and nothing is saved.
    let start = APP.find("db.run_query(q)").expect("the call") as u64;
    run(
        &mut engine,
        "edit.replace",
        json!({"doc": doc, "start": start, "end": start + "db.run_query(q)".len() as u64, "text": "render(q)"}),
    );
    assert!(
        told(&looked(&mut engine, workspace, json!({}))).is_empty(),
        "as the editor has it"
    );
    assert!(
        tree.read("app.py").contains("db.run_query(q)"),
        "the file is as it was"
    );
    run(&mut engine, "edit.undo", json!({"doc": doc}));
    assert_eq!(told(&looked(&mut engine, workspace, json!({}))).len(), 1);
}

#[test]
fn a_folders_own_rules_go_over_the_packs() {
    let tree = app();
    tree.write("app.py", "def handle(message):\n    audit(read_queue())\n");
    let (mut engine, workspace) = tree.open();
    assert!(
        told(&looked(&mut engine, workspace, json!({}))).is_empty(),
        "nothing a pack knows of"
    );

    // Marking a name writes the folder's file, and it is read.
    let marked = run(
        &mut engine,
        "flow.mark",
        json!({"workspace": workspace, "name": "read_queue", "as": "source"}),
    );
    assert_eq!(marked["path"], tree.path(".drift/flow.toml"));
    assert_eq!(marked["changed"], true);
    run(
        &mut engine,
        "flow.mark",
        json!({"workspace": workspace, "name": "audit", "as": "sink"}),
    );
    let written = tree.read(".drift/flow.toml");
    assert!(
        written.contains("[[source]]") && written.contains("[[sink]]"),
        "{written}"
    );
    assert_eq!(
        told(&looked(&mut engine, workspace, json!({}))),
        [["app.py:1 read_queue (marked)", "app.py:1 audit (marked)"]]
    );
    // Marked again, nothing is written.
    let again = run(
        &mut engine,
        "flow.mark",
        json!({"workspace": workspace, "name": "audit", "as": "sink"}),
    );
    assert_eq!(again["changed"], false);
    assert_eq!(tree.read(".drift/flow.toml"), written);

    // And it switches a pack's rules off.
    tree.write(".drift/flow.toml", "disable = [\"SQL execution\"]\n");
    tree.write("app.py", APP);
    assert!(told(&looked(&mut engine, workspace, json!({}))).is_empty());
}

#[test]
fn a_folders_rules_that_cannot_be_read_are_said_and_the_packs_still_apply() {
    let tree = app();
    tree.write(".drift/flow.toml", "[[sink]]\nname = \"Ours\"\n");
    let (mut engine, workspace) = tree.open();
    let found = looked(&mut engine, workspace, json!({}));
    assert_eq!(told(&found).len(), 1);
    let problems: Vec<&str> = found["problems"]
        .as_array()
        .expect("problems")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].starts_with(".drift/flow.toml: ") && problems[0].contains("kind"),
        "{problems:?}"
    );
    // A query of the folder's that is wrong is said too.
    tree.write(
        ".drift/flow.toml",
        "[[sink]]\nname = \"Ours\"\nkind = \"x\"\nlanguage = \"python\"\nquery = \"(no_such_thing) @sink\"\n",
    );
    let found = looked(&mut engine, workspace, json!({}));
    assert_eq!(told(&found).len(), 1);
    let said = found["problems"].to_string();
    assert!(
        said.contains("Ours") && said.contains("no_such_thing"),
        "{said}"
    );
}

#[test]
fn what_was_found_is_written_out_as_a_report_and_as_sarif() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let flow = looked(&mut engine, workspace, json!({}))["flow"]
        .as_u64()
        .expect("a number");
    let report = run(
        &mut engine,
        "flow.export",
        json!({"flow": flow, "format": "markdown"}),
    );
    let text = report["text"].as_str().expect("text");
    assert!(
        text.starts_with("# Flow: 1 path from a source to a sink\n"),
        "{text}"
    );
    assert!(text.contains("\n2. **Calls** `run_query`, `app.py:8`. By import: the function of that name in the file it is imported from.\n\n       return db.run_query(q)\n"), "{text}");

    let sarif = run(
        &mut engine,
        "flow.export",
        json!({"flow": flow, "format": "sarif"}),
    );
    let log: Value =
        serde_json::from_str(sarif["text"].as_str().expect("text")).expect("it is JSON");
    assert_eq!(log["version"], "2.1.0");
    let run_ = &log["runs"][0];
    assert_eq!(run_["tool"]["driver"]["version"], env!("CARGO_PKG_VERSION"));
    let root = run_["originalUriBaseIds"]["SRCROOT"]["uri"]
        .as_str()
        .expect("where the files are");
    assert!(
        root.starts_with("file:///") && root.ends_with('/'),
        "{root}"
    );
    assert_eq!(run_["results"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        run_["results"][0]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
        "store/db.py"
    );

    assert_eq!(
        refused(
            &mut engine,
            "flow.export",
            json!({"flow": flow, "format": "pdf"})
        ),
        "bad_arguments"
    );
}

#[test]
fn a_folder_is_looked_through_once_at_a_time_and_can_be_called_off() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let first = run(&mut engine, "flow.start", json!({"workspace": workspace}))["flow"]
        .as_u64()
        .expect("a number");
    let second = run(&mut engine, "flow.start", json!({"workspace": workspace}))["flow"]
        .as_u64()
        .expect("a number");
    assert_ne!(first, second);
    assert_eq!(
        refused(&mut engine, "flow.poll", json!({"flow": first})),
        "no_such_flow",
        "the one before is let go"
    );
    run(&mut engine, "flow.wait", json!({"flow": second}));
    run(&mut engine, "flow.cancel", json!({"flow": second}));
    for command in ["flow.poll", "flow.wait", "flow.cancel"] {
        assert_eq!(
            refused(&mut engine, command, json!({"flow": second})),
            "no_such_flow",
            "{command}"
        );
    }
    assert_eq!(
        refused(
            &mut engine,
            "flow.export",
            json!({"flow": second, "format": "sarif"})
        ),
        "no_such_flow"
    );
    assert_eq!(
        refused(&mut engine, "flow.start", json!({"workspace": 999_999})),
        "no_such_workspace"
    );
    assert_eq!(
        refused(
            &mut engine,
            "flow.mark",
            json!({"workspace": workspace, "name": "x", "as": "both"})
        ),
        "bad_arguments"
    );
    assert_eq!(
        refused(
            &mut engine,
            "flow.mark",
            json!({"workspace": workspace, "name": " ", "as": "sink"})
        ),
        "bad_arguments"
    );
    // A folder that is closed has nothing being looked for in it.
    let third = run(&mut engine, "flow.start", json!({"workspace": workspace}))["flow"]
        .as_u64()
        .expect("a number");
    run(
        &mut engine,
        "workspace.close",
        json!({"workspace": workspace}),
    );
    assert_eq!(
        refused(&mut engine, "flow.poll", json!({"flow": third})),
        "no_such_flow"
    );
}

#[test]
fn what_is_looked_for_can_be_asked() {
    let tree = app();
    tree.write(".drift/flow.toml", "disable = [\"Code evaluation\"]\n\n[[sink]]\nname = \"Ours\"\nkind = \"command\"\nsymbols = [\"run_shell\"]\n");
    let (mut engine, workspace) = tree.open();
    let catalog = run(&mut engine, "flow.catalog", json!({"workspace": workspace}));
    assert_eq!(catalog["problems"], json!([]));
    let languages = catalog["languages"].as_array().expect("languages");
    let packs: Vec<&str> = languages
        .iter()
        .filter_map(|language| language["pack"].as_str())
        .collect();
    assert_eq!(
        packs,
        [
            "bash",
            "c",
            "cpp",
            "csharp",
            "go",
            "java",
            "javascript",
            "kotlin",
            "php",
            "python",
            "ruby",
            "rust",
            "swift",
            "tsx",
            "typescript"
        ]
    );
    let language = |name: &str| {
        languages
            .iter()
            .find(|v| v["pack"] == name)
            .expect("listed pack")
    };
    let python = language("python");
    assert_eq!(python["family"], "python");
    let sinks: Vec<&str> = python["sinks"]
        .as_array()
        .expect("sinks")
        .iter()
        .filter_map(|rule| rule["name"].as_str())
        .collect();
    assert!(
        sinks.contains(&"SQL execution") && sinks.contains(&"Ours"),
        "{sinks:?}"
    );
    assert!(
        !sinks.contains(&"Code evaluation"),
        "switched off: {sinks:?}"
    );
    let flask = python["sources"]
        .as_array()
        .expect("sources")
        .iter()
        .find(|rule| rule["name"] == "Flask request data")
        .expect("flask");
    assert_eq!(
        (&flask["kind"], &flask["framework"]),
        (&json!("request"), &json!("flask"))
    );
    assert_eq!(language("typescript")["family"], "javascript");
    assert_eq!(language("ruby")["family"], "ruby");
    assert_eq!(language("rust")["family"], "rust");
}

#[test]
fn rules_a_folder_switches_off_are_listed_with_their_language_and_kind() {
    let tree = app();
    tree.write(".drift/flow.toml", "disable = [\"Code evaluation\"]\n");
    let (mut engine, workspace) = tree.open();
    let catalog = run(&mut engine, "flow.catalog", json!({"workspace": workspace}));
    let disabled = catalog["disabled"].as_array().expect("disabled");
    let python: Vec<&Value> = disabled
        .iter()
        .filter(|rule| rule["language"] == "python")
        .collect();
    assert_eq!(
        python,
        [
            &json!({"name": "Code evaluation", "language": "python", "kind": "eval",
                 "framework": null, "as": "sink"})
        ]
    );
    let (ruby, languages): (Vec<&str>, Vec<&str>) = disabled
        .iter()
        .filter_map(|rule| rule["language"].as_str())
        .partition(|language| *language == "ruby");
    assert_eq!(ruby, ["ruby"]);
    assert!(disabled.iter().any(|rule| rule==&json!({"name":"Code evaluation","language":"ruby","kind":"eval","framework":null,"as":"sink"})));
    assert_eq!(
        languages,
        ["bash", "javascript", "python", "tsx", "typescript"],
        "each language that has it, inherited or not"
    );
    // And a rule switched off is not one in force.
    let python = catalog["languages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["pack"] == "python")
        .expect("Python");
    assert!(
        !python["sinks"]
            .as_array()
            .expect("sinks")
            .iter()
            .any(|rule| rule["name"] == "Code evaluation")
    );
    // A folder that switches nothing off has none.
    tree.write(".drift/flow.toml", "");
    let catalog = run(&mut engine, "flow.catalog", json!({"workspace": workspace}));
    assert_eq!(catalog["disabled"], json!([]));
}

#[test]
fn a_mark_tied_to_one_definition_is_only_of_calls_to_it() {
    let tree = app();
    let text = "def audit(v):\n    pass\n\n\ndef handle(m):\n    audit(read_queue())\n";
    tree.write("app.py", text);
    tree.write("other.py", text);
    let (mut engine, workspace) = tree.open();
    run(
        &mut engine,
        "flow.mark",
        json!({"workspace": workspace, "name": "read_queue", "as": "source"}),
    );
    let marked = run(
        &mut engine,
        "flow.mark",
        json!({"workspace": workspace, "name": "audit", "as": "sink",
               "defined": {"file": "other.py", "line": 0}}),
    );
    assert_eq!(marked["changed"], true);
    assert_eq!(marked["defined"], true);
    let written = tree.read(".drift/flow.toml");
    assert!(written.contains("kind = \"marked\""), "{written}");
    assert!(written.contains("other.py"), "{written}");
    assert_eq!(
        told(&looked(&mut engine, workspace, json!({}))),
        [[
            "other.py:5 read_queue (marked)",
            "other.py:5 audit (marked at other.py:1)"
        ]],
        "the call in app.py is to app.py's audit, which is not marked"
    );
    // Marked again, nothing is written; and a mark of the name alone is
    // another rule, of every call of it.
    let again = run(
        &mut engine,
        "flow.mark",
        json!({"workspace": workspace, "name": "audit", "as": "sink",
               "defined": {"file": "other.py", "line": 0}}),
    );
    assert_eq!(again["changed"], false);
    let plain = run(
        &mut engine,
        "flow.mark",
        json!({"workspace": workspace, "name": "audit", "as": "sink"}),
    );
    assert_eq!(plain["defined"], false);
    let now = told(&looked(&mut engine, workspace, json!({})));
    assert!(
        now.contains(&vec![
            "app.py:5 read_queue (marked)".to_string(),
            "app.py:5 audit (marked)".to_string()
        ]),
        "the name alone is of app.py's call too: {now:?}"
    );
    // A definition is a file under the folder and a line.
    assert_eq!(
        refused(
            &mut engine,
            "flow.mark",
            json!({"workspace": workspace, "name": "audit", "as": "sink",
                   "defined": {"file": "../x.py", "line": 0}})
        ),
        "bad_arguments"
    );
}

#[test]
fn a_script_with_no_extension_is_read_by_what_its_first_line_runs() {
    let tree = app();
    tree.write(
        "bin/serve",
        "#!/usr/bin/env python3\nimport sys\n\n\ndef main():\n    eval(sys.argv[1])\n",
    );
    tree.write(
        "bin/start",
        "#!/usr/bin/env node\nfunction main() {\n  eval(process.argv[2]);\n}\n",
    );
    // Neither of these says it is a program a catalog knows.
    tree.write(
        "LICENSE",
        "request.args and eval(sys.argv) are words here.\n",
    );
    tree.write(
        "bin/build",
        "#!/usr/bin/awk -f\nBEGIN { system(ARGV[1]) }\n",
    );
    let (mut engine, workspace) = tree.open();
    let found = looked(&mut engine, workspace, json!({}));
    assert_eq!(found["problems"], json!([]));
    assert_eq!(
        found["files"], 4,
        "the two with names a catalog knows, and the two scripts: {found}"
    );
    assert_eq!(found["read"], 4);
    let mut all = told(&found);
    all.sort();
    assert_eq!(
        all,
        [
            vec![
                "app.py:6 Flask request data",
                "calls run_query at app.py:7",
                "store/db.py:1 SQL execution"
            ],
            vec!["bin/serve:5 Command line", "bin/serve:5 Code evaluation"],
            vec!["bin/start:2 Command line", "bin/start:2 Code evaluation"],
        ]
    );
}

#[test]
fn a_file_that_has_not_changed_is_not_read_through_again() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let first = looked(&mut engine, workspace, json!({}));
    assert_eq!((&first["read"], &first["parsed"]), (&json!(2), &json!(2)));
    assert_eq!(told(&first).len(), 1);

    // Nothing changed: what was found in each file the look before is
    // what is found now, and no file is parsed.
    let again = looked(&mut engine, workspace, json!({}));
    assert_eq!((&again["read"], &again["parsed"]), (&json!(2), &json!(0)));
    assert_eq!(again["paths"], first["paths"]);

    // One file changed on disk: that one is parsed, and what is found
    // is as the file is now.
    tree.write("store/db.py", "def run_query(q):\n    return q\n");
    let changed = looked(&mut engine, workspace, json!({}));
    assert_eq!(
        (&changed["read"], &changed["parsed"]),
        (&json!(2), &json!(1))
    );
    assert!(told(&changed).is_empty(), "the query is gone");
    tree.write("store/db.py", DB);
    let back = looked(&mut engine, workspace, json!({}));
    assert_eq!(back["parsed"], 1);
    assert_eq!(back["paths"], first["paths"]);

    // Text that is open and not saved is its own text: parsed when it
    // is first seen, and not again while it stays as it is.
    let doc = run(
        &mut engine,
        "doc.open",
        json!({"path": tree.path("app.py")}),
    )["id"]
        .as_u64()
        .expect("an id");
    let start = APP.find("db.run_query(q)").expect("the call") as u64;
    run(
        &mut engine,
        "edit.replace",
        json!({"doc": doc, "start": start, "end": start + "db.run_query(q)".len() as u64, "text": "render(q)"}),
    );
    let unsaved = looked(&mut engine, workspace, json!({}));
    assert_eq!(unsaved["parsed"], 1);
    assert!(told(&unsaved).is_empty());
    assert_eq!(looked(&mut engine, workspace, json!({}))["parsed"], 0);
    run(&mut engine, "edit.undo", json!({"doc": doc}));
    let undone = looked(&mut engine, workspace, json!({}));
    assert_eq!(undone["parsed"], 1);
    assert_eq!(undone["paths"], first["paths"]);
}

#[test]
fn what_was_read_before_is_judged_again_when_the_rules_change() {
    let tree = app();
    tree.write("app.py", "def handle(message):\n    audit(read_queue())\n");
    let (mut engine, workspace) = tree.open();
    assert!(told(&looked(&mut engine, workspace, json!({}))).is_empty());
    assert_eq!(looked(&mut engine, workspace, json!({}))["parsed"], 0);
    for (name, what) in [("read_queue", "source"), ("audit", "sink")] {
        run(
            &mut engine,
            "flow.mark",
            json!({"workspace": workspace, "name": name, "as": what}),
        );
    }
    // The files are as they were, and what is looked for in them is
    // not: what their trees said is judged by the rules as they are
    // now, and no file is read through again for rules by name.
    let marked = looked(&mut engine, workspace, json!({}));
    assert_eq!(marked["parsed"], 0);
    assert_eq!(
        told(&marked),
        [["app.py:1 read_queue (marked)", "app.py:1 audit (marked)"]]
    );
    assert_eq!(looked(&mut engine, workspace, json!({}))["parsed"], 0);
}

#[test]
fn a_folder_of_many_files_is_read_whole_and_in_the_order_of_its_paths() {
    // Enough files that they are read several at a time.
    let mut files: Vec<(String, String)> = Vec::new();
    for number in 0..120 {
        files.push((
            format!("routes/route_{number:03}.py"),
            format!(
                "from store.save_{number:03} import keep_{number:03}\n\n\ndef route_{number:03}():\n    keep_{number:03}(request.args)\n"
            ),
        ));
        files.push((
            format!("store/save_{number:03}.py"),
            format!("def keep_{number:03}(value):\n    cursor.execute(value)\n"),
        ));
    }
    let borrowed: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let tree = Tree::new(&borrowed);
    let (mut engine, workspace) = tree.open();
    let found = looked(&mut engine, workspace, json!({}));
    assert_eq!(found["problems"], json!([]));
    assert_eq!(
        (&found["files"], &found["read"], &found["parsed"]),
        (&json!(240), &json!(240), &json!(240))
    );
    let all = told(&found);
    assert_eq!(all.len(), 120);
    for (number, path) in all.iter().enumerate() {
        assert_eq!(
            path,
            &[
                format!("routes/route_{number:03}.py:4 Flask request data"),
                format!("calls keep_{number:03} at routes/route_{number:03}.py:4"),
                format!("store/save_{number:03}.py:1 SQL execution"),
            ],
            "each route's own, in the order of the routes"
        );
    }
    let again = looked(&mut engine, workspace, json!({}));
    assert_eq!(again["parsed"], 0);
    assert_eq!(again["paths"], found["paths"]);
}

#[test]
fn a_script_with_no_extension_is_read_by_its_shebang_line() {
    let tree = Tree::new(&[
        (
            "bin/deploy",
            "#!/usr/bin/env python3\nimport os\nimport sys\n\n\ndef main():\n    os.system(sys.argv[1])\n",
        ),
        (
            "bin/notes",
            "os.system(sys.argv[1]) is a line of words here\n",
        ),
        ("LICENSE", "MIT\n"),
    ]);
    let (mut engine, workspace) = tree.open();
    let found = looked(&mut engine, workspace, json!({}));
    assert_eq!(found["problems"], json!([]));
    assert_eq!(found["files"], 1, "the script, and not the words");
    assert_eq!(
        told(&found),
        [[
            "bin/deploy:6 Command line",
            "bin/deploy:6 Command execution"
        ]]
    );
}

#[test]
fn what_is_said_of_a_path_is_kept_in_the_folder_and_handed_over_with_it() {
    let tree = app();
    let (mut engine, workspace) = tree.open();
    let found = looked(&mut engine, workspace, json!({}));
    let path = &found["paths"][0];
    assert_eq!(path["review"], Value::Null, "nothing said yet");
    let fingerprint = path["fingerprint"]
        .as_str()
        .expect("a fingerprint")
        .to_string();

    let said = run(
        &mut engine,
        "flow.review",
        json!({"workspace": workspace, "fingerprint": fingerprint,
               "verdict": "fine", "note": "q is checked first",
               "title": "Flask request data to SQL execution"}),
    );
    assert_eq!(said["changed"], true);
    assert_eq!(said["path"], tree.path(".drift/flow-reviews.toml"));
    let file = tree.read(".drift/flow-reviews.toml");
    assert!(file.contains(&fingerprint), "{file}");
    assert!(file.contains("q is checked first"), "{file}");

    // The look that was made says so when asked again, without looking
    // again; and so does the next.
    let flow = found["flow"].as_u64().unwrap();
    let again = run(&mut engine, "flow.poll", json!({"flow": flow}));
    assert_eq!(
        again["paths"][0]["review"],
        json!({"verdict": "fine", "note": "q is checked first"})
    );
    let next = looked(&mut engine, workspace, json!({}));
    assert_eq!(next["paths"][0]["review"]["verdict"], "fine");
    let sarif = run(
        &mut engine,
        "flow.export",
        json!({"flow": next["flow"], "format": "sarif"}),
    );
    assert!(
        sarif["text"].as_str().unwrap().contains("\"suppressions\""),
        "{sarif}"
    );

    // Said again, nothing changes; taken back, it is gone.
    let same = run(
        &mut engine,
        "flow.review",
        json!({"workspace": workspace, "fingerprint": fingerprint,
               "verdict": "fine", "note": "q is checked first",
               "title": "Flask request data to SQL execution"}),
    );
    assert_eq!(same["changed"], false);
    let taken = run(
        &mut engine,
        "flow.review",
        json!({"workspace": workspace, "fingerprint": fingerprint, "verdict": null}),
    );
    assert_eq!(taken["changed"], true);
    let poll = run(&mut engine, "flow.poll", json!({"flow": next["flow"]}));
    assert_eq!(poll["paths"][0]["review"], Value::Null);

    // What is not a verdict, or a fingerprint, is refused.
    assert_eq!(
        refused(
            &mut engine,
            "flow.review",
            json!({"workspace": workspace, "fingerprint": fingerprint, "verdict": "maybe"}),
        ),
        "bad_arguments"
    );
    assert_eq!(
        refused(
            &mut engine,
            "flow.review",
            json!({"workspace": workspace, "fingerprint": "../x", "verdict": "fine"}),
        ),
        "bad_arguments"
    );
    // A file that cannot be read is not written over.
    tree.write(".drift/flow-reviews.toml", "this is not = = toml");
    assert_eq!(
        refused(
            &mut engine,
            "flow.review",
            json!({"workspace": workspace, "fingerprint": fingerprint, "verdict": "fine"}),
        ),
        "bad_reviews"
    );
    assert_eq!(
        tree.read(".drift/flow-reviews.toml"),
        "this is not = = toml"
    );
    let unread = run(&mut engine, "flow.poll", json!({"flow": next["flow"]}));
    assert!(
        unread["problems"]
            .as_array()
            .unwrap()
            .iter()
            .any(|problem| problem.as_str().unwrap().contains("flow-reviews.toml")),
        "{unread}"
    );
}

#[test]
fn one_function_can_be_asked_about_without_a_rule_what_reaches_it_and_where_it_goes() {
    let tree = app();
    tree.write(
        "app.py",
        &format!("{APP}\n\ndef other():\n    return db.run_query(input())\n"),
    );
    let (mut engine, workspace) = tree.open();
    // What reaches run_query: the caret is in its body.
    let reaches = looked(
        &mut engine,
        workspace,
        json!({"ask": {"what": "reaches", "file": "store/db.py", "line": 1, "column": 6}}),
    );
    assert_eq!(reaches["problems"], json!([]));
    assert_eq!(
        reaches["asked"],
        json!({"what": "reaches", "file": "store/db.py", "function": "run_query",
               "at": {"line": 0, "column": 4, "end_line": 0, "end_column": 13}})
    );
    let mut told_of = told(&reaches);
    told_of.sort();
    assert_eq!(
        told_of,
        vec![
            vec![
                "app.py:11 What is typed",
                "calls run_query at app.py:11",
                "store/db.py:0 run_query"
            ],
            vec![
                "app.py:6 Flask request data",
                "calls run_query at app.py:7",
                "store/db.py:0 run_query"
            ],
        ]
    );
    assert_eq!(reaches["paths"][0]["sink"]["text"], "def run_query(q):");
    assert_eq!(reaches["paths"][0]["sink"]["kind"], "here");

    // Where search goes: only from it, not from other.
    let goes = looked(
        &mut engine,
        workspace,
        json!({"ask": {"what": "goes", "file": "app.py", "line": 6, "column": 0}}),
    );
    assert_eq!(goes["asked"]["function"], "search");
    assert_eq!(
        told(&goes),
        vec![vec![
            "app.py:5 search",
            "calls run_query at app.py:7",
            "store/db.py:1 SQL execution"
        ]]
    );

    // Asked again by name after lines were written above it: the same
    // function, wherever it now is.
    tree.write("app.py", &format!("# a line\n# another\n{APP}"));
    let again = looked(
        &mut engine,
        workspace,
        json!({"ask": {"what": "goes", "file": "app.py", "line": 5, "column": 4, "name": "search"}}),
    );
    assert_eq!(again["asked"]["function"], "search");
    assert_eq!(again["asked"]["at"]["line"], 7);
    assert_eq!(again["paths"].as_array().unwrap().len(), 1);

    // No function there, or no such file: said, and nothing is found.
    let top = looked(
        &mut engine,
        workspace,
        json!({"ask": {"what": "reaches", "file": "app.py", "line": 0, "column": 0}}),
    );
    assert_eq!(top["paths"], json!([]));
    assert_eq!(top["asked"], Value::Null);
    assert_eq!(top["problems"].as_array().unwrap().len(), 1, "{top}");
    let nowhere = looked(
        &mut engine,
        workspace,
        json!({"ask": {"what": "reaches", "file": "nowhere.py", "line": 0, "column": 0}}),
    );
    assert_eq!(nowhere["paths"], json!([]));
    assert_eq!(nowhere["problems"].as_array().unwrap().len(), 1);
    assert_eq!(
        refused(
            &mut engine,
            "flow.start",
            json!({"workspace": workspace, "ask": {"what": "why", "file": "app.py", "line": 0, "column": 0}}),
        ),
        "bad_arguments"
    );
    // A look that asks nothing says so.
    let all = looked(&mut engine, workspace, json!({}));
    assert_eq!(all["asked"], Value::Null);
}

#[test]
fn ruby_controller_can_ask_where_a_parameter_goes_and_inspect_the_catalog() {
    let tree = Tree::new(&[
        (
            "items_controller.rb",
            "class ItemsController\n  def show\n    Files.load_item(params[:name])\n  end\nend\n",
        ),
        (
            "files.rb",
            "class Files\n  def self.load_item(name)\n    File.open(name)\n  end\nend\n",
        ),
    ]);
    let (mut engine, workspace) = tree.open();
    let config = run(&mut engine, "flow.catalog", json!({"workspace":workspace}));
    assert_eq!(config["problems"], json!([]));
    let ruby = config["languages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["pack"] == "ruby")
        .unwrap();
    assert!(
        ruby["sources"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "Rails request data")
    );
    assert!(
        ruby["sinks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "File path")
    );
    let goes = looked(
        &mut engine,
        workspace,
        json!({"ask":{"what":"goes","file":"items_controller.rb","line":2,"column":20}}),
    );
    assert_eq!(goes["paths"][0]["sink"]["file"], "files.rb", "{goes}");
    assert_eq!(goes["paths"][0]["sink"]["rule"], "File path");
}

#[test]
fn local_policy_is_visible_to_the_editor() {
    let tree = Tree::new(&[
        (
            ".drift/flow.toml",
            r#"
policy_version = 1
[[require]]
name = "team"
scope = "module"
root = "svc"
capability = "logging"
only_in = ["svc/out.py"]
"#,
        ),
        ("svc/jobs.py", "print('held')\n"),
        ("outside.py", "print('local')\n"),
    ]);
    let (mut engine, workspace) = tree.open();
    let config = run(&mut engine, "flow.config", json!({"workspace":workspace}));
    assert_eq!(config["requirements"][0]["scope"], "module");
    assert_eq!(config["requirements"][0]["root"], "svc");
    let id = run(&mut engine, "arch.start", json!({"workspace":workspace}))["check"].clone();
    run(&mut engine, "arch.wait", json!({"check":id}));
    let report = run(&mut engine, "arch.poll", json!({"check":id}));
    assert_eq!(report["requirements"][0]["scope"], "module");
    assert_eq!(report["requirements"][0]["root"], "svc");
    assert_eq!(report["requirements"][0]["broken"], 1);
}

#[test]
fn editor_reports_the_same_policy_evidence_and_threshold_as_the_gate() {
    let tree = Tree::new(&[
        (
            ".drift/flow.toml",
            r#"
policy_version = 1
[[require]]
name = "one client"
scope = "module"
root = "app"
capability = "http"
only_in = ["app/client.py::request"]
[check]
suspected = "block"
"#,
        ),
        (
            "app/possible.py",
            "import socket\ndef connect():\n    return socket.socket()\n",
        ),
        (
            "app/send.py",
            "import http.client\ndef send(host):\n    return http.client.HTTPSConnection(host)\n",
        ),
        (
            "app/unresolved.py",
            "import http.client\ndef make(name, host):\n    return getattr(http.client, name)(host)\n",
        ),
    ]);
    let (mut engine, workspace) = tree.open();
    let check = run(&mut engine, "arch.start", json!({"workspace":workspace}))["check"].clone();
    run(&mut engine, "arch.wait", json!({"check":check}));
    let result = run(&mut engine, "arch.poll", json!({"check":check}));
    let broken = result["broken"].as_array().unwrap();
    assert_eq!(broken.len(), 3, "{result}");
    for (file, kind, blocks) in [
        ("app/possible.py", "suspected", true),
        ("app/send.py", "confirmed", true),
        ("app/unresolved.py", "unknown", false),
    ] {
        let record = broken.iter().find(|r| r["file"] == file).unwrap();
        let evidence = &record["evidence"];
        assert_eq!(evidence["rule_id"], "one client");
        assert_eq!(evidence["scope"], "module");
        assert_eq!(evidence["confidence"], kind);
        assert_eq!(evidence["locations"][0]["line"], 3);
        assert_eq!(evidence["example"], "app/client.py::request");
        assert_eq!(record["would_block"], blocks);
    }
}
