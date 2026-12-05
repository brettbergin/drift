//! Folding: putting lines away under the line before them, a view at a
//! time. What can be folded is indentation's to say, and a pack's where
//! it names something (a Markdown section). What is folded is left out
//! of the view's lines, stepped over by its cursors, and opened by a
//! cursor that lands inside it.
//!
//! A stretch of hidden lines is written here as (its first line, its
//! last), counting lines from 0.
//!
//! The pack's half needs the packs' grammars built: `make grammars`.

use std::path::PathBuf;

use drift_kernel::Engine;
use serde_json::{Value, json};

/// Lines: 0 `class A:`, 1 `def f`, 2 and 3 its body, 4 blank, 5 `def g`,
/// 6 its body, 7 blank, 8 `y = 3`.
const SOURCE: &str = "\
class A:
    def f(self):
        x = 1
        return x

    def g(self):
        pass

y = 3
";

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

/// An engine with `text` open in `language` (or in none), and its view.
fn open(text: &str, language: Option<&str>) -> (Engine, u64) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut engine = Engine::new();
    run(
        &mut engine,
        "syntax.configure",
        json!({"packs": root.join("packs"), "grammars": root.join("build/grammars")}),
    );
    let view = run(&mut engine, "doc.new", json!({"text": text}))["view"]
        .as_u64()
        .unwrap();
    if let Some(language) = language {
        run(
            &mut engine,
            "doc.set_language",
            json!({"view": view, "language": language}),
        );
        run(&mut engine, "syntax.wait", json!({"view": view}));
    }
    (engine, view)
}

fn caret(engine: &mut Engine, view: u64, line: u64, column: u64) -> Value {
    run(
        engine,
        "cursor.set",
        json!({"view": view, "line": line, "column": column}),
    )
}

/// The stretches of hidden lines an answer names.
fn hidden_in(answer: &Value) -> Vec<(u64, u64)> {
    answer["hidden"]
        .as_array()
        .unwrap_or_else(|| panic!("an answer says what is hidden: {answer}"))
        .iter()
        .map(|stretch| (stretch[0].as_u64().unwrap(), stretch[1].as_u64().unwrap()))
        .collect()
}

/// The stretches of lines `view` has hidden now.
fn hidden(engine: &mut Engine, view: u64) -> Vec<(u64, u64)> {
    hidden_in(&run(engine, "view.state", json!({"view": view})))
}

/// Where the caret of `view` is, as (line, column).
fn where_is(engine: &mut Engine, view: u64) -> (u64, u64) {
    let state = run(engine, "view.state", json!({"view": view}));
    (
        state["caret"]["line"].as_u64().unwrap(),
        state["caret"]["column"].as_u64().unwrap(),
    )
}

/// The numbers of the `count` lines `view` shows from `first`.
fn numbers(engine: &Engine, view: u64, first: u64, count: u32) -> Vec<u64> {
    let viewport = engine.viewport(view, first, count).expect("a viewport");
    viewport.lines.iter().map(|line| line.number).collect()
}

/// For each of the `count` lines `view` shows from the top: 0 for a
/// line nothing folds from, 1 for one that could be folded, 2 for one
/// that is.
fn marks(engine: &Engine, view: u64, count: u32) -> Vec<u8> {
    let viewport = engine.viewport(view, 0, count).expect("a viewport");
    viewport.lines.iter().map(|line| line.fold).collect()
}

fn fold_at(engine: &mut Engine, view: u64, line: u64) -> Value {
    run(engine, "fold.at", json!({"view": view, "line": line}))
}

fn step(engine: &mut Engine, view: u64, motion: &str) -> (u64, u64) {
    run(
        engine,
        "cursor.move",
        json!({"view": view, "motion": motion}),
    );
    where_is(engine, view)
}

fn text(engine: &mut Engine, view: u64) -> String {
    run(
        engine,
        "doc.text",
        json!({"view": view, "start": 0, "end": 100_000}),
    )
    .as_str()
    .unwrap()
    .to_owned()
}

