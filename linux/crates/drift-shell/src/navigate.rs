//! Getting around by name, as the Linux shell does it: the jump list
//! Back and Forward go through (the Mac's JumpList.swift), what to do
//! about a name's definitions in the folder's index (DefinitionChoice in
//! SymbolIndex.swift), what Peek Definition shows (Peek.swift), who
//! calls what as a server says (`lsp.call_hierarchy`, `lsp.incoming_calls`,
//! `lsp.outgoing_calls`), and what is typed to go to a line.
//!
//! Columns are UTF-16 units from 0, as everywhere in the engine.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::lsp::Span;

// MARK: The jump list

/// Somewhere a jump was made from: a line of a document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JumpPlace {
    /// The file's whole path; `None` for a document with no file.
    pub path: Option<String>,
    /// The document it was in when it was recorded. A file closed and
    /// opened again is another document, so a place in a file is found
    /// by its path.
    pub doc: u64,
    /// The line, from 0.
    pub line: u64,
    /// The column, in UTF-16 units.
    pub column: u64,
    /// The engine's mark that keeps the place on its text while its
    /// document is open (`mark.set`); `None` while it is not, when
    /// `line` and `column` are where the text last was. No part of which
    /// spot the place is.
    #[serde(default, skip_serializing)]
    pub mark: Option<u64>,
}

impl JumpPlace {
    /// Whether `other` is the same line of the same file, or of the same
    /// document where neither has a file.
    pub fn is_same_spot(&self, other: &JumpPlace) -> bool {
        if self.line != other.line {
            return false;
        }
        match (&self.path, &other.path) {
            (Some(mine), Some(theirs)) => mine == theirs,
            (None, None) => self.doc == other.doc,
            _ => false,
        }
    }
}

/// The places jumps were made from, in order, and where among them the
/// window is now.
///
/// It works as a browser's history does. A jump records where it was
/// made from. Back returns to the last of those, remembering where Back
/// was pressed so that Forward can return there. A jump made after going
/// back forgets what was ahead.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JumpList {
    /// The places, oldest first.
    places: Vec<JumpPlace>,
    /// Which of `places` the window is at; `places.len()` when it is
    /// past them all, somewhere no jump has been made from yet.
    at: usize,
    #[serde(default = "default_limit")]
    limit: usize,
}

/// How many places a list keeps.
pub const JUMP_LIMIT: usize = 100;

fn default_limit() -> usize {
    JUMP_LIMIT
}

impl Default for JumpList {
    fn default() -> Self {
        Self::new(JUMP_LIMIT)
    }
}

impl JumpList {
    /// An empty list that keeps at most `limit` places.
    pub fn new(limit: usize) -> Self {
        Self {
            places: Vec::new(),
            at: 0,
            limit: limit.max(1),
        }
    }

    /// A list of `places`, oldest first, at the one `at` counts to: one
    /// kept from before (a session). Somewhere that is not among them is
    /// past them all. Marks are not kept from before.
    pub fn restored(places: Vec<JumpPlace>, at: usize, limit: usize) -> Self {
        let limit = limit.max(1);
        let dropped = places.len().saturating_sub(limit);
        let places: Vec<JumpPlace> = places
            .into_iter()
            .skip(dropped)
            .map(|place| JumpPlace {
                mark: None,
                ..place
            })
            .collect();
        let at = at
            .checked_sub(dropped)
            .filter(|at| *at < places.len())
            .unwrap_or(places.len());
        Self { places, at, limit }
    }

    /// The places, oldest first.
    pub fn places(&self) -> &[JumpPlace] {
        &self.places
    }

    /// Which of the places the window is at; `places().len()` when it is
    /// past them all.
    pub fn at(&self) -> usize {
        self.at
    }

    fn is_past_them_all(&self) -> bool {
        self.at >= self.places.len()
    }

    /// Whether Back has somewhere to go.
    pub fn can_go_back(&self) -> bool {
        if self.is_past_them_all() {
            !self.places.is_empty()
        } else {
            self.at > 0
        }
    }

    /// Whether Forward has somewhere to go.
    pub fn can_go_forward(&self) -> bool {
        self.at + 1 < self.places.len()
    }

    /// A jump is about to be made from `here`. The marks of the places
    /// it forgets are given back, to be dropped.
    pub fn record(&mut self, here: JumpPlace) -> Vec<u64> {
        let mut gone = Vec::new();
        if !self.is_past_them_all() {
            // What was ahead is no longer where Forward goes.
            gone.extend(
                self.places
                    .drain(self.at + 1..)
                    .filter_map(|place| place.mark),
            );
        }
        match self.places.last() {
            // The same line twice running is one place.
            Some(last) if last.is_same_spot(&here) => gone.extend(here.mark),
            _ => self.places.push(here),
        }
        if self.places.len() > self.limit {
            let over = self.places.len() - self.limit;
            gone.extend(self.places.drain(..over).filter_map(|place| place.mark));
        }
        self.at = self.places.len();
        gone
    }

