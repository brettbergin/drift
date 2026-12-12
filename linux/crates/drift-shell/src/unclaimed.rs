//! Unclaimed packages (docs/flow.md, "Unclaimed packages"), as the
//! Linux console shows them under Capabilities: the packages the folder
//! calls whose calls carry no capability but other network (a database
//! driver written in the language reaches only a socket), or none (a
//! cipher written in the language reaches no door), each with what drift
//! knows of it and the capabilities it could be claimed for; Claim (a
//! capability picked) and Dismiss. This is the part that is not drawing.
//!
//! A suggestion is nothing more: never a way, never counted, never
//! blocking. What is read here is the engine's (`flow.capabilities_poll`'s
//! `unclaimed` and `unclaimed_more`; `flow.capabilities_claim`; the
//! `dismiss_package` edit of `flow.config_edit`: docs/commands.md).

#![allow(
    missing_docs,
    reason = "the fields are the engine's answers, described in docs/commands.md"
)]

use serde::Deserialize;
use serde_json::{Value, json};

use crate::flow::Place;

/// The dot between the parts of a line.
const DOT: &str = "  \u{b7}  ";

/// What is said under the list: they are suggestions.
pub const SUGGESTIONS_ONLY: &str = "Packages no effect puts in a capability: suggestions, never counted, never blocking. Claim one for a capability, and its calls carry it from then on; Dismiss it, and it is not suggested again.";

fn count(n: u64, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// The constants of an algorithm or a wire protocol a package's own
/// files carry (`packs/constants.toml`): evidence of what it may do,
/// for a person, never a block.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct Evidence {
    /// The set's name: "SHA-256 round constants".
    #[serde(default)]
    pub set: String,
    /// The capability the set tells.
    #[serde(default)]
    pub capability: String,
    #[serde(default)]
    pub found: u64,
    #[serde(default)]
    pub needed: u64,
    #[serde(default)]
    pub of: u64,
    #[serde(default)]
    pub file: String,
    /// From 0.
    #[serde(default)]
    pub line: u64,
    /// "contains 64 of 64 SHA-256 round constants (sha/index.js:40)".
    #[serde(default)]
    pub said: String,
}

impl Evidence {
    /// "Evidence for hashing: contains 64 of 64 SHA-256 round
    /// constants (sha/index.js:40)".
    #[must_use]
    pub fn line(&self) -> String {
        if self.said.is_empty() {
            return String::new();
        }
        if self.capability.is_empty() {
            format!("Evidence: {}", self.said)
        } else {
            format!("Evidence for {}: {}", self.capability, self.said)
        }
    }
}

/// Each piece of evidence, a line each.
#[must_use]
pub fn evidence_lines(all: &[Evidence]) -> Vec<String> {
    all.iter()
        .map(Evidence::line)
        .filter(|line| !line.is_empty())
        .collect()
}

/// A capability a package could be claimed for.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct Could {
    #[serde(default)]
    pub capability: String,
    #[serde(default)]
    pub title: String,
    /// Its words the package's names say.
    #[serde(default)]
    pub words: Vec<String>,
    /// How many of its names say one.
    #[serde(default)]
    pub names: u64,
    /// The sets of constants that suggest it.
    #[serde(default)]
    pub constants: Vec<String>,
}

impl Could {
    /// "Database access (query, execute)".
    #[must_use]
    pub fn said(&self) -> String {
        let called = if self.title.is_empty() {
            &self.capability
        } else {
            &self.title
        };
        if self.words.is_empty() {
            called.clone()
        } else {
            format!("{called} ({})", self.words.join(", "))
        }
    }
}

/// Where a package is first called.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct FirstCall {
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub at: Place,
}

/// A package the census suggests claiming.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct Unclaimed {
    #[serde(default)]
    pub language: String,
    pub package: String,
    #[serde(default)]
    pub version: Option<String>,
    /// `socket` or `nothing`.
    #[serde(default)]
    pub reaches: String,
    /// What drift knows of it, in words.
    #[serde(default)]
    pub known: String,
    #[serde(default)]
    pub files: u64,
    #[serde(default)]
    pub calls: u64,
    /// The names of it the folder calls most.
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(default)]
    pub first: Option<FirstCall>,
    /// What it could be claimed for, the best first.
    #[serde(default)]
    pub could: Vec<Could>,
    /// The constants its own files carry that suggest it.
    #[serde(default)]
    pub constants: Vec<Evidence>,
}

impl Unclaimed {
    /// "pg 8.11.0".
    #[must_use]
    pub fn title(&self) -> String {
        match &self.version {
            Some(version) => format!("{} {version}", self.package),
            None => self.package.clone(),
        }
    }

    /// The line under its name: what drift knows, and how far it is
    /// called.
    #[must_use]
    pub fn detail(&self) -> String {
        let mut parts = vec![
            self.known.clone(),
            format!(
                "{}, {}",
                count(self.files, "file", "files"),
                count(self.calls, "call", "calls")
            ),
        ];
        if let Some(first) = &self.first {
            parts.push(format!("first at {}:{}", first.file, first.at.line + 1));
        }
        parts.join(DOT)
    }

