//! Assertions: what a folder says must stay true of it, as the Flow
//! Console's Assertions section shows and changes it (docs/assertions.md,
//! "In the editor"; docs/flow.md, "The Flow Console").
//!
//! An assertion is a `[[require]]` of the folder's `.drift/flow.toml`, of
//! one of four kinds: paths pass a mark, every write goes through one,
//! calls are made only here, or there is no path. This is the part that is
//! not drawing: each kind as a sentence, the form that writes one and what
//! is wrong with it before the engine is asked, how each stands (broken,
//! not sure, accepted), the census a folder is adopted from and what
//! choosing a way would write, the breaks that were accepted, and how the
//! gate and the seal stand, in words.
//!
//! The answers read here are the engine's (`flow.config`, `arch.poll`,
//! `flow.census_poll`, `flow.census_propose`: docs/commands.md) and the
//! gate's (`drift gate status --json`, `drift gate seal --status --json`:
//! docs/gate.md). Nothing here words a path as a finding that data
//! arrives, and nothing blocks on what drift is not sure of.

#![allow(
    missing_docs,
    reason = "the fields are the engine's and the commit check's answers, described in docs/commands.md and docs/gate.md"
)]

use serde::Deserialize;
use serde_json::{Value, json};

use crate::arch;
use crate::flow::Place;
use crate::flow_console::{Config, Requirement};
use crate::outline::{self, Spot, Symbol};

/// The dot between the parts of a line.
const DOT: &str = "  \u{b7}  ";

fn count(n: u64, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

// MARK: Kinds and sentences

/// What an assertion is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Every path from some sources to some sinks passes a mark.
    Through,
    /// Every call of a sink is handed what passed a mark (no `from`).
    EveryWrite,
    /// The calls of a mark are made only in the places listed.
    OnlyHere,
    /// There is no path from some sources to some sinks.
    NoPath,
}

impl Kind {
    /// Every kind, in the order the chooser lists them.
    pub const ALL: [Kind; 4] = [
        Kind::Through,
        Kind::EveryWrite,
        Kind::OnlyHere,
        Kind::NoPath,
    ];

    /// What the chooser calls it.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Kind::Through => "Must pass through",
            Kind::EveryWrite => "Every write passes through",
            Kind::OnlyHere => "Only allowed here",
            Kind::NoPath => "Must never reach",
        }
    }

    /// What it holds, on a line under the chooser.
    #[must_use]
    pub fn about(self) -> &'static str {
        match self {
            Kind::Through => {
                "Every path, by calls, from these sources to these sinks passes the mark on the way."
            }
            Kind::EveryWrite => {
                "Every call of these sinks, whatever reaches it, is handed what the mark made."
            }
            Kind::OnlyHere => {
                "Calls of this are made only in the places listed. A call anywhere else violates it, the moment it is written."
            }
            Kind::NoPath => "No path, by calls, leads from these sources to these sinks.",
        }
    }

    /// The kind of a requirement that says these.
    #[must_use]
    pub fn of(from: &str, through: Option<&str>, calls: Option<&str>) -> Kind {
        if calls.is_some() {
            Kind::OnlyHere
        } else if from.trim().is_empty() {
            Kind::EveryWrite
        } else if through.is_some_and(|through| !through.trim().is_empty()) {
            Kind::Through
        } else {
            Kind::NoPath
        }
    }
}

/// The families the packs ship, as the engine's census calls them: the
/// kind of their marks, and what a person calls it.
pub const FAMILIES: [(&str, &str); 9] = [
    ("cipher", "Encryption"),
    ("password-hash", "Password hashing"),
    ("hash", "Hashing"),
    ("token", "Tokens"),
    ("random", "Randomness"),
    ("sql-connect", "Database connections"),
    ("http-client", "HTTP clients"),
    ("subprocess", "Subprocesses"),
    ("deserialize", "Unsafe loading"),
];

/// The kind of the mark that choosing a sanctioned way writes: the
/// answer, not a family.
pub const SANCTIONED: &str = "sanctioned";

/// What a person calls the family `kind`, if the packs ship it.
#[must_use]
pub fn family_title(kind: &str) -> Option<&'static str> {
    FAMILIES
        .iter()
        .find(|(known, _)| *known == kind)
        .map(|(_, title)| *title)
}

fn named(word: &str, any: &str) -> String {
    match word.trim() {
        "*" => any.to_owned(),
        "" => "nothing named".to_owned(),
        word => word.to_owned(),
    }
}

/// A requirement as a sentence, whatever kind it is:
///
/// - "Paths from request to sql pass auth"
/// - "Paths from request to sql pass auth, by value: what reaches sql
///   came out of it"
/// - "Every call of datastore is handed what encrypt made" (by value;
///   by call, "what passed encrypt"; with no mark, "only what is written
///   out")
/// - "No path from request to eval"
/// - "Calls of cipher are made only in app/security/crypto.py::seal"
#[must_use]
pub fn sentence(
    from: &str,
    to: &str,
    through: Option<&str>,
    by_value: bool,
    calls: Option<&str>,
    only_in: &[String],
) -> String {
    let through = through.map(str::trim).filter(|through| !through.is_empty());
    let sink = named(to, "any sink");
    match Kind::of(from, through, calls) {
        Kind::OnlyHere => {
            let places = if only_in.is_empty() {
                "no place named".to_owned()
            } else {
                only_in.join(", ")
            };
            format!(
                "Calls of {} are made only in {places}",
                named(calls.unwrap_or_default(), "any mark")
            )
        }
        Kind::EveryWrite => match through {
            None => format!("Every call of {sink} is handed only what is written out"),
            Some(through) if by_value => format!(
                "Every call of {sink} is handed what {} made",
                named(through, "any mark")
            ),
            Some(through) => format!(
                "Every call of {sink} is handed what passed {}",
                named(through, "any mark")
            ),
        },
        Kind::NoPath => format!("No path from {} to {sink}", named(from, "any source")),
        Kind::Through => {
            let said = format!(
                "Paths from {} to {sink} pass {}",
                named(from, "any source"),
                named(through.unwrap_or_default(), "any mark")
            );
            if by_value {
                format!("{said}, by value: what reaches {sink} came out of it")
            } else {
                said
            }
        }
    }
}

// MARK: How an assertion stands

/// How one assertion stands after the last check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    /// Breaks drift is sure of that nobody accepted.
    pub broken: u64,
    /// What drift could not tell of. These never block.
    pub unsure: u64,
    /// Breaks the folder's `.drift/accepted.toml` accepts.
    pub accepted: u64,
    /// Whether the folder has been checked at all.
    pub checked: bool,
    /// What it names that nothing is: it could never be broken.
    pub unknown: Vec<String>,
}

impl Standing {
    /// What the row says after the sentence: "2 broken  ·  1 not sure  ·
    /// 3 accepted", "Holds", "Not checked yet".
    #[must_use]
    pub fn said(&self) -> String {
        if !self.unknown.is_empty() {
            return format!("It can never be violated: {}", self.unknown.join("; "));
        }
        if !self.checked {
            return "Not checked yet".to_owned();
        }
        let mut parts = vec![if self.broken == 0 {
            "Holds".to_owned()
        } else {
            format!("{} violated", self.broken)
        }];
        if self.unsure > 0 {
            parts.push(format!("{} not sure", self.unsure));
        }
        if self.accepted > 0 {
            parts.push(format!("{} allowed", self.accepted));
        }
        parts.join(DOT)
    }

    /// Whether the row is marked as holding: checked, and nothing sure
    /// breaks it.
    #[must_use]
    pub fn holds(&self) -> bool {
        self.checked && self.broken == 0
    }
}

/// How the requirement `requirement` stands, by the last check.
#[must_use]
pub fn standing(requirement: &Requirement, checked: Option<&arch::Progress>) -> Standing {
    let found = checked.and_then(|progress| {
        progress
            .requirements
            .iter()
            .find(|found| found.name == requirement.name)
    });
    Standing {
        broken: found.map_or(0, |found| found.broken),
        unsure: found.map_or(0, |found| found.uncertain),
        accepted: found.map_or(0, |found| found.accepted),
        checked: checked.is_some(),
        unknown: requirement.unknown.clone(),
    }
}

/// How a break stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BreakState {
    /// drift is sure of it and nobody accepted it: the gate blocks it.
    Broken,
    /// drift could not tell: said, and never blocks.
    NotSure,
    /// The folder's `.drift/accepted.toml` accepts it.
    Accepted,
}

/// One break of an assertion, as its row lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct BreakRow {
    /// What is said at the place, without the assertion's name twice.
    pub title: String,
    /// Where, and how it stands if not plainly broken.
    pub detail: String,
    pub file: String,
    pub at: Place,
    pub fingerprint: Option<String>,
    pub state: BreakState,
    /// What `flow.accept` takes for it, when it can be accepted: a break
    /// drift is sure of, with a fingerprint, that is not accepted yet.
    pub accept: Option<Value>,
}

fn where_of(file: &str, at: Place) -> String {
    format!("{file}:{}", at.line + 1)
}

/// What a break says, without its requirement's name in front.
fn said_of(broken: &arch::Broken) -> String {
    let prefix = format!("{}: ", broken.requirement);
    broken
        .said
        .strip_prefix(&prefix)
        .unwrap_or(&broken.said)
        .to_owned()
}

