//! Capabilities: how a folder does each common thing today (calling out
//! over HTTP, reading its configuration, running another program), as the
//! Flow Console's Capabilities section shows it, and choosing one way of
//! one (docs/capabilities.md; docs/flow.md, "The census over
//! capabilities"). This is the part that is not drawing: the census as it
//! is said, the quiet ones folded away, a capability's ways a page at a
//! time, whether a requirement holds it, what choosing a way would write
//! and break, the folder's packages and its effects lock, and why a line
//! is what it is (`flow.why`).
//!
//! The answers read here are the engine's (`flow.capabilities_poll`,
//! `flow.capabilities_propose`, `flow.capabilities_promote`,
//! `flow.capabilities_demote`, `flow.packages_poll`, `flow.lock_write`,
//! `flow.effects`, `flow.why`, `flow.config`: docs/commands.md). What
//! drift is not sure of is said as such, and nothing blocks on it.

#![allow(
    missing_docs,
    reason = "the fields are the engine's answers, described in docs/commands.md"
)]

use serde::Deserialize;
use serde_json::{Value, json};

use crate::arch;
use crate::assertions::More;
use crate::flow::Place;
use crate::flow_console::Config;

/// The dot between the parts of a line.
const DOT: &str = "  \u{b7}  ";

/// How many ways of a capability the engine answers with unless asked:
/// what is drawn at first.
pub const WAYS_AT_FIRST: usize = 10;

/// How many more ways each Show More asks the engine for.
pub const WAYS_MORE: usize = 50;

/// How many of a way's sites are shown under it.
pub const SITES_SHOWN: usize = 3;

fn count(n: u64, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

fn where_of(file: &str, at: Place) -> String {
    format!("{file}:{}", at.line + 1)
}

// MARK: What the folder goes by

/// A capability as the folder goes by it (`flow.config`'s
/// `capabilities`): what drift ships, with the folder's own over it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Defined {
    pub name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub does: String,
    #[serde(default)]
    pub effects: Vec<String>,
    #[serde(default)]
    pub except: Vec<String>,
    #[serde(default)]
    pub quiet: bool,
    #[serde(default)]
    pub sanctioned: Vec<String>,
    #[serde(default)]
    pub folder: bool,
}

/// Whether `effect` is `root` or under it (`net.http` is under `net`).
fn under(effect: &str, root: &str) -> bool {
    effect == root
        || effect
            .strip_prefix(root)
            .is_some_and(|rest| rest.starts_with('.'))
}

impl Defined {
    /// Whether a site with `effect` carries it: the effect is one it
    /// lists or under one, and not one it excepts or under one of those.
    #[must_use]
    pub fn carries(&self, effect: &str) -> bool {
        self.effects.iter().any(|root| under(effect, root))
            && !self.except.iter().any(|root| under(effect, root))
    }

    /// What it is called, or its name where it has no title.
    #[must_use]
    pub fn called(&self) -> &str {
        if self.title.is_empty() {
            &self.name
        } else {
            &self.title
        }
    }
}

/// The capabilities of `defined` that a site with `effect` carries.
#[must_use]
pub fn carried<'a>(effect: &str, defined: &'a [Defined]) -> Vec<&'a Defined> {
    defined
        .iter()
        .filter(|capability| capability.carries(effect))
        .collect()
}

/// A requirement over a capability, as a sentence.
#[must_use]
pub fn held_sentence(capability: &str, only_in: &[String]) -> String {
    let places = if only_in.is_empty() {
        "no place named".to_owned()
    } else {
        only_in.join(", ")
    };
    format!("Calls that carry {capability} are made only in {places}")
}

/// What the console's side says beside Capabilities: how many are held
/// to one way, if any is.
#[must_use]
pub fn side_count(config: &Config) -> String {
    let held = config
        .requirements
        .iter()
        .filter(|requirement| requirement.capability.is_some())
        .count();
    if held == 0 {
        String::new()
    } else {
        format!("{held} enforced")
    }
}

// MARK: Whether a capability is held

/// How a requirement over a capability holds it, by the folder's rules
/// and the last check.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Held {
    /// The requirement's name: "one way to call out over HTTP".
    pub requirement: String,
    pub only_in: Vec<String>,
    pub no_unrecorded: bool,
    /// Whether a check is done to count by.
    pub checked: bool,
    /// Breaks drift is sure of that nobody accepted: they block.
    pub broken: u64,
    /// Breaks drift is not sure of: said, never blocking.
    pub uncertain: u64,
    /// Breaks `.drift/accepted.toml` accepts: the debt.
    pub accepted: u64,
}

impl Held {
    /// "Held: only in app/settings.py::setting. 3 accepted as debt, 1
    /// broken".
    #[must_use]
    pub fn said(&self) -> String {
        let mut said = format!("Enforced: only in {}", self.only_in.join(", "));
        if self.no_unrecorded {
            said.push_str(", every package recorded in the lock");
        }
        if !self.checked {
            said.push_str(". Not checked yet");
            return said;
        }
        let mut counts = vec![format!("{} allowed as exceptions", self.accepted)];
        if self.broken > 0 {
            counts.push(format!("{} violated", self.broken));
        }
        if self.uncertain > 0 {
            counts.push(format!("{} not sure", self.uncertain));
        }
        said.push_str(". ");
        said.push_str(&counts.join(", "));
        said
    }
}

/// What is said of a capability no requirement holds.
pub const NOT_HELD: &str = "Not enforced: nothing stops another way";

/// Whether a capability is enforced, in a word or two: what its heading
/// carries at its end. `Held::said` and `NOT_HELD` say it in full.
#[must_use]
pub fn enforced_said(held: Option<&Held>) -> String {
    match held {
        None => "Not enforced".to_owned(),
        Some(held) if held.checked && held.broken > 0 => {
            format!("Enforced, {} violated", held.broken)
        }
        Some(_) => "Enforced".to_owned(),
    }
}

/// What the button that chooses a way says: short, as the rows repeat it.
#[must_use]
pub fn choose_label(held: bool) -> &'static str {
    if held {
        "Also Allow Here"
    } else {
        "Make Standard"
    }
}