// MARK: Folding and unfolding

#[test]
fn nothing_is_hidden_to_begin_with() {
    let (mut engine, view) = open(SOURCE, None);
    assert_eq!(hidden(&mut engine, view), vec![]);
    assert_eq!(numbers(&engine, view, 0, 4), vec![0, 1, 2, 3]);
}

#[test]
fn fold_puts_away_what_is_under_the_carets_line() {
    let (mut engine, view) = open(SOURCE, None);
    caret(&mut engine, view, 1, 4);
    let answer = run(&mut engine, "fold.at", json!({"view": view}));
    assert_eq!(hidden_in(&answer), vec![(2, 3)]);
    assert_eq!(answer["changed"], json!(false), "the text is as it was");
    assert_eq!(numbers(&engine, view, 0, 6), vec![0, 1, 4, 5, 6, 7]);
    assert_eq!(where_is(&mut engine, view), (1, 4), "and the caret too");
}

#[test]
fn fold_from_inside_puts_away_what_the_caret_is_in_and_moves_it_out() {
    let (mut engine, view) = open(SOURCE, None);
    caret(&mut engine, view, 3, 9);
    let answer = run(&mut engine, "fold.at", json!({"view": view}));
    assert_eq!(hidden_in(&answer), vec![(2, 3)]);
    assert_eq!(
        where_is(&mut engine, view),
        (1, 16),
        "to the end of the line it is folded under"
    );
    assert_eq!(hidden(&mut engine, view), vec![(2, 3)], "where it stays");
}

#[test]
fn fold_takes_a_line_instead_of_the_caret() {
    let (mut engine, view) = open(SOURCE, None);
    assert_eq!(hidden_in(&fold_at(&mut engine, view, 5)), vec![(6, 6)]);
    assert_eq!(where_is(&mut engine, view), (0, 0));
    // The blank line between the two is in the class and nothing else.
    assert_eq!(hidden_in(&fold_at(&mut engine, view, 4)), vec![(1, 6)]);
}

#[test]
fn fold_on_what_is_folded_folds_what_is_around_it() {
    let (mut engine, view) = open(SOURCE, None);
    caret(&mut engine, view, 3, 9);
    let answer = run(&mut engine, "fold.at", json!({"view": view}));
    assert_eq!(hidden_in(&answer), vec![(2, 3)]);
    assert_eq!(where_is(&mut engine, view), (1, 16));
    // Again, with the caret on the line `f`'s body is folded under:
    // the class goes too, and the caret with it to the class's line.
    let answer = run(&mut engine, "fold.at", json!({"view": view}));
    assert_eq!(hidden_in(&answer), vec![(1, 6)]);
    assert_eq!(where_is(&mut engine, view), (0, 8));
    // With nothing around the class, a third time does nothing.
    let answer = run(&mut engine, "fold.at", json!({"view": view}));
    assert_eq!(hidden_in(&answer), vec![(1, 6)]);
    // And what was folded first is folded still inside.
    let answer = run(&mut engine, "fold.open", json!({"view": view}));
    assert_eq!(hidden_in(&answer), vec![(2, 3)]);
}

#[test]
fn fold_at_a_line_whose_fold_is_folded_folds_what_is_around_it() {
    let (mut engine, view) = open(SOURCE, None);
    assert_eq!(hidden_in(&fold_at(&mut engine, view, 5)), vec![(6, 6)]);
    assert_eq!(hidden_in(&fold_at(&mut engine, view, 5)), vec![(1, 6)]);
    // A hidden line names the fold that hides it, and so climbs too.
    let (mut engine, view) = open(SOURCE, None);
    fold_at(&mut engine, view, 2);
    assert_eq!(hidden_in(&fold_at(&mut engine, view, 3)), vec![(1, 6)]);
}

