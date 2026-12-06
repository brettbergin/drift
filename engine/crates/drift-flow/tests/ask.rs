//! Asking about one function without writing a rule: what reaches it
//! (it is the one sink), or where what it has goes (it is the one
//! source).

mod common;

use common::files;
use drift_flow::{Asked, Bounds, ask, function_at, function_named, paths};

const APP: &str = "\
def search():
    q = request.args.get('q')
    return find(q)

def find(q):
    audit(q)
    return run_query(q)

def audit(q):
    eval(q)

def idle():
    return 1
";
const DB: &str = "\
def run_query(q):
    cursor.execute(q)
";

/// The byte `text` starts at in `source`.
fn byte(source: &str, text: &str) -> usize {
    source.find(text).unwrap_or_else(|| panic!("no {text:?}"))
}

/// Each path as `source rule > function > ... > sink rule`.
fn said(found: &drift_flow::Found) -> Vec<String> {
    let mut said: Vec<String> = found
        .paths
        .iter()
        .map(|path| {
            let mut parts = vec![path.source.rule.clone()];
            parts.push(path.source.function.clone().unwrap_or_default());
            parts.extend(
                path.hops
                    .iter()
                    .map(|hop| hop.to.clone().unwrap_or_default()),
            );
            parts.push(path.sink.rule.clone());
            parts.join(" > ")
        })
        .collect();
    said.sort();
    said
}

#[test]
fn the_function_a_place_is_in_is_the_innermost_and_one_is_found_again_by_its_name() {
    let files = files(&[("app.py", APP)]);
    let file = &files[0];
    let find = function_at(file, byte(APP, "audit(q)\n    return")).expect("in find");
    assert_eq!(file.facts.functions[find].name, "find");
    assert_eq!(
        function_at(file, byte(APP, "def find")),
        Some(find),
        "on its first line"
    );
    assert_eq!(function_at(file, APP.len() + 10), None);
    let nested = "def outer():\n    def inner():\n        pass\n    return inner\n\nx = 1\n";
    let files = common::files(&[("n.py", nested)]);
    let inner = function_at(&files[0], byte(nested, "pass")).unwrap();
    assert_eq!(files[0].facts.functions[inner].name, "inner");
    assert_eq!(
        function_at(&files[0], byte(nested, "x = 1")),
        None,
        "the top of a file is no function"
    );

    // By name, the one nearest the line it was on.
    let twice = "def run():\n    pass\n\n\ndef other():\n    pass\n\n\ndef run():\n    pass\n";
    let files = common::files(&[("t.py", twice)]);
    let first = function_named(&files[0], "run", 1).unwrap();
    let second = function_named(&files[0], "run", 7).unwrap();
    assert_ne!(first, second);
    assert_eq!(files[0].facts.functions[second].at.line, 8);
    assert_eq!(function_named(&files[0], "nowhere", 0), None);
}

#[test]
fn what_reaches_a_function_is_every_way_from_a_source_to_it_and_nothing_else() {
    let mut files = files(&[("app.py", APP), ("db.py", DB)]);
    let find = function_at(&files[0], byte(APP, "audit(q)\n    return")).unwrap();
    let of = ask(&mut files, 0, find, Asked::Reaches, "def find(q):");
    assert_eq!(of.name, "find");
    assert_eq!(of.at.line, 4);
    let found = paths(&files, &Bounds::default());
    assert_eq!(said(&found), vec!["Request > search > find > find"]);
    let path = &found.paths[0];
    assert_eq!(path.sink.kind, "here");
    assert_eq!(path.sink.file, "app.py");
    assert_eq!(path.sink.at.line, 4, "at the function's name");
    assert_eq!(path.sink.text, "def find(q):");
    assert_eq!(path.sink.function.as_deref(), Some("find"));

    // A function nothing reaches.
    let mut files = common::files(&[("app.py", APP), ("db.py", DB)]);
    let idle = function_at(&files[0], byte(APP, "return 1")).unwrap();
    ask(&mut files, 0, idle, Asked::Reaches, "");
    assert!(paths(&files, &Bounds::default()).paths.is_empty());
}

#[test]
fn where_a_function_goes_is_every_way_from_it_to_a_sink_and_no_other_source_counts() {
    let mut files = files(&[("app.py", APP), ("db.py", DB)]);
    let find = function_at(&files[0], byte(APP, "audit(q)\n    return")).unwrap();
    let of = ask(&mut files, 0, find, Asked::Goes, "def find(q):");
    assert_eq!(of.name, "find");
    let found = paths(&files, &Bounds::default());
    assert_eq!(
        said(&found),
        vec![
            "find > find > audit > Eval",
            "find > find > run_query > SQL"
        ],
        "down its calls, and not from search's request"
    );
    let path = &found.paths[0];
    assert_eq!(path.source.kind, "here");
    assert_eq!(path.source.at.line, 4);
    assert_eq!(path.source.function.as_deref(), Some("find"));

    // A sink written in the function itself is reached in no hops.
    let mut files = common::files(&[("app.py", APP)]);
    let audit = function_at(&files[0], byte(APP, "eval(q)")).unwrap();
    ask(&mut files, 0, audit, Asked::Goes, "");
    assert_eq!(
        said(&paths(&files, &Bounds::default())),
        vec!["audit > audit > Eval"]
    );
}