/// The breaks of the assertion `name` in the last check: the broken
/// first, then what drift is not sure of, then the accepted.
#[must_use]
pub fn break_rows(checked: Option<&arch::Progress>, name: &str) -> Vec<BreakRow> {
    let mut rows: Vec<BreakRow> = checked
        .map(|progress| {
            progress
                .broken
                .iter()
                .filter(|broken| broken.requirement == name)
                .map(|broken| {
                    let state = if broken.accepted {
                        BreakState::Accepted
                    } else if broken.uncertain {
                        BreakState::NotSure
                    } else {
                        BreakState::Broken
                    };
                    let place = where_of(&broken.file, broken.at);
                    let fingerprint = broken.fingerprint();
                    // An Only Here break names what is called there, where
                    // the assertion's own message stands in its title.
                    let title = said_of(broken);
                    let called = broken
                        .shown
                        .as_deref()
                        .filter(|shown| !shown.is_empty())
                        .or(broken.callee.as_deref());
                    let shown = match called {
                        Some(callee) if !callee.is_empty() && !title.contains(callee) => {
                            format!("{place}{DOT}calls {callee}")
                        }
                        _ => place.clone(),
                    };
                    BreakRow {
                        title,
                        detail: match state {
                            BreakState::Broken => shown,
                            BreakState::NotSure => {
                                format!("{shown}{DOT}not sure: it does not block")
                            }
                            BreakState::Accepted => format!("{shown}{DOT}allowed"),
                        },
                        file: broken.file.clone(),
                        at: broken.at,
                        accept: fingerprint
                            .as_ref()
                            .filter(|_| state == BreakState::Broken)
                            .map(|fingerprint| {
                                json!({
                                    "fingerprint": fingerprint,
                                    "requirement": broken.requirement,
                                    "where": place,
                                })
                            }),
                        fingerprint,
                        state,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    rows.sort_by_key(|row| row.state);
    rows
}

/// What the side of the console says beside Assertions: how many there
/// are, and how many breaks drift is sure of.
#[must_use]
pub fn side_count(config: &Config, checked: Option<&arch::Progress>) -> String {
    let broken: u64 = checked.map_or(0, |progress| {
        progress.requirements.iter().map(|found| found.broken).sum()
    });
    if broken > 0 {
        format!("{} \u{b7} {broken} violated", config.requirements.len())
    } else {
        config.requirements.len().to_string()
    }
}

// MARK: The form

/// One thing a field of the form can name, and what the chooser calls it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// What is written: `*`, a kind, or a rule's name.
    pub value: String,
    /// What a person reads: "Any source", "Encryption (cipher)".
    pub title: String,
}

fn choice(value: &str, title: String) -> Choice {
    Choice {
        value: value.to_owned(),
        title,
    }
}

/// What a field of the form may name, from the folder's catalog. `what`
/// is `source`, `sink`, `mark` (a mark to pass), or `calls` (the marks an
/// Only Here is about): `*`, then every kind, the packs' families under
/// their plain titles, then every rule's name. A value the form holds
/// that is none of them comes last, said as not known.
#[must_use]
pub fn choices(config: &Config, what: &str, current: &str) -> Vec<Choice> {
    let of = if what == "calls" { "mark" } else { what };
    let any = match what {
        "source" => "Any source",
        "sink" => "Any sink",
        _ => "Any mark",
    };
    let mut choices = vec![choice("*", any.to_owned())];
    for word in config.words(of).into_iter().skip(1) {
        // The sanctioned way is the answer to an Only Here, not what
        // one is about.
        if what == "calls" && word == SANCTIONED {
            continue;
        }
        let title = match family_title(&word).filter(|_| of == "mark") {
            Some(title) => format!("{title} ({word})"),
            None => word.clone(),
        };
        choices.push(choice(&word, title));
    }
    if !current.is_empty() && !choices.iter().any(|choice| choice.value == current) {
        choices.push(choice(current, format!("{current} (not known)")));
    }
    choices
}

/// An assertion being written in the console's form, kept as it is typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub kind: Kind,
    pub name: String,
    pub from: String,
    pub to: String,
    pub through: String,
    /// Whether the mark is passed only by what it made. On for an
    /// assertion made here.
    pub by_value: bool,
    pub calls: String,
    pub only_in: Vec<String>,
    pub message: String,
}

impl Default for Draft {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether `place`, one of an Only Here's places, names somewhere: a glob
/// of files, or a glob and a function after `::`. As the engine reads
/// one.
#[must_use]
pub fn place_is_right(place: &str) -> bool {
    match place.split_once("::") {
        None => !place.trim().is_empty(),
        Some((file, function)) => {
            !file.trim().is_empty()
                && !function.trim().is_empty()
                && function
                    .replace("::", ".")
                    .split('.')
                    .all(|part| !part.trim().is_empty())
        }
    }
}

impl Draft {
    /// A new assertion: paths pass a mark, by value.
    #[must_use]
    pub fn new() -> Self {
        Self {
            kind: Kind::Through,
            name: String::new(),
            from: "*".to_owned(),
            to: "*".to_owned(),
            through: String::new(),
            by_value: true,
            calls: String::new(),
            only_in: Vec::new(),
            message: String::new(),
        }
    }

    /// The form for a requirement the folder has, as it is.
    #[must_use]
    pub fn of(requirement: &Requirement) -> Self {
        Self {
            kind: requirement.kind(),
            name: requirement.name.clone(),
            from: requirement.from.clone(),
            to: requirement.to.clone(),
            through: requirement.through.clone().unwrap_or_default(),
            by_value: requirement.by_value(),
            calls: requirement.calls.clone().unwrap_or_default(),
            only_in: requirement.only_in.clone(),
            message: requirement.message.clone().unwrap_or_default(),
        }
    }

    /// Changes its kind, keeping what the new kind also says. A kind
    /// about paths that had no source named is about any.
    pub fn set_kind(&mut self, kind: Kind) {
        self.kind = kind;
        if matches!(kind, Kind::Through | Kind::NoPath) && self.from.trim().is_empty() {
            self.from = "*".to_owned();
        }
        if kind != Kind::OnlyHere && self.to.trim().is_empty() {
            self.to = "*".to_owned();
        }
    }

    /// Adds a place the calls may be made, once. Whether it was added.
    pub fn add_place(&mut self, place: &str) -> bool {
        let place = place.trim();
        if place.is_empty() || self.only_in.iter().any(|had| had == place) {
            return false;
        }
        self.only_in.push(place.to_owned());
        true
    }

    /// The requirement it writes: only what its kind says.
    #[must_use]
    pub fn requirement(&self) -> Requirement {
        let word = |text: &str| text.trim().to_owned();
        let through = Some(word(&self.through)).filter(|through| !through.is_empty());
        let message = Some(word(&self.message)).filter(|message| !message.is_empty());
        let mut requirement = Requirement {
            name: word(&self.name),
            message,
            ..Requirement::default()
        };
        match self.kind {
            Kind::OnlyHere => {
                requirement.calls = Some(word(&self.calls));
                requirement.only_in = self
                    .only_in
                    .iter()
                    .map(|place| word(place))
                    .filter(|place| !place.is_empty())
                    .collect();
            }
            Kind::Through => {
                requirement.from = word(&self.from);
                requirement.to = word(&self.to);
                requirement.by = Some(if self.by_value { "value" } else { "call" }.to_owned());
                requirement.through = through;
            }
            Kind::EveryWrite => {
                requirement.to = word(&self.to);
                requirement.by = Some(
                    if self.by_value && through.is_some() {
                        "value"
                    } else {
                        "call"
                    }
                    .to_owned(),
                );
                requirement.through = through;
            }
            Kind::NoPath => {
                requirement.from = word(&self.from);
                requirement.to = word(&self.to);
                requirement.by = Some("call".to_owned());
            }
        }
        requirement
    }

    /// It as a sentence, as it would read once written.
    #[must_use]
    pub fn sentence(&self) -> String {
        self.requirement().sentence()
    }

    /// What is wrong with it, as the engine would refuse it: nothing, if
    /// it can be written. `was` is the name of the one being changed.
    #[must_use]
    pub fn problems(&self, config: &Config, was: Option<&str>) -> Vec<String> {
        let mut problems = Vec::new();
        let name = self.name.trim();
        if name.is_empty() {
            problems.push("Give it a name".to_owned());
        } else if Some(name) != was
            && config
                .requirements
                .iter()
                .any(|requirement| requirement.name == name)
        {
            problems.push(format!("Another rule is called \"{name}\""));
        }
        let empty = |text: &str| text.trim().is_empty();
        match self.kind {
            Kind::OnlyHere => {
                if empty(&self.calls) {
                    problems.push("Choose what the calls are of".to_owned());
                }
                let places: Vec<&String> =
                    self.only_in.iter().filter(|place| !empty(place)).collect();
                if places.is_empty() {
                    problems.push("Add at least one place the calls may be made".to_owned());
                }
                for wrong in places.iter().filter(|place| !place_is_right(place)) {
                    problems.push(format!(
                        "\"{wrong}\" names no place: a file, a glob of files, or file::function"
                    ));
                }
            }
            Kind::Through => {
                if empty(&self.from) {
                    problems.push("Choose where the paths are from".to_owned());
                }
                if empty(&self.to) {
                    problems.push("Choose where the paths are to".to_owned());
                }
                if empty(&self.through) {
                    problems.push("Choose the mark the paths are to pass".to_owned());
                }
            }
            Kind::EveryWrite => {
                if empty(&self.to) {
                    problems.push("Choose what is written to".to_owned());
                }
            }
            Kind::NoPath => {
                if empty(&self.from) {
                    problems.push("Choose where the paths are from".to_owned());
                }
                if empty(&self.to) {
                    problems.push("Choose where the paths are to".to_owned());
                }
            }
        }
        problems
    }

    /// The edit that writes it, called `was` before if it was another.
    #[must_use]
    pub fn edit(&self, was: Option<&str>) -> Value {
        self.requirement().edit(was)
    }
}

// MARK: Text that wraps where it is joined

/// A place a line may be broken at and nothing is shown: a zero-width
/// space.
pub const BREAK: char = '\u{200b}';

/// The longest a file's ending is taken to be: `keys.rb` stays whole.
const MOST_ENDING: usize = 4;

/// `text` with a [`BREAK`] after each `/`, each `::`, and each `.`
/// between the parts of a dotted name, so that a long place
/// (`lib/a/b.rb::Module.Class.method`) wraps where it is joined and is
/// never cut, or hyphenated, inside a name. A file's ending stays with
/// its name, a number with its decimals, and a line with its column.
/// Taking the breaks out gives `text` back; breaks already there are
/// not doubled.
#[must_use]
pub fn soft(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let name = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::with_capacity(text.len() + 16);
    for (at, &c) in chars.iter().enumerate() {
        out.push(c);
        let Some(&next) = chars.get(at + 1) else {
            break;
        };
        if next == BREAK {
            continue;
        }
        let before = at.checked_sub(1).map(|before| chars[before]);
        let breaks = match c {
            '/' => name(next) || next == '.',
            ':' => before == Some(':') && name(next),
            '.' => {
                let digits = before.is_some_and(|b| b.is_ascii_digit()) && next.is_ascii_digit();
                name(next) && !digits && !ending(&chars, at)
            }
            _ => false,
        };
        if breaks {
            out.push(BREAK);
        }
    }
    out
}

/// Whether the `.` at `at` starts a file's ending: a few letters, then
/// a line or a function (`a.py:7`, `a.rb::Vault`), or the end of a word
/// that is a path (`lib/a.rb`).
fn ending(chars: &[char], at: usize) -> bool {
    let tail = chars[at + 1..]
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric())
        .count();
    if tail == 0 || tail > MOST_ENDING {
        return false;
    }
    match chars.get(at + 1 + tail) {
        Some(':') => true,
        Some(c) if !c.is_whitespace() => false,
        _ => chars[..at]
            .iter()
            .rev()
            .take_while(|c| !c.is_whitespace())
            .any(|c| *c == '/'),
    }
}

// MARK: Long lists

/// How many ways of a family, or entries of a list, are shown at
/// first: the most called, which are what is chosen from.
pub const WAYS_AT_FIRST: usize = 10;

/// How many more each asking shows.
pub const WAYS_MORE: usize = 50;

/// What ends a list that is not all shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct More {
    /// What its button says: "Show 50 More".
    pub label: String,
    /// What is left: "416 more, less called".
    pub said: String,
}

/// How much of a list is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paged {
    /// How many, from its start.
    pub shown: usize,
    /// What to end it with, if there is more.
    pub more: Option<More>,
}

/// How much of a list of `all` is shown once more was asked for
/// `asked` times. A window lays out every row it is given, so a list
/// of hundreds is given a part at a time.
#[must_use]
pub fn paged(all: usize, asked: usize) -> Paged {
    let shown = WAYS_AT_FIRST
        .saturating_add(asked.saturating_mul(WAYS_MORE))
        .min(all);
    let left = all - shown;
    Paged {
        shown,
        more: (left > 0).then(|| More {
            label: format!("Show {} More", left.min(WAYS_MORE)),
            said: format!("{left} more, less called"),
        }),
    }
}

/// How many of the changes since a seal are listed, the ones that
/// make the gate hold less first: adopting a way with debt accepts
/// hundreds of breaks at once.
pub const CHANGES_SHOWN: usize = 12;

/// What ends the list of changes since a seal when there are `all`
/// and not all are listed.
#[must_use]
pub fn more_changes(all: usize) -> Option<String> {
    let left = all.checked_sub(CHANGES_SHOWN).filter(|left| *left > 0)?;
    Some(format!(
        "and {left} more {}: drift gate seal in a terminal lists every one",
        if left == 1 { "change" } else { "changes" }
    ))
}

// MARK: What is read again, and checked again, after a change

/// What a check of the assertions reads of the folder's `.drift`: the
/// assertions and what is accepted, as they were when it started.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inputs {
    flow: String,
    accepted: String,
}

