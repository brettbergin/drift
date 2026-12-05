//! Columns, counted the way a server chose.
//!
//! The editor counts a column in UTF-16 units. A server may choose to
//! count in bytes (UTF-8) or in characters (UTF-32) instead, from what
//! drift offers when they are introduced. Whatever it chose, every
//! place drift sends it is counted its way, and every place it answers
//! with reaches the editor counted the editor's way: in the file asked
//! about, in another open file, and in a file that is only on disk.
//!
//! The text has letters of every width: `é` and `ö` are two bytes, one
//! unit, one character; `😀` is four bytes, two units, one character.

mod common_lsp;

use common_lsp::{Project, answer, events_until, is_running, range, run, text_of};
use drift_kernel::Engine;
use serde_json::{Value, json};

/// Line 0: `😀é` is at units 4..7, bytes 4..10, characters 4..6;
/// `wörld` at units 10..15, bytes 13..19, characters 9..14.
/// Line 1: `wörld` is at units 4..9, bytes 4..10, characters 4..9;
/// `😀é` at units 10..13, bytes 11..17, characters 10..12.
const A: &str = "let 😀é = wörld;\nuse wörld 😀é;\n";

/// Line 1: `wörld` is at units 0..5, bytes 0..6; `😀é` at units 6..9,
/// bytes 7..13, characters 6..8.
const B: &str = "// ñandú\nwörld(😀é)\n";

fn project(encoding: &str, mut script: Value) -> Project {
    script["capabilities"]["positionEncoding"] = json!(encoding);
    Project::new(&script, &[("a.demo", A), ("b.demo", B)])
}

fn started(project: &Project) -> (Engine, u64, u64) {
    let mut engine = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, is_running);
    (engine, doc, view)
}

#[test]
fn a_server_is_offered_every_way_of_counting_with_the_editors_first() {
    let project = project("utf-8", json!({}));
    let (mut engine, _, _) = started(&project);
    let sent = project.sent_of(&mut engine, "initialize", 1);
    assert_eq!(
        sent[0]["params"]["capabilities"]["general"]["positionEncodings"],
        json!(["utf-16", "utf-8", "utf-32"])
    );
    // And what it chose is said of it.
    let status = run(&mut engine, "lsp.status", json!({}));
    assert_eq!(status["servers"][0]["encoding"], "utf-8", "{status}");
}

#[test]
fn a_server_that_chooses_nothing_or_something_not_offered_counts_as_the_editor_does() {
    for chosen in [json!(null), json!("utf-7")] {
        let mut script = json!({
            "capabilities": {"definitionProvider": true},
            "replies": {"textDocument/definition": {"result": [
                {"uri": "$uri", "range": range(0, 10, 0, 15)},
            ]}},
        });
        if !chosen.is_null() {
            script["capabilities"]["positionEncoding"] = chosen.clone();
        }
        let project = Project::new(&script, &[("a.demo", A)]);
        let (mut engine, _, view) = started(&project);
        let status = run(&mut engine, "lsp.status", json!({}));
        assert_eq!(status["servers"][0]["encoding"], "utf-16", "{status}");
        let asked = run(
            &mut engine,
            "lsp.definition",
            json!({"view": view, "line": 1, "column": 12}),
        );
        let got = answer(&mut engine, &asked);
        assert_eq!(got["result"]["locations"][0]["column"], 10, "{chosen}");
        let sent = project.sent_of(&mut engine, "textDocument/definition", 1);
        assert_eq!(sent[0]["params"]["position"]["character"], 12, "{chosen}");
    }
}

#[test]
fn a_place_asked_about_is_sent_counted_the_servers_way() {
    for (encoding, column) in [("utf-8", 15), ("utf-32", 11), ("utf-16", 12)] {
        let project = project(
            encoding,
            json!({
                "capabilities": {"hoverProvider": true},
                "replies": {"textDocument/hover": {"result": {"contents": "a thing"}}},
            }),
        );
        let (mut engine, _, view) = started(&project);
        // On line 1, after `😀`: twelve units along.
        let asked = run(
            &mut engine,
            "lsp.hover",
            json!({"view": view, "line": 1, "column": 12}),
        );
        answer(&mut engine, &asked);
        let sent = project.sent_of(&mut engine, "textDocument/hover", 1);
        assert_eq!(
            sent[0]["params"]["position"],
            json!({"line": 1, "character": column}),
            "{encoding}"
        );
    }
}