    /// The place to go back to from `here`, or `None` if there is none.
    pub fn back(&mut self, here: JumpPlace) -> Option<JumpPlace> {
        if self.is_past_them_all() {
            let last = self.places.last()?;
            // Where Back was pressed is where Forward returns to; unless
            // that is the last place already.
            if !last.is_same_spot(&here) {
                self.places.push(here);
            }
            self.at = self.places.len() - 1;
        }
        if self.at == 0 {
            return None;
        }
        self.at -= 1;
        self.places.get(self.at).cloned()
    }

    /// The place to go forward to, or `None` if nothing is ahead.
    pub fn forward(&mut self) -> Option<JumpPlace> {
        if !self.can_go_forward() {
            return None;
        }
        self.at += 1;
        self.places.get(self.at).cloned()
    }

    /// Makes each place what `change` says it is now, the list staying at
    /// the one it was at: for places whose text has moved.
    pub fn update(&mut self, mut change: impl FnMut(&mut JumpPlace)) {
        for place in &mut self.places {
            change(place);
        }
    }

    /// Drops every place `gone` says can no longer be gone to.
    pub fn forget(&mut self, gone: impl Fn(&JumpPlace) -> bool) {
        let was_past_them_all = self.is_past_them_all();
        let mut kept = Vec::new();
        let mut at = 0;
        for (index, place) in std::mem::take(&mut self.places).into_iter().enumerate() {
            if gone(&place) {
                continue;
            }
            if index <= self.at {
                at = kept.len();
            }
            kept.push(place);
        }
        self.at = if was_past_them_all {
            kept.len()
        } else {
            at.min(kept.len().saturating_sub(1))
        };
        self.places = kept;
    }
}

// MARK: Definitions in the folder's index

/// A name the folder's index says is defined somewhere
/// (`symbols.definitions`, `symbols.find`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct FolderSymbol {
    /// Origin returned by a multi-folder symbols.find.
    #[serde(default)]
    pub workspace: Option<u64>,
    /// The name.
    pub name: String,
    #[serde(default)]
    /// What it is: `function`, `class`.
    pub kind: String,
    /// The file, by its path from the folder's root; empty for a
    /// definition in a document that is not one of the folder's files.
    #[serde(default)]
    pub path: String,
    /// The line, from 0.
    pub line: u64,
    /// The column of its name, in UTF-16 units.
    pub column: u64,
    /// Which characters of the name fit what was typed (`symbols.find`),
    /// in UTF-16 units.
    #[serde(default)]
    pub positions: Vec<u64>,
}

/// The definitions `symbols.definitions` or `symbols.find` gave, and
/// whether the folder is still being read.
pub fn folder_symbols(answer: &Value, key: &str) -> (Vec<FolderSymbol>, bool) {
    let symbols = answer
        .get(key)
        .cloned()
        .and_then(|list| serde_json::from_value(list).ok())
        .unwrap_or_default();
    let indexing = answer
        .get("indexing")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    (symbols, indexing)
}

/// What to do about a name's definitions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefinitionChoice {
    /// Nothing in the folder defines it.
    None,
    /// The caret is on its only definition.
    Here,
    /// Go to this one.
    Go(FolderSymbol),
    /// Several, no likelier than each other: a list.
    Choose(Vec<FolderSymbol>),
}

impl DefinitionChoice {
    /// What to do about `definitions`, asked for from `line` and `column`
    /// of the file at `path` (from the folder's root; `None` for a
    /// document that is not one of the folder's files).
    pub fn among(
        definitions: Vec<FolderSymbol>,
        path: Option<&str>,
        line: u64,
        column: u64,
    ) -> Self {
        if definitions.is_empty() {
            return Self::None;
        }
        // Asked from a definition, it is not that one that is wanted.
        let others: Vec<FolderSymbol> = definitions
            .into_iter()
            .filter(|definition| {
                if path != Some(definition.path.as_str()) || definition.line != line {
                    return true;
                }
                let end = definition.column + definition.name.encode_utf16().count() as u64;
                !(definition.column..=end).contains(&column)
            })
            .collect();
        match others.len() {
            0 => return Self::Here,
            1 => return Self::Go(others[0].clone()),
            _ => {}
        }
        let local: Vec<&FolderSymbol> = others
            .iter()
            .filter(|symbol| Some(symbol.path.as_str()) == path)
            .collect();
        if let [one] = local.as_slice() {
            return Self::Go((*one).clone());
        }
        Self::Choose(others)
    }
}

