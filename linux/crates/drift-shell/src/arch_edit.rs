//! A folder's architecture rules as the Settings window changes them: the
//! `[[mark]]` and `[[require]]` entries of its `.drift/flow.toml`
//! (docs/flow.md), read from the text and changed in it. A port of the
//! Mac's `ArchRuleEdit` (Sources/DriftCore/ArchRuleEdit.swift), with the
//! part of its `SettingsDraft` and `ArchRules` the window needs for them.
//!
//! What is here changes the text and nothing else of it. An entry that is
//! changed has the values that changed written over where they are; one
//! that is added goes under the last of its kind; one taken out goes with
//! the blank line that set it off. The file's comments, its order, and
//! whatever else a person wrote in it (a mark's `query`, a rule this does
//! not show) stay as written, so the file can still be kept by hand.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::arch::Progress;
use crate::toml::{Document, Value};
use crate::toml_edit;

/// Where a folder's rules are, under the folder.
pub const FILE: &str = ".drift/flow.toml";

/// A mark: what calls of some names are for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    /// What it is called.
    pub name: String,
    /// What it is for, in a word: `auth`. A requirement's `through` names
    /// it by this or by its name.
    pub kind: String,
    /// The names whose calls are its places.
    pub symbols: Vec<String>,
    /// Whether it has a query that finds places too. A query is written by
    /// hand and is not changed here.
    pub has_query: bool,
}

impl Mark {
    /// A mark with no query.
    #[must_use]
    pub fn new(name: &str, kind: &str, symbols: &[&str]) -> Self {
        Self {
            name: name.to_owned(),
            kind: kind.to_owned(),
            symbols: symbols.iter().map(|&symbol| symbol.to_owned()).collect(),
            has_query: false,
        }
    }
}

/// A requirement of the folder's paths.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Requirement {
    /// What it is called.
    pub name: String,
    /// The sources it is about: a rule's kind or its name, or `*`.
    pub from: String,
    /// The sinks it is about, the same.
    pub to: String,
    /// The marks a path is to pass. `None`: no path may go at all.
    pub through: Option<String>,
    /// What to say where it is broken, if not what drift says.
    pub message: Option<String>,
}

impl Requirement {
    /// A requirement that lets no path go, with nothing of its own to say.
    #[must_use]
    pub fn new(name: &str, from: &str, to: &str) -> Self {
        Self {
            name: name.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
            through: None,
            message: None,
        }
    }
}

/// One change to the entries. An entry is known by what it says (`was`),
/// not by where it is, so that a change made in the window is made to the
/// same entry of a file that was edited by hand meanwhile; if the file no
/// longer has it, nothing is changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// A mark put under the last.
    AddMark(Mark),
    /// A mark changed.
    ChangeMark {
        /// What it said.
        was: Mark,
        /// What it is to say.
        to: Mark,
    },
    /// A mark taken out.
    RemoveMark(Mark),
    /// A requirement put under the last.
    AddRequirement(Requirement),
    /// A requirement changed.
    ChangeRequirement {
        /// What it said.
        was: Requirement,
        /// What it is to say.
        to: Requirement,
    },
    /// A requirement taken out.
    RemoveRequirement(Requirement),
}

impl Change {
    fn changes_nothing(&self) -> bool {
        match self {
            Self::ChangeMark { was, to } => was == to,
            Self::ChangeRequirement { was, to } => was == to,
            _ => false,
        }
    }
}

// MARK: Lines

/// The lines of `text`, without their endings. What follows the last line
/// ending is not a line.
fn lines_of(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_owned())
        .collect();
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

fn is_blank(line: &str) -> bool {
    line.chars().all(|c| c == ' ' || c == '\t')
}

fn is_comment(line: &str) -> bool {
    line.trim_start_matches([' ', '\t']).starts_with('#')
}

/// Lines as a file, each with the ending `text` has its lines end with.
fn joined(lines: &[String], text: &str) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
    lines.join(ending) + ending
}

/// Which lines start a table, leaving out those inside a string that goes
/// on over lines, where a line that looks like a table's start is not
/// one. A query is such a string, and is full of brackets.
fn headers(lines: &[String]) -> Vec<usize> {
    let mut headers = Vec::new();
    let mut inside: Option<&str> = None;
    for (number, line) in lines.iter().enumerate() {
        let mut rest: &str = line;
        if let Some(delimiter) = inside {
            let Some(end) = rest.find(delimiter) else {
                continue;
            };
            rest = &rest[end + delimiter.len()..];
            inside = None;
        } else if line.trim_start_matches([' ', '\t']).starts_with('[') {
            headers.push(number);
            continue;
        }
        // Past each string on the line, to see whether one is left open at
        // its end.
        while let Some(first) = rest.chars().next() {
            if first == '#' {
                break;
            }
            if rest.starts_with("\"\"\"") || rest.starts_with("'''") {
                let delimiter = if first == '"' { "\"\"\"" } else { "'''" };
                rest = &rest[3..];
                if let Some(end) = rest.find(delimiter) {
                    rest = &rest[end + 3..];
                } else {
                    inside = Some(delimiter);
                    break;
                }
            } else if first == '"' || first == '\'' {
                let mut chars = rest[1..].char_indices();
                let mut end = rest.len();
                while let Some((at, c)) = chars.next() {
                    if c == first {
                        end = at + 2;
                        break;
                    }
                    if c == '\\' && first == '"' {
                        chars.next();
                    }
                }
                rest = &rest[end.min(rest.len())..];
            } else {
                rest = &rest[first.len_utf8()..];
            }
        }
    }
    headers
}

