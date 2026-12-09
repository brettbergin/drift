//! Through a mark by value (`by = "value"`): a path passes the mark
//! only if what its sink is handed is what the mark made, wrapped in
//! it (`db.save(encrypt(row))`) or put in a name that is then handed
//! on (`sealed = encrypt(row)`, then `db.save(sealed)`). A mark
//! called above the sink on something else is passed by call, the
//! usual, and not by value. The programs are in `tests/value`.

mod common;

use common::{JAVASCRIPT, PYTHON, read_with, reader};
use drift_flow::{Bounds, By, File, Project, Requirement, check};

const MORE: &str = r#"
[[sink]]
name = "Datastore"
kind = "datastore"
symbols = ["*.save", "*.put"]

[[mark]]
name = "Encryption"
kind = "encrypt"
symbols = ["encrypt", "*.encrypt"]
"#;

const PYTHON_MARKS: &str = r#"
[[mark]]
name = "Sealed handler"
kind = "encrypt"
query = '''
(decorated_definition
  (decorator (identifier) @d (#eq? @d "sealed"))
  definition: (function_definition) @mark)
'''
"#;

fn files(names: &[&str]) -> Vec<File> {
    let python = reader("python", &format!("{PYTHON}{MORE}{PYTHON_MARKS}"));
    let javascript = reader("javascript", &format!("{JAVASCRIPT}{MORE}"));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/value");
    names
        .iter()
        .map(|name| {
            let text = std::fs::read_to_string(dir.join(name)).expect("the program is there");
            let (language, reader) = if name.ends_with(".js") {
                ("javascript", &javascript)
            } else {
                ("python", &python)
            };
            File {
                path: (*name).to_string(),
                family: language.to_string(),
                facts: read_with(reader, language, &text),
            }
        })
        .collect()
}

fn requirement(by: By) -> Requirement {
    Requirement {
        name: "Sealed".to_string(),
        from: "request".to_string(),
        to: "datastore".to_string(),
        through: Some("encrypt".to_string()),
        by,
        ..Requirement::default()
    }
}

/// Where each path that breaks the requirement, by `by`, comes from
/// and goes to, lines from 1.
fn broken(names: &[&str], by: By) -> Vec<String> {
    check(&files(names), &[requirement(by)], &Bounds::default(), &[])
        .broken
        .iter()
        .map(|broken| {
            format!(
                "{}:{} to {}:{}",
                broken.path().expect("a path").source.file,
                broken.path().expect("a path").source.at.line + 1,
                broken.path().expect("a path").sink.file,
                broken.path().expect("a path").sink.at.line + 1
            )
        })
        .collect()
}

#[test]
fn a_mark_wrapped_around_what_the_sink_is_handed_is_passed() {
    assert!(broken(&["wrapped.py"], By::Value).is_empty());
    assert!(broken(&["wrapped.py"], By::Call).is_empty());
}

#[test]
fn what_a_mark_made_put_in_a_name_and_handed_on_is_passed() {
    assert!(broken(&["assigned.py"], By::Value).is_empty());
    assert!(broken(&["assigned.py"], By::Call).is_empty());
}

#[test]
fn a_mark_above_the_sink_on_something_else_is_passed_by_call_only() {
    assert_eq!(
        broken(&["positional.py"], By::Value),
        ["positional.py:2 to positional.py:4"]
    );
    assert!(broken(&["positional.py"], By::Call).is_empty());
}

#[test]
fn a_function_that_hands_back_what_the_mark_made_is_as_the_mark() {
    // `seal` hands back `encrypt(record)`: what it hands back is what
    // the mark made, handed on to `store` or straight to the sink.
    assert!(broken(&["helper.py"], By::Value).is_empty());
}

#[test]
fn what_is_handed_on_by_name_to_a_sink_elsewhere_is_followed() {
    // `create` encrypts, then hands `store` the row, not what was made.
    assert_eq!(
        broken(&["leaky.py"], By::Value),
        ["leaky.py:6 to leaky.py:2"]
    );
    assert!(broken(&["leaky.py"], By::Call).is_empty());
}

#[test]
fn a_mark_of_all_of_a_function_is_passed_by_call_even_by_value() {
    assert!(broken(&["decorated.py"], By::Value).is_empty());
    assert!(broken(&["decorated.py"], By::Call).is_empty());
}

#[test]
fn javascript_is_held_by_value_the_same() {
    assert_eq!(
        broken(&["handlers.js"], By::Value),
        ["handlers.js:11 to handlers.js:13"]
    );
    assert!(broken(&["handlers.js"], By::Call).is_empty());
}

#[test]
fn a_break_by_value_says_so() {
    let found = check(
        &files(&["positional.py"]),
        &[requirement(By::Value)],
        &Bounds::default(),
        &[],
    );
    assert_eq!(found.broken[0].by, By::Value);
    assert!(!found.broken[0].uncertain);
    assert_eq!(
        found.broken[0].said(),
        "Sealed: Request at positional.py:2 reaches here by calls, not as what encrypt made"
    );
}

#[test]
fn a_folder_says_by_value_and_by_call_is_the_usual() {
    let project = Project::parse(
        r#"
[[require]]
name = "Sealed"
from = "request"
to = "datastore"
through = "encrypt"
by = "value"

[[require]]
name = "Checked"
from = "request"
to = "sql"
through = "auth"
"#,
    )
    .expect("it reads");
    let by: Vec<By> = project.requirements().iter().map(|r| r.by).collect();
    assert_eq!(by, [By::Value, By::Call]);
    assert_eq!(
        Project::parse(
            "[[require]]\nname = \"x\"\nfrom = \"a\"\nto = \"b\"\nthrough = \"c\"\nby = \"values\"\n"
        ),
        Err(
            "the requirement \"x\" is by \"values\": it is by \"call\" or by \"value\"".to_string()
        )
    );
}