#[test]
fn a_place_asked_about_before_the_server_has_said_how_it_counts_is_still_counted_its_way() {
    // A server that takes its time to answer its introduction: what
    // is asked meanwhile is held, and sent once it has said.
    let project = Project::new(
        &json!({"replies": {
            "initialize": {"delay_ms": 400, "result": {"capabilities": {
                "positionEncoding": "utf-8", "hoverProvider": true, "callHierarchyProvider": true,
            }}},
            "textDocument/hover": {"result": {"contents": "a thing", "range": range(1, 11, 1, 17)}},
            "callHierarchy/incomingCalls": {"result": []},
        }}),
        &[("a.demo", A), ("b.demo", B)],
    );
    let mut engine = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    let asked = run(
        &mut engine,
        "lsp.hover",
        json!({"view": view, "line": 1, "column": 12}),
    );
    // And a function it is asked about by name, in a file on disk.
    let item = json!({
        "name": "f", "kind": 12, "uri": project.uri("b.demo"),
        "range": range(1, 6, 1, 9), "selectionRange": range(1, 6, 1, 9),
    });
    // Its answer may come with the hover's; that it was sent, and how,
    // is looked for below.
    run(
        &mut engine,
        "lsp.incoming_calls",
        json!({"server": 1, "item": item}),
    );
    let got = answer(&mut engine, &asked);
    assert_eq!(
        (
            &got["result"]["span"]["column"],
            &got["result"]["span"]["end_column"]
        ),
        (&json!(10), &json!(13)),
        "{got}"
    );
    let sent = project.sent_of(&mut engine, "textDocument/hover", 1);
    assert_eq!(
        sent[0]["params"]["position"],
        json!({"line": 1, "character": 15})
    );
    let sent = project.sent_of(&mut engine, "callHierarchy/incomingCalls", 1);
    assert_eq!(sent[0]["params"]["item"]["range"], range(1, 7, 1, 13));
}

#[test]
fn what_was_asked_of_a_server_that_dies_before_saying_how_it_counts_is_answered_that_it_died() {
    let project = Project::new(
        &json!({"replies": {"initialize": {"exit": 3}}}),
        &[("a.demo", A)],
    );
    let mut engine = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    let asked = run(
        &mut engine,
        "lsp.hover",
        json!({"view": view, "line": 1, "column": 12}),
    );
    let started = std::time::Instant::now();
    let got = answer(&mut engine, &asked);
    assert!(got["error"].is_string(), "{got}");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(15),
        "it is said when the server dies, not when the time to answer is up"
    );
}

#[test]
fn the_caret_is_sent_counted_the_servers_way() {
    let project = project(
        "utf-8",
        json!({
            "capabilities": {"hoverProvider": true},
            "replies": {"textDocument/hover": {"result": null}},
        }),
    );
    let (mut engine, _, view) = started(&project);
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 0, "column": 7}),
    );
    let asked = run(&mut engine, "lsp.hover", json!({"view": view}));
    answer(&mut engine, &asked);
    let sent = project.sent_of(&mut engine, "textDocument/hover", 1);
    assert_eq!(
        sent[0]["params"]["position"],
        json!({"line": 0, "character": 10})
    );
}

