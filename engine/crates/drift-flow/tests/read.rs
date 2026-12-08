//! Reading a file: what a catalog finds in it. Its functions, its
//! calls, and the places that are sources and sinks.

mod common;

use common::{JAVASCRIPT, PYTHON, read, read_with, reader, reader_with_problems};
use drift_flow::{Facts, Place};

/// Where the first `needle` in `source` is, as a place: lines from 0,
/// columns in UTF-16 units.
fn place(source: &str, needle: &str) -> Place {
    let start = source
        .find(needle)
        .unwrap_or_else(|| panic!("{needle:?} is not in the text"));
    let at = |offset: usize| {
        let before = &source[..offset];
        let line = before.matches('\n').count() as u32;
        let column = before
            .rsplit('\n')
            .next()
            .unwrap_or("")
            .encode_utf16()
            .count() as u32;
        (line, column)
    };
    let ((line, column), (end_line, end_column)) = (at(start), at(start + needle.len()));
    Place {
        line,
        column,
        end_line,
        end_column,
    }
}

const APP: &str = "\
from flask import request

def search():
    q = request.args.get(\"q\")
    rows = db.execute(\"select \" + q)
    return render(rows)

class Store:
    def save(self, name):
        key = lambda value: value.lower()
        return eval(name)

answer = input(\"? \")
";

#[test]
fn functions_are_found_with_their_names_and_all_of_each() {
    let facts = read(APP);
    let named: Vec<(&str, &str)> = facts
        .functions
        .iter()
        .map(|function| (function.name.as_str(), &APP[function.bytes.clone()]))
        .collect();
    assert_eq!(named.len(), 3);
    assert_eq!(named[0].0, "search");
    assert!(named[0].1.starts_with("def search():") && named[0].1.ends_with("return render(rows)"));
    assert_eq!(named[1].0, "save");
    assert!(
        named[1].1.starts_with("def save(self, name):")
            && named[1].1.ends_with("return eval(name)")
    );
    assert_eq!(
        named[2],
        ("", "lambda value: value.lower()"),
        "a function with no name has none"
    );
    // A function is at its name, or where it starts if it has none.
    assert_eq!(facts.functions[0].at, place(APP, "search"));
    assert_eq!(
        facts.functions[2].at,
        place(APP, "lambda value: value.lower()")
    );
}

#[test]
fn calls_are_found_with_what_is_called_as_it_is_written() {
    let facts = read(APP);
    let called: Vec<&str> = facts
        .calls
        .iter()
        .map(|call| call.callee.as_str())
        .collect();
    assert_eq!(
        called,
        [
            "request.args.get",
            "db.execute",
            "render",
            "value.lower",
            "eval",
            "input"
        ]
    );
    // A call is at what is called, and is all of the call.
    assert_eq!(facts.calls[1].at, place(APP, "db.execute"));
    assert_eq!(
        &APP[facts.calls[1].bytes.clone()],
        "db.execute(\"select \" + q)"
    );
}

fn sites(facts: &Facts, source: &str) -> (Vec<String>, Vec<String>) {
    let said = |site: &drift_flow::Site| {
        format!(
            "{} ({}) {:?} line {}",
            site.rule,
            site.kind,
            &source[site.bytes.clone()],
            site.at.line + 1
        )
    };
    (
        facts.sources.iter().map(said).collect(),
        facts.sinks.iter().map(said).collect(),
    )
}

#[test]
fn sources_and_sinks_are_what_the_catalog_says_by_query_and_by_name() {
    let facts = read(APP);
    let (sources, sinks) = sites(&facts, APP);
    assert_eq!(
        sources,
        [
            "Request (request) \"request.args\" line 4",
            "Typed (input) \"input(\\\"? \\\")\" line 13",
        ]
    );
    assert_eq!(
        sinks,
        [
            "SQL (sql) \"db.execute(\\\"select \\\" + q)\" line 5",
            "Eval (code) \"eval(name)\" line 11",
        ],
        "what a rule finds twice, by its query and by a name, is one place"
    );
    // A place found by a query is where the query says; one found by a
    // name is at the name.
    assert_eq!(facts.sources[0].at, place(APP, "request.args"));
    assert_eq!(facts.sinks[0].at, place(APP, "db.execute"));
    // The line it is on, for showing, without the space it starts with.
    assert_eq!(facts.sources[0].text, "q = request.args.get(\"q\")");
    assert_eq!(facts.sinks[1].text, "return eval(name)");
}

#[test]
fn a_place_is_counted_in_the_units_an_editor_counts_in() {
    // Two characters that are each two units long come before it.
    let source = "x = '\u{1F600}\u{1F600}'; eval(x)\n";
    let facts = read(source);
    assert_eq!(facts.sinks[0].at, place(source, "eval(x)"));
    assert_eq!(
        facts.sinks[0].at.column, 12,
        "not 16, which is where its bytes start"
    );
    assert_eq!(facts.calls[0].at, place(source, "eval"));
}

#[test]
fn a_long_line_is_shown_cut_short() {
    let source = format!("eval({}a)\n", "a + ".repeat(200));
    let facts = read(&source);
    let shown = &facts.sinks[0].text;
    assert_eq!(shown.chars().count(), 160);
    assert!(
        shown.starts_with("eval(a + a + ") && shown.ends_with('\u{2026}'),
        "{shown}"
    );
}

#[test]
fn a_line_is_made_fit_to_show_the_same_way_wherever_it_is_from() {
    assert_eq!(
        drift_flow::shown("\t  return run(q)  \r\n"),
        "return run(q)"
    );
    assert_eq!(drift_flow::shown(""), "");
    assert_eq!(drift_flow::indent("\t  return run(q)  \r\n"), 3);
    assert_eq!(
        drift_flow::indent("\u{3000}x"),
        1,
        "counted as an editor counts"
    );
    assert_eq!(drift_flow::indent("x"), 0);
    let long = "x".repeat(400);
    let cut = drift_flow::shown(&long);
    assert_eq!(cut.chars().count(), 160);
    assert!(cut.ends_with('\u{2026}'));
    assert_eq!(
        drift_flow::shown(&"y".repeat(160)),
        "y".repeat(160),
        "what fits is whole"
    );
}

#[test]
fn what_is_called_at_the_end_of_a_long_chain_keeps_its_end() {
    let chain = format!("start{}.execute", ".step()".repeat(100));
    let source = format!("{chain}(q)\n");
    let facts = read(&source);
    let last = facts
        .calls
        .iter()
        .find(|call| call.callee.ends_with(".execute"))
        .expect("the last call");
    assert!(last.callee.len() <= 200, "{}", last.callee.len());
    assert_eq!(facts.sinks.len(), 1, "and it is still known for what it is");
}

const SERVER: &str = "\
const express = require('express');

function lookup(name) {
  return db.query('select ' + name);
}

const tidy = (text) => text.trim();

app.get('/find', (req, res) => {
  res.send(lookup(tidy(req.query.name)));
});

app.post('/save', function (req, res) {
  save(req.body);
});
";

#[test]
fn it_is_the_same_for_javascript() {
    let facts = read_with(&reader("javascript", JAVASCRIPT), "javascript", SERVER);
    let named: Vec<&str> = facts
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .collect();
    assert_eq!(
        named,
        ["lookup", "tidy", "", ""],
        "each function once, named if it is given a name"
    );
    assert!(SERVER[facts.functions[1].bytes.clone()].starts_with("(text) =>"));
    assert_eq!(facts.functions[1].at, place(SERVER, "tidy"));
    let called: Vec<&str> = facts
        .calls
        .iter()
        .map(|call| call.callee.as_str())
        .collect();
    assert_eq!(
        called,
        [
            "require",
            "db.query",
            "text.trim",
            "app.get",
            "res.send",
            "lookup",
            "tidy",
            "app.post",
            "save"
        ]
    );
    let (sources, sinks) = sites(&facts, SERVER);
    assert_eq!(
        sources,
        [
            "Request (request) \"req.query\" line 10",
            "Request (request) \"req.body\" line 14"
        ]
    );
    assert_eq!(sinks, ["SQL (sql) \"db.query('select ' + name)\" line 4"]);
}

#[test]
fn a_catalog_with_nothing_in_it_finds_nothing() {
    let facts = read_with(&reader("python", ""), "python", APP);
    assert_eq!(facts, Facts::default());
}

#[test]
fn what_is_wrong_with_a_catalogs_queries_is_said_and_the_rest_still_works() {
    let catalog = r#"
functions = "(function_definition name: (identifier) @name) @function"
calls = "(call function: (_) @callee) @call"

[[source]]
name = "Broken"
kind = "request"
query = "(no_such_thing) @source"

[[source]]
name = "Unmarked"
kind = "request"
query = "(attribute) @somewhere"

[[sink]]
name = "SQL"
kind = "sql"
symbols = ["*.execute"]
"#;
    let (reader, problems) = reader_with_problems("python", catalog);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems[0].contains("the source \"Broken\"") && problems[0].contains("no_such_thing"),
        "{problems:?}"
    );
    assert!(
        problems[1].contains("the source \"Unmarked\"") && problems[1].contains("@source"),
        "{problems:?}"
    );
    let facts = read_with(&reader, "python", APP);
    assert!(facts.sources.is_empty());
    assert_eq!(
        facts.sinks.len(),
        1,
        "the rule that is right still finds its place"
    );
    assert_eq!(facts.functions.len(), 2);

    // What a function or a call is has to be said the way it is used.
    let (_, problems) =
        reader_with_problems("python", "functions = \"(function_definition) @fn\"\n");
    assert!(
        problems.len() == 1
            && problems[0].contains("functions")
            && problems[0].contains("@function"),
        "{problems:?}"
    );
    let (_, problems) = reader_with_problems("python", "calls = \"(call) @call\"\n");
    assert!(
        problems.len() == 1 && problems[0].contains("calls") && problems[0].contains("@callee"),
        "{problems:?}"
    );
    let (_, problems) = reader_with_problems("python", "calls = \"(call\"\n");
    assert!(
        problems.len() == 1 && problems[0].contains("calls") && problems[0].contains("line 1"),
        "{problems:?}"
    );
}

#[test]
fn the_test_catalogs_are_right() {
    assert!(reader_with_problems("python", PYTHON).1.is_empty());
    assert!(reader_with_problems("javascript", JAVASCRIPT).1.is_empty());
}
