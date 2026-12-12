//! Capabilities: the kinds of work a codebase wants done one way,
//! each told by the effects a place has at the edge of the language's
//! runtime (docs/capabilities.md).
//!
//! [`Capabilities`] is what drift ships (`packs/capabilities.toml`,
//! the same for every language), and, [`Capabilities::over`], that
//! with a folder's own `[[capability]]` tables over it
//! ([`CapabilityEntry`], among a [`Project`]'s). A folder's entry of a
//! shipped name changes the keys it writes and keeps the rest; one of
//! a new name adds a capability, which is the only way for one that no
//! effect tells: it lists the functions a person pointed at
//! (`functions`).
//!
//! A place carries a capability if its effect is one the capability
//! lists or is under one (`net.http` under `net`), and is not one it
//! excepts or under one of those ([`Capability::carries`]).
//!
//! What the function a person pointed at looked like then is kept as
//! `fingerprint` (`crate::Fingerprint::id`), and the look-alikes they
//! dismissed for good as `dismissed` (`crate::lookalike`).

use std::fs;

use drift_syntax::Packs;
use serde::{Deserialize, Serialize};

use crate::catalog::{Project, said};
use crate::effects::EFFECTS;

/// The file of the shipped capabilities, in the folder the packs are
/// in.
pub const CAPABILITIES_FILE: &str = "capabilities.toml";

/// One kind of work, and what tells it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Capability {
    /// What rules call it: `http`.
    pub name: String,
    /// What a person calls it: "HTTP calls".
    pub title: String,
    /// What it is to do, as it follows "one way to": "call out over
    /// HTTP".
    pub does: String,
    /// The effects that make a place one of its.
    pub effects: Vec<String>,
    /// The effects under those that do not.
    pub except: Vec<String>,
    /// Whether a program does it everywhere by its nature, so that it
    /// is said after every other.
    pub quiet: bool,
    /// The functions a person pointed at as ways of it, each
    /// `file::function`: a folder's own only.
    pub functions: Vec<String>,
    /// The ways the folder has chosen, each `file::function`, or a
    /// file for its top: a folder's own only.
    pub sanctioned: Vec<String>,
    /// Whether the folder wrote it, or changed it.
    pub folder: bool,
    /// How heavy a kind of work it is: of the capabilities a call of a
    /// package's name fits, only the heaviest are carried by it
    /// ([`Capabilities::carried`]).
    pub weight: u32,
    /// The packages a folder says do this, by the name they are
    /// imported by (`httpx`): a call of one of their names whose
    /// effects include one of `claims` carries this and no other
    /// capability of what it claims. A folder's own only.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub packages: Vec<String>,
    /// The effects a call of one of `packages` is claimed by, each with
    /// those under it. Left out: the roots of `effects` (`net` for
    /// `net.http`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<String>,
    /// The effects of other capabilities that may be this one though
    /// no table says so, each with those under it: a socket whose
    /// door names no protocol (`net.raw`) may speak HTTP, and a
    /// program that is run (`proc`) may call out ([`crate::may_carry`]).
    /// A call of such a door is said as not sure under a requirement
    /// over this, and never blocks.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub may_be: Vec<String>,
    /// What the sanctioned function looked like when a person pointed
    /// at it ([`crate::Fingerprint::id`]): a later read tells by it
    /// whether it changed. A folder's own only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// The look-alikes a person dismissed for good, each
    /// `file::function`. A folder's own only.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dismissed: Vec<String>,
    /// Words a package's own names use for this kind of work
    /// (`query`, `encrypt`): where the names of a package no capability
    /// carries use them, it is suggested as one that may do this
    /// ([`crate::unclaimed_packages`]). Nothing else reads them, and
    /// they are not said where the capabilities are (`flow.config`).
    #[serde(skip)]
    pub words: Vec<String>,
    /// The packages a person said are not this capability's, by the
    /// name they are imported by: never suggested for it again. A
    /// folder's own only.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dismissed_packages: Vec<String>,
}

/// The weight of a capability a folder adds and says none of.
pub const USUAL_WEIGHT: u32 = 50;

/// Whether `effect` is `wanted`, or one under it: `net.http` under
/// `net`.
pub(crate) fn under(wanted: &str, effect: &str) -> bool {
    effect == wanted
        || effect
            .strip_prefix(wanted)
            .is_some_and(|rest| rest.starts_with('.'))
}

