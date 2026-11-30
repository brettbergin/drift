//! Lines too long to hand over whole.
//!
//! A viewport gives the shell each visible line's text to shape and draw.
//! That stops being reasonable for a line of megabytes (a minified file, a
//! log record), so a line longer than `MAX_LINE_BYTES` is marked long and
//! its text is not in the viewport. The shell asks for it in slices of
//! columns instead (`Engine::line_slice`), a screen's worth at a time,
//! with the carets and selections that fall in each slice. Nothing is cut:
//! every part of the line can be asked for.

use drift_kernel::{Engine, MAX_LINE_BYTES, Viewport};
use serde_json::{Value, json};

fn run(engine: &mut Engine, name: &str, args: Value) -> Value {
    engine
        .run(name, args)
        .unwrap_or_else(|error| panic!("{name} failed: {error:?}"))
}

/// A new document holding `text`: the id of its first view, whose caret
/// is at the start.
fn document(engine: &mut Engine, text: &str) -> u64 {
    run(engine, "doc.new", json!({"text": text}))["view"]
        .as_u64()
        .expect("a view")
}

fn at(line: u64, column: u64) -> Value {
    json!({"line": line, "column": column})
}

fn place(engine: &mut Engine, view: u64, cursors: Value) {
    run(
        engine,
        "cursor.set_all",
        json!({"view": view, "cursors": cursors}),
    );
}

/// One slice: where it starts, its text, the whole line's length, its
/// carets as (column in the slice, primary), and its selected stretches
/// as (start, end, through the line's end), in columns of the slice.
#[derive(Debug, PartialEq)]
struct Slice {
    start: u64,
    text: String,
    length: u64,
    carets: Vec<(u32, bool)>,
    spans: Vec<(u32, u32, bool)>,
}

fn slice(engine: &Engine, view: u64, line: u64, start: u64, count: u32) -> Option<Slice> {
    let found: Viewport = engine.line_slice(view, line, start, count)?;
    assert_eq!(found.lines.len(), 1, "a slice is of one line");
    assert_eq!(found.first_line, line);
    let only = &found.lines[0];
    Some(Slice {
        start: only.start,
        text: found.text(only).to_owned(),
        length: only.length,
        carets: found
            .carets(only)
            .iter()
            .map(|caret| (caret.column, caret.primary))
            .collect(),
        spans: found
            .selections(only)
            .iter()
            .map(|span| (span.start, span.end, span.through_line_end))
            .collect(),
    })
}

/// The text of a slice, for when nothing else about it matters.
fn text(engine: &Engine, view: u64, line: u64, start: u64, count: u32) -> String {
    slice(engine, view, line, start, count)
        .expect("a slice")
        .text
}

/// 0123456789 over and over.
fn ruler(count: usize) -> String {
    (0..count)
        .map(|index| char::from(b'0' + (index % 10) as u8))
        .collect()
}

// MARK: The viewport

#[test]
fn a_viewport_says_how_long_each_line_is() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "one\n\nna\u{EF}ve \u{1F600}\r\nlast");
    let shown = engine.viewport(view, 0, 10).expect("a viewport");
    let lengths: Vec<u64> = shown.lines.iter().map(|line| line.length).collect();
    // In UTF-16 units, as columns are: the emoji is two, and the carriage
    // return before a line break is not part of the line.
    assert_eq!(lengths, [3, 0, 8, 4]);
    assert!(shown.lines.iter().all(|line| !line.long && line.start == 0));
}

#[test]
fn a_line_up_to_the_limit_is_handed_over_whole() {
    let mut engine = Engine::new();
    let most = "x".repeat(MAX_LINE_BYTES);
    let view = document(&mut engine, &format!("{most}\nshort"));
    let shown = engine.viewport(view, 0, 2).expect("a viewport");
    assert!(!shown.lines[0].long);
    assert_eq!(shown.text(&shown.lines[0]).len(), MAX_LINE_BYTES);
    assert_eq!(shown.lines[0].length, MAX_LINE_BYTES as u64);
}

#[test]
fn a_longer_line_is_marked_long_and_its_text_is_left_out() {
    let mut engine = Engine::new();
    let long = "x".repeat(MAX_LINE_BYTES + 1);
    let view = document(&mut engine, &format!("{long}\nshort"));
    let shown = engine.viewport(view, 0, 2).expect("a viewport");
    assert!(shown.lines[0].long);
    assert_eq!(
        shown.text(&shown.lines[0]),
        "",
        "not cut: left for the slices"
    );
    assert_eq!(
        shown.lines[0].length,
        MAX_LINE_BYTES as u64 + 1,
        "all of it, though"
    );
    assert!(
        shown.carets(&shown.lines[0]).is_empty(),
        "its carets come with its slices"
    );
    assert_eq!(
        (shown.primary_line, shown.primary_column),
        (0, 0),
        "where the view's caret is is still said"
    );
    // The lines around it are as ever.
    assert!(!shown.lines[1].long);
    assert_eq!(shown.text(&shown.lines[1]), "short");
}

