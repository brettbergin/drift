//! Architecture rules: what a folder requires of its paths (docs/flow.md).
//! A folder's `.drift/flow.toml` marks what places are for (`[[mark]]`) and
//! says what it requires (`[[require]]`); the engine checks (`arch.*`),
//! marks what breaks one in the text as a warning, and says it as a
//! problem. This is what it found, as the shell holds and says it: a port
//! of the Mac's `ArchRules`.
//!
//! It is by calls, as every path is: a mark on the way is passed whether or
//! not it checks the data, and nothing here words it as more.

#![allow(
    missing_docs,
    reason = "the fields are the engine's answers, described in docs/flow.md and docs/commands.md"
)]

use serde::Deserialize;

use crate::assertions;
use crate::flow::{Path, Place};

/// A synthetic source line and the repository example behind it.
#[derive(Debug, Deserialize)]
pub struct Repair {
    pub file: String,
    pub line: u64,
    pub before: String,
    pub after: String,
    pub approved: String,
    pub definition: u64,
    pub example: String,
}

/// Result for the previewed finding only. A passing rule does not imply the
/// proposed call type checks or the rest of the project builds.
pub fn verification(result: &serde_json::Value) -> &'static str {
    match result["verification"].as_str() {
        Some("cleared") => "Finding cleared in preview",
        Some("reported") => "Rule still reported in this file",
        _ => "Preview check incomplete. Recheck rules.",
    }
}

/// When a folder's rules are checked again as it is typed in: a moment
/// after the typing stops, and not put off for longer than `LONGEST_MS`
/// while it does not stop.
pub const QUIET_MS: u64 = 500;
/// The longest a change waits to be checked.
pub const LONGEST_MS: u64 = 4000;

/// A requirement, and how many paths or calls break it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Requirement {
    pub name: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub through: Option<String>,
    /// How the mark is to be passed, said when it is by value.
    #[serde(default)]
    pub by: Option<String>,
    /// The marks whose calls it is about (Only Here), and where they may
    /// be made.
    #[serde(default)]
    pub calls: Option<String>,
    #[serde(default)]
    pub only_in: Vec<String>,
    /// How many break it for sure and are not accepted.
    #[serde(default)]
    pub broken: u64,
    /// How many drift could not tell of. They never block.
    #[serde(default)]
    pub uncertain: u64,
    /// How many the folder's `.drift/accepted.toml` accepts.
    #[serde(default)]
    pub accepted: u64,
    /// The capability it holds to its places, if it is one over a
    /// capability (`capability =`).
    #[serde(default)]
    pub capability: Option<String>,
}

impl Requirement {
    /// What it requires, as a sentence, whatever kind it is
    /// ([`assertions::sentence`]).
    pub fn said(&self) -> String {
        assertions::sentence(
            &self.from,
            &self.to,
            self.through.as_deref(),
            self.by.as_deref() == Some("value"),
            self.calls.as_deref(),
            &self.only_in,
        )
    }

    /// What breaks one of its kind, in a word: a path, a write, a call.
    fn breaks(&self, many: bool) -> &'static str {
        if self.capability.is_some() {
            return if many { "calls" } else { "call" };
        }
        match (
            assertions::Kind::of(&self.from, self.through.as_deref(), self.calls.as_deref()),
            many,
        ) {
            (assertions::Kind::OnlyHere, false) => "call",
            (assertions::Kind::OnlyHere, true) => "calls",
            (assertions::Kind::EveryWrite, false) => "write",
            (assertions::Kind::EveryWrite, true) => "writes",
            (_, false) => "path",
            (_, true) => "paths",
        }
    }
}

/// What breaks a requirement: a path at its sink, a write, or a call made
/// where it may not be.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Broken {
    pub requirement: String,
    #[serde(default)]
    pub through: Option<String>,
    #[serde(default)]
    pub by: Option<String>,
    /// Whether drift could not tell: said, never counted as broken.
    #[serde(default)]
    pub uncertain: bool,
    /// Whether the folder's `.drift/accepted.toml` accepts it.
    #[serde(default)]
    pub accepted: bool,
    #[serde(default)]
    pub said: String,
    pub file: String,
    pub at: Place,
    /// What it is known by from one check to the next.
    #[serde(default)]
    pub fingerprint: Option<String>,
    /// For a call made where it may not be: the marks the requirement is
    /// about, what is called as written, and where it may be.
    #[serde(default)]
    pub calls: Option<String>,
    #[serde(default)]
    pub callee: Option<String>,
    /// What is called with what it is sent to, to show
    /// (`OpenSSL::Cipher.new`, whose `callee` is `new`), if the engine
    /// says.
    #[serde(default)]
    pub shown: Option<String>,
    #[serde(default)]
    pub only_in: Vec<String>,
    /// For a call that carries a capability where it may not be: what
    /// it carries, why, and what to use.
    #[serde(default)]
    pub capability: Option<CapabilityBreak>,
    pub path: Path,
}

