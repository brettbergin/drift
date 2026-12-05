//! The outline: what a file defines, as its pack's tags query finds it.
//! Each thing has a name, a kind in the pack's word for it, the byte its
//! name starts at, and how many of the others it is inside.
//!
//! These need the packs' grammars built: `make grammars`.

mod common;

use common::languages;
use drift_rope::Rope;
use drift_syntax::{Symbol, Syntax};

/// The outline of `source` as `language`.
fn outline(language: &str, source: &str) -> Vec<Symbol> {
    let mut languages = languages();
    let loaded = languages.get(language);
    let problems = languages.take_problems();
    let loaded =
        loaded.unwrap_or_else(|| panic!("the {language} pack does not load: {problems:?}"));
    let rope = Rope::from(source);
    let mut syntax = Syntax::new(loaded);
    assert!(syntax.parse(&rope));
    let found = syntax.outline(&rope);
    for symbol in &found {
        assert_eq!(
            &source[symbol.at..symbol.at + symbol.name.len()],
            symbol.name,
            "a name is where the outline says it is"
        );
    }
    found
}

/// The outline as lines of `depth kind name`.
fn listed(language: &str, source: &str) -> Vec<String> {
    outline(language, source)
        .iter()
        .map(|symbol| format!("{} {} {}", symbol.depth, symbol.kind, symbol.name))
        .collect()
}

/// Holds that `source` defines each of `expected`, a depth and a name,
/// in that order. A pack may find more than these (a property, a
/// constant); these are the ones nobody would leave out.
fn defines(language: &str, source: &str, expected: &[(usize, &str)]) {
    let found = outline(language, source);
    let mut rest = found.iter();
    for (depth, name) in expected {
        assert!(
            rest.any(|symbol| symbol.name == *name && symbol.depth == *depth),
            "{language}: no {name} at depth {depth}, in order, among {:?}",
            found
                .iter()
                .map(|symbol| format!("{} {} {}", symbol.depth, symbol.kind, symbol.name))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn python_s_outline_is_its_classes_functions_and_constants() {
    let source = "LIMIT = 10

class Greeter:
    def greet(self):
        def inner():
            pass
        return inner

def main():
    local = 1
";
    assert_eq!(
        listed("python", source),
        vec![
            "0 constant LIMIT",
            "0 class Greeter",
            "1 function greet",
            "2 function inner",
            "0 function main",
        ]
    );
}

#[test]
fn markdown_s_outline_is_its_headings_by_level() {
    let source = "# Drift

An editor.

## Install

### On a Mac

text

## Use

Setext
======

Under
-----
";
    assert_eq!(
        listed("markdown", source),
        vec![
            "0 heading Drift",
            "1 heading Install",
            "2 heading On a Mac",
            "1 heading Use",
            "0 heading Setext",
            "1 heading Under",
        ]
    );
}

/// The outline as `name: all of it`, each thing with the text it
/// spans.
fn spans(language: &str, source: &str) -> Vec<String> {
    outline(language, source)
        .iter()
        .map(|symbol| format!("{}: {}", symbol.name, &source[symbol.start..symbol.end]))
        .collect()
}

#[test]
fn a_thing_spans_all_of_itself_from_its_first_word_to_its_last() {
    let source = "LIMIT = 10

class Greeter:
    def greet(self):
        return 1

def main():
    pass
";
    assert_eq!(
        spans("python", source),
        vec![
            "LIMIT: LIMIT = 10",
            "Greeter: class Greeter:\n    def greet(self):\n        return 1",
            "greet: def greet(self):\n        return 1",
            "main: def main():\n    pass",
        ]
    );
}

#[test]
fn a_thing_starts_where_it_does_and_not_where_its_name_does() {
    let source = "pub fn run() {\n    let x = 1;\n}\n";
    let found = outline("rust", source);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].start, 0, "from `pub`");
    assert_eq!(found[0].at, 7);
    assert_eq!(found[0].end, source.len() - 1, "to its closing brace");
}

#[test]
fn a_heading_spans_its_section_up_to_the_next_heading_as_high_or_higher() {
    let source = "# One

text

## Two

more

### Three

## Four

# Five

last
";
    assert_eq!(
        spans("markdown", source),
        vec![
            "One: # One\n\ntext\n\n## Two\n\nmore\n\n### Three\n\n## Four\n\n",
            "Two: ## Two\n\nmore\n\n### Three\n\n",
            "Three: ### Three\n\n",
            "Four: ## Four\n\n",
            "Five: # Five\n\nlast\n",
        ]
    );
}

#[test]
fn a_name_is_one_line_without_the_space_around_it() {
    let found = outline("markdown", "#   Spaced out   \n\ntext\n");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Spaced out");
    assert_eq!(found[0].at, 4);
}

#[test]
fn a_thing_two_patterns_find_is_listed_once_as_the_first_says() {
    // Rust's pack finds a function in an impl as a method and, further
    // down, as any function.
    let source = "struct Point;\n\nimpl Point {\n    fn norm(&self) {}\n}\n";
    assert_eq!(
        listed("rust", source),
        vec!["0 class Point", "0 implementation Point", "1 method norm"]
    );
}

#[test]
fn what_a_file_only_uses_is_not_in_its_outline() {
    let source = "def f():\n    return g(h.i())\n";
    assert_eq!(listed("python", source), vec!["0 function f"]);
}

#[test]
fn nothing_is_listed_before_the_first_parse() {
    let mut languages = languages();
    let syntax = Syntax::new(languages.get("python").unwrap());
    assert_eq!(syntax.outline(&Rope::from("def f(): pass\n")), vec![]);
}

#[test]
fn a_pack_with_no_tags_query_has_no_outline() {
    assert_eq!(
        listed("json", "{\"a\": {\"b\": 1}}\n"),
        Vec::<String>::new()
    );
}

#[test]
fn javascript_s_classes_methods_and_functions_are_found() {
    let source = "class Shape {
  area() { return 0; }
}

function make() {}

const run = () => {};
";
    defines(
        "javascript",
        source,
        &[(0, "Shape"), (1, "area"), (0, "make"), (0, "run")],
    );
}

