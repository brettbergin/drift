//! Where a cursor may stop: between grapheme clusters, and at the edges of
//! words.
//!
//! A grapheme cluster is what a reader calls one character: a letter with
//! its accents, an emoji with its modifiers, a flag, a CR LF pair. The
//! rules come from Unicode (UAX #29) through `unicode-segmentation`.

use drift_rope::Rope;
use unicode_segmentation::GraphemeCursor;

/// How much text on each side of a position is looked at to find the
/// cluster edge. Clusters are a few bytes; a kilobyte is far more than any
/// real one needs.
const WINDOW: usize = 1024;

/// The text around `offset`, where the copy starts in the rope, and
/// `offset` within the copy.
fn window(rope: &Rope, offset: usize) -> (String, usize, usize) {
    let offset = rope.floor_char_boundary(offset);
    let start = rope.floor_char_boundary(offset.saturating_sub(WINDOW));
    let end = rope.floor_char_boundary(offset.saturating_add(WINDOW));
    (rope.slice_to_string(start..end), start, offset - start)
}

/// The first cluster edge after `offset`; the end of the text if none.
pub fn next_grapheme(rope: &Rope, offset: usize) -> usize {
    if offset >= rope.len_bytes() {
        return rope.len_bytes();
    }
    let (text, start, local) = window(rope, offset);
    match GraphemeCursor::new(local, text.len(), true).next_boundary(&text, 0) {
        Ok(Some(edge)) => start + edge,
        _ => rope.len_bytes().min(start + text.len()),
    }
}

/// The last cluster edge before `offset`; the start of the text if none.
pub fn prev_grapheme(rope: &Rope, offset: usize) -> usize {
    let (text, start, local) = window(rope, offset);
    if local == 0 {
        return start;
    }
    match GraphemeCursor::new(local, text.len(), true).prev_boundary(&text, 0) {
        Ok(Some(edge)) => start + edge,
        _ => start,
    }
}

/// `offset` if a cursor may stop there, else the cluster edge before it.
pub fn floor_grapheme(rope: &Rope, offset: usize) -> usize {
    let (text, start, local) = window(rope, offset);
    if local == 0 || local == text.len() {
        return start + local;
    }
    match GraphemeCursor::new(local, text.len(), true).is_boundary(&text, 0) {
        Ok(true) => start + local,
        _ => prev_grapheme(rope, start + local),
    }
}

/// What a character is for word movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// Letters, digits, and underscore.
    Word,
    /// Spaces and tabs.
    Space,
    /// A line break.
    Newline,
    /// Everything else.
    Punctuation,
}

pub fn class(ch: char) -> Class {
    if ch == '\n' || ch == '\r' {
        Class::Newline
    } else if ch.is_whitespace() {
        Class::Space
    } else if ch.is_alphanumeric() || ch == '_' {
        Class::Word
    } else {
        Class::Punctuation
    }
}

/// The characters from `offset` to the end, with where each starts.
pub fn chars_forward(rope: &Rope, offset: usize) -> impl Iterator<Item = (usize, char)> + '_ {
    let start = rope.floor_char_boundary(offset);
    let mut at = start;
    rope.chunks(start..rope.len_bytes()).flat_map(move |chunk| {
        let base = at;
        at += chunk.len();
        chunk
            .char_indices()
            .map(move |(index, ch)| (base + index, ch))
    })
}

/// The characters before `offset`, nearest first, with where each starts.
pub fn chars_backward(rope: &Rope, offset: usize) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut end = rope.floor_char_boundary(offset);
    let mut pending: Vec<(usize, char)> = Vec::new();
    std::iter::from_fn(move || {
        if pending.is_empty() {
            if end == 0 {
                return None;
            }
            let start = rope.floor_char_boundary(end.saturating_sub(WINDOW));
            let text = rope.slice_to_string(start..end);
            pending = text
                .char_indices()
                .map(|(index, ch)| (start + index, ch))
                .collect();
            end = start;
        }
        pending.pop()
    })
}

