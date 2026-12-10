//! The effects lock: `.drift/effects.lock`, what was read of a
//! folder's dependencies, written down so that the same commit gets
//! the same answer on every machine.
//!
//! For each package the folder uses: its language, its name, the
//! version and a digest of what was read, how it is known (`read` by
//! drift, or `declared` by a person), the effects it reaches at all
//! (`reaches`), and for each of its names the folder calls, the
//! effects that name reaches: each with whether every call between
//! the name and the runtime's door was worked out by an import or as
//! a function's own (`certain`), and the door (`via`). An effect
//! configuration is told by that the package reads only for itself,
//! and does not hand out of the name, says so (`inside = true`, with
//! `certain = false`: docs/flow.md, "Handed out").
//!
//! It is written one way ([`Lock::written`]): packages by language
//! and name, names and effects in order, one fixed layout, and
//! nothing of when or where, so that a lock written twice from the
//! same packages is the same bytes. A person may write an entry that
//! says `how = "declared"` for a package drift cannot read (compiled,
//! or not installed where drift runs); a rewrite keeps those as they
//! are said, though not their comments.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::EFFECTS;
use crate::catalog::said;

/// Where a folder's lock is, from its root.
pub const LOCK: &str = ".drift/effects.lock";

/// The layout a lock is written in.
const VERSION: u32 = 1;

/// How a package's effects are known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LockedHow {
    /// drift read the package where it was installed.
    #[default]
    Read,
    /// A person wrote the entry.
    Declared,
}

impl LockedHow {
    /// How a lock writes it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Declared => "declared",
        }
    }
}

/// One effect a name reaches.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct LockedEffect {
    /// The effect.
    pub effect: String,
    /// Whether no call between the name and the door was worked out
    /// by a name alone.
    pub certain: bool,
    /// The door at the end: `http.client.HTTPConnection`. Empty where
    /// a person declared the effect and named none.
    pub via: String,
    /// Whether what the package read is used inside it and not handed
    /// out of the name (a debug switch): then not certain.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inside: bool,
}

/// One name of a package that the folder calls.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LockedName {
    /// The name, written out from its package: `requests.get`.
    pub name: String,
    /// The effects it reaches, by effect.
    pub effects: Vec<LockedEffect>,
    /// Whether the name was not found in the package where it was
    /// read (it is made as the package runs): its effects are not
    /// known, and are not none.
    pub unresolved: bool,
}

/// One package.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Locked {
    /// The language whose files import it: `python`.
    pub language: String,
    /// The name it is imported by.
    pub name: String,
    /// Its version, where one was found.
    pub version: Option<String>,
    /// What was read of it, as a number: its files' paths and text.
    pub digest: Option<String>,
    /// How its effects are known.
    pub how: LockedHow,
    /// Every effect a sure site in it, or in a package it imports,
    /// has: what none of its names can go beyond.
    pub reaches: Vec<String>,
    /// For a declared package: the effects of every name of it that
    /// is not listed.
    pub effects: Vec<String>,
    /// The names the folder calls, in order.
    pub names: Vec<LockedName>,
}