#[test]
fn typescript_s_are_found_with_what_javascript_has() {
    let source = "interface Named { name: string }

class Box {
  open(): void {}
}

function make(): Box { return new Box(); }

const run = (): void => {};
";
    defines(
        "typescript",
        source,
        &[
            (0, "Named"),
            (0, "Box"),
            (1, "open"),
            (0, "make"),
            (0, "run"),
        ],
    );
}

#[test]
fn tsx_s_are_found() {
    let source = "interface Props { title: string }

class Panel {
  render() { return <div />; }
}

function App(props: Props) { return <Panel />; }
";
    defines(
        "tsx",
        source,
        &[(0, "Props"), (0, "Panel"), (1, "render"), (0, "App")],
    );
}

#[test]
fn rust_s_are_found() {
    let source = "struct Point { x: f64 }

enum Shape { Circle }

trait Area {}

impl Area for Point {}

mod inner {
    pub fn helper() {}
}

macro_rules! twice { () => {} }

fn main() {}
";
    defines(
        "rust",
        source,
        &[
            (0, "Point"),
            (0, "Shape"),
            (0, "Area"),
            (0, "inner"),
            (1, "helper"),
            (0, "twice"),
            (0, "main"),
        ],
    );
}

#[test]
fn go_s_are_found() {
    let source = "package main

type Point struct{ X int }

func (p Point) Norm() int { return p.X }

func main() {}
";
    defines("go", source, &[(0, "Point"), (0, "Norm"), (0, "main")]);
}

#[test]
fn c_s_are_found() {
    let source = "struct point { int x; };

typedef int id_t;

int add(int a, int b) { return a + b; }
";
    defines("c", source, &[(0, "point"), (0, "id_t"), (0, "add")]);
}

#[test]
fn swift_s_members_are_inside_their_type_and_locals_are_left_out() {
    let source = "struct Point {
    var x = 0
    func norm() -> Int {
        let local = 1
        return local
    }
}
";
    assert_eq!(
        listed("swift", source),
        vec!["0 class Point", "1 property x", "1 method norm"]
    );
}

#[test]
fn swift_s_are_found() {
    let source = "protocol Named {}

struct Point {
    func norm() -> Int { 0 }
}

class Box {
    func open() {}
}

func main() {}
";
    defines(
        "swift",
        source,
        &[
            (0, "Named"),
            (0, "Point"),
            (1, "norm"),
            (0, "Box"),
            (1, "open"),
            (0, "main"),
        ],
    );
}