/// Takes the lines `range` out, and the blank line that set them off.
fn take(range: std::ops::Range<usize>, lines: &mut Vec<String>) {
    let at = range.start;
    lines.drain(range);
    if at == 0 {
        while lines.first().is_some_and(|line| is_blank(line)) {
            lines.remove(0);
        }
    } else if at == lines.len() {
        while lines.last().is_some_and(|line| is_blank(line)) {
            lines.pop();
        }
    } else if is_blank(&lines[at - 1]) && is_blank(&lines[at]) {
        lines.remove(at - 1);
    }
}

// MARK: Reading

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Table {
    Mark,
    Require,
    Source,
    Sink,
}

impl Table {
    const ALL: [Self; 4] = [Self::Mark, Self::Require, Self::Source, Self::Sink];

    fn header(self) -> &'static str {
        match self {
            Self::Mark => "[[mark]]",
            Self::Require => "[[require]]",
            Self::Source => "[[source]]",
            Self::Sink => "[[sink]]",
        }
    }
}

/// An entry as it is written: the lines it takes up, from its header to
/// the last line that says something of it.
#[derive(Clone, Debug)]
struct Block {
    table: Table,
    lines: std::ops::Range<usize>,
}

fn blocks(lines: &[String]) -> Vec<Block> {
    let headers = headers(lines);
    headers
        .iter()
        .enumerate()
        .filter_map(|(index, &start)| {
            let header: String = lines[start]
                .chars()
                .filter(|&c| c != ' ' && c != '\t')
                .collect();
            let table = Table::ALL
                .into_iter()
                .find(|table| header.starts_with(table.header()))?;
            // Comments and blank lines under it and over the next may be
            // about the next.
            let mut end = headers.get(index + 1).copied().unwrap_or(lines.len());
            while end > start + 1 && (is_blank(&lines[end - 1]) || is_comment(&lines[end - 1])) {
                end -= 1;
            }
            Some(Block {
                table,
                lines: start..end,
            })
        })
        .collect()
}

/// What an entry says of itself, under its header.
fn body(block: &Block, lines: &[String]) -> String {
    lines[block.lines.start + 1..block.lines.end].join("\n")
}

fn string(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) => Some(text.clone()),
        _ => None,
    }
}

fn mark(block: &Block, lines: &[String]) -> Mark {
    let said = Document::parse(&body(block, lines));
    let symbols = match said.get("symbols") {
        Some(Value::Array(values)) => values.iter().filter_map(|v| string(Some(v))).collect(),
        _ => Vec::new(),
    };
    // A query is a string over several lines, which is not read as a
    // value: it is there if its key is.
    let has_query = lines[block.lines.start + 1..block.lines.end]
        .iter()
        .any(|line| {
            line.trim_start_matches([' ', '\t'])
                .strip_prefix("query")
                .is_some_and(|rest| rest.trim_start_matches([' ', '\t']).starts_with('='))
        });
    Mark {
        name: string(said.get("name")).unwrap_or_default(),
        kind: string(said.get("kind")).unwrap_or_default(),
        symbols,
        has_query,
    }
}

fn requirement(block: &Block, lines: &[String]) -> Requirement {
    let said = Document::parse(&body(block, lines));
    Requirement {
        name: string(said.get("name")).unwrap_or_default(),
        from: string(said.get("from")).unwrap_or_default(),
        to: string(said.get("to")).unwrap_or_default(),
        through: string(said.get("through")),
        message: string(said.get("message")),
    }
}

/// The marks in `text`, in the order they are written.
#[must_use]
pub fn marks(text: &str) -> Vec<Mark> {
    let lines = lines_of(text);
    blocks(&lines)
        .iter()
        .filter(|block| block.table == Table::Mark)
        .map(|block| mark(block, &lines))
        .collect()
}

/// The requirements in `text`, in the order they are written.
#[must_use]
pub fn requirements(text: &str) -> Vec<Requirement> {
    let lines = lines_of(text);
    blocks(&lines)
        .iter()
        .filter(|block| block.table == Table::Require)
        .map(|block| requirement(block, &lines))
        .collect()
}

// MARK: Changing

/// `text` with `change` made. The same text if the entry it is a change
/// to is not there.
#[must_use]
pub fn making(change: &Change, text: &str) -> String {
    let mut lines = lines_of(text);
    let blocks = blocks(&lines);
    let found = |table: Table, matches: &dyn Fn(&Block) -> bool| {
        blocks
            .iter()
            .find(|block| block.table == table && matches(block))
            .cloned()
    };
    match change {
        Change::AddMark(new) => add(&written_mark(new), Table::Mark, &mut lines, &blocks),
        Change::AddRequirement(new) => {
            add(
                &written_requirement(new),
                Table::Require,
                &mut lines,
                &blocks,
            );
        }
        Change::RemoveMark(gone) => {
            let Some(block) = found(Table::Mark, &|block| mark(block, &lines) == *gone) else {
                return text.to_owned();
            };
            take(block.lines, &mut lines);
        }
        Change::RemoveRequirement(gone) => {
            let Some(block) = found(Table::Require, &|block| requirement(block, &lines) == *gone)
            else {
                return text.to_owned();
            };
            take(block.lines, &mut lines);
        }
        Change::ChangeMark { was, to } => {
            let Some(block) = found(Table::Mark, &|block| mark(block, &lines) == *was) else {
                return text.to_owned();
            };
            let mut values: Vec<(&str, Option<Value>)> = Vec::new();
            if to.name != was.name {
                values.push(("name", Some(Value::String(to.name.clone()))));
            }
            if to.kind != was.kind {
                values.push(("kind", Some(Value::String(to.kind.clone()))));
            }
            if to.symbols != was.symbols {
                // A mark with a query needs no names; one without is left
                // saying it has none, which is said as a problem.
                let symbols = (!(to.symbols.is_empty() && was.has_query))
                    .then(|| Value::Array(to.symbols.iter().cloned().map(Value::String).collect()));
                values.push(("symbols", symbols));
            }
            set(&values, &block, &mut lines);
        }
        Change::ChangeRequirement { was, to } => {
            let Some(block) = found(Table::Require, &|block| requirement(block, &lines) == *was)
            else {
                return text.to_owned();
            };
            let mut values: Vec<(&str, Option<Value>)> = Vec::new();
            if to.name != was.name {
                values.push(("name", Some(Value::String(to.name.clone()))));
            }
            if to.from != was.from {
                values.push(("from", Some(Value::String(to.from.clone()))));
            }
            if to.to != was.to {
                values.push(("to", Some(Value::String(to.to.clone()))));
            }
            if to.through != was.through {
                values.push(("through", to.through.clone().map(Value::String)));
            }
            if to.message != was.message {
                values.push(("message", to.message.clone().map(Value::String)));
            }
            set(&values, &block, &mut lines);
        }
    }
    joined(&lines, text)
}

