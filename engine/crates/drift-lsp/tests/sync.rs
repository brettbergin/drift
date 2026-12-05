//! Keeping a server's copy of a document in step with the editor's.
//!
//! The contract: whatever is sent, applied by the server to the text it
//! had, gives the text as it is now. A server applies it the way the
//! protocol says, which is not the way the editor counts: lines end at
//! `\r\n`, `\n`, or a lone `\r`, and a column is counted in the
//! encoding agreed with the server. The applying here is written from
//! the protocol, apart from the code under test, and checked against
//! random edits made to random text holding every width of character
//! and every kind of line end.

use drift_lsp::sync::{Encoding, Kind, Synced};
use drift_rope::Rope;
use serde_json::{Value, json};

/// A small deterministic generator, so a failure reproduces.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound.max(1) as u64) as usize
    }

    /// A char boundary of `text`.
    fn boundary(&mut self, text: &str) -> usize {
        let mut offset = self.below(text.len() + 1);
        while !text.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }

    /// Text of up to `most` pieces, from `alphabet`.
    fn text(&mut self, most: usize, alphabet: &[&str]) -> String {
        (0..self.below(most + 1))
            .map(|_| alphabet[self.below(alphabet.len())])
            .collect()
    }
}

/// Every width of character, the two line ends drift keeps, and
/// letters that differ only in their last byte (so a change can start
/// inside a character).
const LETTERS: &[&str] = &[
    "a",
    "b",
    " ",
    "\u{e9}",
    "\u{e8}",
    "\u{4e2d}",
    "\u{4e2e}",
    "\u{1F600}",
    "\u{1F601}",
    "\n",
    "\r\n",
    "\n",
    "x",
];

/// The same, and a lone `\r`, which ends a line for a server and not
/// for the editor.
const WITH_LONE_RETURNS: &[&str] = &[
    "a",
    "\u{e9}",
    "\u{1F600}",
    "\n",
    "\r\n",
    "\r",
    "\r",
    "b",
    "\u{4e2d}",
];

/// Where each line of `text` starts, as a server counts lines.
fn line_starts(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    let mut starts = vec![0];
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\r' if bytes.get(at + 1) == Some(&b'\n') => {
                starts.push(at + 2);
                at += 2;
            }
            b'\r' | b'\n' => {
                starts.push(at + 1);
                at += 1;
            }
            _ => at += 1,
        }
    }
    starts
}

/// How many units of `encoding` `character` is.
fn units(character: char, encoding: &str) -> u64 {
    match encoding {
        "utf-8" => character.len_utf8() as u64,
        "utf-16" => character.len_utf16() as u64,
        "utf-32" => 1,
        other => panic!("no such encoding {other}"),
    }
}

/// The byte a protocol position names in `text`. It must name one
/// exactly: on a line that is there, at the start of a character, and
/// not past the line's end or inside its line break.
fn byte_of(text: &str, position: &Value, encoding: &str) -> usize {
    let line = position["line"].as_u64().expect("a line") as usize;
    let column = position["character"].as_u64().expect("a character");
    let starts = line_starts(text);
    assert!(
        line < starts.len(),
        "line {line} of {} in {text:?}",
        starts.len()
    );
    let start = starts[line];
    // The line's own text, without what ends it.
    let end = starts.get(line + 1).map_or(text.len(), |&next| {
        let breaks = if text[..next].ends_with("\r\n") { 2 } else { 1 };
        next - breaks
    });
    let mut counted = 0;
    for (at, character) in text[start..end].char_indices() {
        if counted == column {
            return start + at;
        }
        counted += units(character, encoding);
        assert!(
            counted <= column,
            "column {column} is inside a character on line {line} of {text:?}"
        );
    }
    assert_eq!(
        counted, column,
        "column {column} is past the end of line {line} of {text:?}"
    );
    end
}

