//! The outline: what a document defines, as its language pack's tags
//! query finds it (`syntax.outline`), and how a list and a tree of it
//! read (the Mac's `Outline`, Sources/DriftCore/Outline.swift).

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::Value;

/// A place in a document: a line and a column (UTF-16 units), from 0.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Spot {
    /// The line.
    pub line: u64,
    /// The column on it.
    pub column: u64,
}

/// Something a document defines.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Symbol {
    /// What it is called.
    pub name: String,
    /// What it is, in its language pack's word for it: `function`,
    /// `class`, `heading`.
    #[serde(default)]
    pub kind: String,
    /// How many of the things before it in the list it is inside.
    #[serde(default)]
    pub depth: usize,
    /// Where its name starts.
    pub line: u64,
    /// The column its name starts at.
    pub column: u64,
    /// Where all of it starts: its first word, which may come before its
    /// name (`pub fn`, `class`).
    pub start: Spot,
    /// Just after the last of it. A heading's is its section's.
    pub end: Spot,
}

impl Symbol {
    /// Where its name is: where choosing it goes.
    #[must_use]
    pub fn position(&self) -> Spot {
        Spot {
            line: self.line,
            column: self.column,
        }
    }
}

/// What `syntax.outline` answered: the symbols in the order of the text,
/// and whether a parse is still owed (asked again once it is done, the
/// outline may differ though the text has not changed).
#[must_use]
pub fn read(answer: &Value) -> (Vec<Symbol>, bool) {
    let symbols = answer
        .get("symbols")
        .and_then(Value::as_array)
        .map(|symbols| {
            symbols
                .iter()
                .filter_map(|symbol| Symbol::deserialize(symbol).ok())
                .collect()
        })
        .unwrap_or_default();
    let pending = answer
        .get("pending")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    (symbols, pending)
}

/// A symbol as a list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The symbol's name: what typing narrows the list by.
    pub title: String,
    /// What it is, what it is inside, and its line counted from 1.
    pub detail: String,
    /// Where choosing it goes.
    pub position: Spot,
}

/// `symbols`, in their order, as rows of a list.
#[must_use]
pub fn rows(symbols: &[Symbol]) -> Vec<Row> {
    let parents = parents(symbols);
    symbols
        .iter()
        .enumerate()
        .map(|(index, symbol)| {
            let mut detail = symbol.kind.clone();
            if let Some(outer) = parents[index] {
                detail.push_str(" in ");
                detail.push_str(&symbols[outer].name);
            }
            detail.push_str(&format!("   Ln {}", symbol.line + 1));
            Row {
                title: symbol.name.clone(),
                detail,
                position: symbol.position(),
            }
        })
        .collect()
}

/// What each symbol is inside: the last symbol before it one level
/// out, if any.
#[must_use]
pub fn parents(symbols: &[Symbol]) -> Vec<Option<usize>> {
    // The last symbol seen at each depth up to the one being looked at.
    let mut path: Vec<usize> = Vec::new();
    symbols
        .iter()
        .enumerate()
        .map(|(index, symbol)| {
            path.truncate(symbol.depth);
            let parent = symbol
                .depth
                .checked_sub(1)
                .and_then(|outer| path.get(outer).copied());
            path.push(index);
            parent
        })
        .collect()
}

/// Whether the symbol at `index` has others inside it.
#[must_use]
pub fn has_children(symbols: &[Symbol], index: usize) -> bool {
    symbols
        .get(index + 1)
        .is_some_and(|next| next.depth > symbols[index].depth)
}

/// The symbols beside the one at `index`: those inside what it is inside
/// (or at the top, for one at the top), itself among them, in order.
#[must_use]
pub fn siblings(symbols: &[Symbol], index: usize) -> Vec<usize> {
    let parents = parents(symbols);
    let Some(own) = parents.get(index).copied() else {
        return Vec::new();
    };
    (0..symbols.len())
        .filter(|each| parents[*each] == own)
        .collect()
}

/// The symbols the caret at `caret` is inside, outermost first, by their
/// places in `symbols`.
///
/// A thing holds the caret from its first word to just after its last,
/// so the end of its last line is still in it. Where one thing ends and
/// the next begins, the caret is in the next: of the things that hold it,
/// the last in the text wins, with what that one is inside.
#[must_use]
pub fn around(caret: Spot, symbols: &[Symbol]) -> Vec<usize> {
    let holds = |symbol: &Symbol| symbol.start <= caret && caret <= symbol.end;
    let mut path: Vec<usize> = Vec::new();
    let mut found: Vec<usize> = Vec::new();
    for (index, symbol) in symbols.iter().enumerate() {
        path.truncate(symbol.depth);
        path.push(index);
        if holds(symbol) {
            found = path
                .iter()
                .copied()
                .filter(|each| holds(&symbols[*each]))
                .collect();
        }
    }
    found
}

/// What names the symbol at `index` across outlines of the same text a
/// moment apart: its name and the names of what it is inside. A tree
/// keeps what is closed by it, so a symbol stays closed as lines come
/// and go above it.
#[must_use]
pub fn key(symbols: &[Symbol], index: usize) -> String {
    let parents = parents(symbols);
    let mut names = vec![symbols[index].name.as_str()];
    let mut at = parents[index];
    while let Some(outer) = at {
        names.push(&symbols[outer].name);
        at = parents[outer];
    }
    names.reverse();
    names.join("\u{1f}")
}