/// What choosing a way does, in full: the button's tooltip.
#[must_use]
pub fn choose_tip(does: &str, held: bool) -> String {
    if held {
        format!("Make this one of the places the standard way to {does} may be done too")
    } else {
        format!(
            "Make this the standard way to {does}: what is there today is allowed as an exception, and the commit check refuses only a new way"
        )
    }
}

/// How the capability `name` is held, if a requirement of the folder's
/// holds it: by `config`'s rules, counted by `checked`, the last check.
#[must_use]
pub fn held(name: &str, config: &Config, checked: Option<&arch::Progress>) -> Option<Held> {
    let requirement = config
        .requirements
        .iter()
        .find(|requirement| requirement.capability.as_deref() == Some(name))?;
    let found = checked.and_then(|progress| {
        progress
            .requirements
            .iter()
            .find(|found| found.name == requirement.name)
    });
    Some(Held {
        requirement: requirement.name.clone(),
        only_in: requirement.only_in.clone(),
        no_unrecorded: requirement.no_unrecorded,
        checked: checked.is_some(),
        broken: found.map_or(0, |found| found.broken),
        uncertain: found.map_or(0, |found| found.uncertain),
        accepted: found.map_or(0, |found| found.accepted),
    })
}

// MARK: The census

/// A package a site's name is of.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct SitePackage {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub how: String,
}

/// One of a way's own sites: a call of a door, or of a package's name.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct Site {
    #[serde(default)]
    pub effect: String,
    #[serde(default)]
    pub module: String,
    #[serde(default)]
    pub name: String,
    pub at: Place,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub sure: bool,
    #[serde(default)]
    pub native: bool,
    /// Of a package's name: where what it does is known from, whether
    /// it was worked out with no link by a name alone, and whether it
    /// holds.
    #[serde(default)]
    pub origin: Option<String>,
    #[serde(default)]
    pub certain: Option<bool>,
    #[serde(default)]
    pub holds: Option<bool>,
    #[serde(default)]
    pub package: Option<SitePackage>,
}

impl Site {
    /// Whether it counts: a door of a table holds where it is sure.
    #[must_use]
    pub fn holds(&self) -> bool {
        self.holds.unwrap_or(self.sure)
    }

    /// "9: return fakehttp.get(url)", and "(not sure)" where it does not
    /// hold.
    #[must_use]
    pub fn line(&self) -> String {
        format!(
            "{}: {}{}",
            self.at.line + 1,
            self.text.trim(),
            if self.holds() { "" } else { "   (not sure)" }
        )
    }
}

/// A call on the way from a place to a door, as `flow.why` says one.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct Reached {
    #[serde(default)]
    pub effect: String,
    #[serde(default)]
    pub sure: bool,
    #[serde(default)]
    pub depth: u64,
    #[serde(default)]
    pub cut: bool,
    /// The chain as lines to show, each starting with its file and line
    /// from 1.
    #[serde(default)]
    pub lines: Vec<String>,
}

/// One line of a chain, with where it is if its line says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub text: String,
    /// The file, as the line writes it (from the folder's root, or a
    /// package's file).
    pub file: Option<String>,
    /// The line, from 0.
    pub line: Option<u64>,
}

impl Step {
    /// A line of a chain: `app/main.py:28  relay reaches ...`.
    #[must_use]
    pub fn parse(text: &str) -> Step {
        let head = text.split_whitespace().next().unwrap_or_default();
        let place = head.rsplit_once(':').and_then(|(file, line)| {
            let line = line.parse::<u64>().ok()?;
            (!file.is_empty() && line > 0).then(|| (file.to_owned(), line - 1))
        });
        Step {
            text: text.to_owned(),
            file: place.as_ref().map(|(file, _)| file.clone()),
            line: place.map(|(_, line)| line),
        }
    }
}

impl Reached {
    /// What is said over its chain: "net.http, sure", or "not sure".
    #[must_use]
    pub fn heading(&self) -> String {
        format!(
            "{}{}",
            self.effect,
            if self.cut {
                ", too far to follow"
            } else if self.sure {
                ", sure"
            } else {
                ", not sure"
            }
        )
    }

    /// Its lines, each with where it is.
    #[must_use]
    pub fn steps(&self) -> Vec<Step> {
        self.lines.iter().map(|line| Step::parse(line)).collect()
    }
}

/// A way of doing a capability: a function of the folder's, or the top
/// of a file, with a site of its own that carries it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct Way {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub function: Option<String>,
    pub file: String,
    #[serde(default)]
    pub place: String,
    pub at: Place,
    #[serde(default)]
    pub via: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub effects: Vec<String>,
    #[serde(default)]
    pub sites: u64,
    #[serde(default)]
    pub sure_sites: u64,
    #[serde(default)]
    pub sure: bool,
    /// Its first sites.
    #[serde(default)]
    pub shown: Vec<Site>,
    #[serde(default)]
    pub callers: u64,
    #[serde(default)]
    pub unsure_callers: u64,
    #[serde(default)]
    pub caller_files: u64,
    #[serde(default)]
    pub users: u64,
    #[serde(default)]
    pub unsure_users: u64,
    #[serde(default)]
    pub user_files: u64,
    #[serde(default)]
    pub sanctioned: bool,
    #[serde(default)]
    pub pointed: bool,
    /// Why it is the capability, when asked for (`chains`).
    #[serde(default)]
    pub chains: Vec<Reached>,
    /// The page of the engine's it came in, `(offset, limit)`: the way
    /// is asked for again, with its chains, by that page.
    #[serde(skip)]
    pub page: (usize, usize),
}

impl Way {
    /// Its function, or the top of its file.
    #[must_use]
    pub fn name(&self) -> String {
        match &self.function {
            Some(function) => function.clone(),
            None => format!("top of {}", self.file),
        }
    }

    /// Where it is: "shop/net/client.py:6".
    #[must_use]
    pub fn where_(&self) -> String {
        where_of(&self.file, self.at)
    }