/// A way to do a capability its requirement sanctions, as a break
/// says it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Use {
    #[serde(default)]
    pub place: String,
    /// What to call, as code writes it: `app.net.client.request`.
    #[serde(default)]
    pub said: String,
    #[serde(default)]
    pub file: Option<String>,
    /// The line its name is on, from 1.
    #[serde(default)]
    pub line: Option<u64>,
}

impl Use {
    /// A project-relative source location, converted to editor coordinates.
    pub fn location(&self) -> Option<(&str, u64)> {
        let file = self.file.as_deref()?;
        if file.contains([':', '\\', '\0'])
            || file.split('/').any(|part| matches!(part, "" | "." | ".."))
        {
            return None;
        }
        Some((file, self.line?.checked_sub(1)?))
    }

    /// What to call, and where it is defined if that is known.
    #[must_use]
    pub fn line(&self) -> String {
        match (&self.file, self.line) {
            (Some(file), Some(line)) => format!("{}, defined at {file}:{line}", self.said),
            _ => self.said.clone(),
        }
    }
}

/// What `arch.poll` says of a call that carries a capability outside
/// its places (docs/flow.md, "Only here", over a capability).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct CapabilityBreak {
    /// The capability, by its name: `http`.
    #[serde(default)]
    pub capability: String,
    #[serde(default)]
    pub title: String,
    /// What is called, to show.
    #[serde(default)]
    pub shown: String,
    #[serde(default)]
    pub only_in: Vec<String>,
    /// The door or the package's name it goes out by.
    #[serde(default)]
    pub door: String,
    /// How drift knows the call carries it, in words.
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub holds: bool,
    #[serde(default, rename = "use")]
    pub uses: Vec<Use>,
    #[serde(default)]
    pub unrecorded_package: Option<String>,
    /// Of a place where the door is named and not called
    /// (docs/capabilities.md, "Mentions of a door"): what kind of
    /// mention it is. None of a call.
    #[serde(default)]
    pub mention: Option<String>,
}

impl CapabilityBreak {
    /// What is done with what is named, as the break says it: "is
    /// called here" of a call, and of a mention what its kind says.
    fn done(&self) -> &'static str {
        match self.mention.as_deref() {
            Some("door") => "is named here",
            Some("holder" | "member") => "is handed on here",
            Some("made") => "is made here",
            Some("imported") => "is imported here",
            Some("loaded") => "is taken in here",
            Some("hidden") => "hides what it reaches here",
            _ => "is called here",
        }
    }

    /// The three lines `drift check` says under such a break:
    /// `breaks:`, `why:` and `use:`.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let breaks = match &self.unrecorded_package {
            Some(package) => format!(
                "unrecorded package {package}: .drift/effects.lock does not say what it does"
            ),
            None => format!(
                "{} ({}): {} {}, outside {}",
                self.capability,
                self.title,
                self.shown,
                self.done(),
                self.only_in.join(", ")
            ),
        };
        let uses = if self.unrecorded_package.is_some() {
            "run drift capabilities sync, and sign off what it writes".to_owned()
        } else {
            self.uses
                .iter()
                .map(Use::line)
                .collect::<Vec<_>>()
                .join("; or ")
        };
        let mut lines = vec![format!("breaks: {breaks}"), format!("why:    {}", self.why)];
        if !uses.is_empty() {
            lines.push(format!("use:    {uses}"));
        }
        lines
    }
}

impl Broken {
    /// What it is known by: its own fingerprint, or its path's.
    pub fn fingerprint(&self) -> Option<String> {
        self.fingerprint
            .clone()
            .or_else(|| self.path.fingerprint.clone())
    }

    /// Whether it is one the gate would block on: drift is sure of it and
    /// nobody accepted it.
    pub fn blocks(&self) -> bool {
        !self.uncertain && !self.accepted
    }

    fn identity(&self) -> String {
        format!(
            "{}\n{}",
            self.requirement,
            self.fingerprint()
                .unwrap_or_else(|| format!("{}:{}", self.file, self.at.line))
        )
    }
}

/// What `progress` says under a problem at `at` in `file` (from the
/// folder's root): for a call that carries a capability where it may
/// not be, the `breaks:`, `why:` and `use:` lines; nothing for any other.
#[must_use]
pub fn capability_lines(progress: &Progress, file: &str, at: Place) -> Vec<String> {
    progress
        .broken
        .iter()
        .filter(|broken| {
            broken.file == file && broken.at.line == at.line && broken.at.column == at.column
        })
        .find_map(|broken| broken.capability.as_ref())
        .map(CapabilityBreak::lines)
        .unwrap_or_default()
}