    /// The constants its own files carry, a line each.
    #[must_use]
    pub fn evidence(&self) -> Vec<String> {
        evidence_lines(&self.constants)
    }

    /// "Could be: Database access (query), HTTP calls".
    #[must_use]
    pub fn could_said(&self) -> String {
        let could: Vec<String> = self.could.iter().map(Could::said).collect();
        format!("Could be: {}", could.join(", "))
    }
}

/// Reads the census's unclaimed packages; one that cannot be read is
/// left out.
#[must_use]
pub fn read(values: &[Value]) -> Vec<Unclaimed> {
    values
        .iter()
        .filter_map(|value| serde_json::from_value(value.clone()).ok())
        .collect()
}

/// The heading of the list: "Unclaimed packages: 2 and 3 more".
#[must_use]
pub fn heading(shown: usize, more: u64) -> String {
    let mut heading = format!(
        "Unclaimed packages: {}",
        count(shown as u64, "package", "packages")
    );
    if more > 0 {
        heading.push_str(&format!(" and {more} more"));
    }
    heading
}

/// What Claim asks of `flow.capabilities_claim`.
#[must_use]
pub fn claim_args(census: u64, package: &str, capability: &str) -> Value {
    json!({ "capabilities": census, "package": package, "capability": capability })
}

/// The edits Dismiss makes: the package among the `dismissed_packages`
/// of each capability it was suggested for.
#[must_use]
pub fn dismiss_edits(unclaimed: &Unclaimed) -> Vec<Value> {
    unclaimed
        .could
        .iter()
        .map(|could| {
            json!({
                "op": "dismiss_package",
                "capability": could.capability,
                "package": unclaimed.package,
            })
        })
        .collect()
}

/// What is said once one is claimed or dismissed.
#[must_use]
pub fn decided_said(claimed: Option<&str>, package: &str) -> String {
    match claimed {
        Some(capability) => format!(
            "{package} is claimed for {capability}: its calls carry it now. Taking the census again"
        ),
        None => format!("{package} is not suggested again. Taking the census again"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn driver() -> Unclaimed {
        read(&[json!({
            "language": "javascript", "package": "pg", "version": "8.11.0",
            "reaches": "socket", "known": "reaches only a socket",
            "files": 3, "calls": 7, "names": ["pg.Client"],
            "first": {"file": "store.js", "at": {"line": 4, "column": 2}},
            "could": [
                {"capability": "database", "title": "Database access", "words": ["query"], "names": 2, "claims": ["net"]},
                {"capability": "http", "title": "HTTP calls", "words": [], "names": 0},
            ],
            "suggested": true,
        })])
        .remove(0)
    }

    #[test]
    fn an_unclaimed_package_is_said_with_what_is_known_and_what_it_could_be() {
        let one = driver();
        assert_eq!(one.title(), "pg 8.11.0");
        assert_eq!(
            one.detail(),
            "reaches only a socket  \u{b7}  3 files, 7 calls  \u{b7}  first at store.js:5"
        );
        assert_eq!(
            one.could_said(),
            "Could be: Database access (query), HTTP calls"
        );
        assert_eq!(heading(1, 0), "Unclaimed packages: 1 package");
        assert_eq!(heading(5, 2), "Unclaimed packages: 5 packages and 2 more");
    }

    #[test]
    fn the_constants_it_carries_are_said_as_evidence() {
        let one = read(&[json!({
            "language": "javascript", "package": "tinysha", "version": "1.0.0",
            "reaches": "nothing", "known": "reaches no door: code of its own",
            "files": 1, "calls": 1, "names": ["tinysha.mix"],
            "could": [{"capability": "hashing", "title": "Hashing", "words": [], "names": 0,
                       "claims": [], "constants": ["SHA-256 round constants"]}],
            "constants": [{"set": "SHA-256 round constants", "capability": "hashing",
                           "found": 64, "needed": 16, "of": 64, "file": "tinysha/index.js",
                           "line": 3,
                           "said": "contains 64 of 64 SHA-256 round constants (tinysha/index.js:4)"}],
            "suggested": true,
        })])
        .remove(0);
        assert_eq!(one.could[0].constants, ["SHA-256 round constants"]);
        assert_eq!(
            one.evidence(),
            [
                "Evidence for hashing: contains 64 of 64 SHA-256 round constants (tinysha/index.js:4)"
            ]
        );
        assert!(driver().evidence().is_empty());
    }

    #[test]
    fn claim_and_dismiss_are_what_the_engine_takes() {
        let one = driver();
        assert_eq!(
            claim_args(4, "pg", "database"),
            json!({"capabilities": 4, "package": "pg", "capability": "database"})
        );
        assert_eq!(
            dismiss_edits(&one),
            [
                json!({"op": "dismiss_package", "capability": "database", "package": "pg"}),
                json!({"op": "dismiss_package", "capability": "http", "package": "pg"}),
            ]
        );
        assert_eq!(
            decided_said(Some("database"), "pg"),
            "pg is claimed for database: its calls carry it now. Taking the census again"
        );
        assert_eq!(
            decided_said(None, "pg"),
            "pg is not suggested again. Taking the census again"
        );
    }

    #[test]
    fn what_cannot_be_read_is_left_out() {
        assert!(read(&[json!({"version": 3})]).is_empty());
    }
}
