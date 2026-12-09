//! What breaks an assertion, as the gate reports it: the requirement
//! and what it says, where it breaks, each step of the path there with
//! its line of code, and the fingerprint it is known by from one check
//! to the next.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::accepted::Accepted;

/// How a break stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// New, or not compared with anything, and not accepted: it blocks.
    Blocking,
    /// Broken at the base as well: it does not block.
    Existing,
    /// Accepted in `.drift/accepted.toml`: it does not block.
    Accepted,
}

/// One step of the way to a break, lines and columns from 1.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Step {
    /// `source`, `calls`, `returns`, `encloses`, `sink`, or `site` (a
    /// break at one place, with no path to it).
    pub kind: String,
    /// The file, from the checked folder.
    pub file: String,
    /// Where it is.
    pub line: u64,
    /// Where on the line, in UTF-16 units from 1.
    pub column: u64,
    /// The rule a source or a sink is found by.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// The function it is in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
    /// For a hop, the function it goes on to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// Its line of code as the checked tree has it, without the space
    /// around it.
    pub code: String,
}

/// The one way a requirement's mark is to be passed, when it is tied
/// to one definition.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Sanctioned {
    /// What to call.
    pub name: String,
    /// The mark.
    pub mark: String,
    /// Where it is defined, from the checked folder.
    pub file: String,
    /// Its line, from 1.
    pub line: u64,
}

/// What breaks a requirement.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Break {
    /// The requirement's name.
    pub requirement: String,
    /// What the requirement says to say where it is broken, if it says.
    pub message: Option<String>,
    /// What the engine says of it there.
    pub said: String,
    /// What it is known by from one check to the next.
    pub fingerprint: String,
    /// How it stands.
    pub status: Status,
    /// Where it breaks: a path's sink, or the place itself.
    pub file: String,
    /// The line, from 1.
    pub line: u64,
    /// The column, from 1, in UTF-16 units.
    pub column: u64,
    /// Where it ends.
    pub end_line: u64,
    /// Where it ends on its line.
    pub end_column: u64,
    /// The way there, step by step; one step for a place with no path.
    pub steps: Vec<Step>,
    /// The way the requirement sanctions, if it names one.
    pub sanctioned: Option<Sanctioned>,
    /// Who accepted it, when, and why, if anyone did.
    pub accepted: Option<Accepted>,
}

/// FNV-1a, 64 bits: the same from one build to the next and on every
/// machine.
pub(crate) fn fnv(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn word(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}

/// The fingerprint of `broken`, as `arch.poll` gives it: the engine's
/// own when it says one; otherwise made here from the requirement and
/// the path's fingerprint (the rule at each end and the functions it
/// goes through, not where any of it is); and, for what has no path,
/// from the requirement and what names the place, not its line.
#[must_use]
pub fn fingerprint(broken: &Value) -> String {
    if let Some(own) = broken["fingerprint"].as_str().filter(|own| !own.is_empty()) {
        return own.to_string();
    }
    let mut said = word(&broken["requirement"]).to_string();
    let path = &broken["path"];
    if let Some(of_path) = path["fingerprint"].as_str() {
        let _ = write!(said, "\n{of_path}");
    } else if path.is_object() {
        let _ = write!(
            said,
            "\n{}\n{}#{}\n{}",
            word(&path["source"]["rule"]),
            word(&path["source"]["file"]),
            word(&path["source"]["function"]),
            word(&path["sink"]["rule"]),
        );
        for hop in path["hops"].as_array().into_iter().flatten() {
            let _ = write!(
                said,
                "\n{}{}#{}",
                word(&hop["kind"]),
                word(&hop["to_file"]),
                word(&hop["to"])
            );
        }
        let _ = write!(
            said,
            "\n={}#{}",
            word(&path["sink"]["file"]),
            word(&path["sink"]["function"])
        );
    } else {
        // A place with no path to it: what names it, not where it is.
        for key in ["file", "function", "callee", "calls", "rule", "kind"] {
            let _ = write!(said, "\n{key}={}", word(&broken[key]));
        }
    }
    format!("{:016x}", fnv(&said))
}

/// The files of a checked folder, each read once, for the lines of
/// code the steps are on.
pub struct Texts<'a> {
    root: &'a Path,
    read: HashMap<String, Option<String>>,
}

