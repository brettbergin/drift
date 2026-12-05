//! What a language server says each name is, as colors on text no
//! grammar colors.
//!
//! A language whose pack names a server and has no grammar (or whose
//! grammar was never built) is colored the way any text is: strings,
//! numbers, comments. Over that goes what its server says.

mod common_lsp;

use common_lsp::{Project, events_until, run};
use drift_kernel::Engine;
use serde_json::json;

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

fn role_of(engine: &Engine, view: u64, line: usize, word: &str) -> Option<&'static str> {
    colors(engine, view, line)
        .into_iter()
        .find(|(text, _)| text == word)
        .map(|(_, role)| role)
}

/// Lines: 0 `run(job, "now", 42)`, 1 `job.go()`.
const CODE: &str = "run(job, \"now\", 42)\njob.go()\n";

fn tokens(data: serde_json::Value) -> serde_json::Value {
    json!({
        "capabilities": {"semanticTokensProvider": {
            "legend": {"tokenTypes": ["function", "parameter", "class"], "tokenModifiers": []},
            "full": true,
        }},
        "replies": {"textDocument/semanticTokens/full": {"result": {"data": data}}},
    })
}

#[test]
fn what_a_server_says_a_name_is_colors_text_that_has_no_grammar() {
    // `run` as a function and `job` as a class on line 0; `job` as a
    // class and `go` as a function on line 1.
    let project = Project::new(
        &tokens(json!([
            0, 0, 3, 0, 0, 0, 4, 3, 2, 0, 1, 0, 3, 2, 0, 0, 4, 2, 0, 0
        ])),
        &[("a.demo", CODE)],
    );
    let mut engine = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    // Before the server has said: as any text is colored.
    assert_eq!(role_of(&engine, view, 0, "run"), None);
    assert_eq!(role_of(&engine, view, 0, "\"now\""), Some("string"));
    events_until(&mut engine, |event| event["type"] == "tokens");
    assert_eq!(role_of(&engine, view, 0, "run"), Some("function"));
    assert_eq!(role_of(&engine, view, 0, "job"), Some("type"));
    assert_eq!(role_of(&engine, view, 1, "job"), Some("type"));
    assert_eq!(role_of(&engine, view, 1, "go"), Some("function"));
    // What the server said nothing of is as it was.
    assert_eq!(role_of(&engine, view, 0, "\"now\""), Some("string"));
    assert_eq!(role_of(&engine, view, 0, "42"), Some("number"));
}

#[test]
fn a_names_color_on_text_with_no_grammar_stays_on_it_as_text_is_typed() {
    let project = Project::new(&tokens(json!([0, 0, 3, 0, 0])), &[("a.demo", CODE)]);
    let mut engine = project.engine();
    let (_, view) = project.open(&mut engine, "a.demo");
    events_until(&mut engine, |event| event["type"] == "tokens");
    run(
        &mut engine,
        "cursor.set",
        json!({"view": view, "line": 0, "column": 0}),
    );
    run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "  "}),
    );
    // Not yet asked again: the color is where the name now is.
    assert_eq!(role_of(&engine, view, 0, "run"), Some("function"));
    let line = colors(&engine, view, 0);
    assert!(
        !line
            .iter()
            .any(|(text, role)| text == "  " && *role == "function"),
        "{line:?}"
    );
}