    /// What kind of way it is, in a word.
    #[must_use]
    pub fn kind_said(&self) -> &'static str {
        if self.pointed {
            "pointed at"
        } else if self.kind == "wrapper" {
            "wrapper"
        } else {
            "direct"
        }
    }

    /// Who calls it, the sure first: "3 callers in 2 files (1 not
    /// sure)".
    #[must_use]
    pub fn callers_said(&self) -> String {
        if self.callers == 0 {
            return "no callers".to_owned();
        }
        let sure = self.callers.saturating_sub(self.unsure_callers);
        let mut said = format!(
            "{} in {}",
            count(self.callers, "caller", "callers"),
            count(self.caller_files, "file", "files")
        );
        if self.unsure_callers > 0 {
            said.push_str(&format!(" ({sure} sure, {} not)", self.unsure_callers));
        }
        said
    }

    /// Who reaches it through any number of calls.
    #[must_use]
    pub fn users_said(&self) -> String {
        if self.users == 0 {
            return String::new();
        }
        let mut said = format!(
            "reached from {} in {}",
            count(self.users, "place", "places"),
            count(self.user_files, "file", "files")
        );
        if self.unsure_users > 0 {
            said.push_str(&format!(" ({} not sure)", self.unsure_users));
        }
        said
    }

    /// The line under its name: where, what kind, who calls it, who
    /// reaches it.
    #[must_use]
    pub fn detail(&self) -> String {
        let mut parts = vec![self.where_(), self.kind_said().to_owned()];
        if !self.pointed {
            parts.push(self.callers_said());
        }
        let users = self.users_said();
        if !users.is_empty() {
            parts.push(users);
        }
        if self.sanctioned {
            parts.insert(0, "the standard way".to_owned());
        }
        parts.join(DOT)
    }

    /// The line under its name, short enough for one line: where, what
    /// kind, how many call it and reach it. `detail` says it in full,
    /// for a tooltip.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut parts = vec![self.where_(), self.kind_said().to_owned()];
        if !self.pointed {
            parts.push(if self.callers > 0 {
                count(self.callers, "caller", "callers")
            } else {
                "no callers".to_owned()
            });
        }
        if self.users > 0 {
            parts.push(format!(
                "reached from {}",
                count(self.users, "place", "places")
            ));
        }
        if self.sanctioned {
            parts.insert(0, "the standard way".to_owned());
        }
        if self.not_sure() {
            parts.push("not sure".to_owned());
        }
        parts.join(DOT)
    }

    /// Whether none of its sites holds: said, and never counted.
    #[must_use]
    pub fn not_sure(&self) -> bool {
        !self.pointed && self.sure_sites == 0
    }

    /// What is said of a way none of whose sites holds.
    #[must_use]
    pub fn not_sure_said(&self) -> Option<String> {
        self.not_sure().then(|| {
            "Not sure: no site of it holds (a name matched alone, or a package's effect only read, not in the lock). Said, never blocking.".to_owned()
        })
    }

    /// The first sites, a line each, and how many more it has.
    #[must_use]
    pub fn site_lines(&self) -> (Vec<&Site>, Option<String>) {
        let shown: Vec<&Site> = self.shown.iter().take(SITES_SHOWN).collect();
        let left = self.sites.saturating_sub(shown.len() as u64);
        (
            shown,
            (left > 0).then(|| format!("and {}", count(left, "more site", "more sites"))),
        )
    }

    /// What it is known by in a capability: its place and what it goes
    /// through (a function through two packages is two ways).
    #[must_use]
    pub fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}",
            self.place, self.from, self.language, self.via
        )
    }
}

/// The ways that go through one thing.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct Group {
    #[serde(default)]
    pub via: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub version: Option<String>,
    /// How many ways go through it in all, on the page or not.
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub ways: Vec<Way>,
}

impl Group {
    /// What its ways go through: "through fakehttp 1.2.3 (a package)".
    #[must_use]
    pub fn heading(&self) -> String {
        let version = self
            .version
            .as_deref()
            .map(|version| format!(" {version}"))
            .unwrap_or_default();
        let through = match self.from.as_str() {
            "package" => format!("through {}{version} (a package)", self.via),
            "runtime" => format!("through {} ({}'s runtime)", self.via, self.language),
            "native" => format!(
                "through {} (compiled: its effects as the table says)",
                self.via
            ),
            "pointed" => "pointed at by a person".to_owned(),
            _ if self.via.is_empty() => format!("{}'s own names", self.language),
            _ => format!("through {}", self.via),
        };
        format!("{through}: {}", count(self.total, "way", "ways"))
    }

    fn same(&self, other: &Group) -> bool {
        (&self.via, &self.language, &self.from) == (&other.via, &other.language, &other.from)
    }
}

/// A capability the folder does, with a page of its ways.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct Capability {
    pub name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub does: String,
    #[serde(default)]
    pub effects: Vec<String>,
    #[serde(default)]
    pub quiet: bool,
    #[serde(default)]
    pub folder: bool,
    #[serde(default)]
    pub ways_total: u64,
    #[serde(default)]
    pub ways_sure: u64,
    #[serde(default)]
    pub vias: u64,
    #[serde(default)]
    pub files: u64,
    #[serde(default)]
    pub sanctioned: Vec<String>,
    #[serde(default)]
    pub sanctioned_missing: Vec<String>,
    #[serde(default)]
    pub offset: u64,
    /// How many ways come after those it has.
    #[serde(default)]
    pub more: u64,
    #[serde(default)]
    pub groups: Vec<Group>,
    /// Functions shaped like a sanctioned one (C5, `lookalikes`):
    /// suggestions, never ways (`crate::lookalikes`).
    #[serde(default)]
    pub lookalikes: Vec<Value>,
    /// How many more look-alikes there are than those said.
    #[serde(default)]
    pub lookalikes_more: u64,
    /// Whether the function pointed at changed shape since it was,
    /// where the folder keeps its fingerprint.
    #[serde(default)]
    pub fingerprint: Option<crate::lookalikes::ShapeChange>,
}

impl Capability {
    /// What a person calls it.
    #[must_use]
    pub fn called(&self) -> &str {
        if self.title.is_empty() {
            &self.name
        } else {
            &self.title
        }
    }

