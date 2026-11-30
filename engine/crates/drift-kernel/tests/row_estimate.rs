//! An estimate of how many rows a document's lines take when they are
//! wrapped, from nothing but their lengths.
//!
//! The shell wraps with its font and only measures the lines it shows.
//! Its scroll bar needs to know roughly how many rows the rest come to,
//! so the engine counts: a line that fits in `columns` characters is one
//! row, and a longer one takes more, the rows after the first being
//! narrower by the line's own indentation, as the shell draws them. It is
//! an estimate (a wide character counts as one, and words are not kept
//! whole), and it is summed over blocks of lines so that a large file is
//! a short list.

use drift_kernel::{Engine, MAX_ESTIMATE_BYTES};
use serde_json::{Value, json};

/// A new document holding `text`: the id of its first view.
fn document(engine: &mut Engine, text: &str) -> u64 {
    let args = if text.is_empty() {
        json!({})
    } else {
        json!({"text": text})
    };
    engine.run("doc.new", args).expect("doc.new")["view"]
        .as_u64()
        .expect("a view")
}

/// The estimate for `text`: how many lines, and the rows of each block.
fn estimate(text: &str, columns: u32, block: u32) -> Option<(u64, Vec<u32>)> {
    let mut engine = Engine::new();
    let view = document(&mut engine, text);
    engine
        .row_estimate(view, columns, block)
        .map(|estimate| (estimate.lines, estimate.rows))
}

/// The estimated rows of each line of `text`.
fn rows(text: &str, columns: u32) -> Vec<u32> {
    estimate(text, columns, 1).expect("an estimate").1
}

#[test]
fn a_line_that_fits_is_one_row() {
    assert_eq!(rows("short", 20), [1]);
    assert_eq!(rows("exactly twenty chars", 20), [1]);
    assert_eq!(rows("", 20), [1], "an empty document is one empty line");
    assert_eq!(rows("one\n\nthree", 20), [1, 1, 1]);
}

#[test]
fn a_longer_line_takes_a_row_for_every_columns_characters() {
    let x = |count: usize| "x".repeat(count);
    assert_eq!(rows(&x(21), 20), [2]);
    assert_eq!(rows(&x(40), 20), [2]);
    assert_eq!(rows(&x(41), 20), [3]);
    assert_eq!(rows(&x(45), 20), [3]);
    assert_eq!(rows(&x(600), 20), [30]);
    assert_eq!(
        rows(&format!("{}\nshort\n{}", x(45), x(100)), 20),
        [3, 1, 5]
    );
}

#[test]
fn rows_after_the_first_are_narrower_by_the_lines_indentation() {
    // Four blanks and forty characters: 20 on the first row, then 16 to
    // a row beside the indentation.
    assert_eq!(rows(&format!("    {}", "x".repeat(40)), 20), [3]);
    assert_eq!(rows(&format!("    {}", "x".repeat(48)), 20), [3]);
    assert_eq!(rows(&format!("    {}", "x".repeat(49)), 20), [4]);
    assert_eq!(
        rows(&format!("\t\t{}", "x".repeat(40)), 20),
        [3],
        "a tab is a character of indentation"
    );
}

#[test]
fn indentation_deeper_than_half_the_columns_is_not_repeated() {
    // As the shell wraps it: with ten columns or fewer left, the rows
    // after the first start at the edge.
    assert_eq!(
        rows(&format!("{}{}", " ".repeat(14), "x".repeat(26)), 20),
        [2]
    );
    assert_eq!(
        rows(&format!("{}{}", " ".repeat(14), "x".repeat(27)), 20),
        [3]
    );
    assert_eq!(
        rows(&format!("{}{}", " ".repeat(10), "x".repeat(20)), 20),
        [2]
    );
    assert_eq!(
        rows(&format!("{}{}", " ".repeat(10), "x".repeat(21)), 20),
        [3]
    );
    // A line that is all blank has no text to hang under.
    assert_eq!(rows(&" ".repeat(45), 20), [3]);
}