/// How a check is getting on, and, once it is done, what it found.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Progress {
    pub done: bool,
    #[serde(default)]
    pub cancelled: bool,
    #[serde(default)]
    pub files: u64,
    #[serde(default)]
    pub read: u64,
    #[serde(default)]
    pub requirements: Vec<Requirement>,
    #[serde(default)]
    pub broken: Vec<Broken>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub problems: Vec<String>,
}

/// Whether `text`, a folder's own rules, requires anything: has a
/// `[[require]]` that is not a comment.
pub fn requires(text: &str) -> bool {
    text.lines()
        .any(|line| line.trim_start().starts_with("[[require]]"))
}

/// What the status line says of a check that is done: how many rules are
/// broken and the first, or `None` if none is.
pub fn summary(progress: &Progress) -> Option<String> {
    let broken: Vec<&Requirement> = progress
        .requirements
        .iter()
        .filter(|r| r.broken > 0)
        .collect();
    let first = broken.first()?;
    let count = if broken.len() == 1 {
        "1 rule violated".to_owned()
    } else {
        format!("{} rules violated", broken.len())
    };
    Some(format!("{count}: {}", first.name))
}

/// What the rules list says over its rows: how the folder's rules stand.
pub fn standing(progress: &Progress) -> String {
    let broken: Vec<&Requirement> = progress
        .requirements
        .iter()
        .filter(|r| r.broken > 0)
        .collect();
    let places: u64 = broken.iter().map(|r| r.broken).sum();
    let all = progress.requirements.len();
    if all == 0 {
        return "This folder requires nothing yet.".to_owned();
    }
    if broken.is_empty() {
        return if all == 1 {
            "The 1 rule holds: nothing violates it.".to_owned()
        } else {
            format!("All {all} rules hold: nothing violates one.")
        };
    }
    format!(
        "{} of {all} {} violated, in {places} {}.",
        broken.len(),
        if all == 1 { "rule is" } else { "rules are" },
        if places == 1 { "place" } else { "places" }
    )
}

/// What a requirement's row says beside it.
pub fn standing_of(requirement: &Requirement) -> String {
    match requirement.broken {
        0 => "holds".to_owned(),
        1 => format!("1 {} violates it", requirement.breaks(false)),
        many => format!("{many} {} violate it", requirement.breaks(true)),
    }
}

/// What breaks a rule in `progress` that did not in `before`: only what
/// drift is sure of and nobody accepted.
pub fn newly_broken<'a>(progress: &'a Progress, before: Option<&Progress>) -> Vec<&'a Broken> {
    let had: Vec<String> = before
        .map(|before| {
            before
                .broken
                .iter()
                .filter(|broken| broken.blocks())
                .map(Broken::identity)
                .collect()
        })
        .unwrap_or_default();
    progress
        .broken
        .iter()
        .filter(|broken| broken.blocks() && !had.contains(&broken.identity()))
        .collect()
}

/// What is said in the status line once a check is done, given the check
/// before: a break that is new as it appears, with what is said at the
/// place, and the last one going. What is accepted, and what drift is not
/// sure of, is not news.
pub fn news(progress: &Progress, before: Option<&Progress>) -> Option<String> {
    let new = newly_broken(progress, before);
    if let Some(first) = new.first() {
        let more = match new.len() {
            1 => String::new(),
            many => format!(" (and {} more)", many - 1),
        };
        return Some(format!(
            "Violates {}: {}:{}{more}",
            first.requirement,
            first.file,
            first.at.line + 1
        ));
    }
    let blocks = |progress: &Progress| progress.broken.iter().any(Broken::blocks);
    let had = before.is_some_and(blocks);
    (had && !blocks(progress)).then(|| "No rule is violated now".to_owned())
}

/// A row of the list of what is broken.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub title: String,
    pub detail: String,
    pub file: String,
    pub at: Place,
}