/// Writes `values` in the entry that is `block`: each over the value that
/// is there, or under the entry's last line, or, given `None`, taken out.
fn set(values: &[(&str, Option<Value>)], block: &Block, lines: &mut Vec<String>) {
    let mut body = body(block, lines);
    for (key, value) in values {
        body = toml_edit::set(key, value.as_ref(), &body);
    }
    let mut written = lines_of(&body);
    while written.last().is_some_and(|line| is_blank(line)) {
        written.pop();
    }
    lines.splice(block.lines.start + 1..block.lines.end, written);
}

/// Puts an entry under the last of its kind, or at the file's end, set off
/// by a blank line.
fn add(entry: &[String], table: Table, lines: &mut Vec<String>, blocks: &[Block]) {
    if let Some(last) = blocks.iter().rev().find(|block| block.table == table) {
        let at = last.lines.end;
        lines.splice(
            at..at,
            std::iter::once(String::new()).chain(entry.iter().cloned()),
        );
        return;
    }
    while lines.last().is_some_and(|line| is_blank(line)) {
        lines.pop();
    }
    if !lines.is_empty() {
        lines.push(String::new());
    }
    lines.extend(entry.iter().cloned());
}

fn quoted(text: &str) -> String {
    Value::String(text.to_owned()).written()
}

fn written_mark(mark: &Mark) -> Vec<String> {
    let symbols = Value::Array(mark.symbols.iter().cloned().map(Value::String).collect());
    vec![
        Table::Mark.header().to_owned(),
        format!("name = {}", quoted(&mark.name)),
        format!("kind = {}", quoted(&mark.kind)),
        format!("symbols = {}", symbols.written()),
    ]
}

fn written_requirement(requirement: &Requirement) -> Vec<String> {
    let mut lines = vec![
        Table::Require.header().to_owned(),
        format!("name = {}", quoted(&requirement.name)),
        format!("from = {}", quoted(&requirement.from)),
        format!("to = {}", quoted(&requirement.to)),
    ];
    if let Some(through) = &requirement.through {
        lines.push(format!("through = {}", quoted(through)));
    }
    if let Some(message) = &requirement.message {
        lines.push(format!("message = {}", quoted(message)));
    }
    lines
}

// MARK: What cannot be written

/// What is wrong with the marks and requirements of `text`, each in a
/// line: what the engine would refuse the whole file for, and with it
/// every rule the folder has. Nothing is said of the rest of the file.
#[must_use]
pub fn problems(text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for mark in marks(text) {
        let name = mark.name.trim_matches(' ');
        if name.is_empty() {
            problems.push("A mark has no name.".to_owned());
        } else if mark.kind.trim_matches(' ').is_empty() {
            problems.push(format!("The mark \"{name}\" does not say what it is for."));
        } else if mark.symbols.is_empty() && !mark.has_query {
            problems.push(format!(
                "The mark \"{name}\" names nothing to call: give it a name, as require_login."
            ));
        }
    }
    let mut seen: Vec<String> = Vec::new();
    for requirement in requirements(text) {
        let name = requirement.name.trim_matches(' ').to_owned();
        if name.is_empty() {
            problems.push("A requirement has no name.".to_owned());
            continue;
        }
        if seen.contains(&name) {
            problems.push(format!("Two requirements are called \"{name}\"."));
        }
        if requirement.from.is_empty() {
            problems.push(format!(
                "The requirement \"{name}\" does not say where from."
            ));
        }
        if requirement.to.is_empty() {
            problems.push(format!("The requirement \"{name}\" does not say where to."));
        }
        if requirement.through.as_deref() == Some("") {
            problems.push(format!(
                "The requirement \"{name}\" passes a mark with no name."
            ));
        }
        seen.push(name);
    }
    problems
}

/// What is wrong with `text` that is not wrong with `disk`: an entry made
/// in the window that the engine would refuse the folder's whole file for.
/// While there is any, nothing is applied.
#[must_use]
pub fn new_problems(disk: &str, text: &str) -> Vec<String> {
    let had = problems(disk);
    problems(text)
        .into_iter()
        .filter(|problem| !had.contains(problem))
        .collect()
}

// MARK: What can be chosen

/// A rule of the catalog, as `flow.catalog` gives it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct CatalogRule {
    /// Its name.
    pub name: String,
    /// What it is, in a word.
    #[serde(default)]
    pub kind: String,
}

/// A language's rules in the catalog.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct CatalogLanguage {
    /// Its sources.
    #[serde(default)]
    pub sources: Vec<CatalogRule>,
    /// Its sinks.
    #[serde(default)]
    pub sinks: Vec<CatalogRule>,
    /// Its marks.
    #[serde(default)]
    pub marks: Vec<CatalogRule>,
}