impl Inputs {
    /// The two files' text: `.drift/flow.toml` and
    /// `.drift/accepted.toml`, empty where there is none.
    #[must_use]
    pub fn of(flow: &str, accepted: &str) -> Self {
        Self {
            flow: flow.to_owned(),
            accepted: accepted.to_owned(),
        }
    }
}

/// Which checks a window has started, so that one change is checked
/// once: the write that asks for a check is seen again by the folder's
/// watch, and what the check under way already read asks for no other.
#[derive(Clone, Debug, Default)]
pub struct Rechecks {
    read: Option<Inputs>,
    count: u64,
}

impl Rechecks {
    /// Whether a change to `.drift` that leaves it reading as `now`
    /// needs a check: not if the last check started read just that.
    #[must_use]
    pub fn wants(&self, now: &Inputs) -> bool {
        self.read.as_ref() != Some(now)
    }

    /// A check has started, having read `read`.
    pub fn started(&mut self, read: &Inputs) {
        self.read = Some(read.clone());
        self.count += 1;
    }

    /// The last check came to nothing (called off, another folder):
    /// whatever changes next is checked.
    pub fn forget(&mut self) {
        self.read = None;
    }

    /// How many checks have started: for tests, and for measuring.
    #[must_use]
    pub fn count(&self) -> u64 {
        self.count
    }
}

/// Whether a check reads the file of `.drift` called `name`. The seal,
/// the owners and the reviews change nothing a check finds.
#[must_use]
pub fn checked_file(name: &str) -> bool {
    matches!(name, "flow.toml" | "accepted.toml")
}

/// What the console reads again when a file of the folder's changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reread {
    /// Nothing: the file is not one it shows.
    Nothing,
    /// How the gate, the seal and what is accepted stand.
    Stands,
    /// The configuration (`flow.config`), and how things stand.
    Config,
}

/// What a change to the file called `name`, in `.drift` or the folder,
/// has the console read again. Several changes at once are read once,
/// as the most any of them asks (`max`).
#[must_use]
pub fn reread(name: &str) -> Reread {
    match name {
        "flow.toml" | "flow-reviews.toml" | ".drift" => Reread::Config,
        "accepted.toml" | "owners" | "seal" => Reread::Stands,
        _ => Reread::Nothing,
    }
}

/// What is said on Assertions while a check is under way.
#[must_use]
pub fn checking_said(progress: Option<&arch::Progress>) -> String {
    match progress {
        Some(progress) if progress.files > 0 && !progress.done => format!(
            "Checking the rules: {} of {} files read...",
            progress.read, progress.files
        ),
        _ => "Checking the rules...".to_owned(),
    }
}

// MARK: The page: how things stand at its top, and its parts

/// How something stands, for the mark beside what says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tone {
    /// As it should be.
    Good,
    /// Something wants doing.
    Attention,
    /// Nothing is wrong, and something could be done.
    Info,
    /// Not known yet.
    Unknown,
}

/// One line of the summary at the top of the page.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Stand {
    pub tone: Tone,
    pub title: String,
    pub detail: Option<String>,
}

/// How the folder's assertions stand, all together, by the last check.
#[must_use]
pub fn summary(requirements: &[Requirement], checked: Option<&arch::Progress>) -> Stand {
    let all = requirements.len() as u64;
    if all == 0 {
        return Stand {
            tone: Tone::Info,
            title: "No rules yet".to_owned(),
            detail: Some(
                "Find the ways this folder does each thing today and choose one, or add a rule of your own."
                    .to_owned(),
            ),
        };
    }
    let named = count(all, "rule", "rules");
    if checked.is_none() {
        return Stand {
            tone: Tone::Unknown,
            title: format!("{named}, not checked yet"),
            detail: None,
        };
    }
    let stands: Vec<Standing> = requirements
        .iter()
        .map(|requirement| standing(requirement, checked))
        .collect();
    let broken: u64 = stands.iter().map(|stands| stands.broken).sum();
    let unsure: u64 = stands.iter().map(|stands| stands.unsure).sum();
    let accepted: u64 = stands.iter().map(|stands| stands.accepted).sum();
    if broken > 0 {
        let which = stands.iter().filter(|stands| stands.broken > 0).count();
        return Stand {
            tone: Tone::Attention,
            title: format!(
                "{which} of {named} violated, in {}",
                count(broken, "place", "places")
            ),
            detail: Some(
                "The commit check refuses a commit that adds a violation. Fix each, or allow it as an exception with a reason."
                    .to_owned(),
            ),
        };
    }
    let mut details = Vec::new();
    if accepted > 0 {
        details.push(format!(
            "{} to fix over time",
            count(accepted, "allowed exception", "allowed exceptions")
        ));
    }
    if unsure > 0 {
        details.push(format!(
            "{unsure} not sure, which never {}",
            if unsure == 1 { "blocks" } else { "block" }
        ));
    }
    Stand {
        tone: Tone::Good,
        title: if all == 1 {
            "The rule holds".to_owned()
        } else {
            format!("All {all} rules hold")
        },
        detail: (!details.is_empty()).then(|| details.join(DOT)),
    }
}

/// The parts of the Assertions page, one shown at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pane {
    /// The folder's assertions, and the form that writes one.
    Assertions,
    /// The breaks the folder accepted as debt.
    Accepted,
    /// The census of how the folder does each thing today.
    Ways,
}

impl Pane {
    /// Each, in the order they are shown.
    pub const ALL: [Pane; 3] = [Pane::Assertions, Pane::Accepted, Pane::Ways];

    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Pane::Assertions => "Rules",
            Pane::Accepted => "Allowed Exceptions",
            Pane::Ways => "Standardize",
        }
    }

    /// What its tab says, with how many there are of what it lists.
    #[must_use]
    pub fn tab(self, count: Option<usize>) -> String {
        match count {
            Some(count) if count > 0 => format!("{} ({count})", self.title()),
            _ => self.title().to_owned(),
        }
    }
}

/// Whether an assertion's row shows what is under it before anyone
/// asks: only when there is something to do about it.
#[must_use]
pub fn opens_at_first(standing: &Standing) -> bool {
    standing.broken > 0 || standing.unsure > 0 || !standing.unknown.is_empty()
}

/// What the form says is still needed before anything was typed in
/// it: the problems as one quiet line, not warnings of a mistake
/// nobody made.
#[must_use]
pub fn still_needed(problems: &[String]) -> String {
    if problems.is_empty() {
        String::new()
    } else {
        format!("Still needed: {}", problems.join(DOT))
    }
}

// MARK: The census

