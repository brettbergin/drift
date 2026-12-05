//! The scripted server: a stand-in for a language server that answers
//! what its script says to, says what its script says to say, and
//! writes down everything it is sent. It is what the client is tested
//! against, so it is tested here against plain bytes.

use std::fs;
use std::io::{BufReader, Cursor};
use std::path::PathBuf;

use drift_lsp::fake::serve;
use drift_lsp::framing::{read_message, write_message};
use serde_json::{Value, json};

/// Sends `messages` to a server following `script` and returns what it
/// wrote back, once it has read them all.
fn run(script: &Value, messages: &[Value]) -> Vec<Value> {
    let mut input = Vec::new();
    for message in messages {
        write_message(&mut input, message).unwrap();
    }
    let mut output = Vec::new();
    serve(BufReader::new(Cursor::new(input)), &mut output, script).expect("served");
    let mut reader = BufReader::new(Cursor::new(output));
    let mut written = Vec::new();
    while let Some(message) = read_message(&mut reader).expect("readable") {
        written.push(message);
    }
    written
}

fn request(id: u64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

fn notification(method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": method, "params": params})
}

fn initialize(id: u64) -> Value {
    request(
        id,
        "initialize",
        json!({"rootUri": "file:///p", "capabilities": {}}),
    )
}

#[test]
fn it_answers_an_introduction_with_what_it_can_do() {
    let script = json!({"capabilities": {"hoverProvider": true}});
    let written = run(&script, &[initialize(1)]);
    assert_eq!(written.len(), 1, "{written:?}");
    assert_eq!(written[0]["id"], 1);
    assert_eq!(
        written[0]["result"]["capabilities"],
        json!({"hoverProvider": true})
    );
    assert_eq!(written[0]["result"]["serverInfo"]["name"], "drift-fake-lsp");
}

#[test]
fn it_answers_a_request_as_its_script_says() {
    let script = json!({"replies": {
        "textDocument/hover": {"result": {"contents": "a thing"}},
        "textDocument/rename": {"error": {"code": -32602, "message": "not a name"}},
    }});
    let written = run(
        &script,
        &[
            request(5, "textDocument/hover", json!({})),
            request(6, "textDocument/rename", json!({})),
        ],
    );
    assert_eq!(
        written,
        vec![
            json!({"jsonrpc": "2.0", "id": 5, "result": {"contents": "a thing"}}),
            json!({"jsonrpc": "2.0", "id": 6, "error": {"code": -32602, "message": "not a name"}}),
        ]
    );
}

#[test]
fn a_list_of_answers_is_given_in_order_and_the_last_one_again() {
    let script = json!({"replies": {"x/count": [{"result": 1}, {"result": 2}]}});
    let written = run(
        &script,
        &[
            request(1, "x/count", json!(null)),
            request(2, "x/count", json!(null)),
            request(3, "x/count", json!(null)),
        ],
    );
    let results: Vec<&Value> = written.iter().map(|message| &message["result"]).collect();
    assert_eq!(results, vec![&json!(1), &json!(2), &json!(2)]);
}

#[test]
fn a_request_its_script_does_not_name_is_refused() {
    let written = run(&json!({}), &[request(9, "textDocument/hover", json!({}))]);
    assert_eq!(written.len(), 1);
    assert_eq!(written[0]["id"], 9);
    assert_eq!(written[0]["error"]["code"], -32601);
}

#[test]
fn it_answers_shutdown_and_nothing_it_is_only_told() {
    let written = run(
        &json!({}),
        &[
            notification("initialized", json!({})),
            notification("textDocument/didOpen", json!({})),
            request(2, "shutdown", json!(null)),
        ],
    );
    assert_eq!(
        written,
        vec![json!({"jsonrpc": "2.0", "id": 2, "result": null})]
    );
}

#[test]
fn after_a_message_it_says_what_its_script_says_to() {
    let script = json!({"after": {"textDocument/didOpen": [
        {"notify": "textDocument/publishDiagnostics", "params": {"diagnostics": []}},
        {"request": "workspace/configuration", "params": {"items": []}},
    ]}});
    let written = run(
        &script,
        &[
            notification("textDocument/didOpen", json!({})),
            notification("textDocument/didOpen", json!({})),
        ],
    );
    assert_eq!(written.len(), 4, "each time it arrives: {written:?}");
    assert_eq!(
        written[0],
        json!({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {"diagnostics": []}})
    );
    assert_eq!(written[1]["method"], "workspace/configuration");
    assert_eq!(written[3]["method"], "workspace/configuration");
    // What it asks has a number of its own, a new one each time.
    assert!(written[1]["id"].is_u64() && written[3]["id"].is_u64());
    assert_ne!(written[1]["id"], written[3]["id"]);
}

#[test]
fn what_it_says_after_a_request_comes_after_its_answer() {
    let script = json!({
        "replies": {"x/do": {"result": true}},
        "after": {"x/do": [{"notify": "x/done", "params": null}]},
    });
    let written = run(&script, &[request(4, "x/do", json!(null))]);
    assert_eq!(written.len(), 2);
    assert_eq!(written[0]["id"], 4);
    assert_eq!(written[1]["method"], "x/done");
}

#[test]
fn it_fills_in_the_document_it_was_asked_about() {
    let script = json!({
        "replies": {
            "textDocument/definition": {"result": {
                "uri": "$uri", "note": "in $uri", "root": "$root",
                // A table by address has the address as its key.
                "changes": {"$uri": 1, "$root/other.py": 2},
            }},
        },
        "after": {"textDocument/didChange": [
            {"notify": "textDocument/publishDiagnostics",
             "params": {"uri": "$uri", "version": "$version", "diagnostics": []}},
        ]},
    });
    let written = run(
        &script,
        &[
            initialize(1),
            request(
                2,
                "textDocument/definition",
                json!({"textDocument": {"uri": "file:///p/a.py"}}),
            ),
            notification(
                "textDocument/didChange",
                json!({"textDocument": {"uri": "file:///p/b.py", "version": 7}}),
            ),
        ],
    );
    assert_eq!(
        written[1]["result"],
        json!({
            "uri": "file:///p/a.py", "note": "in file:///p/a.py", "root": "file:///p",
            "changes": {"file:///p/a.py": 1, "file:///p/other.py": 2},
        })
    );
    assert_eq!(
        written[2]["params"],
        json!({"uri": "file:///p/b.py", "version": 7, "diagnostics": []})
    );
}

#[test]
fn it_can_be_told_to_say_nothing() {
    let script = json!({"replies": {"x/slow": {"silent": true}, "x/quick": {"result": 1}}});
    let written = run(
        &script,
        &[
            request(1, "x/slow", json!(null)),
            request(2, "x/quick", json!(null)),
        ],
    );
    assert_eq!(written.len(), 1);
    assert_eq!(written[0]["id"], 2);
}

#[test]
fn it_stops_when_told_to_exit_or_when_its_script_says_to_die() {
    // Told to exit: what comes after is never read.
    let written = run(
        &json!({"replies": {"x/a": {"result": 1}}}),
        &[
            notification("exit", json!(null)),
            request(1, "x/a", json!(null)),
        ],
    );
    assert!(written.is_empty(), "{written:?}");
    // Dying on a request: no answer, and nothing after.
    let written = run(
        &json!({"replies": {"x/a": {"result": 1}, "x/die": {"exit": 3}}}),
        &[
            request(1, "x/a", json!(null)),
            request(2, "x/die", json!(null)),
            request(3, "x/a", json!(null)),
        ],
    );
    assert_eq!(written.len(), 1);
    assert_eq!(written[0]["id"], 1);
    // Dying after a kind of message, having said what comes before.
    let written = run(
        &json!({
            "replies": {"x/a": {"result": 1}},
            "after": {"textDocument/didOpen": [
                {"notify": "x/said", "params": {}},
                {"exit": 4},
                {"notify": "x/never", "params": {}},
            ]},
        }),
        &[
            notification("textDocument/didOpen", json!({})),
            request(1, "x/a", json!(null)),
        ],
    );
    assert_eq!(methods_of(&written), vec!["x/said"], "{written:?}");
}

fn methods_of(written: &[Value]) -> Vec<&str> {
    written
        .iter()
        .map(|message| message["method"].as_str().unwrap_or("(an answer)"))
        .collect()
}

#[test]
fn it_writes_down_everything_it_is_sent() {
    let log: PathBuf = std::env::temp_dir().join(format!(
        "drift-fake-lsp-{}-{:?}.log",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = fs::remove_file(&log);
    let script = json!({"log": log, "replies": {"x/a": {"result": 1}}});
    let sent = [
        request(1, "x/a", json!({"n": 1})),
        notification("x/b", json!(null)),
        // An answer to something it asked is written down too.
        json!({"jsonrpc": "2.0", "id": 1000, "result": {"applied": true}}),
    ];
    run(&script, &sent);
    let written = fs::read_to_string(&log).expect("a log");
    let _ = fs::remove_file(&log);
    let lines: Vec<Value> = written
        .lines()
        .map(|line| serde_json::from_str(line).expect("a line of JSON"))
        .collect();
    assert_eq!(lines, sent);
}
