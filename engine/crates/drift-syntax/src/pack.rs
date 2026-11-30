//! Language packs: a language as data.
//!
//! A pack is a folder under `packs/` named for its language, holding
//! `language.toml` and its queries:
//!
//! ```toml
//! name = "python"
//! title = "Python"
//!
//! [detect]
//! extensions = ["py", "pyi"]
//! filenames = ["SConstruct"]
//! interpreters = ["python", "python3"]
//!
//! [comment]
//! line = "#"
//!
//! [indent]
//! after = [":"]
//!
//! [grammar]
//! source = "https://github.com/tree-sitter/tree-sitter-python"
//! rev = "293fdc02038ee2bf0e2e206711b69c90ac0d413f"
//! ```
//!
//! Adding a language is adding such a folder. Nothing here loads a
//! grammar; that is [`crate::Language`].

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// How a language writes comments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comment {
    /// What starts a comment that runs to the end of the line.
    pub line: Option<String>,
    /// What opens and closes a comment that can stop mid-line.
    pub block: Option<(String, String)>,
}

/// What the language adds to the rule that a line ending in an open
/// bracket indents the next.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Indent {
    /// A line ending in one of these indents the next (Python's `:`).
    pub after: Vec<String>,
}

/// Where a pack's tree-sitter grammar comes from. `drift-grammars`
/// fetches exactly this commit and builds it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grammar {
    /// The repository.
    pub source: String,
    /// The commit, in full.
    pub rev: String,
    /// The folder in the repository that holds `src/parser.c`; empty for
    /// the top.
    pub path: String,
    /// The function that returns the language: `tree_sitter_<name>`
    /// unless the pack says otherwise.
    pub symbol: String,
}

/// One language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pack {
    /// What the pack's folder is called, and what other packs and a
    /// modeline call the language.
    pub name: String,
    /// What a person calls it.
    pub title: String,
    /// Whether no file is this by itself: a pack another brings in (the
    /// half of Markdown that is inside a paragraph). Not offered in a
    /// list of languages.
    pub hidden: bool,
    /// Which files its queries are read from.
    pub queries: Queries,
    /// How to tell a file is in this language.
    pub detect: Detect,
    /// How it writes comments.
    pub comment: Comment,
    /// What it adds to indentation.
    pub indent: Indent,
    /// Its grammar. A pack without one still names its files and
    /// comments; its text gets the generic colors.
    pub grammar: Option<Grammar>,
    /// The pack's folder.
    pub root: PathBuf,
}

/// The files a pack's queries are read from, each list in order. A name
/// is a file in the pack's own `queries` folder; `pack/name` is one in
/// another pack's, which is how TSX is JavaScript's patterns, then
/// JSX's, then TypeScript's. Where two patterns take the same node the
/// later one wins, so what is listed later overrides.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Queries {
    /// What each piece of text is. `highlights.scm` unless listed.
    pub highlights: Vec<String>,
    /// Where another language starts. `injections.scm` unless listed.
    pub injections: Vec<String>,
    /// What a file defines. `tags.scm` unless listed.
    pub tags: Vec<String>,
    /// What folds where indentation does not say. `folds.scm` unless
    /// listed.
    pub folds: Vec<String>,
}

