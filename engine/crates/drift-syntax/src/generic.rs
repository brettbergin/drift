//! The colors any text has: what a file no pack knows is painted with.
//!
//! A line at a time, with no memory of the line before, by rules that
//! hold in most languages: text in quotes is a string, a number is a
//! number, `#` or `//` after a space starts a comment, brackets are
//! punctuation. Where a rule could color half a line of prose wrongly
//! it gives way: a quote that never closes is not a string, and neither
//! is an apostrophe.

use crate::{Role, Span};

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
