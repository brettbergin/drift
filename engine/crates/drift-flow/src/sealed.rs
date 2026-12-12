//! Sealing the way itself: what is at a place, held as it was when an
//! owner sealed it (docs/capabilities.md, "Sealing the way itself").
//!
//! `only_in` names a place and holds what is outside it. Nothing holds
//! what is at the place: the function everything is funnelled through
//! can be written again, or defined a second time under it. A
//! requirement over a capability that says `sealed` holds it:
//!
//! ```toml
//! [[require]]
//! name = "one way to call out over HTTP"
//! capability = "http"
//! only_in = ["app/net/client.py::request"]
//! sealed = ["app/net/client.py::request w1-1-5a0c..."]
//! ```
//!
//! Each entry is a place as `only_in` writes one, and after it the
//! fingerprint drift took of what is there ([`way_fingerprint`]): of
//! `file::function`, every definition of that function in the files
//! the place names, each with the lines written straight over it (a
//! decorator, an attribute); of files, all of each. The text is taken
//! as it is written, line ends apart: a string, a number, a comment
//! and how far a line is indented all count, which the fingerprint of
//! a function's shape (`crate::shape`) leaves out on purpose.
//!
//! Where what is there now has another fingerprint, the requirement is
//! broken at it ([`sealed_ways`]). It is a comparison of two numbers
//! and nothing is worked out, so it blocks. It stops when the entry
//! says the fingerprint of what is there, and `.drift/flow.toml` is
//! under the seal: that change counts once an owner has signed it. An
//! entry with no fingerprint yet is broken too, and says so.
//!
//! A requirement that says no `sealed` is held as it always was.

use serde::Serialize;

use crate::check::{Breaks, Broken};
use crate::graph::{End, File};
use crate::lasting::stable;
use crate::only::{glob, width, written_in};
use crate::{By, Function, Place, Requirement, indent, shown};

/// The version of the recipe, written at the start of a sealed place's
/// fingerprint: a change to what is taken of a place changes it.
pub const WAY_RECIPE: &str = "w1";

/// How a sealed place is sealed again, as every report says it.
pub const SEAL_THE_WAY: &str = "an owner reads the change, runs drift capabilities fingerprint to \
                                take what is there now, and seals it: drift gate seal";

/// Where a sealed place is defined: a definition of the function it
/// names, or a file it names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SealedAt {
    /// The file.
    pub file: String,
    /// Where the function's name is; the top of the file for a file.
    pub at: Place,
}

/// A place a requirement seals that is not as it was sealed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SealedWay {
    /// Where to look: the definition added, or the first there is, or
    /// the top of the file the place names.
    pub site: End,
    /// The place, as the requirement writes it.
    pub place: String,
    /// The fingerprint the requirement holds it to; none where none
    /// has been taken.
    pub stored: Option<String>,
    /// The fingerprint of what is there now.
    pub now: String,
    /// Each definition of it there is now, in the order of the files.
    pub definitions: Vec<SealedAt>,
}

/// Whether `said` is a fingerprint of a sealed place, of any recipe:
/// `w1-2-` and hexadecimal digits.
fn is_fingerprint(said: &str) -> bool {
    let mut parts = said.splitn(3, '-');
    let (Some(recipe), Some(count), Some(number)) = (parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    recipe.strip_prefix('w').is_some_and(&digits)
        && digits(count)
        && number.len() >= 12
        && number
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// An entry of `sealed` as its place, and its fingerprint where it has
/// one: what follows the last space, if that is a fingerprint.
#[must_use]
pub fn sealed_entry(entry: &str) -> (&str, Option<&str>) {
    let entry = entry.trim();
    match entry.rsplit_once(char::is_whitespace) {
        Some((place, print)) if is_fingerprint(print) && !place.trim().is_empty() => {
            (place.trim_end(), Some(print))
        }
        _ => (entry, None),
    }
}

/// How many definitions `print` was taken of, if it says.
fn count_of(print: &str) -> Option<usize> {
    print.split('-').nth(1)?.parse().ok()
}

/// Whether `function` of `file` is the one `named` says, which is
/// written in `outer` (as `file::Outer.named` writes it).
fn is_named(file: &File, function: &Function, named: &str, outer: &[&str]) -> bool {
    if function.name != named {
        return false;
    }
    if outer.is_empty() {
        return true;
    }
    let around = written_in(&file.facts.text, function);
    around.len() >= outer.len() && around[around.len() - outer.len()..] == outer[..]
}

/// The text of `function` in `text`: its lines whole, and the lines
/// written straight over it that are indented as it is (a decorator,
/// an attribute, a comment), up to an empty line.
fn text_of<'a>(text: &'a str, function: &Function) -> &'a str {
    let from = function.bytes.start.min(text.len());
    let to = function.bytes.end.min(text.len());
    let mut start = text[..from].rfind('\n').map_or(0, |at| at + 1);
    let end = text[to..].find('\n').map_or(text.len(), |at| to + at);
    let indented = width(&text[start..end.max(start)]);
    while start > 0 {
        let before = text[..start - 1].rfind('\n').map_or(0, |at| at + 1);
        let line = &text[before..start - 1];
        if line.trim().is_empty() || width(line) != indented {
            break;
        }
        start = before;
    }
    &text[start..end.max(start)]
}