#[test]
fn places_answered_are_counted_the_editors_way_in_open_files_and_files_on_disk() {
    for (encoding, here, there) in [
        ("utf-8", range(0, 13, 0, 19), range(1, 7, 1, 13)),
        ("utf-32", range(0, 9, 0, 14), range(1, 6, 1, 8)),
    ] {
        let project = project(
            encoding,
            json!({
                "capabilities": {"referencesProvider": true, "definitionProvider": true},
                "replies": {
                    "textDocument/references": {"result": [
                        {"uri": "$uri", "range": here},
                        {"uri": "$root/b.demo", "range": there},
                    ]},
                    // A link, whose first range is in the file asked
                    // about and whose others are in the file it leads to.
                    "textDocument/definition": {"result": [{
                        "originSelectionRange": here,
                        "targetUri": "$root/b.demo",
                        "targetRange": there,
                        "targetSelectionRange": there,
                    }]},
                },
            }),
        );
        let (mut engine, _, view) = started(&project);
        let asked = run(
            &mut engine,
            "lsp.references",
            json!({"view": view, "line": 1, "column": 4}),
        );
        let got = answer(&mut engine, &asked);
        let places = got["result"]["locations"].as_array().expect("places");
        assert_eq!(places.len(), 2, "{got}");
        assert_eq!(
            (&places[0]["column"], &places[0]["end_column"]),
            (&json!(10), &json!(15)),
            "{encoding}: wörld on line 0 of the open file"
        );
        assert_eq!(places[0]["text_column"], 10);
        assert_eq!(
            (&places[1]["column"], &places[1]["end_column"]),
            (&json!(6), &json!(9)),
            "{encoding}: the name on line 1 of the file on disk"
        );
        assert_eq!(places[1]["text_column"], 6);

        let asked = run(
            &mut engine,
            "lsp.definition",
            json!({"view": view, "line": 0, "column": 10}),
        );
        let got = answer(&mut engine, &asked);
        let place = &got["result"]["locations"][0];
        assert_eq!(place["path"], project.path("b.demo"));
        assert_eq!(
            (&place["column"], &place["end_column"]),
            (&json!(6), &json!(9)),
            "{encoding}"
        );
    }
}

#[test]
fn what_is_wrong_is_put_where_the_server_meant_and_handed_back_as_it_was_said() {
    // `wörld` on line 1, in bytes.
    let wrong = json!({"range": range(1, 4, 1, 10), "severity": 1, "message": "unknown"});
    let project = project(
        "utf-8",
        json!({
            "capabilities": {"codeActionProvider": true},
            "replies": {"textDocument/codeAction": {"result": []}},
            "after": {"textDocument/didOpen": [{"notify": "textDocument/publishDiagnostics", "params": {
                "uri": "$uri", "diagnostics": [wrong],
            }}]},
        }),
    );
    let mut engine = project.engine();
    let (doc, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, |event| event["type"] == "diagnostics");
    let found = run(&mut engine, "lsp.diagnostics", json!({"doc": doc}));
    let found = &found["diagnostics"][0];
    assert_eq!(
        (
            &found["line"],
            &found["column"],
            &found["end_line"],
            &found["end_column"]
        ),
        (&json!(1), &json!(4), &json!(1), &json!(9)),
        "{found}"
    );
    // Selecting `😀é` on line 1 and what is before it, back to inside
    // `wörld`: units 6..13, which are bytes 7..17.
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 1, "column": 6}),
    );
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 1, "column": 13, "extend": true}),
    );
    let asked = run(&mut engine, "lsp.code_actions", json!({"view": view}));
    answer(&mut engine, &asked);
    let sent = project.sent_of(&mut engine, "textDocument/codeAction", 1);
    assert_eq!(sent[0]["params"]["range"], range(1, 7, 1, 17));
    assert_eq!(
        sent[0]["params"]["context"]["diagnostics"],
        json!([wrong]),
        "the server's own words, counted its own way"
    );
}

#[test]
fn a_rename_changes_the_text_the_server_meant_in_every_file() {
    let project = project(
        "utf-8",
        json!({
            "capabilities": {"renameProvider": true},
            "replies": {"textDocument/rename": {"result": {"changes": {
                "$uri": [
                    {"range": range(0, 13, 0, 19), "newText": "earth"},
                    {"range": range(1, 4, 1, 10), "newText": "earth"},
                ],
                "$root/b.demo": [{"range": range(1, 0, 1, 6), "newText": "earth"}],
            }}}},
        }),
    );
    let (mut engine, doc, view) = started(&project);
    let asked = run(
        &mut engine,
        "lsp.rename",
        json!({"view": view, "line": 1, "column": 4, "name": "earth"}),
    );
    let got = answer(&mut engine, &asked);
    let applied = run(
        &mut engine,
        "lsp.apply",
        json!({"edit": got["result"]["edit"]}),
    );
    assert_eq!(applied["failed"], json!([]), "{applied}");
    assert_eq!(
        text_of(&mut engine, doc),
        "let 😀é = earth;\nuse earth 😀é;\n"
    );
    assert_eq!(
        std::fs::read_to_string(project.path("b.demo")).unwrap(),
        "// ñandú\nearth(😀é)\n"
    );
}