#[test]
fn a_line_that_is_in_nothing_folds_nothing() {
    let (mut engine, view) = open(SOURCE, None);
    assert_eq!(hidden_in(&fold_at(&mut engine, view, 8)), vec![]);
    assert_eq!(hidden_in(&fold_at(&mut engine, view, 7)), vec![]);
    assert_eq!(hidden_in(&fold_at(&mut engine, view, 99)), vec![]);
}

#[test]
fn with_several_cursors_fold_puts_away_what_each_is_in() {
    let (mut engine, view) = open(SOURCE, None);
    caret(&mut engine, view, 2, 8);
    run(
        &mut engine,
        "cursor.add",
        json!({"view": view, "line": 6, "column": 8}),
    );
    let answer = run(&mut engine, "fold.at", json!({"view": view}));
    assert_eq!(hidden_in(&answer), vec![(2, 3), (6, 6)]);
}

#[test]
fn unfold_shows_what_is_folded_under_the_carets_line() {
    let (mut engine, view) = open(SOURCE, None);
    caret(&mut engine, view, 1, 4);
    run(&mut engine, "fold.at", json!({"view": view}));
    let answer = run(&mut engine, "fold.open", json!({"view": view}));
    assert_eq!(hidden_in(&answer), vec![]);
    // With nothing folded there, nothing happens.
    let answer = run(&mut engine, "fold.open", json!({"view": view}));
    assert_eq!(hidden_in(&answer), vec![]);
}

#[test]
fn unfold_takes_a_line_and_shows_it_if_it_is_hidden() {
    let (mut engine, view) = open(SOURCE, None);
    fold_at(&mut engine, view, 1);
    fold_at(&mut engine, view, 0);
    assert_eq!(hidden(&mut engine, view), vec![(1, 6)]);
    let answer = run(&mut engine, "fold.open", json!({"view": view, "line": 3}));
    assert_eq!(hidden_in(&answer), vec![], "both folds that hid it");
}

#[test]
fn unfolding_the_outer_of_two_leaves_the_inner_folded() {
    let (mut engine, view) = open(SOURCE, None);
    fold_at(&mut engine, view, 1);
    fold_at(&mut engine, view, 0);
    let answer = run(&mut engine, "fold.open", json!({"view": view, "line": 0}));
    assert_eq!(hidden_in(&answer), vec![(2, 3)]);
}

#[test]
fn toggle_folds_what_starts_on_a_line_and_then_unfolds_it() {
    let (mut engine, view) = open(SOURCE, None);
    let toggle = |engine: &mut Engine, line: u64| {
        hidden_in(&run(
            engine,
            "fold.toggle",
            json!({"view": view, "line": line}),
        ))
    };
    assert_eq!(toggle(&mut engine, 1), vec![(2, 3)]);
    assert_eq!(toggle(&mut engine, 1), vec![]);
    // A line that starts nothing: a click in its margin is not a
    // request to fold whatever it is in.
    assert_eq!(toggle(&mut engine, 2), vec![]);
    assert_eq!(toggle(&mut engine, 8), vec![]);
}

#[test]
fn fold_all_folds_everything_at_every_depth_and_unfold_all_shows_it() {
    let (mut engine, view) = open(SOURCE, None);
    caret(&mut engine, view, 2, 8);
    let answer = run(&mut engine, "fold.all", json!({"view": view}));
    assert_eq!(hidden_in(&answer), vec![(1, 6)]);
    assert_eq!(
        where_is(&mut engine, view),
        (0, 8),
        "a caret that was inside is at the end of the line that is left"
    );
    assert_eq!(numbers(&engine, view, 0, 4), vec![0, 7, 8, 9]);
    // What was inside is folded too: opening the outside shows that.
    let answer = run(&mut engine, "fold.open", json!({"view": view, "line": 0}));
    assert_eq!(hidden_in(&answer), vec![(2, 3), (6, 6)]);
    let answer = run(&mut engine, "fold.none", json!({"view": view}));
    assert_eq!(hidden_in(&answer), vec![]);
}

