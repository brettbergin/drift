//! The Flow Console: everything that sets what Flow looks for in a
//! folder, shown as one thing in a tab and changed there (docs/flow.md,
//! "The configuration as one thing"). What is read is the engine's
//! `flow.config`; what is changed goes through `flow.config_edit`, which
//! writes `.drift/flow.toml` as text with its comments and order kept.
//! This is the part that is not drawing: what the answer says, how its
//! rules are grouped and counted, and the edits each control makes.

#![allow(
    missing_docs,
    reason = "the fields are the engine's answers, described in docs/flow.md and docs/commands.md"
)]

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::arch;
use crate::assertions;
use crate::flow::Path;

/// The console's tab: one to a window, as a window has one folder. A
/// number no document or Markdown preview has: previews count up from
/// `markdown::FIRST_NUMBER`, so this is among the numbers that are not a
/// document's, and never one of theirs.
pub const TAB: u64 = u64::MAX;

/// What its tab is called.
pub const TITLE: &str = "Flow Console";

/// Whether `tab` is the console's.
#[must_use]
pub fn is_console(tab: u64) -> bool {
    tab == TAB
}

/// How far a look goes.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Bounds {
    pub depth: u64,
    pub returns: u64,
    pub each: u64,
    pub limit: u64,
}

/// The bounds, by name, as `[look]` and the edits call them, with what a
/// person reads for each.
pub const BOUNDS: [(&str, &str, &str); 4] = [
    ("depth", "Depth", "Hops in a path"),
    (
        "returns",
        "Hand-backs",
        "Of those, hops that go back to a caller",
    ),
    (
        "each",
        "Paths per pair",
        "Paths kept from one source to one sink",
    ),
    ("limit", "Paths in all", "Paths kept in all"),
];

impl Bounds {
    /// The bound called `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> u64 {
        match name {
            "depth" => self.depth,
            "returns" => self.returns,
            "each" => self.each,
            "limit" => self.limit,
            _ => 0,
        }
    }

    /// The least a bound may be.
    #[must_use]
    pub fn least(name: &str) -> u64 {
        u64::from(matches!(name, "each" | "limit"))
    }
}

/// A source, a sink, or a mark, as `flow.config` gives it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Rule {
    #[serde(rename = "as")]
    pub what: String,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub framework: Option<String>,
    /// The pack it is of, or for a folder's rule the language it is for;
    /// None, every language.
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub symbols: Vec<String>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub defined: Option<Value>,
    /// For a sink: which argument of its calls is judged, from 0.
    #[serde(default)]
    pub argument: Option<u64>,
    /// For a sink: whether its calls build what they hand on.
    #[serde(default)]
    pub builds: bool,
    /// `pack` or `folder`.
    pub from: String,
    pub on: bool,
    #[serde(default)]
    pub overridden: bool,
    /// Of a family the packs once listed and no pack's rule is of any
    /// more: the capability it is read as. It has no symbols.
    #[serde(default)]
    pub capability: Option<String>,
}

impl Rule {
    /// Whether it is the folder's own, which the console can change.
    #[must_use]
    pub fn is_folders(&self) -> bool {
        self.from == "folder"
    }

    /// What its row says under its name: its kind, its framework, where
    /// it comes from, and what finds it.
    #[must_use]
    pub fn detail(&self) -> String {
        let mut parts = vec![self.kind.clone()];
        parts.extend(self.framework.clone());
        parts.push(if self.is_folders() {
            "this folder's".to_owned()
        } else {
            "the pack's".to_owned()
        });
        if self.overridden {
            parts.push("this folder's takes its place".to_owned());
        }
        if let Some(argument) = self.argument {
            parts.push(format!("judges argument {argument}"));
        }
        if self.builds {
            parts.push("builds".to_owned());
        }
        if let Some(capability) = &self.capability {
            parts.push(format!("read as the capability {capability}"));
        } else if !self.symbols.is_empty() {
            parts.push(self.symbols.join(", "));
        } else if self.query.is_some() {
            parts.push("by a query".to_owned());
        }
        parts.join("  \u{b7}  ")
    }

