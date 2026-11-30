//! Moving and selecting, with one cursor and with many. Each test reads as
//! before, action, after, in the notation of `common`.

mod common;

use common::{buffer, show};
use drift_buffer::{Motion, Selection, Selections};

/// Applies `motion` to a buffer built from `before`, `times` times.
fn moved(before: &str, motion: Motion, extend: bool, times: usize) -> String {
    let mut buffer = buffer(before);
    for _ in 0..times {
        buffer.move_cursors(motion, extend);
    }
    show(&buffer)
}

fn go(before: &str, motion: Motion) -> String {
    moved(before, motion, false, 1)
}

fn select(before: &str, motion: Motion) -> String {
    moved(before, motion, true, 1)
}

// MARK: By character

#[test]
fn left_and_right_move_one_character() {
    assert_eq!(go("ab|c", Motion::Left), "a|bc");
    assert_eq!(go("ab|c", Motion::Right), "abc|");
    assert_eq!(go("|abc", Motion::Left), "|abc");
    assert_eq!(go("abc|", Motion::Right), "abc|");
    assert_eq!(go("a\n|b", Motion::Left), "a|\nb");
    assert_eq!(go("a|\nb", Motion::Right), "a\n|b");
}

#[test]
fn left_and_right_step_over_whole_graphemes() {
    let family = "\u{1F469}\u{200D}\u{1F4BB}";
    assert_eq!(
        go(&format!("a{family}|b"), Motion::Left),
        format!("a|{family}b")
    );
    assert_eq!(
        go(&format!("a|{family}b"), Motion::Right),
        format!("a{family}|b")
    );
    assert_eq!(go("e\u{301}|", Motion::Left), "|e\u{301}");
    assert_eq!(go("a\r\n|b", Motion::Left), "a|\r\nb");
}

#[test]
fn left_and_right_collapse_a_selection_to_its_edge() {
    assert_eq!(go("a[bc|]d", Motion::Left), "a|bcd");
    assert_eq!(go("a[bc|]d", Motion::Right), "abc|d");
    assert_eq!(go("a[|bc]d", Motion::Left), "a|bcd");
    assert_eq!(go("a[|bc]d", Motion::Right), "abc|d");
}

#[test]
fn extending_keeps_the_anchor() {
    assert_eq!(select("a|bcd", Motion::Right), "a[b|]cd");
    assert_eq!(moved("a|bcd", Motion::Right, true, 3), "a[bcd|]");
    assert_eq!(select("abc|d", Motion::Left), "ab[|c]d");
    // Back across the anchor: the selection flips.
    assert_eq!(moved("a[b|]cd", Motion::Left, true, 2), "[|a]bcd");
    assert_eq!(select("a[b|]cd", Motion::Left), "a|bcd");
}

// MARK: By word

#[test]
fn word_motion_stops_at_word_edges() {
    assert_eq!(go("foo bar|", Motion::WordLeft), "foo |bar");
    assert_eq!(moved("foo bar|", Motion::WordLeft, false, 2), "|foo bar");
    assert_eq!(go("|foo bar", Motion::WordRight), "foo| bar");
    assert_eq!(moved("|foo bar", Motion::WordRight, false, 2), "foo bar|");
    assert_eq!(go("foo.bar|", Motion::WordLeft), "foo.|bar");
    assert_eq!(go("foo.|bar", Motion::WordLeft), "foo|.bar");
    assert_eq!(
        go("|snake_case next", Motion::WordRight),
        "snake_case| next"
    );
    assert_eq!(go("|   indented", Motion::WordRight), "   indented|");
}

#[test]
fn word_motion_crosses_one_line_break_at_a_time() {
    assert_eq!(go("foo\n|bar", Motion::WordLeft), "foo|\nbar");
    assert_eq!(go("foo|\nbar", Motion::WordRight), "foo\n|bar");
    assert_eq!(go("foo\n  |bar", Motion::WordLeft), "foo\n|  bar");
    assert_eq!(go("|foo", Motion::WordLeft), "|foo");
    assert_eq!(go("foo|", Motion::WordRight), "foo|");
}

