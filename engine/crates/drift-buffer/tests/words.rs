//! The word at a place: what a name is made of, found from a caret.
//!
//! A caret is between two characters, so it is "at" the word on either
//! side of it: in one, before its first letter, or after its last.
//! Where there is no word on either side there is none.

mod common;

use common::buffer;

#[test]
fn a_caret_in_a_word_is_at_that_word() {
    let buffer = buffer("let total_2 = count;\n");
    for offset in 4..=11 {
        assert_eq!(buffer.word_at(offset), Some(4..11), "at {offset}");
    }
}

#[test]
fn a_caret_between_two_words_is_at_the_one_it_touches() {
    //            0123456789
    let buffer = buffer("ab  cd(ef)\n");
    assert_eq!(buffer.word_at(2), Some(0..2), "after ab");
    assert_eq!(buffer.word_at(4), Some(4..6), "before cd");
    assert_eq!(
        buffer.word_at(6),
        Some(4..6),
        "after cd, before the bracket"
    );
    assert_eq!(
        buffer.word_at(7),
        Some(7..9),
        "after the bracket, before ef"
    );
}

#[test]
fn where_no_word_touches_the_caret_there_is_none() {
    //            0123456789
    let buffer = buffer("ab  cd ((\n\nx");
    assert_eq!(buffer.word_at(3), None, "between two spaces");
    assert_eq!(buffer.word_at(8), None, "between two brackets");
    assert_eq!(buffer.word_at(10), None, "on an empty line");
}

#[test]
fn the_ends_of_the_text_are_places_like_any_other() {
    let buffer = buffer("first last");
    assert_eq!(buffer.word_at(0), Some(0..5));
    assert_eq!(buffer.word_at(10), Some(6..10));
    assert_eq!(buffer.word_at(999), Some(6..10), "past the end is the end");
    assert_eq!(common::buffer("").word_at(0), None);
}

#[test]
fn a_word_may_be_in_any_script() {
    // "naïve" is 6 bytes, "名前" is 6.
    let buffer = buffer("naïve 名前;");
    assert_eq!(buffer.word_at(3), Some(0..6), "inside the two bytes of ï");
    assert_eq!(buffer.word_at(8), Some(7..13), "inside the first character");
    assert_eq!(buffer.word_at(13), Some(7..13));
}
