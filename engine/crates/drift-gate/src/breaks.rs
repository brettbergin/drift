//! What breaks an assertion, as the gate reports it: the requirement
//! and what it says, where it breaks, each step of the path there with
//! its line of code, and the fingerprint it is known by from one check
//! to the next. A call made where it may not be (Only Here) is one
//! place, with what is called and where it may be; what drift could not
//! tell of is not sure, and never blocks.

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
    /// drift could not tell whether it is broken (the engine's
    /// `uncertain`): it never blocks, and is reported apart.
    NotSure,
}

/// One step of the way to a break, lines and columns from 1.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Step {
    /// `source`, `calls`, `returns`, `encloses`, `sink`; `origin`
    /// (where what a sink is handed is from, for a requirement of every
    /// call of the sink, which has no source); or `site` (a break at
    /// one place, with no path to it: a call made where it may not be).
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
    /// For a hop, the function it goes on to; for a call made where
    /// it may not be, what is called.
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

/// A call made outside the places a requirement lets it be made in
/// (Only Here).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OnlyHere {
    /// The marks the requirement is about, as it names them: a family
    /// (`cipher`), or a mark's name.
    pub calls: String,
    /// What is called, as it is written: `Fernet`, `AES.new`.
    pub callee: String,
    /// What is called with what it is sent to, to show: Ruby's
    /// `OpenSSL::Cipher.new`, whose `callee` is `new`. A break is
    /// known and paired by `callee`.
    pub shown: String,
    /// The places it may be made, as the requirement lists them.
    pub only_in: Vec<String>,
}

impl OnlyHere {
    /// The places, as a sentence lists them.
    #[must_use]
    pub fn places(&self) -> String {
        self.only_in.join(", ")
    }
}

/// A way to do a capability its requirement sanctions.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Use {
    /// The place, as `only_in` writes it: `app/net/client.py::request`.
    pub place: String,
    /// What to call, as code writes it: `app.net.client.request`.
    pub said: String,
    /// Where it is defined, from the checked folder, when it is found.
    pub file: Option<String>,
    /// Its line, from 1.
    pub line: Option<u64>,
}

impl Use {
    /// What to call, and where it is defined if that is known.
    #[must_use]
    pub fn line(&self) -> String {
        match (&self.file, self.line) {
            (Some(file), Some(line)) => format!("{}, defined at {file}:{line}", self.said),
            _ => self.said.clone(),
        }
    }
}

/// A call that carries a capability outside the places its requirement
/// lets it be (`capability =`, docs/capabilities.md).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CapabilityBreak {
    /// The capability, by its name: `http`.
    pub capability: String,
    /// Its title: `Calls out over HTTP`.
    pub title: String,
    /// The door of the runtime, or the package, it goes out by.
    pub door: String,
    /// How drift knows the call carries it.
    pub why: String,
    /// How the effect is known: `table`, `read`, `lock`, `declared`.
    pub origin: String,
    /// The package it is a call of, as `name@version` where the version
    /// is known.
    pub package: Option<String>,
    /// Whether drift holds the call to the requirement: sure of it, and
    /// of the package's effect (it blocks); otherwise it is not sure.
    pub holds: bool,
    /// The sanctioned ways to do it instead.
    #[serde(rename = "use")]
    pub uses: Vec<Use>,
    /// For a call of a package `.drift/effects.lock` does not name, where
    /// the requirement says `no_unrecorded`: the package.
    pub unrecorded_package: Option<String>,
    /// For a call that would break the requirement once a person
    /// confirmed what its package reaches (docs/capabilities.md,
    /// "Confirmed"): what to confirm, and what to run. It does not
    /// block.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unconfirmed: Option<Unconfirmed>,
    /// For a place where the door is named and not called, or may be
    /// hidden (docs/capabilities.md, "Mentions of a door"): what kind
    /// of mention it is (`door`, `holder`, `member`, `made`,
    /// `imported`, `loaded`, `hidden`). None of a call.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention: Option<String>,
}