// MARK: Within the line

#[test]
fn home_goes_to_the_text_then_to_the_margin() {
    assert_eq!(go("    foo|", Motion::LineStart), "    |foo");
    assert_eq!(go("    |foo", Motion::LineStart), "|    foo");
    assert_eq!(go("|    foo", Motion::LineStart), "    |foo");
    assert_eq!(go("a\nbc|d", Motion::LineStart), "a\n|bcd");
    assert_eq!(go("    |", Motion::LineStart), "|    ");
}

#[test]
fn end_goes_to_the_end_of_the_line() {
    assert_eq!(go("a|bc\ndef", Motion::LineEnd), "abc|\ndef");
    assert_eq!(go("abc\n|def", Motion::LineEnd), "abc\ndef|");
    assert_eq!(go("abc|\ndef", Motion::LineEnd), "abc|\ndef");
    assert_eq!(select("a|bc\ndef", Motion::LineEnd), "a[bc|]\ndef");
}

// MARK: Up and down

#[test]
fn up_and_down_keep_the_column() {
    assert_eq!(go("abc|def\nabcdef", Motion::Down), "abcdef\nabc|def");
    assert_eq!(go("abcdef\nabc|def", Motion::Up), "abc|def\nabcdef");
}

#[test]
fn a_short_line_does_not_lose_the_column() {
    let text = "abcde|f\nab\nabcdef";
    assert_eq!(go(text, Motion::Down), "abcdef\nab|\nabcdef");
    assert_eq!(moved(text, Motion::Down, false, 2), "abcdef\nab\nabcde|f");
    // Any other move forgets it.
    let mut buffer = buffer(text);
    buffer.move_cursors(Motion::Down, false);
    buffer.move_cursors(Motion::Left, false);
    buffer.move_cursors(Motion::Down, false);
    assert_eq!(show(&buffer), "abcdef\nab\na|bcdef");
}

#[test]
fn up_from_the_first_line_and_down_from_the_last_go_to_the_ends() {
    assert_eq!(go("ab|c\ndef", Motion::Up), "|abc\ndef");
    assert_eq!(go("abc\nd|ef", Motion::Down), "abc\ndef|");
}

#[test]
fn the_column_counts_characters_not_bytes() {
    // Two accented letters are four bytes but two columns.
    assert_eq!(
        go("\u{e9}\u{e9}|x\nabcd", Motion::Down),
        "\u{e9}\u{e9}x\nab|cd"
    );
    assert_eq!(
        go("\u{e9}\u{e9}x\nab|cd", Motion::Up),
        "\u{e9}\u{e9}|x\nabcd"
    );
}

#[test]
fn up_and_down_never_land_inside_a_grapheme() {
    // Column 1 of the second line is inside e + combining accent.
    assert_eq!(go("a|b\ne\u{301}x", Motion::Down), "ab\n|e\u{301}x");
}

#[test]
fn paging_moves_several_lines() {
    let text = "0|\n1\n2\n3\n4\n5";
    assert_eq!(go(text, Motion::PageDown(3)), "0\n1\n2\n3|\n4\n5");
    assert_eq!(go(text, Motion::PageDown(99)), "0\n1\n2\n3\n4\n5|");
    assert_eq!(
        go("0\n1\n2\n3\n4|\n5", Motion::PageUp(2)),
        "0\n1\n2|\n3\n4\n5"
    );
    assert_eq!(go("0\n1\n2|", Motion::PageUp(99)), "|0\n1\n2");
}

// MARK: Whole document

