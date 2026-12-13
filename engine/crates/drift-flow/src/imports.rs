//! Packages held to where they are imported: what a folder that says
//! `[packages] imports` in its `.drift/flow.toml` holds of its own
//! code's imports (docs/capabilities.md, "Imports of a package").
//!
//! What a package does when it is called is drift's reading of the
//! package's code, and a reading blocks nothing until a person
//! confirms it. Where a package is imported is not a reading: it is a
//! fact of the folder's own files, and what it is held against is two
//! things an owner sealed, the effects lock and the places a
//! requirement over a capability lists. So every rule here is a lookup,
//! and none of them reads a package or asks what one does:
//!
//! - **Not recorded.** A file of the folder's own code imports a
//!   package `.drift/effects.lock` does not record. It breaks
//!   [`PACKAGE_IMPORTS`], once a package (known by the language and
//!   the package, not by the file): a package the folder imported
//!   before the commit is the same break before and after, and only a
//!   package new to the folder's code is new.
//! - **Held to a requirement's places.** The lock records where a
//!   package is imported (`imported_in`), and every such file is among
//!   the places a requirement over a capability lists (`only_in`): the
//!   package is what that one way is made with, and nothing else of
//!   the folder imports it. A file outside those places that imports
//!   it breaks that requirement. A package the sanctioned file shares
//!   with the rest of the folder (a logger, a parser) is recorded in
//!   more places than the requirement's, and is held to none.
//! - **Held to its one place** (`imports = "places"` only). The lock
//!   records a package as imported in one file, which is in no
//!   requirement's places. A second file that imports it breaks
//!   [`PACKAGE_IMPORTS`].
//!
//! A package is what a language's locator says an import is of
//! ([`crate::Locator`]): never the runtime or the standard library
//! (the locator's table), never a module of the folder's own, at its
//! top or anywhere in it, and never an import written from the
//! importing file. A module taken in by a call that names it with
//! strings written out (`importlib.import_module("requests")`, `await
//! import("axios")`: a [`crate::Mention`] of kind
//! [`crate::MentionKind::Loaded`]) is an import like one written as
//! one. An import that is only for types (`import type`, what is under
//! `if TYPE_CHECKING:`) is none: a type named makes no call.
//!
//! A package the runtime's table names as a door itself (compiled
//! code drift cannot read: `cryptography`, `psycopg2`) is the table's
//! to speak for, as the runtime is: importing it is not importing
//! what is not recorded, and its doors are held as doors.
//!
//! Nothing installed is looked at, so the same commit and the same
//! `.drift` give the same answer where no package is installed.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;

use crate::check::{Breaks, Broken};
use crate::graph::{End, File};
use crate::left::Left;
use crate::lock::Lock;
use crate::only::glob;
use crate::packages::{Environment, Locator, locators};
use crate::{By, MentionKind, Place, Requirement};

/// The requirement a package imported where the lock does not record
/// it breaks, where no requirement over a capability holds it.
pub const PACKAGE_IMPORTS: &str = "Packages are imported where they are recorded";

/// What a folder holds of where its own code imports a package
/// (`[packages] imports`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Imports {
    /// Nothing: left out, or `allow`.
    #[default]
    Allow,
    /// `recorded`: a package the lock does not record may not be
    /// imported, and one imported only in a requirement's places may
    /// not be imported outside them.
    Recorded,
    /// `places`: that, and a package the lock records in one file may
    /// not be imported in another.
    Places,
}

impl Imports {
    /// What `word` says, as `[packages] imports` writes it.
    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        match word.trim() {
            "allow" => Some(Self::Allow),
            "recorded" => Some(Self::Recorded),
            "places" => Some(Self::Places),
            _ => None,
        }
    }

    /// How `[packages] imports` writes it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Recorded => "recorded",
            Self::Places => "places",
        }
    }

    /// Whether anything is held.
    #[must_use]
    pub fn holds(self) -> bool {
        self != Self::Allow
    }
}

