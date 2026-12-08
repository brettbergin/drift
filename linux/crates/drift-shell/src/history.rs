//! A function's history, one version at a time along a slider: the oldest
//! at its left, the newest at its right (Show Function History). The
//! engine reads the versions from git (`git.history`), following the
//! function through its file's new names and through a move from another
//! file. A port of the Mac's `FunctionHistory`.

#![allow(
    missing_docs,
    reason = "the fields are the engine's answers, described in docs/flow.md and docs/commands.md"
)]

use serde::Deserialize;

use crate::flow::Commit;

/// One line of a version.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct VersionLine {
    pub text: String,
    /// Whether this version wrote it.
    #[serde(default)]
    pub came: bool,
}

/// Where a function was before it was moved.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Moved {
    pub path: String,
    pub line: u64,
}

/// A function as one commit left it, or as it is now and in no commit.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Version {
    /// `None` for the text as it is now.
    #[serde(default)]
    pub commit: Option<Commit>,
    pub path: String,
    #[serde(default)]
    pub line: u64,
    #[serde(default)]
    pub lines: Vec<VersionLine>,
    #[serde(default)]
    pub gone: u64,
    #[serde(default)]
    pub born: bool,
    #[serde(default)]
    pub moved_from: Option<Moved>,
}

/// A function's versions, and which one is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct FunctionHistory {
    pub name: String,
    /// Oldest first: the slider's order.
    versions: Vec<Version>,
    position: usize,
}

impl FunctionHistory {
    /// `newest_first` as the engine gives them; the newest is shown.
    pub fn new(name: &str, mut newest_first: Vec<Version>) -> Self {
        newest_first.reverse();
        let position = newest_first.len().saturating_sub(1);
        Self {
            name: name.to_owned(),
            versions: newest_first,
            position,
        }
    }

    pub fn versions(&self) -> &[Version] {
        &self.versions
    }

    pub fn position(&self) -> usize {
        self.position
    }

    /// Shows version `position`, within the ends.
    pub fn set_position(&mut self, position: usize) {
        self.position = position.min(self.versions.len().saturating_sub(1));
    }

    /// Moves the slider by `delta` versions. Whether it moved.
    pub fn move_by(&mut self, delta: i64) -> bool {
        let before = self.position;
        let wanted = (self.position as i64 + delta).max(0) as usize;
        self.set_position(wanted);
        self.position != before
    }

    /// The version shown.
    pub fn shown(&self) -> Option<&Version> {
        self.versions.get(self.position)
    }

    /// Where the slider is, as a person counts: `3 of 7`.
    pub fn count(&self) -> String {
        if self.versions.is_empty() {
            "No versions".to_owned()
        } else {
            format!("{} of {}", self.position + 1, self.versions.len())
        }
    }

    /// What the version shown is: its commit's short name, who made it,
    /// the day (`day` writes a time as a day where the person is), and its
    /// first line. The text now says it is not committed.
    pub fn title(&self, day: impl Fn(i64) -> String) -> String {
        let Some(version) = self.shown() else {
            return String::new();
        };
        match &version.commit {
            None => "Not committed yet".to_owned(),
            Some(commit) => format!(
                "{}  {}  {}  {}",
                commit.short(),
                commit.author,
                day(commit.time),
                commit.subject
            ),
        }
    }

    /// What the version shown did, and where it is.
    pub fn detail(&self) -> String {
        let Some(version) = self.shown() else {
            return String::new();
        };
        let place = format!("{}:{}", version.path, version.line + 1);
        if let Some(moved) = &version.moved_from {
            return format!(
                "Moved here from {}:{}   {place}",
                moved.path,
                moved.line + 1
            );
        }
        if version.born {
            return format!("First written   {place}");
        }
        let mut said = Vec::new();
        let came = version.lines.iter().filter(|line| line.came).count();
        match came {
            0 => {}
            1 => said.push("1 line written".to_owned()),
            many => said.push(format!("{many} lines written")),
        }
        match version.gone {
            0 => {}
            1 => said.push("1 taken out".to_owned()),
            many => said.push(format!("{many} taken out")),
        }
        if self.position > 0 && self.versions[self.position - 1].path != version.path {
            said.push(format!(
                "renamed from {}",
                self.versions[self.position - 1].path
            ));
        }
        if said.is_empty() {
            place
        } else {
            format!("{}   {place}", said.join(", "))
        }
    }
}

