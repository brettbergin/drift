//! Keeping a server's copy of a document in step with the editor's.
//!
//! A server that says it can take them is told what changed: the
//! stretch of the text it has that is now something else, and what.
//! What changed is found by setting the text the server was last told
//! beside the text as it is, from each end, so it does not matter how
//! many edits went by between tellings, or what made them. A snapshot
//! shares what an edit did not touch with the text it was taken of, so
//! finding it reads little more than what changed.
//!
//! Several edits apart (many cursors) are told as one stretch, from
//! the first to the last.
//!
//! The protocol ends a line at `\r\n`, at `\n`, and at a `\r` on its
//! own, where the editor ends one only at `\n`. A text with a lone `\r`
//! in it is told whole, which is always allowed, until it has none.

use drift_rope::Rope;
use serde_json::{Value, json};

/// How the columns of a position are counted: what the client and the
/// server agree on when they are introduced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    /// In bytes.
    Utf8,
    /// In UTF-16 units: the protocol's own, unless another is agreed.
    Utf16,
    /// In characters.
    Utf32,
}

impl Encoding {
    /// What drift offers a server, best first. UTF-16 is how the
    /// editor counts, so a server that can count that way is asked to
    /// and nothing needs counting again; one that cannot, or would
    /// rather not, chooses bytes or characters, and every place sent
    /// to it and answered by it is counted again
    /// ([`crate::columns`]).
    pub const OFFERED: &[Encoding] = &[Encoding::Utf16, Encoding::Utf8, Encoding::Utf32];

    /// What the protocol calls it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Utf16 => "utf-16",
            Self::Utf32 => "utf-32",
        }
    }

    /// What a server that can do `capabilities` counts in: what it
    /// chose, if drift offered that, and UTF-16 if not.
    #[must_use]
    pub fn negotiated(capabilities: &Value) -> Encoding {
        let chosen = capabilities["positionEncoding"].as_str();
        Self::OFFERED
            .iter()
            .copied()
            .find(|offered| Some(offered.name()) == chosen)
            .unwrap_or(Encoding::Utf16)
    }
}

/// How a server wants to be told of a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The whole text each time.
    Full,
    /// Only what changed.
    Incremental,
}

impl Kind {
    /// How a server that can do `capabilities` wants to be told. One
    /// that says nothing, or that it wants nothing, is told the whole
    /// text: what drift has always done.
    #[must_use]
    pub fn of(capabilities: &Value) -> Kind {
        let sync = &capabilities["textDocumentSync"];
        let change = sync.as_u64().or_else(|| sync["change"].as_u64());
        if change == Some(2) {
            Kind::Incremental
        } else {
            Kind::Full
        }
    }
}

/// The text a server has of a document.
pub struct Synced {
    text: Rope,
    /// Whether it holds a `\r` that is not followed by `\n`.
    lone_return: bool,
}

/// Whether `text` holds a `\r` not followed by `\n`.
fn has_lone_return(text: &Rope) -> bool {
    let mut after_return = false;
    for chunk in text.chunks(0..text.len_bytes()) {
        for &byte in chunk.as_bytes() {
            if after_return && byte != b'\n' {
                return true;
            }
            after_return = byte == b'\r';
        }
    }
    after_return
}

/// Where byte `offset` of `text` is, as a server counts: its line, and
/// its column in `encoding`. `text` has no lone `\r`, and `offset` is
/// not inside a line break or a character.
fn position(text: &Rope, offset: usize, encoding: Encoding) -> Value {
    let line = text.byte_to_line(offset);
    let start = text.line_to_byte(line);
    let column = match encoding {
        Encoding::Utf8 => offset - start,
        Encoding::Utf16 => text.byte_to_utf16(offset) - text.byte_to_utf16(start),
        Encoding::Utf32 => text
            .chunks(start..offset)
            .map(|chunk| chunk.chars().count())
            .sum(),
    };
    json!({"line": line, "character": column})
}

impl Synced {
    /// A server has been shown `text`.
    #[must_use]
    pub fn new(text: Rope) -> Self {
        let lone_return = has_lone_return(&text);
        Self { text, lone_return }
    }

    /// The text the server has.
    #[must_use]
    pub fn text(&self) -> &Rope {
        &self.text
    }

    /// What to tell a server that wants to be told as `kind`, counting
    /// as `encoding`, for its text to become `now`, which is then taken
    /// to be the text it has. None if it already is: there is nothing
    /// to tell.
    pub fn change(&mut self, now: &Rope, kind: Kind, encoding: Encoding) -> Option<Vec<Value>> {
        let old = &self.text;
        let (old_len, new_len) = (old.len_bytes(), now.len_bytes());
        let same = old.common_prefix(now);
        if same == old_len && same == new_len {
            self.text = now.clone();
            return None;
        }
        if kind == Kind::Full || self.lone_return {
            *self = Self::new(now.clone());
            return Some(vec![json!({"text": now.to_string()})]);
        }
        let shared_end = old.common_suffix(now, old_len.min(new_len) - same);
        let (start, mut old_end, mut new_end) = (same, old_len - shared_end, new_len - shared_end);
        // Each end between whole characters: two that differ only in
        // their last byte are not the same character. What a character
        // is turns on bytes the two texts share, so where one text has
        // a whole character the other does too.
        let mut start = old.floor_char_boundary(start);
        while !old.is_char_boundary(old_end) {
            old_end += 1;
            new_end += 1;
        }
        // Nor inside a line break: between `\r` and `\n` is no place on
        // a line.
        let inside_break = |at: usize| {
            at > 0 && old.char_at(at - 1) == Some('\r') && old.char_at(at) == Some('\n')
        };
        if inside_break(start) {
            start -= 1;
        }
        if inside_break(old_end) {
            old_end += 1;
            new_end += 1;
        }
        let text = now.slice_to_string(start..new_end);
        let change = json!({
            "range": {
                "start": position(old, start, encoding),
                "end": position(old, old_end, encoding),
            },
            "text": text,
        });
        // A lone `\r` the change made, if it made one, is the one before
        // it or one in it: whether a `\r` is lone turns on what follows.
        let after = now.char_at(new_end);
        let mut previous = start.checked_sub(1).and_then(|at| now.char_at(at));
        let mut lone = false;
        for character in text.chars().chain(after) {
            lone |= previous == Some('\r') && character != '\n';
            previous = Some(character);
        }
        lone |= after.is_none() && previous == Some('\r');
        self.text = now.clone();
        self.lone_return = lone;
        Some(vec![change])
    }
}