    /// "HTTP calls: 4 ways in 31 files".
    #[must_use]
    pub fn heading(&self) -> String {
        format!(
            "{}: {} in {}",
            self.called(),
            count(self.ways_total, "way", "ways"),
            count(self.files, "file", "files")
        )
    }

    /// The line beside its heading: "3 sure  .  through 2 things", with
    /// how many are not sure only when some are.
    #[must_use]
    pub fn summary(&self) -> String {
        let not_sure = self.ways_total.saturating_sub(self.ways_sure);
        let sure = if not_sure == 0 {
            format!("{} sure", self.ways_sure)
        } else {
            format!("{} sure, {not_sure} not sure", self.ways_sure)
        };
        format!("{sure}{DOT}through {}", count(self.vias, "thing", "things"))
    }

    /// "3 sure, 1 not sure, through 2 things".
    #[must_use]
    pub fn counts(&self) -> String {
        format!(
            "{} sure, {} not sure{DOT}through {}",
            self.ways_sure,
            self.ways_total.saturating_sub(self.ways_sure),
            count(self.vias, "thing", "things")
        )
    }

    /// The ways it has, page after page, in the engine's order within
    /// each page.
    pub fn ways(&self) -> impl Iterator<Item = &Way> {
        self.groups.iter().flat_map(|group| group.ways.iter())
    }

    /// How many ways it has.
    #[must_use]
    pub fn shown(&self) -> usize {
        self.groups.iter().map(|group| group.ways.len()).sum()
    }

    /// What ends its list when the engine has more.
    #[must_use]
    pub fn more(&self) -> Option<More> {
        (self.more > 0).then(|| More {
            label: format!("Show {} More", self.more.min(WAYS_MORE as u64)),
            said: format!("{} more, less spread", self.more),
        })
    }

    /// What `flow.capabilities_poll` is asked for the next page of it.
    #[must_use]
    pub fn next_page(&self, census: u64) -> Value {
        json!({
            "capabilities": census,
            "capability": self.name,
            "offset": self.shown(),
            "limit": WAYS_MORE,
        })
    }

    /// Marks each way with the page it came in: `offset`, and how many
    /// ways that page has.
    fn mark_page(&mut self, offset: usize) {
        let limit = self.shown().saturating_sub(offset);
        for group in &mut self.groups {
            for way in &mut group.ways {
                if way.page == (0, 0) {
                    way.page = (offset, limit);
                }
            }
        }
    }

    /// Takes `page`, the next page of it, in under what it has: each
    /// way into its group, a group it did not have under the rest.
    pub fn merge(&mut self, page: Capability) {
        let offset = self.shown();
        for group in page.groups {
            match self.groups.iter_mut().find(|had| had.same(&group)) {
                Some(had) => {
                    had.total = group.total;
                    had.ways.extend(group.ways);
                }
                None => self.groups.push(group),
            }
        }
        self.more = page.more;
        self.mark_page(offset);
    }

    /// The way known by `key` ([`Way::key`]).
    #[must_use]
    pub fn way(&self, key: &str) -> Option<&Way> {
        self.ways().find(|way| way.key() == key)
    }
}

/// What `flow.capabilities_poll` says.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct Census {
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub cancelled: bool,
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub files: u64,
    #[serde(default)]
    pub read: u64,
    #[serde(default)]
    pub tests_left_out: u64,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub problems: Vec<String>,
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    /// Packages no effect puts in a capability, to claim
    /// (`crate::unclaimed`): suggestions, never ways.
    #[serde(default)]
    pub unclaimed: Vec<crate::unclaimed::Unclaimed>,
    /// How many more there are than those said.
    #[serde(default)]
    pub unclaimed_more: u64,
}

impl Census {
    /// Whether it is under way.
    #[must_use]
    pub fn working(&self) -> bool {
        !self.done && !self.cancelled
    }

    /// Marks each way with the page it came in: what the census was
    /// first answered with is the first page of each capability.
    pub fn first_pages(&mut self) {
        for capability in &mut self.capabilities {
            capability.mark_page(0);
        }
    }

    /// The capabilities in the order the engine ranks them, without the
    /// quiet ones.
    pub fn loud(&self) -> impl Iterator<Item = &Capability> {
        self.capabilities
            .iter()
            .filter(|capability| !capability.quiet)
    }

    /// The quiet ones: what a program does everywhere by its nature,
    /// folded away.
    pub fn quiet(&self) -> impl Iterator<Item = &Capability> {
        self.capabilities
            .iter()
            .filter(|capability| capability.quiet)
    }

    /// What the fold of the quiet ones says.
    #[must_use]
    pub fn quiet_said(&self) -> Option<String> {
        let quiet: Vec<&str> = self.quiet().map(Capability::called).collect();
        (!quiet.is_empty()).then(|| format!("Everywhere by nature: {}", quiet.join(", ")))
    }

    /// The capability called `name`.
    #[must_use]
    pub fn capability(&self, name: &str) -> Option<&Capability> {
        self.capabilities
            .iter()
            .find(|capability| capability.name == name)
    }

    /// Takes in the next page of one capability, as
    /// `flow.capabilities_poll` with `capability` answered it.
    pub fn merge_page(&mut self, page: Census) {
        for capability in page.capabilities {
            if let Some(had) = self
                .capabilities
                .iter_mut()
                .find(|had| had.name == capability.name)
            {
                had.merge(capability);
            }
        }
    }

    /// How it is getting on, or what it found.
    #[must_use]
    pub fn said(&self) -> String {
        if self.cancelled {
            return "The scan was stopped.".to_owned();
        }
        if !self.done {
            return match self.phase.as_str() {
                "packages" => "Reading the packages the folder imports...".to_owned(),
                "counting" => format!(
                    "Counting the ways: {} files read, working out what each function reaches...",
                    self.read
                ),
                _ if self.files == 0 => "Listing the folder's files...".to_owned(),
                _ => format!(
                    "Reading the folder: {} of {} files read...",
                    self.read, self.files
                ),
            };
        }
        if self.capabilities.is_empty() {
            return "Nothing here reaches the outside world through a door drift knows.".to_owned();
        }
        let several = self
            .loud()
            .filter(|capability| capability.ways_total > 1)
            .count() as u64;
        let mut said = format!(
            "{} done in {}.",
            count(self.loud().count() as u64, "capability", "capabilities"),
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
        if self.truncated {
            said.push_str(" Some chains were too long to follow to the end.");
        }
        said
    }
}

// MARK: Choosing the one way

/// A call that would break a proposed requirement.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct ProposedBreak {
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub function: Option<String>,
    pub at: Place,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub callee: String,
    #[serde(default)]
    pub why: String,
}

