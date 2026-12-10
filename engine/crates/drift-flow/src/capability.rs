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
//! What a function looks like (its shape, its body) is not part of a
//! capability yet: a fingerprint is to be a key of its own beside
//! `functions`, and nothing here reads one.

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
}

/// Whether `effect` is `wanted`, or one under it: `net.http` under
/// `net`.
fn under(wanted: &str, effect: &str) -> bool {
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
    if let Some(unknown) = effects
        .iter()
        .chain(except)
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
    ] {
        if places.iter().any(|place| place.trim().is_empty()) {
            return Some(format!(
                "the capability \"{name}\" has an empty place among its {key}"
            ));
        }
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
    /// keys it writes (`title`, `does`, `effects`, `except`, `quiet`)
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
            made.functions.clone_from(&entry.functions);
            made.sanctioned.clone_from(&entry.sanctioned);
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