/// Where each package is imported: by its language and name, the
/// files of the folder's own code that import it.
pub type Places = BTreeMap<(String, String), BTreeSet<String>>;

/// Why an import breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportKind {
    /// The lock does not record the package.
    Unrecorded,
    /// The lock records it only in the places of a requirement over a
    /// capability, and this is outside them.
    Capability,
    /// The lock records it in one file, and this is another.
    Place,
}

/// An import of a package where it may not be.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ImportBreak {
    /// Where it is imported, as the end of a path says a place.
    pub site: End,
    /// The package's language, as the lock names it.
    pub language: String,
    /// The package, by the name it is imported by.
    pub name: String,
    /// Why it breaks.
    pub kind: ImportKind,
    /// The files the lock records it in. Empty of one it does not
    /// record.
    pub places: Vec<String>,
    /// Whether it is taken in by a call that names it, and not written
    /// as an import.
    pub loaded: bool,
    /// Of one held to a requirement's places: what the requirement
    /// says to say, where it says.
    pub message: Option<String>,
    /// The requirement it breaks.
    pub requirement: String,
}

impl ImportBreak {
    /// What is said of it, with what opens it.
    #[must_use]
    pub fn said(&self) -> String {
        let here = format!("{}:{}", self.site.file, self.site.at.line + 1);
        let imports = if self.loaded { "takes in" } else { "imports" };
        match self.kind {
            ImportKind::Unrecorded => format!(
                "package not recorded: {here} {imports} {}, which {} does not record: run drift \
                 capabilities sync, or drift capabilities record {} --none",
                self.name,
                crate::LOCK,
                self.name
            ),
            ImportKind::Capability => format!(
                "{}: {here} {imports} {}, which {} records only in {}, the places of this \
                 assertion{}; or an owner accepts it (drift gate accept), or records where it is \
                 imported again (drift capabilities sync), and seals",
                self.requirement,
                self.name,
                crate::LOCK,
                self.places.join(" and "),
                self.message
                    .as_ref()
                    .map_or_else(String::new, |message| format!(": {message}")),
            ),
            ImportKind::Place => format!(
                "{}: {here} {imports} {}, which {} records only in {}: use what {} offers; or \
                 an owner accepts it (drift gate accept), or records where it is imported again \
                 (drift capabilities sync), and seals",
                self.requirement,
                self.name,
                crate::LOCK,
                self.places.join(" and "),
                self.places.join(" and "),
            ),
        }
    }
}

/// One import of a package in a file of the folder's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Imported {
    /// Which of the files it is in.
    pub file: usize,
    /// The package's language, as a lock names it.
    pub language: String,
    /// The package, by the name it is imported by.
    pub package: String,
    /// The line it is on, from 0.
    pub line: u32,
    /// Whether it is taken in by a call that names it.
    pub loaded: bool,
    /// Its line, to show.
    pub text: String,
    /// Where `text` starts on the line, in UTF-16 units.
    pub indent: u32,
    /// How long `text` is, in UTF-16 units.
    pub width: u32,
}

/// What a file's own text is read by, from its path: for a file whose
/// text was not kept with what was found in it (one with no function
/// and no call).
pub type ReadText<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Whether `name` could be a package of `language` at all: an import
/// that no registry of the language could hold a package by (a
/// bundler's `virtual:x`, `$app`) is not one.
fn plausible(language: &str, name: &str) -> bool {
    match language {
        "javascript" => {
            let rest = name.strip_prefix('@').unwrap_or(name);
            !rest.is_empty()
                && rest.split('/').count() == if name.starts_with('@') { 2 } else { 1 }
                && rest.split('/').all(|part| {
                    !part.is_empty()
                        && !part.starts_with(['.', '_'])
                        && part.bytes().all(|byte| {
                            byte.is_ascii_lowercase()
                                || byte.is_ascii_digit()
                                || matches!(byte, b'-' | b'_' | b'.' | b'~')
                        })
                })
        }
        "python" => {
            !name.is_empty()
                && !name.starts_with(|first: char| first.is_ascii_digit())
                && name
                    .chars()
                    .all(|letter| letter.is_alphanumeric() || letter == '_')
        }
        _ => !name.is_empty(),
    }
}