impl ProposedBreak {
    /// "shop/billing/sync.py:10  urlopen  in push_invoice".
    #[must_use]
    pub fn line(&self) -> String {
        format!(
            "{}  {}  {}",
            where_of(&self.file, self.at),
            self.callee,
            match &self.function {
                Some(function) => format!("in {function}"),
                None => "at the top of the file".to_owned(),
            }
        )
    }
}

/// How many break in one file.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct FileCount {
    pub file: String,
    #[serde(default)]
    pub blocking: u64,
    #[serde(default)]
    pub not_sure: u64,
}

/// A package the lock would record.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct LockEntry {
    pub package: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub names: Vec<String>,
}

/// Resolved and ambiguous calls reviewed before choosing a standard.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Legacy {
    pub helper: String,
    pub callers: Vec<String>,
    pub ambiguous: Vec<String>,
}

/// What `flow.capabilities_propose` says: what choosing would write and
/// break, nothing written.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Proposal {
    #[serde(default)]
    pub legacy: Vec<Legacy>,
    pub capability: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub requirement: Value,
    #[serde(default)]
    pub written: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub allowed: u64,
    #[serde(default)]
    pub blocking: Vec<ProposedBreak>,
    #[serde(default)]
    pub not_sure: Vec<ProposedBreak>,
    #[serde(default)]
    pub files: Vec<FileCount>,
    #[serde(default)]
    pub lock: Vec<LockEntry>,
    #[serde(default)]
    pub lock_changes: Vec<String>,
    #[serde(default)]
    pub already: Option<String>,
    #[serde(default)]
    pub problems: Vec<String>,
}

/// What is shown before a choice is written, for the person to confirm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    /// The requirement's name: "one way to call out over HTTP".
    pub heading: String,
    /// What it holds, and where to go instead.
    pub body: String,
    /// What is written to `.drift/flow.toml`, as TOML.
    pub written: String,
    /// What is said over the breaks that will be accepted as debt.
    pub blocking: String,
    /// What is said over those drift is not sure of.
    pub not_sure: String,
    /// How many break in each file, a line each.
    pub files: Vec<String>,
    /// What the lock would record, a line each.
    pub lock: Vec<String>,
    /// What its button says.
    pub button: String,
}

impl Proposal {
    /// The requirement's name.
    #[must_use]
    pub fn name(&self) -> String {
        self.requirement
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("The rule")
            .to_owned()
    }

    fn only_in(&self) -> Vec<String> {
        self.requirement
            .get("only_in")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|place| place.as_str().map(str::to_owned))
            .collect()
    }

    /// What to show before writing it.
    #[must_use]
    pub fn confirm(&self) -> Confirm {
        let mut body = format!(
            "{} ({}).",
            held_sentence(&self.capability, &self.only_in()),
            if self.title.is_empty() {
                &self.capability
            } else {
                &self.title
            }
        );
        if !self.legacy.is_empty() {
            body.push_str(" Block new calls to selected helpers. Existing calls remain allowed.");
        }
        if let Some(message) = self.requirement.get("message").and_then(Value::as_str) {
            body.push_str(&format!(" Elsewhere it says: {message}."));
        }
        if let Some(already) = &self.already {
            body.push_str(&format!(" This adds to {already}, which the folder has."));
        }
        if self.allowed > 0 {
            body.push_str(&format!(
                " {} inside the places.",
                count(self.allowed, "call is", "calls are")
            ));
        }
        for problem in &self.problems {
            body.push_str(&format!(" {problem}."));
        }
        let blocking = self.blocking.len() as u64;
        let not_sure = self.not_sure.len() as u64;
        let blocking_said = if blocking == 0 {
            "Nothing that would block violates it today.".to_owned()
        } else {
            format!(
                "Will be allowed as exceptions: {} today that would block. Each is written to .drift/accepted.toml, so the commit check blocks only what is new.",
                count(blocking, "call violates it", "calls violate it")
            )
        };
        let not_sure_said = if not_sure == 0 {
            String::new()
        } else {
            format!(
                "Said, not blocking: {} drift is not sure of. {} allowed too, so a lock written later does not make {} new.",
                count(not_sure, "call", "calls"),
                if not_sure == 1 { "It is" } else { "They are" },
                if not_sure == 1 { "it" } else { "them" }
            )
        };
        let files = self
            .files
            .iter()
            .map(|file| {
                let mut said = format!("{}: {} blocking", file.file, file.blocking);
                if file.not_sure > 0 {
                    said.push_str(&format!(", {} not sure", file.not_sure));
                }
                said
            })
            .collect();
        let mut lock: Vec<String> = self
            .lock
            .iter()
            .map(|entry| {
                format!(
                    "{}{}: {}",
                    entry.package,
                    entry
                        .version
                        .as_deref()
                        .map(|version| format!(" {version}"))
                        .unwrap_or_default(),
                    entry.names.join(", ")
                )
            })
            .collect();
        if lock.is_empty() {
            lock = self.lock_changes.clone();
        }
        let accepted = blocking + not_sure;
        Confirm {
            heading: self.name(),
            body,
            written: self.written.clone(),
            blocking: blocking_said,
            not_sure: not_sure_said,
            files,
            lock,
            button: if accepted == 0 {
                "Write".to_owned()
            } else {
                format!("Write and Allow {accepted}")
            },
        }
    }
}

