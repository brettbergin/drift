//! Every write goes through it: a requirement with a sink `to` and no
//! `from` is about every call of the sink, whatever it is handed. Each
//! is to be handed what passed the mark. A call handed only what is
//! written out is not judged. What a function is handed is judged
//! where it is called from. Where drift cannot tell (a field, a name
//! from elsewhere), the break is said as uncertain. The programs are
//! in `tests/value`.

mod common;

use common::{JAVASCRIPT, PYTHON, read_with, reader};
use drift_flow::{Bounds, By, Catalog, File, HopKind, Project, Requirement, check};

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

fn files(names: &[&str]) -> Vec<File> {
    let python = reader("python", &format!("{PYTHON}{MORE}"));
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

fn every(through: Option<&str>, by: By) -> Requirement {
    Requirement {
        name: "Encrypted".to_string(),
        from: String::new(),
        to: "datastore".to_string(),
        through: through.map(str::to_string),
        by,
        ..Requirement::default()
    }
}

/// Each break, as where what the sink is handed comes from and the
/// sink, lines from 1, and `?` if drift cannot tell.
fn broken(names: &[&str], requirement: &Requirement) -> Vec<String> {
    check(
        &files(names),
        std::slice::from_ref(requirement),
        &Bounds::default(),
        &[],
    )
    .broken
    .iter()
    .map(|broken| {
        format!(
            "{}:{} to {}:{}{}",
            broken.path().expect("a path").source.file,
            broken.path().expect("a path").source.at.line + 1,
            broken.path().expect("a path").sink.file,
            broken.path().expect("a path").sink.at.line + 1,
            if broken.uncertain { " ?" } else { "" }
        )
    })
    .collect()
}

#[test]
fn an_unencrypted_save_breaks_it_and_an_encrypted_one_does_not() {
    // What a library makes of what was encrypted is still it
    // (`json.dumps(encrypt(row))`); what it makes of nothing
    // (`input()`) is from outside, and so is what a source reads.
    for by in [By::Value, By::Call] {
        assert_eq!(
            broken(&["every.py"], &every(Some("encrypt"), by)),
            [
                "every.py:1 to every.py:2",
                "every.py:24 to every.py:24",
                "every.py:28 to every.py:29"
            ],
            "{by:?}"
        );
    }
}

#[test]
fn with_no_mark_every_save_of_what_is_not_written_out_breaks_it() {
    assert_eq!(
        broken(&["every.py"], &every(None, By::Call)),
        [
            "every.py:1 to every.py:2",
            "every.py:10 to every.py:11",
            "every.py:14 to every.py:16",
            "every.py:19 to every.py:20",
            "every.py:24 to every.py:24",
            "every.py:28 to every.py:29"
        ]
    );
}

#[test]
fn what_a_function_is_handed_is_judged_where_it_is_called() {
    let found = check(
        &files(&["callers.py"]),
        &[every(Some("encrypt"), By::Value)],
        &Bounds::default(),
        &[],
    );
    // `signup` hands it what was encrypted; `import_users` does not.
    assert_eq!(found.broken.len(), 1, "{:?}", found.broken);
    let path = found.broken[0].path().expect("a path");
    assert_eq!(
        (path.source.at.line + 1, path.sink.at.line + 1),
        (9, 2),
        "{path:?}"
    );
    let hops: Vec<(HopKind, u32, Option<&str>)> = path
        .hops
        .iter()
        .map(|hop| (hop.kind, hop.at.line + 1, hop.to.as_deref()))
        .collect();
    assert_eq!(hops, [(HopKind::Calls, 11, Some("save_user"))]);
    assert_eq!(
        found.broken[0].said(),
        "Encrypted: handed here from callers.py:9 by calls, not as what encrypt made"
    );
}

#[test]
fn a_data_layer_is_handed_only_what_was_encrypted() {
    assert_eq!(
        broken(&["repo.py"], &every(Some("encrypt"), By::Value)),
        ["repo.py:9 to repo.py:10"]
    );
}

#[test]
fn a_mark_above_on_something_else_is_passed_by_call_only() {
    assert_eq!(
        broken(&["above.py"], &every(Some("encrypt"), By::Value)),
        ["above.py:1 to above.py:3"]
    );
    assert!(broken(&["above.py"], &every(Some("encrypt"), By::Call)).is_empty());
}

#[test]
fn what_drift_cannot_tell_is_said_as_uncertain() {
    // A field of `self`, a name from another file, and a function that
    // is handed on (`rows.map(on_row)`) rather than called.
    assert_eq!(
        broken(&["unsure.py"], &every(Some("encrypt"), By::Value)),
        [
            "unsure.py:6 to unsure.py:6 ?",
            "unsure.py:10 to unsure.py:10 ?",
            "unsure.py:14 to unsure.py:14 ?"
        ]
    );
}

#[test]
fn javascript_is_held_the_same() {
    assert_eq!(
        broken(&["every.js"], &every(Some("encrypt"), By::Value)),
        ["every.js:1 to every.js:2"]
    );
}

#[test]
fn a_folder_says_it_with_no_from() {
    let project = Project::parse(
        "[[require]]\nname = \"Encrypted\"\nto = \"datastore\"\nthrough = \"encrypt\"\nby = \"value\"\n",
    )
    .expect("it reads");
    assert_eq!(project.requirements(), [every(Some("encrypt"), By::Value)]);
    // No `from` names nothing that could be missing.
    let catalog = Catalog::parse(&format!("{PYTHON}{MORE}")).expect("it reads");
    assert!(
        every(Some("encrypt"), By::Value)
            .unknown(&[&catalog])
            .is_empty()
    );
}

#[test]
fn a_sink_handed_what_the_mark_made_beside_something_else_is_not_sure() {
    // `db.save(key, encrypt(row))`: the row was encrypted, and the key
    // beside it was not. Which of the two the requirement is about a
    // sink's `argument` says; without it drift cannot tell, and a write
    // that was encrypted is not said to be broken. With nothing the
    // mark made among them it is broken, and a name written out beside
    // what the mark made is fine.
    assert_eq!(
        broken(&["keyed.py"], &every(Some("encrypt"), By::Value)),
        ["keyed.py:2 to keyed.py:2 ?", "keyed.py:5 to keyed.py:6"]
    );
}