/// What a call waits for before it blocks: a person's confirmation of
/// what drift read of its package.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Unconfirmed {
    /// The package, by the name it is imported by.
    pub package: String,
    /// The effects to confirm of it, by their exact names. Empty where
    /// what the call reaches is confirmed already, and the lock does
    /// not record the name called.
    pub effects: Vec<String>,
    /// Whether `.drift/effects.lock` records the name called.
    pub recorded: bool,
    /// What to run: `drift capabilities confirm pg db`.
    pub command: String,
}

impl Unconfirmed {
    fn read(said: &Value) -> Option<Self> {
        Some(Self {
            package: said["package"].as_str()?.to_string(),
            effects: said["effects"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|effect| effect.as_str().map(str::to_string))
                .collect(),
            recorded: said["recorded"].as_bool().unwrap_or(false),
            command: word(&said["command"]).to_string(),
        })
    }

    /// What would make the call break, and how: "would break 'http' if
    /// octokit net.http were confirmed: drift capabilities confirm
    /// octokit net.http".
    #[must_use]
    pub fn would(&self, capability: &str) -> String {
        if self.effects.is_empty() {
            format!(
                "would break '{capability}' once .drift/effects.lock records what it calls of \
                 {}: {}",
                self.package, self.command
            )
        } else {
            format!(
                "would break '{capability}' if {} {} were confirmed: {}",
                self.package,
                self.effects.join(" and "),
                self.command
            )
        }
    }
}

impl CapabilityBreak {
    fn read(said: &Value) -> Option<Self> {
        let capability = said["capability"].as_str()?.to_string();
        let package = said["package"]["name"]
            .as_str()
            .map(|name| match said["package"]["version"].as_str() {
                Some(version) => format!("{name}@{version}"),
                None => name.to_string(),
            });
        Some(Self {
            capability,
            title: word(&said["title"]).to_string(),
            door: word(&said["door"]).to_string(),
            why: word(&said["why"]).to_string(),
            origin: word(&said["origin"]).to_string(),
            package,
            holds: said["holds"].as_bool().unwrap_or(false),
            uses: said["use"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|way| Use {
                    place: word(&way["place"]).to_string(),
                    said: word(&way["said"]).to_string(),
                    file: optional(&way["file"]),
                    line: way["line"].as_u64(),
                })
                .collect(),
            unrecorded_package: optional(&said["unrecorded_package"]),
            unconfirmed: Unconfirmed::read(&said["unconfirmed"]),
            mention: optional(&said["mention"]),
        })
    }

    /// The line that says what it breaks: the capability, what is
    /// called, and where it may be.
    #[must_use]
    pub fn breaks(&self, shown: &str, places: &str) -> String {
        match &self.unrecorded_package {
            Some(package) => format!(
                "unrecorded package {package}: .drift/effects.lock does not say what it does"
            ),
            None => format!(
                "{} ({}): {shown} {}, outside {places}",
                self.capability,
                self.title,
                self.mention
                    .as_deref()
                    .and_then(drift_flow::MentionKind::of)
                    .map_or("is called here", drift_flow::MentionKind::done)
            ),
        }
    }

    /// The line that says what to do instead.
    #[must_use]
    pub fn uses_line(&self) -> String {
        if self.unrecorded_package.is_some() {
            return "run drift capabilities sync, and seal what it writes".to_string();
        }
        let ways: Vec<String> = self.uses.iter().map(Use::line).collect();
        ways.join("; or ")
    }
}

/// A dependency a manifest lists that `.drift/effects.lock` does not
/// record, where the folder holds new packages (docs/flow.md, New
/// packages).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PackageBreak {
    /// Its language, as the lock names it: `javascript`.
    pub language: String,
    /// Its name, as the lock names it: `left-pad`.
    pub name: String,
}

