//! Settings for language servers.
//!
//! Your own are in drift's settings file, a table for each server by
//! the name its pack gives it:
//!
//! ```toml
//! [servers.fake]
//! command = ["fake-server", "--stdio"]
//!
//! [servers.fake.settings.demo.lint]
//! level = 3
//! ```
//!
//! A folder's are in its `.drift/servers.toml`, written the same way
//! and laid over yours. `settings` is the server's own to read: it is
//! told all of it when it starts and whenever it changes, and answered
//! from it when it asks. `command` is how the server is started,
//! instead of how its pack says; only your own file can say that, since
//! a folder you open should not get to choose what is run.

mod common_lsp;

use std::fs;

use common_lsp::{FAKE, Project, answer, events_until, is_running, run};
use drift_kernel::Engine;
use serde_json::{Value, json};

const A: &str = "let total = 1\n";

/// What the server asks for when it is shown a document.
fn asking(items: Value) -> Value {
    json!({
        "capabilities": {"hoverProvider": true},
        "replies": {"textDocument/hover": {"result": null}},
        "after": {"textDocument/didOpen": [
            {"request": "workspace/configuration", "params": {"items": items}},
        ]},
    })
}

const MINE: &str = r#"
[editor]
soft_wrap = true

[servers.fake.settings.demo]
strict = true

[servers.fake.settings.demo.lint]
level = 3
select = ["a", "b"]

[servers.another.settings]
unrelated = 1
"#;

fn lint() -> Value {
    json!({"level": 3, "select": ["a", "b"]})
}

/// Writes your own settings file, and tells the engine where it is.
fn configure(project: &Project, engine: &mut Engine, text: &str) {
    let file = project.top.join("config.toml");
    fs::write(&file, text).unwrap();
    run(engine, "lsp.configure", json!({"settings": file}));
}

fn write_folders(project: &Project, text: &str) {
    fs::create_dir_all(project.root().join(".drift")).unwrap();
    fs::write(project.root().join(".drift/servers.toml"), text).unwrap();
}

/// Has the server answer something, so that whatever was sent to it
/// before that has been written down by the time this returns.
fn round_trip(engine: &mut Engine, view: u64) {
    let asked = run(
        engine,
        "lsp.hover",
        json!({"view": view, "line": 0, "column": 0}),
    );
    answer(engine, &asked);
}

#[test]
fn a_server_that_asks_for_its_settings_is_answered_from_the_settings_file() {
    let project = Project::new(
        &asking(json!([
            {"section": "demo.lint"},
            {"scopeUri": "file:///somewhere", "section": "demo"},
            {"section": "demo.lint.level"},
            {"section": "nothing.here"},
            {},
        ])),
        &[("a.demo", A)],
    );
    let mut engine = project.engine();
    configure(&project, &mut engine, MINE);
    project.open(&mut engine, "a.demo");
    let answers = project.answers(&mut engine, 1);
    assert_eq!(answers.len(), 1, "{answers:?}");
    let whole = json!({"demo": {"strict": true, "lint": lint()}});
    assert_eq!(
        answers[0]["result"],
        json!([lint(), whole["demo"], 3, null, whole]),
        "each section asked for, in order; what is not there is none; no section is all of it"
    );
}

#[test]
fn a_server_with_no_settings_is_told_there_are_none_and_nothing_more() {
    let project = Project::new(&asking(json!([{"section": "demo"}, {}])), &[("a.demo", A)]);
    let mut engine = project.engine();
    // A settings file with nothing for this server, and one that is not
    // there at all.
    for text in [Some("[servers.another.settings]\nx = 1\n"), None] {
        match text {
            Some(text) => configure(&project, &mut engine, text),
            None => {
                run(
                    &mut engine,
                    "lsp.configure",
                    json!({"settings": project.top.join("no-such.toml")}),
                );
            }
        }
    }
    let (_, view) = project.open(&mut engine, "a.demo");
    let answers = project.answers(&mut engine, 1);
    assert_eq!(answers[0]["result"], json!([null, null]));
    round_trip(&mut engine, view);
    let told = project.sent_of(&mut engine, "workspace/didChangeConfiguration", 0);
    assert_eq!(told, Vec::<Value>::new());
}

