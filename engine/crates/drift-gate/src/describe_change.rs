//! What changed between two versions of the files a seal is over, in
//! words: a requirement taken out, an `only_in` widened, a break
//! accepted, an owner added. Each line is marked `weaker` (the gate
//! holds less than it did: what a person sealing should read first),
//! `stronger` (it holds more), or `other`.
//!
//! It is a pure function of the files' text, read by the engine's own
//! readers ([`drift_flow::Project`], [`crate::accepted`],
//! [`crate::owners`]). Where the direction of a change cannot be told
//! from the text (a `through` that names another mark), it is said as
//! weaker: the mark is what a person is to look at, not a proof.

use drift_flow::{Bounds, By, Look, Project, Requirement, Rule, names_rule};
use serde::Serialize;

use crate::accepted::{ACCEPTED, Accepted, AcceptedFile};
use crate::owners::{self, OWNERS};

/// Where a folder's assertions are.
const FLOW: &str = ".drift/flow.toml";

/// Which way a change moves what the gate holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// The gate holds less.
    Weaker,
    /// The gate holds more.
    Stronger,
    /// Neither, or nothing the gate goes by.
    Other,
}

impl Effect {
    /// The word a report writes.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Weaker => "weaker",
            Self::Stronger => "stronger",
            Self::Other => "other",
        }
    }
}

/// One thing that changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Change {
    /// The file it is in: `.drift/flow.toml`.
    pub file: &'static str,
    /// Which way it moves what the gate holds.
    pub effect: Effect,
    /// What changed, in words.
    pub said: String,
}

impl Change {
    /// The change on a line: the file, the words, and the mark.
    #[must_use]
    pub fn line(&self) -> String {
        format!("{}: {} ({})", self.file, self.said, self.effect.word())
    }
}

/// The three files as some tree has them; None where it has none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Texts<'a> {
    /// `.drift/flow.toml`.
    pub flow: Option<&'a str>,
    /// `.drift/accepted.toml`.
    pub accepted: Option<&'a str>,
    /// `.drift/owners`.
    pub owners: Option<&'a str>,
}

struct Changes(Vec<Change>);

impl Changes {
    fn say(&mut self, file: &'static str, effect: Effect, said: String) {
        self.0.push(Change { file, effect, said });
    }
}

/// What `requirement` requires, in a sentence.
#[must_use]
pub fn sentence(requirement: &Requirement) -> String {
    if let Some(calls) = &requirement.calls {
        return format!(
            "calls of \"{calls}\" are made only in {}",
            requirement.only_in.join(", ")
        );
    }
    let by = if requirement.by == By::Value {
        " by value"
    } else {
        ""
    };
    match (&requirement.through, requirement.from.is_empty()) {
        (Some(through), true) => format!(
            "every call of \"{}\" is handed what passed \"{through}\"{by}",
            requirement.to
        ),
        (Some(through), false) => format!(
            "every path from \"{}\" to \"{}\" passes \"{through}\"{by}",
            requirement.from, requirement.to
        ),
        (None, true) => format!("no call of \"{}\" is made", requirement.to),
        (None, false) => format!(
            "no path goes from \"{}\" to \"{}\"",
            requirement.from, requirement.to
        ),
    }
}