impl Capability {
    /// Whether a place with `effect` carries this.
    #[must_use]
    pub fn carries(&self, effect: &str) -> bool {
        self.effects.iter().any(|wanted| under(wanted, effect))
            && !self.except.iter().any(|not| under(not, effect))
    }

    /// The effects a call of one of its `packages` is claimed by: what
    /// it says, or the roots of its effects.
    #[must_use]
    pub fn claimed(&self) -> Vec<String> {
        if !self.claims.is_empty() {
            return self.claims.clone();
        }
        let mut roots: Vec<String> = Vec::new();
        for effect in &self.effects {
            let root = effect.split('.').next().unwrap_or(effect).to_string();
            if !roots.contains(&root) {
                roots.push(root);
            }
        }
        roots
    }
}

/// A capability as a folder's `.drift/flow.toml` writes one, and as an
/// edit puts it ([`crate::Edit::Capability`]). A key left out of an
/// entry of a shipped name is as drift ships it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityEntry {
    /// What it is called: lower-case words with hyphens between.
    pub name: String,
    /// What a person calls it.
    #[serde(default)]
    pub title: Option<String>,
    /// What it is to do, after "one way to".
    #[serde(default)]
    pub does: Option<String>,
    /// The effects that make a place one of its.
    #[serde(default)]
    pub effects: Option<Vec<String>>,
    /// The effects under those that do not.
    #[serde(default)]
    pub except: Option<Vec<String>>,
    /// Whether it is said after every other.
    #[serde(default)]
    pub quiet: Option<bool>,
    /// The functions a person pointed at, each `file::function`.
    #[serde(default)]
    pub functions: Vec<String>,
    /// The ways chosen, each `file::function` or a file.
    #[serde(default)]
    pub sanctioned: Vec<String>,
    /// How heavy a kind of work it is (`Capability::weight`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<u32>,
    /// The packages that do it, by the name they are imported by.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packages: Vec<String>,
    /// The effects a call of one of `packages` is claimed by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claims: Option<Vec<String>>,
    /// The effects of other capabilities that may be this one
    /// (`Capability::may_be`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub may_be: Option<Vec<String>>,
    /// What the function pointed at looked like then
    /// ([`crate::Fingerprint::id`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// The look-alikes dismissed for good, each `file::function`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dismissed: Vec<String>,
    /// Words a package's own names use for this kind of work
    /// (`Capability::words`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<Vec<String>>,
    /// The packages dismissed for good as this capability's
    /// (`Capability::dismissed_packages`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dismissed_packages: Vec<String>,
}