/// What a family calls, as it is written, and how often.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Callee {
    pub callee: String,
    /// What is called with what it is sent to (`OpenSSL::Cipher.new`,
    /// whose `callee` is `new`): what to show. Empty from an engine
    /// that does not say it.
    #[serde(default)]
    pub shown: String,
    #[serde(default)]
    pub calls: u64,
}

/// What to show of a call: `shown` where the engine says it, else
/// `callee`.
fn shown_or<'a>(shown: &'a str, callee: &'a str) -> &'a str {
    if shown.is_empty() { callee } else { shown }
}

/// One call of a family, made by a way itself.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Direct {
    pub callee: String,
    /// What to show in its place, if the engine says ([`Callee::shown`]).
    #[serde(default)]
    pub shown: String,
    #[serde(default)]
    pub rule: String,
    pub at: Place,
    #[serde(default)]
    pub text: String,
}

/// One call of a way's function, from elsewhere in the folder.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct CallerSite {
    pub file: String,
    #[serde(default)]
    pub function: Option<String>,
    pub at: Place,
    #[serde(default)]
    pub unsure: bool,
}

impl CallerSite {
    /// "app/accounts.py:7  in register", and "(not sure)" where drift
    /// matched it by name alone.
    #[must_use]
    pub fn said(&self) -> String {
        let mut said = where_of(&self.file, self.at);
        match &self.function {
            Some(function) => said.push_str(&format!("  in {function}")),
            None => said.push_str("  at the top of the file"),
        }
        if self.unsure {
            said.push_str("  (not sure)");
        }
        said
    }
}

/// One manner in which a folder does what a family is for.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Way {
    /// `wrapper` (a function others call) or `direct`.
    pub kind: String,
    #[serde(default)]
    pub function: Option<String>,
    pub file: String,
    /// The way as a requirement's `only_in` writes it.
    pub place: String,
    /// Where the function's name is; None at the top of a file.
    #[serde(default)]
    pub at: Option<Place>,
    #[serde(default)]
    pub calls: u64,
    #[serde(default)]
    pub direct: Vec<Direct>,
    #[serde(default)]
    pub callers: u64,
    #[serde(default)]
    pub unsure: u64,
    #[serde(default)]
    pub caller_sites: Vec<CallerSite>,
}

impl Way {
    /// Its row's title: the place, the top of a file said as that.
    #[must_use]
    pub fn title(&self) -> String {
        if self.function.is_some() {
            self.place.clone()
        } else {
            format!("{} (top level)", self.file)
        }
    }

    /// Its row's first line: the function, which is what a person
    /// chooses; the top of a file by the file's own name.
    #[must_use]
    pub fn name(&self) -> String {
        match &self.function {
            Some(function) => function.clone(),
            None => format!(
                "{}, at the top of the file",
                self.file.rsplit('/').next().unwrap_or(&self.file)
            ),
        }
    }

    /// Its row's second line: the file it is in, from the folder.
    #[must_use]
    pub fn file_said(&self) -> &str {
        &self.file
    }

    /// What it calls, as written, each once: "Fernet", "AES.new x2".
    #[must_use]
    pub fn callees(&self) -> String {
        let mut seen: Vec<(String, u64)> = Vec::new();
        for direct in &self.direct {
            let shown = shown_or(&direct.shown, &direct.callee);
            match seen.iter_mut().find(|(callee, _)| callee == shown) {
                Some((_, times)) => *times += 1,
                None => seen.push((shown.to_owned(), 1)),
            }
        }
        seen.into_iter()
            .map(|(callee, times)| {
                if times > 1 {
                    format!("{callee} x{times}")
                } else {
                    callee
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Its row's second line: who calls it, with how many drift is not
    /// sure of, and what it calls. "6 callers (1 not sure)  ·  calls
    /// Fernet"; "direct: nothing calls it  ·  calls AES.new".
    #[must_use]
    pub fn detail(&self) -> String {
        let callers = if self.callers > 0 {
            let mut said = count(self.callers, "caller", "callers");
            if self.unsure > 0 {
                said.push_str(&format!(" ({} not sure)", self.unsure));
            }
            said
        } else if self.function.is_some() {
            "direct: nothing calls it".to_owned()
        } else {
            "direct: at the top of the file".to_owned()
        };
        let callees = self.callees();
        if callees.is_empty() {
            callers
        } else {
            format!("{callers}{DOT}calls {callees}")
        }
    }

    /// Where choosing its row goes: the function's name, or its first
    /// call of the family.
    #[must_use]
    pub fn jump(&self) -> Option<(String, Place)> {
        self.at
            .or_else(|| self.direct.first().map(|direct| direct.at))
            .map(|at| (self.file.clone(), at))
    }
}

/// The way already chosen for a family: the assertion that holds its
/// calls to some places.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Chosen {
    /// The assertion's name: "One way to encrypt".
    pub requirement: String,
    pub only_in: Vec<String>,
    /// Whether it is one over the capability the family is read as,
    /// which Capabilities changes, not an Only Here of its own.
    pub by_capability: bool,
}

impl Chosen {
    /// "The one way is chosen: only in app/crypto.py::seal (One way to
    /// encrypt)", and where to change it.
    #[must_use]
    pub fn said(&self) -> String {
        let places = if self.only_in.is_empty() {
            "no place named".to_owned()
        } else {
            self.only_in.join(", ")
        };
        let change = if self.by_capability {
            "It is enforced in Capabilities: change it there."
        } else {
            "Choose Again takes the rule out, and its ways are offered again."
        };
        format!(
            "The standard way is chosen: only in {places} ({}). {change}",
            self.requirement
        )
    }

    /// Whether `way` is one of the places chosen.
    #[must_use]
    pub fn is_chosen(&self, way: &Way) -> bool {
        self.only_in.contains(&way.place)
    }
}

/// A family as Standardize lists it: its place in the census, and the
/// way chosen for it, if one is.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed<'a> {
    /// Its place among the census's families.
    pub number: usize,
    pub family: &'a Family,
    pub chosen: Option<Chosen>,
}

/// The census's families as Standardize lists them: those with no
/// standard chosen first, which is what there is to do, then those
/// already standardized. Each keeps its order within its part.
#[must_use]
pub fn listed<'a>(families: &'a [Family], requirements: &[Requirement]) -> Vec<Listed<'a>> {
    let mut all: Vec<Listed<'a>> = families
        .iter()
        .enumerate()
        .map(|(number, family)| Listed {
            number,
            family,
            chosen: chosen(family, requirements),
        })
        .collect();
    all.sort_by_key(|one| one.chosen.is_some());
    all
}

/// How many families have no standard chosen yet: what Standardize
/// counts.
#[must_use]
pub fn to_choose(families: &[Family], requirements: &[Requirement]) -> usize {
    families
        .iter()
        .filter(|family| chosen(family, requirements).is_none())
        .count()
}

/// The heading over the families already standardized.
#[must_use]
pub fn already_standardized(count: usize) -> String {
    format!("Already standardized ({count})")
}

/// What a way that is the chosen one says in place of its button.
pub const THE_ONE_WAY: &str = "The standard way";

/// The way already chosen for `family`, by the folder's
/// `requirements`: an Only Here over its calls, or one over the
/// capability it is read as. None while none is: then each way is
/// offered.
#[must_use]
pub fn chosen(family: &Family, requirements: &[Requirement]) -> Option<Chosen> {
    let named = |requirement: &Requirement, by_capability| Chosen {
        requirement: requirement.name.clone(),
        only_in: requirement.only_in.clone(),
        by_capability,
    };
    if let Some(own) = requirements.iter().find(|requirement| {
        requirement.calls.as_deref() == Some(family.kind.as_str())
            && !requirement.only_in.is_empty()
    }) {
        return Some(named(own, false));
    }
    let capability = family.capability.as_deref()?;
    requirements
        .iter()
        .find(|requirement| {
            requirement.capability.as_deref() == Some(capability) && !requirement.only_in.is_empty()
        })
        .map(|over| named(over, true))
}

/// How a folder does one thing today: every way.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Family {
    /// The marks' kind: `cipher`.
    pub kind: String,
    /// What a person calls it: "Encryption".
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub calls: u64,
    #[serde(default)]
    pub uses: u64,
    #[serde(default)]
    pub ways: Vec<Way>,
    #[serde(default)]
    pub libraries: Vec<String>,
    #[serde(default)]
    pub callees: Vec<Callee>,
    /// Of a family read as a capability: its name (`encryption`).
    #[serde(default)]
    pub capability: Option<String>,
}

impl Family {
    /// "4 ways, 10 uses", and the capability it is read as where it is
    /// one.
    #[must_use]
    pub fn counts_read_as(&self) -> String {
        match &self.capability {
            Some(capability) => format!(
                "{}  \u{b7}  read as the capability {capability}",
                self.counts()
            ),
            None => self.counts(),
        }
    }

    /// "Encryption (cipher)"; a folder's own family is its kind alone.
    #[must_use]
    pub fn heading(&self) -> String {
        if self.title.is_empty() || self.title == self.kind {
            self.kind.clone()
        } else {
            format!("{} ({})", self.title, self.kind)
        }
    }

    /// "4 ways, 10 uses".
    #[must_use]
    pub fn counts(&self) -> String {
        format!(
            "{}, {}",
            count(self.ways.len() as u64, "way", "ways"),
            count(self.uses, "use", "uses")
        )
    }

    /// Summarize ties and distinguish a leading call from a majority.
    #[must_use]
    pub fn summary(&self) -> String {
        let ranked = callees_by_calls(self);
        let Some(most) = ranked.first() else {
            return self.counts();
        };
        let tied = ranked.iter().take_while(|c| c.calls == most.calls).count();
        if tied > 1 {
            return format!(
                "{}  \u{b7}  {tied} calls tied at {} each",
                self.counts(),
                most.calls
            );
        }
        let qualifier = if ranked.len() == 1 {
            "calls"
        } else if most.calls > self.calls / 2 {
            "mostly"
        } else {
            "most frequent"
        };
        format!(
            "{}  \u{b7}  {qualifier} {}",
            self.counts(),
            shown_or(&most.shown, &most.callee)
        )
    }