/// What is said once a choice is written (`flow.capabilities_promote`'s
/// answer).
#[must_use]
pub fn promoted_said(answer: &Value) -> String {
    let name = answer
        .get("requirement")
        .and_then(|requirement| requirement.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("The rule");
    let wrote = answer.get("wrote").cloned().unwrap_or(Value::Null);
    let accepted = wrote.get("accepted").and_then(Value::as_u64).unwrap_or(0);
    let mut said = format!("{name} is written");
    if accepted > 0 {
        said.push_str(&format!(
            ", {} allowed as exceptions",
            count(accepted, "call", "calls")
        ));
    }
    if wrote.get("lock").and_then(Value::as_bool) == Some(true) {
        said.push_str(", and the lock records what its packages do");
    }
    if answer.get("waits_for_seal").and_then(Value::as_bool) == Some(true) {
        said.push_str(". It waits for sign-off: Sign Off under Rules");
    }
    said
}

/// What is said once a capability is held no more
/// (`flow.capabilities_demote`'s answer).
#[must_use]
pub fn demoted_said(answer: &Value) -> String {
    let removed: Vec<&str> = answer
        .get("removed")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let orphaned = answer
        .get("orphaned")
        .and_then(Value::as_array)
        .map_or(0, Vec::len) as u64;
    let mut said = if removed.is_empty() {
        "Nothing enforced it".to_owned()
    } else {
        format!("{} is taken out", removed.join(", "))
    };
    if orphaned > 0 {
        said.push_str(&format!(
            ". {} it allowed {} orphaned in .drift/accepted.toml: nothing is violated by {} now, to take out under Allowed Exceptions",
            count(orphaned, "entry", "entries"),
            if orphaned == 1 { "is" } else { "are" },
            if orphaned == 1 { "it" } else { "them" }
        ));
    }
    if answer.get("waits_for_seal").and_then(Value::as_bool) == Some(true) {
        said.push_str(". It waits for sign-off");
    }
    said
}

// MARK: Packages

/// An effect a name of a package reaches, as drift read it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct NameEffect {
    pub effect: String,
    /// Whether it was worked out with no link by a name alone.
    #[serde(default)]
    pub certain: bool,
    /// Whether the package uses what it reads only inside.
    #[serde(default)]
    pub inside: bool,
}

/// A name of a package the folder calls.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct PackageName {
    pub name: String,
    #[serde(default)]
    pub calls: u64,
    #[serde(default)]
    pub recorded: bool,
    #[serde(default)]
    pub unresolved: bool,
    #[serde(default)]
    pub effects: Vec<NameEffect>,
}

/// A package the folder's files import, or one a package imports.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct Package {
    #[serde(default)]
    pub language: String,
    pub name: String,
    #[serde(default)]
    pub direct: bool,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub found: Option<String>,
    #[serde(default)]
    pub how: String,
    #[serde(default)]
    pub reaches: Vec<String>,
    #[serde(default)]
    pub native: bool,
    #[serde(default)]
    pub names: Vec<PackageName>,
    /// Of a package the lock records: the effects a person confirmed
    /// of it there, by their exact names (docs/capabilities.md,
    /// "Confirmed"). Only those block.
    #[serde(default)]
    pub confirmed: Vec<String>,
    /// The constants of an algorithm or a wire protocol its own files
    /// carry (`packs/constants.toml`): evidence for a person, which
    /// confirms nothing and never blocks.
    #[serde(default)]
    pub constants: Vec<crate::unclaimed::Evidence>,
}

/// How a package is known, in words.
#[must_use]
pub fn how_said(how: &str) -> &'static str {
    match how {
        "read" => "read where it is installed",
        "lock" => "as the lock records it",
        "declared" => "as a person declared it in the lock",
        "unknown" => "unknown: in no lock, and not installed here",
        _ => "known some other way",
    }
}

impl Package {
    /// "fakehttp 1.2.3".
    #[must_use]
    pub fn title(&self) -> String {
        match &self.version {
            Some(version) => format!("{} {version}", self.name),
            None => self.name.clone(),
        }
    }

    /// "read where it is installed  .  reaches env, net.http  .  2
    /// names called".
    #[must_use]
    pub fn detail(&self) -> String {
        let mut parts = vec![self.language.clone(), how_said(&self.how).to_owned()];
        if self.native {
            parts.push("compiled code: effects unknown".to_owned());
        }
        parts.push(if self.reaches.is_empty() {
            "reaches nothing".to_owned()
        } else {
            format!("reaches {}", self.reaches.join(", "))
        });
        if !self.names.is_empty() {
            parts.push(format!(
                "{} called",
                count(self.names.len() as u64, "name", "names")
            ));
        }
        if !self.confirmed.is_empty() {
            parts.push(format!("confirmed: {}", self.confirmed.join(", ")));
        }
        let waiting = self.unconfirmed();
        if !waiting.is_empty() {
            parts.push(format!("not confirmed: {}", waiting.join(", ")));
        }
        parts.retain(|part| !part.is_empty());
        parts.join(DOT)
    }

    /// Of a package the lock records as drift read it: the effects its
    /// names reach certainly, and not only inside, that no person
    /// confirmed. Its calls that reach them are said, and never block,
    /// until one does. What Confirm confirms.
    #[must_use]
    pub fn unconfirmed(&self) -> Vec<String> {
        if self.how != "lock" {
            return Vec::new();
        }
        let mut waiting: Vec<String> = self
            .names
            .iter()
            .flat_map(|name| &name.effects)
            .filter(|effect| effect.certain && !effect.inside)
            .map(|effect| effect.effect.clone())
            .filter(|effect| !self.confirmed.contains(effect))
            .collect();
        waiting.sort();
        waiting.dedup();
        waiting
    }

    /// The constants its own files carry, a line each, to say next to
    /// what drift read of it.
    #[must_use]
    pub fn evidence(&self) -> Vec<String> {
        crate::unclaimed::evidence_lines(&self.constants)
    }

    /// Whether Confirm has something to confirm.
    #[must_use]
    pub fn can_confirm(&self) -> bool {
        !self.unconfirmed().is_empty()
    }

    /// Whether Unconfirm has something to take back.
    #[must_use]
    pub fn can_unconfirm(&self) -> bool {
        self.how == "lock" && !self.confirmed.is_empty()
    }
}