#[test]
fn long_is_about_bytes_and_length_about_columns() {
    let mut engine = Engine::new();
    // Three bytes and one column each: long before it has many columns.
    let wide = "\u{65E5}".repeat(MAX_LINE_BYTES / 3 + 1);
    let view = document(&mut engine, &wide);
    let shown = engine.viewport(view, 0, 1).expect("a viewport");
    assert!(shown.lines[0].long);
    assert_eq!(shown.lines[0].length, (MAX_LINE_BYTES / 3 + 1) as u64);
}

// MARK: Slices

#[test]
fn a_slice_is_a_stretch_of_columns_of_one_line() {
    let mut engine = Engine::new();
    let view = document(&mut engine, &format!("first\n{}\nlast", ruler(100_000)));
    let found = slice(&engine, view, 1, 50_000, 20).expect("a slice");
    assert_eq!(found.start, 50_000);
    assert_eq!(found.text, "01234567890123456789");
    assert_eq!(found.length, 100_000);
    assert_eq!(
        text(&engine, view, 1, 99_995, 20),
        "56789",
        "what is left of the line"
    );
    assert_eq!(text(&engine, view, 1, 0, 5), "01234");
}

#[test]
fn slices_laid_end_to_end_are_the_whole_line() {
    let mut engine = Engine::new();
    let line = format!(
        "{}na\u{EF}ve \u{1F600} \u{65E5}\u{672C}\u{8A9E} ",
        ruler(37)
    )
    .repeat(900);
    let view = document(&mut engine, &format!("{line}\nnext"));
    let length = engine.viewport(view, 0, 1).expect("a viewport").lines[0].length;
    assert!(line.len() > MAX_LINE_BYTES);
    for size in [1u32, 7, 1024] {
        let mut whole = String::new();
        let mut start = 0u64;
        while start < length {
            let piece = slice(&engine, view, 0, start, size).expect("a slice");
            assert!(
                piece.start <= start,
                "a slice starts at or before where it was asked to"
            );
            whole.push_str(&piece.text);
            start += u64::from(size);
        }
        assert_eq!(whole, line, "in slices of {size}");
    }
}

#[test]
fn a_slice_does_not_start_or_end_inside_a_character() {
    let mut engine = Engine::new();
    // a(0) emoji(1,2) b(3) emoji(4,5) c(6)
    let view = document(&mut engine, "a\u{1F600}b\u{1F600}c");
    let found = slice(&engine, view, 0, 2, 3).expect("a slice");
    assert_eq!(
        found.start, 1,
        "back to the start of the emoji it was asked to start inside"
    );
    assert_eq!(
        found.text, "\u{1F600}b",
        "and up to the emoji it would have ended inside"
    );
    assert_eq!(text(&engine, view, 0, 5, 2), "\u{1F600}c");
}

#[test]
fn nor_between_a_letter_and_its_accent() {
    let mut engine = Engine::new();
    // e, a combining acute accent, x: the accent belongs to the e.
    let view = document(&mut engine, "e\u{301}x");
    let found = slice(&engine, view, 0, 1, 2).expect("a slice");
    assert_eq!(found.start, 0);
    assert_eq!(found.text, "e\u{301}x");
    assert_eq!(
        text(&engine, view, 0, 0, 1),
        "",
        "the cluster is in the slice it starts in"
    );
}

#[test]
fn a_slice_past_the_end_of_the_line_is_empty_and_says_where_the_end_is() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "short\nnext");
    let found = slice(&engine, view, 0, 99, 10).expect("a slice");
    assert_eq!((found.start, found.text.as_str(), found.length), (5, "", 5));
    assert_eq!(text(&engine, view, 0, 3, 0), "", "no columns asked for");
}

#[test]
fn a_slice_stops_at_the_line_break() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "one\r\ntwo\n");
    assert_eq!(text(&engine, view, 0, 0, 100), "one");
    assert_eq!(text(&engine, view, 1, 0, 100), "two");
    assert_eq!(text(&engine, view, 2, 0, 100), "", "the empty last line");
}

#[test]
fn there_is_no_slice_of_a_line_or_a_view_that_is_not_there() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "one\ntwo");
    assert!(engine.line_slice(view, 2, 0, 10).is_none());
    assert!(engine.line_slice(view + 100, 0, 0, 10).is_none());
}

