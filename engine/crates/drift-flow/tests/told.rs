//! What a language server said of who calls whom is taken before
//! imports and names: a call it placed is to where it said and
//! nowhere else, and a call it did not place is matched as it would
//! have been without it.

mod common;

use common::{files, lines};
use drift_flow::{Bounds, Place, Told, ToldCall, paths, paths_told};

const APP: &str = "\
def search():
    q = request.args
    return handler.go(q)
";
const FAST: &str = "def go(q):\n    db.execute(q)\n";
const SLOW: &str = "def go(q):\n    eval(q)\n\n\ndef read():\n    return input()\n";

fn at(line: u32, column: u32, end_column: u32) -> Place {
    Place {
        line,
        column,
        end_line: line,
        end_column,
    }
}

fn told(told: &[Told]) -> Vec<Vec<String>> {
    let files = files(&[("app.py", APP), ("fast.py", FAST), ("slow.py", SLOW)]);
    paths_told(&files, told, &Bounds::default())
        .paths
        .iter()
        .map(lines)
        .collect()
}

/// `search` in app.py, said to make `calls`.
fn search(calls: Vec<ToldCall>) -> Told {
    Told {
        file: "app.py".to_string(),
        function: at(0, 4, 10),
        calls,
    }
}

#[test]
fn a_call_a_server_placed_is_to_where_it_said() {
    // By name it is either `go`.
    assert_eq!(told(&[]).len(), 2);
    let files = files(&[("app.py", APP), ("fast.py", FAST), ("slow.py", SLOW)]);
    assert_eq!(
        paths_told(&files, &[], &Bounds::default()),
        paths(&files, &Bounds::default()),
        "with nothing said, as without"
    );
    // The server marks the name called, `go`, and says whose it is.
    let said = search(vec![ToldCall {
        at: at(2, 19, 21),
        to_file: "slow.py".to_string(),
        to: at(0, 4, 6),
    }]);
    assert_eq!(
        told(&[said]),
        [[
            "source app.py:2 Request in search",
            "calls go at app.py:3 (the server says)",
            "sink slow.py:2 Eval in go",
        ]]
    );
    // A server that gives all of a function, not its name, is
    // understood: the place is inside the function's name or at it.
    let whole = search(vec![ToldCall {
        at: at(2, 11, 21),
        to_file: "fast.py".to_string(),
        to: at(0, 4, 4),
    }]);
    assert_eq!(told(&[whole])[0][2], "sink fast.py:2 SQL in go");
}

#[test]
fn a_call_a_server_placed_outside_what_was_read_goes_nowhere() {
    for to_file in ["", "vendor/handler.py"] {
        let said = search(vec![ToldCall {
            at: at(2, 19, 21),
            to_file: to_file.to_string(),
            to: at(0, 4, 6),
        }]);
        assert_eq!(told(&[said]), Vec::<Vec<String>>::new(), "{to_file:?}");
    }
    // And one placed at what is not a function of the file it names.
    let said = search(vec![ToldCall {
        at: at(2, 19, 21),
        to_file: "slow.py".to_string(),
        to: at(2, 0, 0),
    }]);
    assert_eq!(told(&[said]), Vec::<Vec<String>>::new());
}

#[test]
fn what_a_server_did_not_place_or_was_not_asked_is_by_name() {
    // It was asked about `search` and placed another of its calls.
    let other = search(vec![ToldCall {
        at: at(1, 8, 20),
        to_file: "slow.py".to_string(),
        to: at(4, 4, 8),
    }]);
    assert_eq!(told(&[other]).len(), 2, "both `go`s, by name");
    // It was asked about a function that is not there, or a file that
    // was not read.
    let nowhere = Told {
        file: "app.py".to_string(),
        function: at(7, 4, 10),
        calls: Vec::new(),
    };
    let unread = Told {
        file: "gone.py".to_string(),
        function: at(0, 4, 10),
        calls: Vec::new(),
    };
    assert_eq!(told(&[nowhere, unread]).len(), 2);
}

#[test]
fn what_a_function_hands_back_goes_up_the_call_the_server_placed() {
    // `read` in slow.py reads what is typed; the server says `search`
    // calls it where it is written `handler.go`.
    let said = search(vec![ToldCall {
        at: at(2, 19, 21),
        to_file: "slow.py".to_string(),
        to: at(4, 4, 8),
    }]);
    let app = "\
def search():
    q = handler.go()
    eval(q)
";
    let files = files(&[("app.py", app), ("slow.py", SLOW)]);
    let said = Told {
        calls: vec![ToldCall {
            at: at(1, 16, 18),
            ..said.calls[0].clone()
        }],
        ..said
    };
    let found: Vec<Vec<String>> = paths_told(&files, &[said], &Bounds::default())
        .paths
        .iter()
        .map(lines)
        .collect();
    assert_eq!(
        found,
        [[
            "source slow.py:6 Typed in read",
            "returns to search at app.py:2 (the server says)",
            "sink app.py:3 Eval in search",
        ]]
    );
}
