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
/// Where what a folder's packages do is recorded.
const LOCK: &str = drift_flow::LOCK;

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
    /// `.drift/effects.lock`.
    pub lock: Option<&'a str>,
}

struct Changes(Vec<Change>);

impl Changes {
    fn say(&mut self, file: &'static str, effect: Effect, said: String) {
        self.0.push(Change { file, effect, said });
    }
}

pub(crate) fn authority(rule: &Requirement) -> String {
    let Some(auth) = &rule.authority else {
        return "mandatory, one owner".into();
    };
    let mut text = format!(
        "{} with {} approval{}",
        format!("{:?}", auth.mode).to_lowercase(),
        auth.approvals,
        if auth.approvals == 1 { "" } else { "s" }
    );
    if auth.separate {
        text.push_str(", separate changes");
    }
    for entry in &auth.delegates {
        if let Some((name, key)) = entry.trim().split_once(char::is_whitespace) {
            let digest = crate::seal::hash(Some(key.trim().as_bytes()));
            text.push_str(&format!(", delegate {name} (key text {})", &digest[..23]));
        }
    }
    text
}

/// What `requirement` requires, in a sentence.
#[must_use]
pub fn sentence(requirement: &Requirement) -> String {
    if let Some(capability) = &requirement.capability {
        let sealed: Vec<&str> = requirement
            .sealed
            .iter()
            .map(|entry| drift_flow::sealed_entry(entry).0)
            .collect();
        return format!(
            "{}what carries the capability \"{capability}\" is done only in {}{}{}{}{}",
            requirement
                .scope
                .as_ref()
                .map(|s| format!("in {s}, "))
                .unwrap_or_default(),
            requirement.only_in.join(", "),
            if requirement.no_unrecorded {
                ", and no package the lock does not record is called"
            } else {
                ""
            },
            if sealed.is_empty() {
                String::new()
            } else {
                format!(", and {} is held as it was sealed", sealed.join(", "))
            },
            requirement
                .frozen
                .iter()
                .map(|f| format!(
                    ", no new calls to {} ({} existing)",
                    f.helper,
                    f.callers.len()
                ))
                .collect::<String>(),
            requirement
                .authority
                .as_ref()
                .map(|_| format!(", {}", authority(requirement)))
                .unwrap_or_default()
        );
    }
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
    if before.authority != after.authority {
        say(
            Effect::Weaker,
            format!(
                "authority changed from {} to {}. Review who may sign",
                authority(before),
                authority(after)
            ),
        );
    }
    for old in &before.frozen {
        match after.frozen.iter().find(|f| f.helper == old.helper) {
            None => say(
                Effect::Weaker,
                format!("allows new calls to {}", old.helper),
            ),
            Some(new) if old.callers != new.callers => {
                let added = new
                    .callers
                    .iter()
                    .filter(|id| !old.callers.contains(id))
                    .count();
                let removed = old
                    .callers
                    .iter()
                    .filter(|id| !new.callers.contains(id))
                    .count();
                say(
                    if added > 0 {
                        Effect::Weaker
                    } else if removed > 0 {
                        Effect::Stronger
                    } else {
                        Effect::Other
                    },
                    format!(
                        "changed existing calls to {} ({added} added, {removed} removed)",
                        old.helper
                    ),
                );
            }
            _ => {}
        }
    }
    for new in &after.frozen {
        if !before.frozen.iter().any(|f| f.helper == new.helper) {
            say(
                Effect::Stronger,
                format!(
                    "freezes new calls to {} ({} existing calls)",
                    new.helper,
                    new.callers.len()
                ),
            );
        }
    }
    if before.scope != after.scope {
        let label = |rule: &Requirement| {
            rule.scope
                .as_ref()
                .map_or_else(|| "legacy repository".to_string(), ToString::to_string)
        };
        say(
            Effect::Weaker,
            format!(
                "changed scope from {} to {}. Review the paths it no longer covers",
                label(before),
                label(after)
            ),
        );
    }
    if before.calls.is_some() != after.calls.is_some()
        || before.capability.is_some() != after.capability.is_some()
    {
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
    if before.capability != after.capability {
        say(
            Effect::Weaker,
            format!(
                "changed: the capability it is about was \"{}\" and is now \"{}\"",
                before.capability.as_deref().unwrap_or(""),
                after.capability.as_deref().unwrap_or("")
            ),
        );
    }
    match (before.no_unrecorded, after.no_unrecorded) {
        (true, false) => say(
            Effect::Weaker,
            "no_unrecorded taken out: a call of a package the lock does not record no longer \
             breaks it"
                .to_string(),
        ),
        (false, true) => say(
            Effect::Stronger,
            "no_unrecorded added: a call of a package the lock does not record breaks it"
                .to_string(),
        ),
        _ => {}
    }
    // The places it seals (docs/capabilities.md, "Sealing the way
    // itself"): one no longer sealed, and one whose fingerprint was
    // taken again, are what to read first.
    let entries = |requirement: &Requirement| -> Vec<(String, Option<String>)> {
        requirement
            .sealed
            .iter()
            .map(|entry| {
                let (place, print) = drift_flow::sealed_entry(entry);
                (place.to_string(), print.map(str::to_string))
            })
            .collect()
    };
    let (was, now) = (entries(before), entries(after));
    for (place, print) in &now {
        match was.iter().find(|(had, _)| had == place) {
            None => say(
                Effect::Stronger,
                format!("sealed added: what is at {place} is held as it is"),
            ),
            Some((_, had)) if had == print => {}
            Some((_, None)) => say(
                Effect::Stronger,
                format!("the fingerprint of the sealed {place} was taken: it is held as it is"),
            ),
            Some((_, Some(had))) => say(
                Effect::Weaker,
                match print {
                    Some(print) => format!(
                        "the fingerprint of the sealed {place} was taken again (it was {had} and \
                         is {print}): what is there now is what is held, so read what changed \
                         there"
                    ),
                    None => format!(
                        "the fingerprint of the sealed {place} was taken out (it was {had})"
                    ),
                },
            ),
        }
    }
    for (place, _) in &was {
        if !now.iter().any(|(has, _)| has == place) {
            say(
                Effect::Weaker,
                format!("sealed taken out: what is at {place} is no longer held as it was"),
            );
        }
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
    if before.secure.is_some() != after.secure.is_some() {
        if after.secure.is_some() {
            say(
                Effect::Stronger,
                "requires remediation across the whole file on edit".into(),
            );
        } else {
            say(
                Effect::Weaker,
                "removes remediation across the whole file on edit".into(),
            );
        }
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

/// Compare explicit settings even when their effective defaults match.
/// Removing a block always restores a non-blocking default.
fn controls_changed(before: &Project, after: &Project, changes: &mut Changes) {
    let (a, b) = (before.agent, after.agent);
    for (name, was, is) in [
        ("edit", a.edit, b.edit),
        ("check", a.check, b.check),
        ("destructive", a.destructive, b.destructive),
        ("external", a.external, b.external),
        ("exception", a.exception, b.exception),
    ] {
        if was != is {
            changes.say(
                FLOW,
                if was > is {
                    Effect::Weaker
                } else {
                    Effect::Stronger
                },
                format!("[agent] {name} changed from {was:?} to {is:?}"),
            );
        }
    }
    let (old, new) = (before.holds(), after.holds());
    for (setting, was, is, relaxed) in [
        (
            "[packages] unrecorded",
            before.unrecorded(),
            after.unrecorded(),
            "allow",
        ),
        ("[check] unread", old.unread, new.unread, "say"),
        (
            "[check] unsupported",
            old.unsupported,
            new.unsupported,
            "say",
        ),
        ("[check] suspected", old.suspected, new.suspected, "say"),
        ("[check] truncated", old.truncated, new.truncated, "say"),
    ] {
        if was == is {
            continue;
        }
        let value = |setting| match setting {
            Some(true) => "block",
            Some(false) => relaxed,
            None => "unset",
        };
        let (effect, outcome) = match (was, is) {
            (_, Some(true)) => (Effect::Stronger, "the policy now blocks this"),
            (Some(true), _) => (Effect::Weaker, "the policy no longer blocks this"),
            _ => (Effect::Other, "the policy still allows this"),
        };
        changes.say(
            FLOW,
            effect,
            format!(
                "{setting} changed from {} to {}: {outcome}",
                value(was),
                value(is)
            ),
        );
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
    controls_changed(&was, &is, changes);
    rules_changed(&was, &is, changes);
    capabilities_changed(&was, &is, changes);
    // What is held of where a package is imported: `places` holds
    // more than `recorded`, which holds more than nothing.
    if was.imports() != is.imports() {
        let rank = |imports: drift_flow::Imports| match imports {
            drift_flow::Imports::Allow => 0,
            drift_flow::Imports::Recorded => 1,
            drift_flow::Imports::Places => 2,
        };
        changes.say(
            FLOW,
            if rank(is.imports()) < rank(was.imports()) {
                Effect::Weaker
            } else {
                Effect::Stronger
            },
            format!(
                "[packages] imports changed from {} to {}: {}",
                was.imports().word(),
                is.imports().word(),
                match is.imports() {
                    drift_flow::Imports::Allow => "where a package is imported blocks nothing",
                    drift_flow::Imports::Recorded =>
                        "a package the lock does not record, or records only in the places of \
                         a capability's one way, may not be imported elsewhere",
                    drift_flow::Imports::Places =>
                        "a package the lock does not record, or records only in the places of \
                         a capability's one way or in one file, may not be imported elsewhere",
                }
            ),
        );
    }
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
    // What is left out of every requirement over a capability,
    // whatever reaches it; and what is held whatever it is called.
    for (entries, others, added) in [
        (is.ignore(), was.ignore(), true),
        (was.ignore(), is.ignore(), false),
    ] {
        for entry in entries {
            let entry = entry.trim();
            if others.iter().any(|other| other.trim() == entry) {
                continue;
            }
            let own = entry.strip_prefix('!').map(str::trim);
            let (effect, said) = match (own, added) {
                (None, true) => (
                    Effect::Weaker,
                    format!(
                        "\"{entry}\" added to ignore: what is there is left out of every \
                         requirement over a capability, whatever calls it"
                    ),
                ),
                (None, false) => (
                    Effect::Stronger,
                    format!(
                        "\"{entry}\" taken out of ignore: what is there is held where the \
                         folder's own code reaches it"
                    ),
                ),
                (Some(own), true) => (
                    Effect::Stronger,
                    format!("\"{own}\" said to be the folder's own (ignore): it is held"),
                ),
                (Some(own), false) => (
                    Effect::Weaker,
                    format!(
                        "\"{own}\" no longer said to be the folder's own (ignore): it is left \
                         out where a name leaves it out"
                    ),
                ),
            };
            changes.say(FLOW, effect, said);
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

/// The folder's own capabilities: one a requirement is about is what
/// it holds, so a change to which calls carry it is said as weaker
/// where it may let calls through.
fn capabilities_changed(before: &Project, after: &Project, changes: &mut Changes) {
    let held = |name: &str| {
        after
            .requirements()
            .iter()
            .chain(before.requirements())
            .any(|requirement| requirement.capability.as_deref() == Some(name))
    };
    for now in after.capabilities() {
        let was = before
            .capabilities()
            .iter()
            .find(|was| was.name == now.name);
        let Some(was) = was else {
            changes.say(
                FLOW,
                Effect::Other,
                format!("capability \"{}\" written", now.name),
            );
            continue;
        };
        if was == now {
            continue;
        }
        let narrowed = was.effects != now.effects
            || was.except != now.except
            || was.functions != now.functions
            || was.packages != now.packages
            || was.claims != now.claims
            || was.weight != now.weight;
        let effect = if narrowed && held(&now.name) {
            Effect::Weaker
        } else {
            Effect::Other
        };
        let mut what = Vec::new();
        for (key, differs) in [
            ("effects", was.effects != now.effects),
            ("except", was.except != now.except),
            ("functions", was.functions != now.functions),
            ("packages", was.packages != now.packages),
            ("claims", was.claims != now.claims),
            ("weight", was.weight != now.weight),
            ("sanctioned", was.sanctioned != now.sanctioned),
        ] {
            if differs {
                what.push(key);
            }
        }
        if what.is_empty() {
            what.push("its words");
        }
        changes.say(
            FLOW,
            effect,
            format!(
                "capability \"{}\" changed in {}{}",
                now.name,
                what.join(", "),
                if effect == Effect::Weaker {
                    ": a requirement is about it, and what carries it may be less"
                } else {
                    ""
                }
            ),
        );
    }
    for was in before.capabilities() {
        if !after.capabilities().iter().any(|now| now.name == was.name) {
            changes.say(
                FLOW,
                if held(&was.name) {
                    Effect::Weaker
                } else {
                    Effect::Other
                },
                format!("capability \"{}\" taken out of the folder's own", was.name),
            );
        }
    }
}

/// What changed in `.drift/effects.lock`: an effect a package no longer
/// reaches is said first and loudly, for calls of it no longer carry
/// what they did, and a capability's requirement stops holding them.
fn lock_changed(before: Option<&str>, after: Option<&str>, changes: &mut Changes) {
    if before == after {
        return;
    }
    let count = changes.0.len();
    let (is, problems) = drift_flow::Lock::parse(after.unwrap_or(""));
    if after.is_some() && !problems.is_empty() {
        changes.say(
            LOCK,
            Effect::Weaker,
            format!(
                "cannot be read as it is now, so what changed cannot be said: {}",
                problems.join("; ")
            ),
        );
        return;
    }
    let (was, _) = drift_flow::Lock::parse(before.unwrap_or(""));
    if before.is_some() && after.is_none() {
        changes.say(
            LOCK,
            Effect::Weaker,
            "taken out: no package's effects are recorded, so calls that were held by what it \
             recorded are not sure"
                .to_string(),
        );
    }
    let found = is.changes(&was);
    // An effect a person confirmed or declared, lost, is loud: calls
    // that blocked by it no longer do. One nobody confirmed blocked
    // nothing (docs/capabilities.md, "Confirmed").
    for lost in &found.effects_lost {
        if found.confirmed_lost.contains(lost) {
            changes.say(
                LOCK,
                Effect::Weaker,
                format!(
                    "EFFECT LOST: {lost} is no longer recorded: calls of it no longer carry it, \
                     and no requirement over it holds them"
                ),
            );
        } else {
            changes.say(
                LOCK,
                Effect::Weaker,
                format!(
                    "{lost} is no longer recorded; it was not confirmed, so no call blocked by it, \
                     and it cannot be confirmed now"
                ),
            );
        }
    }
    for taken in &found.unconfirmed {
        changes.say(
            LOCK,
            Effect::Weaker,
            format!(
                "{taken} is no longer confirmed: calls of it that reach it are said, and do not \
                 block"
            ),
        );
    }
    for given in &found.confirmed {
        changes.say(
            LOCK,
            Effect::Stronger,
            format!(
                "{given} is confirmed by a person: calls of it that reach it block where they \
                 break a requirement"
            ),
        );
    }
    let package = |lock: &drift_flow::Lock, name: &str| {
        lock.packages
            .iter()
            .find(|package| package.name == name)
            .cloned()
    };
    for name in &found.packages_added {
        let Some(added) = package(&is, name) else {
            continue;
        };
        let versioned = match &added.version {
            Some(version) => format!("{name} {version}"),
            None => name.clone(),
        };
        if added.how == drift_flow::LockedHow::Declared {
            changes.say(
                LOCK,
                Effect::Weaker,
                format!(
                    "declared entry added for package {versioned}: what it does is as a person \
                     wrote it, not as drift read it"
                ),
            );
        } else if added.confirmed.is_empty() {
            changes.say(
                LOCK,
                Effect::Other,
                format!(
                    "package {versioned} added, as read where it is installed: nothing of it is \
                     confirmed, so its calls block nothing until a person confirms them"
                ),
            );
        } else {
            changes.say(
                LOCK,
                Effect::Stronger,
                format!(
                    "package {versioned} added, as read where it is installed, with {} confirmed",
                    added.confirmed.join(", ")
                ),
            );
        }
    }
    for name in &found.packages_removed {
        changes.say(
            LOCK,
            Effect::Weaker,
            format!("package {name} removed: what it does is no longer recorded"),
        );
    }
    for name in &found.packages_changed {
        let (Some(old), Some(new)) = (package(&was, name), package(&is, name)) else {
            continue;
        };
        if old.version != new.version {
            changes.say(
                LOCK,
                Effect::Other,
                format!(
                    "package {name} version changed from {} to {}",
                    old.version.as_deref().unwrap_or("none"),
                    new.version.as_deref().unwrap_or("none")
                ),
            );
        }
        // Where it is imported: more places hold it less, and so
        // does saying none; one place the fewer holds it more.
        if old.imported_in != new.imported_in {
            let places = |places: &Option<Vec<String>>| match places.as_deref() {
                None | Some([]) => "no place".to_string(),
                Some(places) => places.join(", "),
            };
            let widened = match (&old.imported_in, &new.imported_in) {
                (Some(_), None) => true,
                (None, _) => false,
                (Some(was), Some(is)) => is.iter().any(|place| !was.contains(place)),
            };
            changes.say(
                LOCK,
                if widened {
                    Effect::Weaker
                } else {
                    Effect::Stronger
                },
                format!(
                    "package {name} was recorded as imported in {} and is in {}: where the \
                     folder holds its imports, it may be imported {}",
                    places(&old.imported_in),
                    places(&new.imported_in),
                    if new
                        .imported_in
                        .as_ref()
                        .is_some_and(|places| !places.is_empty())
                    {
                        "there, and is held to it where every place is one way's or there is \
                         one"
                    } else {
                        "anywhere"
                    }
                ),
            );
        }
        if old.how != new.how && new.how == drift_flow::LockedHow::Declared {
            changes.say(
                LOCK,
                Effect::Weaker,
                format!(
                    "package {name} is declared now: what it does is as a person wrote it, not as \
                     drift read it"
                ),
            );
        }
    }
    // An effect gained holds only where a person said it: of a
    // declared package, or confirmed of one drift read.
    let held = |gained: &str| {
        let Some((name, effect)) = gained.rsplit_once(": ") else {
            return false;
        };
        is.packages.iter().any(|package| {
            (package.name == name || package.names.iter().any(|one| one.name == name))
                && (package.how == drift_flow::LockedHow::Declared || package.confirms(effect))
        })
    };
    for gained in &found.effects_gained {
        if held(gained) {
            changes.say(LOCK, Effect::Stronger, format!("{gained} is recorded now"));
        } else {
            changes.say(
                LOCK,
                Effect::Other,
                format!(
                    "{gained} is recorded now, and not confirmed: it blocks nothing until a \
                     person confirms it"
                ),
            );
        }
    }
    for name in &found.names_removed {
        changes.say(
            LOCK,
            Effect::Weaker,
            format!("{name} is no longer recorded"),
        );
    }
    for name in &found.names_added {
        changes.say(LOCK, Effect::Other, format!("{name} is recorded now"));
    }
    if changes.0.len() == count {
        changes.say(LOCK, Effect::Other, layout(before, after));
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
    lock_changed(before.lock, after.lock, &mut changes);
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

    #[test]
    fn relaxing_agent_access_is_a_weaker_policy() {
        let old = "[agent]\nedit='deny'\n";
        let new = "[agent]\nedit='ask'\n";
        assert!(
            flow(old, new)
                .iter()
                .any(|line| line.contains("[agent] edit") && line.contains("weaker"))
        );
        assert!(
            flow(old, "")
                .iter()
                .any(|line| line.contains("[agent] edit") && line.contains("weaker"))
        );
    }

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
    fn what_ignore_lists_is_said_weaker_when_added_and_stronger_when_taken_out() {
        let ignored = format!("ignore = [\"vendor/**\"]\n{RULES}");
        assert_eq!(
            one(RULES, &ignored),
            "\"vendor/**\" added to ignore: what is there is left out of every requirement \
             over a capability, whatever calls it (weaker)"
        );
        assert!(one(&ignored, RULES).ends_with("(stronger)"));
        let own = format!("ignore = [\"!app/vendor/**\"]\n{RULES}");
        assert_eq!(
            one(RULES, &own),
            "\"app/vendor/**\" said to be the folder's own (ignore): it is held (stronger)"
        );
        assert!(one(&own, RULES).ends_with("(weaker)"));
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
                ..Texts::default()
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

    const LOCKED: &str = "version = 1\n\n[[package]]\nlanguage = \"python\"\nname = \"fakehttp\"\n\
version = \"1.2.3\"\nhow = \"read\"\nreaches = [\"net.http\"]\n\n[[package.name_used]]\n\
name = \"fakehttp.get\"\neffects = [\n    { effect = \"net.http\", certain = true, via = \"http.client.HTTPConnection\" },\n]\n";

    fn lock(before: Option<&str>, after: Option<&str>) -> Vec<String> {
        describe(
            &Texts {
                lock: before,
                ..Texts::default()
            },
            &Texts {
                lock: after,
                ..Texts::default()
            },
        )
        .iter()
        .map(Change::line)
        .collect()
    }

    #[test]
    fn what_the_lock_records_is_said_and_an_effect_lost_loudly() {
        // A lock of layout 1 counts what it records as certain as
        // confirmed.
        assert_eq!(
            lock(None, Some(LOCKED)),
            [
                ".drift/effects.lock: package fakehttp 1.2.3 added, as read where it is installed, with net.http confirmed (stronger)"
            ]
        );
        let quiet = LOCKED
            .replace("reaches = [\"net.http\"]", "reaches = []")
            .replace(
                "    { effect = \"net.http\", certain = true, via = \"http.client.HTTPConnection\" },\n",
                "",
            );
        let said = lock(Some(LOCKED), Some(&quiet));
        assert!(
            said[0].starts_with(
                ".drift/effects.lock: EFFECT LOST: fakehttp: net.http is no longer recorded"
            ),
            "{said:#?}"
        );
        assert!(
            said.iter().all(|line| !line.ends_with("(stronger)")),
            "{said:#?}"
        );
        assert!(
            said.iter()
                .any(|line| line.contains("fakehttp.get: net.http")),
            "{said:#?}"
        );
        let newer = LOCKED.replace("1.2.3", "1.3.0");
        assert_eq!(
            lock(Some(LOCKED), Some(&newer)),
            [".drift/effects.lock: package fakehttp version changed from 1.2.3 to 1.3.0 (other)"]
        );
        let declared = "version = 1\n\n[[package]]\nlanguage = \"python\"\nname = \"vendor\"\n\
                        how = \"declared\"\neffects = []\n";
        let said = lock(None, Some(declared));
        assert_eq!(said.len(), 1, "{said:#?}");
        assert!(
            said[0].contains("declared entry added for package vendor"),
            "{said:#?}"
        );
        assert!(said[0].ends_with("(weaker)"));
        assert_eq!(
            lock(Some(LOCKED), None)[0],
            ".drift/effects.lock: taken out: no package's effects are recorded, so calls that \
             were held by what it recorded are not sure (weaker)"
        );
    }

    #[test]
    fn where_a_package_is_imported_is_said_weaker_when_it_widens() {
        let placed = LOCKED.replace(
            "reaches = [\"net.http\"]\n",
            "reaches = [\"net.http\"]\nimported_in = [\"app/net/client.py\"]\n",
        );
        let wider = placed.replace(
            "[\"app/net/client.py\"]",
            "[\"app/billing/charge.py\", \"app/net/client.py\"]",
        );
        let said = lock(Some(&placed), Some(&wider));
        assert_eq!(said.len(), 1, "{said:#?}");
        assert!(
            said[0].contains(
                "package fakehttp was recorded as imported in app/net/client.py and is in \
                 app/billing/charge.py, app/net/client.py"
            ) && said[0].ends_with("(weaker)"),
            "{said:#?}"
        );
        assert!(lock(Some(&placed), Some(LOCKED))[0].ends_with("anywhere (weaker)"));
        assert!(lock(Some(&wider), Some(&placed))[0].ends_with("(stronger)"));
        assert!(lock(Some(LOCKED), Some(&placed))[0].ends_with("(stronger)"));
    }

    #[test]
    fn reviews_package_and_check_controls_even_when_another_rule_changes() {
        for (section, key, relaxed) in [
            ("packages", "unrecorded", "allow"),
            ("check", "unread", "say"),
            ("check", "unsupported", "say"),
            ("check", "suspected", "say"),
            ("check", "truncated", "say"),
        ] {
            let setting = format!("[{section}] {key}");
            let block = format!("[{section}]\n{key} = \"block\"\n");
            let loose = block.replace("block", relaxed);
            for (policy, value) in [("", "unset"), (loose.as_str(), relaxed)] {
                let removed = one(&block, policy);
                assert!(
                    removed.starts_with(&format!("{setting} changed from block to {value}"))
                        && removed.ends_with("(weaker)"),
                    "{removed}"
                );
                let added = one(policy, &block);
                assert!(
                    added.starts_with(&format!("{setting} changed from {value} to block"))
                        && added.ends_with("(stronger)"),
                    "{added}"
                );
            }
            assert!(one("", &loose).ends_with("(other)"));
            assert!(one(&block, &format!("# review\n{block}")).contains("comments or layout"));
        }
        let changes = flow(
            "[packages]\nunrecorded = \"block\"\n[check]\nunread = \"block\"",
            "tests = true",
        );
        assert_eq!(changes.len(), 3, "{changes:?}");
        assert_eq!(
            changes.iter().filter(|s| s.ends_with("(weaker)")).count(),
            2
        );
    }

    #[test]
    fn authority_review_shows_the_grant_and_any_reduction() {
        let base = "policy_version = 1\n[[require]]\nname='app'\nscope='module'\nroot='svc'\ncapability='logging'\nonly_in=['log.py']\n";
        let team =
            format!("{base}authority = {{ mode='mandatory', approvals=2, separate=true }}\n");
        let added = one("", &team);
        assert!(
            added.contains("mandatory")
                && added.contains("2 approvals")
                && added.contains("separate"),
            "{added}"
        );
        let less = one(&team, base);
        assert!(
            less.contains("2 approvals") && less.ends_with("(weaker)"),
            "{less}"
        );
    }

    #[test]
    fn the_owner_reviews_the_scope_and_a_change_of_root() {
        let module = "policy_version = 1\n[[require]]\nname='app'\nscope='module'\nroot='svc'\ncapability='logging'\nonly_in=['log.py']\n";
        assert!(one("", module).contains("module svc"));
        let moved = one(module, &module.replace("svc", "other"));
        assert!(
            moved.contains("module svc")
                && moved.contains("module other")
                && moved.ends_with("(weaker)"),
            "{moved}"
        );
    }

    #[test]
    fn what_is_held_of_imports_is_said_weaker_when_less_is() {
        let places = format!("{RULES}\n[packages]\nimports = \"places\"\n");
        let recorded = format!("{RULES}\n[packages]\nimports = \"recorded\"\n");
        assert!(one(RULES, &places).ends_with("(stronger)"));
        assert!(
            one(&places, &recorded)
                .starts_with("[packages] imports changed from places to recorded")
        );
        assert!(one(&places, &recorded).ends_with("(weaker)"));
        assert!(one(&places, RULES).ends_with("blocks nothing (weaker)"));
    }

    #[test]
    fn a_confirmation_is_said_as_stronger_and_what_nobody_confirmed_blocks_nothing() {
        let fresh = LOCKED.replace("version = 1\n", "version = 2\n");
        // Recorded by drift, confirmed by nobody: it blocks nothing.
        let said = lock(None, Some(&fresh));
        assert_eq!(said.len(), 1, "{said:#?}");
        assert!(said[0].contains("nothing of it is confirmed"), "{said:#?}");
        assert!(said[0].ends_with("(other)"), "{said:#?}");
        // A person confirms it: stronger.
        let confirmed = fresh.replace(
            "reaches = [\"net.http\"]\n",
            "reaches = [\"net.http\"]\nconfirmed = [\"net.http\"]\n",
        );
        assert_eq!(
            lock(Some(&fresh), Some(&confirmed)),
            [
                ".drift/effects.lock: fakehttp: net.http is confirmed by a person: calls of it that reach it block where they break a requirement (stronger)"
            ]
        );
        // Taken back: weaker.
        let said = lock(Some(&confirmed), Some(&fresh));
        assert_eq!(said.len(), 1, "{said:#?}");
        assert!(said[0].contains("no longer confirmed"), "{said:#?}");
        assert!(said[0].ends_with("(weaker)"), "{said:#?}");
        // An effect lost that nobody confirmed is said, and not loudly.
        let quiet = fresh
            .replace("reaches = [\"net.http\"]", "reaches = []")
            .replace(
                "    { effect = \"net.http\", certain = true, via = \"http.client.HTTPConnection\" },\n",
                "",
            );
        let said = lock(Some(&fresh), Some(&quiet));
        assert!(
            said.iter().all(|line| !line.contains("EFFECT LOST")),
            "{said:#?}"
        );
        assert!(
            said.iter().any(|line| line
                .contains("fakehttp: net.http is no longer recorded; it was not confirmed")),
            "{said:#?}"
        );
        // Lost where it was confirmed: loudly.
        let said = lock(Some(&confirmed), Some(&quiet));
        assert!(
            said.iter()
                .any(|line| line.contains("EFFECT LOST: fakehttp: net.http")),
            "{said:#?}"
        );
        // An effect gained and not confirmed is no stronger.
        let more = fresh
            .replace("reaches = [\"net.http\"]", "reaches = [\"fs.write\", \"net.http\"]")
            .replace(
                "    { effect = \"net.http\"",
                "    { effect = \"fs.write\", certain = true, via = \"open\" },\n    { effect = \"net.http\"",
            );
        let said = lock(Some(&fresh), Some(&more));
        assert!(!said.is_empty());
        assert!(
            said.iter().all(|line| !line.ends_with("(stronger)")),
            "{said:#?}"
        );
    }

    #[test]
    fn a_capability_requirement_is_said_as_what_it_holds() {
        let one = "[[require]]\nname = \"one way to call out over HTTP\"\ncapability = \"http\"\n\
                   only_in = [\"app/net/client.py::request\"]\n";
        assert_eq!(
            flow("", one),
            [
                ".drift/flow.toml: requirement \"one way to call out over HTTP\" added: what carries \
              the capability \"http\" is done only in app/net/client.py::request (stronger)"
            ]
        );
        let wider = one.replace("request\"]", "request\", \"app/legacy.py\"]");
        assert_eq!(
            flow(one, &wider),
            [
                ".drift/flow.toml: requirement \"one way to call out over HTTP\" only_in widened: \
              the calls are now allowed in app/legacy.py too (weaker)"
            ]
        );
        let strict = format!("{one}no_unrecorded = true\n");
        assert!(flow(one, &strict)[0].ends_with("(stronger)"));
        assert!(flow(&strict, one)[0].ends_with("(weaker)"));
        // The capability it is about, made to carry less.
        let with = format!(
            "[[capability]]\nname = \"http\"\nsanctioned = [\"app/net/client.py::request\"]\n\n{one}"
        );
        let less = with.replace(
            "name = \"http\"\n",
            "name = \"http\"\nexcept = [\"net.http\"]\n",
        );
        let said = flow(&with, &less);
        assert!(
            said[0].contains("capability \"http\" changed in except"),
            "{said:#?}"
        );
        assert!(said[0].ends_with("(weaker)"), "{said:#?}");
    }

    #[test]
    fn what_a_requirement_seals_is_said_and_a_fingerprint_taken_again_is_read_first() {
        let one = "[[require]]\nname = \"http\"\ncapability = \"http\"\n\
                   only_in = [\"app/net/client.py::request\"]\n";
        let a = "w1-1-000000000000000000000000000000aa";
        let b = "w1-2-000000000000000000000000000000bb";
        let to_seal = format!("{one}sealed = [\"app/net/client.py::request\"]\n");
        let sealed = format!("{one}sealed = [\"app/net/client.py::request {a}\"]\n");
        let again = format!("{one}sealed = [\"app/net/client.py::request {b}\"]\n");
        assert_eq!(
            flow(one, &sealed),
            [
                ".drift/flow.toml: requirement \"http\" sealed added: what is at \
              app/net/client.py::request is held as it is (stronger)"
            ]
        );
        assert!(flow(&to_seal, &sealed)[0].ends_with("was taken: it is held as it is (stronger)"));
        assert_eq!(
            flow(&sealed, &again),
            [format!(
                ".drift/flow.toml: requirement \"http\" the fingerprint of the sealed \
                 app/net/client.py::request was taken again (it was {a} and is {b}): what is \
                 there now is what is held, so read what changed there (weaker)"
            )]
        );
        assert_eq!(
            flow(&sealed, one),
            [
                ".drift/flow.toml: requirement \"http\" sealed taken out: what is at \
              app/net/client.py::request is no longer held as it was (weaker)"
            ]
        );
        assert!(flow(&sealed, &to_seal)[0].ends_with("(weaker)"));
        // A new requirement says what it seals.
        assert!(
            flow("", &sealed)[0]
                .contains("and app/net/client.py::request is held as it was sealed (stronger)")
        );
    }
}