/// What is looked for in a folder (`flow.catalog`), as far as choices for a
/// requirement need it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Catalog {
    /// A language each.
    #[serde(default)]
    pub languages: Vec<CatalogLanguage>,
}

/// The kinds, then the names, a requirement's end can be chosen from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Named {
    /// The kinds there are, in the order of the alphabet.
    pub kinds: Vec<String>,
    /// The rules' names that are not a kind, the same.
    pub names: Vec<String>,
}

/// What a requirement's `from`, `to`, and `through` can be chosen from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    /// For `from`.
    pub sources: Named,
    /// For `to`.
    pub sinks: Named,
    /// For `through`.
    pub marks: Named,
}

/// The kinds the packs use, for a folder whose catalog is not at hand
/// (docs/flow.md).
const PACK_SOURCES: &[&str] = &["argv", "browser", "environment", "file", "input", "request"];
const PACK_SINKS: &[&str] = &[
    "command",
    "deserialize",
    "eval",
    "outbound",
    "path",
    "sql",
    "template",
];

/// The choices for a folder: what its catalog looks for, or the packs'
/// kinds if there is none to ask, with what `text`, the folder's own rules
/// as they would be, adds: a mark that waits for Apply can be chosen
/// already.
#[must_use]
pub fn choices(catalog: Option<&Catalog>, text: &str) -> Choices {
    let lines = lines_of(text);
    let blocks = blocks(&lines);
    let own = |table: Table| -> Vec<(String, String)> {
        blocks
            .iter()
            .filter(|block| block.table == table)
            .map(|block| {
                let mark = mark(block, &lines);
                (mark.name, mark.kind)
            })
            .collect()
    };
    let named = |rules: Vec<(String, String)>, standard: &[&str]| -> Named {
        let mut kinds: BTreeSet<String> = rules.iter().map(|(_, kind)| kind.clone()).collect();
        kinds.extend(standard.iter().map(|&kind| kind.to_owned()));
        kinds.remove("");
        let names: BTreeSet<String> = rules
            .into_iter()
            .map(|(name, _)| name)
            .filter(|name| !name.is_empty() && !kinds.contains(name))
            .collect();
        Named {
            kinds: kinds.into_iter().collect(),
            names: names.into_iter().collect(),
        }
    };
    let known = |rules: fn(&CatalogLanguage) -> &Vec<CatalogRule>| -> Vec<(String, String)> {
        catalog
            .map(|catalog| catalog.languages.as_slice())
            .unwrap_or_default()
            .iter()
            .flat_map(rules)
            .map(|rule| (rule.name.clone(), rule.kind.clone()))
            .collect()
    };
    let none = catalog.is_none();
    Choices {
        sources: named(
            [known(|language| &language.sources), own(Table::Source)].concat(),
            if none { PACK_SOURCES } else { &[] },
        ),
        sinks: named(
            [known(|language| &language.sinks), own(Table::Sink)].concat(),
            if none { PACK_SINKS } else { &[] },
        ),
        marks: named(
            [known(|language| &language.marks), own(Table::Mark)].concat(),
            &[],
        ),
    }
}

/// `base`, or `base` with the first number after it that makes it a name
/// none of `names` is.
#[must_use]
pub fn new_name(base: &str, names: &[String]) -> String {
    if !names.iter().any(|name| name == base) {
        return base.to_owned();
    }
    let mut number = 2;
    while names.iter().any(|name| *name == format!("{base} {number}")) {
        number += 1;
    }
    format!("{base} {number}")
}

// MARK: How the rules stand

/// What the Settings window says of how a folder's rules stand: how many
/// are broken as a check last found them, or why that is not known.
/// `requires` is whether the folder's file requires anything; `waiting`
/// whether rules have been changed in the window and not applied, which no
/// check has seen.
#[must_use]
pub fn standing(progress: Option<&Progress>, requires: bool, waiting: bool) -> String {
    if !requires {
        return if waiting {
            "Nothing is required yet: what is here waits for Apply.".to_owned()
        } else {
            "This folder requires nothing yet.".to_owned()
        };
    }
    let Some(progress) = progress else {
        return "Not checked yet: the rules are checked in a window with this folder in front."
            .to_owned();
    };
    let broken: Vec<u64> = progress
        .requirements
        .iter()
        .map(|requirement| requirement.broken)
        .filter(|&broken| broken > 0)
        .collect();
    let paths: u64 = broken.iter().sum();
    let all = progress.requirements.len();
    let mut said = if broken.is_empty() {
        if all == 1 {
            "The 1 rule holds: no path breaks it.".to_owned()
        } else {
            format!("All {all} rules hold: no path breaks one.")
        }
    } else {
        format!(
            "{} of {all} {} broken, by {paths} {}.",
            broken.len(),
            if all == 1 { "rule is" } else { "rules are" },
            if paths == 1 { "path" } else { "paths" }
        )
    };
    if waiting {
        said.push_str(" Counted before the changes that wait for Apply.");
    }
    said
}

/// What the Settings window says beside one requirement: how many paths
/// break it as it was last checked, or nothing if no check knows it by
/// that name.
#[must_use]
pub fn standing_of(name: &str, progress: Option<&Progress>) -> String {
    let Some(found) = progress.and_then(|progress| {
        progress
            .requirements
            .iter()
            .find(|requirement| requirement.name == name)
    }) else {
        return String::new();
    };
    match found.broken {
        0 => "holds".to_owned(),
        1 => "1 path breaks it".to_owned(),
        many => format!("{many} paths break it"),
    }
}

