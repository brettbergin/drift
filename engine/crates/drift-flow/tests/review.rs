//! What a person has said of a path: that it was looked at and is
//! fine, or that it needs fixing, with a note. A path is known again by
//! its fingerprint (the rule at each end and the functions it goes
//! through), so what was said of it holds while lines move about it.

mod common;

use common::found;
use drift_flow::{Found, Review, Reviews, Verdict, markdown, sarif};

const APP: &str = "\
def search():
    q = request.args.get('q')
    return run_query(q)
";
const DB: &str = "\
def run_query(q):
    cursor.execute(q)
";

fn one(sources: &[(&str, &str)]) -> Found {
    let found = found(sources);
    assert_eq!(found.paths.len(), 1, "{:?}", found.paths);
    found
}

#[test]
fn a_path_keeps_its_fingerprint_while_lines_move_about_it() {
    let before = one(&[("app.py", APP), ("db.py", DB)]);
    let fingerprint = &before.paths[0].fingerprint;
    assert_eq!(fingerprint.len(), 16, "{fingerprint}");
    assert!(
        fingerprint.chars().all(|c| c.is_ascii_hexdigit()),
        "{fingerprint}"
    );

    // Lines above it, and a line between its source and its call.
    let moved = "\
import os


def search():
    q = request.args.get('q')
    q = q.strip()
    return run_query(q)
";
    let after = one(&[("app.py", moved), ("db.py", &format!("\n\n{DB}"))]);
    assert_eq!(&after.paths[0].fingerprint, fingerprint);
}

#[test]
fn a_path_through_other_functions_or_to_another_rule_is_another_path() {
    let fingerprint = one(&[("app.py", APP), ("db.py", DB)]).paths[0]
        .fingerprint
        .clone();
    // The function it goes through is called something else.
    let renamed = one(&[
        ("app.py", &APP.replace("run_query", "run_it")),
        ("db.py", &DB.replace("run_query", "run_it")),
    ]);
    assert_ne!(renamed.paths[0].fingerprint, fingerprint);
    // The same functions, in another file.
    let elsewhere = one(&[("app.py", APP), ("store.py", DB)]);
    assert_ne!(elsewhere.paths[0].fingerprint, fingerprint);
    // The same functions, to another sink.
    let eval = one(&[
        ("app.py", APP),
        ("db.py", "def run_query(q):\n    eval(q)\n"),
    ]);
    assert_ne!(eval.paths[0].fingerprint, fingerprint);
}

#[test]
fn what_is_said_of_paths_is_written_and_read_back() {
    let mut reviews = Reviews::default();
    assert!(reviews.is_empty());
    let fine = Review {
        verdict: Verdict::Fine,
        note: "q is checked against a list first".into(),
    };
    assert!(reviews.set("00000000000000aa", "Request to SQL", Some(fine.clone())));
    assert!(
        !reviews.set("00000000000000aa", "Request to SQL", Some(fine.clone())),
        "saying it again changes nothing"
    );
    let fix = Review {
        verdict: Verdict::Fix,
        note: "a \"quoted\" note\non two lines".into(),
    };
    assert!(reviews.set("00000000000000bb", "Request to Eval", Some(fix.clone())));
    let text = reviews.text();
    assert!(text.starts_with('#'), "it says what it is: {text}");
    assert!(text.contains("Request to SQL"), "{text}");

    let read = Reviews::parse(&text).expect("what is written is read");
    assert_eq!(read.get("00000000000000aa"), Some(&fine));
    assert_eq!(read.get("00000000000000bb"), Some(&fix));
    assert_eq!(read.len(), 2);
    assert_eq!(read.text(), text, "written the same way each time");

    // Taken back.
    let mut fewer = read;
    assert!(fewer.set("00000000000000aa", "", None));
    assert!(!fewer.set("00000000000000aa", "", None));
    assert_eq!(fewer.get("00000000000000aa"), None);
    assert_eq!(fewer.len(), 1);
}