/// `changes` made to `text` as a server makes them.
fn applied(text: &str, changes: &[Value], encoding: &str) -> String {
    let mut text = text.to_owned();
    for change in changes {
        let new = change["text"].as_str().expect("the new text");
        match change.get("range") {
            None => text = new.to_owned(),
            Some(range) => {
                let start = byte_of(&text, &range["start"], encoding);
                let end = byte_of(&text, &range["end"], encoding);
                assert!(start <= end, "{change}");
                text.replace_range(start..end, new);
            }
        }
    }
    text
}

/// A random edit to `model`, or to several places in it at once as
/// cursors make them: each `(start, end, text)`, in the text as it
/// was, in order and apart.
fn random_edits(
    random: &mut Random,
    model: &str,
    alphabet: &[&str],
) -> Vec<(usize, usize, String)> {
    let count = if random.below(5) == 0 {
        2 + random.below(3)
    } else {
        1
    };
    let mut places: Vec<usize> = (0..count * 2).map(|_| random.boundary(model)).collect();
    // Text with no lone return keeps none: no edit starts or ends
    // between the two halves of a line break.
    let keep_breaks = !alphabet.contains(&"\r");
    let inside_break = |at: usize| keep_breaks && at > 0 && model[..at].ends_with('\r');
    for place in &mut places {
        while inside_break(*place) {
            *place -= 1;
        }
    }
    places.sort_unstable();
    places
        .chunks(2)
        .map(|pair| {
            let (start, mut end) = (pair[0], pair[1]);
            // Mostly short: what typing and deleting do.
            if random.below(3) != 0 {
                end = end.min(start + random.below(4));
            }
            while !model.is_char_boundary(end) || inside_break(end) {
                end -= 1;
            }
            (start, end, random.text(3, alphabet))
        })
        .collect()
}

fn edit(model: &mut String, rope: &mut Rope, edits: &[(usize, usize, String)]) {
    for (start, end, text) in edits.iter().rev() {
        model.replace_range(*start..*end, text);
        rope.replace(*start..*end, text);
    }
}

