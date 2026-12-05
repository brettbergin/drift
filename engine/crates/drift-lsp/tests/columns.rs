//! Columns, counted one way and then another.
//!
//! The contract: a column that names a place between two characters of
//! a line, counted in bytes, UTF-16 units, or characters, names the
//! same place when it is counted again another way. What a column
//! should be is worked out here from the line as a `str`, apart from
//! the code under test, for every place on random lines holding every
//! width of character.

use std::collections::HashMap;

use drift_lsp::columns::{Texts, column, recount};
use drift_lsp::sync::Encoding;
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

    /// Lines of up to `most` letters each.
    fn lines(&mut self, count: usize, most: usize) -> Vec<String> {
        (0..count)
            .map(|_| {
                (0..self.below(most + 1))
                    .map(|_| LETTERS[self.below(LETTERS.len())])
                    .collect()
            })
            .collect()
    }
}

/// One, two, three, and four bytes; one and two units; a letter that
/// is two characters to the eye (`e` and an accent after it); and a
/// flag, which is two characters of two units each.
const LETTERS: &[&str] = &[
    "a",
    "z",
    " ",
    "\t",
    "\u{e9}",
    "\u{f6}",
    "\u{4e2d}",
    "\u{20ac}",
    "\u{1F600}",
    "\u{1D11E}",
    "e\u{301}",
    "\u{1F1EF}\u{1F1F5}",
];

const EVERY: [Encoding; 3] = [Encoding::Utf8, Encoding::Utf16, Encoding::Utf32];

/// What the column of byte `at` of `line` is, counted as `encoding`.
fn counted(line: &str, at: usize, encoding: Encoding) -> u64 {
    let before = &line[..at];
    (match encoding {
        Encoding::Utf8 => before.len(),
        Encoding::Utf16 => before.encode_utf16().count(),
        Encoding::Utf32 => before.chars().count(),
    }) as u64
}

/// Where each character of `line` starts, and its end.
fn boundaries(line: &str) -> Vec<usize> {
    line.char_indices()
        .map(|(at, _)| at)
        .chain([line.len()])
        .collect()
}