/// Whether `text` has `word` at `at` as a whole name.
fn whole(text: &str, at: usize, word: &str) -> bool {
    let name = |letter: char| letter.is_alphanumeric() || matches!(letter, '_' | '-' | '@');
    let before = text[..at].chars().next_back();
    let after = text[at + word.len()..].chars().next();
    !before.is_some_and(name) && !after.is_some_and(|letter| name(letter) && letter != '@')
}

/// Where `text` imports `module` (as the file writes it), or names the
/// package `package`: the line, from 0, and whether every line that
/// imports it is only for types. None where no line of an import names
/// it: the first line that names it at all is then where it is, and it
/// is not only for types.
fn import_line(text: &str, module: &str, package: &str) -> (u32, bool) {
    const WORDS: [&str; 5] = ["import", "from", "require", "use", "extern"];
    let lines: Vec<&str> = text.split('\n').collect();
    let names = |line: &str, word: &str| {
        !word.is_empty()
            && line
                .match_indices(word)
                .any(|(at, _)| whole(line, at, word))
    };
    let typed = |at: usize| {
        let line = lines[at];
        let trimmed = line.trim_start();
        if trimmed.starts_with("import type ") || trimmed.starts_with("export type ") {
            return true;
        }
        // The end of an import written over several lines: as the
        // line it starts on says.
        if trimmed.starts_with('}') {
            return lines[..at]
                .iter()
                .rev()
                .take(200)
                .map(|above| above.trim_start())
                .find(|above| above.starts_with("import ") || above.starts_with("export "))
                .is_some_and(|above| {
                    above.starts_with("import type ") || above.starts_with("export type ")
                });
        }
        // Every name taken is a type: `import { type A, type B } from`.
        if let Some(taken) = trimmed
            .strip_prefix("import {")
            .and_then(|rest| rest.split_once('}'))
            .map(|(taken, _)| taken)
            && !taken.trim().is_empty()
            && taken
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .all(|name| name.starts_with("type "))
        {
            return true;
        }
        // Python's `if TYPE_CHECKING:`: the nearest line above that is
        // written further out.
        let indent = line.len() - trimmed.len();
        if indent == 0 {
            return false;
        }
        lines[..at]
            .iter()
            .rev()
            .find(|above| {
                let written = above.trim_start();
                !written.is_empty() && above.len() - written.len() < indent
            })
            .is_some_and(|above| {
                let above = above.trim_start();
                above.starts_with("if ") && above.contains("TYPE_CHECKING")
            })
    };
    let mut first: Option<u32> = None;
    let mut all_typed = true;
    for (at, line) in lines.iter().enumerate() {
        let written = line.trim_start();
        if written.starts_with(['#', '*']) || written.starts_with("//") {
            continue;
        }
        if !(names(line, module) || names(line, package)) {
            continue;
        }
        if !WORDS.iter().any(|word| names(line, word)) {
            continue;
        }
        let only_types = typed(at);
        if !only_types && all_typed {
            // The first that is not only for types is where it is.
            first = Some(u32::try_from(at).unwrap_or(u32::MAX));
        }
        all_typed &= only_types;
        first.get_or_insert(u32::try_from(at).unwrap_or(u32::MAX));
    }
    match first {
        Some(line) => (line, all_typed),
        None => {
            let line = lines
                .iter()
                .position(|line| names(line, package))
                .unwrap_or(0);
            (u32::try_from(line).unwrap_or(u32::MAX), false)
        }
    }
}