// MARK: Waiting for Apply

/// A change waiting for a folder's rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    /// The folder whose `.drift/flow.toml` it is to.
    pub folder: PathBuf,
    /// The change.
    pub change: Change,
}

/// The changes to folders' rules made in the Settings window and not yet
/// applied, in the order they were made. Apply makes them to each file as
/// it is at that moment, so what was written there by hand stays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    /// In the order they were made.
    pub changes: Vec<Waiting>,
}

impl Draft {
    /// Whether nothing has been changed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// Forgets every change.
    pub fn discard(&mut self) {
        self.changes.clear();
    }

    /// Makes `change` to the rules of `folder`. A change to the entry the
    /// change before it left is one change with it: an entry typed in a
    /// letter at a time is added once, as it ended up, and one added and
    /// taken out again was never there.
    pub fn make(&mut self, change: Change, folder: &Path) {
        let joined: Option<Option<Change>> = match self.changes.last() {
            Some(last) if last.folder == folder => match (&last.change, &change) {
                (Change::AddMark(added), Change::ChangeMark { was, to }) if added == was => {
                    Some(Some(Change::AddMark(to.clone())))
                }
                (Change::AddMark(added), Change::RemoveMark(gone)) if added == gone => Some(None),
                (
                    Change::ChangeMark {
                        was: first,
                        to: between,
                    },
                    Change::ChangeMark { was, to },
                ) if between == was => Some(Some(Change::ChangeMark {
                    was: first.clone(),
                    to: to.clone(),
                })),
                (
                    Change::ChangeMark {
                        was: first,
                        to: between,
                    },
                    Change::RemoveMark(gone),
                ) if between == gone => Some(Some(Change::RemoveMark(first.clone()))),
                (Change::AddRequirement(added), Change::ChangeRequirement { was, to })
                    if added == was =>
                {
                    Some(Some(Change::AddRequirement(to.clone())))
                }
                (Change::AddRequirement(added), Change::RemoveRequirement(gone))
                    if added == gone =>
                {
                    Some(None)
                }
                (
                    Change::ChangeRequirement {
                        was: first,
                        to: between,
                    },
                    Change::ChangeRequirement { was, to },
                ) if between == was => Some(Some(Change::ChangeRequirement {
                    was: first.clone(),
                    to: to.clone(),
                })),
                (
                    Change::ChangeRequirement {
                        was: first,
                        to: between,
                    },
                    Change::RemoveRequirement(gone),
                ) if between == gone => Some(Some(Change::RemoveRequirement(first.clone()))),
                _ => None,
            },
            _ => None,
        };
        let change = match joined {
            Some(joined) => {
                self.changes.pop();
                joined
            }
            None => Some(change),
        };
        if let Some(change) = change.filter(|change| !change.changes_nothing()) {
            self.changes.push(Waiting {
                folder: folder.to_owned(),
                change,
            });
        }
    }

    /// Whether a change waits for `folder`.
    #[must_use]
    pub fn has(&self, folder: &Path) -> bool {
        self.changes.iter().any(|waiting| waiting.folder == folder)
    }

    /// The folders with a change waiting.
    #[must_use]
    pub fn folders(&self) -> Vec<PathBuf> {
        let mut folders: Vec<PathBuf> = Vec::new();
        for waiting in &self.changes {
            if !folders.contains(&waiting.folder) {
                folders.push(waiting.folder.clone());
            }
        }
        folders
    }

    /// `disk`, the text of `folder`'s rules as it is now, with the changes
    /// made.
    #[must_use]
    pub fn text_of(&self, folder: &Path, disk: &str) -> String {
        self.changes
            .iter()
            .filter(|waiting| waiting.folder == folder)
            .fold(disk.to_owned(), |text, waiting| {
                making(&waiting.change, &text)
            })
    }
}

/// The text of `folder`'s rules; nothing if it has no such file.
#[must_use]
pub fn read(folder: &Path) -> String {
    std::fs::read_to_string(folder.join(FILE)).unwrap_or_default()
}

