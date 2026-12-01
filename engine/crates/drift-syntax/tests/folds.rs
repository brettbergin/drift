//! What can be folded: put away, so that only the line it starts on is
//! left in view.
//!
//! Any text folds by indentation. A line can be folded if the next line
//! with anything on it is indented further, and what goes is every line
//! after it up to the next one that is not indented further: so a
//! closing brace on a line of its own stays in view. Blank lines in the
//! middle go with the rest; blank lines at the end stay.
//!
//! Where indentation says nothing, a pack can name what folds
//! (`queries/folds.scm`, the capture `@fold`): a Markdown section under
//! its heading, a TOML table under its name.
//!
//! A fold is written here as (the line that stays, the last line that
//! goes), counting lines from 0.
//!
//! The packs' half needs their grammars built: `make grammars`.

mod common;

use common::languages;
use drift_rope::Rope;
use drift_syntax::{Fold, Syntax, generic};

fn fold(line: usize, last: usize) -> Fold {
    Fold { line, last }
}

/// Every fold that starts on a line of `source`, by indentation, with a
/// tab as wide as four spaces.
fn by_indent(source: &str) -> Vec<Fold> {
    let rope = Rope::from(source);
    generic::folds(&rope, 0..rope.len_lines(), 4)
}

/// `source` parsed as `language`.
fn parsed(language: &str, source: &str) -> (Syntax, Rope) {
    let mut languages = languages();
    let loaded = languages.get(language);
    let problems = languages.take_problems();
    let loaded =
        loaded.unwrap_or_else(|| panic!("the {language} pack does not load: {problems:?}"));
    let rope = Rope::from(source);
    let mut syntax = Syntax::new(loaded);
    assert!(syntax.parse(&rope));
    (syntax, rope)
}

/// Every fold that starts on a line of `source`, as `language` has it.
fn in_language(language: &str, source: &str) -> Vec<Fold> {
    let (syntax, rope) = parsed(language, source);
    syntax.folds(&rope, 0..rope.len_lines(), 4)
}

const PYTHON: &str = "\
class A:
    def f(self):
        x = 1
        return x

    def g(self):
        pass

y = [
    1,
    2,
]
z = 3
";

// MARK: By indentation

#[test]
fn a_line_folds_what_is_indented_under_it() {
    assert_eq!(
        by_indent(PYTHON),
        vec![fold(0, 6), fold(1, 3), fold(5, 6), fold(8, 10)]
    );
}

#[test]
fn a_closing_brace_on_its_own_line_stays_in_view() {
    assert_eq!(by_indent("fn main() {\n    body();\n}\n"), vec![fold(0, 1)]);
}

#[test]
fn each_branch_folds_by_itself() {
    assert_eq!(
        by_indent("if a:\n    x\nelse:\n    y\n"),
        vec![fold(0, 1), fold(2, 3)]
    );
}

#[test]
fn blank_lines_in_the_middle_go_and_blank_lines_at_the_end_stay() {
    assert_eq!(by_indent("a:\n  b\n\n  c\n\n\nd\n"), vec![fold(0, 3)]);
}

#[test]
fn a_line_with_nothing_indented_under_it_does_not_fold() {
    assert_eq!(by_indent("a\nb\n   \nc\n"), vec![]);
    assert_eq!(by_indent(""), vec![]);
    assert_eq!(by_indent("only\n"), vec![]);
}

#[test]
fn a_blank_line_is_never_where_a_fold_starts() {
    // The blank line 1 is followed by an indented one, and is still
    // nothing to fold from.
    assert_eq!(by_indent("a\n\n    b\n"), vec![fold(0, 2)]);
}

#[test]
fn a_tab_indents_as_far_as_its_width() {
    assert_eq!(
        by_indent("a\n\tb\n\t\tc\nd\n"),
        vec![fold(0, 2), fold(1, 2)]
    );
    // Four spaces and one tab are the same depth; eight spaces is deeper.
    assert_eq!(
        by_indent("a\n    b\n\tc\n        d\ne\n"),
        vec![fold(0, 3), fold(2, 3)]
    );
    // With tabs two wide, the tabbed line is the shallower of the two.
    let rope = Rope::from("a\n    b\n\tc\nd\n");
    assert_eq!(generic::folds(&rope, 0..4, 2), vec![fold(0, 2)]);
}

#[test]
fn text_that_ends_without_a_line_ending_folds_to_its_end() {
    assert_eq!(by_indent("a\n  b\n  c"), vec![fold(0, 2)]);
}

#[test]
fn lines_ending_in_cr_lf_fold_the_same() {
    assert_eq!(
        by_indent("a\r\n  b\r\n\r\n  c\r\n\r\nd\r\n"),
        vec![fold(0, 3)]
    );
}

#[test]
fn only_folds_that_start_on_the_lines_asked_about_are_found() {
    let rope = Rope::from(PYTHON);
    assert_eq!(generic::folds(&rope, 1..2, 4), vec![fold(1, 3)]);
    assert_eq!(generic::folds(&rope, 2..5, 4), vec![]);
    // A fold that starts in the lines asked about and ends after them
    // is found whole.
    assert_eq!(generic::folds(&rope, 0..1, 4), vec![fold(0, 6)]);
    assert_eq!(
        generic::folds(&rope, 5..9, 4),
        vec![fold(5, 6), fold(8, 10)]
    );
    // Lines past the end are none.
    assert_eq!(generic::folds(&rope, 40..50, 4), vec![]);
}