/// The byte line `line` of `text` starts at.
fn line_start(text: &str, line: u32) -> usize {
    text.split('\n')
        .take(line as usize)
        .map(|line| line.len() + 1)
        .sum()
}

/// Every import of a package in `files`, the folder's: each file's
/// once a package, in the order of the files. `out` says which files
/// are not the folder's own code, and which places of a file are not
/// (by the file and a byte of it). `folder` is where the folder is,
/// for a language whose own files say which import is which package
/// (Go's `go.mod`, Rust's `Cargo.toml`); with none, an import is told
/// by how it is written alone. `read` gives the text of a file whose
/// text was not kept; of one it does not give, an import is taken to
/// be on the first line, and not only for types.
#[must_use]
pub fn imported(
    files: &[File],
    out: &dyn Fn(usize, Option<usize>) -> bool,
    folder: Option<&Path>,
    read: ReadText<'_>,
) -> Vec<Imported> {
    let mut found: Vec<Imported> = Vec::new();
    let environment = Environment::default();
    for locator in locators() {
        let scoped = folder.and_then(|folder| locator.for_folder(folder, &[], &environment));
        let locator: &dyn Locator = scoped.as_deref().unwrap_or(locator.as_ref());
        let language = locator.language();
        let ours: Vec<usize> = (0..files.len())
            .filter(|index| files[*index].family == locator.family())
            .collect();
        // Whether a package is one, by its name: asked once a name.
        let mut is_package: BTreeMap<String, bool> = BTreeMap::new();
        let mut package_of = |module: &str| -> Option<String> {
            let package = locator.package_of(module)?;
            let is = *is_package.entry(package.clone()).or_insert_with(|| {
                if locator.runtime(&package) || !plausible(language, &package) {
                    return false;
                }
                let (top, deep) = locator.own(
                    &package,
                    &mut ours.iter().map(|index| files[*index].path.as_str()),
                );
                !(top || deep)
            });
            is.then_some(package)
        };
        for &index in &ours {
            if out(index, None) {
                continue;
            }
            let file = &files[index];
            let fetched: Option<String>;
            let mut text: &str = &file.facts.text;
            if text.is_empty()
                && (!file.facts.imports.is_empty() || !file.facts.mentions.is_empty())
            {
                fetched = read(&file.path);
                text = fetched.as_deref().unwrap_or_default();
            }
            let shown = |line: u32| -> (String, u32, u32) {
                let written = text.split('\n').nth(line as usize).unwrap_or_default();
                (
                    crate::shown(written),
                    crate::indent(written),
                    u32::try_from(written.trim().encode_utf16().count()).unwrap_or(u32::MAX),
                )
            };
            let mut seen: BTreeSet<String> = BTreeSet::new();
            let mut of_file: Vec<Imported> = Vec::new();
            for module in locator.imports(file) {
                let Some(package) = package_of(&module) else {
                    continue;
                };
                if seen.contains(&package) {
                    continue;
                }
                let (line, only_types) = import_line(text, &module, &package);
                if only_types || out(index, Some(line_start(text, line))) {
                    continue;
                }
                seen.insert(package.clone());
                let (text, indent, width) = shown(line);
                of_file.push(Imported {
                    file: index,
                    language: language.to_string(),
                    package,
                    line,
                    loaded: false,
                    text,
                    indent,
                    width,
                });
            }
            for mention in &file.facts.mentions {
                if mention.kind != MentionKind::Loaded
                    || !mention.effects.is_empty()
                    || !mention.sure
                    || !mention.name.is_empty()
                {
                    continue;
                }
                let Some(package) = package_of(&mention.module) else {
                    continue;
                };
                if seen.contains(&package) || out(index, Some(mention.bytes.start)) {
                    continue;
                }
                seen.insert(package.clone());
                let (text, indent, width) = shown(mention.at.line);
                of_file.push(Imported {
                    file: index,
                    language: language.to_string(),
                    package,
                    line: mention.at.line,
                    loaded: true,
                    text,
                    indent,
                    width,
                });
            }
            of_file.sort_by_key(|one| one.line);
            found.append(&mut of_file);
        }
    }
    found.sort_by(|a, b| (&files[a.file].path, a.line).cmp(&(&files[b.file].path, b.line)));
    found
}

