//! Colors from a syntax tree: the pack's queries run over the part of
//! the text that is asked about, and every piece of it comes back with
//! what it is (a keyword, a string, a comment).
//!
//! These need the Python pack's grammar built: `make grammars`.

mod common;

use std::time::Duration;

use common::{languages, role_at, role_of, spans_of};
use drift_buffer::{Buffer, Changes, Deletion};
use drift_rope::Rope;
use drift_syntax::{Role, Span, Syntax};

const PYTHON: &str = r#"import os
from typing import Optional

MAX_SIZE = 42

class Greeter:
    """Says hello."""

    def greet(self, name: str) -> Optional[str]:
        # be polite
        if name is None:
            return None
        return f"hello {name}\n" + os.path.join("a", 'b')

print(len("x"), 3.14, True)
"#;

#[test]
fn python_is_colored_by_what_each_piece_is() {
    let spans = spans_of("python", PYTHON);
    let role = |needle: &str| role_of(&spans, PYTHON, needle);
    for keyword in ["import", "from", "class", "def", "if", "return"] {
        assert_eq!(role(keyword), Role::Keyword, "{keyword}");
    }
    assert_eq!(role("MAX_SIZE"), Role::Constant);
    assert_eq!(role("42"), Role::Number);
    assert_eq!(role("3.14"), Role::Number);
    assert_eq!(role("\"\"\"Says hello.\"\"\""), Role::String);
    assert_eq!(role("# be polite"), Role::Comment);
    assert_eq!(role("greet"), Role::Function, "where it is defined");
    assert_eq!(role("print"), Role::Function, "a builtin, called");
    assert_eq!(role("join"), Role::Function, "a method, called");
    assert_eq!(role("None"), Role::Constant);
    assert_eq!(role("True"), Role::Constant);
    assert_eq!(role("str"), Role::Type, "in an annotation");
    assert_eq!(role("Greeter"), Role::Type, "a class, by its capital");
    assert_eq!(role("is"), Role::Operator);
    assert_eq!(role("+"), Role::Operator);
    assert_eq!(role("os"), Role::Variable);
    assert_eq!(role("'b'"), Role::String);
}

#[test]
fn what_is_inside_something_else_has_its_own_color() {
    // An f-string is a string, but the name it interpolates is code, and
    // an escape is an escape.
    let spans = spans_of("python", PYTHON);
    assert_eq!(role_of(&spans, PYTHON, "f\"hello "), Role::String);
    let name = PYTHON.find("name}").unwrap();
    assert_eq!(
        role_at(&spans, name),
        Role::Parameter,
        "the function's parameter, not the string's color"
    );
    assert_eq!(role_at(&spans, name + 3), Role::Parameter);
    assert_eq!(
        role_at(&spans, name + 4),
        Role::Operator,
        "the brace that ends it"
    );
    assert_eq!(role_of(&spans, PYTHON, "\\n"), Role::Escape);
}

#[test]
fn spans_are_in_order_and_never_overlap_and_leave_plain_text_out() {
    let spans = spans_of("python", PYTHON);
    assert!(!spans.is_empty());
    for pair in spans.windows(2) {
        assert!(pair[0].end <= pair[1].start, "{pair:?}");
    }
    for span in &spans {
        assert!(span.start < span.end, "{span:?}");
        assert_ne!(span.role, Role::Plain, "{span:?}");
    }
    // Neighbors of one color are one span.
    for pair in spans.windows(2) {
        assert!(
            pair[0].end < pair[1].start || pair[0].role != pair[1].role,
            "{pair:?}"
        );
    }
}

#[test]
fn only_the_part_asked_about_is_colored() {
    let mut languages = languages();
    let rope = Rope::from(PYTHON);
    let mut syntax = Syntax::new(languages.get("python").expect("the python pack loads"));
    assert!(syntax.parse(&rope));
    let whole = syntax.highlight(&rope, 0..rope.len_bytes(), &mut languages);

    // The line with the f-string, and a little either side of a span's
    // middle so that spans are cut at both ends.
    let line = PYTHON.find("return f").unwrap();
    let range = line + 9..line + 30;
    let part = syntax.highlight(&rope, range.clone(), &mut languages);
    let expected: Vec<Span> = whole
        .iter()
        .filter(|span| span.end > range.start && span.start < range.end)
        .map(|span| Span {
            start: span.start.max(range.start),
            end: span.end.min(range.end),
            role: span.role,
        })
        .collect();
    assert_eq!(part, expected);
    assert!(part.len() >= 3);
}

#[test]
fn a_range_past_the_end_or_empty_is_nothing() {
    let mut languages = languages();
    let rope = Rope::from(PYTHON);
    let mut syntax = Syntax::new(languages.get("python").unwrap());
    assert!(syntax.parse(&rope));
    let end = rope.len_bytes();
    assert_eq!(
        syntax.highlight(&rope, end..end + 100, &mut languages),
        vec![]
    );
    assert_eq!(syntax.highlight(&rope, 5..5, &mut languages), vec![]);
}

