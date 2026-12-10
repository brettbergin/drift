//! `flow.effects`: the effect sites of one file, by its language's
//! boundary table (`packs/<language>/effects.toml`): for a path and
//! its text, for a file as it is on disk, or for an open document as
//! it stands, saved or not.
//!
//! These need the packs' grammars built: `make grammars`.

use std::fs;
use std::path::PathBuf;

use drift_kernel::Engine;
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

fn refused(engine: &mut Engine, name: &str, args: Value) -> String {
    match engine.run(name, args) {
        Ok(answer) => panic!("{name} answered: {answer}"),
        Err(error) => error.code.to_string(),
    }
}

/// An engine that knows the packs.
fn engine() -> Engine {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": root.join("packs"), "grammars": root.join("build/grammars")}),
    );
    engine
}

const TEXT: &str = "\
import os
import http.client
import requests


def fetch(host):
    token = os.environ[\"TOKEN\"]
    requests.get(host)
    return http.client.HTTPSConnection(host), token
";

/// Each site on a line: where, the effect, the door, and how.
fn lines(answer: &Value) -> Vec<String> {
    answer["effects"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|site| {
            format!(
                "{}:{}-{} {} {}:{} {} {} sure={} native={}",
                site["at"]["line"],
                site["at"]["column"],
                site["at"]["end_column"],
                site["effect"].as_str().unwrap(),
                site["module"].as_str().unwrap(),
                site["name"].as_str().unwrap(),
                if site["call"] == true { "call" } else { "use" },
                site["how"].as_str().unwrap(),
                site["sure"],
                site["native"],
            )
        })
        .collect()
}

const FOUND: [&str; 2] = [
    "6:12-22 env os:environ use import sure=true native=false",
    "8:11-38 net.http http.client:HTTPSConnection call import sure=true native=false",
];

#[test]
fn a_path_and_its_text_have_their_effect_sites() {
    let mut engine = engine();
    let answer = run(
        &mut engine,
        "flow.effects",
        json!({"path": "app/client.py", "text": TEXT}),
    );
    assert_eq!(answer["language"], "python");
    assert_eq!(lines(&answer), FOUND);
    assert_eq!(answer["problems"], json!([]));
    let first = &answer["effects"][0];
    assert_eq!(first["text"], "token = os.environ[\"TOKEN\"]");
    assert_eq!(first["indent"], 4);
    assert_eq!(first["bytes"], json!([76, 86]));
}

#[test]
fn a_file_is_read_where_it_is_if_no_text_is_given() {
    let folder = std::env::temp_dir().join(format!("drift-flow-effects-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("client.py");
    fs::write(&path, TEXT).unwrap();
    let mut engine = engine();
    let answer = run(&mut engine, "flow.effects", json!({"path": path}));
    let missing = refused(
        &mut engine,
        "flow.effects",
        json!({"path": folder.join("none.py")}),
    );
    fs::remove_dir_all(&folder).ok();
    assert_eq!(lines(&answer), FOUND);
    assert_eq!(missing, "io");
}

#[test]
fn an_open_document_has_them_as_it_stands() {
    let mut engine = engine();
    let doc = run(
        &mut engine,
        "doc.new",
        json!({"text": TEXT, "like": "client.py"}),
    )["id"]
        .as_u64()
        .expect("an id");
    let answer = run(&mut engine, "flow.effects", json!({"doc": doc}));
    assert_eq!(answer["language"], "python");
    assert_eq!(lines(&answer), FOUND);
    // Typed and not saved: it is the text as it stands that is read.
    run(
        &mut engine,
        "cursor.move",
        json!({"doc": doc, "motion": "document_end"}),
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"doc": doc, "text": "\nprint(os.getenv(\"HOME\"))\n"}),
    );
    let answer = run(&mut engine, "flow.effects", json!({"doc": doc}));
    assert_eq!(
        lines(&answer)[2..],
        [
            "10:0-5 stream :print call global sure=true native=false",
            "10:6-15 env os:getenv call import sure=true native=false",
        ]
    );
}

#[test]
fn a_language_with_no_table_has_none_and_what_is_asked_wrongly_is_refused() {
    let mut engine = engine();
    let answer = run(
        &mut engine,
        "flow.effects",
        json!({"path": "notes.md", "text": "# os.environ\n"}),
    );
    assert_eq!(answer["language"], Value::Null);
    assert_eq!(answer["effects"], json!([]));
    assert_eq!(
        refused(&mut engine, "flow.effects", json!({})),
        "bad_arguments"
    );
    assert_eq!(
        refused(
            &mut engine,
            "flow.effects",
            json!({"doc": 1, "path": "a.py"})
        ),
        "bad_arguments"
    );
    assert_eq!(
        refused(&mut engine, "flow.effects", json!({"doc": 99})),
        "no_such_document"
    );
}