/// What `flow.capabilities_confirm` and `flow.capabilities_unconfirm`
/// are asked for a package: every effect, as the lock records it.
#[must_use]
pub fn confirm_args(workspace: u64, package: &Package) -> Value {
    json!({
        "workspace": workspace,
        "package": package.name,
        "language": package.language,
    })
}

/// What a confirmation, or one taken back, came to, in a sentence.
#[must_use]
pub fn confirmation_said(answer: &Value, confirm: bool) -> String {
    let words = |key: &str| -> Vec<String> {
        answer
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|word| word.as_str().map(str::to_owned))
            .collect()
    };
    let package = answer.get("package").and_then(Value::as_str).unwrap_or("");
    let changed = words(if confirm { "added" } else { "removed" });
    if changed.is_empty() {
        return if confirm {
            format!("{package}: nothing more to confirm")
        } else {
            format!("{package}: nothing confirmed to take back")
        };
    }
    let them = if changed.len() == 1 { "it" } else { "them" };
    let mut said = if confirm {
        format!(
            "{package}: confirmed {}. Its calls that reach {them} block from now on where they violate a rule",
            changed.join(", ")
        )
    } else {
        format!(
            "{package}: took back {}. Its calls that reach {them} are said from now on, and do not block",
            changed.join(", ")
        )
    };
    if answer.get("waits_for_seal").and_then(Value::as_bool) == Some(true) {
        said.push_str(". It waits for sign-off, as any change to .drift does");
    }
    said
}

/// A lock entry that is not what is installed.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct Stale {
    pub name: String,
    #[serde(default)]
    pub locked: Option<String>,
    #[serde(default)]
    pub installed: Option<String>,
    #[serde(default)]
    pub why: String,
}

/// What `flow.packages_poll` says.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct Packages {
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub cancelled: bool,
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub files: u64,
    #[serde(default)]
    pub read: u64,
    #[serde(default)]
    pub package: String,
    #[serde(default)]
    pub packages_read: u64,
    #[serde(default)]
    pub packages_wanted: u64,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub packages: Vec<Package>,
    #[serde(default)]
    pub unrecorded: Vec<String>,
    #[serde(default)]
    pub unrecorded_names: Vec<String>,
    #[serde(default)]
    pub unknown: Vec<String>,
    #[serde(default)]
    pub stale: Vec<Stale>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub problems: Vec<String>,
    /// What the folder's manifests list that its lock does not record
    /// (docs/flow.md, New packages).
    #[serde(default)]
    pub not_recorded: Vec<NotRecorded>,
}

/// A dependency a manifest lists that `.drift/effects.lock` does not
/// record, as `flow.packages_poll` says one: where new packages block,
/// a commit that adds one is refused.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
pub struct NotRecorded {
    #[serde(default)]
    pub language: String,
    pub name: String,
    #[serde(default)]
    pub file: String,
    pub at: Place,
}

impl NotRecorded {
    /// Its row's title: its name.
    #[must_use]
    pub fn title(&self) -> String {
        self.name.clone()
    }

    /// Its row's line: its language, and where it is listed.
    #[must_use]
    pub fn detail(&self) -> String {
        format!(
            "{}  \u{b7}  {}:{}",
            self.language,
            self.file,
            self.at.line + 1
        )
    }
}

/// What `flow.capabilities_record` is asked to record `one` as: a
/// person's word that it reaches nothing (Record as None).
#[must_use]
pub fn record_none_args(workspace: u64, one: &NotRecorded) -> Value {
    json!({
        "workspace": workspace,
        "packages": [one.name],
        "language": one.language,
        "none": true,
    })
}

/// What a record (`flow.capabilities_record`) came to, in a line.
#[must_use]
pub fn record_said(answer: &Value) -> String {
    let names: Vec<&str> = answer
        .get("recorded")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|one| one.get("name").and_then(Value::as_str))
        .collect();
    let mut said = format!(
        "{} {} recorded in the lock as reaching nothing",
        names.join(", "),
        if names.len() == 1 { "is" } else { "are" }
    );
    if answer.get("waits_for_seal").and_then(Value::as_bool) == Some(true) {
        said.push_str(". It waits for sign-off, as any change to .drift does");
    }
    said
}

/// One of the lists of packages that want something done, with what it
/// means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageList {
    pub title: &'static str,
    pub meaning: &'static str,
    pub items: Vec<String>,
}

impl Packages {
    /// Whether it is under way.
    #[must_use]
    pub fn working(&self) -> bool {
        !self.done && !self.cancelled
    }

    /// How it is getting on, or what it found.
    #[must_use]
    pub fn said(&self) -> String {
        if self.cancelled {
            return "The read of the packages was called off.".to_owned();
        }
        if !self.done {
            return if self.phase == "packages" {
                format!(
                    "Reading the packages: {} of {} read{}...",
                    self.packages_read,
                    self.packages_wanted,
                    if self.package.is_empty() {
                        String::new()
                    } else {
                        format!(", now {}", self.package)
                    }
                )
            } else {
                format!(
                    "Reading the folder for its imports: {} of {} files...",
                    self.read, self.files
                )
            };
        }
        let used = self.used().count() as u64;
        if used == 0 {
            return "The folder imports no package drift can find.".to_owned();
        }
        format!(
            "The folder uses {}. {}",
            count(used, "package", "packages"),
            if self.locked {
                "Its effects lock is read first."
            } else {
                "It has no effects lock: what a package does is read where it is installed, one machine's answer until it is recorded."
            }
        )
    }

    /// The packages the folder's own files import, by name.
    pub fn used(&self) -> impl Iterator<Item = &Package> {
        self.packages.iter().filter(|package| package.direct)
    }