#[test]
fn every_place_on_a_line_is_the_same_place_counted_any_way() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for _ in 0..300 {
        let count = 1 + random.below(5);
        let lines = random.lines(count, 24);
        let text = Rope::from(lines.join("\n").as_str());
        for (number, line) in lines.iter().enumerate() {
            for at in boundaries(line) {
                for from in EVERY {
                    for to in EVERY {
                        assert_eq!(
                            column(&text, number as u64, counted(line, at, from), from, to),
                            counted(line, at, to),
                            "byte {at} of {line:?}, from {from:?} to {to:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn counting_another_way_and_back_changes_nothing() {
    let mut random = Random(0xD1B5_4A32_D192_ED03);
    for _ in 0..300 {
        let lines = random.lines(3, 30);
        let text = Rope::from(lines.join("\n").as_str());
        let number = random.below(lines.len());
        let line = &lines[number];
        let places = boundaries(line);
        let at = places[random.below(places.len())];
        for from in EVERY {
            for through in EVERY {
                let column_from = counted(line, at, from);
                let there = column(&text, number as u64, column_from, from, through);
                assert_eq!(
                    column(&text, number as u64, there, through, from),
                    column_from,
                    "byte {at} of {line:?}, {from:?} through {through:?}"
                );
            }
        }
    }
}

#[test]
fn a_column_inside_a_character_is_the_characters_start_and_one_past_the_line_is_its_end() {
    // `😀` is four bytes and two units: inside it is where it starts.
    let text = Rope::from("a😀b\nnext");
    for inside in 2..5 {
        assert_eq!(
            column(&text, 0, inside, Encoding::Utf8, Encoding::Utf16),
            1,
            "byte {inside}"
        );
    }
    assert_eq!(column(&text, 0, 2, Encoding::Utf16, Encoding::Utf8), 1);
    assert_eq!(column(&text, 0, 2, Encoding::Utf16, Encoding::Utf32), 1);
    // Past the end of the line is its end: not the next line.
    for from in EVERY {
        for (to, end) in [
            (Encoding::Utf8, 6),
            (Encoding::Utf16, 4),
            (Encoding::Utf32, 3),
        ] {
            if from != to {
                assert_eq!(column(&text, 0, 99, from, to), end, "{from:?} to {to:?}");
            }
        }
        // Counted the same way both times, a column is given back as
        // it was, whatever it is: nothing is read to do it.
        assert_eq!(column(&text, 0, 99, from, from), 99, "{from:?}");
    }
    // A line there is none of leaves a column as it was.
    assert_eq!(column(&text, 7, 5, Encoding::Utf8, Encoding::Utf16), 5);
}

#[test]
fn the_end_of_a_line_that_ends_with_a_return_is_before_the_return() {
    let text = Rope::from("é\r\nb");
    assert_eq!(column(&text, 0, 2, Encoding::Utf8, Encoding::Utf16), 1);
    assert_eq!(column(&text, 0, 1, Encoding::Utf16, Encoding::Utf8), 2);
}

/// A range from byte `start` to byte `end` of line `number`, counted
/// as `encoding`.
fn ranged(lines: &[String], number: usize, start: usize, end: usize, encoding: Encoding) -> Value {
    let line = &lines[number];
    json!({
        "start": {"line": number, "character": counted(line, start, encoding)},
        "end": {"line": number, "character": counted(line, end, encoding)},
    })
}

/// A file of random lines, and a stretch of one of them.
struct Stretch {
    lines: Vec<String>,
    number: usize,
    start: usize,
    end: usize,
}

impl Stretch {
    fn random(random: &mut Random) -> Self {
        let count = 1 + random.below(4);
        let lines = random.lines(count, 20);
        let number = random.below(lines.len());
        let places = boundaries(&lines[number]);
        let (one, other) = (
            places[random.below(places.len())],
            places[random.below(places.len())],
        );
        Self {
            number,
            start: one.min(other),
            end: one.max(other),
            lines,
        }
    }

    fn range(&self, encoding: Encoding) -> Value {
        ranged(&self.lines, self.number, self.start, self.end, encoding)
    }

    fn text(&self) -> Rope {
        Rope::from(self.lines.join("\n").as_str())
    }
}

/// Everything a server answers with that holds a place, each in a file
/// of its own: the answer counted as `encoding`.
fn answers(files: &[(&str, Stretch)], encoding: Encoding) -> Value {
    let at = |index: usize| files[index].1.range(encoding);
    let uri = |index: usize| files[index].0;
    json!({
        // A place, and a list of them.
        "location": {"uri": uri(1), "range": at(1)},
        "locations": [{"uri": uri(2), "range": at(2)}, {"uri": uri(0), "range": at(0)}],
        // A link: its first range is in the file asked about.
        "link": {
            "originSelectionRange": at(0),
            "targetUri": uri(1),
            "targetRange": at(1),
            "targetSelectionRange": at(1),
        },
        // Something said of the file asked about, with no name on it.
        "hover": {"contents": "words", "range": at(0)},
        // What is wrong, and where else to look.
        "published": {"uri": uri(2), "diagnostics": [{
            "range": at(2),
            "message": "wrong",
            "relatedInformation": [{"location": {"uri": uri(1), "range": at(1)}, "message": "see"}],
        }]},
        // Changes, by file and by document.
        "edit": {
            "changes": {uri(1): [{"range": at(1), "newText": "x"}], uri(2): [{"range": at(2), "newText": "y"}]},
            "documentChanges": [
                {"textDocument": {"uri": uri(2), "version": 3}, "edits": [{"range": at(2), "newText": "z"}]},
            ],
        },
        // A completion: its edits are in the file asked about.
        "completion": {"items": [{
            "label": "it",
            "textEdit": {"insert": at(0), "replace": at(0), "newText": "it"},
            "additionalTextEdits": [{"range": at(0), "newText": "import"}],
        }]},
        // Callers: a site is in the caller's file. Callees: a site is
        // in the file asked about.
        "incoming": [{
            "from": {"name": "f", "uri": uri(1), "range": at(1), "selectionRange": at(1)},
            "fromRanges": [at(1)],
        }],
        "outgoing": [{
            "to": {"name": "g", "uri": uri(2), "range": at(2), "selectionRange": at(2)},
            "fromRanges": [at(0)],
        }],
        // An action, with what is wrong where it was asked and a
        // change elsewhere.
        "actions": [{
            "title": "fix",
            "diagnostics": [{"range": at(0), "message": "wrong"}],
            "edit": {"changes": {uri(1): [{"range": at(1), "newText": "x"}]}},
        }],
    })
}

#[test]
fn every_place_in_an_answer_is_counted_again_by_the_text_of_the_file_it_is_in() {
    let mut random = Random(0xA076_1D64_78BD_642F);
    for _ in 0..200 {
        let files = [
            ("file:///asked.txt", Stretch::random(&mut random)),
            ("file:///other.txt", Stretch::random(&mut random)),
            ("file:///third.txt", Stretch::random(&mut random)),
        ];
        let known: HashMap<&str, Rope> = files
            .iter()
            .map(|(uri, file)| (*uri, file.text()))
            .collect();
        for from in EVERY {
            for to in EVERY {
                let mut asked: Vec<String> = Vec::new();
                let mut answer = answers(&files, from);
                {
                    let mut texts = Texts::new(|uri: &str| {
                        asked.push(uri.to_owned());
                        known.get(uri).cloned()
                    });
                    recount(&mut answer, Some("file:///asked.txt"), from, to, &mut texts);
                }
                assert_eq!(answer, answers(&files, to), "{from:?} to {to:?}");
                // Each file is looked for once, however many places
                // are in it; and not at all if nothing is to change.
                let mut once = asked.clone();
                once.sort();
                once.dedup();
                assert_eq!(asked.len(), once.len(), "{asked:?}");
                if from == to {
                    assert!(asked.is_empty(), "{asked:?}");
                }
            }
        }
    }
}

#[test]
fn what_is_the_servers_own_is_left_as_it_was() {
    let text = Rope::from("😀😀😀 here");
    let place = json!({"line": 0, "character": 12});
    let mut answer = json!({
        "uri": "file:///a",
        "range": {"start": place, "end": place},
        // What a server keeps for itself to be handed back, and what
        // its commands are run with.
        "data": {"position": place},
        "command": {"title": "run", "command": "x", "arguments": [{"position": place}]},
        "arguments": [place],
    });
    let mut texts = Texts::new(|_: &str| Some(text.clone()));
    recount(
        &mut answer,
        None,
        Encoding::Utf8,
        Encoding::Utf16,
        &mut texts,
    );
    let moved = json!({"line": 0, "character": 6});
    assert_eq!(answer["range"], json!({"start": moved, "end": moved}));
    assert_eq!(answer["data"]["position"], place);
    assert_eq!(answer["command"]["arguments"][0]["position"], place);
    assert_eq!(answer["arguments"][0], place);
}

#[test]
fn a_place_in_a_file_that_cannot_be_read_is_left_as_it_was() {
    let place = json!({"line": 3, "character": 9});
    let mut answer = json!([{"uri": "file:///gone", "range": {"start": place, "end": place}}]);
    let mut texts = Texts::new(|_: &str| None);
    recount(
        &mut answer,
        None,
        Encoding::Utf8,
        Encoding::Utf16,
        &mut texts,
    );
    assert_eq!(answer[0]["range"]["start"], place);
}
