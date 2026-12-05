//! Columns, counted the way a server chose and the way the editor
//! does.
//!
//! A place in a text is a line and a column, and a column can be
//! counted in bytes (UTF-8), in UTF-16 units, or in characters
//! (UTF-32). A client and a server agree on one when they are
//! introduced ([`Encoding::negotiated`]). The editor counts in UTF-16
//! units whatever was agreed, so what is sent to a server that chose
//! another way is counted again its way first, and what it answers is
//! counted again the editor's way before anything reads it.
//!
//! Counting again needs the text of the line: the same column is a
//! different number only where the line holds something other than
//! ASCII before it. So an answer is counted again against the text of
//! each file it names a place in ([`recount`]), which whoever asks
//! finds: an open document's as it is in the editor, another file's
//! from disk.

use std::collections::HashMap;

use drift_rope::Rope;
use serde_json::Value;

use crate::sync::Encoding;

/// The column that is the same place on line `line` of `text` as
/// `column`, which is counted as `from`, counted as `to`.
///
/// A column inside a character is taken as the character's start, and
/// one past the end of the line as its end, which is before whatever
/// ends the line. Where `text` has no such line the column is given
/// back as it was, as it is when `from` and `to` are the same: nothing
/// is read to count a column the way it is already counted.
#[must_use]
pub fn column(text: &Rope, line: u64, column: u64, from: Encoding, to: Encoding) -> u64 {
    if from == to {
        return column;
    }
    let Some(line) = usize::try_from(line)
        .ok()
        .filter(|line| *line < text.len_lines())
    else {
        return column;
    };
    let range = text.line_range(line);
    let (start, mut end) = (range.start, range.end);
    // A line the editor ends at `\n` a server ends at `\r\n`.
    if end > start && text.char_at(end - 1) == Some('\r') {
        end -= 1;
    }
    let along = usize::try_from(column).unwrap_or(usize::MAX);
    let at = match from {
        Encoding::Utf8 => text.floor_char_boundary(start.saturating_add(along).min(end)),
        Encoding::Utf16 => {
            let units = text.byte_to_utf16(start).saturating_add(along);
            if units >= text.byte_to_utf16(end) {
                end
            } else {
                text.floor_char_boundary(text.utf16_to_byte(units))
            }
        }
        Encoding::Utf32 => {
            let mut at = start;
            let mut left = along;
            'line: for chunk in text.chunks(start..end) {
                for character in chunk.chars() {
                    if left == 0 {
                        break 'line;
                    }
                    left -= 1;
                    at += character.len_utf8();
                }
            }
            at
        }
    };
    let counted = match to {
        Encoding::Utf8 => at - start,
        Encoding::Utf16 => text.byte_to_utf16(at) - text.byte_to_utf16(start),
        Encoding::Utf32 => text
            .chunks(start..at)
            .map(|chunk| chunk.chars().count())
            .sum(),
    };
    counted as u64
}

/// What finds the text of the file at an address, if it can be had.
type Find<'a> = Box<dyn FnMut(&str) -> Option<Rope> + 'a>;

/// The texts of the files an answer names places in, each found once.
pub struct Texts<'a> {
    find: Find<'a>,
    found: HashMap<String, Option<Rope>>,
}

impl<'a> Texts<'a> {
    /// Texts that `find` finds: the text of the file at an address
    /// (`file:///...`), or none if it cannot be had.
    pub fn new(find: impl FnMut(&str) -> Option<Rope> + 'a) -> Self {
        Self {
            find: Box::new(find),
            found: HashMap::new(),
        }
    }

    fn of(&mut self, uri: &str) -> Option<&Rope> {
        if !self.found.contains_key(uri) {
            let text = (self.find)(uri);
            self.found.insert(uri.to_owned(), text);
        }
        self.found.get(uri).and_then(Option::as_ref)
    }
}

/// What in a message is the server's own, to be handed back as it was
/// given and never read: what it keeps on a thing (`data`), and what
/// its commands are run with (`arguments`).
const THE_SERVERS_OWN: &[&str] = &["data", "arguments"];

/// Counts every place in `value` again: each column, counted as
/// `from`, becomes the same place counted as `to`.
///
/// `value` is anything the protocol sends that holds places: an
/// answer, what a server said without being asked, or what is about to
/// be sent to one. A place is in the file its surroundings name (a
/// location's `uri`, a link's `targetUri`, an edit's `textDocument`,
/// the name a list of changes is under), and where they name none, in
/// `about`: the file that was asked about. A place in a file `texts`
/// cannot find is left as it was, as is everything that is the
/// server's own to read.
pub fn recount(
    value: &mut Value,
    about: Option<&str>,
    from: Encoding,
    to: Encoding,
    texts: &mut Texts<'_>,
) {
    if from == to {
        return;
    }
    match value {
        Value::Array(items) => {
            for item in items {
                recount(item, about, from, to, texts);
            }
        }
        Value::Object(fields) => {
            if let (Some(line), Some(along)) = (
                fields.get("line").and_then(Value::as_u64),
                fields.get("character").and_then(Value::as_u64),
            ) {
                if let Some(text) = about.and_then(|uri| texts.of(uri)) {
                    fields.insert(
                        "character".to_owned(),
                        Value::from(column(text, line, along, from, to)),
                    );
                }
                return;
            }
            // The file this is about, if it says: itself, or the
            // document it is changes to.
            let named = |fields: &serde_json::Map<String, Value>, key: &str| {
                fields.get(key).and_then(Value::as_str).map(str::to_owned)
            };
            let own = named(fields, "uri")
                .or_else(|| named(fields, "targetUri"))
                .or_else(|| {
                    fields
                        .get("textDocument")
                        .and_then(|document| document["uri"].as_str())
                        .map(str::to_owned)
                });
            // Who calls from where: the sites are in the caller's
            // file. Whom a function calls from where: in its own, which
            // is the one asked about.
            let caller = fields
                .get("from")
                .and_then(|from| from["uri"].as_str())
                .map(str::to_owned);
            let here = own.as_deref().or(about);
            for (key, field) in fields.iter_mut() {
                if THE_SERVERS_OWN.contains(&key.as_str()) {
                    continue;
                }
                match key.as_str() {
                    // A link's first range is where it was asked from.
                    "originSelectionRange" => recount(field, about, from, to, texts),
                    "fromRanges" => {
                        recount(field, caller.as_deref().or(about), from, to, texts);
                    }
                    // Changes, under the name of the file each list is
                    // changes to.
                    "changes" if field.is_object() => {
                        for (uri, edits) in field.as_object_mut().into_iter().flatten() {
                            recount(edits, Some(uri.as_str()), from, to, texts);
                        }
                    }
                    _ => recount(field, here, from, to, texts),
                }
            }
        }
        _ => {}
    }
}