#[test]
fn a_server_is_told_its_settings_when_it_starts_and_when_they_change() {
    let project = Project::new(
        &asking(json!([{"section": "demo.lint.level"}])),
        &[("a.demo", A)],
    );
    let mut engine = project.engine();
    configure(&project, &mut engine, MINE);
    let (_, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    let told = project.sent_of(&mut engine, "workspace/didChangeConfiguration", 1);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        told[0]["params"]["settings"],
        json!({"demo": {"strict": true, "lint": lint()}})
    );
    // After it was introduced to, and before it was shown anything:
    // looked at once it has written down being shown the document.
    project.sent_of(&mut engine, "textDocument/didOpen", 1);
    let order: Vec<String> = project
        .log_of("log.jsonl")
        .iter()
        .filter_map(|message| message["method"].as_str().map(str::to_owned))
        .collect();
    let place = |method: &str| order.iter().position(|sent| sent == method);
    assert!(
        place("initialized") < place("workspace/didChangeConfiguration")
            && place("workspace/didChangeConfiguration") < place("textDocument/didOpen"),
        "{order:?}"
    );

    // The file is read again and says the same: nothing is told.
    configure(&project, &mut engine, MINE);
    round_trip(&mut engine, view);
    assert_eq!(
        project
            .sent_of(&mut engine, "workspace/didChangeConfiguration", 1)
            .len(),
        1
    );

    // It says something else: the server is told all of it again.
    configure(
        &project,
        &mut engine,
        &MINE.replace("level = 3", "level = 4"),
    );
    let told = project.sent_of(&mut engine, "workspace/didChangeConfiguration", 2);
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(told[1]["params"]["settings"]["demo"]["lint"]["level"], 4);
    assert_eq!(told[1]["params"]["settings"]["demo"]["strict"], true);

    // Its settings are taken out: it is told there are none.
    configure(&project, &mut engine, "[editor]\nsoft_wrap = true\n");
    let told = project.sent_of(&mut engine, "workspace/didChangeConfiguration", 3);
    assert_eq!(told.len(), 3, "{told:?}");
    assert_eq!(told[2]["params"]["settings"], Value::Null);
}

#[test]
fn a_folders_own_settings_are_laid_over_yours() {
    let project = Project::new(&asking(json!([{"section": "demo"}])), &[("a.demo", A)]);
    write_folders(
        &project,
        "[servers.fake.settings.demo.lint]\nlevel = 9\n\n[servers.fake.settings.demo]\nextra = \"x\"\n",
    );
    let mut engine = project.engine();
    configure(&project, &mut engine, MINE);
    project.open(&mut engine, "a.demo");
    let answers = project.answers(&mut engine, 1);
    assert_eq!(
        answers[0]["result"],
        json!([{
            "strict": true,
            "extra": "x",
            "lint": {"level": 9, "select": ["a", "b"]},
        }]),
        "the folder's over yours, a setting at a time"
    );
}

#[test]
fn what_a_pack_keeps_for_its_server_is_under_yours_and_yours_under_the_folders() {
    let project = Project::new(&asking(json!([{"section": "demo"}])), &[("a.demo", A)]);
    // The pack's own settings for the server it names.
    let pack = project.top.join("packs/demo/language.toml");
    let mut said = fs::read_to_string(&pack).unwrap();
    said.push_str(
        "\n[lsp.servers.settings.demo]\nstrict = false\nfrom_pack = 1\n\n[lsp.servers.settings.demo.lint]\nlevel = 1\nkeep = true\n",
    );
    fs::write(&pack, said).unwrap();
    write_folders(&project, "[servers.fake.settings.demo.lint]\nlevel = 9\n");
    let mut engine = project.engine();
    configure(&project, &mut engine, MINE);
    project.open(&mut engine, "a.demo");
    let whole = json!({"demo": {
        "strict": true,
        "from_pack": 1,
        "lint": {"level": 9, "keep": true, "select": ["a", "b"]},
    }});
    let answers = project.answers(&mut engine, 1);
    assert_eq!(answers[0]["result"], json!([whole["demo"]]));
    // And all of it is the server's options when it starts, and what
    // it is told.
    let started = project.sent_of(&mut engine, "initialize", 1);
    assert_eq!(started[0]["params"]["initializationOptions"], whole);
    let told = project.sent_of(&mut engine, "workspace/didChangeConfiguration", 1);
    assert_eq!(told[0]["params"]["settings"], whole);
}