/// One symbol as a list shows it beside its name: what it is and where.
pub fn symbol_detail(symbol: &FolderSymbol) -> String {
    if symbol.path.is_empty() {
        format!("{}   Ln {}", symbol.kind, symbol.line + 1)
    } else {
        format!("{}   {}:{}", symbol.kind, symbol.path, symbol.line + 1)
    }
}

// MARK: Peek Definition

/// The most lines a peek shows, however much room there is.
pub const PEEK_MOST_LINES: u64 = 12;

/// How many lines a peek shows of a file of `total` lines where `room`
/// lines would fit: as many as fit, up to the most, no more than the
/// file has, and one at the least.
pub fn peek_lines(total: u64, room: u64) -> u64 {
    PEEK_MOST_LINES.min(total).min(room).max(1)
}

/// What Peek Definition shows: where a name is defined, to be looked at
/// under the line the name was asked about from, without going there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeekTarget {
    /// The name whose definition this is.
    pub name: String,
    /// The file it is in, by its whole path; `None` for a definition in
    /// the document it was asked from, where that is no file.
    pub path: Option<String>,
    /// The line of its name, from 0.
    pub line: u64,
    /// The column of its name, in UTF-16 units.
    pub column: u64,
    /// How many definitions the name has. The first is the one shown.
    pub count: usize,
}

impl PeekTarget {
    /// What is written over what is shown: the name, where it is
    /// defined, and how many definitions there are if more than one.
    /// `file` is the file as it is to be named, from its folder's root;
    /// `None` for a definition in a document that is no file.
    pub fn title(&self, file: Option<&str>) -> String {
        let mut parts = vec![
            self.name.clone(),
            match file {
                Some(file) => format!("{file}:{}", self.line + 1),
                None => format!("Ln {}", self.line + 1),
            },
        ];
        if self.count > 1 {
            parts.push(format!("1 of {}", self.count));
        }
        parts.join("   ")
    }
}

// MARK: Who calls what

/// A function as a server knows it (`lsp.call_hierarchy`), to ask who
/// calls it and whom it calls.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CallItem {
    /// What it is called.
    pub name: String,
    #[serde(default)]
    /// What kind of thing it is.
    pub kind: String,
    #[serde(default)]
    /// A line more about it.
    pub detail: Option<String>,
    /// The file it is in, by its whole path.
    pub path: String,
    /// Where its name is.
    #[serde(flatten)]
    pub span: Span,
    /// The item as the server gave it: what it is asked about again.
    #[serde(default)]
    pub raw: Value,
    /// The server that gave it.
    #[serde(default)]
    pub server: u64,
}

/// A function that calls, or is called by, another.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Call {
    /// The other function.
    pub item: CallItem,
    /// Where the calls are: in the caller, whichever way it runs.
    #[serde(default)]
    pub sites: Vec<Span>,
}

/// Which way calls are asked about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallDirection {
    /// Who calls it.
    Incoming,
    /// Whom it calls.
    Outgoing,
}

impl CallDirection {
    /// The engine's command that asks it.
    pub fn command(self) -> &'static str {
        match self {
            Self::Incoming => "lsp.incoming_calls",
            Self::Outgoing => "lsp.outgoing_calls",
        }
    }
}

/// The functions `lsp.call_hierarchy` said are at a place.
pub fn call_items(result: &Value) -> Vec<CallItem> {
    result
        .get("items")
        .cloned()
        .and_then(|items| serde_json::from_value(items).ok())
        .unwrap_or_default()
}

/// The calls `lsp.incoming_calls` or `lsp.outgoing_calls` gave.
pub fn calls(result: &Value) -> Vec<Call> {
    result
        .get("calls")
        .cloned()
        .and_then(|calls| serde_json::from_value(calls).ok())
        .unwrap_or_default()
}

impl Call {
    /// Where choosing this call goes: a caller to where it calls; a
    /// callee to where it is defined.
    pub fn goes_to(&self, direction: CallDirection) -> (u64, u64) {
        match (direction, self.sites.first()) {
            (CallDirection::Incoming, Some(site)) => (site.line, site.column),
            _ => (self.item.span.line, self.item.span.column),
        }
    }