    /// The edit that puts it in the folder's rules, as it is, or as
    /// `changed` says.
    #[must_use]
    pub fn entry(&self) -> Value {
        let mut entry = json!({
            "name": self.name,
            "kind": self.kind,
            "symbols": self.symbols,
        });
        for (key, value) in [
            ("framework", &self.framework),
            ("language", &self.language),
            ("query", &self.query),
        ] {
            if let Some(value) = value {
                entry[key] = json!(value);
            }
        }
        if let Some(defined) = &self.defined {
            entry["defined"] = defined.clone();
        }
        if self.what == "sink" {
            if let Some(argument) = self.argument {
                entry["argument"] = json!(argument);
            }
            if self.builds {
                entry["builds"] = json!(true);
            }
        }
        entry
    }
}

/// A requirement of the folder's: an assertion, of any kind
/// ([`crate::assertions::Kind`]).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Requirement {
    pub name: String,
    /// The sources its paths are from. Empty: every call of its sinks,
    /// or it is about where calls are made.
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub through: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    /// How the mark is to be passed: `call` or `value`.
    #[serde(default)]
    pub by: Option<String>,
    /// The marks whose calls it is about (Only Here).
    #[serde(default)]
    pub calls: Option<String>,
    /// Where those calls may be made.
    #[serde(default)]
    pub only_in: Vec<String>,
    /// What it names that nothing is: it could never be broken.
    #[serde(default)]
    pub unknown: Vec<String>,
    /// The capability it holds to its places (`capability =`), if it is
    /// one over a capability: then it has no ends and no `calls`.
    #[serde(default)]
    pub capability: Option<String>,
    /// Whether a call of a package the lock does not name breaks it too.
    #[serde(default)]
    pub no_unrecorded: bool,
}

impl Requirement {
    /// Which kind of assertion it is.
    #[must_use]
    pub fn kind(&self) -> assertions::Kind {
        assertions::Kind::of(&self.from, self.through.as_deref(), self.calls.as_deref())
    }

    /// Whether its mark is passed only by what it made.
    #[must_use]
    pub fn by_value(&self) -> bool {
        self.by.as_deref() == Some("value")
    }

    /// It, as a sentence: "Paths from request to sql pass auth"
    /// ([`assertions::sentence`]); one over a capability, "Calls that
    /// carry http are made only in app/net/client.py::request".
    #[must_use]
    pub fn sentence(&self) -> String {
        if let Some(capability) = &self.capability {
            return crate::capabilities::held_sentence(capability, &self.only_in);
        }
        assertions::sentence(
            &self.from,
            &self.to,
            self.through.as_deref(),
            self.by_value(),
            self.calls.as_deref(),
            &self.only_in,
        )
    }

    /// The edit that writes it, called `was` before if it was another:
    /// one about where calls are made says `calls` and `only_in` alone;
    /// one with no `from` is every call of its sinks; `by` is said only
    /// when this says it, so that what the file has stays.
    #[must_use]
    pub fn edit(&self, was: Option<&str>) -> Value {
        let mut requirement = json!({"name": self.name});
        if let Some(calls) = &self.calls {
            requirement["calls"] = json!(calls);
            requirement["only_in"] = json!(self.only_in);
        } else {
            if !self.from.trim().is_empty() {
                requirement["from"] = json!(self.from);
            }
            requirement["to"] = json!(self.to);
            if let Some(through) = self.through.as_ref().filter(|word| !word.is_empty()) {
                requirement["through"] = json!(through);
            }
            if let Some(by) = &self.by {
                requirement["by"] = json!(by);
            }
        }
        if let Some(message) = self.message.as_ref().filter(|text| !text.trim().is_empty()) {
            requirement["message"] = json!(message.trim());
        }
        let mut edit = json!({"op": "require", "requirement": requirement});
        if let Some(was) = was.filter(|was| *was != self.name) {
            edit["was"] = json!(was);
        }
        edit
    }
}

/// One path something has been said of.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Reviewed {
    pub fingerprint: String,
    #[serde(default)]
    pub title: String,
    pub verdict: String,
    #[serde(default)]
    pub note: String,
}

