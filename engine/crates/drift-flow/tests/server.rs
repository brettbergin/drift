//! Calls a language server worked out: where a call has the server's
//! answer, the hop is the one the server says, and names are not
//! guessed at for it.

mod common;

use common::{files, lines};
use drift_flow::{Bounds, Found, Known, Resolved, Spot, paths, paths_with};

const APP: &str = "\
def search():
    q = request.args.get('q')
    run(q)
";

/// Three functions named `run`: two reach a sink, one does not.
const RUNS: [(&str, &str); 3] = [
    ("a.py", "def run(q):\n    return q\n"),
    ("b.py", "def run(q):\n    cursor.execute(q)\n"),
    ("c.py", "def run(q):\n    cursor.execute(q)\n"),
];

fn folder() -> Vec<(&'static str, &'static str)> {
    let mut all = vec![("app.py", APP)];
    all.extend(RUNS);
    all
}

fn spot(file: &str, line: u32, column: u32) -> Spot {
    Spot {
        file: file.to_string(),
        line,
        column,
    }
}

/// The server's answer for the call of `run` in `app.py`.
fn run_goes_to(to: Option<Spot>) -> Known {
    Known {
        at: spot("app.py", 2, 4),
        to,
    }
}

fn look(known: &[Known]) -> Found {
    paths_with(&files(&folder()), &Bounds::default(), known)
}

#[test]
fn a_call_of_a_name_with_three_functions_goes_to_the_one_the_server_says() {
    let by_name = paths(&files(&folder()), &Bounds::default());
    assert_eq!(by_name.paths.len(), 2, "by name, both runs with a sink");

    let found = look(&[run_goes_to(Some(spot("c.py", 0, 4)))]);
    let told: Vec<Vec<String>> = found.paths.iter().map(lines).collect();
    assert_eq!(
        told,
        [[
            "source app.py:2 Request in search",
            "calls run at app.py:3 (the server)",
            "sink c.py:2 SQL in run",
        ]]
    );
    assert_eq!(
        found.paths[0].hops[0].resolved,
        Resolved::Server { candidates: 1 }
    );
}

#[test]
fn a_path_the_server_worked_out_is_trusted_more() {
    let by_name = paths(&files(&folder()), &Bounds::default());
    let found = look(&[run_goes_to(Some(spot("c.py", 0, 4)))]);
    let named = by_name
        .paths
        .iter()
        .find(|path| path.sink.file == "c.py")
        .expect("a path to c.py by name");
    assert!(
        found.paths[0].confidence > named.confidence,
        "{} is not more than {}",
        found.paths[0].confidence,
        named.confidence
    );
    assert!(found.paths[0].confidence >= 0.9);
}

#[test]
fn a_call_the_server_says_goes_out_of_the_folder_is_no_hop() {
    // Nowhere the server knows of.
    assert!(look(&[run_goes_to(None)]).paths.is_empty());
    // A file that is not one of those looked through: a library.
    let library = look(&[run_goes_to(Some(spot("/usr/lib/python3/run.py", 0, 4)))]);
    assert!(library.paths.is_empty());
}

#[test]
fn a_call_with_no_answer_is_followed_by_name_as_before() {
    // An answer about a call elsewhere changes nothing here.
    let found = look(&[Known {
        at: spot("b.py", 1, 4),
        to: None,
    }]);
    assert_eq!(found.paths.len(), 2);
    assert!(
        found
            .paths
            .iter()
            .all(|path| matches!(path.hops[0].resolved, Resolved::Name { candidates: 3, .. }))
    );
}