#[test]
fn document_start_and_end() {
    assert_eq!(go("ab\nc|d\nef", Motion::DocumentStart), "|ab\ncd\nef");
    assert_eq!(go("ab\nc|d\nef", Motion::DocumentEnd), "ab\ncd\nef|");
    assert_eq!(select("ab\nc|d\nef", Motion::DocumentEnd), "ab\nc[d\nef|]");
}

#[test]
fn select_all() {
    let mut buffer = buffer("ab|c\nd|ef");
    buffer.select_all();
    assert_eq!(show(&buffer), "[abc\ndef|]");
}

// MARK: Selecting by click

#[test]
fn selecting_the_word_at_an_offset() {
    let at = |spec: &str, offset: usize| {
        let mut buffer = buffer(spec);
        buffer.select_word_at(offset);
        show(&buffer)
    };
    assert_eq!(at("foo bar baz", 5), "foo [bar|] baz");
    assert_eq!(at("foo bar baz", 4), "foo [bar|] baz");
    assert_eq!(at("foo bar baz", 7), "foo [bar|] baz");
    assert_eq!(at("foo  bar", 4), "foo[  |]bar");
    assert_eq!(at("a.b", 1), "a[.|]b");
    assert_eq!(at("snake_case", 3), "[snake_case|]");
    assert_eq!(at("", 0), "|");
}

#[test]
fn selecting_the_line_at_an_offset() {
    let at = |spec: &str, offset: usize| {
        let mut buffer = buffer(spec);
        buffer.select_line_at(offset);
        show(&buffer)
    };
    // The line break is part of the selection, so typing replaces the line.
    assert_eq!(at("one\ntwo\nthree", 5), "one\n[two\n|]three");
    assert_eq!(at("one\ntwo\nthree", 9), "one\ntwo\n[three|]");
}

#[test]
fn setting_the_cursor_and_dragging_from_it() {
    let mut buffer = buffer("hello world");
    buffer.set_cursor(6, false);
    assert_eq!(show(&buffer), "hello |world");
    buffer.set_cursor(11, true);
    assert_eq!(show(&buffer), "hello [world|]");
    buffer.set_cursor(2, true);
    assert_eq!(show(&buffer), "he[|llo ]world");
}

#[test]
fn positions_are_clamped_to_the_text_and_to_characters() {
    let mut buffer = buffer("a\u{e9}b");
    buffer.set_cursor(99, false);
    assert_eq!(show(&buffer), "a\u{e9}b|");
    // Byte 2 is inside the two-byte letter.
    buffer.set_cursor(2, false);
    assert_eq!(show(&buffer), "a|\u{e9}b");
    buffer.set_selections(Selections::new(vec![Selection::new(2, 99)], 0));
    assert_eq!(show(&buffer), "a[\u{e9}b|]");
}

// MARK: Many cursors

#[test]
fn every_cursor_moves() {
    assert_eq!(go("a|bc\nd|ef", Motion::Right), "ab|c\nde|f");
    assert_eq!(go("a|bc\nd|ef", Motion::LineEnd), "abc|\ndef|");
    assert_eq!(select("a|bc\nd|ef", Motion::LineEnd), "a[bc|]\nd[ef|]");
}

#[test]
fn cursors_that_meet_become_one() {
    assert_eq!(moved("a|b|c", Motion::Left, false, 2), "|abc");
    assert_eq!(go("a|b|c\nd", Motion::LineEnd), "abc|\nd");
    assert_eq!(go("a|b\nc|d", Motion::DocumentStart), "|ab\ncd");
}

#[test]
fn selections_that_overlap_become_one() {
    assert_eq!(moved("a|b|cd", Motion::Right, true, 2), "a[bcd|]");
    let overlapping = Selections::new(
        vec![
            Selection::new(0, 3),
            Selection::new(2, 5),
            Selection::new(7, 7),
        ],
        0,
    );
    assert_eq!(
        overlapping.items(),
        [Selection::new(0, 5), Selection::caret(7)]
    );
    // Touching is not overlapping.
    let touching = Selections::new(vec![Selection::new(3, 6), Selection::new(0, 3)], 0);
    assert_eq!(
        touching.items(),
        [Selection::new(0, 3), Selection::new(3, 6)]
    );
}