/// A folder's lock.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Lock {
    /// Its packages, by language and name.
    pub packages: Vec<Locked>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EffectFile {
    effect: String,
    certain: Option<bool>,
    via: Option<String>,
    #[serde(default)]
    inside: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NameFile {
    name: String,
    #[serde(default)]
    effects: Vec<EffectFile>,
    #[serde(default)]
    unresolved: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PackageFile {
    language: String,
    name: String,
    version: Option<String>,
    digest: Option<String>,
    how: Option<String>,
    #[serde(default)]
    reaches: Vec<String>,
    #[serde(default)]
    effects: Vec<String>,
    #[serde(default, rename = "name_used")]
    names: Vec<NameFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LockFile {
    version: Option<u32>,
    #[serde(default, rename = "package")]
    packages: Vec<PackageFile>,
}

/// `text` as TOML writes a string.
fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn list(words: &[String]) -> String {
    let quoted: Vec<String> = words.iter().map(|word| quoted(word)).collect();
    format!("[{}]", quoted.join(", "))
}

/// The effects `named` that are none, said of `of`.
fn not_effects(of: &str, named: &[String]) -> Option<String> {
    let wrong: Vec<&str> = named
        .iter()
        .map(String::as_str)
        .filter(|effect| !EFFECTS.contains(effect))
        .collect();
    (!wrong.is_empty()).then(|| {
        format!(
            "{of} has an effect that is none ({}): an effect is one of {}",
            wrong.join(", "),
            EFFECTS.join(", ")
        )
    })
}

fn checked(package: PackageFile) -> Result<Locked, String> {
    let name = package.name.trim().to_string();
    let language = package.language.trim().to_string();
    if name.is_empty() || language.is_empty() {
        return Err("a package has no name or no language".to_string());
    }
    let of = format!("the package {name}");
    let how = match package.how.as_deref().map(str::trim) {
        None | Some("read") => LockedHow::Read,
        Some("declared") => LockedHow::Declared,
        Some(other) => {
            return Err(format!(
                "{of} says how = \"{other}\": it is read (by drift) or declared (by a person)"
            ));
        }
    };
    if let Some(why) = not_effects(&of, &package.reaches) {
        return Err(why);
    }
    if let Some(why) = not_effects(&of, &package.effects) {
        return Err(why);
    }
    if how == LockedHow::Read && !package.effects.is_empty() {
        return Err(format!(
            "{of} has effects of its own and says it was read: only a declared package says what \
             every name of it does"
        ));
    }
    let mut names: Vec<LockedName> = Vec::new();
    for entry in package.names {
        let written = entry.name.trim().to_string();
        let inside = crate::packages::name_of(&language, &name, &written);
        if !inside {
            return Err(format!(
                "{of} has the name \"{written}\", which is not one of its own: a name is written \
                 out from the package ({name}.get)"
            ));
        }
        let said: Vec<String> = entry
            .effects
            .iter()
            .map(|effect| effect.effect.trim().to_string())
            .collect();
        if let Some(why) = not_effects(&format!("{written}, of {of},"), &said) {
            return Err(why);
        }
        if names.iter().any(|had| had.name == written) {
            return Err(format!("{of} has the name \"{written}\" twice"));
        }
        let mut effects: Vec<LockedEffect> = entry
            .effects
            .into_iter()
            .map(|effect| LockedEffect {
                effect: effect.effect.trim().to_string(),
                certain: effect.certain.unwrap_or(true) && !effect.inside,
                via: effect.via.unwrap_or_default(),
                inside: effect.inside,
            })
            .collect();
        effects.sort();
        effects.dedup_by(|a, b| a.effect == b.effect);
        names.push(LockedName {
            name: written,
            effects,
            unresolved: entry.unresolved,
        });
    }
    names.sort_by(|a, b| a.name.cmp(&b.name));
    let sorted = |mut words: Vec<String>| {
        words.sort();
        words.dedup();
        words
    };
    Ok(Locked {
        language,
        name,
        version: package.version,
        digest: package.digest,
        how,
        reaches: sorted(package.reaches),
        effects: sorted(package.effects),
        names,
    })
}

impl Lock {
    /// Reads a lock: its packages, and what is wrong with it. An
    /// entry that is wrong is left out and said; the rest stand. A
    /// file that cannot be read at all, or is of a layout this drift
    /// does not know, has no packages.
    #[must_use]
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let file: LockFile = match toml::from_str(text) {
            Ok(file) => file,
            Err(wrong) => return (Self::default(), vec![said(&wrong, text)]),
        };
        if let Some(version) = file.version
            && version != VERSION
        {
            return (
                Self::default(),
                vec![format!(
                    "it is written in layout {version}, and this drift reads layout {VERSION}"
                )],
            );
        }
        let mut packages: Vec<Locked> = Vec::new();
        let mut problems = Vec::new();
        for package in file.packages {
            match checked(package) {
                Ok(package) => {
                    if packages
                        .iter()
                        .any(|had| had.language == package.language && had.name == package.name)
                    {
                        problems.push(format!(
                            "the package {} is there twice: the first stands",
                            package.name
                        ));
                    } else {
                        packages.push(package);
                    }
                }
                Err(why) => problems.push(why),
            }
        }
        packages.sort_by(|a, b| (&a.language, &a.name).cmp(&(&b.language, &b.name)));
        (Self { packages }, problems)
    }

    /// The entry of the package `name` of `language`.
    #[must_use]
    pub fn package(&self, language: &str, name: &str) -> Option<&Locked> {
        self.packages
            .iter()
            .find(|package| package.language == language && package.name == name)
    }

    /// The lock as its file is written: the same bytes for the same
    /// packages, every time.
    #[must_use]
    pub fn written(&self) -> String {
        let mut packages: Vec<&Locked> = self.packages.iter().collect();
        packages.sort_by(|a, b| (&a.language, &a.name).cmp(&(&b.language, &b.name)));
        let mut out = String::from(
            "# What drift read of this folder's dependencies (docs/flow.md, \"The effects\n\
             # lock\"). An entry that says how = \"read\" is drift's: write it again\n\
             # (flow.lock_write), do not edit it. One that says how = \"declared\" is a\n\
             # person's, and is kept as it is said.\n",
        );
        out.push_str(&format!("version = {VERSION}\n"));
        for package in packages {
            out.push_str("\n[[package]]\n");
            out.push_str(&format!("language = {}\n", quoted(&package.language)));
            out.push_str(&format!("name = {}\n", quoted(&package.name)));
            if let Some(version) = &package.version {
                out.push_str(&format!("version = {}\n", quoted(version)));
            }
            if let Some(digest) = &package.digest {
                out.push_str(&format!("digest = {}\n", quoted(digest)));
            }
            out.push_str(&format!("how = {}\n", quoted(package.how.word())));
            let mut reaches = package.reaches.clone();
            reaches.sort();
            reaches.dedup();
            if !(reaches.is_empty() && package.how == LockedHow::Declared) {
                out.push_str(&format!("reaches = {}\n", list(&reaches)));
            }
            if !package.effects.is_empty() {
                let mut effects = package.effects.clone();
                effects.sort();
                effects.dedup();
                out.push_str(&format!("effects = {}\n", list(&effects)));
            }
            let mut names: Vec<&LockedName> = package.names.iter().collect();
            names.sort_by(|a, b| a.name.cmp(&b.name));
            for name in names {
                out.push_str("\n[[package.name_used]]\n");
                out.push_str(&format!("name = {}\n", quoted(&name.name)));
                if name.unresolved {
                    out.push_str("unresolved = true\n");
                }
                let mut effects: Vec<&LockedEffect> = name.effects.iter().collect();
                effects.sort();
                if effects.is_empty() {
                    out.push_str("effects = []\n");
                    continue;
                }
                out.push_str("effects = [\n");
                for effect in effects {
                    out.push_str(&format!(
                        "    {{ effect = {}, certain = {}, via = {}{} }},\n",
                        quoted(&effect.effect),
                        effect.certain,
                        quoted(&effect.via),
                        if effect.inside { ", inside = true" } else { "" },
                    ));
                }
                out.push_str("]\n");
            }
        }
        out
    }

    /// What differs between `before` and this, the lock written after
    /// it.
    #[must_use]
    pub fn changes(&self, before: &Lock) -> LockChanges {
        let key = |package: &Locked| (package.language.clone(), package.name.clone());
        let was: BTreeMap<(String, String), &Locked> = before
            .packages
            .iter()
            .map(|package| (key(package), package))
            .collect();
        let is: BTreeMap<(String, String), &Locked> = self
            .packages
            .iter()
            .map(|package| (key(package), package))
            .collect();
        let mut changes = LockChanges::default();
        let versioned = |package: &Locked| match &package.version {
            Some(version) => format!("{} {version}", package.name),
            None => package.name.clone(),
        };
        for (at, package) in &is {
            let Some(old) = was.get(at) else {
                changes.packages_added.push(package.name.clone());
                changes.lines.push(format!(
                    "{} is added ({}), with {} of its names",
                    versioned(package),
                    package.how.word(),
                    package.names.len()
                ));
                continue;
            };
            let mut changed = false;
            if old.version != package.version {
                changed = true;
                changes.lines.push(format!(
                    "{} was {} and is {}",
                    package.name,
                    old.version.as_deref().unwrap_or("of no version"),
                    package.version.as_deref().unwrap_or("of no version"),
                ));
            } else if old.digest != package.digest {
                changed = true;
                changes.lines.push(format!(
                    "{} is the same version and not the same files",
                    versioned(package)
                ));
            }
            if old.how != package.how {
                changed = true;
                changes.lines.push(format!(
                    "{} was {} and is {}",
                    package.name,
                    old.how.word(),
                    package.how.word()
                ));
            }
            let reached = |package: &Locked| -> BTreeSet<String> {
                package
                    .reaches
                    .iter()
                    .chain(&package.effects)
                    .cloned()
                    .collect()
            };
            let (old_reaches, new_reaches) = (reached(old), reached(package));
            for effect in new_reaches.difference(&old_reaches) {
                changed = true;
                changes
                    .effects_gained
                    .push(format!("{}: {effect}", package.name));
                changes
                    .lines
                    .push(format!("{} now reaches {effect}", package.name));
            }
            for effect in old_reaches.difference(&new_reaches) {
                changed = true;
                changes
                    .effects_lost
                    .push(format!("{}: {effect}", package.name));
                changes
                    .lines
                    .push(format!("{} no longer reaches {effect}", package.name));
            }
            let old_names: BTreeMap<&str, &LockedName> = old
                .names
                .iter()
                .map(|name| (name.name.as_str(), name))
                .collect();
            let new_names: BTreeMap<&str, &LockedName> = package
                .names
                .iter()
                .map(|name| (name.name.as_str(), name))
                .collect();
            let effects_of = |name: &LockedName| -> BTreeSet<String> {
                name.effects
                    .iter()
                    .map(|effect| effect.effect.clone())
                    .collect()
            };
            for (name, entry) in &new_names {
                let Some(had) = old_names.get(name) else {
                    changed = true;
                    changes.names_added.push((*name).to_string());
                    let effects: Vec<String> = effects_of(entry).into_iter().collect();
                    changes.lines.push(if effects.is_empty() {
                        format!("{name} is added: no effect")
                    } else {
                        format!("{name} is added: {}", effects.join(", "))
                    });
                    continue;
                };
                let (old_effects, new_effects) = (effects_of(had), effects_of(entry));
                for effect in new_effects.difference(&old_effects) {
                    changed = true;
                    changes.effects_gained.push(format!("{name}: {effect}"));
                    changes.lines.push(format!("{name} gains {effect}"));
                }
                for effect in old_effects.difference(&new_effects) {
                    changed = true;
                    changes.effects_lost.push(format!("{name}: {effect}"));
                    changes.lines.push(format!("{name} loses {effect}"));
                }
                for effect in &entry.effects {
                    let before = had.effects.iter().find(|had| had.effect == effect.effect);
                    if let Some(before) = before
                        && before.certain != effect.certain
                    {
                        changed = true;
                        changes.lines.push(format!(
                            "{name}: {} is {}",
                            effect.effect,
                            if effect.certain {
                                "now certain"
                            } else {
                                "no longer certain"
                            }
                        ));
                    }
                }
            }
            for name in old_names.keys() {
                if !new_names.contains_key(name) {
                    changed = true;
                    changes.names_removed.push((*name).to_string());
                    changes.lines.push(format!("{name} is removed"));
                }
            }
            if changed {
                changes.packages_changed.push(package.name.clone());
            }
        }
        for (at, package) in &was {
            if !is.contains_key(at) {
                changes.packages_removed.push(package.name.clone());
                changes
                    .lines
                    .push(format!("{} is removed", versioned(package)));
            }
        }
        changes
    }
}

/// What differs between two locks, in words.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LockChanges {
    /// The packages that are new.
    pub packages_added: Vec<String>,
    /// The packages that are gone.
    pub packages_removed: Vec<String>,
    /// The packages whose entry differs.
    pub packages_changed: Vec<String>,
    /// The names that are new, in packages that were there.
    pub names_added: Vec<String>,
    /// The names that are gone, from packages that are still there.
    pub names_removed: Vec<String>,
    /// Each effect a name or a package has that it had not, as
    /// `name: effect`.
    pub effects_gained: Vec<String>,
    /// Each effect a name or a package had and has not.
    pub effects_lost: Vec<String>,
    /// All of it, a line each, to show.
    pub lines: Vec<String>,
}

impl LockChanges {
    /// Whether nothing differs.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}