/// Whether what `left` leaves out of the folder's ways leaves out
/// `file`, or the byte `at` of it.
fn left_out(left: &Left, file: &File, at: Option<usize>) -> bool {
    let left_in = left.in_file(&file.path, &file.facts.text);
    match at {
        None => left_in.all(),
        Some(at) => left_in.at(at),
    }
}

/// Where each package is imported in `files`, the folder's own code
/// (what `left` leaves out is not): what a lock written for a folder
/// that holds its imports records ([`crate::Packages::lock_placed`]).
#[must_use]
pub fn places(files: &[File], left: &Left, folder: Option<&Path>, read: ReadText<'_>) -> Places {
    let mut places = Places::new();
    for one in imported(
        files,
        &|file, at| left_out(left, &files[file], at),
        folder,
        read,
    ) {
        places
            .entry((one.language, one.package))
            .or_default()
            .insert(files[one.file].path.clone());
    }
    places
}

/// Of `places`, those a folder that holds `hold` holds a package to:
/// a package imported only in files among the places of one of
/// `requirements` over a capability, and with [`Imports::Places`] one
/// imported in a single file. What a lock is written with: a package
/// imported about the folder is held to no place, and the lock says
/// nothing of where, so that it does not change with every file that
/// comes to import it.
#[must_use]
pub fn held_places(places: Places, hold: Imports, requirements: &[Requirement]) -> Places {
    if !hold.holds() {
        return Places::new();
    }
    places
        .into_iter()
        .filter(|(_, files)| {
            !files.is_empty()
                && ((hold == Imports::Places && files.len() == 1)
                    || requirements.iter().any(|requirement| {
                        requirement.capability.is_some()
                            && !requirement.only_in.is_empty()
                            && files.iter().all(|file| among(requirement, file))
                    }))
        })
        .collect()
}

/// What an import is held by.
#[derive(Clone, Copy)]
pub struct Holding<'a> {
    /// What the folder holds (`[packages] imports`).
    pub hold: Imports,
    /// Its effects lock, if it has one.
    pub lock: Option<&'a Lock>,
    /// Its requirements: those over a capability say places.
    pub requirements: &'a [Requirement],
    /// What it leaves out of its ways.
    pub left: &'a Left,
    /// Where it is, for a language whose own files say which import is
    /// which package.
    pub folder: Option<&'a Path>,
    /// What gives the text of a file whose text was not kept.
    pub read: ReadText<'a>,
    /// The modules of the packages the runtime's table names as doors
    /// themselves (a pack's `effects.toml`, `native`: `cryptography`,
    /// `psycopg2`), as a file imports them: the table speaks for
    /// them, as it does for the runtime, and the lock need not.
    pub tabled: &'a BTreeSet<String>,
}

/// Whether `package` is one the table names a door in: `tabled` has
/// its module, or one further in it.
fn tabled(tabled: &BTreeSet<String>, package: &str) -> bool {
    tabled.iter().any(|module| {
        module
            .strip_prefix(package)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '/', ':']))
    })
}

/// Whether `path` is a file among the places `requirement` lists: a
/// place that is a function is its file.
fn among(requirement: &Requirement, path: &str) -> bool {
    requirement.only_in.iter().any(|place| {
        let files = place
            .split_once("::")
            .map_or(place.as_str(), |(files, _)| files);
        glob(files.trim(), path)
    })
}