/// What is broken, as a list shows it: the requirement, then where and
/// what is said there.
pub fn rows(progress: &Progress) -> Vec<Row> {
    progress
        .broken
        .iter()
        .filter(|broken| !broken.accepted)
        .map(|broken| {
            let prefix = format!("{}: ", broken.requirement);
            let said = broken.said.strip_prefix(&prefix).unwrap_or(&broken.said);
            Row {
                title: broken.requirement.clone(),
                detail: format!(
                    "{}:{}   {said}{}",
                    broken.file,
                    broken.at.line + 1,
                    if broken.uncertain {
                        "   (not sure)"
                    } else {
                        ""
                    }
                ),
                file: broken.file.clone(),
                at: broken.at,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::tests::path;

    #[test]
    fn approved_location_stays_inside_the_project() {
        let mut sample = Use {
            file: Some("src/http.rs".into()),
            line: Some(2),
            ..Use::default()
        };
        assert_eq!(sample.location(), Some(("src/http.rs", 1)));
        for invalid in [
            "../outside",
            "/outside",
            "C:/elsewhere",
            "src/../outside",
            "",
        ] {
            sample.file = Some(invalid.into());
            assert_eq!(sample.location(), None);
        }
    }

    fn broken(requirement: &str, fingerprint: &str) -> Broken {
        let mut path = path("search", &[], "SQL");
        path.fingerprint = Some(fingerprint.into());
        Broken {
            requirement: requirement.into(),
            through: Some("auth".into()),
            by: None,
            uncertain: false,
            accepted: false,
            fingerprint: Some(fingerprint.into()),
            calls: None,
            callee: None,
            shown: None,
            only_in: Vec::new(),
            capability: None,
            said: format!(
                "{requirement}: Flask request data at app.py:7 reaches here by calls, passing no auth"
            ),
            file: "store/db.py".into(),
            at: Place {
                line: 1,
                column: 4,
                ..Place::default()
            },
            path,
        }
    }

    fn progress(broken: Vec<Broken>) -> Progress {
        Progress {
            done: true,
            requirements: vec![
                Requirement {
                    name: "Logins are checked".into(),
                    from: "request".into(),
                    to: "sql".into(),
                    through: Some("auth".into()),
                    broken: broken.len() as u64,
                    ..Requirement::default()
                },
                Requirement {
                    name: "No eval".into(),
                    from: "*".into(),
                    to: "eval".into(),
                    through: None,
                    broken: 0,
                    ..Requirement::default()
                },
            ],
            broken,
            ..Progress::default()
        }
    }

    #[test]
    fn a_folder_requires_something_only_with_a_require_table() {
        assert!(requires(
            "[[mark]]\nname = \"x\"\n\n  [[require]]\nname = \"y\""
        ));
        assert!(!requires("# [[require]]\n[[mark]]"));
    }

    #[test]
    fn what_a_requirement_says_and_how_the_rules_stand() {
        let checked = progress(vec![broken("Logins are checked", "a")]);
        assert_eq!(
            checked.requirements[0].said(),
            "Paths from request to sql pass auth"
        );
        assert_eq!(
            checked.requirements[1].said(),
            "No path from any source to eval"
        );
        assert_eq!(
            summary(&checked).as_deref(),
            Some("1 rule violated: Logins are checked")
        );
        assert_eq!(standing(&checked), "1 of 2 rules are violated, in 1 place.");
        assert_eq!(standing_of(&checked.requirements[1]), "holds");
        assert_eq!(summary(&progress(vec![])), None);
        assert_eq!(
            standing(&progress(vec![])),
            "All 2 rules hold: nothing violates one."
        );
    }

    #[test]
    fn a_new_break_is_said_and_so_is_the_last_one_going() {
        let before = progress(vec![broken("Logins are checked", "a")]);
        let now = progress(vec![
            broken("Logins are checked", "a"),
            broken("Logins are checked", "b"),
        ]);
        assert_eq!(newly_broken(&now, Some(&before)).len(), 1);
        assert_eq!(
            news(&now, Some(&before)).as_deref(),
            Some("Violates Logins are checked: store/db.py:2")
        );
        assert_eq!(news(&before, Some(&before)), None);
        assert_eq!(
            news(&progress(vec![]), Some(&before)).as_deref(),
            Some("No rule is violated now")
        );
    }

    #[test]
    fn a_row_says_where_without_the_requirement_twice() {
        let rows = rows(&progress(vec![broken("Logins are checked", "a")]));
        assert_eq!(rows[0].title, "Logins are checked");
        assert_eq!(
            rows[0].detail,
            "store/db.py:2   Flask request data at app.py:7 reaches here by calls, passing no auth"
        );
    }

    #[test]
    fn a_door_named_and_not_called_says_so() {
        let mut named = CapabilityBreak {
            capability: "http".into(),
            title: "HTTP calls".into(),
            shown: "KEPT".into(),
            only_in: vec!["app/net.py::request".into()],
            why: "http.client.HTTPSConnection is named here and not called".into(),
            mention: Some("door".into()),
            ..CapabilityBreak::default()
        };
        assert_eq!(
            named.lines()[0],
            "breaks: http (HTTP calls): KEPT is named here, outside app/net.py::request"
        );
        // A call says what it always said.
        named.mention = None;
        assert_eq!(
            named.lines()[0],
            "breaks: http (HTTP calls): KEPT is called here, outside app/net.py::request"
        );
    }
}