fn each_encoding() -> [(Encoding, &'static str); 3] {
    [
        (Encoding::Utf8, "utf-8"),
        (Encoding::Utf16, "utf-16"),
        (Encoding::Utf32, "utf-32"),
    ]
}

/// Random text, edited at random and told each time: the server's copy
/// is always the editor's.
fn keeps_in_step(alphabet: &[&str], seeds: &[u64]) -> (usize, usize) {
    let (mut ranged, mut whole) = (0, 0);
    for (encoding, name) in each_encoding() {
        for &seed in seeds {
            let mut random = Random(seed);
            let mut model = random.text(400, alphabet);
            let mut rope = Rope::from(model.as_str());
            let mut synced = Synced::new(rope.clone());
            let mut server = model.clone();
            for step in 0..400 {
                // Several edits may go by between tellings.
                for _ in 0..=random.below(3) {
                    let edits = random_edits(&mut random, &model, alphabet);
                    edit(&mut model, &mut rope, &edits);
                }
                let Some(changes) = synced.change(&rope, Kind::Incremental, encoding) else {
                    assert_eq!(
                        server, model,
                        "nothing was said, so nothing changed ({name}, seed {seed}, step {step})"
                    );
                    continue;
                };
                for change in &changes {
                    if change.get("range").is_some() {
                        ranged += 1;
                    } else {
                        whole += 1;
                    }
                }
                let before = server.clone();
                server = applied(&server, &changes, name);
                assert_eq!(
                    server, model,
                    "{name}, seed {seed}, step {step}: {before:?} with {changes:?}"
                );
            }
        }
    }
    (ranged, whole)
}

#[test]
fn what_is_sent_makes_the_servers_text_the_editors_in_every_encoding() {
    let (ranged, whole) = keeps_in_step(LETTERS, &[1, 2, 3, 0xDEAD_BEEF, 0x1234_5678_9ABC]);
    assert!(ranged > 1000, "{ranged} changes with a place");
    assert_eq!(whole, 0, "with no lone return, never the whole text");
}

#[test]
fn a_lone_return_is_a_line_break_to_the_server() {
    let (ranged, whole) = keeps_in_step(WITH_LONE_RETURNS, &[4, 5, 6, 0xFACE]);
    assert!(
        ranged > 0 && whole > 0,
        "{ranged} with a place, {whole} whole"
    );
}

#[test]
fn only_what_changed_is_sent() {
    let big = "let x = 1;\r\n".repeat(100_000);
    let mut rope = Rope::from(big.as_str());
    let mut synced = Synced::new(rope.clone());
    // A key typed near the end of a megabyte.
    let at = big.len() - 5;
    rope.insert(at, "\u{1F600}");
    let changes = synced
        .change(&rope, Kind::Incremental, Encoding::Utf16)
        .unwrap();
    assert_eq!(
        changes,
        vec![json!({
            "range": {
                "start": {"line": 99_999, "character": 7},
                "end": {"line": 99_999, "character": 7},
            },
            "text": "\u{1F600}",
        })]
    );
    // Told once; nothing new, nothing to tell.
    assert_eq!(
        synced.change(&rope, Kind::Incremental, Encoding::Utf16),
        None
    );
    // A server that wants the whole text gets it.
    rope.insert(0, "a");
    let changes = synced.change(&rope, Kind::Full, Encoding::Utf16).unwrap();
    assert_eq!(changes, vec![json!({"text": rope.to_string()})]);
}

#[test]
fn a_change_does_not_start_or_end_inside_a_line_break_or_a_character() {
    // Between `\r` and `\n` is no place on a line.
    let mut rope = Rope::from("a\r\nb");
    let mut synced = Synced::new(rope.clone());
    rope.replace(2..2, "x\r");
    let changes = synced
        .change(&rope, Kind::Incremental, Encoding::Utf16)
        .unwrap();
    assert_eq!(applied("a\r\nb", &changes, "utf-16"), "a\rx\r\nb");
    // Two letters that differ in their last byte are two characters.
    let mut rope = Rope::from("\u{e9}");
    let mut synced = Synced::new(rope.clone());
    rope.replace(0..2, "\u{e8}");
    let changes = synced
        .change(&rope, Kind::Incremental, Encoding::Utf8)
        .unwrap();
    assert_eq!(
        changes,
        vec![json!({
            "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 2}},
            "text": "\u{e8}",
        })]
    );
}

#[test]
fn how_a_server_wants_to_be_told_is_read_from_what_it_can_do() {
    assert_eq!(Kind::of(&json!({"textDocumentSync": 2})), Kind::Incremental);
    assert_eq!(
        Kind::of(&json!({"textDocumentSync": {"openClose": true, "change": 2}})),
        Kind::Incremental
    );
    assert_eq!(Kind::of(&json!({"textDocumentSync": 1})), Kind::Full);
    assert_eq!(
        Kind::of(&json!({"textDocumentSync": {"change": 1}})),
        Kind::Full
    );
    // Saying nothing, or none, is told the whole text, as before.
    assert_eq!(Kind::of(&json!({})), Kind::Full);
    assert_eq!(Kind::of(&json!({"textDocumentSync": 0})), Kind::Full);
    assert_eq!(Kind::of(&Value::Null), Kind::Full);
}

#[test]
fn columns_are_counted_as_agreed_and_utf16_unless_agreed_otherwise() {
    assert_eq!(Encoding::negotiated(&json!({})), Encoding::Utf16);
    assert_eq!(
        Encoding::negotiated(&json!({"positionEncoding": "utf-16"})),
        Encoding::Utf16
    );
    // Only what drift offered can be agreed: a server that names
    // another is taken to count as the protocol does by default.
    for offered in Encoding::OFFERED {
        assert_eq!(
            Encoding::negotiated(&json!({"positionEncoding": offered.name()})),
            *offered
        );
    }
    if !Encoding::OFFERED.contains(&Encoding::Utf8) {
        assert_eq!(
            Encoding::negotiated(&json!({"positionEncoding": "utf-8"})),
            Encoding::Utf16
        );
    }
    assert_eq!(
        Encoding::negotiated(&json!({"positionEncoding": "utf-7"})),
        Encoding::Utf16
    );
}