    /// What a list shows beside the other function's name: what it is,
    /// where the row goes, and how many calls there are if more than one.
    /// `shown` is the file as the list names it.
    pub fn detail(&self, direction: CallDirection, shown: &str) -> String {
        let (line, _) = self.goes_to(direction);
        let mut detail = format!("{}   {shown}:{}", self.item.kind, line + 1);
        if self.sites.len() > 1 {
            detail.push_str(&format!("   {} calls", self.sites.len()));
        }
        detail
    }
}

// MARK: Go to Line

/// What `:` and what follows it in a list mean: a line to go to, from 0;
/// `Err` with what to show while it is not one yet. `None` where what
/// was typed is not a line at all.
pub fn line_typed(query: &str) -> Option<Result<u64, &'static str>> {
    let rest = query.strip_prefix(':')?;
    // `12:5` goes to line 12; the column is let be.
    let number = rest.split(':').next().unwrap_or("").trim();
    Some(match number.parse::<u64>() {
        Ok(number) if number >= 1 => Ok(number - 1),
        _ => Err("Type a line number"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn place(path: &str, line: u64) -> JumpPlace {
        JumpPlace {
            path: Some(path.to_owned()),
            doc: 1,
            line,
            column: 0,
            mark: None,
        }
    }

    #[test]
    fn back_and_forward_go_through_jumps_like_a_browser() {
        let mut list = JumpList::default();
        assert!(!list.can_go_back());
        list.record(place("a", 1));
        list.record(place("a", 10));
        // Now at b:5.
        assert_eq!(list.back(place("b", 5)), Some(place("a", 10)));
        assert_eq!(list.back(place("a", 10)), Some(place("a", 1)));
        assert_eq!(list.back(place("a", 1)), None);
        assert_eq!(list.forward(), Some(place("a", 10)));
        assert_eq!(list.forward(), Some(place("b", 5)));
        assert_eq!(list.forward(), None);
    }

    #[test]
    fn a_jump_after_going_back_forgets_what_was_ahead() {
        let mut list = JumpList::default();
        list.record(place("a", 1));
        list.record(place("a", 2));
        list.back(place("a", 3));
        list.back(place("a", 2));
        list.record(place("a", 1));
        assert!(!list.can_go_forward());
        assert_eq!(list.places(), &[place("a", 1)]);
    }

    #[test]
    fn the_same_line_twice_is_one_place_and_its_mark_is_given_back() {
        let mut list = JumpList::default();
        list.record(place("a", 4));
        let again = JumpPlace {
            column: 9,
            mark: Some(7),
            ..place("a", 4)
        };
        assert_eq!(list.record(again), vec![7]);
        assert_eq!(list.places().len(), 1);
    }

    #[test]
    fn a_list_keeps_no_more_than_its_limit() {
        let mut list = JumpList::new(2);
        list.record(JumpPlace {
            mark: Some(1),
            ..place("a", 1)
        });
        list.record(place("a", 2));
        assert_eq!(list.record(place("a", 3)), vec![1]);
        assert_eq!(list.places(), &[place("a", 2), place("a", 3)]);
    }

    #[test]
    fn places_with_no_file_are_the_same_only_in_one_document() {
        let one = JumpPlace {
            path: None,
            doc: 1,
            line: 0,
            column: 0,
            mark: None,
        };
        let other = JumpPlace {
            doc: 2,
            ..one.clone()
        };
        assert!(!one.is_same_spot(&other));
        assert!(one.is_same_spot(&one.clone()));
        assert!(!one.is_same_spot(&place("a", 0)));
    }

    #[test]
    fn forget_keeps_the_list_at_the_place_it_was() {
        let mut list = JumpList::default();
        for line in 0..4 {
            list.record(place("a", line));
        }
        list.back(place("a", 9));
        list.back(place("a", 3));
        // At a:2.
        list.forget(|place| place.line == 0);
        assert_eq!(list.at(), 1);
        assert_eq!(list.places()[list.at()], place("a", 2));
        list.forget(|_| true);
        assert_eq!(list.at(), 0);
        assert!(!list.can_go_back());
    }

    #[test]
    fn a_list_is_written_and_read_back_without_its_marks() {
        let mut list = JumpList::default();
        list.record(JumpPlace {
            mark: Some(3),
            ..place("a", 1)
        });
        let written = serde_json::to_value(&list).unwrap();
        let read: JumpList = serde_json::from_value(written).unwrap();
        assert_eq!(read.places(), &[place("a", 1)]);
        let restored = JumpList::restored(vec![place("a", 1), place("a", 2)], 7, 1);
        assert_eq!(restored.places(), &[place("a", 2)]);
        assert_eq!(restored.at(), 1);
    }

    fn symbol(path: &str, line: u64, column: u64) -> FolderSymbol {
        FolderSymbol {
            workspace: None,
            name: "run".to_owned(),
            kind: "function".to_owned(),
            path: path.to_owned(),
            line,
            column,
            positions: Vec::new(),
        }
    }

    #[test]
    fn definitions_are_gone_to_when_the_choice_is_safe() {
        use DefinitionChoice as Choice;
        assert_eq!(Choice::among(vec![], Some("a.rs"), 0, 0), Choice::None);
        // On its only definition.
        assert_eq!(
            Choice::among(vec![symbol("a.rs", 3, 4)], Some("a.rs"), 3, 6),
            Choice::Here
        );
        // One elsewhere.
        assert_eq!(
            Choice::among(vec![symbol("b.rs", 3, 4)], Some("a.rs"), 9, 0),
            Choice::Go(symbol("b.rs", 3, 4))
        );
        // Several, one in this file.
        assert_eq!(
            Choice::among(
                vec![symbol("a.rs", 1, 0), symbol("b.rs", 3, 4)],
                Some("a.rs"),
                9,
                0
            ),
            Choice::Go(symbol("a.rs", 1, 0))
        );
        // Several elsewhere: a list.
        let both = vec![symbol("b.rs", 1, 0), symbol("c.rs", 3, 4)];
        assert_eq!(
            Choice::among(both.clone(), Some("a.rs"), 9, 0),
            Choice::Choose(both)
        );
    }

    #[test]
    fn index_answers_are_read() {
        let answer = json!({"definitions": [
            {"name": "run", "kind": "function", "path": "a.rs", "line": 1, "column": 3}
        ], "indexing": true});
        let (found, indexing) = folder_symbols(&answer, "definitions");
        assert!(indexing);
        assert_eq!(found, vec![symbol("a.rs", 1, 3)]);
        assert_eq!(symbol_detail(&found[0]), "function   a.rs:2");
        assert_eq!(symbol_detail(&symbol("", 4, 0)), "function   Ln 5");
    }

    #[test]
    fn a_peek_says_what_it_shows() {
        let target = PeekTarget {
            name: "run".to_owned(),
            path: Some("/r/src/a.rs".to_owned()),
            line: 9,
            column: 3,
            count: 3,
        };
        assert_eq!(target.title(Some("src/a.rs")), "run   src/a.rs:10   1 of 3");
        let one = PeekTarget { count: 1, ..target };
        assert_eq!(one.title(None), "run   Ln 10");
        assert_eq!(peek_lines(400, 30), PEEK_MOST_LINES);
        assert_eq!(peek_lines(3, 30), 3);
        assert_eq!(peek_lines(400, 0), 1);
    }

    #[test]
    fn calls_are_read_and_say_where_they_go() {
        let result = json!({"calls": [{
            "item": {"name": "main", "kind": "function", "path": "/r/a.py",
                     "line": 1, "column": 4, "end_line": 1, "end_column": 8,
                     "raw": {"x": 1}, "server": 2},
            "sites": [
                {"line": 5, "column": 2, "end_line": 5, "end_column": 5},
                {"line": 7, "column": 2, "end_line": 7, "end_column": 5}
            ]
        }]});
        let calls = calls(&result);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].item.server, 2);
        assert_eq!(calls[0].goes_to(CallDirection::Incoming), (5, 2));
        assert_eq!(calls[0].goes_to(CallDirection::Outgoing), (1, 4));
        assert_eq!(
            calls[0].detail(CallDirection::Incoming, "a.py"),
            "function   a.py:6   2 calls"
        );
        let items = call_items(&json!({"items": [result["calls"][0]["item"]]}));
        assert_eq!(items[0].name, "main");
        assert_eq!(items[0].raw, json!({"x": 1}));
    }

    #[test]
    fn a_colon_and_a_number_is_a_line() {
        assert_eq!(line_typed(":12"), Some(Ok(11)));
        assert_eq!(line_typed(":12:4"), Some(Ok(11)));
        assert_eq!(line_typed(":"), Some(Err("Type a line number")));
        assert_eq!(line_typed(":0"), Some(Err("Type a line number")));
        assert_eq!(line_typed("main"), None);
    }
}

#[test]
fn workspace_integrity_symbols_keep_owners() {
    let (rows, _) = folder_symbols(
        &serde_json::json!({"symbols":[
            {"name":"run","path":"lib.rs","line":0,"column":0,"workspace":1},
            {"name":"run","path":"lib.rs","line":0,"column":0,"workspace":2}
        ]}),
        "symbols",
    );
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0], rows[1]);
}