// MARK: What the view shows

#[test]
fn a_viewport_says_which_lines_could_be_folded_and_which_are() {
    let (mut engine, view) = open(SOURCE, None);
    assert_eq!(marks(&engine, view, 10), vec![1, 1, 0, 0, 0, 1, 0, 0, 0, 0]);
    fold_at(&mut engine, view, 1);
    assert_eq!(numbers(&engine, view, 0, 10), vec![0, 1, 4, 5, 6, 7, 8, 9]);
    assert_eq!(marks(&engine, view, 10), vec![1, 2, 0, 1, 0, 0, 0, 0]);
}

#[test]
fn a_viewport_starts_at_the_first_line_in_view_from_the_one_asked_for() {
    let (mut engine, view) = open(SOURCE, None);
    fold_at(&mut engine, view, 1);
    let viewport = engine.viewport(view, 2, 3).expect("a viewport");
    assert_eq!(viewport.first_line, 4);
    assert_eq!(
        viewport
            .lines
            .iter()
            .map(|line| line.number)
            .collect::<Vec<_>>(),
        vec![4, 5, 6]
    );
    assert_eq!(viewport.text(&viewport.lines[1]), "    def g(self):");
    assert_eq!(
        viewport.total_lines, 10,
        "the document is as long as it was"
    );
}

#[test]
fn what_is_folded_is_colored_and_marked_as_if_nothing_were() {
    let (mut engine, view) = open(SOURCE, Some("python"));
    let before = engine.viewport(view, 5, 1).expect("a viewport");
    let styled = before.styles(&before.lines[0]).to_vec();
    assert!(!styled.is_empty(), "a line of Python has colors");
    fold_at(&mut engine, view, 1);
    let after = engine.viewport(view, 0, 4).expect("a viewport");
    assert_eq!(after.lines[3].number, 5);
    assert_eq!(after.styles(&after.lines[3]), &styled[..]);
}

#[test]
fn the_row_estimate_leaves_out_what_is_folded() {
    let (mut engine, view) = open(SOURCE, None);
    let rows = |engine: &Engine| engine.row_estimate(view, 80, 4).expect("an estimate").rows;
    assert_eq!(rows(&engine), vec![4, 4, 2]);
    fold_at(&mut engine, view, 1);
    assert_eq!(rows(&engine), vec![2, 4, 2]);
    fold_at(&mut engine, view, 0);
    assert_eq!(rows(&engine), vec![1, 1, 2]);
}

// MARK: Cursors and folds

#[test]
fn cursors_step_over_what_is_folded() {
    let (mut engine, view) = open(SOURCE, None);
    fold_at(&mut engine, view, 1);
    caret(&mut engine, view, 1, 16);
    assert_eq!(step(&mut engine, view, "down"), (4, 0));
    assert_eq!(step(&mut engine, view, "up"), (1, 16));
    assert_eq!(step(&mut engine, view, "right"), (4, 0));
    assert_eq!(step(&mut engine, view, "left"), (1, 16));
    assert_eq!(
        hidden(&mut engine, view),
        vec![(2, 3)],
        "and it stays folded"
    );
}

#[test]
fn a_caret_put_inside_a_fold_opens_it() {
    let (mut engine, view) = open(SOURCE, None);
    fold_at(&mut engine, view, 1);
    let answer = caret(&mut engine, view, 2, 8);
    assert_eq!(hidden_in(&answer), vec![]);
    assert_eq!(where_is(&mut engine, view), (2, 8));
}

#[test]
fn a_caret_put_inside_the_inner_of_two_folds_opens_both_and_no_other() {
    let (mut engine, view) = open(SOURCE, None);
    run(&mut engine, "fold.all", json!({"view": view}));
    let answer = caret(&mut engine, view, 3, 0);
    assert_eq!(hidden_in(&answer), vec![(6, 6)]);
}

