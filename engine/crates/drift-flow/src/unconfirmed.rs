//! Packages to confirm: what `drift capabilities review` lists
//! (docs/capabilities.md, "Confirmed").
//!
//! Only a lookup blocks a commit: a door of a pack's table, or what a
//! person said (a declared entry of the lock, a claim, a confirmation).
//! What drift works out by reading a package's code is a suggestion
//! until a person confirms it, by package and effect, in the folder's
//! effects lock. [`unconfirmed_packages`] says which packages are
//! waiting for that: those the folder's own code calls whose names
//! reach, certainly, an effect that carries a capability that is not
//! quiet, which no person confirmed of them. Each comes with how far
//! the folder calls it (files, then calls), each effect with the door
//! at its end (`via`) and the calls that lead there (`chain`), and
//! where it is first called: what a person reads before vouching.
//!
//! A quiet capability (the clock, logging, files read) is what a
//! program does everywhere: an effect only such a one carries is not
//! listed. Nor is an effect reached only by a guess (worked out by a
//! method's name), which no confirmation makes hold, nor one the
//! package uses only inside (a debug switch it reads), nor a call a
//! person claimed for a capability, which holds by the claim.
//!
//! Nothing here blocks anything, or writes anything.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::Place;
use crate::capability::Capabilities;
use crate::effects::{EffectHow, EffectSite, Origin};
use crate::graph::File;
use crate::lock::{Lock, LockedHow};
use crate::packages::{Packages, Used};
use crate::unclaimed::FirstCall;

/// An effect of a package that no person confirmed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ToConfirmEffect {
    /// The effect, by its exact name: what is confirmed.
    pub effect: String,
    /// The capabilities a call that reaches it carries, by their names.
    pub capabilities: Vec<String>,
    /// The door at the end, as the package's read found it:
    /// `http.client.HTTPConnection`.
    pub via: String,
    /// The calls from the first name that reaches it to the door, a
    /// line each. Empty where the lock alone says the effect.
    pub chain: Vec<String>,
    /// The names of the package the folder calls that reach it.
    pub names: Vec<String>,
    /// How many of the folder's files call one of them.
    pub files: usize,
    /// How many calls of them there are.
    pub calls: usize,
}

/// A package the folder calls whose effects that carry a capability
/// no person confirmed: they are said, and do not block, until one
/// does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ToConfirm {
    /// The language whose files import it.
    pub language: String,
    /// The package, by the name it is imported by.
    pub package: String,
    /// Its version, where one is known.
    pub version: Option<String>,
    /// How it is known: `lock` (the folder's lock records it) or
    /// `read` (read where it is installed, and not recorded).
    pub how: String,
    /// Whether the lock records every name the effects are of: if not,
    /// `drift capabilities sync` records them before they can be
    /// confirmed.
    pub recorded: bool,
    /// The effects to confirm, the most spread first.
    pub effects: Vec<ToConfirmEffect>,
    /// What a person confirmed of it already.
    pub confirmed: Vec<String>,
    /// How many of the folder's files call it for one of `effects`.
    pub files: usize,
    /// How many calls of it there are for them.
    pub calls: usize,
    /// Where it is first called for one of them.
    pub first: Option<FirstCall>,
    /// What to run: `drift capabilities confirm pg db`.
    pub command: String,
    /// The constants of algorithms and wire protocols its own files
    /// write (`packs/constants.toml`): evidence of what it does beside
    /// what drift read, said only where there is some.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub constants: Vec<crate::constants::Evidence>,
}

/// What to run to confirm `effects` of `package`: sync first where
/// the lock does not record them.
#[must_use]
pub fn confirm_command(package: &str, effects: &[String], recorded: bool) -> String {
    let confirm = format!(
        "drift capabilities confirm {package}{}",
        effects
            .iter()
            .map(|effect| format!(" {effect}"))
            .collect::<String>()
    );
    if recorded {
        confirm
    } else {
        format!("drift capabilities sync, then {confirm}")
    }
}