fn requirement_changed(before: &Requirement, after: &Requirement, changes: &mut Changes) {
    let name = &after.name;
    let mut say = |effect: Effect, said: String| {
        changes.say(FLOW, effect, format!("requirement \"{name}\" {said}"));
    };
    if before.calls.is_some() != after.calls.is_some() {
        say(
            Effect::Weaker,
            format!(
                "changed in kind: it said {}; it now says {}",
                sentence(before),
                sentence(after)
            ),
        );
        return;
    }
    if before.calls != after.calls {
        say(
            Effect::Weaker,
            format!(
                "changed: the calls it is about were \"{}\" and are now \"{}\"",
                before.calls.as_deref().unwrap_or(""),
                after.calls.as_deref().unwrap_or("")
            ),
        );
    }
    let added: Vec<&str> = after
        .only_in
        .iter()
        .filter(|place| !before.only_in.contains(place))
        .map(String::as_str)
        .collect();
    let removed: Vec<&str> = before
        .only_in
        .iter()
        .filter(|place| !after.only_in.contains(place))
        .map(String::as_str)
        .collect();
    if !added.is_empty() {
        say(
            Effect::Weaker,
            format!(
                "only_in widened: the calls are now allowed in {} too",
                added.join(", ")
            ),
        );
    }
    if !removed.is_empty() {
        say(
            Effect::Stronger,
            format!(
                "only_in narrowed: the calls are no longer allowed in {}",
                removed.join(", ")
            ),
        );
    }
    if before.from != after.from {
        match (before.from.is_empty(), after.from.is_empty()) {
            (false, true) => say(
                Effect::Stronger,
                format!(
                    "from taken out (it was \"{}\"): it now holds every call of \"{}\"",
                    before.from, after.to
                ),
            ),
            (true, false) => say(
                Effect::Weaker,
                format!(
                    "from added: it held every call of \"{}\" and now holds only paths from \"{}\"",
                    before.to, after.from
                ),
            ),
            _ => say(
                Effect::Weaker,
                format!(
                    "from changed from \"{}\" to \"{}\"",
                    before.from, after.from
                ),
            ),
        }
    }
    if before.to != after.to {
        say(
            Effect::Weaker,
            format!("to changed from \"{}\" to \"{}\"", before.to, after.to),
        );
    }
    match (&before.through, &after.through) {
        (was, now) if was == now => {}
        (Some(was), Some(now)) => say(
            Effect::Weaker,
            format!("through changed from \"{was}\" to \"{now}\""),
        ),
        (None, Some(now)) => say(
            Effect::Weaker,
            format!("through added: no path was allowed, and now one that passes \"{now}\" is"),
        ),
        (Some(was), None) => say(
            Effect::Stronger,
            format!(
                "through taken out (it was \"{was}\"): no path is allowed now, passing it or not"
            ),
        ),
        (None, None) => {}
    }
    match (before.by, after.by) {
        (By::Value, By::Call) => say(
            Effect::Weaker,
            "by changed from value to call: a call of the mark anywhere above now passes, whether \
             or not it made what is handed on"
                .to_string(),
        ),
        (By::Call, By::Value) => say(
            Effect::Stronger,
            "by changed from call to value: the mark must now have made what is handed on"
                .to_string(),
        ),
        _ => {}
    }
    if before.message != after.message {
        say(Effect::Other, "message changed".to_string());
    }
}

/// Whether any of `requirements` names the rule by `word`.
fn named(
    requirements: &[&Requirement],
    rule: &Rule,
    word: impl Fn(&Requirement) -> Option<&str>,
) -> bool {
    requirements.iter().any(|requirement| {
        word(requirement).is_some_and(|word| names_rule(word, &rule.name, &rule.kind))
    })
}

/// Which of a rule's words differ between two versions of it.
fn rule_keys(before: &Rule, after: &Rule) -> String {
    let mut keys = Vec::new();
    if before.kind != after.kind {
        keys.push("kind");
    }
    if before.symbols != after.symbols {
        keys.push("symbols");
    }
    if before.query != after.query {
        keys.push("query");
    }
    if before.defined != after.defined {
        keys.push("defined");
    }
    if before.framework != after.framework {
        keys.push("framework");
    }
    if before.argument != after.argument {
        keys.push("argument");
    }
    if before.builds != after.builds {
        keys.push("builds");
    }
    keys.join(", ")
}