    /// "Read as the capability hashing", where it is read as one.
    #[must_use]
    pub fn read_as(&self) -> Option<String> {
        self.capability
            .as_ref()
            .map(|capability| format!("Read as the capability {capability}"))
    }

    /// What it calls in all: "AES.new 2, Fernet 2".
    #[must_use]
    pub fn called(&self) -> String {
        self.callees
            .iter()
            .map(|callee| {
                format!(
                    "{} {}",
                    shown_or(&callee.shown, &callee.callee),
                    callee.calls
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// How many of what a family calls are listed until all are asked
/// for.
pub const CALLEES_AT_FIRST: usize = 5;

/// One thing a family calls, as its row lists it when open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalleeRow {
    /// What is called, with what it is sent to where the engine says.
    pub said: String,
    pub calls: u64,
}

/// What a family calls, as its row lists it when open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalleeRows {
    /// The most called first.
    pub rows: Vec<CalleeRow>,
    /// The button under them, where there are more than a few: "Show
    /// All 34", or "Show Top 5" once all are shown.
    pub toggle: Option<String>,
}

/// What `family` calls, the most called first; those called as often
/// keep the engine's order.
fn callees_by_calls(family: &Family) -> Vec<&Callee> {
    let mut sorted: Vec<&Callee> = family.callees.iter().collect();
    // Stable: equal counts stay as the engine gave them.
    sorted.sort_by_key(|callee| std::cmp::Reverse(callee.calls));
    sorted
}

/// What `family` calls, the most called first: a few, or `all` of
/// them.
#[must_use]
pub fn callee_rows(family: &Family, all: bool) -> CalleeRows {
    let sorted = callees_by_calls(family);
    let count = sorted.len();
    let several = count > CALLEES_AT_FIRST;
    let shown = if all { count } else { CALLEES_AT_FIRST };
    CalleeRows {
        rows: sorted
            .into_iter()
            .take(shown)
            .map(|callee| CalleeRow {
                said: shown_or(&callee.shown, &callee.callee).to_owned(),
                calls: callee.calls,
            })
            .collect(),
        toggle: several.then(|| {
            if all {
                format!("Show Top {CALLEES_AT_FIRST}")
            } else {
                format!("Show All {count}")
            }
        }),
    }
}

/// The heading over what a family calls: "What it calls (34)".
#[must_use]
pub fn what_it_calls(family: &Family) -> String {
    format!("What it calls ({})", family.callees.len())
}

/// The heading over a family's ways: "Ways (271)".
#[must_use]
pub fn ways_heading(family: &Family) -> String {
    format!("Ways ({})", family.ways.len())
}

/// What `flow.census_poll` says.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Census {
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub cancelled: bool,
    #[serde(default)]
    pub files: u64,
    #[serde(default)]
    pub read: u64,
    /// What it is doing, as the engine says: `reading`, `counting`,
    /// `done`, `cancelled`. Empty from an engine that does not say.
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub tests_left_out: u64,
    #[serde(default)]
    pub problems: Vec<String>,
    #[serde(default)]
    pub families: Vec<Family>,
}

impl Census {
    /// Whether it is under way: its button waits, and a spinner turns.
    #[must_use]
    pub fn working(&self) -> bool {
        !self.done && !self.cancelled
    }

    /// What is said over the families: how it is getting on, or what it
    /// found.
    #[must_use]
    pub fn said(&self) -> String {
        if self.cancelled {
            return "The scan was stopped.".to_owned();
        }
        if !self.done {
            // What it is doing is the engine's to say (`phase`): every
            // file read is not yet the end of it.
            return if self.phase == "counting" {
                format!(
                    "Counting the ways: {} of {} files read, working out who calls what...",
                    self.read, self.files
                )
            } else if self.files == 0 {
                "Counting the ways: listing the folder's files...".to_owned()
            } else {
                format!(
                    "Counting the ways: {} of {} files read...",
                    self.read, self.files
                )
            };
        }
        if self.read < self.files && !self.problems.is_empty() {
            return format!(
                "Incomplete scan. Read {} of {} files. Check the skipped files below.",
                self.read, self.files
            );
        }
        if self.families.is_empty() {
            let result = if self.read == 0 {
                "No source files were scanned.".to_owned()
            } else {
                format!(
                    "No calls matched a built-in pattern or project mark in {}.",
                    count(self.read, "file", "files")
                )
            };
            if self.tests_left_out > 0 {
                return format!(
                    "Scan complete. {result} Excluded {}. Set tests = true to include them.",
                    count(self.tests_left_out, "test file", "test files")
                );
            }
            return format!(
                "Scan complete. {result} Check the folder and language support, or add a project mark in Rules."
            );
        }
        let several = self
            .families
            .iter()
            .filter(|family| family.ways.len() > 1)
            .count() as u64;
        let mut said = format!(
            "{} found in {}.",
            count(self.families.len() as u64, "family", "families"),
            count(self.files, "file", "files")
        );
        if several > 0 {
            said.push_str(&format!(
                " {} done more than one way.",
                if several == 1 {
                    "1 is".to_owned()
                } else {
                    format!("{several} are")
                }
            ));
        }
        if self.tests_left_out > 0 {
            said.push_str(&format!(
                " {} left out.",
                count(self.tests_left_out, "test file", "test files")
            ));
        }
        said
    }
}

/// One call that would break a proposed assertion today.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ProposedBreak {
    pub fingerprint: String,
    #[serde(default)]
    pub requirement: String,
    pub file: String,
    #[serde(default)]
    pub function: Option<String>,
    pub at: Place,
    #[serde(default)]
    pub callee: String,
    /// What to show in its place, if the engine says ([`Callee::shown`]).
    #[serde(default)]
    pub shown: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub said: String,
}

impl ProposedBreak {
    /// What is called and in which function: "Fernet  in export_rows".
    /// With [`ProposedBreak::place`] under it, it is [`ProposedBreak::line`]
    /// on two lines, for a list too narrow for one.
    #[must_use]
    pub fn what(&self) -> String {
        format!(
            "{}  {}",
            shown_or(&self.shown, &self.callee),
            match &self.function {
                Some(function) => format!("in {function}"),
                None => "at the top of the file".to_owned(),
            }
        )
    }

    /// Where it is: "billing/export.py:6".
    #[must_use]
    pub fn place(&self) -> String {
        where_of(&self.file, self.at)
    }

    /// "billing/export.py:6  Fernet  in export_rows".
    #[must_use]
    pub fn line(&self) -> String {
        format!(
            "{}  {}  {}",
            where_of(&self.file, self.at),
            shown_or(&self.shown, &self.callee),
            match &self.function {
                Some(function) => format!("in {function}"),
                None => "at the top of the file".to_owned(),
            }
        )
    }
}

/// What `flow.census_propose` says: what choosing would write, and break.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Proposal {
    pub kind: String,
    /// The requirement, as `flow.config_edit` takes it.
    #[serde(default)]
    pub requirement: Value,
    #[serde(default)]
    pub mark: Option<Value>,
    /// What to hand `flow.config_edit` when the person says.
    #[serde(default)]
    pub edits: Vec<Value>,
    /// What the edits alone write, as TOML.
    #[serde(default)]
    pub written: String,
    #[serde(default)]
    pub allowed: u64,
    #[serde(default)]
    pub breaks: Vec<ProposedBreak>,
    /// The folder's requirements about the same calls already.
    #[serde(default)]
    pub already: Vec<String>,
    #[serde(default)]
    pub path: String,
    /// Why the rules file would not take the edits.
    #[serde(default)]
    pub problem: Option<String>,
}

/// Why a break that was there when its assertion was made is accepted.
pub const WHY_BEFORE: &str = "there before the rule";

/// What is shown before a proposal is written, for the person to confirm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    /// The assertion's name: "One way to encrypt".
    pub heading: String,
    /// What it says, and anything to know first.
    pub body: String,
    /// What is written to `.drift/flow.toml`, as TOML.
    pub written: String,
    /// What is said over the breaks.
    pub debt: String,
    /// Each call that breaks it today, a line each.
    pub breaks: Vec<String>,
    /// Whether it can be written at all.
    pub can_write: bool,
    /// What the button that writes says.
    pub button: String,
}

impl Proposal {
    /// The assertion's name.
    #[must_use]
    pub fn name(&self) -> String {
        self.requirement
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("The rule")
            .to_owned()
    }

    /// What to show before writing it.
    #[must_use]
    pub fn confirm(&self) -> Confirm {
        let only_in: Vec<String> = self
            .requirement
            .get("only_in")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|place| place.as_str().map(str::to_owned))
            .collect();
        let calls = self
            .requirement
            .get("calls")
            .and_then(Value::as_str)
            .unwrap_or(&self.kind);
        let mut body = format!("{}.", sentence("", "", None, false, Some(calls), &only_in));
        if self.mark.is_some() {
            body.push_str(" The function is marked as the standard way.");
        }
        if !self.already.is_empty() {
            body.push_str(&format!(
                " This folder already has a rule about the same calls: {}.",
                self.already.join(", ")
            ));
        }
        if let Some(problem) = &self.problem {
            body.push_str(&format!(" It cannot be written: {problem}"));
        }
        let n = self.breaks.len() as u64;
        let debt = if n == 0 {
            "Nothing violates it today.".to_owned()
        } else {
            format!(
                "{} today. {} in .drift/accepted.toml, so the commit check blocks only what is new:",
                if n == 1 {
                    "1 call violates it".to_owned()
                } else {
                    format!("{n} calls violate it")
                },
                if n == 1 {
                    "It is allowed as an exception"
                } else {
                    "They are allowed as exceptions"
                }
            )
        };
        Confirm {
            heading: self.name(),
            body,
            written: self.written.clone(),
            debt,
            breaks: self.breaks.iter().map(ProposedBreak::line).collect(),
            can_write: self.problem.is_none() && !self.edits.is_empty(),
            button: if n == 0 {
                "Write".to_owned()
            } else {
                format!("Write and Allow {n}")
            },
        }
    }

    /// What `flow.accept` takes for the breaks it would accept as debt.
    #[must_use]
    pub fn accepts(&self) -> Vec<Value> {
        self.breaks
            .iter()
            .map(|broken| {
                json!({
                    "fingerprint": broken.fingerprint,
                    "requirement": if broken.requirement.is_empty() {
                        self.name()
                    } else {
                        broken.requirement.clone()
                    },
                    "where": where_of(&broken.file, broken.at),
                })
            })
            .collect()
    }
}

