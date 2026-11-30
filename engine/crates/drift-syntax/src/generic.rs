//! The colors any text has: what a file no pack knows is painted with.
//!
//! A line at a time, with no memory of the line before, by rules that
//! hold in most languages: text in quotes is a string, a number is a
//! number, `#` or `//` after a space starts a comment, brackets are
//! punctuation. Where a rule could color half a line of prose wrongly
//! it gives way: a quote that never closes is not a string, and neither
//! is an apostrophe.

use std::ops::Range;

use drift_rope::Rope;

use crate::{Role, Span};

/// How far from a bracket its partner is looked for, in bytes, in text
/// that has no tree to say where it is.
pub const BRACKET_SCAN_BYTES: usize = 64 * 1024;

/// The pair the bracket at byte `at` of `text` is one of, in text that
/// is in no language: where the opening one is and where the closing
/// one is. Brackets pair by counting, leaving out those that the colors
/// any text has call a string or a comment; one that is itself in a
/// string or a comment pairs within it. None if there is no bracket
/// there, or no partner within [`BRACKET_SCAN_BYTES`].
#[must_use]
pub fn bracket_pair(text: &Rope, at: usize) -> Option<(usize, usize)> {
    let (open, close, opens) = bracket(text.char_at(at)?)?;
    let (open, close) = (open as u8, close as u8);
    let window = at.saturating_sub(BRACKET_SCAN_BYTES)
        ..at.saturating_add(BRACKET_SCAN_BYTES).min(text.len_bytes());
    let home = text.byte_to_line(at);
    // The text of a line and the parts of it that are a string or a
    // comment, in bytes of the text. A line too long to be colored is
    // not read whole: only what of it is in the window, as it comes.
    let read = |line: usize| -> (usize, String, Vec<Range<usize>>) {
        let whole = text.line_range(line);
        if whole.len() > LONG_LINE_BYTES {
            let part = text.floor_char_boundary(whole.start.max(window.start))
                ..text.floor_char_boundary(whole.end.min(window.end));
            return (part.start, text.slice_to_string(part), Vec::new());
        }
        let shown = text.slice_to_string(whole.clone());
        let quiet = highlight(&shown)
            .iter()
            .filter(|span| matches!(span.role, Role::String | Role::Comment))
            .map(|span| whole.start + span.start..whole.start + span.end)
            .collect();
        (whole.start, shown, quiet)
    };

    let (start, shown, quiet) = read(home);
    if let Some(inside) = quiet.iter().find(|span| span.contains(&at)) {
        return count_pair(text, at, inside.clone());
    }
    let is_quiet =
        |quiet: &[Range<usize>], offset: usize| quiet.iter().any(|span| span.contains(&offset));
    let mut depth = 0_usize;
    if opens {
        let (mut line, mut start, mut shown, mut quiet) = (home, start, shown, quiet);
        loop {
            for (index, byte) in shown.bytes().enumerate() {
                let offset = start + index;
                if offset <= at || (byte != open && byte != close) || is_quiet(&quiet, offset) {
                    continue;
                }
                if offset >= window.end {
                    return None;
                }
                if byte == open {
                    depth += 1;
                } else if depth == 0 {
                    return Some((at, offset));
                } else {
                    depth -= 1;
                }
            }
            line += 1;
            if line >= text.len_lines() || text.line_to_byte(line) >= window.end {
                return None;
            }
            (start, shown, quiet) = read(line);
        }
    }
    let (mut line, mut start, mut shown, mut quiet) = (home, start, shown, quiet);
    loop {
        for (index, byte) in shown.bytes().enumerate().rev() {
            let offset = start + index;
            if offset >= at || (byte != open && byte != close) || is_quiet(&quiet, offset) {
                continue;
            }
            if offset < window.start {
                return None;
            }
            if byte == close {
                depth += 1;
            } else if depth == 0 {
                return Some((offset, at));
            } else {
                depth -= 1;
            }
        }
        if line == 0 || text.line_to_byte(line) <= window.start {
            return None;
        }
        line -= 1;
        (start, shown, quiet) = read(line);
    }
}

/// A line longer than this is not colored, and its brackets are counted
/// without asking what is a string.
const LONG_LINE_BYTES: usize = 16 * 1024;

/// What `character` is as a bracket: the opening one of its kind, the
/// closing one, and whether it is the opening one. Angle brackets are
/// not brackets: they are also less than and greater than.
pub(crate) fn bracket(character: char) -> Option<(char, char, bool)> {
    match character {
        '(' => Some(('(', ')', true)),
        ')' => Some(('(', ')', false)),
        '[' => Some(('[', ']', true)),
        ']' => Some(('[', ']', false)),
        '{' => Some(('{', '}', true)),
        '}' => Some(('{', '}', false)),
        _ => None,
    }
}