fn rules_changed(before: &Project, after: &Project, changes: &mut Changes) {
    let requirements: Vec<&Requirement> = before
        .requirements()
        .iter()
        .chain(after.requirements())
        .collect();
    let through = |rule: &Rule| named(&requirements, rule, |r| r.through.as_deref());
    let calls = |rule: &Rule| named(&requirements, rule, |r| r.calls.as_deref());
    let ends = |what: &str, rule: &Rule| {
        named(&requirements, rule, |r| {
            if r.calls.is_some() {
                None
            } else if what == "source" {
                Some(r.from.as_str()).filter(|from| !from.is_empty())
            } else {
                Some(r.to.as_str())
            }
        })
    };
    let was: Vec<_> = before.rules().collect();
    let is: Vec<_> = after.rules().collect();
    let same = |a: &(&str, Option<&str>, &Rule), b: &(&str, Option<&str>, &Rule)| {
        a.0 == b.0 && a.1 == b.1 && a.2.name == b.2.name
    };
    let called = |what: &str, language: Option<&str>, rule: &Rule| match language {
        Some(language) => format!("{what} \"{}\" ({language})", rule.name),
        None => format!("{what} \"{}\"", rule.name),
    };
    for now in &is {
        let (what, language, rule) = *now;
        match was.iter().find(|old| same(old, now)) {
            None => {
                let (effect, why) = if what == "mark" {
                    if through(rule) {
                        (
                            Effect::Weaker,
                            ": a requirement's through names it, so more now passes",
                        )
                    } else if calls(rule) {
                        (
                            Effect::Stronger,
                            ": a requirement is about its calls, so more calls are held",
                        )
                    } else {
                        (Effect::Other, "")
                    }
                } else if ends(what, rule) {
                    (
                        Effect::Stronger,
                        ": a requirement names it, so more is held",
                    )
                } else {
                    (Effect::Other, "")
                };
                changes.say(
                    FLOW,
                    effect,
                    format!("{} added{why}", called(what, language, rule)),
                );
            }
            Some(old) if old.2 != rule => {
                let is_named = if what == "mark" {
                    through(rule) || calls(rule) || through(old.2) || calls(old.2)
                } else {
                    ends(what, rule) || ends(what, old.2)
                };
                let (effect, why) = if is_named {
                    (
                        Effect::Weaker,
                        "; a requirement names it, so what is held changed",
                    )
                } else {
                    (Effect::Other, "")
                };
                changes.say(
                    FLOW,
                    effect,
                    format!(
                        "{} changed ({}){why}",
                        called(what, language, rule),
                        rule_keys(old.2, rule)
                    ),
                );
            }
            Some(_) => {}
        }
    }
    for old in &was {
        let (what, language, rule) = *old;
        if is.iter().any(|now| same(old, now)) {
            continue;
        }
        let (effect, why) = if what == "mark" {
            if calls(rule) {
                (
                    Effect::Weaker,
                    ": a requirement is about its calls, so fewer calls are held",
                )
            } else if through(rule) {
                (
                    Effect::Stronger,
                    ": a requirement's through names it, so less now passes",
                )
            } else {
                (Effect::Other, "")
            }
        } else if ends(what, rule) {
            (Effect::Weaker, ": a requirement names it, so less is held")
        } else {
            (Effect::Other, "")
        };
        changes.say(
            FLOW,
            effect,
            format!("{} taken out{why}", called(what, language, rule)),
        );
    }
}

fn look_changed(before: Look, after: Look, changes: &mut Changes) {
    let usual = Bounds::default();
    let (was, is) = (before.over(usual), after.over(usual));
    for (bound, was, is) in [
        ("depth", was.depth, is.depth),
        ("returns", was.returns, is.returns),
        ("each", was.each, is.each),
        ("limit", was.limit, is.limit),
    ] {
        if is < was {
            changes.say(
                FLOW,
                Effect::Weaker,
                format!("[look] {bound} lowered from {was} to {is}: a check looks less far"),
            );
        } else if is > was {
            changes.say(
                FLOW,
                Effect::Stronger,
                format!("[look] {bound} raised from {was} to {is}: a check looks further"),
            );
        }
    }
    if before.servers != after.servers {
        changes.say(FLOW, Effect::Other, "[look] servers changed".to_string());
    }
}