/// Who accepts a break: git's `user.name`, or the login name.
#[must_use]
pub fn who(git_name: Option<&str>, login: Option<&str>) -> String {
    [git_name, login]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|name| !name.is_empty())
        .unwrap_or("someone")
        .to_owned()
}

/// What `flow.accept` takes: these breaks, why, and who.
#[must_use]
pub fn accept_args(workspace: u64, breaks: Vec<Value>, why: &str, by: &str) -> Value {
    json!({
        "workspace": workspace,
        "breaks": breaks,
        "why": why.trim(),
        "by": by.trim(),
    })
}

/// What is said once `flow.accept` has answered.
#[must_use]
pub fn accepted_said(answer: &Value) -> String {
    let written = answer.get("written").and_then(Value::as_u64).unwrap_or(0);
    let waits = answer.get("waits_for_seal").and_then(Value::as_bool) == Some(true);
    let mut said = match written {
        0 => "Allowed already: nothing was written".to_owned(),
        1 => "1 violation allowed in .drift/accepted.toml".to_owned(),
        n => format!("{n} violations allowed in .drift/accepted.toml"),
    };
    if waits && written > 0 {
        said.push_str(". It waits for sign-off: Sign Off in the Flow Console, or drift gate seal");
    }
    said
}

/// What is said once `flow.unaccept` has answered.
#[must_use]
pub fn unaccepted_said(answer: &Value) -> &'static str {
    let removed = answer
        .get("removed")
        .and_then(Value::as_array)
        .is_some_and(|removed| !removed.is_empty());
    let waits = answer.get("waits_for_seal").and_then(Value::as_bool) == Some(true);
    match (removed, waits) {
        (false, _) => "It was not an allowed exception: nothing was removed",
        (true, true) => "The violation is no longer allowed. This waits for sign-off",
        (true, false) => "The violation is no longer allowed: the commit check blocks it again",
    }
}

// MARK: Make This the Sanctioned Way

/// The function the caret is on or in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    /// Its name with what it is written in: `Vault.seal`.
    pub name: String,
    /// Its own name: `seal`.
    pub last: String,
    /// The line its name is on, from 0.
    pub line: u64,
    pub column: u64,
}

impl Function {
    /// It as a requirement's `only_in` writes it, in `file`.
    #[must_use]
    pub fn place(&self, file: &str) -> String {
        format!("{file}::{}", self.name)
    }
}

/// The function `caret` is on or in, by the document's outline: the
/// outermost function or method that holds it, named with the classes it
/// is written in. A function written inside another is its function's, as
/// the census counts it.
#[must_use]
pub fn function_at(symbols: &[Symbol], caret: Spot) -> Option<Function> {
    let around = outline::around(caret, symbols);
    let is_function = |symbol: &Symbol| matches!(symbol.kind.as_str(), "function" | "method");
    let at = around
        .iter()
        .position(|index| is_function(&symbols[*index]))?;
    let symbol = &symbols[around[at]];
    let name = around[..=at]
        .iter()
        .map(|index| symbols[*index].name.as_str())
        .collect::<Vec<_>>()
        .join(".");
    Some(Function {
        name,
        last: symbol.name.clone(),
        line: symbol.line,
        column: symbol.column,
    })
}

/// A family the function calls itself: what it can be made the one way
/// to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sanction {
    /// The family's kind: `cipher`.
    pub kind: String,
    /// What the chooser calls it: "Encryption (cipher): calls Fernet".
    pub title: String,
    /// The way's place, for `flow.census_propose`.
    pub place: String,
}

/// The families the function at `line` of `file` calls itself, by the
/// census: the most called way first.
#[must_use]
pub fn sanctions(census: &Census, file: &str, function: &Function) -> Vec<Sanction> {
    let mut found: Vec<(u64, Sanction)> = Vec::new();
    for family in &census.families {
        for way in &family.ways {
            let here = way.file == file
                && (way.at.is_some_and(|at| at.line == function.line)
                    || way.function.as_deref() == Some(function.name.as_str()));
            if here {
                found.push((
                    way.callers,
                    Sanction {
                        kind: family.kind.clone(),
                        title: format!("{}: calls {}", family.heading(), way.callees()),
                        place: way.place.clone(),
                    },
                ));
            }
        }
    }
    found.sort_by_key(|found| std::cmp::Reverse(found.0));
    found.into_iter().map(|(_, sanction)| sanction).collect()
}

/// A mark's kind from a person's words: "Check the login" is
/// `check-the-login`.
#[must_use]
pub fn kind_word(words: &str) -> String {
    let mut kind = String::new();
    for character in words.trim().chars() {
        if character.is_alphanumeric() {
            kind.extend(character.to_lowercase());
        } else if !kind.ends_with('-') && !kind.is_empty() {
            kind.push('-');
        }
    }
    kind.trim_end_matches('-').to_owned()
}

/// What Make This the Sanctioned Way writes for words of the person's
/// own: a mark on the function, of a kind made from the words, and the
/// form to open, filled in as far as is known. No assertion is guessed.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnWords {
    /// The mark's kind.
    pub kind: String,
    /// The edit that writes the mark.
    pub edit: Value,
    /// The form to open: paths pass the mark, by value, its ends for the
    /// person to choose.
    pub draft: Draft,
}

/// The mark and the form for `function` of `file` as the one way to do
/// what `words` say. None when the words name nothing.
#[must_use]
pub fn own_words(file: &str, function: &Function, words: &str) -> Option<OwnWords> {
    let kind = kind_word(words);
    if kind.is_empty() {
        return None;
    }
    let words = words.trim();
    let name = format!("{} (the one way to {words})", function.last);
    let edit = json!({
        "op": "put",
        "as": "mark",
        "rule": {
            "name": name,
            "kind": kind,
            "symbols": [function.last, format!("*.{}", function.last)],
            "defined": {"file": file, "line": function.line},
        },
    });
    let draft = Draft {
        name: format!("One way to {words}"),
        through: kind.clone(),
        ..Draft::new()
    };
    Some(OwnWords { kind, edit, draft })
}

// MARK: Accepted breaks

/// One entry of `.drift/accepted.toml`, as the engine's reader gives it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct AcceptedEntry {
    pub fingerprint: String,
    #[serde(default)]
    pub requirement: Option<String>,
    #[serde(default)]
    pub by: Option<String>,
    #[serde(default)]
    pub at: Option<String>,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default, rename = "where")]
    pub place: Option<String>,
}

/// An accepted break, as its row lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct AcceptedRow {
    pub fingerprint: String,
    /// Where, and which assertion: "billing/export.py:6  ·  One way to
    /// encrypt".
    pub title: String,
    /// Who, when, and why: "Ada, 2026-12-09: there before the
    /// assertion".
    pub detail: String,
    /// Whether the last check still finds the break. None before any
    /// check.
    pub current: Option<bool>,
    /// Where choosing it goes, if that is known.
    pub jump: Option<(String, u64, u64)>,
}

/// The day of an RFC 3339 time, or the text as it is.
fn day(at: &str) -> &str {
    let bytes = at.as_bytes();
    if bytes.len() >= 10 && bytes[4] == b'-' && bytes[7] == b'-' && at.is_char_boundary(10) {
        &at[..10]
    } else {
        at
    }
}

/// `file:line` as an accepted entry's `where` writes it, apart.
fn parse_where(place: &str) -> Option<(String, u64, u64)> {
    let (file, line) = place.rsplit_once(':')?;
    let line: u64 = line.trim().parse().ok()?;
    (!file.is_empty()).then(|| (file.to_owned(), line.saturating_sub(1), 0))
}

/// The folder's accepted breaks as rows: those the last check still
/// finds first, then those it does not, said as no longer broken.
#[must_use]
pub fn accepted_rows(
    entries: &[AcceptedEntry],
    checked: Option<&arch::Progress>,
) -> Vec<AcceptedRow> {
    let mut rows: Vec<AcceptedRow> = entries
        .iter()
        .map(|entry| {
            let found = checked.and_then(|progress| {
                progress
                    .broken
                    .iter()
                    .find(|broken| broken.fingerprint().as_deref() == Some(&entry.fingerprint))
            });
            let current = checked.map(|_| found.is_some());
            let place = found
                .map(|broken| where_of(&broken.file, broken.at))
                .or_else(|| entry.place.clone());
            let requirement = entry
                .requirement
                .clone()
                .or_else(|| found.map(|broken| broken.requirement.clone()));
            let title = match (place.as_deref(), requirement.as_deref()) {
                (Some(place), Some(requirement)) => format!("{place}{DOT}{requirement}"),
                (Some(one), None) | (None, Some(one)) => one.to_owned(),
                (None, None) => format!("Violation {}", entry.fingerprint),
            };
            let mut detail = match (entry.by.as_deref(), entry.at.as_deref()) {
                (Some(by), Some(at)) => format!("{by}, {}", day(at)),
                (Some(by), None) => by.to_owned(),
                (None, Some(at)) => day(at).to_owned(),
                (None, None) => "Nobody named".to_owned(),
            };
            match entry.why.as_deref().map(str::trim) {
                Some(why) if !why.is_empty() => detail.push_str(&format!(": {why}")),
                _ => detail.push_str(": no reason given"),
            }
            if current == Some(false) {
                detail.push_str(&format!("{DOT}no longer violated"));
            }
            AcceptedRow {
                fingerprint: entry.fingerprint.clone(),
                title,
                detail,
                current,
                jump: found
                    .map(|broken| (broken.file.clone(), broken.at.line, broken.at.column))
                    .or_else(|| entry.place.as_deref().and_then(parse_where)),
            }
        })
        .collect();
    rows.sort_by_key(|row| row.current == Some(false));
    rows
}