#[test]
fn selections_are_kept_in_order_and_remember_the_primary() {
    let selections = Selections::new(
        vec![
            Selection::caret(9),
            Selection::caret(1),
            Selection::caret(5),
        ],
        0,
    );
    assert_eq!(
        selections.items(),
        [
            Selection::caret(1),
            Selection::caret(5),
            Selection::caret(9)
        ]
    );
    assert_eq!(selections.primary(), Selection::caret(9));
    assert_eq!(
        Selections::new(Vec::new(), 0).items(),
        [Selection::caret(0)],
        "never empty"
    );
}

#[test]
fn adding_a_cursor() {
    let mut buffer = buffer("ab|cdef");
    buffer.add_cursor(4);
    assert_eq!(show(&buffer), "ab|cd|ef");
    assert_eq!(buffer.selections().primary(), Selection::caret(4));
    // Adding where one already is removes it instead, as Option+click does.
    buffer.add_cursor(2);
    assert_eq!(show(&buffer), "abcd|ef");
    // The last cursor cannot be removed.
    buffer.add_cursor(4);
    assert_eq!(show(&buffer), "abcd|ef");
}

#[test]
fn adding_cursors_above_and_below() {
    let mut buffer = buffer("abcd\nab|cd\nabcd");
    buffer.add_cursor_vertically(1);
    assert_eq!(show(&buffer), "abcd\nab|cd\nab|cd");
    buffer.add_cursor_vertically(-1);
    assert_eq!(show(&buffer), "ab|cd\nab|cd\nab|cd");
    // Nothing above the first line or below the last.
    buffer.add_cursor_vertically(-1);
    buffer.add_cursor_vertically(1);
    assert_eq!(show(&buffer), "ab|cd\nab|cd\nab|cd");
}

#[test]
fn a_cursor_added_below_a_short_line_stops_at_its_end() {
    let mut buffer = buffer("abcd|\nab\nabcdef");
    buffer.add_cursor_vertically(1);
    assert_eq!(show(&buffer), "abcd|\nab|\nabcdef");
}

#[test]
fn escape_keeps_only_the_primary_cursor() {
    let mut buffer = buffer("a|b|c|");
    buffer.keep_primary_selection();
    assert_eq!(show(&buffer), "abc|");
}

#[test]
fn selecting_the_next_occurrence() {
    let mut buffer = buffer("foo bar f|oo foo");
    // First press: the word under the caret.
    buffer.select_next_occurrence();
    assert_eq!(show(&buffer), "foo bar [foo|] foo");
    buffer.select_next_occurrence();
    assert_eq!(show(&buffer), "foo bar [foo|] [foo|]");
    // Wraps around to the first one.
    buffer.select_next_occurrence();
    assert_eq!(show(&buffer), "[foo|] bar [foo|] [foo|]");
    // No more: nothing changes.
    buffer.select_next_occurrence();
    assert_eq!(show(&buffer), "[foo|] bar [foo|] [foo|]");
}

#[test]
fn the_selected_text_of_each_cursor() {
    assert_eq!(buffer("a[bc|]d[e|]f|").selected_text(), ["bc", "e", ""]);
}

#[test]
fn pasting_one_line_per_cursor() {
    let pasted = |spec: &str, text: &str| {
        let mut buffer = buffer(spec);
        buffer.paste(text);
        show(&buffer)
    };
    assert_eq!(pasted("|a\n|b\n|c", "1\n2\n3"), "1|a\n2|b\n3|c");
    // A different number of lines: every cursor gets all of it.
    assert_eq!(pasted("|a\n|b", "x\ny\nz"), "x\ny\nz|a\nx\ny\nz|b");
    assert_eq!(pasted("a|b", "1\n2"), "a1\n2|b");
}