impl PackageBreak {
    fn read(said: &Value) -> Option<Self> {
        Some(Self {
            language: said["language"].as_str()?.to_string(),
            name: said["name"].as_str()?.to_string(),
        })
    }
}

/// A place a requirement seals that is not as it was when an owner
/// sealed it (docs/capabilities.md, "Sealing the way itself").
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WayBreak {
    /// The place, as the requirement writes it.
    pub place: String,
    /// The fingerprint it is held to; none where none has been taken.
    pub stored: Option<String>,
    /// The fingerprint of what is there now.
    pub now: String,
    /// Each definition of it there is now, as `file:line` (a file
    /// alone, for a place that is files).
    pub definitions: Vec<String>,
}

impl WayBreak {
    fn read(said: &Value) -> Option<Self> {
        let place = said["place"].as_str()?.to_string();
        let of_files = !place.contains("::");
        Some(Self {
            stored: optional(&said["stored"]),
            now: said["now"].as_str()?.to_string(),
            definitions: said["definitions"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|one| {
                    if of_files {
                        word(&one["file"]).to_string()
                    } else {
                        format!("{}:{}", word(&one["file"]), at(&one["at"], "line") + 1)
                    }
                })
                .collect(),
            place,
        })
    }
}

/// What breaks a requirement.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Break {
    /// Policy identity, confidence, reason, sanctioned example and one-based locations.
    pub evidence: Value,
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
    /// Whether drift could not tell (then it is `not_sure`, and does
    /// not block).
    pub uncertain: bool,
    /// How the requirement's mark was to be passed: `call` or `value`.
    pub by: String,
    /// For a call made where it may not be: what is called, of which
    /// marks, and where it may be. None for a path.
    pub only_here: Option<OnlyHere>,
    /// For a call that carries a capability where it may not be: the
    /// capability, why, and the ways to use. None otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capability: Option<CapabilityBreak>,
    /// For a dependency the lock does not record: which. None
    /// otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<PackageBreak>,
    /// For a sealed place that changed: which, and its fingerprints.
    /// None otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub way: Option<WayBreak>,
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
        let uncertain = broken["uncertain"].as_bool().unwrap_or(false);
        let only_here = broken["callee"].as_str().map(|callee| OnlyHere {
            calls: word(&broken["calls"]).to_string(),
            callee: callee.to_string(),
            shown: broken["shown"]
                .as_str()
                .filter(|shown| !shown.is_empty())
                .unwrap_or(callee)
                .to_string(),
            only_in: broken["only_in"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|place| place.as_str().map(str::to_string))
                .collect(),
        });
        let mut steps = Vec::new();
        if let Some(only_here) = &only_here {
            // The engine gives the call alone, at both ends of a path,
            // for what reads only paths: it is one place.
            let site = if path.is_object() {
                &path["sink"]
            } else {
                broken
            };
            let mut site = step("site", site, texts);
            site.rule = None;
            site.to = Some(only_here.shown.clone());
            steps.push(site);
        } else if broken["way"].is_object() {
            // A sealed place that changed: one place, what is there.
            steps.push(step("site", broken, texts));
        } else if path.is_object() {
            // With no source (every call of the sink), the path starts
            // where what the sink is handed is from.
            let source = &path["source"];
            let ruled = !word(&source["rule"]).is_empty();
            let hops = path["hops"].as_array().map_or(0, Vec::len);
            let same = source["file"] == path["sink"]["file"] && source["at"] == path["sink"]["at"];
            if ruled {
                steps.push(step("source", source, texts));
            } else if !uncertain && (hops > 0 || !same) {
                let mut origin = step("origin", source, texts);
                origin.rule = None;
                steps.push(origin);
            }
            for hop in path["hops"].as_array().into_iter().flatten() {
                steps.push(step(word(&hop["kind"]), hop, texts));
            }
            steps.push(step("sink", &path["sink"], texts));
        } else {
            steps.push(step("site", broken, texts));
        }
        let place = &broken["at"];
        Self {
            evidence: broken["evidence"].clone(),
            requirement: word(&broken["requirement"]).to_string(),
            message,
            said: word(&broken["said"]).to_string(),
            fingerprint: fingerprint(broken),
            status: if uncertain {
                Status::NotSure
            } else {
                Status::Blocking
            },
            uncertain,
            by: broken["by"].as_str().unwrap_or("call").to_string(),
            only_here,
            capability: CapabilityBreak::read(&broken["capability"]),
            package: PackageBreak::read(&broken["package"]),
            way: WayBreak::read(&broken["way"]),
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

    #[test]
    fn a_call_made_where_it_may_not_be_is_one_place_with_where_it_may() {
        let end = json!({"rule": "Fernet", "kind": "cipher", "file": "billing.py",
                         "function": "export", "at": {"line": 1, "column": 11},
                         "text": "return Fernet(key).encrypt(rows)"});
        let broken = json!({"requirement": "One way", "said": "One way: Fernet is called here",
                            "file": "billing.py", "at": {"line": 1, "column": 11},
                            "fingerprint": "00112233aabbccdd", "by": "call", "uncertain": false,
                            "calls": "cipher", "callee": "Fernet", "only_in": ["crypto.py"],
                            "path": {"source": end, "hops": [], "sink": end}});
        let root = std::env::temp_dir();
        let read = Break::read(&broken, None, &mut Texts::new(&root));
        assert_eq!(read.status, Status::Blocking);
        assert_eq!(read.fingerprint, "00112233aabbccdd");
        let only = read.only_here.expect("only here");
        assert_eq!(
            (only.calls.as_str(), only.callee.as_str()),
            ("cipher", "Fernet")
        );
        assert_eq!(only.only_in, ["crypto.py"]);
        assert_eq!(read.steps.len(), 1);
        assert_eq!(read.steps[0].kind, "site");
        assert_eq!(read.steps[0].to.as_deref(), Some("Fernet"));
        assert_eq!((read.steps[0].line, read.steps[0].column), (2, 12));
    }

    #[test]
    fn what_drift_could_not_tell_is_not_sure_and_a_sink_with_no_source_has_an_origin() {
        let sink = json!({"rule": "Datastore", "file": "app.py", "function": "flush",
                          "at": {"line": 21, "column": 8}, "text": "db.save(self.pending)"});
        let here = json!({"rule": "", "file": "app.py", "function": "flush",
                          "at": {"line": 21, "column": 8}, "text": "db.save(self.pending)"});
        let unsure = json!({"requirement": "Encrypted", "uncertain": true, "by": "value",
                            "file": "app.py", "at": {"line": 21, "column": 8},
                            "path": {"source": here, "hops": [], "sink": sink}});
        let root = std::env::temp_dir();
        let read = Break::read(&unsure, None, &mut Texts::new(&root));
        assert_eq!(read.status, Status::NotSure);
        assert!(read.uncertain);
        assert_eq!(read.by, "value");
        let kinds: Vec<&str> = read.steps.iter().map(|step| step.kind.as_str()).collect();
        assert_eq!(kinds, ["sink"]);
        // Sure of, it starts where what is handed is from.
        let from = json!({"rule": "", "file": "app.py", "function": "update",
                          "at": {"line": 11, "column": 4}, "text": "row = request.form"});
        let broken = json!({"requirement": "Encrypted", "uncertain": false, "by": "value",
                            "file": "app.py", "at": {"line": 12, "column": 4},
                            "path": {"source": from, "hops": [], "sink": sink}});
        let read = Break::read(&broken, None, &mut Texts::new(&root));
        assert_eq!(read.status, Status::Blocking);
        let kinds: Vec<&str> = read.steps.iter().map(|step| step.kind.as_str()).collect();
        assert_eq!(kinds, ["origin", "sink"]);
        assert_eq!(read.steps[0].rule, None);
    }
}