fn flow_changed(before: Option<&str>, after: Option<&str>, changes: &mut Changes) {
    if before == after {
        return;
    }
    let count = changes.0.len();
    let is = match Project::parse(after.unwrap_or("")) {
        Ok(project) => project,
        Err(why) => {
            changes.say(
                FLOW,
                Effect::Weaker,
                format!("cannot be read as it is now, so what changed cannot be said: {why}"),
            );
            return;
        }
    };
    let was = Project::parse(before.unwrap_or("")).unwrap_or_else(|why| {
        changes.say(
            FLOW,
            Effect::Other,
            format!("could not be read as it was sealed ({why}): all it says now is new"),
        );
        Project::default()
    });
    for requirement in is.requirements() {
        match was
            .requirements()
            .iter()
            .find(|old| old.name == requirement.name)
        {
            None => changes.say(
                FLOW,
                Effect::Stronger,
                format!(
                    "requirement \"{}\" added: {}",
                    requirement.name,
                    sentence(requirement)
                ),
            ),
            Some(old) => requirement_changed(old, requirement, changes),
        }
    }
    for old in was.requirements() {
        if !is.requirements().iter().any(|now| now.name == old.name) {
            changes.say(
                FLOW,
                Effect::Weaker,
                format!("requirement \"{}\" ({}) taken out", old.name, sentence(old)),
            );
        }
    }
    rules_changed(&was, &is, changes);
    for rule in is.disable() {
        if !was.disable().contains(rule) {
            changes.say(
                FLOW,
                Effect::Weaker,
                format!("rule \"{rule}\" added to disable: it is switched off"),
            );
        }
    }
    for rule in was.disable() {
        if !is.disable().contains(rule) {
            changes.say(
                FLOW,
                Effect::Stronger,
                format!("rule \"{rule}\" taken out of disable: it is switched on again"),
            );
        }
    }
    match (was.tests(), is.tests()) {
        (true, false) => changes.say(
            FLOW,
            Effect::Weaker,
            "tests switched off: test files are no longer looked through".to_string(),
        ),
        (false, true) => changes.say(
            FLOW,
            Effect::Stronger,
            "tests switched on: test files are looked through too".to_string(),
        ),
        _ => {}
    }
    look_changed(was.look(), is.look(), changes);
    if changes.0.len() == count {
        changes.say(FLOW, Effect::Other, layout(before, after));
    }
}

/// What to say of a file whose text changed and whose meaning did not.
fn layout(before: Option<&str>, after: Option<&str>) -> String {
    match (before, after) {
        (None, _) => "added, and it says nothing the gate goes by".to_string(),
        (_, None) => "taken out; it said nothing the gate goes by".to_string(),
        _ => "changed only in comments or layout".to_string(),
    }
}

/// An accepted break on a line: what it breaks, where, who, and why.
fn accepted_said(accepted: &Accepted) -> String {
    let mut said = format!("break {}", accepted.fingerprint);
    if let Some(requirement) = &accepted.requirement {
        said.push_str(&format!(" of \"{requirement}\""));
    }
    if let Some(place) = &accepted.place {
        said.push_str(&format!(" at {place}"));
    }
    said
}