#[test]
fn a_find_that_lands_inside_a_fold_opens_it() {
    let (mut engine, view) = open(SOURCE, None);
    fold_at(&mut engine, view, 1);
    let answer = run(
        &mut engine,
        "find.next",
        json!({"view": view, "pattern": "return"}),
    );
    assert_eq!(answer["found"], json!(true));
    assert_eq!(hidden_in(&answer), vec![]);
}

#[test]
fn a_selection_over_a_fold_leaves_it_folded_and_typing_replaces_all_of_it() {
    let (mut engine, view) = open(SOURCE, None);
    fold_at(&mut engine, view, 1);
    caret(&mut engine, view, 1, 0);
    let answer = run(
        &mut engine,
        "cursor.move",
        json!({"view": view, "motion": "down", "extend": true}),
    );
    assert_eq!(hidden_in(&answer), vec![(2, 3)]);
    let answer = run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "z\n"}),
    );
    assert_eq!(hidden_in(&answer), vec![]);
    assert_eq!(
        text(&mut engine, view),
        "class A:\nz\n\n    def g(self):\n        pass\n\ny = 3\n"
    );
}

// MARK: Through edits

#[test]
fn a_fold_follows_its_text_and_undo_takes_it_back() {
    let (mut engine, view) = open(SOURCE, None);
    fold_at(&mut engine, view, 1);
    caret(&mut engine, view, 0, 0);
    let answer = run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "# top\n\n"}),
    );
    assert_eq!(hidden_in(&answer), vec![(4, 5)]);
    let answer = run(&mut engine, "edit.undo", json!({"view": view}));
    assert_eq!(hidden_in(&answer), vec![(2, 3)]);
}

#[test]
fn typing_at_the_end_of_the_line_a_fold_starts_on_leaves_it_folded() {
    let (mut engine, view) = open(SOURCE, None);
    fold_at(&mut engine, view, 1);
    caret(&mut engine, view, 1, 16);
    let answer = run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "  # f"}),
    );
    assert_eq!(hidden_in(&answer), vec![(2, 3)]);
}

#[test]
fn return_at_the_end_of_the_line_a_fold_starts_on_opens_it() {
    // The new line is the first of what was folded, and the caret is
    // on it.
    let (mut engine, view) = open(SOURCE, None);
    fold_at(&mut engine, view, 1);
    caret(&mut engine, view, 1, 16);
    let answer = run(&mut engine, "edit.newline", json!({"view": view}));
    assert_eq!(hidden_in(&answer), vec![]);
    assert_eq!(where_is(&mut engine, view).0, 2);
}

// MARK: By view

#[test]
fn each_view_folds_for_itself() {
    let (mut engine, view) = open(SOURCE, None);
    fold_at(&mut engine, view, 1);
    let other = run(&mut engine, "view.open", json!({"view": view}));
    assert_eq!(
        hidden_in(&other),
        vec![(2, 3)],
        "a new view starts as the one it was opened from"
    );
    let other = other["view"].as_u64().unwrap();
    run(&mut engine, "fold.none", json!({"view": other}));
    fold_at(&mut engine, other, 5);
    assert_eq!(hidden(&mut engine, view), vec![(2, 3)]);
    assert_eq!(hidden(&mut engine, other), vec![(6, 6)]);
    assert_eq!(numbers(&engine, view, 0, 4), vec![0, 1, 4, 5]);
    assert_eq!(numbers(&engine, other, 0, 4), vec![0, 1, 2, 3]);
    // What one view types, the other's fold follows.
    caret(&mut engine, other, 0, 0);
    run(
        &mut engine,
        "edit.insert",
        json!({"view": other, "text": "\n"}),
    );
    assert_eq!(hidden(&mut engine, view), vec![(3, 4)]);
}

// MARK: As a pack has it