#[test]
fn a_file_that_is_wrong_says_so_and_an_empty_one_is_nothing_said() {
    assert!(Reviews::parse("").expect("empty").is_empty());
    assert!(Reviews::parse("[[path]]\nfingerprint = \"aa\"\nverdict = \"maybe\"\n").is_err());
    assert!(Reviews::parse("[[path]]\nverdict = \"fine\"\n").is_err());
    assert!(Reviews::parse("this is not toml =").is_err());
}

#[test]
fn what_was_said_is_put_on_the_paths_it_was_said_of() {
    let mut found = found(&[(
        "app.py",
        "def search():\n    cursor.execute(request.args['a'])\n    eval(request.form['b'])\n",
    )]);
    assert!(found.paths.len() >= 2);
    assert!(found.paths.iter().all(|path| path.review.is_none()));
    let sql = found
        .paths
        .iter()
        .find(|path| path.sink.rule == "SQL")
        .expect("a path to SQL")
        .fingerprint
        .clone();
    let mut reviews = Reviews::default();
    let fine = Review {
        verdict: Verdict::Fine,
        note: "parameterised".into(),
    };
    reviews.set(&sql, "Request to SQL", Some(fine.clone()));
    found.reviewed(&reviews);
    for path in &found.paths {
        if path.fingerprint == sql {
            assert_eq!(path.review.as_ref(), Some(&fine));
        } else {
            assert_eq!(path.review, None);
        }
    }
    // And taken off again.
    found.reviewed(&Reviews::default());
    assert!(found.paths.iter().all(|path| path.review.is_none()));
}

fn reviewed(verdict: Verdict, note: &str) -> Found {
    let mut found = one(&[("app.py", APP), ("db.py", DB)]);
    let mut reviews = Reviews::default();
    let fingerprint = found.paths[0].fingerprint.clone();
    reviews.set(
        &fingerprint,
        "Request to SQL",
        Some(Review {
            verdict,
            note: note.into(),
        }),
    );
    found.reviewed(&reviews);
    found
}

#[test]
fn a_report_says_what_was_said_of_each_path() {
    let fine = markdown(&reviewed(Verdict::Fine, "checked first"));
    assert!(
        fine.contains("\n## 1. Request to SQL\n\nReviewed: fine. checked first\n\nTrust"),
        "{fine}"
    );
    let fix = markdown(&reviewed(Verdict::Fix, ""));
    assert!(
        fix.contains("\n## 1. Request to SQL\n\nReviewed: needs fixing.\n\nTrust"),
        "{fix}"
    );
    let new = markdown(&one(&[("app.py", APP), ("db.py", DB)]));
    assert!(!new.contains("Reviewed"), "{new}");
}

#[test]
fn sarif_carries_each_path_s_fingerprint_and_a_fine_one_as_suppressed() {
    let result =
        |found: &Found| sarif(found, Some("/work"), "1.0.0")["runs"][0]["results"][0].clone();
    let new = result(&one(&[("app.py", APP), ("db.py", DB)]));
    let fingerprint = one(&[("app.py", APP), ("db.py", DB)]).paths[0]
        .fingerprint
        .clone();
    assert_eq!(
        new["partialFingerprints"]["driftFlow/v1"],
        fingerprint.as_str()
    );
    assert!(new.get("suppressions").is_none(), "{new}");

    let fine = result(&reviewed(Verdict::Fine, "checked first"));
    assert_eq!(
        fine["suppressions"],
        serde_json::json!([{"kind": "external", "status": "accepted", "justification": "checked first"}])
    );
    assert_eq!(fine["properties"]["review"], "fine");

    let fix = result(&reviewed(Verdict::Fix, "today"));
    assert!(fix.get("suppressions").is_none(), "{fix}");
    assert_eq!(fix["properties"]["review"], "needs fixing");
    assert_eq!(fix["properties"]["note"], "today");
}