impl<'a> Texts<'a> {
    /// Reads from `root`.
    #[must_use]
    pub fn new(root: &'a Path) -> Self {
        Self {
            root,
            read: HashMap::new(),
        }
    }

    /// Line `line` (from 0) of `file`, without the space around it.
    fn line(&mut self, file: &str, line: u64) -> Option<String> {
        let text = self
            .read
            .entry(file.to_string())
            .or_insert_with(|| fs::read_to_string(self.root.join(file)).ok());
        let line = usize::try_from(line).ok()?;
        text.as_deref()?
            .lines()
            .nth(line)
            .map(|line| line.trim().to_string())
    }
}

fn at(value: &Value, key: &str) -> u64 {
    value[key].as_u64().unwrap_or(0)
}

fn optional(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

fn step(kind: &str, end: &Value, texts: &mut Texts<'_>) -> Step {
    let file = word(&end["file"]).to_string();
    let line = at(&end["at"], "line");
    let code = texts
        .line(&file, line)
        .unwrap_or_else(|| word(&end["text"]).to_string());
    Step {
        kind: kind.to_string(),
        line: line + 1,
        column: at(&end["at"], "column") + 1,
        rule: optional(&end["rule"]),
        function: optional(&end["function"]),
        to: optional(&end["to"]),
        file,
        code,
    }
}

impl Break {
    /// `broken`, as `arch.poll` gives it, read with the lines of code
    /// from `texts`. It blocks until it is said otherwise.
    #[must_use]
    pub fn read(broken: &Value, message: Option<String>, texts: &mut Texts<'_>) -> Self {
        let path = &broken["path"];
        let mut steps = Vec::new();
        if path.is_object() {
            steps.push(step("source", &path["source"], texts));
            for hop in path["hops"].as_array().into_iter().flatten() {
                steps.push(step(word(&hop["kind"]), hop, texts));
            }
            steps.push(step("sink", &path["sink"], texts));
        } else {
            steps.push(step("site", broken, texts));
        }
        let place = &broken["at"];
        Self {
            requirement: word(&broken["requirement"]).to_string(),
            message,
            said: word(&broken["said"]).to_string(),
            fingerprint: fingerprint(broken),
            status: Status::Blocking,
            file: word(&broken["file"]).to_string(),
            line: at(place, "line") + 1,
            column: at(place, "column") + 1,
            end_line: at(place, "end_line") + 1,
            end_column: at(place, "end_column") + 1,
            steps,
            sanctioned: None,
            accepted: None,
        }
    }

    /// Whether it, or any step of the way to it, is in one of `files`
    /// (from the checked folder).
    #[must_use]
    pub fn touches(&self, files: &[String]) -> bool {
        files
            .iter()
            .any(|file| *file == self.file || self.steps.iter().any(|step| step.file == *file))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_engines_fingerprint_is_taken_when_it_says_one() {
        let broken = json!({"requirement": "R", "fingerprint": "00112233aabbccdd",
                            "path": {"fingerprint": "ffff"}});
        assert_eq!(fingerprint(&broken), "00112233aabbccdd");
    }

    #[test]
    fn without_it_the_requirement_and_the_path_make_one_and_lines_do_not() {
        let one = json!({"requirement": "R", "at": {"line": 3}, "path": {"fingerprint": "ffff"}});
        let moved = json!({"requirement": "R", "at": {"line": 9}, "path": {"fingerprint": "ffff"}});
        let other = json!({"requirement": "S", "at": {"line": 3}, "path": {"fingerprint": "ffff"}});
        assert_eq!(fingerprint(&one), fingerprint(&moved));
        assert_ne!(fingerprint(&one), fingerprint(&other));
        assert_eq!(fingerprint(&one).len(), 16);
        // A place with no path: by what names it.
        let site = json!({"requirement": "Only here", "file": "a.py", "function": "f",
                          "callee": "AES.new", "at": {"line": 1}});
        let site_moved = json!({"requirement": "Only here", "file": "a.py", "function": "f",
                                "callee": "AES.new", "at": {"line": 7}});
        assert_eq!(fingerprint(&site), fingerprint(&site_moved));
    }
}