    /// The lists that want something done, each with what it means;
    /// only those with something in them.
    #[must_use]
    pub fn lists(&self) -> Vec<PackageList> {
        let mut unrecorded = self.unrecorded.clone();
        unrecorded.extend(self.unrecorded_names.iter().cloned());
        let all = [
            PackageList {
                title: "Unrecorded",
                meaning: "Read where installed and not in the lock: one machine's answer, and a call through one never blocks until it is recorded and a person confirms it.",
                items: unrecorded,
            },
            PackageList {
                title: "Not confirmed",
                meaning: "Recorded in the lock as drift read them, and confirmed by no person: calls of them are said and never block. Confirm what you vouch for.",
                items: self
                    .used()
                    .filter(|package| package.can_confirm())
                    .map(|package| {
                        format!("{}: {}", package.name, package.unconfirmed().join(", "))
                    })
                    .collect(),
            },
            PackageList {
                title: "Unknown",
                meaning: "In no lock and not installed here: nothing is known of what they do. Install them, or declare them in the lock.",
                items: self.unknown.clone(),
            },
            PackageList {
                title: "Stale",
                meaning: "The lock says one thing and what is installed is another. The lock is used all the same; record again to take what is installed.",
                items: self
                    .stale
                    .iter()
                    .map(|stale| format!("{}: {}", stale.name, stale.why))
                    .collect(),
            },
        ];
        all.into_iter()
            .filter(|list| !list.items.is_empty())
            .collect()
    }
}

/// What a write of the lock (`flow.lock_write`) says: a heading, and
/// what changed in words, a line each.
#[must_use]
pub fn lock_said(answer: &Value) -> (String, Vec<String>) {
    let lines: Vec<String> = answer
        .get("changes")
        .and_then(|changes| changes.get("lines"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|line| line.as_str().map(str::to_owned))
        .collect();
    let packages = answer.get("packages").and_then(Value::as_u64).unwrap_or(0);
    let written = answer.get("written").and_then(Value::as_bool) == Some(true);
    let differs = answer.get("differs").and_then(Value::as_bool) == Some(true);
    let heading = if written {
        format!(
            "The lock is written: {}. It waits for sign-off, as any change to .drift does",
            count(packages, "package", "packages")
        )
    } else if differs {
        format!(
            "Recording would change the lock ({} in it)",
            count(packages, "package", "packages")
        )
    } else {
        "The lock records the packages as they are: nothing to change".to_owned()
    };
    (heading, lines)
}

// MARK: Why a line is what it is

/// One of a file's effect sites, as `flow.effects` says it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct EffectSite {
    #[serde(default)]
    pub effect: String,
    #[serde(default)]
    pub module: String,
    #[serde(default)]
    pub name: String,
    pub at: Place,
    #[serde(default)]
    pub sure: bool,
}

/// The sites of `flow.effects`' answer on `line` (from 0).
#[must_use]
pub fn sites_on(answer: &Value, line: u64) -> Vec<EffectSite> {
    answer
        .get("effects")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|site| serde_json::from_value::<EffectSite>(site.clone()).ok())
        .filter(|site| site.at.line <= line && line <= site.at.end_line.max(site.at.line))
        .collect()
}

/// The capabilities `sites` carry, by what the folder goes by, each
/// once, in the order of `defined`.
#[must_use]
pub fn carried_by<'a>(sites: &[EffectSite], defined: &'a [Defined]) -> Vec<&'a Defined> {
    defined
        .iter()
        .filter(|capability| sites.iter().any(|site| capability.carries(&site.effect)))
        .collect()
}

/// A title in title case: "HTTP calls" is "HTTP Calls", "Configuration
/// and secrets" is "Configuration and Secrets".
fn titled(title: &str) -> String {
    title
        .split(' ')
        .enumerate()
        .map(|(at, word)| {
            if at > 0 && matches!(word, "and" | "or" | "of" | "the" | "a") {
                word.to_owned()
            } else {
                let mut letters = word.chars();
                letters
                    .next()
                    .map(|first| first.to_uppercase().chain(letters).collect())
                    .unwrap_or_default()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// What the editor's menu calls Why Is This (`flow.why_capability`) on a
/// line whose sites carry `carried`.
#[must_use]
pub fn why_title(carried: &[&Defined]) -> String {
    match carried.first() {
        Some(first) => format!("Why Is This {}?", titled(first.called())),
        None => "Why Is This a Capability?".to_owned(),
    }
}

/// What `flow.why` says of a place.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Why {
    #[serde(default)]
    pub call: Option<WhyOf>,
    #[serde(default)]
    pub function: Option<WhyOf>,
}

/// A call, or the function round a place, and each effect it reaches.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct WhyOf {
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub function: Option<String>,
    #[serde(default)]
    pub callee: Option<String>,
    #[serde(default)]
    pub effects: Vec<Reached>,
}

/// A chain to show: what it is, and its steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub heading: String,
    pub steps: Vec<Step>,
}

/// What Why Is This shows of `why`, asked at `line` (from 0): each
/// effect of the call on the line (or, where no call is written there,
/// of the function round it, those whose chain starts on the line if
/// any does) with the capabilities it carries and its chain; and a line
/// when there is none.
#[must_use]
pub fn why_shown(why: &Why, defined: &[Defined], line: u64) -> (String, Vec<Shown>) {
    let of = why
        .call
        .as_ref()
        .filter(|call| !call.effects.is_empty())
        .or(why.function.as_ref());
    let Some(of) = of.filter(|of| !of.effects.is_empty()) else {
        return (
            "Nothing on this line reaches a door of the runtime, or a package that does".to_owned(),
            Vec::new(),
        );
    };
    let heading = match (&of.callee, &of.function) {
        (Some(callee), _) => format!("{callee} reaches"),
        (None, Some(function)) => format!("{function} reaches"),
        (None, None) => format!("The top of {} reaches", of.file),
    };
    let here: Vec<&Reached> = of
        .effects
        .iter()
        .filter(|reached| {
            reached
                .lines
                .first()
                .and_then(|first| Step::parse(first).line)
                == Some(line)
        })
        .collect();
    let effects: Vec<&Reached> = if why.call.is_none() && !here.is_empty() {
        here
    } else {
        of.effects.iter().collect()
    };
    let shown = effects
        .into_iter()
        .map(|reached| {
            let titles: Vec<&str> = carried(&reached.effect, defined)
                .into_iter()
                .map(Defined::called)
                .collect();
            Shown {
                heading: if titles.is_empty() {
                    reached.heading()
                } else {
                    format!("{}: {}", titles.join(", "), reached.heading())
                },
                steps: reached.steps(),
            }
        })
        .collect();
    (heading, shown)
}

#[cfg(test)]
mod tests;