/// One of a name's effects that a confirmation would make hold, with
/// the capabilities a call of the name carries by it.
type Loud<'a> = (
    &'a crate::packages::UsedName,
    &'a crate::packages::NameEffect,
    Vec<String>,
);

/// For each name of `used` the folder calls, the effects it reaches
/// that carry a capability that is not quiet, by the rule a call of it
/// is weighed by ([`Capabilities::carried`]), and are sure, certain,
/// and not only inside: those a confirmation would make hold. A call a
/// capability claims is left out: it holds by the claim.
fn loud_effects<'a>(used: &'a Used, capabilities: &Capabilities) -> Vec<Loud<'a>> {
    let mut found = Vec::new();
    for name in &used.names {
        if name.unresolved || name.calls == 0 {
            continue;
        }
        let effects: Vec<(&str, bool, bool)> = name
            .effects
            .iter()
            .map(|effect| (effect.effect.as_str(), effect.certain, effect.inside))
            .collect();
        for (index, loud) in loud_of(&name.name, &effects, &used.confirmed, capabilities) {
            found.push((name, &name.effects[index], loud));
        }
    }
    found
}

/// Of the effects a name of a package reaches (`effect`, `certain`,
/// `inside`), those a call of it carries a capability that is not
/// quiet by, weighed as a call is, that are certain, not only inside,
/// not claimed, and not `confirmed`: each by its place, with the
/// capabilities.
fn loud_of(
    name: &str,
    effects: &[(&str, bool, bool)],
    confirmed: &[String],
    capabilities: &Capabilities,
) -> Vec<(usize, Vec<String>)> {
    let all = capabilities.all();
    let (module, last) = name.rsplit_once('.').unwrap_or(("", name));
    let sites: Vec<EffectSite> = effects
        .iter()
        .map(|(effect, certain, inside)| EffectSite {
            effect: (*effect).to_string(),
            module: module.to_string(),
            name: last.to_string(),
            bytes: 0..0,
            at: Place::default(),
            text: String::new(),
            indent: 0,
            sure: true,
            how: EffectHow::Import,
            call: true,
            native: *effect == "native",
            origin: Origin::Read,
            certain: *certain,
            inside: *inside,
            confirmed: false,
        })
        .collect();
    let by = capabilities.carried(&sites);
    let mut found = Vec::new();
    for (index, (effect, certain, inside)) in effects.iter().enumerate() {
        if !certain
            || *inside
            || by.claimed[index]
            || by.outweighed[index]
            || confirmed.iter().any(|had| had == effect)
        {
            continue;
        }
        let loud: Vec<String> = by.by[index]
            .iter()
            .filter(|at| !all[**at].quiet)
            .map(|at| all[*at].name.clone())
            .collect();
        if !loud.is_empty() {
            found.push((index, loud));
        }
    }
    found
}

/// The packages `lock` records as drift read them whose recorded names
/// reach, certainly and not only inside, an effect a call of them
/// carries a capability that is not quiet by, which no person
/// confirmed: each with those effects, by package then language. What
/// `drift gate status` counts, from the lock alone.
#[must_use]
pub fn unconfirmed_in_lock(lock: &Lock, capabilities: &Capabilities) -> Vec<(String, Vec<String>)> {
    let mut found = Vec::new();
    for package in &lock.packages {
        if package.how != LockedHow::Read {
            continue;
        }
        let mut waiting: BTreeSet<String> = BTreeSet::new();
        for name in &package.names {
            let effects: Vec<(&str, bool, bool)> = name
                .effects
                .iter()
                .map(|effect| (effect.effect.as_str(), effect.certain, effect.inside))
                .collect();
            for (index, _) in loud_of(&name.name, &effects, &package.confirmed, capabilities) {
                waiting.insert(name.effects[index].effect.clone());
            }
        }
        if !waiting.is_empty() {
            found.push((package.name.clone(), waiting.into_iter().collect()));
        }
    }
    found
}

