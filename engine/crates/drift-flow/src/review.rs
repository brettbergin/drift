//! What a person has said of a path: that it was looked at and is
//! fine, or that it needs fixing, with a note.
//!
//! A path is known from one look to the next by its fingerprint: the
//! rule at each end, and each function it goes through by its file and
//! its name. Where any of it is on a line is left out, so what was said
//! of a path holds while lines are written above it or between its
//! steps. Two paths that differ only in where they are in the same
//! functions are one path to this: what is said of one is said of the
//! other.
//!
//! What is said is kept in a folder's `.drift/flow-reviews.toml`, a
//! file meant to be kept with the folder's code, so that what one
//! person has looked at the next need not look at again.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::{Found, Path};

/// What was said of a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Looked at, and fine: data that comes in there cannot do there
    /// what the sink is feared for, or is checked on the way.
    Fine,
    /// Looked at, and to be fixed.
    Fix,
}

impl Verdict {
    /// As a sentence says it.
    #[must_use]
    pub fn said(self) -> &'static str {
        match self {
            Self::Fine => "fine",
            Self::Fix => "needs fixing",
        }
    }
}

/// A verdict on a path, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Review {
    /// What was said.
    pub verdict: Verdict,
    /// Why, in a person's words: empty if they said nothing.
    pub note: String,
}

/// One path's entry in the file.
#[derive(Serialize, Deserialize)]
struct Entry {
    fingerprint: String,
    /// What the path was called when it was reviewed, for a person
    /// reading the file: a look does not read it.
    #[serde(default)]
    title: String,
    verdict: Verdict,
    #[serde(default)]
    note: String,
}

/// The file.
#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    path: Vec<Entry>,
}

/// What has been said of a folder's paths, by fingerprint.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reviews {
    /// Each path's review and what it was called, in the order of
    /// their fingerprints, which is the order they are written in.
    by: BTreeMap<String, (Review, String)>,
}

/// What the file says of itself, over what it holds.
const HEADER: &str = "\
# What has been said of the paths Flow finds in this folder: each is
# known by its fingerprint, the rule at each end and the functions it
# goes through. drift writes this file (Flow > Mark Path Reviewed);
# keep it with the code, so that a path looked at once stays looked at.
";

impl Reviews {
    /// Reads what a `.drift/flow-reviews.toml` says. An empty file says
    /// nothing; one that cannot be read says why.
    ///
    /// # Errors
    ///
    /// When the text is not TOML, or an entry has no fingerprint or a
    /// verdict that is neither `fine` nor `fix`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let file: File = toml::from_str(text).map_err(|why| why.message().to_string())?;
        let mut by = BTreeMap::new();
        for entry in file.path {
            if entry.fingerprint.trim().is_empty() {
                return Err("a path is reviewed with no fingerprint".to_string());
            }
            by.insert(
                entry.fingerprint,
                (
                    Review {
                        verdict: entry.verdict,
                        note: entry.note,
                    },
                    entry.title,
                ),
            );
        }
        Ok(Self { by })
    }

    /// The file, as it is written: the same way each time, in the order
    /// of the fingerprints, so that two people's changes to it merge.
    #[must_use]
    pub fn text(&self) -> String {
        let mut text = HEADER.to_string();
        for (fingerprint, (review, title)) in &self.by {
            let entry = Entry {
                fingerprint: fingerprint.clone(),
                title: title.clone(),
                verdict: review.verdict,
                note: review.note.clone(),
            };
            let table = toml::to_string(&entry).unwrap_or_default();
            let _ = write!(text, "\n[[path]]\n{table}");
        }
        text
    }

    /// What was said of the path of `fingerprint`, if anything.
    #[must_use]
    pub fn get(&self, fingerprint: &str) -> Option<&Review> {
        self.by.get(fingerprint).map(|(review, _)| review)
    }

    /// Says `review` of the path of `fingerprint`, called `title`; or,
    /// given none, takes back what was said of it. Whether anything
    /// changed.
    pub fn set(&mut self, fingerprint: &str, title: &str, review: Option<Review>) -> bool {
        match review {
            None => self.by.remove(fingerprint).is_some(),
            Some(review) => {
                let wanted = (review, title.to_string());
                if self.by.get(fingerprint) == Some(&wanted) {
                    return false;
                }
                self.by.insert(fingerprint.to_string(), wanted);
                true
            }
        }
    }

    /// How many paths something has been said of.
    #[must_use]
    pub fn len(&self) -> usize {
        self.by.len()
    }

    /// Each path something has been said of, in the order of the
    /// fingerprints: its fingerprint, what was said, and what it was
    /// called.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Review, &str)> {
        self.by
            .iter()
            .map(|(fingerprint, (review, title))| (fingerprint.as_str(), review, title.as_str()))
    }

    /// How many paths have been said to be fine, and how many to need
    /// fixing.
    #[must_use]
    pub fn counts(&self) -> (usize, usize) {
        let fine = self
            .by
            .values()
            .filter(|(review, _)| review.verdict == Verdict::Fine)
            .count();
        (fine, self.by.len() - fine)
    }

    /// Whether nothing has been said of any.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by.is_empty()
    }
}

/// FNV-1a, 64 bits: the same from one build to the next and on every
/// machine, which the standard library's hasher does not promise.
pub(crate) fn fnv(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// A function as a fingerprint has it: its file and its name, `-` for
/// the top of the file.
fn function(file: &str, name: Option<&str>) -> String {
    format!("{file}#{}", name.unwrap_or("-"))
}

/// `path`'s fingerprint: 16 hex digits made from the rule at each end
/// and each function it goes through, in order, with how it got there.
pub(crate) fn fingerprint(path: &Path) -> String {
    let mut said = format!(
        "{}\n{}\n{}",
        path.source.rule,
        path.sink.rule,
        function(&path.source.file, path.source.function.as_deref())
    );
    for hop in &path.hops {
        let how = match hop.kind {
            crate::HopKind::Calls => '>',
            crate::HopKind::Returns => '<',
            crate::HopKind::Encloses => '^',
        };
        let _ = write!(said, "\n{how}{}", function(&hop.to_file, hop.to.as_deref()));
    }
    let _ = write!(
        said,
        "\n={}",
        function(&path.sink.file, path.sink.function.as_deref())
    );
    format!("{:016x}", fnv(&said))
}

/// What `path` is wherever its code is written: the rule at each end
/// and the name of each function it goes through, in order, with how it
/// got there, and not their files. A path whose files were renamed, or
/// whose functions moved from one file to another, is the same shape;
/// so are two paths through functions of the same names in different
/// files.
#[must_use]
pub fn shape(path: &Path) -> String {
    let name = |name: Option<&str>| name.unwrap_or("-").to_string();
    let mut said = format!(
        "{}\n{}\n{}",
        path.source.rule,
        path.sink.rule,
        name(path.source.function.as_deref())
    );
    for hop in &path.hops {
        let how = match hop.kind {
            crate::HopKind::Calls => '>',
            crate::HopKind::Returns => '<',
            crate::HopKind::Encloses => '^',
        };
        let _ = write!(said, "\n{how}{}", name(hop.to.as_deref()));
    }
    let _ = write!(said, "\n={}", name(path.sink.function.as_deref()));
    format!("{:016x}", fnv(&said))
}

impl Found {
    /// Puts on each path what `reviews` says of it, and takes off what
    /// they no longer say.
    pub fn reviewed(&mut self, reviews: &Reviews) {
        for path in &mut self.paths {
            path.review = reviews.get(&path.fingerprint).cloned();
        }
    }
}