/// How to tell a file is in a language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Detect {
    /// File name extensions, without the dot, in lower case.
    pub extensions: Vec<String>,
    /// Whole file names, exactly.
    pub filenames: Vec<String>,
    /// Ways such a file's name can begin: `Dockerfile.` for
    /// `Dockerfile.dev`.
    pub prefixes: Vec<String>,
    /// Programs a `#!` line can name.
    pub interpreters: Vec<String>,
    /// What a vim or emacs modeline can call the language, in lower
    /// case. The pack's name unless it says otherwise.
    pub modes: Vec<String>,
    /// Ways the first line of such a file can begin.
    pub first_line: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct QueriesFile {
    highlights: Option<Vec<String>>,
    injections: Option<Vec<String>>,
    tags: Option<Vec<String>>,
    folds: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PackFile {
    name: String,
    title: Option<String>,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    queries: QueriesFile,
    #[serde(default)]
    detect: DetectFile,
    #[serde(default)]
    comment: CommentFile,
    #[serde(default)]
    indent: IndentFile,
    grammar: Option<GrammarFile>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct DetectFile {
    #[serde(default)]
    extensions: Vec<String>,
    #[serde(default)]
    filenames: Vec<String>,
    #[serde(default)]
    prefixes: Vec<String>,
    #[serde(default)]
    interpreters: Vec<String>,
    modes: Option<Vec<String>>,
    #[serde(default)]
    first_line: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommentFile {
    line: Option<String>,
    block: Option<(String, String)>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct IndentFile {
    #[serde(default)]
    after: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GrammarFile {
    source: String,
    rev: String,
    #[serde(default)]
    path: String,
    symbol: Option<String>,
}

impl Pack {
    /// The pack `text` (a `language.toml`) describes, in `root`.
    fn parse(text: &str, root: &Path) -> Result<Self, String> {
        let file: PackFile = toml::from_str(text).map_err(|error| {
            // One line: where, and what.
            error.message().to_string()
        })?;
        let lower = |list: Vec<String>| list.into_iter().map(|item| item.to_lowercase()).collect();
        Ok(Self {
            title: file.title.unwrap_or_else(|| file.name.clone()),
            hidden: file.hidden,
            queries: Queries {
                highlights: file
                    .queries
                    .highlights
                    .unwrap_or_else(|| vec!["highlights.scm".to_string()]),
                injections: file
                    .queries
                    .injections
                    .unwrap_or_else(|| vec!["injections.scm".to_string()]),
                tags: file
                    .queries
                    .tags
                    .unwrap_or_else(|| vec!["tags.scm".to_string()]),
                folds: file
                    .queries
                    .folds
                    .unwrap_or_else(|| vec!["folds.scm".to_string()]),
            },
            detect: Detect {
                extensions: lower(file.detect.extensions),
                filenames: file.detect.filenames,
                prefixes: file.detect.prefixes,
                interpreters: file.detect.interpreters,
                modes: lower(file.detect.modes.unwrap_or_else(|| vec![file.name.clone()])),
                first_line: file.detect.first_line,
            },
            comment: Comment {
                line: file.comment.line,
                block: file.comment.block,
            },
            indent: Indent {
                after: file.indent.after,
            },
            grammar: file.grammar.map(|grammar| Grammar {
                symbol: grammar
                    .symbol
                    .unwrap_or_else(|| format!("tree_sitter_{}", file.name)),
                source: grammar.source,
                rev: grammar.rev,
                path: grammar.path,
            }),
            name: file.name,
            root: root.to_path_buf(),
        })
    }
}

/// Every pack there is.
#[derive(Clone, Debug, Default)]
pub struct Packs {
    /// By name.
    packs: Vec<Pack>,
    /// Where the built grammars are: `<name>.dylib`, or `.so`.
    grammars: PathBuf,
}

impl Packs {
    /// The packs in the folder `packs`, whose grammars were built into
    /// `grammars`, and what was wrong with any that could not be read.
    /// A folder that is not there holds no packs.
    #[must_use]
    pub fn load(packs: &Path, grammars: &Path) -> (Self, Vec<String>) {
        let mut found = Vec::new();
        let mut problems = Vec::new();
        let mut folders: Vec<PathBuf> = fs::read_dir(packs)
            .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
            .unwrap_or_default();
        folders.sort();
        for folder in folders {
            let Some(name) = folder.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let Ok(text) = fs::read_to_string(folder.join("language.toml")) else {
                continue;
            };
            match Pack::parse(&text, &folder) {
                Ok(pack) if pack.name == name => found.push(pack),
                Ok(pack) => problems.push(format!(
                    "{name}/language.toml: the pack in a folder is named for the folder, not \"{}\"",
                    pack.name
                )),
                Err(why) => problems.push(format!("{name}/language.toml: {why}")),
            }
        }
        (
            Self {
                packs: found,
                grammars: grammars.to_path_buf(),
            },
            problems,
        )
    }

    /// The pack called `name`.
    #[must_use]
    pub fn pack(&self, name: &str) -> Option<&Pack> {
        self.packs
            .binary_search_by(|pack| pack.name.as_str().cmp(name))
            .ok()
            .map(|index| &self.packs[index])
    }

    /// Every pack's name, in order.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        self.packs.iter().map(|pack| pack.name.as_str()).collect()
    }

    /// Every pack, by name.
    #[must_use]
    pub fn all(&self) -> &[Pack] {
        &self.packs
    }

    /// The packs a person can choose from: every one that is not hidden.
    #[must_use]
    pub fn offered(&self) -> Vec<&Pack> {
        self.packs.iter().filter(|pack| !pack.hidden).collect()
    }

    /// Where the built grammar of `pack` is.
    #[must_use]
    pub fn grammar_file(&self, pack: &Pack) -> PathBuf {
        let extension = if cfg!(target_os = "macos") {
            "dylib"
        } else {
            "so"
        };
        self.grammars.join(format!("{}.{extension}", pack.name))
    }

    /// The language of a file at `path` that begins with `start`.
    ///
    /// Its name says most: a whole name a pack lists, then how the name
    /// begins, then its extension. Failing those, how the text begins: a
    /// `#!` line, a vim or
    /// emacs modeline in its first lines, or a beginning a pack lists.
    #[must_use]
    pub fn detect(&self, path: Option<&Path>, start: &str) -> Option<&Pack> {
        let name = path
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str());
        if let Some(name) = name {
            if let Some(pack) =
                self.find(|detect| detect.filenames.iter().any(|known| known == name))
            {
                return Some(pack);
            }
            if let Some(pack) = self.find(|detect| {
                detect
                    .prefixes
                    .iter()
                    .any(|known| !known.is_empty() && name.starts_with(known.as_str()))
            }) {
                return Some(pack);
            }
            // Every extension the name has, longest first: `a.d.ts` is
            // `d.ts` before it is `ts`. A name that only starts with a
            // dot has none.
            let lower = name.to_lowercase();
            let mut rest = lower.trim_start_matches('.');
            while let Some((_, extension)) = rest.split_once('.') {
                if let Some(pack) =
                    self.find(|detect| detect.extensions.iter().any(|known| known == extension))
                {
                    return Some(pack);
                }
                rest = extension;
            }
        }

        let first = start.lines().next().unwrap_or("");
        if let Some(program) = interpreter(first) {
            // `python3.12` is python3, and failing that python.
            let bare = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
            let exact =
                self.find(|detect| detect.interpreters.iter().any(|known| known == program));
            if let Some(pack) = exact.or_else(|| {
                self.find(|detect| detect.interpreters.iter().any(|known| known == bare))
            }) {
                return Some(pack);
            }
        }
        if let Some(mode) = start.lines().take(5).find_map(modeline)
            && let Some(pack) = self.find(|detect| detect.modes.contains(&mode))
        {
            return Some(pack);
        }
        self.find(|detect| {
            detect
                .first_line
                .iter()
                .any(|known| !known.is_empty() && first.starts_with(known.as_str()))
        })
    }

    fn find(&self, matches: impl Fn(&Detect) -> bool) -> Option<&Pack> {
        self.packs.iter().find(|pack| matches(&pack.detect))
    }
}

/// The program a `#!` line runs: the name of what it names, or of what
/// `env` is asked to find.
fn interpreter(line: &str) -> Option<&str> {
    fn name(word: &str) -> &str {
        word.rsplit('/').next().unwrap_or(word)
    }
    let mut words = line.strip_prefix("#!")?.split_whitespace();
    let program = name(words.next()?);
    if program != "env" {
        return Some(program);
    }
    // Past env's own options and any VAR=value.
    words
        .find(|word| !word.starts_with('-') && !word.contains('='))
        .map(name)
}

/// The language a vim or emacs modeline on `line` names, in lower case.
fn modeline(line: &str) -> Option<String> {
    // emacs: -*- python -*-, or -*- coding: utf-8; mode: python -*-
    if let Some((_, rest)) = line.split_once("-*-")
        && let Some((inside, _)) = rest.split_once("-*-")
    {
        if !inside.contains(':') {
            return Some(inside.trim().to_lowercase());
        }
        for setting in inside.split(';') {
            if let Some((key, value)) = setting.split_once(':')
                && key.trim().eq_ignore_ascii_case("mode")
            {
                return Some(value.trim().to_lowercase());
            }
        }
    }
    // vim: "vim: set ft=python:" or "vi: filetype=python sw=4"
    let after = ["vim:", "vi:", "ex:"]
        .iter()
        .find_map(|marker| line.split_once(marker).map(|(_, after)| after))?;
    after
        .split(|c: char| c.is_whitespace() || c == ':')
        .find_map(|setting| {
            setting
                .strip_prefix("ft=")
                .or_else(|| setting.strip_prefix("filetype="))
        })
        .map(str::to_lowercase)
}