/// The imports of packages in `files` that are where they may not be
/// (the module's own words say which). Nothing where the folder holds
/// nothing.
#[must_use]
pub fn check_imports(files: &[File], holding: &Holding<'_>) -> Vec<Broken> {
    if !holding.hold.holds() {
        return Vec::new();
    }
    let found = imported(
        files,
        &|file, at| left_out(holding.left, &files[file], at),
        holding.folder,
        holding.read,
    );
    let site = |one: &Imported| -> End {
        End {
            rule: String::new(),
            kind: "import".to_string(),
            file: files[one.file].path.clone(),
            function: None,
            function_at: None,
            at: Place {
                line: one.line,
                column: one.indent,
                end_line: one.line,
                end_column: one.indent.saturating_add(one.width),
            },
            text: one.text.clone(),
            indent: one.indent,
        }
    };
    let broken = |one: &Imported,
                  kind: ImportKind,
                  requirement: &str,
                  message: Option<String>,
                  places: Vec<String>,
                  known_by: String| {
        Broken {
            requirement: requirement.to_string(),
            through: None,
            message: None,
            fingerprint: format!("{:016x}", crate::review::fnv(&known_by)),
            also: Vec::new(),
            breaks: Breaks::Import(Box::new(ImportBreak {
                site: site(one),
                language: one.language.clone(),
                name: one.package.clone(),
                kind,
                places,
                loaded: one.loaded,
                message,
                requirement: requirement.to_string(),
            })),
            by: By::Call,
            uncertain: false,
        }
    };
    let mut breaks: Vec<Broken> = Vec::new();
    let mut unrecorded: BTreeSet<(String, String)> = BTreeSet::new();
    for one in &found {
        let locked = holding.lock.and_then(|lock| {
            lock.packages
                .iter()
                .find(|package| package.records(&one.language, &one.package))
        });
        let Some(locked) = locked else {
            if tabled(holding.tabled, &one.package) {
                continue;
            }
            // Once a package, at the first file that imports it.
            if unrecorded.insert((one.language.clone(), one.package.clone())) {
                breaks.push(broken(
                    one,
                    ImportKind::Unrecorded,
                    PACKAGE_IMPORTS,
                    None,
                    Vec::new(),
                    format!(
                        "{PACKAGE_IMPORTS}\nunrecorded\n{}\n{}",
                        one.language, one.package
                    ),
                ));
            }
            continue;
        };
        let Some(places) = locked
            .imported_in
            .as_ref()
            .filter(|places| !places.is_empty())
        else {
            continue;
        };
        let path = &files[one.file].path;
        if places.contains(path) {
            continue;
        }
        let held_by = holding.requirements.iter().find(|requirement| {
            requirement.capability.is_some()
                && requirement
                    .scope
                    .as_ref()
                    .is_none_or(|scope| scope.contains(path))
                && !requirement.only_in.is_empty()
                && places.iter().all(|place| among(requirement, place))
        });
        // A child may have removed the very location in which the
        // parent recorded the import. It still inherits that restriction.
        let held_by = held_by.map(|rule| match (&rule.scope, &rule.capability) {
            (Some(_), Some(name)) => crate::policy::chain(holding.requirements, name, path)
                .last()
                .copied()
                .unwrap_or(rule),
            _ => rule,
        });
        match held_by {
            Some(requirement) => {
                if among(requirement, path) {
                    continue;
                }
                breaks.push(broken(
                    one,
                    ImportKind::Capability,
                    &requirement.name,
                    requirement.message.clone(),
                    places.clone(),
                    format!(
                        "{}\nimport\n{}\n{}\n{path}",
                        requirement.name, one.language, one.package
                    ),
                ));
            }
            None if holding.hold == Imports::Places && places.len() == 1 => {
                breaks.push(broken(
                    one,
                    ImportKind::Place,
                    PACKAGE_IMPORTS,
                    None,
                    places.clone(),
                    format!(
                        "{PACKAGE_IMPORTS}\nplace\n{}\n{}\n{path}",
                        one.language, one.package
                    ),
                ));
            }
            None => {}
        }
    }
    breaks
}