/// What has been said of the folder's paths.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Reviews {
    #[serde(default)]
    pub fine: u64,
    #[serde(default)]
    pub fix: u64,
    #[serde(default)]
    pub paths: Vec<Reviewed>,
    #[serde(default)]
    pub problem: Option<String>,
}

/// What `flow.config` says.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Config {
    pub path: String,
    #[serde(default)]
    pub exists: bool,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub problem: Option<String>,
    #[serde(default)]
    pub disable: Vec<String>,
    #[serde(default)]
    pub tests: bool,
    /// Whether a look's calls are put to the language servers.
    #[serde(default)]
    pub servers: bool,
    pub look: Bounds,
    #[serde(default)]
    pub look_set: BTreeMap<String, u64>,
    pub usual: Bounds,
    pub most: Bounds,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub requirements: Vec<Requirement>,
    /// The capabilities the folder goes by: drift's, with the folder's
    /// own over them.
    #[serde(default)]
    pub capabilities: Vec<crate::capabilities::Defined>,
    #[serde(default)]
    pub reviews: Reviews,
    #[serde(default)]
    pub problems: Vec<String>,
}

/// The console's parts, down its side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Overview,
    Rules,
    Requirements,
    Capabilities,
    Reviews,
    Look,
}

impl Section {
    /// Every section, in the order the side lists them.
    pub const ALL: [Section; 6] = [
        Section::Overview,
        Section::Rules,
        Section::Requirements,
        Section::Capabilities,
        Section::Reviews,
        Section::Look,
    ];

    /// What the side calls it.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Section::Overview => "Overview",
            Section::Rules => "Sources & Sinks",
            Section::Requirements => "Rules",
            Section::Capabilities => "Capabilities",
            Section::Reviews => "Reviews",
            Section::Look => "Look",
        }
    }
}

/// A heading of the rules' list and the rules under it, by their index in
/// [`Config::rules`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// "python \u{b7} Sinks".
    pub title: String,
    /// The rules under it.
    pub rules: Vec<usize>,
}

/// Whether `rule` is one `filter` asks for: its name, kind, framework,
/// language, or a symbol holds it, case aside.
fn wanted(rule: &Rule, filter: &str) -> bool {
    let filter = filter.trim().to_lowercase();
    if filter.is_empty() {
        return true;
    }
    let holds = |text: &str| text.to_lowercase().contains(&filter);
    holds(&rule.name)
        || holds(&rule.kind)
        || rule.framework.as_deref().is_some_and(holds)
        || rule.language.as_deref().is_some_and(holds)
        || rule.symbols.iter().any(|symbol| holds(symbol))
}

fn plural(what: &str) -> &'static str {
    match what {
        "source" => "Sources",
        "sink" => "Sinks",
        _ => "Marks",
    }
}

impl Config {
    /// The names `disable` switches off that no rule has: left from a
    /// rule taken out, or misspelled.
    #[must_use]
    pub fn stray_disabled(&self) -> Vec<String> {
        self.disable
            .iter()
            .filter(|name| !self.rules.iter().any(|rule| &rule.name == *name))
            .cloned()
            .collect()
    }