// MARK: The gate and the seal

/// One hook, as `drift gate status` finds it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Hook {
    pub name: String,
    /// `drift`, `stale`, `other`, `not_executable`, or `missing`.
    pub state: String,
    #[serde(default)]
    pub program: Option<String>,
    #[serde(default)]
    pub program_present: bool,
    #[serde(default)]
    pub if_missing: Option<String>,
    #[serde(default)]
    pub chained: bool,
}

/// A commit the gate's ledger does not speak for.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Unchecked {
    pub commit: String,
    #[serde(default)]
    pub subject: String,
    /// What checking it now came to, if it was checked: 1, it breaks an
    /// assertion; anything else, its assertions could not be read.
    #[serde(default)]
    pub checked: Option<i64>,
}

impl Unchecked {
    /// "3f0c2a9b81d4  skip the login", and what checking it came to.
    #[must_use]
    pub fn line(&self) -> String {
        let short: String = self.commit.chars().take(12).collect();
        let came = match self.checked {
            None => "",
            Some(1) => "  (checked now: it violates a rule, or its rules are not signed off)",
            Some(_) => "  (checked now: its rules could not be read)",
        };
        format!("{short}  {}{came}", self.subject)
    }
}

/// Where git looks for hooks, when it has been told.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct HooksPath {
    #[serde(default)]
    pub set: Option<String>,
    #[serde(default)]
    pub away: bool,
}

/// What `drift gate status --json` says.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct GateStatus {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub in_place: bool,
    /// When and by which drift it was installed; None, it is not.
    #[serde(default)]
    pub installed: Option<Value>,
    #[serde(default)]
    pub hooks_dir: String,
    #[serde(default)]
    pub hooks_path: HooksPath,
    #[serde(default)]
    pub hooks: Vec<Hook>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub unchecked: Vec<Unchecked>,
    #[serde(default)]
    pub checked_now: Vec<String>,
    #[serde(default)]
    pub ledger: u64,
    /// How many packages drift read wait for a person to confirm them;
    /// None from a drift-check that does not say.
    #[serde(default)]
    pub unconfirmed_packages: Option<u64>,
    /// How many dependencies the manifests list the lock does not
    /// record, and whether such a one blocks (`block`) or not
    /// (`allow`); None from a drift-check that does not say.
    #[serde(default)]
    pub unrecorded_dependencies: Option<u64>,
    #[serde(default)]
    pub new_packages: Option<String>,
}

impl GateStatus {
    /// What the strip says of the folder's packages, as `drift gate
    /// status` says it: what the manifests list unrecorded, and what
    /// waits for a confirmation. Nothing where there is nothing.
    #[must_use]
    pub fn packages_said(&self) -> Vec<String> {
        let mut lines = Vec::new();
        let blocks = self.new_packages.as_deref() == Some("block");
        match self.unrecorded_dependencies {
            None | Some(0) => {
                if blocks {
                    lines.push(
                        "New packages block, and every dependency the manifests list is recorded in .drift/effects.lock."
                            .to_owned(),
                    );
                }
            }
            Some(n) => lines.push(format!(
                "{} the manifests list {} not recorded in .drift/effects.lock{}. Record them: drift capabilities sync, or drift capabilities record NAME --none.",
                count(n, "dependency", "dependencies"),
                if n == 1 { "is" } else { "are" },
                if blocks {
                    " (new packages block: a commit that adds one is refused)"
                } else {
                    " (new packages do not block here: drift gate init holds them)"
                }
            )),
        }
        if let Some(waiting) = self.unconfirmed_packages.filter(|waiting| *waiting > 0) {
            lines.push(format!(
                "{} drift read {} for a person to confirm what {} not block until one does (drift capabilities review).",
                count(waiting, "package", "packages"),
                if waiting == 1 { "waits" } else { "wait" },
                if waiting == 1 {
                    "it does: its calls do"
                } else {
                    "they do: their calls do"
                }
            ));
        }
        lines
    }

    /// The ones of `packages_said` that ask for something to be done:
    /// dependencies to record, packages to confirm.
    #[must_use]
    pub fn packages_notices(&self) -> Vec<String> {
        let mut all = self.packages_said();
        // The one line that asks for nothing: all is recorded.
        if self.unrecorded_dependencies.unwrap_or(0) == 0
            && self.new_packages.as_deref() == Some("block")
            && !all.is_empty()
        {
            all.remove(0);
        }
        all
    }
}

/// How the gate stands in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gate {
    /// Not asked yet.
    Unknown,
    /// The folder is in no checkout of a git repository.
    NoRepository,
    /// As `drift gate status` says.
    Status(Box<GateStatus>),
    /// It could not be asked: why.
    Failed(String),
}

/// The gate's half of the strip over Assertions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateStrip {
    pub title: String,
    pub lines: Vec<String>,
    /// Whether all is in place and nothing went round it.
    pub ok: bool,
    /// What the button that installs says, if there is one: "Install",
    /// or "Put It Back in Place".
    pub install: Option<&'static str>,
    pub uninstall: bool,
    /// The commits that went round it, a line each.
    pub unchecked: Vec<String>,
    /// Whether "Check Them Now" is offered.
    pub check: bool,
    /// The one of `lines` that says how it stands in a sentence, shown
    /// with the title; the rest are details, shown on asking.
    pub summary: Option<String>,
    /// The ones of `lines` that ask for something to be done, shown
    /// whether or not the details are.
    pub notices: Vec<String>,
    /// How it stands, for the mark beside the title.
    pub tone: Tone,
}

impl GateStrip {
    /// The lines that are neither the summary nor a notice.
    #[must_use]
    pub fn details(&self) -> Vec<String> {
        self.lines
            .iter()
            .filter(|line| Some(*line) != self.summary.as_ref() && !self.notices.contains(line))
            .cloned()
            .collect()
    }
}

/// The three hooks, by name.
pub const HOOKS: &str = "pre-commit, reference-transaction and pre-push";

impl Gate {
    /// It as the strip says it.
    #[must_use]
    pub fn strip(&self) -> GateStrip {
        let plain = |title: &str, lines: Vec<String>| GateStrip {
            title: title.to_owned(),
            lines,
            ok: false,
            install: None,
            uninstall: false,
            unchecked: Vec::new(),
            check: false,
            summary: None,
            notices: Vec::new(),
            tone: Tone::Unknown,
        };
        let status = match self {
            Gate::Unknown => return plain("Reading how the commit check stands", Vec::new()),
            Gate::NoRepository => {
                let said = "The commit check runs on commits, so it needs one. Rules are still checked as you type."
                    .to_owned();
                return GateStrip {
                    summary: Some(said.clone()),
                    tone: Tone::Info,
                    ..plain("This folder is not in a git repository", vec![said])
                };
            }
            Gate::Failed(why) => {
                return GateStrip {
                    summary: Some(why.clone()),
                    tone: Tone::Attention,
                    ..plain(
                        "How the commit check stands could not be read",
                        vec![why.clone()],
                    )
                };
            }
            Gate::Status(status) => status,
        };
        if status.installed.is_none() {
            let said = format!(
                "Nothing checks a commit here. Turn On Commit Check sets three git hooks ({HOOKS}) that refuse a commit that newly violates a rule, whatever makes it."
            );
            return GateStrip {
                install: Some("Turn On Commit Check"),
                summary: Some(said.clone()),
                tone: Tone::Attention,
                ..plain("The commit check is off", vec![said])
            };
        }
        let unchecked: Vec<String> = status.unchecked.iter().map(Unchecked::line).collect();
        let on = status
            .branch
            .clone()
            .unwrap_or_else(|| "what is checked out".to_owned());
        if !status.in_place {
            let mut lines = Vec::new();
            for hook in &status.hooks {
                let wrong = match hook.state.as_str() {
                    "drift" if hook.program_present => continue,
                    "drift" => format!(
                        "its program {} is gone",
                        hook.program.as_deref().unwrap_or("drift-check")
                    ),
                    "stale" => "drift's, but not as this drift writes it".to_owned(),
                    "other" => "there, and not drift's".to_owned(),
                    "not_executable" => "drift's, but git cannot run it".to_owned(),
                    _ => "missing".to_owned(),
                };
                lines.push(format!("{}: {wrong}", hook.name));
            }
            if status.hooks_path.away {
                lines.push(format!(
                    "core.hooksPath points git at {}, not where the commit check put its hooks: git does not run its hooks.",
                    status.hooks_dir
                ));
            }
            let held = "Commits are not checked until it is put back.".to_owned();
            lines.push(held.clone());
            return GateStrip {
                title: "The commit check is NOT in place".to_owned(),
                lines,
                ok: false,
                install: Some("Put It Back in Place"),
                uninstall: true,
                check: false,
                unchecked,
                summary: Some(held),
                notices: Vec::new(),
                tone: Tone::Attention,
            };
        }
        let hooks = format!("{HOOKS} are drift's, and their program is there.");
        let notices = status.packages_notices();
        if unchecked.is_empty() {
            let every = format!("Every commit of {on} made since was checked.");
            let mut lines = vec![hooks, every.clone()];
            lines.extend(status.packages_said());
            return GateStrip {
                title: "The commit check is on".to_owned(),
                lines,
                ok: true,
                install: None,
                uninstall: true,
                unchecked,
                check: false,
                summary: Some(every),
                notices,
                tone: Tone::Good,
            };
        }
        let never = format!(
            "Never checked on {on}: made around the commit check, or brought in from elsewhere."
        );
        let mut lines = vec![hooks, never.clone()];
        lines.extend(status.packages_said());
        GateStrip {
            title: format!(
                "The commit check is on, and {} went around it",
                count(unchecked.len() as u64, "commit", "commits")
            ),
            lines,
            ok: false,
            install: None,
            uninstall: true,
            check: status
                .unchecked
                .iter()
                .any(|commit| commit.checked.is_none()),
            unchecked,
            summary: Some(never),
            notices,
            tone: Tone::Attention,
        }
    }
}

