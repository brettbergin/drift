//! `commands.describe`: what every command takes and gives, as data a
//! program can read. The descriptions are written beside the commands
//! and not made from them, so these tests hold the two together: a
//! command with no description fails here, a description of a command
//! that is not there fails here, and each described parameter is put to
//! the command itself to see that it is read as described.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use drift_kernel::Engine;
use serde_json::{Map, Value, json};

const KINDS: &[&str] = &["number", "string", "boolean", "array", "object", "any"];
const ACCESS: &[&str] = &["always", "read", "edit", "files", "git", "run"];
const CHANGES: &[&str] = &["nothing", "document", "everything"];

fn described() -> Vec<Value> {
    let mut engine = Engine::new();
    let answer = engine
        .run("commands.describe", json!({}))
        .unwrap_or_else(|error| panic!("commands.describe: {}: {}", error.code, error.message));
    answer["commands"]
        .as_array()
        .expect("commands.describe answers {commands: [...]}")
        .clone()
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}

fn params(command: &Value) -> &[Value] {
    command["params"].as_array().map_or(&[], Vec::as_slice)
}

#[test]
fn every_command_is_described() {
    let engine = Engine::new();
    let described = described();
    let names: Vec<&str> = described.iter().map(|one| text(one, "name")).collect();
    for command in engine.commands() {
        assert!(
            names.contains(&command.name),
            "{} is a command and has no description: add one to describe.rs",
            command.name
        );
    }
    let real: BTreeSet<&str> = engine.commands().map(|command| command.name).collect();
    for name in &names {
        assert!(
            real.contains(name),
            "{name} is described and is not a command"
        );
    }
    assert_eq!(
        names.len(),
        real.len(),
        "each command is described once: {names:?}"
    );
}

#[test]
fn a_description_says_everything_a_program_needs() {
    let engine = Engine::new();
    for command in described() {
        let name = text(&command, "name");
        let spec = engine
            .commands()
            .find(|spec| spec.name == name)
            .expect("a described command is a command");
        assert_eq!(text(&command, "title"), spec.title, "{name}: its title");
        assert!(
            !text(&command, "about").is_empty(),
            "{name}: what it does is said"
        );
        assert!(
            !text(&command, "result").is_empty(),
            "{name}: what it gives is said"
        );
        assert!(
            ACCESS.contains(&text(&command, "access")),
            "{name}: its access is one of {ACCESS:?}"
        );
        assert!(
            CHANGES.contains(&text(&command, "changes")),
            "{name}: what it changes is one of {CHANGES:?}"
        );
        assert!(
            command["params"].is_array(),
            "{name}: its parameters are a list"
        );
        let mut seen = BTreeSet::new();
        for param in params(&command) {
            let param_name = text(param, "name");
            assert!(!param_name.is_empty(), "{name}: a parameter has a name");
            assert!(
                seen.insert(param_name),
                "{name}: {param_name} is there twice"
            );
            assert!(
                KINDS.contains(&text(param, "type")),
                "{name}: {param_name} is one of {KINDS:?}"
            );
            assert!(
                param["required"].is_boolean(),
                "{name}: {param_name} says whether it is required"
            );
            assert!(
                !text(param, "about").is_empty(),
                "{name}: what {param_name} is, is said"
            );
        }
    }
}

/// A value of the kind a parameter is described as.
fn sample(param: &Value) -> Value {
    if let Some(first) = param["one_of"].as_array().and_then(|all| all.first()) {
        return first.clone();
    }
    match text(param, "type") {
        "number" => json!(0),
        "string" => json!("drift-describe-no-such-thing"),
        "boolean" => json!(false),
        "array" => json!([]),
        "object" => {
            let mut made = Map::new();
            for field in param["fields"].as_array().map_or(&[][..], Vec::as_slice) {
                if field["required"] == json!(true) {
                    made.insert(text(field, "name").to_owned(), sample(field));
                }
            }
            Value::Object(made)
        }
        _ => Value::Null,
    }
}

/// A value of some other kind than a parameter is described as.
fn wrong(param: &Value) -> Value {
    match text(param, "type") {
        "string" => json!(7),
        _ => json!("not this"),
    }
}

/// Every parameter of a command, each with a value of its kind.
fn full(command: &Value) -> Map<String, Value> {
    params(command)
        .iter()
        .map(|param| (text(param, "name").to_owned(), sample(param)))
        .collect()
}

/// What the engine says when arguments are not what a command reads.
fn misread(message: &str) -> bool {
    [
        "missing field",
        "invalid type",
        "unknown variant",
        "invalid value",
    ]
    .iter()
    .any(|start| message.starts_with(start))
}

/// Commands that would go on to do something to this Mac when their
/// arguments are read: they are put only arguments they refuse.
/// `flow.store` and `config.open` would make a database where they
/// are told, or in the user's caches or data.
const NOT_RUN_WHOLE: &[&str] = &["commands.describe", "config.open", "flow.store"];