/// A thing a document defines, as `syntax.outline` gives it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Symbol {
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub depth: u64,
    pub start: Spot,
    pub end: Spot,
}

/// A place in a document: a line and a column, from 0.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Spot {
    pub line: u64,
    pub column: u64,
}

/// The innermost thing in `outline` that `at` is inside, whole, its very
/// end included (a caret after its last character): what a history is
/// asked for. A heading is no function.
pub fn function_around(at: Spot, outline: &[Symbol]) -> Option<&Symbol> {
    outline
        .iter()
        .filter(|s| {
            s.kind != "heading" && s.start.line < s.end.line && s.start <= at && at <= s.end
        })
        .max_by_key(|s| s.depth)
}

/// The lines `symbol` takes, first to last: an end at the start of a line
/// belongs to the line before.
pub fn lines_of(symbol: &Symbol) -> (u64, u64) {
    let last = if symbol.end.column == 0 && symbol.end.line > symbol.start.line {
        symbol.end.line - 1
    } else {
        symbol.end.line
    };
    (symbol.start.line, last.max(symbol.start.line))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn versions() -> Vec<Version> {
        serde_json::from_value(json!([
            {"commit": null, "path": "b.py", "line": 3,
             "lines": [{"text": "def f():", "came": false}, {"text": "  return 2", "came": true}],
             "gone": 1, "born": false, "moved_from": null},
            {"commit": {"id": "abcdef0123", "author": "Ada", "time": 0, "subject": "Rename"},
             "path": "b.py", "line": 3, "lines": [{"text": "def f():", "came": false}],
             "gone": 0, "born": false, "moved_from": {"path": "a.py", "line": 9}},
            {"commit": {"id": "0000000aaa", "author": "Bo", "time": 0, "subject": "Start"},
             "path": "a.py", "line": 9, "lines": [{"text": "def f():", "came": true}],
             "gone": 0, "born": true, "moved_from": null}
        ]))
        .unwrap()
    }

    #[test]
    fn the_newest_is_shown_at_the_slider_s_right() {
        let mut history = FunctionHistory::new("f", versions());
        assert_eq!(history.count(), "3 of 3");
        assert_eq!(history.title(|_| "day".into()), "Not committed yet");
        assert_eq!(history.detail(), "1 line written, 1 taken out   b.py:4");
        assert!(history.move_by(-1));
        assert_eq!(
            history.title(|_| "1970-01-01".into()),
            "abcdef0  Ada  1970-01-01  Rename"
        );
        assert_eq!(history.detail(), "Moved here from a.py:10   b.py:4");
        assert!(history.move_by(-5));
        assert_eq!(history.detail(), "First written   a.py:10");
        assert!(!history.move_by(-1));
        assert_eq!(history.count(), "1 of 3");
    }

    #[test]
    fn the_function_asked_about_is_the_innermost_the_caret_is_in() {
        let outline: Vec<Symbol> = serde_json::from_value(json!([
            {"name": "C", "kind": "class", "depth": 0,
             "start": {"line": 0, "column": 0}, "end": {"line": 10, "column": 0}},
            {"name": "m", "kind": "function", "depth": 1,
             "start": {"line": 2, "column": 4}, "end": {"line": 5, "column": 0}},
            {"name": "x", "kind": "variable", "depth": 1,
             "start": {"line": 7, "column": 4}, "end": {"line": 7, "column": 9}}
        ]))
        .unwrap();
        let found = function_around(Spot { line: 3, column: 2 }, &outline).unwrap();
        assert_eq!(found.name, "m");
        assert_eq!(lines_of(found), (2, 4));
        let found = function_around(Spot { line: 7, column: 5 }, &outline).unwrap();
        assert_eq!(found.name, "C", "a one-line thing is no function");
        assert!(
            function_around(
                Spot {
                    line: 12,
                    column: 0
                },
                &outline
            )
            .is_none()
        );
    }
}