#[test]
fn length_is_counted_as_the_shell_counts_columns() {
    // UTF-16 units: an accented letter is one, an emoji two.
    assert_eq!(rows(&"\u{E9}".repeat(20), 20), [1]);
    assert_eq!(rows(&"\u{E9}".repeat(21), 20), [2]);
    assert_eq!(rows(&"\u{1F600}".repeat(10), 20), [1]);
    assert_eq!(rows(&"\u{1F600}".repeat(11), 20), [2]);
    // A carriage return before the line break is part of the break.
    assert_eq!(rows(&format!("{}\r\nnext", "x".repeat(20)), 20), [1, 1]);
}

#[test]
fn a_text_that_ends_in_a_line_break_has_an_empty_last_line() {
    assert_eq!(estimate("one\ntwo\n", 20, 1), Some((3, vec![1, 1, 1])));
}

#[test]
fn blocks_add_up_their_lines() {
    let text = format!(
        "{}\nshort\n{}\nshort\nshort",
        "x".repeat(45),
        "x".repeat(100)
    );
    assert_eq!(estimate(&text, 20, 1), Some((5, vec![3, 1, 5, 1, 1])));
    assert_eq!(
        estimate(&text, 20, 2),
        Some((5, vec![4, 6, 1])),
        "the last block has what is left"
    );
    assert_eq!(estimate(&text, 20, 5), Some((5, vec![11])));
    assert_eq!(estimate(&text, 20, 100), Some((5, vec![11])));
}

#[test]
fn it_follows_the_text() {
    let mut engine = Engine::new();
    let view = document(&mut engine, "short");
    assert_eq!(
        engine.row_estimate(view, 20, 1).expect("an estimate").rows,
        [1]
    );
    engine
        .run("edit.insert", json!({"view": view, "text": "x".repeat(40)}))
        .expect("edit.insert");
    assert_eq!(
        engine.row_estimate(view, 20, 1).expect("an estimate").rows,
        [3]
    );
    engine
        .run("edit.newline", json!({"view": view}))
        .expect("edit.newline");
    let estimate = engine.row_estimate(view, 20, 1).expect("an estimate");
    assert_eq!((estimate.lines, estimate.rows), (2, vec![2, 1]));
}

#[test]
fn a_document_can_be_named_by_its_id_or_by_any_view() {
    let mut engine = Engine::new();
    let info = engine
        .run("doc.new", json!({"text": "x".repeat(45)}))
        .expect("doc.new");
    let (doc, first) = (
        info["id"].as_u64().expect("an id"),
        info["view"].as_u64().expect("a view"),
    );
    let second = engine
        .run("view.open", json!({"view": first}))
        .expect("view.open")["view"]
        .as_u64()
        .expect("a view");
    for id in [doc, first, second] {
        assert_eq!(
            engine.row_estimate(id, 20, 1).expect("an estimate").rows,
            [3]
        );
    }
    assert!(
        engine.row_estimate(doc + 100, 20, 1).is_none(),
        "no such view"
    );
}

#[test]
fn there_is_no_estimate_for_no_columns_or_no_block() {
    assert_eq!(estimate("text", 0, 1), None);
    assert_eq!(estimate("text", 20, 0), None);
}

#[test]
fn a_text_too_large_to_count_quickly_has_no_estimate() {
    let line = format!("{}\n", "x".repeat(1023));
    let under = line.repeat(MAX_ESTIMATE_BYTES / 1024);
    assert_eq!(under.len(), MAX_ESTIMATE_BYTES);
    let estimate = estimate(&under, 100, 4096).expect("an estimate at the limit");
    assert_eq!(estimate.0, (MAX_ESTIMATE_BYTES / 1024) as u64 + 1);

    let over = format!("{under}x");
    let mut engine = Engine::new();
    let view = document(&mut engine, &over);
    assert!(engine.row_estimate(view, 100, 4096).is_none());
    // The document is otherwise as usable as any.
    let _: Value = engine
        .run("edit.insert", json!({"view": view, "text": "y"}))
        .expect("edit.insert");
}