/// Writes `text` as `folder`'s rules, whole and at once (a file beside it,
/// then renamed over it), making `.drift` if there is none.
///
/// # Errors
/// When the folder cannot be made or the file cannot be written.
pub fn write(folder: &Path, text: &str) -> std::io::Result<()> {
    let path = folder.join(FILE);
    let parent = path.parent().unwrap_or(folder);
    std::fs::create_dir_all(parent)?;
    let temporary = parent.join(".flow.toml.new");
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, &path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arch;

    const RULES: &str = r#"# Our rules.
disable = ["Template rendering"]

[[sink]]
name = "Our own shell"
kind = "command"
symbols = ["run_shell"]

# Who is asking.
[[mark]]
name = "Login check"   # the decorator too
kind = "auth"
symbols = ["require_login", "*.require_login"]

[[mark]]
name = "Guarded"
kind = "auth"
language = "python"
query = """
(decorated_definition
  (decorator (identifier) @d (#eq? @d "login_required"))) @mark
"""

# What we hold to.
[[require]]
name = "Handlers check the login before the database"
from = "request"      # sources
to = "sql"
through = "auth"
message = "call require_login first"

[[require]]
name = "Nothing reaches eval"
from = "*"
to = "eval"
"#;

    fn login() -> Mark {
        Mark::new("Login check", "auth", &["require_login", "*.require_login"])
    }

    fn guarded() -> Mark {
        Mark {
            has_query: true,
            ..Mark::new("Guarded", "auth", &[])
        }
    }

    fn handlers() -> Requirement {
        Requirement {
            through: Some("auth".into()),
            message: Some("call require_login first".into()),
            ..Requirement::new(
                "Handlers check the login before the database",
                "request",
                "sql",
            )
        }
    }

    fn eval() -> Requirement {
        Requirement::new("Nothing reaches eval", "*", "eval")
    }

    // Reading

    #[test]
    fn the_marks_and_requirements_are_read_in_order_a_querys_brackets_and_all() {
        assert_eq!(marks(RULES), vec![login(), guarded()]);
        assert_eq!(requirements(RULES), vec![handlers(), eval()]);
        assert_eq!(marks(""), vec![]);
        assert_eq!(requirements("tests = true\n"), vec![]);
    }

    #[test]
    fn a_requirement_with_no_through_lets_no_path_go() {
        assert_eq!(requirements(RULES)[1].through, None);
        assert_eq!(requirements(RULES)[1].message, None);
    }

    // Changing

    #[test]
    fn changing_a_requirement_writes_over_only_the_values_that_changed() {
        let mut to = handlers();
        to.to = "command".into();
        to.through = Some("Login check".into());
        let after = making(
            &Change::ChangeRequirement {
                was: handlers(),
                to,
            },
            RULES,
        );
        let expected = RULES
            .replace("to = \"sql\"", "to = \"command\"")
            .replace("through = \"auth\"", "through = \"Login check\"");
        assert_eq!(after, expected);
        assert!(after.contains("from = \"request\"      # sources"));
    }

    #[test]
    fn taking_through_or_the_message_off_takes_the_line_and_giving_one_adds_one() {
        let mut to = handlers();
        to.through = None;
        to.message = None;
        let without = making(
            &Change::ChangeRequirement {
                was: handlers(),
                to: to.clone(),
            },
            RULES,
        );
        assert_eq!(
            without,
            RULES
                .replace("through = \"auth\"\n", "")
                .replace("message = \"call require_login first\"\n", "")
        );
        assert_eq!(requirements(&without)[0], to);

        let mut passing = eval();
        passing.through = Some("auth".into());
        let with = making(
            &Change::ChangeRequirement {
                was: eval(),
                to: passing,
            },
            RULES,
        );
        assert_eq!(
            with,
            RULES.replace("to = \"eval\"\n", "to = \"eval\"\nthrough = \"auth\"\n")
        );
    }

    #[test]
    fn changing_a_mark_leaves_its_comment_and_never_touches_a_query() {
        let mut to = login();
        to.name = "Login".into();
        to.symbols = vec!["require_login".into()];
        let after = making(&Change::ChangeMark { was: login(), to }, RULES);
        assert_eq!(
            after,
            RULES
                .replace(
                    "name = \"Login check\"   # the decorator too",
                    "name = \"Login\"   # the decorator too"
                )
                .replace(
                    "symbols = [\"require_login\", \"*.require_login\"]",
                    "symbols = [\"require_login\"]"
                )
        );

        let mut named = guarded();
        named.symbols = vec!["guard".into()];
        let both = making(
            &Change::ChangeMark {
                was: guarded(),
                to: named.clone(),
            },
            RULES,
        );
        assert!(both.contains(
            "(decorator (identifier) @d (#eq? @d \"login_required\"))) @mark\n\"\"\"\nsymbols = [\"guard\"]\n"
        ));
        assert_eq!(marks(&both)[1], named);
        // And taking its names away again leaves the query alone.
        assert_eq!(
            making(
                &Change::ChangeMark {
                    was: named,
                    to: guarded()
                },
                &both
            ),
            RULES
        );
    }

    #[test]
    fn a_change_to_an_entry_the_file_does_not_have_changes_nothing() {
        let other = Requirement::new("Not here", "*", "*");
        assert_eq!(
            making(
                &Change::ChangeRequirement {
                    was: other.clone(),
                    to: eval()
                },
                RULES
            ),
            RULES
        );
        assert_eq!(making(&Change::RemoveRequirement(other), RULES), RULES);
        assert_eq!(
            making(&Change::RemoveMark(Mark::new("No", "x", &[])), RULES),
            RULES
        );
    }

    // Adding and taking out

    #[test]
    fn an_entry_is_added_under_the_last_of_its_kind_set_off_by_a_blank_line() {
        let escape = Mark::new("Escaped", "sanitize", &["escape"]);
        let marked = making(&Change::AddMark(escape.clone()), RULES);
        assert!(marked.contains(
            "\"\"\"\n\n[[mark]]\nname = \"Escaped\"\nkind = \"sanitize\"\nsymbols = [\"escape\"]\n\n# What we hold to.\n[[require]]"
        ));
        assert_eq!(marks(&marked), vec![login(), guarded(), escape]);

        let shell = Requirement {
            through: Some("sanitize".into()),
            ..Requirement::new("Shell is escaped", "request", "command")
        };
        let required = making(&Change::AddRequirement(shell.clone()), RULES);
        assert_eq!(
            required,
            format!(
                "{RULES}\n[[require]]\nname = \"Shell is escaped\"\nfrom = \"request\"\nto = \"command\"\nthrough = \"sanitize\"\n"
            )
        );
        assert_eq!(requirements(&required), vec![handlers(), eval(), shell]);
    }

    #[test]
    fn the_first_entry_goes_at_the_end_and_makes_a_file_of_none() {
        let mark = Mark::new("Login check", "auth", &["require_login"]);
        let made = making(&Change::AddMark(mark), "");
        assert_eq!(
            made,
            "[[mark]]\nname = \"Login check\"\nkind = \"auth\"\nsymbols = [\"require_login\"]\n"
        );
        let after = making(
            &Change::AddRequirement(eval()),
            &format!("tests = true\n\n{made}"),
        );
        assert_eq!(
            after,
            format!(
                "tests = true\n\n{made}\n[[require]]\nname = \"Nothing reaches eval\"\nfrom = \"*\"\nto = \"eval\"\n"
            )
        );
    }

    #[test]
    fn taking_an_entry_out_takes_the_blank_line_and_leaves_the_next_ones_comment() {
        let after = making(&Change::RemoveMark(guarded()), RULES);
        assert_eq!(marks(&after), vec![login()]);
        assert!(after.contains(
            "symbols = [\"require_login\", \"*.require_login\"]\n\n# What we hold to.\n[[require]]"
        ));
        let last = making(&Change::RemoveRequirement(eval()), RULES);
        assert!(last.ends_with("message = \"call require_login first\"\n"));
        assert_eq!(requirements(&last), vec![handlers()]);
    }

    #[test]
    fn a_name_with_a_quote_in_it_reads_back_the_same() {
        let odd = Requirement {
            message: Some("do\tnot".into()),
            ..Requirement::new("No \"eval\" \\ ever", "*", "eval")
        };
        let after = making(&Change::AddRequirement(odd.clone()), "");
        assert_eq!(requirements(&after), vec![odd]);
    }

    #[test]
    fn a_file_with_windows_line_endings_keeps_them() {
        let windows = RULES.replace('\n', "\r\n");
        let mut to = eval();
        to.to = "command".into();
        let after = making(&Change::ChangeRequirement { was: eval(), to }, &windows);
        assert_eq!(after, windows.replace("to = \"eval\"", "to = \"command\""));
    }

    // What cannot be written

    #[test]
    fn what_the_engine_would_refuse_the_file_for_is_said() {
        assert_eq!(problems(RULES), Vec::<String>::new());
        let said = |change: Change| problems(&making(&change, RULES));
        assert_eq!(
            said(Change::AddMark(Mark::new("New mark", "auth", &[]))),
            vec![
                "The mark \"New mark\" names nothing to call: give it a name, as require_login."
                    .to_owned()
            ]
        );
        assert_eq!(
            said(Change::AddMark(Mark::new(" ", "auth", &["a"]))),
            vec!["A mark has no name.".to_owned()]
        );
        assert_eq!(
            said(Change::AddMark(Mark::new("M", "", &["a"]))),
            vec!["The mark \"M\" does not say what it is for.".to_owned()]
        );
        assert_eq!(
            said(Change::AddRequirement(Requirement::new("", "*", "*"))),
            vec!["A requirement has no name.".to_owned()]
        );
        assert_eq!(
            said(Change::AddRequirement(eval())),
            vec!["Two requirements are called \"Nothing reaches eval\".".to_owned()]
        );
        assert_eq!(
            said(Change::AddRequirement(Requirement::new("R", "", ""))),
            vec![
                "The requirement \"R\" does not say where from.".to_owned(),
                "The requirement \"R\" does not say where to.".to_owned()
            ]
        );
        let bad = making(&Change::AddMark(Mark::new("New mark", "auth", &[])), RULES);
        assert_eq!(new_problems(&bad, &bad), Vec::<String>::new());
        assert_eq!(new_problems(RULES, &bad).len(), 1);
    }

    // What can be chosen

    fn named(kinds: &[&str], names: &[&str]) -> Named {
        Named {
            kinds: kinds.iter().map(|&k| k.to_owned()).collect(),
            names: names.iter().map(|&n| n.to_owned()).collect(),
        }
    }

    #[test]
    fn with_no_catalog_the_choices_are_the_packs_kinds_and_the_folders_own() {
        let choices = choices(None, RULES);
        assert_eq!(
            choices.sources,
            named(
                &["argv", "browser", "environment", "file", "input", "request"],
                &[]
            )
        );
        assert_eq!(
            choices.sinks.kinds,
            named(
                &[
                    "command",
                    "deserialize",
                    "eval",
                    "outbound",
                    "path",
                    "sql",
                    "template"
                ],
                &[]
            )
            .kinds
        );
        assert_eq!(choices.sinks.names, vec!["Our own shell".to_owned()]);
        assert_eq!(choices.marks, named(&["auth"], &["Guarded", "Login check"]));
    }

    #[test]
    fn with_a_catalog_the_choices_are_its_and_a_waiting_mark_is_one_already() {
        let json = r#"{"languages": [
          {"pack": "python", "family": "python",
           "sources": [{"name": "Flask request data", "kind": "request", "framework": "flask"}, {"name": "queue", "kind": "queue"}],
           "sinks": [{"name": "SQL execution", "kind": "sql"}],
           "marks": [{"name": "Login check", "kind": "auth"}]},
          {"pack": "go", "family": "go",
           "sources": [{"name": "HTTP request", "kind": "request"}],
           "sinks": [{"name": "SQL execution", "kind": "sql"}, {"name": "exec", "kind": "command"}]}
        ], "problems": []}"#;
        let catalog: Catalog = serde_json::from_str(json).expect("a catalog");
        let waiting = making(
            &Change::AddMark(Mark::new("Escaped", "sanitize", &["escape"])),
            "",
        );
        let choices = choices(Some(&catalog), &waiting);
        assert_eq!(
            choices.sources,
            named(
                &["queue", "request"],
                &["Flask request data", "HTTP request"]
            )
        );
        assert_eq!(
            choices.sinks,
            named(&["command", "sql"], &["SQL execution", "exec"])
        );
        assert_eq!(
            choices.marks,
            named(&["auth", "sanitize"], &["Escaped", "Login check"])
        );
    }

    #[test]
    fn a_new_entrys_name_is_one_no_other_has() {
        assert_eq!(new_name("New rule", &[]), "New rule");
        assert_eq!(
            new_name("New rule", &["New rule".into(), "New rule 2".into()]),
            "New rule 3"
        );
    }

    // How the rules stand

    fn progress(broken: &[u64]) -> Progress {
        Progress {
            done: true,
            requirements: broken
                .iter()
                .enumerate()
                .map(|(index, &broken)| arch::Requirement {
                    name: format!("R{index}"),
                    from: "*".into(),
                    to: "*".into(),
                    through: None,
                    broken,
                })
                .collect(),
            ..Progress::default()
        }
    }

    #[test]
    fn how_many_rules_are_broken_and_by_how_many_paths_or_that_all_hold() {
        let said = |broken: &[u64]| standing(Some(&progress(broken)), true, false);
        assert_eq!(said(&[2, 0, 3]), "2 of 3 rules are broken, by 5 paths.");
        assert_eq!(said(&[1]), "1 of 1 rule is broken, by 1 path.");
        assert_eq!(said(&[0, 0]), "All 2 rules hold: no path breaks one.");
        assert_eq!(said(&[0]), "The 1 rule holds: no path breaks it.");
    }

    #[test]
    fn a_count_before_what_waits_says_so_and_so_does_a_folder_not_checked() {
        assert_eq!(
            standing(Some(&progress(&[1, 0])), true, true),
            "1 of 2 rules are broken, by 1 path. Counted before the changes that wait for Apply."
        );
        assert_eq!(
            standing(None, true, false),
            "Not checked yet: the rules are checked in a window with this folder in front."
        );
        assert_eq!(
            standing(None, false, false),
            "This folder requires nothing yet."
        );
        assert_eq!(
            standing(None, false, true),
            "Nothing is required yet: what is here waits for Apply."
        );
    }

    #[test]
    fn beside_a_requirement_how_many_paths_break_it() {
        let found = progress(&[0, 1, 4]);
        assert_eq!(standing_of("R0", Some(&found)), "holds");
        assert_eq!(standing_of("R1", Some(&found)), "1 path breaks it");
        assert_eq!(standing_of("R2", Some(&found)), "4 paths break it");
        assert_eq!(standing_of("New rule", Some(&found)), "");
        assert_eq!(standing_of("R0", None), "");
    }

    // Waiting for Apply

    fn checked() -> Requirement {
        Requirement {
            through: Some("auth".into()),
            ..Requirement::new("Logins are checked", "request", "sql")
        }
    }

    #[test]
    fn a_change_is_made_to_the_file_as_it_is_at_apply() {
        let folder = Path::new("/code/app");
        let login = Mark::new("Login check", "auth", &["require_login"]);
        let opened = making(
            &Change::AddRequirement(checked()),
            &making(&Change::AddMark(login), ""),
        );
        let mut draft = Draft::default();
        let mut to = checked();
        to.to = "command".into();
        draft.make(Change::ChangeRequirement { was: checked(), to }, folder);
        // Meanwhile, by hand: a comment, and another requirement above.
        let by_hand = format!(
            "# ours\n[[require]]\nname = \"No eval\"\nfrom = \"*\"\nto = \"eval\"\n\n{opened}"
        );
        assert_eq!(
            draft.text_of(folder, &by_hand),
            by_hand.replace("to = \"sql\"", "to = \"command\"")
        );
        // And one that took the requirement out leaves nothing to change.
        let without = making(&Change::RemoveRequirement(checked()), &by_hand);
        assert_eq!(draft.text_of(folder, &without), without);
    }

    #[test]
    fn changes_to_one_entry_are_one_change() {
        let folder = Path::new("/code/app");
        let login = Mark::new("Login check", "auth", &["require_login"]);
        let mut draft = Draft::default();
        let new = Mark::new("New mark", "auth", &[]);
        let mut named = new.clone();
        named.name = "Login check".into();
        draft.make(Change::AddMark(new.clone()), folder);
        draft.make(
            Change::ChangeMark {
                was: new,
                to: named.clone(),
            },
            folder,
        );
        draft.make(
            Change::ChangeMark {
                was: named.clone(),
                to: login.clone(),
            },
            folder,
        );
        let changes: Vec<Change> = draft.changes.iter().map(|w| w.change.clone()).collect();
        assert_eq!(changes, vec![Change::AddMark(login.clone())]);
        // Added and taken out again: it was never there.
        draft.make(Change::RemoveMark(login.clone()), folder);
        assert!(draft.is_empty());

        let mut to = checked();
        to.through = None;
        draft.make(
            Change::ChangeRequirement {
                was: checked(),
                to: to.clone(),
            },
            folder,
        );
        draft.make(
            Change::ChangeRequirement {
                was: to.clone(),
                to: checked(),
            },
            folder,
        );
        assert!(draft.is_empty(), "changed and changed back");
        draft.make(
            Change::ChangeRequirement {
                was: checked(),
                to: to.clone(),
            },
            folder,
        );
        draft.make(Change::RemoveRequirement(to), folder);
        let changes: Vec<Change> = draft.changes.iter().map(|w| w.change.clone()).collect();
        assert_eq!(changes, vec![Change::RemoveRequirement(checked())]);
        // A change in another folder's file is its own.
        draft.make(Change::AddMark(login.clone()), Path::new("/code/lib"));
        draft.make(
            Change::ChangeMark {
                was: login,
                to: named,
            },
            folder,
        );
        assert_eq!(draft.changes.len(), 3);
        assert_eq!(draft.folders().len(), 2);
    }

    #[test]
    fn written_and_read_back() {
        let folder = std::env::temp_dir().join(format!("drift-arch-edit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(read(&folder), "");
        let text = making(&Change::AddRequirement(checked()), "");
        write(&folder, &text).expect("written");
        assert_eq!(read(&folder), text);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