#[test]
fn a_folders_settings_apply_with_no_settings_file_of_your_own() {
    let project = Project::new(
        &asking(json!([{"section": "demo.lint.level"}])),
        &[("a.demo", A)],
    );
    write_folders(&project, "[servers.fake.settings.demo.lint]\nlevel = 9\n");
    let mut engine = project.engine();
    project.open(&mut engine, "a.demo");
    let answers = project.answers(&mut engine, 1);
    assert_eq!(answers[0]["result"], json!([9]));
}

#[test]
fn saving_a_folders_settings_tells_its_servers() {
    let project = Project::new(&asking(json!([])), &[("a.demo", A)]);
    write_folders(&project, "[servers.fake.settings.demo]\nlevel = 1\n");
    let mut engine = project.engine();
    project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    assert_eq!(
        project
            .sent_of(&mut engine, "workspace/didChangeConfiguration", 1)
            .len(),
        1
    );
    let info = run(
        &mut engine,
        "doc.open",
        json!({"path": project.path(".drift/servers.toml")}),
    );
    let view = info["view"].as_u64().unwrap();
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 1, "column": 9}),
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "2"}),
    );
    run(&mut engine, "doc.save", json!({"doc": info["id"]}));
    let told = project.sent_of(&mut engine, "workspace/didChangeConfiguration", 2);
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(
        told[1]["params"]["settings"],
        json!({"demo": {"level": 12}})
    );
}

/// Your settings file, starting the server named `fake` from another
/// script, whose server writes what it is sent to `other.jsonl`.
fn another_command(project: &Project) -> String {
    project.write_script(
        "other.json",
        "other.jsonl",
        &json!({"capabilities": {"hoverProvider": true}}),
    );
    format!(
        "[servers.fake]\ncommand = [{:?}, {:?}]\n",
        FAKE,
        project.top.join("other.json").to_string_lossy()
    )
}

#[test]
fn your_settings_can_say_how_a_server_is_started() {
    let project = Project::new(&json!({}), &[("a.demo", A)]);
    let mut engine = project.engine();
    let mine = another_command(&project);
    configure(&project, &mut engine, &mine);
    let (doc, _) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    let shown = project.sent_to(&mut engine, "other.jsonl", "textDocument/didOpen", 1);
    assert_eq!(shown.len(), 1, "the server your settings name was started");
    assert_eq!(project.log_of("log.jsonl"), Vec::<Value>::new());
    // It is still the server its pack calls it.
    let status = run(&mut engine, "lsp.status", json!({}));
    assert_eq!(status["servers"][0]["name"], "fake");
    let _ = doc;
}

#[test]
fn a_server_that_is_running_is_started_again_when_how_it_is_started_changes() {
    let project = Project::new(&json!({}), &[("a.demo", A)]);
    let mut engine = project.engine();
    project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    assert_eq!(
        project
            .sent_of(&mut engine, "textDocument/didOpen", 1)
            .len(),
        1
    );
    let mine = another_command(&project);
    configure(&project, &mut engine, &mine);
    // The one that was running is let go, and the other is shown what
    // it had been shown.
    let shown = project.sent_to(&mut engine, "other.jsonl", "textDocument/didOpen", 1);
    assert_eq!(shown.len(), 1);
    assert_eq!(
        shown[0]["params"]["textDocument"]["uri"],
        project.uri("a.demo")
    );
    assert_eq!(project.sent_of(&mut engine, "shutdown", 1).len(), 1);
    let status = run(&mut engine, "lsp.status", json!({}));
    assert_eq!(
        status["servers"].as_array().map(Vec::len),
        Some(1),
        "{status}"
    );

    // And the pack's own again, when your settings no longer say.
    configure(&project, &mut engine, "");
    assert_eq!(
        project
            .sent_of(&mut engine, "textDocument/didOpen", 2)
            .len(),
        2
    );
}