/// The symbols a tree shows, in order: every one but those inside a
/// closed one. `closed` holds the keys (`key`) of the closed ones.
#[must_use]
pub fn visible(symbols: &[Symbol], closed: &HashSet<String>) -> Vec<usize> {
    let mut shown = Vec::new();
    // While set, the depth of a closed symbol whose insides are skipped.
    let mut hiding: Option<usize> = None;
    for (index, symbol) in symbols.iter().enumerate() {
        if let Some(depth) = hiding {
            if symbol.depth > depth {
                continue;
            }
            hiding = None;
        }
        shown.push(index);
        if has_children(symbols, index) && closed.contains(&key(symbols, index)) {
            hiding = Some(symbol.depth);
        }
    }
    shown
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    /// A symbol `name` at `depth`, its name at `line` and taking lines
    /// `line` to `last`, to the end of `last`.
    pub(crate) fn symbol(name: &str, depth: usize, line: u64, last: u64) -> Symbol {
        Symbol {
            name: name.to_owned(),
            kind: "function".to_owned(),
            depth,
            line,
            column: 4,
            start: Spot { line, column: 0 },
            end: Spot {
                line: last,
                column: 1,
            },
        }
    }

    /// impl A (0-9) { fn b (1-3), fn c (4-8) { fn d (5-6) } }, fn e (10-12)
    pub(crate) fn sample() -> Vec<Symbol> {
        vec![
            symbol("A", 0, 0, 9),
            symbol("b", 1, 1, 3),
            symbol("c", 1, 4, 8),
            symbol("d", 2, 5, 6),
            symbol("e", 0, 10, 12),
        ]
    }

    #[test]
    fn the_engine_s_answer_is_read() {
        let answer = json!({"symbols": [
            {"name": "f", "kind": "function", "depth": 0, "line": 2, "column": 3,
             "start": {"line": 2, "column": 0}, "end": {"line": 4, "column": 1}}
        ], "pending": true});
        let (symbols, pending) = read(&answer);
        assert!(pending);
        assert_eq!(symbols.len(), 1);
        assert_eq!(symbols[0].position(), Spot { line: 2, column: 3 });
        assert_eq!(read(&json!({})), (Vec::new(), false));
    }

    #[test]
    fn a_row_says_what_a_symbol_is_inside_and_its_line() {
        let rows = rows(&sample());
        assert_eq!(rows[0].detail, "function   Ln 1");
        assert_eq!(rows[3].detail, "function in c   Ln 6");
        assert_eq!(rows[4].detail, "function   Ln 11");
        assert_eq!(rows[3].position, Spot { line: 5, column: 4 });
    }

    #[test]
    fn parents_and_siblings_follow_depth() {
        let symbols = sample();
        assert_eq!(
            parents(&symbols),
            vec![None, Some(0), Some(0), Some(2), None]
        );
        assert_eq!(siblings(&symbols, 1), vec![1, 2]);
        assert_eq!(siblings(&symbols, 4), vec![0, 4]);
        assert_eq!(siblings(&symbols, 3), vec![3]);
        assert!(has_children(&symbols, 0));
        assert!(!has_children(&symbols, 1));
        assert!(!has_children(&symbols, 4));
    }

    #[test]
    fn the_caret_is_inside_what_holds_it_outermost_first() {
        let symbols = sample();
        assert_eq!(around(Spot { line: 5, column: 2 }, &symbols), vec![0, 2, 3]);
        assert_eq!(around(Spot { line: 2, column: 0 }, &symbols), vec![0, 1]);
        // The end of a thing's last line is still in it.
        assert_eq!(around(Spot { line: 3, column: 1 }, &symbols), vec![0, 1]);
        assert_eq!(
            around(
                Spot {
                    line: 11,
                    column: 0
                },
                &symbols
            ),
            vec![4]
        );
        assert!(
            around(
                Spot {
                    line: 20,
                    column: 0
                },
                &symbols
            )
            .is_empty()
        );
    }

    #[test]
    fn where_one_ends_and_the_next_begins_the_next_wins() {
        let symbols = vec![symbol("a", 0, 0, 2), symbol("b", 0, 2, 4)];
        // a ends at line 2 column 1; b starts at line 2 column 0.
        assert_eq!(around(Spot { line: 2, column: 0 }, &symbols), vec![1]);
    }

    #[test]
    fn a_closed_symbol_hides_what_is_inside_it() {
        let symbols = sample();
        assert_eq!(visible(&symbols, &HashSet::new()), vec![0, 1, 2, 3, 4]);
        let closed = HashSet::from([key(&symbols, 2)]);
        assert_eq!(visible(&symbols, &closed), vec![0, 1, 2, 4]);
        let closed = HashSet::from([key(&symbols, 0)]);
        assert_eq!(visible(&symbols, &closed), vec![0, 4]);
        assert_eq!(key(&symbols, 3), "A\u{1f}c\u{1f}d");
    }
}