#[test]
fn a_markdown_section_folds_under_its_heading() {
    let source = "# One\n\ntext\n\n## Two\n\nmore\n\n# Three\n\nend\n";
    let (mut engine, view) = open(source, Some("markdown"));
    assert_eq!(marks(&engine, view, 9), vec![1, 0, 0, 0, 1, 0, 0, 0, 1]);
    assert_eq!(hidden_in(&fold_at(&mut engine, view, 6)), vec![(5, 6)]);
    assert_eq!(hidden_in(&fold_at(&mut engine, view, 0)), vec![(1, 6)]);
    assert_eq!(numbers(&engine, view, 0, 4), vec![0, 7, 8, 9]);
    let answer = run(&mut engine, "fold.none", json!({"view": view}));
    assert_eq!(hidden_in(&answer), vec![]);
    let answer = run(&mut engine, "fold.all", json!({"view": view}));
    assert_eq!(hidden_in(&answer), vec![(1, 6), (9, 10)]);
}

#[test]
fn fold_on_a_folded_markdown_section_folds_the_section_around_it() {
    let source = "# One\n\ntext\n\n## Two\n\nmore\n\n# Three\n\nend\n";
    let (mut engine, view) = open(source, Some("markdown"));
    assert_eq!(hidden_in(&fold_at(&mut engine, view, 4)), vec![(5, 6)]);
    assert_eq!(hidden_in(&fold_at(&mut engine, view, 4)), vec![(1, 6)]);
}

// MARK: A file read again

/// A file holding `text`, open in an engine, and its view.
fn open_file(name: &str, text: &str) -> (Engine, u64, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "drift-folding-{}-{name}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    let mut engine = Engine::new();
    let view = run(&mut engine, "doc.open", json!({"path": path}))["view"]
        .as_u64()
        .unwrap();
    (engine, view, path)
}

#[test]
fn a_file_read_again_keeps_what_was_folded() {
    let (mut engine, view, path) = open_file("kept.txt", SOURCE);
    fold_at(&mut engine, view, 1);
    fold_at(&mut engine, view, 5);
    assert_eq!(hidden(&mut engine, view), vec![(2, 3), (6, 6)]);
    // Someone else puts two lines at the top, and a line in `f`: each
    // fold goes with the line it was folded under, and puts away what
    // is under that line now.
    let changed = format!(
        "import os\n\n{}",
        SOURCE.replace("x = 1\n", "x = 1\n        x += 1\n")
    );
    std::fs::write(&path, changed).unwrap();
    run(&mut engine, "doc.reload", json!({"view": view}));
    assert_eq!(hidden(&mut engine, view), vec![(4, 6), (9, 9)]);
}

#[test]
fn a_fold_whose_first_line_is_gone_is_not_folded_again() {
    let (mut engine, view, path) = open_file("gone.txt", SOURCE);
    fold_at(&mut engine, view, 1);
    fold_at(&mut engine, view, 5);
    std::fs::write(&path, SOURCE.replace("def f(self):", "def renamed(self):")).unwrap();
    run(&mut engine, "doc.reload", json!({"view": view}));
    assert_eq!(hidden(&mut engine, view), vec![(6, 6)]);
}

#[test]
fn a_fold_inside_a_fold_comes_back_inside_it() {
    let (mut engine, view, path) = open_file("inside.txt", SOURCE);
    fold_at(&mut engine, view, 1);
    fold_at(&mut engine, view, 0);
    let before = hidden(&mut engine, view);
    std::fs::write(&path, format!("{SOURCE}z = 4\n")).unwrap();
    run(&mut engine, "doc.reload", json!({"view": view}));
    assert_eq!(hidden(&mut engine, view), before);
    // Opening the outer one shows the inner one still folded.
    run(&mut engine, "fold.open", json!({"view": view, "line": 0}));
    assert_eq!(hidden(&mut engine, view), vec![(2, 3)]);
}