#[test]
fn a_folder_cannot_say_how_a_server_is_started() {
    let project = Project::new(&asking(json!([{"section": "demo"}])), &[("a.demo", A)]);
    let theirs = another_command(&project).replace(
        "[servers.fake]",
        "[servers.fake.settings.demo]\nlevel = 5\n\n[servers.fake]",
    );
    write_folders(&project, &theirs);
    let mut engine = project.engine();
    project.open(&mut engine, "a.demo");
    let events = events_until(&mut engine, is_running);
    // The pack's server, with the folder's settings.
    let answers = project.answers(&mut engine, 1);
    assert_eq!(answers[0]["result"], json!([{"level": 5}]));
    assert_eq!(project.log_of("other.jsonl"), Vec::<Value>::new());
    // And it is said, once, that the folder asked.
    let said: Vec<&Value> = events
        .iter()
        .filter(|event| event["type"] == "message")
        .collect();
    assert_eq!(said.len(), 1, "{events:?}");
    assert_eq!(said[0]["level"], "warning");
    let text = said[0]["text"].as_str().unwrap_or_default();
    assert!(
        text.contains(".drift/servers.toml") && text.contains("fake"),
        "{text}"
    );
}

#[test]
fn a_settings_file_that_cannot_be_read_changes_nothing_and_is_said() {
    let project = Project::new(&asking(json!([{"section": "demo"}])), &[("a.demo", A)]);
    write_folders(&project, "[servers.fake.settings\nlevel = \n");
    let mut engine = project.engine();
    configure(&project, &mut engine, MINE);
    project.open(&mut engine, "a.demo");
    let events = events_until(&mut engine, is_running);
    let answers = project.answers(&mut engine, 1);
    assert_eq!(
        answers[0]["result"],
        json!([{"strict": true, "lint": lint()}]),
        "yours still apply"
    );
    let said: Vec<&str> = events
        .iter()
        .filter(|event| event["type"] == "message" && event["level"] == "warning")
        .filter_map(|event| event["text"].as_str())
        .collect();
    assert_eq!(said.len(), 1, "{events:?}");
    assert!(said[0].contains(".drift/servers.toml"), "{}", said[0]);
}

#[test]
fn a_server_is_answered_from_the_settings_database_and_told_when_it_changes() {
    let project = Project::new(
        &asking(json!([{"section": "demo.lint"}, {}])),
        &[("a.demo", A)],
    );
    let mut engine = project.engine();
    // Without a database there is nowhere to read them from.
    let error = engine
        .run("lsp.configure", json!({"database": true}))
        .expect_err("no database");
    assert_eq!(error.code, "no_config");

    run(
        &mut engine,
        "config.open",
        json!({"path": project.top.join("drift.sqlite")}),
    );
    // As the file `MINE` is, taken in.
    fs::write(project.top.join("config.toml"), MINE).unwrap();
    run(&mut engine, "config.import", json!({"folder": project.top}));
    run(&mut engine, "lsp.configure", json!({"database": true}));
    project.open(&mut engine, "a.demo");
    let answers = project.answers(&mut engine, 1);
    let whole = json!({"demo": {"strict": true, "lint": lint()}});
    assert_eq!(answers[0]["result"], json!([lint(), whole]));

    // Changed in the database, and said again: the server is told.
    run(
        &mut engine,
        "config.set",
        json!({"kind": "server", "name": "fake", "value": {"settings": {"demo": {"strict": false}}}}),
    );
    run(&mut engine, "lsp.configure", json!({"database": true}));
    let told = project.sent_of(&mut engine, "workspace/didChangeConfiguration", 2);
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(
        told.last().map(|told| &told["params"]["settings"]),
        Some(&json!({"demo": {"strict": false}}))
    );
}