fn accepted_changed(before: Option<&str>, after: Option<&str>, changes: &mut Changes) {
    if before == after {
        return;
    }
    let count = changes.0.len();
    let is = match AcceptedFile::parse(after.unwrap_or("")) {
        Ok(file) => file,
        Err(why) => {
            changes.say(
                ACCEPTED,
                Effect::Weaker,
                format!("cannot be read as it is now, so what changed cannot be said: {why}"),
            );
            return;
        }
    };
    let was = AcceptedFile::parse(before.unwrap_or("")).unwrap_or_else(|why| {
        changes.say(
            ACCEPTED,
            Effect::Other,
            format!("could not be read as it was sealed ({why}): all it accepts now is new"),
        );
        AcceptedFile::default()
    });
    for accepted in is.all() {
        match was.get(&accepted.fingerprint) {
            None => changes.say(
                ACCEPTED,
                Effect::Weaker,
                format!(
                    "{} accepted by {}: {}",
                    accepted_said(accepted),
                    accepted.by.as_deref().unwrap_or("no one named"),
                    accepted.why.as_deref().unwrap_or("no reason given")
                ),
            ),
            Some(old) if old != accepted => changes.say(
                ACCEPTED,
                Effect::Other,
                format!(
                    "{}: what is written of it changed (still accepted)",
                    accepted_said(accepted)
                ),
            ),
            Some(_) => {}
        }
    }
    for old in was.all() {
        if is.get(&old.fingerprint).is_none() {
            changes.say(
                ACCEPTED,
                Effect::Stronger,
                format!("{} no longer accepted: it blocks again", accepted_said(old)),
            );
        }
    }
    if changes.0.len() == count {
        changes.say(ACCEPTED, Effect::Other, layout(before, after));
    }
}

fn owners_changed(before: Option<&str>, after: Option<&str>, changes: &mut Changes) {
    if before == after {
        return;
    }
    let count = changes.0.len();
    let was = owners::parse(before.unwrap_or(""));
    let is = owners::parse(after.unwrap_or(""));
    if before.is_some() && after.is_none() {
        changes.say(
            OWNERS,
            Effect::Weaker,
            "taken out: the folder's assertions would no longer be sealed at all".to_string(),
        );
    }
    for owner in &is {
        if !was.contains(owner) {
            changes.say(
                OWNERS,
                Effect::Weaker,
                format!(
                    "owner {} added ({} ...{}): their key can seal from the next commit on",
                    owner.identity,
                    owner.keytype,
                    tail(&owner.key)
                ),
            );
        }
    }
    for owner in &was {
        if !is.contains(owner) {
            changes.say(
                OWNERS,
                Effect::Stronger,
                format!(
                    "owner {} taken out ({} ...{})",
                    owner.identity,
                    owner.keytype,
                    tail(&owner.key)
                ),
            );
        }
    }
    if changes.0.len() == count {
        changes.say(
            OWNERS,
            Effect::Other,
            "changed in its options, comments or layout: read it".to_string(),
        );
    }
}

/// The end of a key, enough to tell two apart.
fn tail(key: &str) -> &str {
    let from = key.len().saturating_sub(12);
    key.get(from..).unwrap_or(key)
}

