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

use crate::flow::{Path, Place};

/// When a folder's rules are checked again as it is typed in: a moment
/// after the typing stops, and not put off for longer than `LONGEST_MS`
/// while it does not stop.
pub const QUIET_MS: u64 = 500;
/// The longest a change waits to be checked.
pub const LONGEST_MS: u64 = 4000;

/// A requirement, and how many paths break it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Requirement {
    pub name: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub through: Option<String>,
    #[serde(default)]
    pub broken: u64,
}

impl Requirement {
    /// What it requires, in a few words.
    pub fn said(&self) -> String {
        let from = if self.from == "*" {
            "any source"
        } else {
            &self.from
        };
        let to = if self.to == "*" { "any sink" } else { &self.to };
        match &self.through {
            Some(through) => format!("every path from {from} to {to} passes {through}"),
            None => format!("no path from {from} to {to}"),
        }
    }
}

/// A path that breaks a requirement, at its sink.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Broken {
    pub requirement: String,
    #[serde(default)]
    pub through: Option<String>,
    #[serde(default)]
    pub said: String,
    pub file: String,
    pub at: Place,
    pub path: Path,
}

impl Broken {
    fn identity(&self) -> String {
        format!(
            "{}\n{}",
            self.requirement,
            self.path
                .fingerprint
                .clone()
                .unwrap_or_else(|| format!("{}:{}", self.file, self.at.line))
        )
    }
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
        "1 architecture rule broken".to_owned()
    } else {
        format!("{} architecture rules broken", broken.len())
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
    let paths: u64 = broken.iter().map(|r| r.broken).sum();
    let all = progress.requirements.len();
    if all == 0 {
        return "This folder requires nothing yet.".to_owned();
    }
    if broken.is_empty() {
        return if all == 1 {
            "The 1 rule holds: no path breaks it.".to_owned()
        } else {
            format!("All {all} rules hold: no path breaks one.")
        };
    }
    format!(
        "{} of {all} {} broken, by {paths} {}.",
        broken.len(),
        if all == 1 { "rule is" } else { "rules are" },
        if paths == 1 { "path" } else { "paths" }
    )
}

/// What a requirement's row says beside it.
pub fn standing_of(requirement: &Requirement) -> String {
    match requirement.broken {
        0 => "holds".to_owned(),
        1 => "1 path breaks it".to_owned(),
        many => format!("{many} paths break it"),
    }
}

/// What breaks a rule in `progress` that did not in `before`.
pub fn newly_broken<'a>(progress: &'a Progress, before: Option<&Progress>) -> Vec<&'a Broken> {
    let had: Vec<String> = before
        .map(|before| before.broken.iter().map(Broken::identity).collect())
        .unwrap_or_default();
    progress
        .broken
        .iter()
        .filter(|broken| !had.contains(&broken.identity()))
        .collect()
}

/// What is said in the status line once a check is done, given the check
/// before: a break that is new as it appears, and the last one going.
pub fn news(progress: &Progress, before: Option<&Progress>) -> Option<String> {
    let new = newly_broken(progress, before);
    if let Some(first) = new.first() {
        let more = match new.len() {
            1 => String::new(),
            many => format!(" (and {} more)", many - 1),
        };
        return Some(format!(
            "Breaks {}: {}:{}{more}",
            first.requirement,
            first.file,
            first.at.line + 1
        ));
    }
    let had = before.is_some_and(|before| !before.broken.is_empty());
    (had && progress.broken.is_empty()).then(|| "No architecture rule is broken now".to_owned())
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
        .map(|broken| {
            let prefix = format!("{}: ", broken.requirement);
            let said = broken.said.strip_prefix(&prefix).unwrap_or(&broken.said);
            Row {
                title: broken.requirement.clone(),
                detail: format!("{}:{}   {said}", broken.file, broken.at.line + 1),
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

    fn broken(requirement: &str, fingerprint: &str) -> Broken {
        let mut path = path("search", &[], "SQL");
        path.fingerprint = Some(fingerprint.into());
        Broken {
            requirement: requirement.into(),
            through: Some("auth".into()),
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
                },
                Requirement {
                    name: "No eval".into(),
                    from: "*".into(),
                    to: "eval".into(),
                    through: None,
                    broken: 0,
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
            "every path from request to sql passes auth"
        );
        assert_eq!(
            checked.requirements[1].said(),
            "no path from any source to eval"
        );
        assert_eq!(
            summary(&checked).as_deref(),
            Some("1 architecture rule broken: Logins are checked")
        );
        assert_eq!(standing(&checked), "1 of 2 rules are broken, by 1 path.");
        assert_eq!(standing_of(&checked.requirements[1]), "holds");
        assert_eq!(summary(&progress(vec![])), None);
        assert_eq!(
            standing(&progress(vec![])),
            "All 2 rules hold: no path breaks one."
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
            Some("Breaks Logins are checked: store/db.py:2")
        );
        assert_eq!(news(&before, Some(&before)), None);
        assert_eq!(
            news(&progress(vec![]), Some(&before)).as_deref(),
            Some("No architecture rule is broken now")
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
}