/// Whether `name` is lower-case words and numbers with hyphens
/// between.
fn kebab(name: &str) -> bool {
    !name.is_empty()
        && name.split('-').all(|word| {
            !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// Whether `said` is a fingerprint as drift writes one
/// ([`crate::Fingerprint::id`]): its recipe's version, `f` and a
/// number, then `-` and twelve hexadecimal digits.
fn fingerprint_written(said: &str) -> bool {
    let Some((recipe, number)) = said.split_once('-') else {
        return false;
    };
    recipe.len() > 1
        && recipe.starts_with('f')
        && recipe[1..].chars().all(|c| c.is_ascii_digit())
        && number.len() == 12
        && number
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

/// What is wrong with `entry` on its own, if anything is.
fn wrong(entry: &CapabilityEntry) -> Option<String> {
    let name = &entry.name;
    if !kebab(name) {
        return Some(format!(
            "a capability is called \"{name}\": a name is lower-case words with hyphens between \
             (\"feature-flags\")"
        ));
    }
    for (key, text) in [("title", &entry.title), ("does", &entry.does)] {
        if text.as_ref().is_some_and(|text| text.trim().is_empty()) {
            return Some(format!("the capability \"{name}\" has an empty {key}"));
        }
    }
    let effects = entry.effects.as_deref().unwrap_or_default();
    let except = entry.except.as_deref().unwrap_or_default();
    let claims = entry.claims.as_deref().unwrap_or_default();
    let may_be = entry.may_be.as_deref().unwrap_or_default();
    if let Some(unknown) = effects
        .iter()
        .chain(except)
        .chain(claims)
        .chain(may_be)
        .find(|effect| !EFFECTS.contains(&effect.as_str()))
    {
        return Some(format!(
            "the capability \"{name}\" names the effect \"{unknown}\", which is none: the effects \
             are {}",
            EFFECTS.join(", ")
        ));
    }
    // What is excepted is under what is listed, where both are said:
    // of a shipped name with only one of them, the other is not known
    // here.
    if entry.effects.is_some()
        && let Some(outside) = except
            .iter()
            .find(|not| !effects.iter().any(|wanted| under(wanted, not)))
    {
        return Some(format!(
            "the capability \"{name}\" excepts \"{outside}\", which is under none of its effects"
        ));
    }
    for (key, places) in [
        ("functions", &entry.functions),
        ("sanctioned", &entry.sanctioned),
        ("dismissed", &entry.dismissed),
    ] {
        if places.iter().any(|place| place.trim().is_empty()) {
            return Some(format!(
                "the capability \"{name}\" has an empty place among its {key}"
            ));
        }
    }
    for (key, packages) in [
        ("packages", &entry.packages),
        ("dismissed_packages", &entry.dismissed_packages),
    ] {
        if let Some(package) = packages.iter().find(|package| {
            let package = package.trim();
            package.is_empty() || package.contains(char::is_whitespace)
        }) {
            return Some(format!(
                "the capability \"{name}\" has \"{package}\" among its {key}: a package is the \
                 name it is imported by (\"httpx\")"
            ));
        }
    }
    if let Some(word) = entry.words.iter().flatten().find(|word| {
        word.is_empty()
            || !word
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    }) {
        return Some(format!(
            "the capability \"{name}\" has \"{word}\" among its words: a word is lower-case \
             letters and numbers (\"query\")"
        ));
    }
    if entry.claims.is_some() && entry.packages.is_empty() {
        return Some(format!(
            "the capability \"{name}\" says claims and no packages: claims say which calls of its \
             packages are its own"
        ));
    }
    if entry.claims.as_ref().is_some_and(Vec::is_empty) {
        return Some(format!(
            "the capability \"{name}\" claims no effect: leave claims out for the roots of its \
             effects"
        ));
    }
    if let Some(said) = &entry.fingerprint
        && !fingerprint_written(said)
    {
        return Some(format!(
            "the capability \"{name}\" has the fingerprint \"{said}\": a fingerprint is what drift \
             wrote when the function was pointed at (\"f1-\" and twelve hexadecimal digits)"
        ));
    }
    if entry.weight == Some(0) {
        return Some(format!(
            "the capability \"{name}\" weighs 0: a weight is a whole number from 1"
        ));
    }
    None
}

/// `entries`, a folder's, if each is one that can be read and no two
/// have one name.
pub(crate) fn checked(entries: Vec<CapabilityEntry>) -> Result<Vec<CapabilityEntry>, String> {
    let mut seen: Vec<&str> = Vec::new();
    for entry in &entries {
        if let Some(why) = wrong(entry) {
            return Err(why);
        }
        if seen.contains(&entry.name.as_str()) {
            return Err(format!(
                "there are two capabilities called \"{}\"",
                entry.name
            ));
        }
        seen.push(&entry.name);
    }
    Ok(entries)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShippedEntry {
    name: String,
    title: String,
    does: String,
    #[serde(default)]
    effects: Vec<String>,
    #[serde(default)]
    except: Vec<String>,
    #[serde(default)]
    quiet: bool,
    #[serde(default)]
    weight: Option<u32>,
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    may_be: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShippedFile {
    #[serde(default, rename = "capability")]
    capabilities: Vec<ShippedEntry>,
}

/// The capabilities there are: drift's, or drift's with a folder's
/// over them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    all: Vec<Capability>,
}

impl Capabilities {
    /// Reads a `capabilities.toml`. An entry that is wrong is left
    /// out and said; text that is not TOML is no capabilities and one
    /// thing wrong.
    #[must_use]
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let file: ShippedFile = match toml::from_str(text) {
            Ok(file) => file,
            Err(why) => return (Self::default(), vec![said(&why, text)]),
        };
        let mut all: Vec<Capability> = Vec::new();
        let mut problems = Vec::new();
        for entry in file.capabilities {
            let as_entry = CapabilityEntry {
                name: entry.name.clone(),
                title: Some(entry.title.clone()),
                does: Some(entry.does.clone()),
                effects: Some(entry.effects.clone()),
                except: Some(entry.except.clone()),
                weight: entry.weight,
                words: Some(entry.words.clone()),
                may_be: Some(entry.may_be.clone()),
                ..CapabilityEntry::default()
            };
            if let Some(why) = wrong(&as_entry) {
                problems.push(why);
                continue;
            }
            if entry.effects.is_empty() {
                problems.push(format!(
                    "the capability \"{}\" has no effects: it would find nothing",
                    entry.name
                ));
                continue;
            }
            if all.iter().any(|had| had.name == entry.name) {
                problems.push(format!(
                    "there are two capabilities called \"{}\": the first is kept",
                    entry.name
                ));
                continue;
            }
            all.push(Capability {
                name: entry.name,
                title: entry.title,
                does: entry.does,
                effects: entry.effects,
                except: entry.except,
                quiet: entry.quiet,
                functions: Vec::new(),
                sanctioned: Vec::new(),
                folder: false,
                weight: entry.weight.unwrap_or(USUAL_WEIGHT),
                packages: Vec::new(),
                claims: Vec::new(),
                may_be: entry.may_be,
                fingerprint: None,
                dismissed: Vec::new(),
                words: entry.words,
                dismissed_packages: Vec::new(),
            });
        }
        (Self { all }, problems)
    }

    /// Reads the `capabilities.toml` in the folder `packs` are in, and
    /// says what was wrong with it. No file is no capabilities and
    /// nothing wrong: a folder of packs from before there were any.
    #[must_use]
    pub fn load(packs: &Packs) -> (Self, Vec<String>) {
        let Some(folder) = packs.all().iter().find_map(|pack| pack.root.parent()) else {
            return (Self::default(), Vec::new());
        };
        let Ok(text) = fs::read_to_string(folder.join(CAPABILITIES_FILE)) else {
            return (Self::default(), Vec::new());
        };
        let (read, problems) = Self::parse(&text);
        let problems = problems
            .into_iter()
            .map(|why| format!("{CAPABILITIES_FILE}: {}", why.trim()))
            .collect();
        (read, problems)
    }

    /// These with `project`'s own over them, and what of the folder's
    /// could not be used. An entry of a name these have changes the
    /// keys it writes (`title`, `does`, `effects`, `except`, `quiet`,
    /// `weight`, `words`)
    /// and keeps the rest, where it stands; one of a new name is added
    /// after them, called by its name where it gives no title, and is
    /// left out and said if it has neither effects nor functions.
    /// `functions` and `sanctioned` are always the folder's.
    #[must_use]
    pub fn over(&self, project: &Project) -> (Self, Vec<String>) {
        let mut all = self.all.clone();
        let mut problems = Vec::new();
        for entry in project.capabilities() {
            let position = all.iter().position(|had| had.name == entry.name);
            let mut made = match position {
                Some(at) => all[at].clone(),
                None => Capability {
                    name: entry.name.clone(),
                    title: entry.name.clone(),
                    does: format!("do {}", entry.name),
                    weight: USUAL_WEIGHT,
                    ..Capability::default()
                },
            };
            if let Some(title) = &entry.title {
                made.title.clone_from(title);
            }
            if let Some(does) = &entry.does {
                made.does.clone_from(does);
            }
            if let Some(effects) = &entry.effects {
                made.effects.clone_from(effects);
            }
            if let Some(except) = &entry.except {
                made.except.clone_from(except);
            }
            if let Some(quiet) = entry.quiet {
                made.quiet = quiet;
            }
            if let Some(weight) = entry.weight {
                made.weight = weight;
            }
            if let Some(words) = &entry.words {
                made.words.clone_from(words);
            }
            if let Some(may_be) = &entry.may_be {
                made.may_be.clone_from(may_be);
            }
            made.functions.clone_from(&entry.functions);
            made.sanctioned.clone_from(&entry.sanctioned);
            made.packages = entry
                .packages
                .iter()
                .map(|package| package.trim().to_string())
                .collect();
            made.claims = entry.claims.clone().unwrap_or_default();
            made.fingerprint.clone_from(&entry.fingerprint);
            made.dismissed.clone_from(&entry.dismissed);
            made.dismissed_packages = entry
                .dismissed_packages
                .iter()
                .map(|package| package.trim().to_string())
                .collect();
            made.folder = true;
            if made.effects.is_empty() && made.functions.is_empty() {
                problems.push(format!(
                    "the capability \"{}\" has neither effects nor functions{}: it would find \
                     nothing",
                    made.name,
                    if position.is_some() {
                        ""
                    } else {
                        ", and is not one drift ships"
                    }
                ));
                if let Some(at) = position {
                    all.remove(at);
                }
                continue;
            }
            match position {
                Some(at) => all[at] = made,
                None => all.push(made),
            }
        }
        (Self { all }, problems)
    }

    /// Each, in the order they are written: drift's, then the
    /// folder's new ones.
    #[must_use]
    pub fn all(&self) -> &[Capability] {
        &self.all
    }

    /// The one called `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Capability> {
        self.all.iter().find(|capability| capability.name == name)
    }
}

impl Capabilities {
    /// Which capabilities each of `sites` (a file's effect sites, in
    /// its order) carries, by their place in [`Capabilities::all`].
    ///
    /// A door of a pack's table has one effect, and carries each
    /// capability that effect fits. A call of a package's name has
    /// every effect the name reaches, and most of them are incidental
    /// (`requests.get` reads the environment and the clock on its way
    /// to the network), so it carries only the heaviest of the
    /// capabilities its effects fit, all of them where they weigh the
    /// same: one call is one kind of work. Where any of its effects
    /// that fits a capability is `certain`, only those decide and
    /// carry: an effect reached through a link by a method's name
    /// beside them is a guess, not the call's work (`send_file` reads
    /// a file; that an ETag might be a digest is a guess). A call
    /// whose every effect is a guess carries the heaviest of them,
    /// and never holds ([`crate::EffectSite::holds`]): it is said. An
    /// environment read the package uses only inside itself (`inside`:
    /// a debug switch) is not certain, is weighed only where nothing
    /// else fits, and never outweighs what is certain. A
    /// certain effect with a heavier guess beside it carries its own
    /// capability and does not hold either ([`CarriedBy::outweighed`]):
    /// which of the two is the call's work cannot be told. A
    /// capability that names the
    /// package among its `packages` claims a call of it whose effects
    /// include one it `claims` (`net`, for `http`): the call then
    /// carries that capability and no other, whatever weighs more.
    /// This is the one place that is decided; the census and a
    /// requirement over a capability both ask it.
    #[must_use]
    pub fn carried(&self, sites: &[crate::EffectSite]) -> CarriedBy {
        let fits = |effect: &str| -> Vec<usize> {
            self.all
                .iter()
                .enumerate()
                .filter(|(_, capability)| capability.carries(effect))
                .map(|(at, _)| at)
                .collect()
        };
        let mut carried: Vec<Vec<usize>> = vec![Vec::new(); sites.len()];
        let mut outweighed: Vec<bool> = vec![false; sites.len()];
        let mut claimed: Vec<bool> = vec![false; sites.len()];
        // The sites of one call of a package's name, together.
        let mut calls: std::collections::BTreeMap<(usize, usize, &str, &str), Vec<usize>> =
            std::collections::BTreeMap::new();
        for (index, site) in sites.iter().enumerate() {
            if site.origin == crate::Origin::Table {
                carried[index] = fits(&site.effect);
            } else {
                calls
                    .entry((
                        site.bytes.start,
                        site.bytes.end,
                        site.module.as_str(),
                        site.name.as_str(),
                    ))
                    .or_default()
                    .push(index);
            }
        }
        for ((_, _, module, _), indices) in calls {
            let package = crate::summary::package(module);
            let claimers: Vec<usize> = self
                .all
                .iter()
                .enumerate()
                .filter(|(_, capability)| {
                    capability.packages.iter().any(|named| {
                        // By its first name, or by its whole name where
                        // that is a path (Go's `github.com/a/b`).
                        named == package
                            || module
                                .strip_prefix(named.as_str())
                                .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '/']))
                    }) && indices.iter().any(|index| {
                        capability
                            .claimed()
                            .iter()
                            .any(|claim| under(claim, &sites[*index].effect))
                    })
                })
                .map(|(at, _)| at)
                .collect();
            if !claimers.is_empty() {
                for index in &indices {
                    claimed[*index] = true;
                    let effect = &sites[*index].effect;
                    carried[*index] = claimers
                        .iter()
                        .copied()
                        .filter(|at| {
                            self.all[*at]
                                .claimed()
                                .iter()
                                .any(|claim| under(claim, effect))
                        })
                        .collect();
                }
                continue;
            }
            let fitting: Vec<Vec<usize>> = indices
                .iter()
                .map(|index| fits(&sites[*index].effect))
                .collect();
            // What the call certainly does decides, where it certainly
            // does something a capability is: a guess beside it is
            // not the call's work.
            let certain = indices
                .iter()
                .zip(&fitting)
                .any(|(index, fit)| sites[*index].certain && !fit.is_empty());
            // What the package reads only for itself (`inside`) is no
            // work of the call's: it is weighed only where nothing
            // else is.
            let plain = indices
                .iter()
                .zip(&fitting)
                .any(|(index, fit)| !sites[*index].inside && !fit.is_empty());
            let counts = |index: usize| {
                if certain {
                    sites[index].certain
                } else {
                    !plain || !sites[index].inside
                }
            };
            let heaviest = indices
                .iter()
                .zip(&fitting)
                .filter(|(index, _)| counts(**index))
                .flat_map(|(_, fit)| fit)
                .map(|at| self.all[*at].weight)
                .max()
                .unwrap_or(0);
            // A guess heavier than what is certain may be the call's
            // work, and what is certain incidental to it. What is
            // read inside is known not to be.
            let guessed = indices
                .iter()
                .zip(&fitting)
                .filter(|(index, _)| !sites[**index].certain && !sites[**index].inside)
                .flat_map(|(_, fit)| fit)
                .map(|at| self.all[*at].weight)
                .max()
                .unwrap_or(0);
            for (index, fit) in indices.iter().zip(fitting) {
                if !counts(*index) {
                    continue;
                }
                carried[*index] = fit
                    .into_iter()
                    .filter(|at| self.all[*at].weight == heaviest)
                    .collect();
                outweighed[*index] = certain && guessed > heaviest;
            }
        }
        CarriedBy {
            by: carried,
            outweighed,
            claimed,
        }
    }
}