/// The packages the folder read into `files` calls whose effects that
/// carry a capability that is not quiet no person confirmed, ranked by
/// spread: how many files call them for those, then how many calls
/// there are, then by name. A package a person declared, one the lock
/// does not record and is not installed here, and one only a package
/// the folder uses imports, are none of these.
#[must_use]
pub fn unconfirmed_packages(
    files: &[File],
    packages: &Packages,
    capabilities: &Capabilities,
) -> Vec<ToConfirm> {
    let mut found: Vec<ToConfirm> = Vec::new();
    for used in &packages.packages {
        if !used.direct || !(used.how == "read" || used.how == "lock") {
            continue;
        }
        let loud = loud_effects(used, capabilities);
        if loud.is_empty() {
            continue;
        }
        // Where each name is called, in the folder's own code.
        let mut called: BTreeMap<&str, Vec<(usize, Place)>> = BTreeMap::new();
        for call in &packages.called {
            if call.language != used.language || call.package != used.name {
                continue;
            }
            let Some(at) = files
                .get(call.file)
                .and_then(|file| file.facts.calls.get(call.call))
                .map(|call| call.at)
            else {
                continue;
            };
            called
                .entry(call.name.as_str())
                .or_default()
                .push((call.file, at));
        }
        let mut effects: BTreeMap<&str, ToConfirmEffect> = BTreeMap::new();
        let mut recorded = used.how == "lock";
        let mut all_calls: BTreeSet<(usize, (u32, u32))> = BTreeSet::new();
        let mut in_files: BTreeSet<usize> = BTreeSet::new();
        for (name, effect, carried) in &loud {
            recorded &= name.recorded;
            let entry = effects
                .entry(effect.effect.as_str())
                .or_insert_with(|| ToConfirmEffect {
                    effect: effect.effect.clone(),
                    capabilities: Vec::new(),
                    via: effect.via.clone(),
                    chain: effect.chain.clone(),
                    names: Vec::new(),
                    files: 0,
                    calls: 0,
                });
            for capability in carried {
                if !entry.capabilities.contains(capability) {
                    entry.capabilities.push(capability.clone());
                }
            }
            if !entry.names.contains(&name.name) {
                entry.names.push(name.name.clone());
            }
        }
        let mut said: Vec<ToConfirmEffect> = effects
            .into_values()
            .map(|mut entry| {
                let mut files_of: BTreeSet<usize> = BTreeSet::new();
                let mut calls = 0;
                for name in &entry.names {
                    for (file, at) in called.get(name.as_str()).into_iter().flatten() {
                        files_of.insert(*file);
                        calls += 1;
                        all_calls.insert((*file, (at.line, at.column)));
                        in_files.insert(*file);
                    }
                }
                entry.files = files_of.len();
                entry.calls = calls;
                entry
            })
            .filter(|entry| entry.calls > 0)
            .collect();
        if said.is_empty() {
            continue;
        }
        said.sort_by(|a, b| {
            (b.files, b.calls)
                .cmp(&(a.files, a.calls))
                .then(a.effect.cmp(&b.effect))
        });
        let first = all_calls
            .iter()
            .filter_map(|(file, (line, column))| {
                Some((files.get(*file)?.path.as_str(), *line, *column))
            })
            .min()
            .and_then(|(path, line, column)| {
                let file = files.iter().find(|file| file.path == path)?;
                let at = file
                    .facts
                    .calls
                    .iter()
                    .find(|call| call.at.line == line && call.at.column == column)?
                    .at;
                Some(FirstCall {
                    file: path.to_string(),
                    at,
                })
            });
        let names: Vec<String> = said.iter().map(|entry| entry.effect.clone()).collect();
        found.push(ToConfirm {
            language: used.language.clone(),
            package: used.name.clone(),
            version: used.version.clone(),
            how: used.how.clone(),
            recorded,
            command: confirm_command(&used.name, &names, recorded),
            effects: said,
            confirmed: used.confirmed.clone(),
            files: in_files.len(),
            calls: all_calls.len(),
            first,
            constants: used.constants.clone(),
        });
    }
    found.sort_by(|a, b| {
        (b.files, b.calls)
            .cmp(&(a.files, a.calls))
            .then((&a.package, &a.language).cmp(&(&b.package, &b.language)))
    });
    found
}