    /// The packs that have rules, in order.
    #[must_use]
    pub fn languages(&self) -> Vec<String> {
        self.rules
            .iter()
            .filter(|rule| !rule.is_folders())
            .filter_map(|rule| rule.language.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// How many rules are switched on, and how many off.
    #[must_use]
    pub fn on_off(&self) -> (usize, usize) {
        let on = self.rules.iter().filter(|rule| rule.on).count();
        (on, self.rules.len() - on)
    }

    /// The rules `filter` asks for, under a heading for each: the
    /// folder's rules for every language first, then each language's,
    /// its sources, then its sinks, then its marks.
    #[must_use]
    pub fn groups(&self, filter: &str) -> Vec<Group> {
        let mut by: BTreeMap<(u8, String, u8), Vec<usize>> = BTreeMap::new();
        for (index, rule) in self.rules.iter().enumerate() {
            if !wanted(rule, filter) {
                continue;
            }
            let order = match rule.what.as_str() {
                "source" => 0,
                "sink" => 1,
                _ => 2,
            };
            let key = match &rule.language {
                None => (0, String::new(), order),
                Some(language) => (1, language.clone(), order),
            };
            by.entry(key).or_default().push(index);
        }
        by.into_iter()
            .map(|((_, language, _), rules)| {
                let what = plural(&self.rules[rules[0]].what);
                let title = if language.is_empty() {
                    format!("Every language \u{b7} {what}")
                } else {
                    format!("{language} \u{b7} {what}")
                };
                Group { title, rules }
            })
            .collect()
    }

    /// What a requirement's `from`, `to`, or `through` may name for rules
    /// `what` is (`source`, `sink`, `mark`): `*`, every kind, then every
    /// name, each once.
    #[must_use]
    pub fn words(&self, what: &str) -> Vec<String> {
        let of: Vec<&Rule> = self.rules.iter().filter(|rule| rule.what == what).collect();
        let kinds: BTreeSet<&str> = of.iter().map(|rule| rule.kind.as_str()).collect();
        let names: BTreeSet<&str> = of.iter().map(|rule| rule.name.as_str()).collect();
        let mut words = vec!["*".to_owned()];
        for word in kinds.into_iter().chain(names) {
            if !words.iter().any(|had| had == word) {
                words.push(word.to_owned());
            }
        }
        words
    }

    /// The kinds rules of `what` have, for a new rule's kind to be one of.
    #[must_use]
    pub fn kinds(&self, what: &str) -> Vec<String> {
        self.rules
            .iter()
            .filter(|rule| rule.what == what)
            .map(|rule| rule.kind.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Whether the folder's file says the bound called `name` itself.
    #[must_use]
    pub fn sets(&self, name: &str) -> bool {
        self.look_set.contains_key(name)
    }
}

/// How many of `paths` each rule starts or ends: by the rule's name.
#[must_use]
pub fn hits(paths: &[Path]) -> HashMap<String, usize> {
    let mut hits: HashMap<String, usize> = HashMap::new();
    for path in paths {
        *hits.entry(path.source.rule.clone()).or_default() += 1;
        if path.sink.rule != path.source.rule {
            *hits.entry(path.sink.rule.clone()).or_default() += 1;
        }
    }
    hits
}

/// The paths of the last check that break the requirement `name`.
#[must_use]
pub fn broken<'a>(checked: Option<&'a arch::Progress>, name: &str) -> Vec<&'a arch::Broken> {
    checked
        .map(|progress| {
            progress
                .broken
                .iter()
                .filter(|broken| broken.requirement == name)
                .collect()
        })
        .unwrap_or_default()
}

/// Whether the last look found a path of `fingerprint`: a review of one
/// it did not find may be of a path that is gone.
#[must_use]
pub fn found(paths: &[Path], fingerprint: &str) -> bool {
    paths
        .iter()
        .any(|path| path.fingerprint.as_deref() == Some(fingerprint))
}

/// Names typed with commas between them, each trimmed, none empty.
#[must_use]
pub fn names(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The edit that switches the rules called `name` on, or off.
#[must_use]
pub fn switch(name: &str, on: bool) -> Value {
    json!({"op": if on { "enable" } else { "disable" }, "name": name})
}

/// The edit that writes a folder's rule of `what`, called `was` before.
#[must_use]
pub fn put(what: &str, entry: Value, was: Option<&str>) -> Value {
    let mut edit = json!({"op": "put", "as": what, "rule": entry});
    if let Some(was) = was {
        edit["was"] = json!(was);
    }
    edit
}

/// The edit that takes a folder's rule out.
#[must_use]
pub fn remove(what: &str, name: &str) -> Value {
    json!({"op": "remove", "as": what, "name": name})
}

/// The edit that takes a requirement out.
#[must_use]
pub fn unrequire(name: &str) -> Value {
    json!({"op": "unrequire", "name": name})
}

/// The edit that sets a bound, or with None puts it back to the usual.
#[must_use]
pub fn look(bound: &str, value: Option<u64>) -> Value {
    json!({"op": "look", "bound": bound, "value": value})
}

/// The edit that says whether a look's calls are put to the language
/// servers.
#[must_use]
pub fn servers(on: bool) -> Value {
    json!({"op": "servers", "on": on})
}

/// The edit that says whether tests are looked through.
#[must_use]
pub fn tests(on: bool) -> Value {
    json!({"op": "tests", "value": on})
}

/// A name for a new rule of `what` that none of `config`'s has.
#[must_use]
pub fn new_name(config: &Config, what: &str) -> String {
    let base = match what {
        "source" => "New source",
        "sink" => "New sink",
        _ => "New mark",
    };
    let taken = |name: &str| config.rules.iter().any(|rule| rule.name == name);
    if !taken(base) {
        return base.to_owned();
    }
    (2..)
        .map(|n| format!("{base} {n}"))
        .find(|name| !taken(name))
        .unwrap_or_else(|| base.to_owned())
}

/// A name for a new requirement that none has.
#[must_use]
pub fn new_requirement_name(config: &Config) -> String {
    let taken = |name: &str| config.requirements.iter().any(|r| r.name == name);
    let base = "New rule";
    if !taken(base) {
        return base.to_owned();
    }
    (2..)
        .map(|n| format!("{base} {n}"))
        .find(|name| !taken(name))
        .unwrap_or_else(|| base.to_owned())
}

/// What the console's side says beside `section`: a count, if it has one.
#[must_use]
pub fn count(config: &Config, section: Section, checked: Option<&arch::Progress>) -> String {
    match section {
        Section::Overview => {
            if config.problem.is_some() || !config.problems.is_empty() {
                "!".to_owned()
            } else {
                String::new()
            }
        }
        Section::Rules => {
            let (on, off) = config.on_off();
            if off == 0 {
                on.to_string()
            } else {
                format!("{on} on, {off} off")
            }
        }
        Section::Requirements => assertions::side_count(config, checked),
        Section::Capabilities => crate::capabilities::side_count(config),
        Section::Reviews => config.reviews.paths.len().to_string(),
        Section::Look => {
            if config.look_set.is_empty() && !config.tests {
                "usual".to_owned()
            } else {
                "set".to_owned()
            }
        }
    }
}

/// Suggest a symbol, never a query, from one local call example.
/// Actual matches are decided by the selected pack during Try It.
#[must_use]
pub fn example_call(example: &str, general: bool) -> Option<String> {
    let example = example.trim();
    if example.len() > 2048 || example.contains(['\n', '\r']) {
        return None;
    }
    if let Some((_, args)) = example.split_once('(')
        && !args
            .strip_suffix(')')
            .is_some_and(|body| !body.contains(['(', ')', ';']))
    {
        return None;
    }
    let name = example
        .split_once('(')
        .map_or(example, |pair| pair.0)
        .trim();
    if !name.split('.').all(|part| {
        let mut chars = part.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    }) {
        return None;
    }
    if general && let Some((_, method)) = name.rsplit_once('.') {
        return Some(format!("*.{method}"));
    }
    Some(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guide_limits_examples_to_call_names() {
        assert_eq!(
            example_call("db.run_query(value)", false).as_deref(),
            Some("db.run_query")
        );
        assert_eq!(
            example_call("db.run_query(value)", true).as_deref(),
            Some("*.run_query")
        );
        assert_eq!(
            example_call("read_input()", true).as_deref(),
            Some("read_input")
        );
        for example in ["db.connect().run_query(q)", "a(b())", "a(x); b(y)", "a("] {
            assert_eq!(example_call(example, false), None);
        }
        assert_eq!(example_call("return a.b(value)", false), None);
    }

    fn config() -> Config {
        serde_json::from_value(json!({
            "path": "/f/.drift/flow.toml",
            "exists": true,
            "version": "00000000000000aa",
            "problem": null,
            "disable": ["Code evaluation"],
            "tests": false,
            "look": {"depth": 12, "returns": 1, "each": 3, "limit": 500},
            "look_set": {"depth": 12},
            "usual": {"depth": 8, "returns": 1, "each": 3, "limit": 500},
            "most": {"depth": 32, "returns": 32, "each": 20, "limit": 5000},
            "rules": [
                {"as": "source", "name": "Flask request data", "kind": "request", "framework": "flask",
                 "language": "python", "symbols": [], "query": "(x) @source", "defined": null,
                 "from": "pack", "on": true, "overridden": false},
                {"as": "sink", "name": "Code evaluation", "kind": "eval", "framework": null,
                 "language": "python", "symbols": ["eval"], "query": null, "defined": null,
                 "from": "pack", "on": false, "overridden": false},
                {"as": "sink", "name": "SQL execution", "kind": "sql", "framework": null,
                 "language": "go", "symbols": ["*.Query"], "query": null, "defined": null,
                 "from": "pack", "on": true, "overridden": true},
                {"as": "sink", "name": "Our shell", "kind": "command", "framework": null,
                 "language": null, "symbols": ["run_shell"], "query": null, "defined": null,
                 "from": "folder", "on": true, "overridden": false},
                {"as": "mark", "name": "Login check", "kind": "auth", "framework": null,
                 "language": null, "symbols": ["require_login"], "query": null, "defined": null,
                 "from": "folder", "on": true, "overridden": false}
            ],
            "requirements": [
                {"name": "Logins first", "from": "request", "to": "sql", "through": "auth",
                 "message": null, "unknown": []},
                {"name": "No eval", "from": "*", "to": "eval", "through": null, "message": null,
                 "unknown": []}
            ],
            "reviews": {"fine": 1, "fix": 0, "paths": [
                {"fingerprint": "abc", "title": "A to B", "verdict": "fine", "note": "ok"}
            ], "problem": null},
            "reviews_path": "/f/.drift/flow-reviews.toml",
            "problems": []
        }))
        .expect("a config")
    }

    #[test]
    fn the_console_has_a_tab_of_its_own() {
        assert!(is_console(TAB));
        assert!(crate::markdown::is_preview_number(TAB));
        assert!(!is_console(crate::markdown::FIRST_NUMBER));
    }

    #[test]
    fn rules_are_grouped_folders_first_then_by_language() {
        let config = config();
        let titles: Vec<String> = config.groups("").into_iter().map(|g| g.title).collect();
        assert_eq!(
            titles,
            [
                "Every language \u{b7} Sinks",
                "Every language \u{b7} Marks",
                "go \u{b7} Sinks",
                "python \u{b7} Sources",
                "python \u{b7} Sinks"
            ]
        );
        let found: Vec<usize> = config
            .groups("SHELL")
            .into_iter()
            .flat_map(|g| g.rules)
            .collect();
        assert_eq!(found, [3]);
        assert_eq!(config.groups("flask").len(), 1);
        assert_eq!(config.languages(), ["go", "python"]);
        assert_eq!(config.on_off(), (4, 1));
    }

    #[test]
    fn a_rule_says_where_it_comes_from() {
        let config = config();
        assert_eq!(
            config.rules[2].detail(),
            "sql  \u{b7}  the pack's  \u{b7}  this folder's takes its place  \u{b7}  *.Query"
        );
        assert_eq!(
            config.rules[0].detail(),
            "request  \u{b7}  flask  \u{b7}  the pack's  \u{b7}  by a query"
        );
        assert_eq!(
            config.rules[0].entry(),
            json!({"name": "Flask request data", "kind": "request", "symbols": [],
                   "framework": "flask", "language": "python", "query": "(x) @source"})
        );
    }

    #[test]
    fn requirements_read_as_sentences() {
        let config = config();
        assert_eq!(
            config.requirements[0].sentence(),
            "Paths from request to sql pass auth"
        );
        assert_eq!(
            config.requirements[1].sentence(),
            "No path from any source to eval"
        );
        let mut changed = config.requirements[0].clone();
        changed.name = "Logins checked".to_owned();
        changed.message = Some("  call require_login  ".to_owned());
        assert_eq!(
            changed.edit(Some("Logins first")),
            json!({"op": "require", "was": "Logins first", "requirement": {
                "name": "Logins checked", "from": "request", "to": "sql",
                "through": "auth", "message": "call require_login"}})
        );
        assert_eq!(
            config.requirements[1].edit(Some("No eval")),
            json!({"op": "require", "requirement": {"name": "No eval", "from": "*", "to": "eval"}})
        );
    }

    #[test]
    fn requirement_words_are_kinds_then_names() {
        let config = config();
        assert_eq!(
            config.words("sink"),
            [
                "*",
                "command",
                "eval",
                "sql",
                "Code evaluation",
                "Our shell",
                "SQL execution"
            ]
        );
        assert_eq!(config.words("mark"), ["*", "auth", "Login check"]);
        assert_eq!(config.kinds("source"), ["request"]);
    }

    #[test]
    fn the_side_counts_each_section() {
        let config = config();
        assert_eq!(count(&config, Section::Rules, None), "4 on, 1 off");
        assert_eq!(count(&config, Section::Requirements, None), "2");
        assert_eq!(count(&config, Section::Reviews, None), "1");
        assert_eq!(count(&config, Section::Look, None), "set");
        assert_eq!(count(&config, Section::Overview, None), "");
        assert!(config.sets("depth"));
        assert!(!config.sets("limit"));
    }

    #[test]
    fn edits_are_what_the_engine_takes() {
        assert_eq!(switch("X", false), json!({"op": "disable", "name": "X"}));
        assert_eq!(switch("X", true), json!({"op": "enable", "name": "X"}));
        assert_eq!(
            put("sink", json!({"name": "Y"}), Some("X")),
            json!({"op": "put", "as": "sink", "rule": {"name": "Y"}, "was": "X"})
        );
        assert_eq!(
            look("depth", None),
            json!({"op": "look", "bound": "depth", "value": null})
        );
        assert_eq!(tests(true), json!({"op": "tests", "value": true}));
        assert_eq!(names(" a, ,b ,c"), ["a", "b", "c"]);
        let config = config();
        assert_eq!(new_name(&config, "sink"), "New sink");
        assert_eq!(new_requirement_name(&config), "New rule");
    }

    #[test]
    fn hits_count_each_paths_ends() {
        let path = |source: &str, sink: &str| -> Path {
            serde_json::from_value(json!({
                "source": {"rule": source, "kind": "k", "file": "a", "at": {"line": 0, "column": 0, "end_line": 0, "end_column": 1}, "text": ""},
                "sink": {"rule": sink, "kind": "k", "file": "a", "at": {"line": 0, "column": 0, "end_line": 0, "end_column": 1}, "text": ""},
                "fingerprint": format!("{source}{sink}")
            }))
            .expect("a path")
        };
        let paths = [path("A", "B"), path("A", "C")];
        let hits = hits(&paths);
        assert_eq!(hits.get("A"), Some(&2));
        assert_eq!(hits.get("B"), Some(&1));
        assert!(found(&paths, "AB"));
        assert!(!found(&paths, "ZZ"));
    }

    #[test]
    fn a_sinks_argument_and_builds_are_said_and_written_back() {
        let rule: Rule = serde_json::from_value(json!({
            "as": "sink", "name": "SQL", "kind": "sql", "symbols": ["*.execute"],
            "argument": 0, "builds": true, "from": "pack", "on": true,
        }))
        .expect("a rule");
        assert!(rule.detail().contains("judges argument 0"));
        assert!(rule.detail().contains("builds"));
        assert_eq!(rule.entry()["argument"], json!(0));
        assert_eq!(rule.entry()["builds"], json!(true));
        let source = Rule {
            what: "source".to_owned(),
            argument: Some(1),
            ..rule
        };
        assert_eq!(source.entry().get("argument"), None);
        assert_eq!(servers(true), json!({"op": "servers", "on": true}));
    }

    #[test]
    fn names_switched_off_that_no_rule_has_are_found() {
        let config = Config {
            disable: vec!["SQL".to_owned(), "Gone".to_owned()],
            rules: vec![Rule {
                name: "SQL".to_owned(),
                ..Rule::default()
            }],
            ..Config::default()
        };
        assert_eq!(config.stray_disabled(), ["Gone"]);
    }
}
