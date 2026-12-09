//! A log held to the SARIF 2.1.0 schema as OASIS publishes it (the
//! file beside this; NOTICE.md says where it is from).
//!
//! The schema is JSON Schema draft 4, and what checks a log against
//! it is here, small: it knows every word that schema uses and
//! refuses a schema that uses one it does not know, so nothing is
//! passed over. The tests of what drift writes out as SARIF
//! (drift-flow's and drift-gate's) each take it in by its path.

use regex::Regex;
use serde_json::Value;

fn schema() -> Value {
    serde_json::from_str(include_str!("sarif-schema-2.1.0.json")).expect("the schema is JSON")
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
pub fn problems(log: &Value) -> Vec<String> {
    let schema = schema();
    let mut said = Vec::new();
    wrong(&schema, &schema, log, "", &mut said);
    said
}
