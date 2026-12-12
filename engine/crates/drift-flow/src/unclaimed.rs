//! Unclaimed packages: what the census suggests a folder claim for a
//! capability by hand (docs/flow.md, "Unclaimed packages").
//!
//! drift tells a capability by the effects a call reaches at the edge
//! of the runtime, so two kinds of library fall outside what effects
//! say. A database driver written in the language itself (a pure
//! `pg`) reaches only a socket, and is other network; a cipher written
//! in the language itself (`crypto-js`) reaches no door at all. A
//! folder says what either does with a claim (`packages` of a
//! `[[capability]]`), and [`unclaimed_packages`] says which packages
//! might want one: those the folder's own code calls whose calls carry
//! no capability but other network, or none, with the capabilities
//! each could be claimed for.
//!
//! What it goes by is what drift read, never a list of libraries:
//! what the package's names reach (`Packages`), how far the folder
//! calls it (files, then calls), and the words of a capability
//! (`words` in `packs/capabilities.toml`: `query`, `encrypt`) found in
//! the names the package's own code defines as it is read, and in the
//! names the folder calls. A package that reaches no door is
//! suggested only where two of its names or more say the words of a
//! capability that is not of the network (what reaches no door opens no
//! socket); one that reaches only a socket always is, for the
//! capabilities its names say, or, where they say none, for those as
//! heavy as what it carries or heavier.
//!
//! A suggestion is nothing more: it is never a way, never counted,
//! and never blocks. A person claims one (`packages`, and `claims`
//! where its calls reach a socket) or dismisses it for a capability
//! (`dismissed_packages`), and it is not suggested for that one again.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::Place;
use crate::capability::Capabilities;
use crate::constants::Evidence;
use crate::effects::{EffectHow, EffectSite, Origin};
use crate::graph::File;
use crate::packages::{Packages, Used};
use crate::shape::words;

/// The most names of a package the folder calls that a suggestion
/// lists, and the most words of each capability.
const MOST_NAMES: usize = 5;
const MOST_WORDS: usize = 5;

/// How many of the names of a package that reaches no door must say a
/// capability's words for it to be offered.
const LEAST_NAMES: usize = 2;

/// What drift knows a package reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reaches {
    /// A socket, and nothing else a capability that is not quiet is
    /// told by: other network.
    Socket,
    /// No door that tells a capability that is not quiet: code of its
    /// own.
    Nothing,
}

/// A capability a package could be claimed for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Claimable {
    /// The capability, by its name.
    pub capability: String,
    /// What a person calls it.
    pub title: String,
    /// Its words found in the package's names, the most used first.
    pub words: Vec<String>,
    /// How many of the package's names use one of them.
    pub names: usize,
    /// The effects a claim of it says the package's calls are claimed
    /// by (`claims`): `net` for one that reaches a socket; empty for
    /// one that reaches nothing, whose claim stands for the
    /// capability's own effect (`crate::Packages::claim`).
    pub claims: Vec<String>,
    /// The sets of constants the package's files write that are
    /// evidence of it (`packs/constants.toml`), by their names: said
    /// only where there are some.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub constants: Vec<String>,
}

/// Where a package is first called.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FirstCall {
    /// The file, from the folder.
    pub file: String,
    /// The call.
    pub at: Place,
}

/// A package the folder calls that no capability carries but other
/// network, or none: a suggestion to claim it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Unclaimed {
    /// The language whose files import it.
    pub language: String,
    /// The package, by the name it is imported by.
    pub package: String,
    /// Its version, where one is known.
    pub version: Option<String>,
    /// How it is known: `read` or `lock`.
    pub how: String,
    /// What it reaches.
    pub reaches: Reaches,
    /// What drift knows of it, in words: "reaches only a socket".
    pub known: String,
    /// The effects its names reach, as the census weighs them.
    pub effects: Vec<String>,
    /// Whether what it reaches was worked out with no link by a name
    /// alone.
    pub certain: bool,
    /// How many of the folder's files call it.
    pub files: usize,
    /// How many calls of its names there are in them.
    pub calls: usize,
    /// The names of it the folder calls, the most called first.
    pub names: Vec<String>,
    /// Where it is first called.
    pub first: Option<FirstCall>,
    /// What it could be claimed for, the best first.
    pub could: Vec<Claimable>,
    /// The constants of algorithms and wire protocols its own files
    /// write (`packs/constants.toml`): evidence, said only where there
    /// is some.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub constants: Vec<Evidence>,
}

