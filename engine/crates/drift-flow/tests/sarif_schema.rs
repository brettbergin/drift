//! What flow writes out as SARIF, held to the SARIF 2.1.0 schema as
//! OASIS publishes it (`tests/schemas`, with where it is from).
//!
//! The schema is JSON Schema draft 4, and what checks a log against
//! it is here, small: it knows every word that schema uses and
//! refuses a schema that uses one it does not know, so nothing is
//! passed over. That it does catch what is wrong is tested first.

mod common;

use common::{app_told, real, root, under};
use drift_flow::{Bounds, Found, paths, sarif};
use regex::Regex;
use serde_json::{Value, json};

fn schema() -> Value {
    let path = root().join("engine/crates/drift-flow/tests/schemas/sarif-schema-2.1.0.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|why| panic!("{path:?}: {why}"));
    serde_json::from_str(&text).expect("the schema is JSON")
}

/// The words of a schema that say nothing about whether a value fits.
const SAID_OF_THE_SCHEMA: &[&str] = &[
    "$schema",
    "id",
    "title",
    "description",
    "default",
    "definitions",
];

fn is_a(kind: &str, value: &Value) -> bool {
    match kind {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "number" => value.is_number(),
        "integer" => {
            value.is_i64() || value.is_u64() || value.as_f64().is_some_and(|n| n.fract() == 0.0)
        }
        other => panic!("the schema has a type this does not know: {other}"),
    }
}

/// Whether `text` is what `format` asks for, as far as is checked: an
/// address has a scheme, a reference to one has no space in it, and a
/// time is a date, a `T`, and a time.
fn formatted(format: &str, text: &str) -> bool {
    let fits = |pattern: &str| Regex::new(pattern).expect("a pattern").is_match(text);
    match format {
        "uri" => fits(r"^[A-Za-z][A-Za-z0-9+.-]*:[^\s]*$"),
        "uri-reference" => fits(r"^[^\s]*$"),
        "date-time" => {
            fits(r"^\d{4}-\d{2}-\d{2}[Tt]\d{2}:\d{2}:\d{2}(\.\d+)?([Zz]|[+-]\d{2}:\d{2})$")
        }
        other => panic!("the schema has a format this does not know: {other}"),
    }
}

/// Everything about `value`, which is at `at`, that `schema` does not
/// allow. `whole` is the schema `schema` is part of, which its `$ref`s
/// are into.
fn wrong(whole: &Value, schema: &Value, value: &Value, at: &str, said: &mut Vec<String>) {
    let schema = schema.as_object().expect("a schema is an object");
    for (word, rule) in schema {
        match word.as_str() {
            word if SAID_OF_THE_SCHEMA.contains(&word) => {}
            "$ref" => {
                let name = rule
                    .as_str()
                    .and_then(|to| to.strip_prefix("#/definitions/"))
                    .unwrap_or_else(|| panic!("a $ref this does not follow: {rule}"));
                let to = &whole["definitions"][name];
                assert!(to.is_object(), "the schema has no definition {name}");
                wrong(whole, to, value, at, said);
            }
            "type" => {
                let fits = match rule {
                    Value::String(kind) => is_a(kind, value),
                    Value::Array(kinds) => kinds
                        .iter()
                        .any(|kind| is_a(kind.as_str().expect("a type"), value)),
                    _ => panic!("a type that is neither a name nor a list"),
                };
                if !fits {
                    said.push(format!("{at}: is not {rule}"));
                }
            }
            "enum" => {
                if !rule.as_array().expect("a list").contains(value) {
                    said.push(format!("{at}: {value} is not one of {rule}"));
                }
            }
            "required" => {
                if let Some(fields) = value.as_object() {
                    for name in rule.as_array().expect("a list") {
                        let name = name.as_str().expect("a name");
                        if !fields.contains_key(name) {
                            said.push(format!("{at}: has no {name}"));
                        }
                    }
                }
            }
            "properties" => {
                if let Some(fields) = value.as_object() {
                    for (name, of) in rule.as_object().expect("an object") {
                        if let Some(field) = fields.get(name) {
                            wrong(whole, of, field, &format!("{at}/{name}"), said);
                        }
                    }
                }
            }
            "additionalProperties" => {
                if let Some(fields) = value.as_object() {
                    let known = schema.get("properties").and_then(Value::as_object);
                    for (name, field) in fields {
                        if known.is_some_and(|known| known.contains_key(name)) {
                            continue;
                        }
                        match rule {
                            Value::Bool(true) => {}
                            Value::Bool(false) => {
                                said.push(format!("{at}: {name} is not a word of SARIF's"));
                            }
                            of => wrong(whole, of, field, &format!("{at}/{name}"), said),
                        }
                    }
                }
            }
            "items" => {
                if let Some(items) = value.as_array() {
                    assert!(rule.is_object(), "items that are a list are not checked");
                    for (index, item) in items.iter().enumerate() {
                        wrong(whole, rule, item, &format!("{at}/{index}"), said);
                    }
                }
            }
            "minItems" => {
                if let Some(items) = value.as_array()
                    && (items.len() as u64) < rule.as_u64().expect("a count")
                {
                    said.push(format!("{at}: has fewer than {rule} items"));
                }
            }
            "uniqueItems" => {
                if let Some(items) = value.as_array()
                    && rule == &Value::Bool(true)
                {
                    for (index, item) in items.iter().enumerate() {
                        if items[..index].contains(item) {
                            said.push(format!("{at}/{index}: is there twice"));
                        }
                    }
                }
            }
            "minimum" | "maximum" => {
                if let Some(number) = value.as_f64() {
                    let bound = rule.as_f64().expect("a number");
                    let within = if word == "minimum" {
                        number >= bound
                    } else {
                        number <= bound
                    };
                    if !within {
                        said.push(format!("{at}: {number} is past the {word} {bound}"));
                    }
                }
            }
            "pattern" => {
                if let Some(text) = value.as_str() {
                    let pattern = rule.as_str().expect("a pattern");
                    let fits = Regex::new(pattern)
                        .unwrap_or_else(|why| panic!("{pattern}: {why}"))
                        .is_match(text);
                    if !fits {
                        said.push(format!("{at}: {text:?} is not written as {pattern}"));
                    }
                }
            }
            "format" => {
                if let Some(text) = value.as_str()
                    && !formatted(rule.as_str().expect("a format"), text)
                {
                    said.push(format!("{at}: {text:?} is not a {rule}"));
                }
            }
            "anyOf" | "oneOf" => {
                let fitting = rule
                    .as_array()
                    .expect("a list")
                    .iter()
                    .filter(|of| {
                        let mut inner = Vec::new();
                        wrong(whole, of, value, at, &mut inner);
                        inner.is_empty()
                    })
                    .count();
                let fits = if word == "anyOf" {
                    fitting >= 1
                } else {
                    fitting == 1
                };
                if !fits {
                    said.push(format!("{at}: fits {fitting} of its {word}"));
                }
            }
            other => panic!("the schema uses a word this does not check: {other}"),
        }
    }
}

/// What is wrong with `log` as SARIF 2.1.0.
fn problems(log: &Value) -> Vec<String> {
    let schema = schema();
    let mut said = Vec::new();
    wrong(&schema, &schema, log, "", &mut said);
    said
}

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