#[test]
fn an_edit_a_server_asks_for_is_made_where_it_meant() {
    let project = project(
        "utf-32",
        json!({"after": {"textDocument/didOpen": [{"request": "workspace/applyEdit", "params": {
            "edit": {"documentChanges": [{
                "textDocument": {"uri": "$uri", "version": 1},
                // `😀é` on line 1, in characters.
                "edits": [{"range": range(1, 10, 1, 12), "newText": "you"}],
            }]},
        }}]}}),
    );
    let mut engine = project.engine();
    let (doc, _) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, |event| event["type"] == "edited");
    assert_eq!(
        text_of(&mut engine, doc),
        "let 😀é = wörld;\nuse wörld you;\n"
    );
}

#[test]
fn formatting_changes_the_text_the_server_meant() {
    let project = project(
        "utf-8",
        json!({
            "capabilities": {"documentFormattingProvider": true},
            // The space before `wörld` on line 1, and the `;` after `😀é`.
            "replies": {"textDocument/formatting": {"result": [
                {"range": range(1, 17, 1, 18), "newText": ""},
                {"range": range(1, 10, 1, 11), "newText": "  "},
            ]}},
        }),
    );
    let (mut engine, doc, view) = started(&project);
    let asked = run(&mut engine, "lsp.format", json!({"view": view}));
    let got = answer(&mut engine, &asked);
    assert_eq!(got["result"]["applied"], true, "{got}");
    assert_eq!(
        text_of(&mut engine, doc),
        "let 😀é = wörld;\nuse wörld  😀é\n"
    );
}

#[test]
fn a_completion_replaces_the_stretch_the_server_meant() {
    let project = project(
        "utf-8",
        json!({
            "capabilities": {"completionProvider": {}},
            "replies": {"textDocument/completion": {"result": [{
                "label": "wörld",
                "textEdit": {"range": range(1, 4, 1, 10), "newText": "wörld"},
                "additionalTextEdits": [{"range": range(0, 4, 0, 10), "newText": "x"}],
            }]}},
        }),
    );
    let (mut engine, _, view) = started(&project);
    let asked = run(
        &mut engine,
        "lsp.completion",
        json!({"view": view, "line": 1, "column": 9}),
    );
    let got = answer(&mut engine, &asked);
    let item = &got["result"]["items"][0];
    assert_eq!(
        (&item["replace"]["column"], &item["replace"]["end_column"]),
        (&json!(4), &json!(9)),
        "{item}"
    );
    assert_eq!(
        (&item["extra"][0]["column"], &item["extra"][0]["end_column"]),
        (&json!(4), &json!(7)),
        "{item}"
    );
    let sent = project.sent_of(&mut engine, "textDocument/completion", 1);
    assert_eq!(
        sent[0]["params"]["position"],
        json!({"line": 1, "character": 10})
    );
}