#[test]
fn nothing_is_colored_before_the_text_is_parsed() {
    let mut languages = languages();
    let rope = Rope::from(PYTHON);
    let syntax = Syntax::new(languages.get("python").unwrap());
    assert!(!syntax.is_current());
    assert_eq!(
        syntax.highlight(&rope, 0..rope.len_bytes(), &mut languages),
        vec![]
    );
}

/// Something done to a buffer.
type Step = Box<dyn Fn(&mut Buffer)>;

/// The whole text of `buffer`, colored by `syntax`.
fn colored(syntax: &Syntax, buffer: &Buffer) -> Vec<Span> {
    let rope = buffer.text();
    syntax.highlight(rope, 0..rope.len_bytes(), &mut languages())
}

#[test]
fn a_tree_told_of_each_edit_colors_as_a_fresh_one_would() {
    let mut languages = languages();
    let python = languages.get("python").unwrap();
    let mut buffer = Buffer::from_text(PYTHON);
    let mut syntax = Syntax::new(python.clone());
    assert!(syntax.parse(buffer.text()));

    let edits: Vec<Step> = vec![
        // A new statement at the top.
        Box::new(|b| {
            b.set_cursor(0, false);
            b.insert("x = 'one'\n");
        }),
        // Open a string and leave it open: everything after changes.
        Box::new(|b| {
            b.set_cursor(0, false);
            b.insert("\"\"\"");
        }),
        // Close it again.
        Box::new(|b| {
            b.set_cursor(3, false);
            b.insert("doc\"\"\"\n");
        }),
        // Take a keyword apart.
        Box::new(|b| {
            let at = b
                .text()
                .slice_to_string(0..b.text().len_bytes())
                .find("class")
                .unwrap();
            b.set_cursor(at + 2, false);
            b.delete(Deletion::Forward);
        }),
        // Three cursors at once.
        Box::new(|b| {
            b.set_cursor(0, false);
            b.add_cursor(20);
            b.add_cursor(40);
            b.insert("# c\n");
        }),
        Box::new(|b| {
            b.undo();
        }),
        Box::new(|b| {
            b.undo();
        }),
        Box::new(|b| {
            b.redo();
        }),
        Box::new(|b| {
            b.select_all();
            b.insert("def f():\n    return 1\n");
        }),
    ];
    for (step, edit) in edits.iter().enumerate() {
        edit(&mut buffer);
        match buffer.take_changes() {
            Changes::Exact(changes) => syntax.edit(&changes),
            Changes::Lost => panic!("lost"),
        }
        assert!(
            !syntax.is_current(),
            "step {step}: edited, not yet parsed again"
        );
        assert!(syntax.parse(buffer.text()));
        assert!(syntax.is_current());

        let mut fresh = Syntax::new(python.clone());
        assert!(fresh.parse(buffer.text()));
        assert_eq!(
            colored(&syntax, &buffer),
            colored(&fresh, &buffer),
            "step {step}"
        );
    }
}

#[test]
fn a_parse_that_runs_out_of_time_says_so_and_can_be_finished_later() {
    let mut languages = languages();
    let big = PYTHON.repeat(2000);
    let rope = Rope::from(big.as_str());
    let mut syntax = Syntax::new(languages.get("python").unwrap());
    assert!(
        !syntax.parse_within(&rope, Duration::ZERO),
        "no time at all"
    );
    assert!(!syntax.is_current());
    assert!(syntax.parse(&rope));
    assert!(syntax.is_current());
    let spans = syntax.highlight(&rope, 0..200, &mut languages);
    assert_eq!(role_of(&spans, &big, "import"), Role::Keyword);
}

#[test]
fn a_language_is_loaded_once_and_only_when_asked_for() {
    let mut languages = languages();
    let first = languages.get("python").expect("python loads");
    let second = languages.get("python").expect("and again");
    assert!(std::sync::Arc::ptr_eq(&first, &second));
    assert_eq!(first.name(), "python");
    assert!(languages.take_problems().is_empty());
}

#[test]
fn a_language_that_cannot_be_loaded_is_a_problem_said_once() {
    let mut languages = languages();
    assert!(languages.get("klingon").is_none(), "no such pack");
    assert!(
        languages.take_problems().is_empty(),
        "which is not a problem"
    );

    // The pack is there and its grammar is not built.
    let root = common::root();
    let (packs, _) =
        drift_syntax::Packs::load(&root.join("packs"), &root.join("build/no-grammars-here"));
    let mut unbuilt = drift_syntax::Languages::new(packs);
    assert!(unbuilt.get("python").is_none());
    assert!(unbuilt.get("python").is_none());
    let problems = unbuilt.take_problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].starts_with("python: its grammar is not built ("),
        "{problems:?}"
    );
    assert!(problems[0].ends_with("run make grammars"), "{problems:?}");
}