#[test]
fn whether_a_line_folds_can_be_asked_without_finding_where_it_ends() {
    let rope = Rope::from(PYTHON);
    let folding: Vec<usize> = (0..rope.len_lines())
        .filter(|&line| generic::can_fold(&rope, line, 4))
        .collect();
    assert_eq!(folding, vec![0, 1, 5, 8]);
}

#[test]
fn the_lines_that_fold_can_be_asked_for_a_stretch_at_a_time() {
    let rope = Rope::from(PYTHON);
    assert_eq!(generic::fold_starts(&rope, 0..13, 4), vec![0, 1, 5, 8]);
    assert_eq!(generic::fold_starts(&rope, 1..6, 4), vec![1, 5]);
    assert_eq!(generic::fold_starts(&rope, 9..99, 4), Vec::<usize>::new());
    // With a pack, what it names as well.
    let source = "# One\n\n- a\n  - b\n\n## Two\n\nmore\n";
    let (syntax, rope) = parsed("markdown", source);
    assert_eq!(syntax.fold_starts(&rope, 0..8, 4), vec![0, 2, 5]);
    assert_eq!(syntax.fold_starts(&rope, 1..5, 4), vec![2]);
}

#[test]
fn the_fold_around_a_line_is_the_one_it_starts_or_the_innermost_it_is_in() {
    let rope = Rope::from(PYTHON);
    let around = |line: usize| generic::fold_around(&rope, line, 4);
    assert_eq!(around(1), Some(fold(1, 3)), "a line that starts one");
    assert_eq!(around(2), Some(fold(1, 3)), "a line inside one");
    assert_eq!(around(3), Some(fold(1, 3)));
    assert_eq!(
        around(4),
        Some(fold(0, 6)),
        "between two, the one around both"
    );
    assert_eq!(around(6), Some(fold(5, 6)));
    assert_eq!(around(7), None, "after the last line that goes");
    assert_eq!(around(11), None, "the closing line is in nothing");
    assert_eq!(around(12), None);
    assert_eq!(around(99), None);
}

#[test]
fn a_long_stretch_folds_whole() {
    let mut source = String::from("start:\n");
    for number in 0..3000 {
        source.push_str(&format!("    line {number}\n"));
    }
    source.push_str("end\n");
    assert_eq!(by_indent(&source), vec![fold(0, 3000)]);
}

// MARK: As a pack has it

#[test]
fn a_language_whose_pack_names_nothing_folds_by_indentation() {
    assert_eq!(in_language("python", PYTHON), by_indent(PYTHON));
}

#[test]
fn a_markdown_section_folds_under_its_heading() {
    let source = "# One\n\ntext\n\n## Two\n\nmore\n\n# Three\n\nend\n";
    assert_eq!(
        in_language("markdown", source),
        vec![fold(0, 6), fold(4, 6), fold(8, 10)]
    );
    // By indentation alone, none of it would.
    assert_eq!(by_indent(source), vec![]);
}

#[test]
fn markdown_with_no_headings_is_not_one_fold() {
    assert_eq!(in_language("markdown", "one\n\ntwo\n\nthree\n"), vec![]);
}

#[test]
fn what_the_pack_does_not_name_still_folds_by_indentation() {
    // A list under a heading: the section by the pack, the list item by
    // how it is indented.
    let source = "# List\n\n- a\n  - b\n  - c\n- d\n";
    assert_eq!(
        in_language("markdown", source),
        vec![fold(0, 5), fold(2, 4)]
    );
}

#[test]
fn a_toml_table_folds_under_its_name() {
    let source = "top = 1\n\n[a]\nx = 1\ny = 2\n\n[[b]]\nz = 3\n\n[c]\n";
    assert_eq!(
        in_language("toml", source),
        vec![fold(2, 4), fold(6, 7)],
        "and a table with nothing in it does not"
    );
}

#[test]
fn a_pack_knows_whether_a_line_folds_and_what_is_around_one() {
    let source = "# One\n\ntext\n\n## Two\n\nmore\n\n# Three\n\nend\n";
    let (syntax, rope) = parsed("markdown", source);
    let folding: Vec<usize> = (0..rope.len_lines())
        .filter(|&line| syntax.can_fold(&rope, line, 4))
        .collect();
    assert_eq!(folding, vec![0, 4, 8]);
    assert_eq!(syntax.fold_around(&rope, 2, 4), Some(fold(0, 6)));
    assert_eq!(syntax.fold_around(&rope, 6, 4), Some(fold(4, 6)));
    assert_eq!(syntax.fold_around(&rope, 7, 4), None);
    assert_eq!(syntax.fold_around(&rope, 10, 4), Some(fold(8, 10)));
}

#[test]
fn before_the_first_parse_a_language_folds_by_indentation() {
    let mut languages = languages();
    let loaded = languages.get("markdown").expect("the markdown pack loads");
    let syntax = Syntax::new(loaded);
    let rope = Rope::from("# One\n\n- a\n  - b\n");
    assert_eq!(syntax.folds(&rope, 0..4, 4), vec![fold(2, 3)]);
}