/// Where Option+Left stops: the start of the word before `offset`. Spaces
/// are skipped first; a line break is one stop of its own.
pub fn word_left(rope: &Rope, offset: usize) -> usize {
    let mut at = rope.floor_char_boundary(offset);
    let mut chars = chars_backward(rope, at).peekable();
    let mut skipped_space = false;
    while let Some(&(start, ch)) = chars.peek() {
        if class(ch) != Class::Space {
            break;
        }
        at = start;
        skipped_space = true;
        chars.next();
    }
    let Some(&(start, ch)) = chars.peek() else {
        return at;
    };
    let run = class(ch);
    if run == Class::Newline {
        // Only cross the break if nothing else was crossed on the way.
        return if skipped_space {
            at
        } else {
            prev_grapheme(rope, start + ch.len_utf8())
        };
    }
    for (start, ch) in chars {
        if class(ch) != run {
            break;
        }
        at = start;
    }
    at
}

/// Where Option+Right stops: the end of the word after `offset`.
pub fn word_right(rope: &Rope, offset: usize) -> usize {
    let mut at = rope.floor_char_boundary(offset);
    let mut chars = chars_forward(rope, at).peekable();
    let mut skipped_space = false;
    while let Some(&(start, ch)) = chars.peek() {
        if class(ch) != Class::Space {
            break;
        }
        at = start + ch.len_utf8();
        skipped_space = true;
        chars.next();
    }
    let Some(&(start, ch)) = chars.peek() else {
        return at;
    };
    let run = class(ch);
    if run == Class::Newline {
        return if skipped_space {
            at
        } else {
            next_grapheme(rope, start)
        };
    }
    for (start, ch) in chars {
        if class(ch) != run {
            break;
        }
        at = start + ch.len_utf8();
    }
    at
}

/// The run of like characters around `offset`: what a double click
/// selects. The character at the offset decides; at the end of a word, the
/// word before it does.
pub fn word_around(rope: &Rope, offset: usize) -> (usize, usize) {
    let offset = rope.floor_char_boundary(offset);
    let here = rope.char_at(offset).map(class);
    let before = chars_backward(rope, offset).next().map(|(_, ch)| class(ch));
    let solid = |class: Option<Class>| matches!(class, Some(Class::Word | Class::Punctuation));
    let (run, anchor) = if solid(here) {
        (here, offset)
    } else if solid(before) {
        (before, offset)
    } else if here == Some(Class::Space) || before == Some(Class::Space) {
        (Some(Class::Space), offset)
    } else {
        return (offset, offset);
    };
    let Some(run) = run else {
        return (offset, offset);
    };
    let mut start = anchor;
    for (at, ch) in chars_backward(rope, anchor) {
        if class(ch) != run {
            break;
        }
        start = at;
    }
    let mut end = anchor;
    for (at, ch) in chars_forward(rope, anchor) {
        if class(ch) != run {
            break;
        }
        end = at + ch.len_utf8();
    }
    (start, end)
}

/// The first place `needle` occurs in `range` of the rope.
pub fn find(rope: &Rope, needle: &str, range: std::ops::Range<usize>) -> Option<usize> {
    if needle.is_empty() || range.end.saturating_sub(range.start) < needle.len() {
        return None;
    }
    // Search block by block, each block overlapping the next by enough
    // that a match across the cut is still seen.
    const BLOCK: usize = 64 * 1024;
    let mut start = rope.floor_char_boundary(range.start);
    let limit = rope.floor_char_boundary(range.end);
    while start < limit {
        let end = rope.floor_char_boundary((start + BLOCK + needle.len()).min(limit));
        let block = rope.slice_to_string(start..end);
        if let Some(found) = block.find(needle) {
            return Some(start + found);
        }
        if end >= limit {
            break;
        }
        let next = rope.floor_char_boundary(end.saturating_sub(needle.len() - 1));
        start = if next > start { next } else { end };
    }
    None
}
