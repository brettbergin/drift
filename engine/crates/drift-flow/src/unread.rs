//! What a check did not read, and why (docs/gate.md, "What a check
//! does not read").
//!
//! A pass says what was checked only if it says what was not. Each
//! file of a folder that no requirement was held in is told by a
//! lookup, and never by a list of names kept here:
//!
//! 1. A language pack detects the file (`[detect]` in its
//!    `language.toml`: its name, or for a name with no extension how
//!    it begins), the pack's language is one drift reads (it has a
//!    catalog, `flow.toml`), and the file was not read: its text is
//!    not UTF-8 ([`NotRead::Encoding`]), or it is larger than is read
//!    ([`NotRead::Size`]). That file is source by the pack's own
//!    word, and drift would have read it.
//! 2. A pack detects it, the pack says which of its files are tests
//!    (`[tests]`: so its files are a program, where a pack of data or
//!    markup says no such thing), and the language has no table of
//!    what its runtime does (`effects.toml`): [`NotRead::Language`].
//!    Shell, C and Swift today. A requirement over a capability holds
//!    nothing there.
//! 3. No pack detects it, and it is text: no NUL in its first
//!    [`SNIFFED`] bytes, as git tells text from a binary
//!    ([`NotRead::Unknown`]). Java, PHP, Kotlin, C#, a `.vue`
//!    component, a script with no extension and no `#!` line; and
//!    also a `.txt`, a `.csv`, a template. drift has no table that
//!    says which of those is a program, so it does not say: it is
//!    text a person can write code in, and it was not read.
//!
//! What is none of these is not counted: a file a pack of data or
//! markup detects (JSON, YAML, TOML, Markdown, CSS, HTML, a
//! Makefile, a Dockerfile), a binary (an image, an archive, a font),
//! an empty file, a manifest drift reads the packages of, and what is
//! under `.drift`. Nor is a file the folder's sealed rules list in
//! `ignore`: that is how an owner says a file need not be read.

use std::collections::BTreeSet;
use std::path::Path;

use drift_syntax::Languages;

use crate::left::Left;
use crate::manifests::is_manifest;
use crate::readers::Readers;

/// How much of a file's start tells text from a binary: what git
/// looks at.
pub const SNIFFED: usize = 8000;

/// Why a file was not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotRead {
    /// Of a language drift reads, and not UTF-8.
    Encoding,
    /// Of a language drift reads, and larger than is read.
    Size,
    /// Of a language whose runtime drift has no table of.
    Language,
    /// Text of no language a pack knows.
    Unknown,
}

impl NotRead {
    /// Every one, in the order they are said.
    pub const ALL: [Self; 4] = [Self::Encoding, Self::Size, Self::Language, Self::Unknown];

    /// The word a report says it by: `encoding`, `size`, `language`,
    /// `unknown`.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Encoding => "encoding",
            Self::Size => "size",
            Self::Language => "language",
            Self::Unknown => "unknown",
        }
    }
}

/// What is asked of a file to tell why it was not read.
pub struct Looked<'a> {
    /// How many bytes the file at a path is; None if it cannot be had.
    pub len: &'a dyn Fn(&str) -> Option<u64>,
    /// The first [`SNIFFED`] bytes of the file at a path, or all of it
    /// if it is shorter.
    pub start: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// Whether all of the file at a path is UTF-8.
    pub utf8: &'a dyn Fn(&str) -> bool,
}

/// Each of `files` that no requirement was held in, with why: `read`
/// are those that were read, and `out` those a check already says it
/// left out. Also report a file when the language lacks coverage
/// for at least one capability required at that path.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn not_read(
    files: &[String],
    read: &BTreeSet<&str>,
    out: &BTreeSet<&str>,
    languages: &Languages,
    readers: &Readers,
    left: &Left,
    requirements: &[crate::Requirement],
    looked: &Looked<'_>,
) -> Vec<(String, NotRead)> {
    let mut found = Vec::new();
    for path in files {
        let path = path.as_str();
        if out.contains(path)
            || left.listed(path)
            || is_manifest(path)
            || path.starts_with(".drift/")
        {
            continue;
        }
        let start = || {
            (looked.start)(path).map(|bytes| {
                let end = bytes.len().min(drift_syntax::START_BYTES);
                String::from_utf8_lossy(&bytes[..end]).into_owned()
            })
        };
        let why = match languages.packs().detect_file(Path::new(path), start) {
            Some(pack) => {
                let program = !pack.tests.files.is_empty() || !pack.tests.folders.is_empty();
                if !readers.reads_as(&pack.name) {
                    program.then_some(NotRead::Language)
                } else if read.contains(path) {
                    requirements
                        .iter()
                        .any(|rule| {
                            rule.capability.as_deref().is_some_and(|capability| {
                                !readers.covers_capability(&pack.name, capability)
                                    && crate::policy::applies(rule, requirements, path)
                            })
                        })
                        .then_some(NotRead::Language)
                } else if (looked.len)(path)
                    .is_some_and(|len| len > crate::readers::MOST_BYTES as u64)
                {
                    Some(NotRead::Size)
                } else if !(looked.utf8)(path) {
                    Some(NotRead::Encoding)
                } else {
                    // Its grammar could not be loaded, or made nothing
                    // of it: the language is not read here.
                    Some(NotRead::Language)
                }
            }
            None => (looked.start)(path)
                .is_some_and(|bytes| !bytes.is_empty() && !bytes.contains(&0))
                .then_some(NotRead::Unknown),
        };
        if let Some(why) = why {
            found.push((path.to_string(), why));
        }
    }
    found
}