/// One thing that changed since the last seal.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Change {
    pub file: String,
    /// `weaker`, `stronger`, or `other`.
    pub effect: String,
    pub said: String,
}

/// Who made a seal, and when.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Signed {
    #[serde(default)]
    pub signer: String,
    #[serde(default)]
    pub at: String,
}

/// What `drift gate seal --status --json` says.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct SealStatus {
    /// `sealed`, `stale`, `unsealed`, `not_owner`, or `none`.
    pub state: String,
    #[serde(default)]
    pub signer: Option<String>,
    #[serde(default)]
    pub at: Option<String>,
    #[serde(default)]
    pub serial: Option<u64>,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub changes: Vec<Change>,
    #[serde(default)]
    pub since: Option<Signed>,
    #[serde(default)]
    pub first_use: bool,
    #[serde(default)]
    pub pinned: bool,
}

/// How the seal stands in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seal {
    /// Not asked yet.
    Unknown,
    /// As `drift gate seal --status` says.
    Status(SealStatus),
    /// It could not be asked: why.
    Failed(String),
}

/// One line of the seal's half of the strip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealLine {
    pub text: String,
    /// Whether it is a change that makes the gate hold less.
    pub weaker: bool,
}

/// The seal's half of the strip over Assertions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealStrip {
    pub title: String,
    pub lines: Vec<SealLine>,
    /// Whether the assertions are sealed as they are, or not sealed at
    /// all: nothing waits.
    pub ok: bool,
    /// Whether Approve is offered: a change waits for a seal.
    pub approve: bool,
    /// Whether Start Sealing is offered: the folder does not seal yet.
    pub start: bool,
    /// The one of `lines` that says how it stands in a sentence, shown
    /// with the title; the rest are details, shown on asking.
    pub summary: Option<String>,
    /// How it stands, for the mark beside the title.
    pub tone: Tone,
}

impl SealStrip {
    /// The lines that are not the summary.
    #[must_use]
    pub fn details(&self) -> Vec<SealLine> {
        self.lines
            .iter()
            .filter(|line| Some(&line.text) != self.summary.as_ref())
            .cloned()
            .collect()
    }
}

/// The command that seals, for where a window cannot.
pub const SEAL_COMMAND: &str = "drift gate seal";

impl Seal {
    /// Whether a change waits for a seal.
    #[must_use]
    pub fn waits(&self) -> bool {
        matches!(self, Seal::Status(status)
            if matches!(status.state.as_str(), "stale" | "unsealed" | "not_owner"))
    }

    /// It as the strip says it.
    #[must_use]
    pub fn strip(&self) -> SealStrip {
        let line = |text: String| SealLine {
            text,
            weaker: false,
        };
        let status = match self {
            Seal::Unknown => {
                return SealStrip {
                    title: "Reading how the sign-off stands".to_owned(),
                    lines: Vec::new(),
                    ok: true,
                    approve: false,
                    start: false,
                    summary: None,
                    tone: Tone::Unknown,
                };
            }
            Seal::Failed(why) => {
                return SealStrip {
                    title: "How the sign-off stands could not be read".to_owned(),
                    lines: vec![line(why.clone())],
                    ok: false,
                    approve: false,
                    start: false,
                    summary: Some(why.clone()),
                    tone: Tone::Attention,
                };
            }
            Seal::Status(status) => status,
        };
        let who = |signer: Option<&str>, at: Option<&str>| {
            format!(
                "{} at {}",
                signer.unwrap_or("an owner"),
                at.unwrap_or("no time said")
            )
        };
        match status.state.as_str() {
            "none" => {
                let said = "Whoever can change .drift/flow.toml or .drift/accepted.toml can get around the commit check. Start signing off, and a change to them counts only once you have signed it with your SSH key."
                    .to_owned();
                SealStrip {
                    title: "Not signed off".to_owned(),
                    lines: vec![line(said.clone())],
                    ok: true,
                    approve: false,
                    start: true,
                    summary: Some(said),
                    tone: Tone::Info,
                }
            }
            "sealed" => {
                let mut lines = Vec::new();
                if status.first_use {
                    lines.push(line(
                        "The owners were first set here: no commit before lists any, so this folder's own .drift/owners is trusted."
                            .to_owned(),
                    ));
                }
                if status.pinned {
                    lines.push(line(
                        "The owners that count are the pinned ones.".to_owned(),
                    ));
                }
                SealStrip {
                    title: format!(
                        "Signed off by {}",
                        who(status.signer.as_deref(), status.at.as_deref())
                    ),
                    lines,
                    ok: true,
                    approve: false,
                    start: false,
                    summary: None,
                    tone: Tone::Good,
                }
            }
            state => {
                let title = match state {
                    "stale" => "CHANGED SINCE SIGN-OFF",
                    "unsealed" => "NOT SIGNED OFF YET",
                    _ => "SIGNED OFF BY NO OWNER",
                };
                let mut lines = Vec::new();
                if let Some(why) = status.why.as_deref().filter(|why| !why.is_empty()) {
                    let mut why = why.to_owned();
                    if let Some(first) = why.get(..1) {
                        why = format!("{}{}", first.to_uppercase(), &why[1..]);
                    }
                    lines.push(line(format!("{why}.")));
                }
                lines.push(line(match &status.since {
                    Some(since) => format!(
                        "What changed since the last sign-off by an owner ({}, {}):",
                        since.signer, since.at
                    ),
                    None => {
                        "No sign-off by an owner is in the history before this, so all of it is new:"
                            .to_owned()
                    }
                }));
                // What makes the gate hold less is read first.
                let mut changes: Vec<&Change> = status.changes.iter().collect();
                changes.sort_by_key(|change| change.effect != "weaker");
                if changes.is_empty() {
                    lines.push(line(
                        "Nothing in the three files: only the sign-off itself.".to_owned(),
                    ));
                }
                for change in &changes {
                    let weaker = change.effect == "weaker";
                    lines.push(SealLine {
                        text: format!(
                            "{}: {}{}",
                            change.file,
                            change.said,
                            match change.effect.as_str() {
                                "weaker" => " (weaker)",
                                "stronger" => " (stronger)",
                                _ => "",
                            }
                        ),
                        weaker,
                    });
                }
                let weaker = changes
                    .iter()
                    .filter(|change| change.effect == "weaker")
                    .count() as u64;
                if weaker > 0 {
                    lines.push(line(format!(
                        "{} the commit check weaker.",
                        if weaker == 1 {
                            "1 of these makes".to_owned()
                        } else {
                            format!("{weaker} of these make")
                        }
                    )));
                }
                let waits = "This waits for sign-off: until an owner signs it off, the commit check refuses every commit."
                    .to_owned();
                lines.push(line(waits.clone()));
                SealStrip {
                    title: title.to_owned(),
                    lines,
                    ok: false,
                    approve: true,
                    start: false,
                    summary: Some(waits),
                    tone: Tone::Attention,
                }
            }
        }
    }
}

/// What is said when sealing from the window failed: the failure as it
/// is, and the command to run where a key can ask for its passphrase.
#[must_use]
pub fn seal_failed(why: &str, starting: bool) -> String {
    format!(
        "{}\n\nA window cannot answer a key that asks at a terminal. Run this in a terminal, in the folder:\n\n    {SEAL_COMMAND}{}",
        why.trim(),
        if starting { " --init" } else { "" }
    )
}

/// Where the `drift-check` the gate's hooks run is, the first there is
/// of: beside the app's own program; on the search path; and in a
/// checkout of drift the app was built in (`engine/target/release`,
/// then `debug`).
#[must_use]
pub fn gate_program(
    executable: Option<&std::path::Path>,
    search_path: Option<&str>,
    is_file: impl Fn(&std::path::Path) -> bool,
) -> Option<std::path::PathBuf> {
    const NAME: &str = "drift-check";
    let mut tried: Vec<std::path::PathBuf> = Vec::new();
    if let Some(folder) = executable.and_then(std::path::Path::parent) {
        tried.push(folder.join(NAME));
    }
    for folder in search_path.unwrap_or_default().split(':') {
        if !folder.is_empty() {
            tried.push(std::path::Path::new(folder).join(NAME));
        }
    }
    if let Some(executable) = executable {
        for above in executable.ancestors().skip(1) {
            if is_file(&above.join("engine").join("Cargo.toml")) {
                tried.push(above.join("engine/target/release").join(NAME));
                tried.push(above.join("engine/target/debug").join(NAME));
                break;
            }
        }
    }
    tried.into_iter().find(|path| is_file(path))
}

/// The `drift-check` the Flow Console's Install writes into the gate's
/// hooks, or why it installs none: inside a Flatpak (`sandboxed`) the
/// one found is a path only the sandbox has, which the git outside
/// could not run, so there it is refused as `drift gate install` is
/// (`gate_cli::SANDBOXED`); and with none found there is nothing to
/// name.
///
/// # Errors
///
/// What to say in place of installing.
pub fn gate_install_program(
    found: Option<std::path::PathBuf>,
    sandboxed: bool,
) -> Result<std::path::PathBuf, &'static str> {
    if sandboxed {
        return Err(crate::gate_cli::SANDBOXED);
    }
    found.ok_or(NO_GATE_PROGRAM)
}

/// What is said when there is no `drift-check` to install the gate with.
pub const NO_GATE_PROGRAM: &str = "drift-check, the program the commit check's hooks run, was not found beside drift or on the search path. Install it (it comes with drift's releases), or build it in a checkout: cd engine && cargo build --release -p drift-gate";

#[cfg(test)]
mod tests;