#[test]
fn callers_are_placed_in_their_own_files_and_a_function_is_handed_back_as_it_was_given() {
    // A function in b.demo (`😀é` on its line 1, in bytes), which the
    // server knows by more than drift reads.
    let callee = |root: &str| {
        json!({
            "name": "😀é", "kind": 12, "uri": format!("{root}/b.demo"),
            "range": range(1, 7, 1, 13), "selectionRange": range(1, 7, 1, 13),
            "data": {"at": {"line": 1, "character": 7}},
        })
    };
    // Its caller is in a.demo: `wörld` on line 0, calling from `😀é`
    // on line 1.
    let caller = json!({
        "name": "wörld", "kind": 12, "uri": "$root/a.demo",
        "range": range(0, 13, 0, 19), "selectionRange": range(0, 13, 0, 19),
    });
    let project = project(
        "utf-8",
        json!({
            "capabilities": {"callHierarchyProvider": true},
            "replies": {
                "textDocument/prepareCallHierarchy": {"result": [callee("$root")]},
                "callHierarchy/incomingCalls": {"result": [
                    {"from": caller, "fromRanges": [range(1, 11, 1, 17)]},
                ]},
                // Whom it calls: the sites are in the file of the
                // function asked about, b.demo.
                "callHierarchy/outgoingCalls": {"result": [
                    {"to": caller, "fromRanges": [range(1, 7, 1, 13)]},
                ]},
            },
        }),
    );
    let (mut engine, _, view) = started(&project);
    let asked = run(&mut engine, "lsp.call_hierarchy", json!({"view": view}));
    let got = answer(&mut engine, &asked);
    let item = &got["result"]["items"][0];
    assert_eq!(
        (&item["column"], &item["end_column"]),
        (&json!(6), &json!(9)),
        "{item}"
    );
    let server = item["server"].clone();

    let asked = run(
        &mut engine,
        "lsp.incoming_calls",
        json!({"server": server, "item": item["raw"]}),
    );
    let got = answer(&mut engine, &asked);
    let call = &got["result"]["calls"][0];
    assert_eq!(
        (&call["item"]["column"], &call["item"]["end_column"]),
        (&json!(10), &json!(15)),
        "{call}"
    );
    assert_eq!(
        (&call["sites"][0]["column"], &call["sites"][0]["end_column"]),
        (&json!(10), &json!(13)),
        "a site is in the caller's file: {call}"
    );
    let sent = project.sent_of(&mut engine, "callHierarchy/incomingCalls", 1);
    assert_eq!(
        sent[0]["params"]["item"],
        callee(&format!("file://{}", project.root().display())),
        "the function, as the server gave it"
    );

    let asked = run(
        &mut engine,
        "lsp.outgoing_calls",
        json!({"server": server, "item": item["raw"]}),
    );
    let got = answer(&mut engine, &asked);
    let call = &got["result"]["calls"][0];
    assert_eq!(
        (&call["sites"][0]["column"], &call["sites"][0]["end_column"]),
        (&json!(6), &json!(9)),
        "a site is in the file of the function asked about: {call}"
    );
}

/// What each colored stretch of line `line` is: its text and its
/// role's name.
fn colors(engine: &Engine, view: u64, line: usize) -> Vec<(String, &'static str)> {
    let viewport = engine.viewport(view, 0, 50).expect("a viewport");
    let roles = drift_kernel::roles();
    let line = &viewport.lines[line];
    let units: Vec<u16> = viewport.text(line).encode_utf16().collect();
    viewport
        .styles(line)
        .iter()
        .map(|style| {
            (
                String::from_utf16(&units[style.start as usize..style.end as usize]).unwrap(),
                roles[style.role as usize],
            )
        })
        .collect()
}

#[test]
fn a_names_color_is_put_on_the_text_the_server_meant() {
    // `😀é` on line 0 as a function and `wörld` after it as a class;
    // `wörld` on line 1 as a class: in bytes, each from the one before.
    let project = project(
        "utf-8",
        json!({
            "capabilities": {"semanticTokensProvider": {
                "legend": {"tokenTypes": ["function", "class"], "tokenModifiers": []},
                "full": true,
            }},
            "replies": {"textDocument/semanticTokens/full": {"result": {"data": [
                0, 4, 6, 0, 0,
                0, 9, 6, 1, 0,
                1, 4, 6, 1, 0,
            ]}}},
        }),
    );
    let mut engine = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, |event| event["type"] == "tokens");
    let first = colors(&engine, view, 0);
    assert!(first.contains(&("😀é".to_owned(), "function")), "{first:?}");
    assert!(first.contains(&("wörld".to_owned(), "type")), "{first:?}");
    let second = colors(&engine, view, 1);
    assert!(second.contains(&("wörld".to_owned(), "type")), "{second:?}");
}