/// The pair the bracket at byte `at` of `text` is one of, counting every
/// bracket of its kind in `within` and no further than
/// [`BRACKET_SCAN_BYTES`] from it.
pub(crate) fn count_pair(text: &Rope, at: usize, within: Range<usize>) -> Option<(usize, usize)> {
    let (open, close, opens) = bracket(text.char_at(at)?)?;
    let (open, close) = (open as u8, close as u8);
    let mut depth = 0_usize;
    if opens {
        let end = within
            .end
            .min(at.saturating_add(BRACKET_SCAN_BYTES))
            .min(text.len_bytes());
        let mut offset = at + 1;
        for chunk in text.chunks(offset.min(end)..end) {
            for byte in chunk.bytes() {
                if byte == open {
                    depth += 1;
                } else if byte == close {
                    if depth == 0 {
                        return Some((at, offset));
                    }
                    depth -= 1;
                }
                offset += 1;
            }
        }
        return None;
    }
    let start = text.floor_char_boundary(within.start.max(at.saturating_sub(BRACKET_SCAN_BYTES)));
    let before = text.slice_to_string(start.min(at)..at);
    for (index, byte) in before.bytes().enumerate().rev() {
        if byte == close {
            depth += 1;
        } else if byte == open {
            if depth == 0 {
                return Some((start + index, at));
            }
            depth -= 1;
        }
    }
    None
}

/// Part of a word: a letter, a digit, an underscore, or any character
/// that is not ASCII.
fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

/// Adds a span, joined to the one before if they touch and match.
fn push(spans: &mut Vec<Span>, start: usize, end: usize, role: Role) {
    match spans.last_mut() {
        Some(last) if last.end == start && last.role == role => last.end = end,
        _ => spans.push(Span { start, end, role }),
    }
}

/// Where the string opened by the quote at `open` closes, if it does on
/// this line. A backslash takes the character after it out of play.
fn closing_quote(line: &[u8], open: usize) -> Option<usize> {
    let quote = line[open];
    let mut at = open + 1;
    while at < line.len() {
        match line[at] {
            b'\\' => at += 2,
            byte if byte == quote => return Some(at),
            _ => at += 1,
        }
    }
    None
}

/// Where the number that starts at `start` ends: digits with
/// underscores, a fraction, an exponent; or `0x` and hex digits.
fn number_end(line: &[u8], start: usize) -> usize {
    let digits = |mut at: usize, hex: bool| {
        while at < line.len()
            && (line[at] == b'_'
                || if hex {
                    line[at].is_ascii_hexdigit()
                } else {
                    line[at].is_ascii_digit()
                })
        {
            at += 1;
        }
        at
    };
    let digit_at = |at: usize| line.get(at).is_some_and(u8::is_ascii_digit);
    if line[start] == b'0'
        && matches!(line.get(start + 1), Some(b'x' | b'X'))
        && line.get(start + 2).is_some_and(u8::is_ascii_hexdigit)
    {
        return digits(start + 2, true);
    }
    let mut end = digits(start, false);
    if line.get(end) == Some(&b'.') && digit_at(end + 1) {
        end = digits(end + 1, false);
    }
    if matches!(line.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(line.get(end + 1), Some(b'+' | b'-')));
        if digit_at(end + 1 + sign) {
            end = digits(end + 1 + sign, false);
        }
    }
    end
}

/// What each colored piece of `line` is. Offsets are bytes of the line.
#[must_use]
pub fn highlight(line: &str) -> Vec<Span> {
    let bytes = line.as_bytes();
    let mut spans = Vec::new();
    // A comment starts at the start of the line or after a space, which
    // keeps addresses (`http://`) and colors (`#fff`) out of it.
    let opens_comment = |at: usize| at == 0 || bytes[at - 1].is_ascii_whitespace();
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        match byte {
            b'"' | b'\'' | b'`' => {
                // An apostrophe is in a word; a quote is not.
                let apostrophe = byte == b'\'' && at > 0 && is_word(bytes[at - 1]);
                match closing_quote(bytes, at).filter(|_| !apostrophe) {
                    Some(close) => {
                        push(&mut spans, at, close + 1, Role::String);
                        at = close + 1;
                    }
                    None => at += 1,
                }
            }
            b'#' if opens_comment(at) => {
                push(&mut spans, at, bytes.len(), Role::Comment);
                break;
            }
            b'/' if bytes.get(at + 1) == Some(&b'/') && opens_comment(at) => {
                push(&mut spans, at, bytes.len(), Role::Comment);
                break;
            }
            b'/' if bytes.get(at + 1) == Some(&b'*') => match line[at + 2..].find("*/") {
                Some(close) => {
                    let end = at + 2 + close + 2;
                    push(&mut spans, at, end, Role::Comment);
                    at = end;
                }
                None => at += 2,
            },
            b'0'..=b'9' => {
                let end = number_end(bytes, at);
                push(&mut spans, at, end, Role::Number);
                at = end;
            }
            b'(' | b')' | b'[' | b']' | b'{' | b'}' => {
                push(&mut spans, at, at + 1, Role::Punctuation);
                at += 1;
            }
            byte if is_word(byte) => {
                // A whole word at once, so the digits in `utf8` are not
                // a number.
                while at < bytes.len() && is_word(bytes[at]) {
                    at += 1;
                }
            }
            _ => at += 1,
        }
    }
    spans
}