/// Which capabilities each site of a file carries
/// ([`Capabilities::carried`]), by its place in the file's sites.
#[derive(Clone, Debug, Default)]
pub struct CarriedBy {
    /// For each site, the capabilities it carries, by their place in
    /// [`Capabilities::all`].
    pub by: Vec<Vec<usize>>,
    /// For each site, whether a heavier effect reached only by a guess
    /// sits beside it on the same call: what the site certainly does
    /// may then be incidental to the call's work (`requests.get`
    /// reads `HTTP_PROXY` on its way to the network, which it reaches
    /// by a method's name), and it does not hold whatever it is.
    pub outweighed: Vec<bool>,
    /// For each site, whether a capability that names its package among
    /// its `packages` claims it: a person said what calls of that
    /// package are.
    pub claimed: Vec<bool>,
}

impl CarriedBy {
    /// Whether the site at `index` of `sites` holds as what it
    /// carries: it holds ([`crate::EffectSite::holds`]) and is not
    /// outweighed by a guess. A call of a package a person claimed for
    /// a capability holds by the claim, as a confirmation of what it
    /// reaches: sure, and certain or declared
    /// ([`crate::EffectSite::holds_once_confirmed`]).
    #[must_use]
    pub fn holds(&self, sites: &[crate::EffectSite], index: usize) -> bool {
        let holds = if self.claimed.get(index).copied().unwrap_or(false) {
            sites[index].holds_once_confirmed()
        } else {
            sites[index].holds()
        };
        holds && !self.outweighed(index)
    }

    /// Whether the site at `index` would hold as what it carries once a
    /// person confirmed its effect of its package: what the gate says
    /// would block then.
    #[must_use]
    pub fn would_hold(&self, sites: &[crate::EffectSite], index: usize) -> bool {
        sites[index].holds_once_confirmed() && !self.outweighed(index)
    }

    fn outweighed(&self, index: usize) -> bool {
        self.outweighed.get(index).copied().unwrap_or(false)
    }
}

impl std::ops::Index<usize> for CarriedBy {
    type Output = Vec<usize>;

    fn index(&self, index: usize) -> &Vec<usize> {
        &self.by[index]
    }
}