#[test]
fn a_slice_carries_the_carets_in_it() {
    let mut engine = Engine::new();
    let view = document(&mut engine, &ruler(100_000));
    place(
        &mut engine,
        view,
        json!([
            {"anchor": at(0, 50_010), "head": at(0, 50_010)},
            {"anchor": at(0, 70_000), "head": at(0, 70_000)},
        ]),
    );
    assert_eq!(
        slice(&engine, view, 0, 50_000, 20).expect("a slice").carets,
        [(10, true)]
    );
    assert_eq!(
        slice(&engine, view, 0, 69_990, 20).expect("a slice").carets,
        [(10, false)]
    );
    assert!(
        slice(&engine, view, 0, 0, 20)
            .expect("a slice")
            .carets
            .is_empty()
    );
    // A caret where one slice ends and the next starts is in both: the
    // shell knows which of them it is drawing an end of.
    assert_eq!(
        slice(&engine, view, 0, 49_990, 20).expect("a slice").carets,
        [(20, true)]
    );
    assert_eq!(
        slice(&engine, view, 0, 50_010, 20).expect("a slice").carets,
        [(0, true)]
    );
}

#[test]
fn and_the_part_of_each_selection_in_it() {
    let mut engine = Engine::new();
    let view = document(&mut engine, &format!("{}\nnext", ruler(100_000)));
    place(
        &mut engine,
        view,
        json!([{"anchor": at(0, 50_005), "head": at(0, 50_030)}]),
    );
    assert_eq!(
        slice(&engine, view, 0, 50_000, 20).expect("a slice").spans,
        [(5, 20, false)]
    );
    assert_eq!(
        slice(&engine, view, 0, 50_020, 20).expect("a slice").spans,
        [(0, 10, false)]
    );
    assert!(
        slice(&engine, view, 0, 50_040, 20)
            .expect("a slice")
            .spans
            .is_empty()
    );
    assert!(
        slice(&engine, view, 0, 0, 20)
            .expect("a slice")
            .spans
            .is_empty()
    );
    // The caret is at the selection's moving end.
    assert_eq!(
        slice(&engine, view, 0, 50_020, 20).expect("a slice").carets,
        [(10, true)]
    );
}

#[test]
fn a_selection_that_runs_on_past_the_line_says_so_in_the_slice_that_reaches_its_end() {
    let mut engine = Engine::new();
    let view = document(&mut engine, &format!("{}\nnext", ruler(100_000)));
    place(
        &mut engine,
        view,
        json!([{"anchor": at(0, 99_990), "head": at(1, 2)}]),
    );
    assert_eq!(
        slice(&engine, view, 0, 99_980, 20).expect("a slice").spans,
        [(10, 20, true)]
    );
    assert_eq!(
        slice(&engine, view, 0, 99_980, 15).expect("a slice").spans,
        [(10, 15, false)],
        "this slice stops short of the line's end"
    );
    // A slice of nothing at the very end still shows the line break selected.
    assert_eq!(
        slice(&engine, view, 0, 100_000, 20).expect("a slice").spans,
        [(0, 0, true)]
    );
    assert_eq!(
        slice(&engine, view, 1, 0, 20).expect("a slice").spans,
        [(0, 2, false)]
    );
}

#[test]
fn each_view_has_its_own_carets_in_a_slice() {
    let mut engine = Engine::new();
    let first = document(&mut engine, &ruler(100_000));
    let second = run(&mut engine, "view.open", json!({"view": first}))["view"]
        .as_u64()
        .expect("a view");
    place(
        &mut engine,
        first,
        json!([{"anchor": at(0, 5), "head": at(0, 5)}]),
    );
    place(
        &mut engine,
        second,
        json!([{"anchor": at(0, 15), "head": at(0, 15)}]),
    );
    assert_eq!(
        slice(&engine, first, 0, 0, 20).expect("a slice").carets,
        [(5, true)]
    );
    assert_eq!(
        slice(&engine, second, 0, 0, 20).expect("a slice").carets,
        [(15, true)]
    );
}

#[test]
fn a_long_line_is_edited_like_any_other() {
    let mut engine = Engine::new();
    let view = document(&mut engine, &ruler(100_000));
    place(
        &mut engine,
        view,
        json!([{"anchor": at(0, 99_998), "head": at(0, 99_998)}]),
    );
    let change = run(
        &mut engine,
        "edit.insert",
        json!({"view": view, "text": "END"}),
    );
    assert_eq!(change["caret"], at(0, 100_001));
    let tail = slice(&engine, view, 0, 99_990, 100).expect("a slice");
    assert_eq!(tail.text, "01234567END89");
    assert_eq!(tail.length, 100_003);
    assert_eq!(tail.carets, [(11, true)]);
}
