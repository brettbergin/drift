//! A query that is not one of a pack's usual four, run over a parsed
//! file: what a flow catalog names sources and sinks with.

mod common;

use common::languages;
use drift_rope::Rope;
use drift_syntax::Syntax;

/// What `query` finds in `source`: for each thing found, the pattern
/// that found it and the text of each capture named in `captures`
/// (empty for one the match does not have).
fn found(
    language: &str,
    query: &str,
    captures: &[&str],
    source: &str,
) -> Vec<(usize, Vec<String>)> {
    let mut languages = languages();
    let loaded = languages.get(language);
    let problems = languages.take_problems();
    let loaded =
        loaded.unwrap_or_else(|| panic!("the {language} pack does not load: {problems:?}"));
    let pattern = loaded.pattern(query).unwrap_or_else(|why| panic!("{why}"));
    let rope = Rope::from(source);
    let mut syntax = Syntax::new(loaded);
    assert!(syntax.parse(&rope));
    syntax
        .find(&pattern, &rope)
        .iter()
        .map(|found| {
            let texts = captures
                .iter()
                .map(|name| {
                    let capture = pattern
                        .capture(name)
                        .unwrap_or_else(|| panic!("the query has no @{name}"));
                    found
                        .get(capture)
                        .map_or(String::new(), |range| source[range].to_string())
                })
                .collect();
            (found.pattern, texts)
        })
        .collect()
}

fn texts(found: &[(usize, Vec<String>)]) -> Vec<Vec<&str>> {
    found
        .iter()
        .map(|(_, texts)| texts.iter().map(String::as_str).collect())
        .collect()
}

#[test]
fn a_pattern_finds_each_thing_with_what_it_captured() {
    let calls = found(
        "python",
        "(call function: (_) @callee arguments: (_) @arguments) @call",
        &["callee", "arguments", "call"],
        "a(1)\nb.c(2, 3)\nx = 4\n",
    );
    assert_eq!(
        texts(&calls),
        [["a", "(1)", "a(1)"], ["b.c", "(2, 3)", "b.c(2, 3)"]]
    );
}

#[test]
fn what_is_found_is_in_the_order_of_the_text_outermost_first() {
    let calls = found(
        "python",
        "(call function: (_) @callee) @call",
        &["callee"],
        "f(g(1), h(2))\nlast()\n",
    );
    assert_eq!(texts(&calls), [["f"], ["g"], ["h"], ["last"]]);
}

#[test]
fn a_pattern_says_which_of_its_parts_found_a_thing() {
    let both = found(
        "python",
        "(function_definition name: (identifier) @name)\n(class_definition name: (identifier) @name)",
        &["name"],
        "class A:\n    def b(self):\n        pass\ndef c():\n    pass\n",
    );
    assert_eq!(
        both,
        [
            (1, vec!["A".to_string()]),
            (0, vec!["b".to_string()]),
            (0, vec!["c".to_string()]),
        ]
    );
}

#[test]
fn what_a_pattern_says_of_the_text_is_honored() {
    let source = "eval(x)\nprint(x)\nexec(y)\nos.system(z)\n";
    let named = |predicate: &str| {
        let query = format!("(call function: (identifier) @name {predicate}) @call");
        let found = found("python", &query, &["name"], source);
        texts(&found).concat().join(" ")
    };
    assert_eq!(named(""), "eval print exec");
    assert_eq!(named("(#eq? @name \"eval\")"), "eval");
    assert_eq!(named("(#not-eq? @name \"eval\")"), "print exec");
    assert_eq!(named("(#any-of? @name \"eval\" \"exec\")"), "eval exec");
    assert_eq!(named("(#match? @name \"^e\")"), "eval exec");
    assert_eq!(named("(#not-match? @name \"^e\")"), "print");
}

#[test]
fn a_capture_a_match_does_not_have_is_not_there() {
    // Either kind of callee: a match has one name or the other.
    let query = "(call function: [(identifier) @bare (attribute attribute: (identifier) @method)])";
    let calls = found("python", query, &["bare", "method"], "a()\nb.c()\n");
    assert_eq!(texts(&calls), [["a", ""], ["", "c"]]);
}

#[test]
fn it_is_the_same_for_another_language() {
    let reads = found(
        "javascript",
        "(member_expression object: (identifier) @object property: (property_identifier) @property \
         (#eq? @object \"req\")) @read",
        &["read", "property"],
        "app.get('/x', (req, res) => { res.send(req.query.name + req.body); });\n",
    );
    assert_eq!(
        texts(&reads),
        [["req.query", "query"], ["req.body", "body"]]
    );
}

#[test]
fn a_pattern_that_cannot_be_read_says_what_is_wrong_and_where() {
    let mut languages = languages();
    let python = languages.get("python").expect("python");
    let wrong = python
        .pattern("(call function: (_) @callee)\n(no_such_thing) @x")
        .err()
        .expect("there is no such node");
    assert!(wrong.contains("no_such_thing"), "{wrong}");
    assert!(wrong.contains("line 2"), "{wrong}");
    let unfinished = python.pattern("(call").err().expect("it is not finished");
    assert!(unfinished.contains("line 1"), "{unfinished}");
}

#[test]
fn a_pattern_knows_its_captures() {
    let mut languages = languages();
    let python = languages.get("python").expect("python");
    let pattern = python
        .pattern("(call function: (_) @callee) @call")
        .expect("it reads");
    assert!(pattern.capture("callee").is_some());
    assert!(pattern.capture("call").is_some());
    assert_ne!(pattern.capture("callee"), pattern.capture("call"));
    assert_eq!(pattern.capture("caller"), None);
}

#[test]
fn before_anything_is_parsed_nothing_is_found() {
    let mut languages = languages();
    let python = languages.get("python").expect("python");
    let pattern = python.pattern("(call) @call").expect("it reads");
    let syntax = Syntax::new(python);
    assert!(syntax.find(&pattern, &Rope::from("a()\n")).is_empty());
}