/// What changed from `before` to `after`, the assertions first, then
/// what is accepted, then the owners.
#[must_use]
pub fn describe(before: &Texts<'_>, after: &Texts<'_>) -> Vec<Change> {
    let mut changes = Changes(Vec::new());
    flow_changed(before.flow, after.flow, &mut changes);
    accepted_changed(before.accepted, after.accepted, &mut changes);
    owners_changed(before.owners, after.owners, &mut changes);
    changes.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIORfN30gfaGWCjQqvpBRIP0p+cl3vhDpNROJP8Xd7QIl";

    const RULES: &str = r#"
[[mark]]
name = "Login check"
kind = "auth"
symbols = ["require_login"]

[[require]]
name = "Logins are checked"
from = "request"
to = "sql"
through = "auth"
message = "call require_login first"

[[require]]
name = "One way to encrypt"
calls = "cipher"
only_in = ["app/security/crypto.py"]
"#;

    fn flow(before: &str, after: &str) -> Vec<String> {
        describe(
            &Texts {
                flow: Some(before),
                ..Texts::default()
            },
            &Texts {
                flow: Some(after),
                ..Texts::default()
            },
        )
        .iter()
        .map(Change::line)
        .collect()
    }

    /// The one line a change makes, without the file's name.
    fn one(before: &str, after: &str) -> String {
        let lines = flow(before, after);
        assert_eq!(lines.len(), 1, "{lines:#?}");
        lines[0]
            .strip_prefix(".drift/flow.toml: ")
            .unwrap()
            .to_string()
    }

    #[test]
    fn nothing_changed_says_nothing_and_a_comment_says_so() {
        assert!(flow(RULES, RULES).is_empty());
        assert_eq!(
            one(RULES, &format!("# a word\n{RULES}")),
            "changed only in comments or layout (other)"
        );
    }

    #[test]
    fn a_requirement_taken_out_is_weaker_and_one_added_is_stronger() {
        let without = RULES.split("[[require]]\nname = \"One way").next().unwrap();
        assert_eq!(
            one(RULES, without),
            "requirement \"One way to encrypt\" (calls of \"cipher\" are made only in \
             app/security/crypto.py) taken out (weaker)"
        );
        assert_eq!(
            one(without, RULES),
            "requirement \"One way to encrypt\" added: calls of \"cipher\" are made only in \
             app/security/crypto.py (stronger)"
        );
        let none = RULES.split("[[require]]").next().unwrap();
        let lines = flow(RULES, none);
        assert_eq!(lines.len(), 2, "{lines:#?}");
        assert!(
            lines[0].contains(
                "requirement \"Logins are checked\" (every path from \"request\" to \"sql\" \
                 passes \"auth\") taken out (weaker)"
            ),
            "{lines:#?}"
        );
    }

    #[test]
    fn only_in_widened_is_weaker_and_narrowed_is_stronger() {
        let wide = RULES.replace(
            "[\"app/security/crypto.py\"]",
            "[\"app/security/crypto.py\", \"app/**\"]",
        );
        assert_eq!(
            one(RULES, &wide),
            "requirement \"One way to encrypt\" only_in widened: the calls are now allowed in \
             app/** too (weaker)"
        );
        assert_eq!(
            one(&wide, RULES),
            "requirement \"One way to encrypt\" only_in narrowed: the calls are no longer allowed \
             in app/** (stronger)"
        );
        let moved = RULES.replace("app/security/crypto.py", "lib/crypto.py");
        let lines = flow(RULES, &moved);
        assert_eq!(lines.len(), 2, "{lines:#?}");
        assert!(lines[0].ends_with("(weaker)") && lines[1].ends_with("(stronger)"));
        let other = RULES.replace("calls = \"cipher\"", "calls = \"token\"");
        assert!(one(RULES, &other).ends_with("were \"cipher\" and are now \"token\" (weaker)"));
    }

    #[test]
    fn through_and_by_and_the_ends_say_which_way_they_moved() {
        let other = RULES.replace("through = \"auth\"", "through = \"noop\"");
        assert_eq!(
            one(RULES, &other),
            "requirement \"Logins are checked\" through changed from \"auth\" to \"noop\" (weaker)"
        );
        let none = RULES.replace("through = \"auth\"\n", "");
        assert!(one(RULES, &none).ends_with("(stronger)"));
        assert!(one(&none, RULES).contains("through added"));
        assert!(one(&none, RULES).ends_with("(weaker)"));

        let value = RULES.replace("through = \"auth\"", "through = \"auth\"\nby = \"value\"");
        assert!(
            one(&value, RULES)
                .starts_with("requirement \"Logins are checked\" by changed from value to call")
        );
        assert!(one(&value, RULES).ends_with("(weaker)"));
        assert!(one(RULES, &value).ends_with("(stronger)"));

        let every = RULES.replace("from = \"request\"\n", "");
        assert!(one(RULES, &every).ends_with("(stronger)"));
        assert!(one(&every, RULES).ends_with("(weaker)"));
        let to = RULES.replace("to = \"sql\"", "to = \"command\"");
        assert_eq!(
            one(RULES, &to),
            "requirement \"Logins are checked\" to changed from \"sql\" to \"command\" (weaker)"
        );
        let message = RULES.replace("call require_login first", "log in");
        assert_eq!(
            one(RULES, &message),
            "requirement \"Logins are checked\" message changed (other)"
        );
    }

    #[test]
    fn a_requirement_made_another_kind_is_said_whole() {
        let kind = RULES.replace(
            "from = \"request\"\nto = \"sql\"\nthrough = \"auth\"\n",
            "calls = \"auth\"\nonly_in = [\"**\"]\n",
        );
        let said = one(RULES, &kind);
        assert!(said.contains("changed in kind"), "{said}");
        assert!(said.ends_with("(weaker)"), "{said}");
    }

    #[test]
    fn a_mark_is_weighed_by_what_names_it() {
        let more = format!(
            "{RULES}\n[[mark]]\nname = \"Anything\"\nkind = \"auth\"\nsymbols = [\"noop\"]\n"
        );
        assert_eq!(
            one(RULES, &more),
            "mark \"Anything\" added: a requirement's through names it, so more now passes \
             (weaker)"
        );
        assert!(one(&more, RULES).ends_with("so less now passes (stronger)"));

        let cipher = format!(
            "{RULES}\n[[mark]]\nname = \"Ours\"\nkind = \"cipher\"\nsymbols = [\"seal\"]\n"
        );
        assert!(one(RULES, &cipher).ends_with("so more calls are held (stronger)"));
        assert!(one(&cipher, RULES).ends_with("so fewer calls are held (weaker)"));

        let aside =
            format!("{RULES}\n[[mark]]\nname = \"Aside\"\nkind = \"none\"\nsymbols = [\"x\"]\n");
        assert_eq!(one(RULES, &aside), "mark \"Aside\" added (other)");

        let changed = RULES.replace("[\"require_login\"]", "[\"require_login\", \"anything\"]");
        assert_eq!(
            one(RULES, &changed),
            "mark \"Login check\" changed (symbols); a requirement names it, so what is held \
             changed (weaker)"
        );
    }

    #[test]
    fn a_source_or_a_sink_is_weighed_by_what_names_it() {
        let sink =
            format!("{RULES}\n[[sink]]\nname = \"Our SQL\"\nkind = \"sql\"\nsymbols = [\"run\"]\n");
        assert!(one(RULES, &sink).ends_with("so more is held (stronger)"));
        assert_eq!(
            one(&sink, RULES),
            "sink \"Our SQL\" taken out: a requirement names it, so less is held (weaker)"
        );
        let source = format!(
            "{RULES}\n[[source]]\nname = \"Queue\"\nkind = \"queue\"\nsymbols = [\"take\"]\n\
             language = \"python\"\n"
        );
        assert_eq!(
            one(RULES, &source),
            "source \"Queue\" (python) added (other)"
        );
    }

    #[test]
    fn disable_tests_and_look_are_said() {
        let off = format!("disable = [\"SQL execution\"]\n{RULES}");
        assert_eq!(
            one(RULES, &off),
            "rule \"SQL execution\" added to disable: it is switched off (weaker)"
        );
        assert!(one(&off, RULES).ends_with("(stronger)"));
        let tests = format!("tests = true\n{RULES}");
        assert!(one(RULES, &tests).ends_with("(stronger)"));
        assert!(one(&tests, RULES).ends_with("(weaker)"));
        let usual = Bounds::default().depth;
        let near = format!("{RULES}\n[look]\ndepth = 1\n");
        assert_eq!(
            one(RULES, &near),
            format!("[look] depth lowered from {usual} to 1: a check looks less far (weaker)")
        );
        assert!(one(&near, RULES).ends_with("a check looks further (stronger)"));
        let servers = format!("{RULES}\n[look]\nservers = true\n");
        assert_eq!(one(RULES, &servers), "[look] servers changed (other)");
    }

    #[test]
    fn a_file_that_cannot_be_read_is_said_as_weaker() {
        let said = one(RULES, "[[require]\n");
        assert!(said.starts_with("cannot be read as it is now"), "{said}");
        assert!(said.ends_with("(weaker)"), "{said}");
    }

    #[test]
    fn everything_is_new_when_nothing_was_sealed() {
        let lines: Vec<String> = describe(
            &Texts::default(),
            &Texts {
                flow: Some(RULES),
                accepted: Some("# none yet\n"),
                owners: Some(&owners::line("ada@example.com", "ssh-ed25519", KEY)),
            },
        )
        .iter()
        .map(Change::line)
        .collect();
        assert_eq!(lines.len(), 5, "{lines:#?}");
        assert!(lines[0].contains("requirement \"Logins are checked\" added"));
        assert!(lines[2].contains("mark \"Login check\" added"));
        assert_eq!(
            lines[3],
            ".drift/accepted.toml: added, and it says nothing the gate goes by (other)"
        );
        assert!(
            lines[4].starts_with(".drift/owners: owner ada@example.com added (ssh-ed25519 ...")
        );
        assert!(lines[4].ends_with("(weaker)"));
    }

    #[test]
    fn accepted_breaks_are_said_with_what_and_why() {
        let one = "[[accepted]]\nfingerprint = \"abc\"\nrequirement = \"Logins are checked\"\n\
                   by = \"Ada\"\nwhy = \"search is public\"\nwhere = \"db.py:2\"\n";
        let changes = |before: Option<&str>, after: Option<&str>| -> Vec<String> {
            describe(
                &Texts {
                    accepted: before,
                    ..Texts::default()
                },
                &Texts {
                    accepted: after,
                    ..Texts::default()
                },
            )
            .iter()
            .map(Change::line)
            .collect()
        };
        assert_eq!(
            changes(None, Some(one)),
            [
                ".drift/accepted.toml: break abc of \"Logins are checked\" at db.py:2 accepted by \
              Ada: search is public (weaker)"
            ]
        );
        assert_eq!(
            changes(Some(one), None),
            [
                ".drift/accepted.toml: break abc of \"Logins are checked\" at db.py:2 no longer \
              accepted: it blocks again (stronger)"
            ]
        );
        let reworded = one.replace("search is public", "it is");
        assert!(changes(Some(one), Some(&reworded))[0].ends_with("(still accepted) (other)"));
        let bare = "[[accepted]]\nfingerprint = \"def\"\n";
        assert_eq!(
            changes(Some(one), Some(&format!("{one}\n{bare}")))[0],
            ".drift/accepted.toml: break def accepted by no one named: no reason given (weaker)"
        );
        assert!(changes(Some(one), Some("[[accepted]\n"))[0].ends_with("(weaker)"));
    }

    #[test]
    fn owners_added_and_taken_out_are_said() {
        let ada = owners::line("ada@example.com", "ssh-ed25519", KEY);
        let other = KEY.replace("IORf", "IXXX");
        let both = owners::with(&ada, "eve@example.com", "ssh-ed25519", &other);
        let changes = |before: Option<&str>, after: Option<&str>| -> Vec<Change> {
            describe(
                &Texts {
                    owners: before,
                    ..Texts::default()
                },
                &Texts {
                    owners: after,
                    ..Texts::default()
                },
            )
        };
        let added = changes(Some(&ada), Some(&both));
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].effect, Effect::Weaker);
        assert!(added[0].said.starts_with("owner eve@example.com added"));
        let removed = changes(Some(&both), Some(&ada));
        assert_eq!(removed[0].effect, Effect::Stronger);
        // The same name with another key is another owner.
        let swapped = changes(
            Some(&ada),
            Some(&owners::line("ada@example.com", "ssh-ed25519", &other)),
        );
        assert_eq!(swapped.len(), 2);
        assert_eq!(swapped[0].effect, Effect::Weaker);
        let gone = changes(Some(&ada), None);
        assert_eq!(gone[0].effect, Effect::Weaker);
        assert!(gone[0].said.starts_with("taken out"));
        assert_eq!(
            changes(Some(&ada), Some(&format!("# ours\n{ada}")))[0].effect,
            Effect::Other
        );
    }
}