impl Unclaimed {
    /// How many of its names say a capability's words, at most.
    #[must_use]
    pub fn evidence(&self) -> usize {
        self.could.iter().map(|one| one.names).max().unwrap_or(0)
    }
}

/// Whether `word` (one of a name's) is `wanted` (a capability's), or
/// it with a number (`sha256` of `sha`) or an ending (`encrypted`,
/// `queries` is said apart) after it.
fn says(word: &str, wanted: &str) -> bool {
    const ENDINGS: &[&str] = &[
        "s", "es", "ed", "er", "ers", "ing", "ion", "ions", "or", "ors",
    ];
    word == wanted
        || word.strip_prefix(wanted).is_some_and(|rest| {
            rest.starts_with(|c: char| c.is_ascii_digit()) || ENDINGS.contains(&rest)
        })
}

/// The words of `name`, a name written out (`Client.queryStream`,
/// `lib/cipher-core.AES`): `client`, `query`, `stream`, ...
fn words_of(name: &str) -> BTreeSet<String> {
    name.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .flat_map(|part| {
            words(part)
                .split('_')
                .filter(|word| !word.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Which capabilities each name of `used` carries, by the rule a call
/// of it is weighed by ([`Capabilities::carried`]), and the effects
/// of its that count.
fn carried_by(used: &Used, capabilities: &Capabilities) -> (BTreeSet<usize>, Vec<(String, bool)>) {
    let mut carried: BTreeSet<usize> = BTreeSet::new();
    let mut effects: BTreeMap<String, bool> = BTreeMap::new();
    for name in &used.names {
        let (module, last) = name.name.rsplit_once('.').unwrap_or(("", &name.name));
        let sites: Vec<EffectSite> = name
            .effects
            .iter()
            .map(|effect| EffectSite {
                effect: effect.effect.clone(),
                module: module.to_string(),
                name: last.to_string(),
                bytes: 0..0,
                at: Place::default(),
                text: String::new(),
                indent: 0,
                sure: true,
                how: EffectHow::Import,
                call: true,
                native: effect.effect == "native",
                origin: Origin::Read,
                certain: effect.certain,
                inside: effect.inside,
                confirmed: false,
            })
            .collect();
        let by = capabilities.carried(&sites);
        for (index, site) in sites.iter().enumerate() {
            if by[index].is_empty() {
                continue;
            }
            carried.extend(by[index].iter().copied());
            let certain = effects.entry(site.effect.clone()).or_insert(false);
            *certain |= site.certain;
        }
    }
    (carried, effects.into_iter().collect())
}

/// The packages the folder read into `files` calls whose calls carry
/// no capability but other network, or none, each with what it could
/// be claimed for: ranked first by whether its names say any
/// capability's words, then by spread (how many files call it, then
/// how many calls there are), with a package that reaches no door and
/// is called from one file only after the others that say words. A
/// package a capability already claims (`packages`), one whose calls
/// carry another capability, one read from no installed files nor the
/// lock, one a person declared, a compiled one, and one whose every
/// name the folder calls was not found in it, are none of these.
#[must_use]
pub fn unclaimed_packages(
    files: &[File],
    packages: &Packages,
    capabilities: &Capabilities,
) -> Vec<Unclaimed> {
    let all = capabilities.all();
    let mut found: Vec<Unclaimed> = Vec::new();
    for used in &packages.packages {
        if !used.direct
            || used.native
            || !(used.how == "read" || used.how == "lock")
            || used.names.is_empty()
            || used.names.iter().all(|name| name.unresolved)
        {
            continue;
        }
        let claimed = all.iter().any(|capability| {
            capability.packages.iter().any(|named| {
                *named == used.name
                    || used
                        .name
                        .strip_prefix(named.as_str())
                        .is_some_and(|rest| rest.starts_with(['.', '/']))
            })
        });
        if claimed {
            continue;
        }
        if used
            .names
            .iter()
            .flat_map(|name| &name.effects)
            .any(|effect| effect.effect == "native")
        {
            continue;
        }
        let (carried, effects) = carried_by(used, capabilities);
        let loud: Vec<usize> = carried
            .iter()
            .copied()
            .filter(|at| !all[*at].quiet)
            .collect();
        let reaches = if loud.is_empty() {
            Reaches::Nothing
        } else if loud
            .iter()
            .all(|at| all[*at].carries("net.raw") && !all[*at].carries("net.http"))
        {
            Reaches::Socket
        } else {
            continue;
        };
        // Where it is called, in the folder's own code.
        let calls: Vec<_> = packages
            .called
            .iter()
            .filter(|call| call.language == used.language && call.package == used.name)
            .collect();
        if calls.is_empty() {
            continue;
        }
        let in_files: BTreeSet<usize> = calls.iter().map(|call| call.file).collect();
        let first = calls
            .iter()
            .filter_map(|call| {
                let file = files.get(call.file)?;
                let at = file.facts.calls.get(call.call)?.at;
                Some((file.path.as_str(), at))
            })
            .min_by(|a, b| (a.0, a.1.line, a.1.column).cmp(&(b.0, b.1.line, b.1.column)))
            .map(|(file, at)| FirstCall {
                file: file.to_string(),
                at,
            });
        // What it says of itself: the names its own code defines, and
        // the names the folder calls.
        let mut names: BTreeSet<String> = packages
            .exported
            .get(&(used.language.clone(), used.name.clone()))
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .collect();
        for name in &used.names {
            let inside = name
                .name
                .strip_prefix(used.name.as_str())
                .unwrap_or(&name.name)
                .trim_start_matches(['.', '/', ':', '#']);
            if !inside.is_empty() {
                names.insert(inside.to_string());
            }
        }
        let worded: Vec<BTreeSet<String>> = names.iter().map(|name| words_of(name)).collect();
        let heaviest = loud.iter().map(|at| all[*at].weight).max().unwrap_or(0);
        let roots: Vec<String> = {
            let mut roots: Vec<String> = Vec::new();
            for (effect, _) in &effects {
                let root = effect.split('.').next().unwrap_or(effect).to_string();
                if loud.iter().any(|at| all[*at].carries(effect)) && !roots.contains(&root) {
                    roots.push(root);
                }
            }
            roots
        };
        let mut could: Vec<(Claimable, u32, usize)> = Vec::new();
        for (at, capability) in all.iter().enumerate() {
            if capability.quiet
                || capability.effects.is_empty()
                || loud.contains(&at)
                || capability.dismissed_packages.contains(&used.name)
            {
                continue;
            }
            // What claiming it would change: a socket's calls are
            // other network already. And what reaches no door opens no
            // socket: drift would have read one.
            let network = capability
                .effects
                .iter()
                .all(|effect| effect == "net" || effect.starts_with("net."));
            if (reaches == Reaches::Socket && capability.carries("net.raw"))
                || (reaches == Reaches::Nothing && network)
            {
                continue;
            }
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            let mut saying = 0;
            for name_words in &worded {
                let mut any = false;
                for wanted in &capability.words {
                    if name_words.iter().any(|word| says(word, wanted)) {
                        *counts.entry(wanted.as_str()).or_default() += 1;
                        any = true;
                    }
                }
                if any {
                    saying += 1;
                }
            }
            let mut said: Vec<(&str, usize)> = counts.into_iter().collect();
            said.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
            // The sets of constants its files write that are evidence of
            // it.
            let constants: Vec<String> = used
                .constants
                .iter()
                .filter(|evidence| evidence.capability == capability.name)
                .map(|evidence| evidence.set.clone())
                .collect();
            could.push((
                Claimable {
                    capability: capability.name.clone(),
                    title: capability.title.clone(),
                    words: said
                        .into_iter()
                        .take(MOST_WORDS)
                        .map(|(word, _)| word.to_string())
                        .collect(),
                    names: saying,
                    claims: if reaches == Reaches::Socket {
                        roots.clone()
                    } else {
                        Vec::new()
                    },
                    constants,
                },
                capability.weight,
                at,
            ));
        }
        // Code of its own is offered a capability only where more than
        // one of its names says so: one word alone is too little. The
        // constants its files write are evidence enough by themselves.
        let least = match reaches {
            Reaches::Socket => 1,
            Reaches::Nothing => LEAST_NAMES,
        };
        let any_said = could
            .iter()
            .any(|(one, _, _)| one.names >= least || !one.constants.is_empty());
        could.retain(|(one, weight, _)| {
            if any_said {
                one.names >= least || !one.constants.is_empty()
            } else {
                // Nothing in its names says: a socket may be any of
                // the heavier kinds of work, and code of its own is
                // not suggested.
                reaches == Reaches::Socket && *weight >= heaviest
            }
        });
        if could.is_empty() {
            continue;
        }
        // What constants are evidence of first, then what most of its
        // names say, then the heaviest.
        could.sort_by(|a, b| {
            b.0.constants
                .len()
                .cmp(&a.0.constants.len())
                .then(b.0.names.cmp(&a.0.names))
                .then(b.1.cmp(&a.1))
                .then(a.2.cmp(&b.2))
        });
        let mut called: Vec<(&str, usize)> = used
            .names
            .iter()
            .map(|name| (name.name.as_str(), name.calls))
            .collect();
        called.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let certain = effects.iter().any(|(_, certain)| *certain);
        let known = match reaches {
            Reaches::Socket if certain => "reaches only a socket".to_string(),
            Reaches::Socket => {
                "reaches only a socket, through a call worked out by a method's name".to_string()
            }
            Reaches::Nothing if used.names.iter().all(|name| name.effects.is_empty()) => {
                "reaches no door: code of its own".to_string()
            }
            Reaches::Nothing => {
                let quiet: Vec<&str> = effects.iter().map(|(effect, _)| effect.as_str()).collect();
                if quiet.is_empty() {
                    "reaches no door that tells a capability: code of its own".to_string()
                } else {
                    format!(
                        "reaches no door but what every program does ({}): code of its own",
                        quiet.join(", ")
                    )
                }
            }
        };
        found.push(Unclaimed {
            language: used.language.clone(),
            package: used.name.clone(),
            version: used.version.clone(),
            how: used.how.clone(),
            reaches,
            known,
            effects: effects.iter().map(|(effect, _)| effect.clone()).collect(),
            certain,
            files: in_files.len(),
            calls: calls.len(),
            names: called
                .into_iter()
                .take(MOST_NAMES)
                .map(|(name, _)| name.to_string())
                .collect(),
            first,
            // The evidence of what it is offered for.
            constants: used
                .constants
                .iter()
                .filter(|evidence| {
                    could
                        .iter()
                        .any(|(one, _, _)| one.capability == evidence.capability)
                })
                .cloned()
                .collect(),
            could: could.into_iter().map(|(one, _, _)| one).collect(),
        });
    }
    found.sort_by(|a, b| {
        let tier = |one: &Unclaimed| {
            (
                one.constants.is_empty(),
                one.evidence() == 0,
                one.reaches == Reaches::Nothing && one.files < 2,
            )
        };
        tier(a)
            .cmp(&tier(b))
            .then(b.files.cmp(&a.files))
            .then(b.calls.cmp(&a.calls))
            .then(b.evidence().cmp(&a.evidence()))
            .then((&a.language, &a.package).cmp(&(&b.language, &b.package)))
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_said_by_itself_a_number_after_it_or_an_ending() {
        assert!(says("encrypt", "encrypt"));
        assert!(says("encrypted", "encrypt"));
        assert!(says("encryption", "encrypt"));
        assert!(says("sha256", "sha"));
        assert!(says("signer", "sign"));
        assert!(!says("signal", "sign"));
        assert!(!says("shape", "sha"));
        assert!(!says("hashtag", "hash"));
    }

    #[test]
    fn the_words_of_a_name_are_its_parts_in_lower_case() {
        let said: Vec<String> = words_of("Client.queryStream").into_iter().collect();
        assert_eq!(said, ["client", "query", "stream"]);
        let said: Vec<String> = words_of("lib/cipher-core.HmacSHA256").into_iter().collect();
        assert_eq!(said, ["cipher", "core", "hmac", "lib", "sha256"]);
    }
}
