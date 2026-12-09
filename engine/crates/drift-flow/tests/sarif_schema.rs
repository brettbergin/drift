//! What flow writes out as SARIF, held to the SARIF 2.1.0 schema as
//! OASIS publishes it (`tests/schemas`, with where it is from).
//!
//! The schema is JSON Schema draft 4, and what checks a log against
//! it is `schemas/check.rs`, small: it knows every word that schema
//! uses and refuses a schema that uses one it does not know, so nothing
//! is passed over. That it does catch what is wrong is tested first.

mod common;

use common::{app_told, real, root, under};
use drift_flow::{Bounds, Found, paths, sarif};
use serde_json::{Value, json};

#[path = "schemas/check.rs"]
mod check;

use check::problems;

const APP: &str = "\
def search():
    q = request.args.get('q')
    return run(q)


def run(q):
    cursor.execute(q)
    eval(q)
";

fn found(sources: &[(&str, &str)]) -> Found {
    let mut found = paths(&real(sources), &Bounds::default());
    found.show(|_, line| Some(format!("line {line}")));
    found
}

#[test]
fn the_check_catches_what_the_schema_does_not_allow() {
    let good = sarif(&found(&[("app.py", APP)]), Some("/work/app"), "1.2.3");
    assert_eq!(problems(&good), Vec::<String>::new());
    assert_eq!(good["runs"][0]["results"].as_array().map(Vec::len), Some(2));

    // Each of these is a log a reader of SARIF would refuse, and is
    // refused here for that.
    let spoiled = |spoil: &dyn Fn(&mut Value)| {
        let mut log = good.clone();
        spoil(&mut log);
        problems(&log)
    };
    let one = |said: Vec<String>, wanted: &str| {
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains(wanted), "{said:?}");
    };
    one(
        spoiled(&|log| {
            log["runs"][0]["results"][0]
                .as_object_mut()
                .expect("a result")
                .remove("message");
        }),
        "/runs/0/results/0: has no message",
    );
    one(
        spoiled(&|log| log["runs"][0]["results"][1]["level"] = json!("grave")),
        "/runs/0/results/1/level: \"grave\" is not one of",
    );
    one(
        spoiled(&|log| {
            log["runs"][0]["results"][0]["locations"][0]["physicalLocation"]["region"]["startLine"] =
                json!(0);
        }),
        "region/startLine: 0 is past the minimum 1",
    );
    one(
        spoiled(&|log| log["runs"][0]["results"][0]["ruleIndex"] = json!("0")),
        "/runs/0/results/0/ruleIndex: is not \"integer\"",
    );
    one(
        spoiled(&|log| log["runs"][0]["tool"]["driver"]["rules"][0]["confidence"] = json!(1)),
        "/runs/0/tool/driver/rules/0: confidence is not a word of SARIF's",
    );
    one(
        spoiled(&|log| log["runs"][0]["columnKind"] = json!("utf8")),
        "/runs/0/columnKind",
    );
    one(
        spoiled(&|log| {
            log["runs"][0]["originalUriBaseIds"]["SRCROOT"]["uri"] = json!("not an address");
        }),
        "/runs/0/originalUriBaseIds/SRCROOT/uri",
    );
    one(spoiled(&|log| log["version"] = json!("2.0.0")), "/version");
    let rules_twice = spoiled(&|log| {
        let rule = log["runs"][0]["tool"]["driver"]["rules"][0].clone();
        log["runs"][0]["tool"]["driver"]["rules"]
            .as_array_mut()
            .expect("rules")
            .push(rule);
    });
    one(rules_twice, "/runs/0/tool/driver/rules/2: is there twice");
    assert!(!spoiled(&|log| log["runs"] = json!({})).is_empty());
    assert!(
        !spoiled(&|log| {
            log.as_object_mut().expect("a log").remove("runs");
        })
        .is_empty()
    );
}

#[test]
fn what_is_written_out_of_every_fixture_app_is_sarif_as_the_schema_has_it() {
    let apps = root().join("engine/crates/drift-flow/tests/apps");
    for name in [
        "flask/vulnerable",
        "flask/fixed",
        "express/vulnerable",
        "express/fixed",
        "nethttp/vulnerable",
        "axum/vulnerable",
        "script/vulnerable",
    ] {
        let files = under(&apps.join(name));
        let sources: Vec<(&str, &str)> = files
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str()))
            .collect();
        let found = found(&sources);
        assert_eq!(found.paths.len(), app_told(name).len());
        for root in [Some("/work/the app"), None] {
            let log = sarif(&found, root, "0.0.1");
            assert_eq!(
                log["runs"][0]["results"].as_array().map(Vec::len),
                Some(found.paths.len())
            );
            assert_eq!(problems(&log), Vec::<String>::new(), "{name}, in {root:?}");
        }
    }
}

#[test]
fn awkward_names_and_a_look_cut_short_are_still_sarif() {
    // A file's name with what an address cannot hold, a function with
    // no name, the top of a file, and a hop with no line to show.
    let app = "\
import os

q = input()
eval(q)
handle = lambda value: os.system(value)


def search():
    return handle(request.args)
";
    let mut found = paths(
        &real(&[
            ("my app/caf\u{e9} #1/a+b [x].py", app),
            ("\u{65e5}\u{672c}.py", APP),
        ]),
        &Bounds::default(),
    );
    assert!(found.paths.len() >= 3, "{}", found.paths.len());
    found.truncated = true;
    for root in [
        Some("/work/the app"),
        Some("/Users/caf\u{e9}/a folder #2/"),
        Some("relative/folder"),
        None,
    ] {
        let log = sarif(&found, root, "12.0.0-beta.1+build");
        assert_eq!(problems(&log), Vec::<String>::new(), "in {root:?}");
    }
    // And nothing found at all.
    let log = sarif(&Found::default(), Some("/work"), "0.0.1");
    assert_eq!(problems(&log), Vec::<String>::new());
}

#[test]
fn what_was_said_of_paths_is_still_sarif() {
    use drift_flow::{Review, Reviews, Verdict};
    let mut found = found(&[("app.py", APP)]);
    assert!(!found.paths.is_empty());
    let mut reviews = Reviews::default();
    for (path, (verdict, note)) in found.paths.iter().zip([
        (Verdict::Fine, "checked against a list"),
        (Verdict::Fix, ""),
        (Verdict::Fine, ""),
    ]) {
        reviews.set(
            &path.fingerprint,
            "",
            Some(Review {
                verdict,
                note: note.into(),
            }),
        );
    }
    found.reviewed(&reviews);
    let log = sarif(&found, Some("/work/app"), "1.2.3");
    assert!(
        log["runs"][0]["results"][0].get("suppressions").is_some(),
        "{log}"
    );
    assert_eq!(problems(&log), Vec::<String>::new());
}