#[test]
fn a_command_reads_the_parameters_it_is_described_with() {
    for command in described() {
        let name = text(&command, "name");
        // Everything described, each of its kind, is read.
        if !NOT_RUN_WHOLE.contains(&name) {
            let mut engine = Engine::new();
            if let Err(error) = engine.run(name, Value::Object(full(&command))) {
                assert!(
                    !(error.code == "bad_arguments" && misread(&error.message)),
                    "{name}: its described parameters are not what it reads: {}",
                    error.message
                );
            }
        }
        for param in params(&command) {
            let param_name = text(param, "name");
            // Without one it is said to need, it says which it needs.
            if param["required"] == json!(true) {
                let mut args = full(&command);
                args.remove(param_name);
                let mut engine = Engine::new();
                let error = engine
                    .run(name, Value::Object(args))
                    .err()
                    .unwrap_or_else(|| {
                        panic!("{name} ran without {param_name}, which it is said to need")
                    });
                assert_eq!(error.code, "bad_arguments", "{name} without {param_name}");
                assert!(
                    error
                        .message
                        .contains(&format!("missing field `{param_name}`")),
                    "{name} without {param_name}: {}",
                    error.message
                );
            }
            // Given one of another kind, it says so: it reads it, and
            // as the kind it is described as.
            if text(param, "type") != "any" {
                let mut args = full(&command);
                args.insert(param_name.to_owned(), wrong(param));
                let mut engine = Engine::new();
                let error = engine.run(name, Value::Object(args)).err().unwrap_or_else(|| {
                    panic!("{name} took {param_name} of the wrong kind: it does not read it as described")
                });
                assert_eq!(
                    error.code, "bad_arguments",
                    "{name} with {param_name} of the wrong kind: {}",
                    error.message
                );
            }
        }
    }
}

#[test]
fn one_command_can_be_asked_about() {
    let mut engine = Engine::new();
    let answer = engine
        .run("commands.describe", json!({"command": "edit.insert"}))
        .unwrap_or_else(|error| panic!("{}: {}", error.code, error.message));
    let commands = answer["commands"].as_array().expect("a list");
    assert_eq!(commands.len(), 1);
    let insert = &commands[0];
    assert_eq!(insert["name"], "edit.insert");
    assert_eq!(insert["access"], "edit");
    assert_eq!(insert["changes"], "document");
    let listed: Vec<(&str, &str, bool)> = params(insert)
        .iter()
        .map(|param| {
            (
                text(param, "name"),
                text(param, "type"),
                param["required"] == json!(true),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("doc", "number", false),
            ("view", "number", false),
            ("text", "string", true)
        ]
    );

    let error = engine
        .run("commands.describe", json!({"command": "edit.nothing"}))
        .expect_err("there is no such command to describe");
    assert_eq!(error.code, "unknown_command");
}

#[test]
fn what_a_command_may_be_given_is_listed_where_it_is_one_of_a_few() {
    let mut engine = Engine::new();
    let answer = engine
        .run("commands.describe", json!({"command": "edit.delete"}))
        .unwrap_or_else(|error| panic!("{}: {}", error.code, error.message));
    let what = params(&answer["commands"][0])
        .iter()
        .find(|param| param["name"] == "what")
        .expect("edit.delete takes what")
        .clone();
    assert_eq!(
        what["one_of"],
        json!([
            "backward",
            "forward",
            "word_backward",
            "word_forward",
            "to_line_start",
            "to_line_end"
        ])
    );
}

#[test]
fn reading_changes_nothing_and_writing_says_what_it_changes() {
    let described = described();
    let of = |name: &str| {
        described
            .iter()
            .find(|one| one["name"] == name)
            .unwrap_or_else(|| panic!("{name} is described"))
            .clone()
    };
    for name in [
        "doc.info",
        "doc.text",
        "cursor.list",
        "commands.list",
        "git.status",
        "workspace.find",
    ] {
        assert_eq!(of(name)["changes"], "nothing", "{name} only reads");
        assert_eq!(of(name)["access"], "read", "{name} only reads");
    }
    for name in ["edit.insert", "edit.undo", "cursor.set", "fold.all"] {
        assert_eq!(
            of(name)["changes"],
            "document",
            "{name} changes one document"
        );
        assert_eq!(of(name)["access"], "edit", "{name}");
    }
    for name in ["doc.save", "doc.open", "search.replace", "workspace.open"] {
        assert_eq!(of(name)["access"], "files", "{name} reads or writes files");
    }
    for name in ["git.commit", "git.push", "git.discard"] {
        assert_eq!(of(name)["access"], "git", "{name} changes a repository");
        assert_eq!(of(name)["changes"], "everything", "{name}");
    }
    for name in [
        "lsp.open",
        "lsp.execute",
        "git.configure",
        "syntax.configure",
    ] {
        assert_eq!(of(name)["access"], "run", "{name} has programs run");
    }
}

/// `docs/commands.md` is the descriptions written out. Run with
/// `DRIFT_WRITE_DOCS=1` to write it again after changing one.
#[test]
fn the_document_is_the_descriptions_written_out() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../docs/commands.md");
    let written = drift_kernel::commands_document();
    if std::env::var_os("DRIFT_WRITE_DOCS").is_some() {
        fs::write(&path, &written).expect("write docs/commands.md");
    }
    let there = fs::read_to_string(&path).unwrap_or_default();
    assert!(
        there == written,
        "docs/commands.md is not what the engine describes: \
         run `DRIFT_WRITE_DOCS=1 cargo test -p drift-kernel --test describe` and commit it"
    );
    assert!(written.is_ascii(), "docs are plain ASCII");
}