/// The fingerprint of what is at `place` in `files`, and where each
/// definition of it is: [`WAY_RECIPE`], how many definitions (or
/// files) it is of, and a number of their text, each with its file's
/// path, in the order of the paths. The number is SipHash-2-4 under
/// fixed keys, twice (`crate::lasting::stable`): the same in every run
/// on every machine. It tells a change; it is not what keeps a forger
/// out, which is the seal over the file it is written in.
#[must_use]
pub fn way_fingerprint(files: &[File], place: &str) -> (String, Vec<SealedAt>) {
    let (pattern, function) = match place.split_once("::") {
        None => (place.trim(), None),
        Some((pattern, function)) => (pattern.trim(), Some(function.trim().replace("::", "."))),
    };
    let mut matching: Vec<&File> = files
        .iter()
        .filter(|file| glob(pattern, &file.path))
        .collect();
    matching.sort_by(|a, b| a.path.cmp(&b.path));
    let mut said = String::new();
    let mut definitions = Vec::new();
    let mut take = |file: &File, text: &str, at: Place| {
        said.push_str(&file.path);
        said.push('\0');
        // CRLF line ends are read as LF, as the seal reads them.
        said.push_str(text.replace("\r\n", "\n").trim_end_matches('\r'));
        said.push('\0');
        definitions.push(SealedAt {
            file: file.path.clone(),
            at,
        });
    };
    for file in matching {
        let text: &str = &file.facts.text;
        match &function {
            None => take(file, text, Place::default()),
            Some(function) => {
                let mut outer: Vec<&str> = function.split('.').map(str::trim).collect();
                let Some(named) = outer.pop() else {
                    continue;
                };
                let mut found: Vec<&Function> = file
                    .facts
                    .functions
                    .iter()
                    .filter(|candidate| is_named(file, candidate, named, &outer))
                    .collect();
                found.sort_by_key(|function| function.bytes.start);
                for function in found {
                    take(file, text_of(text, function), function.at);
                }
            }
        }
    }
    let (high, low) = stable(&said);
    (
        format!("{WAY_RECIPE}-{}-{high:016x}{low:016x}", definitions.len()),
        definitions,
    )
}

impl SealedWay {
    /// What changed, and how it is sealed again.
    #[must_use]
    pub fn said(&self) -> String {
        let place = &self.place;
        let Some(stored) = &self.stored else {
            return format!(
                "{place} is to be sealed, and no fingerprint of it has been taken: {SEAL_THE_WAY}"
            );
        };
        let now = self.definitions.len();
        let before = count_of(stored);
        if now == 0 {
            return format!("{place} is sealed, and is no longer there: {SEAL_THE_WAY}");
        }
        if before.is_some_and(|before| before != now) {
            let times = |count: usize| {
                if count == 1 {
                    "once".to_string()
                } else {
                    format!("{count} times")
                }
            };
            let of_files = !place.contains("::");
            let each: Vec<String> = self
                .definitions
                .iter()
                .map(|one| {
                    if of_files {
                        one.file.clone()
                    } else {
                        format!("{}:{}", one.file, one.at.line + 1)
                    }
                })
                .collect();
            let before = before.unwrap_or(0);
            return if of_files {
                format!(
                    "{place} is sealed, and is {now} files where it was {before} when an owner \
                     sealed it ({}): {SEAL_THE_WAY}",
                    each.join(", ")
                )
            } else {
                format!(
                    "{place} is sealed, and is defined {} where it was defined {} when an owner \
                     sealed it ({}): {SEAL_THE_WAY}",
                    times(now),
                    times(before),
                    each.join(", ")
                )
            };
        }
        format!("{place} is sealed, and is not as it was when an owner sealed it: {SEAL_THE_WAY}")
    }
}

/// Where to look for a sealed place that changed: the last definition
/// where there are more than were sealed (the one added), else the
/// first; with none, the top of the file the place names.
fn site(files: &[File], place: &str, stored: Option<&str>, definitions: &[SealedAt]) -> End {
    let more = stored
        .and_then(count_of)
        .is_some_and(|before| definitions.len() > before);
    let at = if more {
        definitions.last()
    } else {
        definitions.first()
    };
    let Some(at) = at else {
        return End {
            kind: "sealed".to_string(),
            file: place
                .split_once("::")
                .map_or(place, |(file, _)| file)
                .trim()
                .to_string(),
            ..End::default()
        };
    };
    let line = files
        .iter()
        .find(|file| file.path == at.file)
        .and_then(|file| file.facts.text.lines().nth(at.at.line as usize))
        .unwrap_or("");
    End {
        rule: String::new(),
        kind: "sealed".to_string(),
        file: at.file.clone(),
        function: None,
        function_at: None,
        at: at.at,
        text: shown(line),
        indent: indent(line),
    }
}

/// What breaks each of `requirements` by a place it seals: each place
/// of `sealed` whose fingerprint in `files` is not the one written
/// after it, or that has none written. Known by the requirement, the
/// place, and what is there now: another change is another break, and
/// accepting one accepts no other.
#[must_use]
pub fn sealed_ways(files: &[File], requirements: &[Requirement]) -> Vec<Broken> {
    let mut broken = Vec::new();
    for requirement in requirements {
        for entry in &requirement.sealed {
            let (place, stored) = sealed_entry(entry);
            let (now, definitions) = way_fingerprint(files, place);
            if stored == Some(now.as_str()) {
                continue;
            }
            let known = format!("{}\nsealed\n{place}\n{now}", requirement.name);
            broken.push(Broken {
                requirement: requirement.name.clone(),
                through: None,
                message: requirement.message.clone(),
                fingerprint: format!("{:016x}", crate::review::fnv(&known)),
                also: Vec::new(),
                breaks: Breaks::Way(Box::new(SealedWay {
                    site: site(files, place, stored, &definitions),
                    place: place.to_string(),
                    stored: stored.map(str::to_string),
                    now,
                    definitions,
                })),
                by: By::Call,
                uncertain: false,
            });
        }
    }
    broken
}
