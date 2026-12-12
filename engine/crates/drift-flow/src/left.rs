//! What a folder leaves out of its ways: code kept in it that is not
//! its own.
//!
//! A folder often holds someone else's code beside its own: packages
//! copied in (`vendor/`, `thirdparty/`), or installed in place
//! (`node_modules/`). Counted as the folder's, each is a crowd of ways
//! of doing everything, and the packages it imports are read as if
//! the folder asked for them. So three things leave it out, and only
//! these: the census over capabilities (`crate::ways`: such a file has
//! no way, and is counted in no capability), the functions an effect
//! summary lists and counts, and the finding of the packages a folder
//! imports (`crate::packages`).
//!
//! Nothing else does. Such a file is read like any other; a look
//! follows data into it and out of it; a call into it is a call; and
//! a requirement is checked in it as anywhere, unless the requirement
//! itself says where it holds (`only_in`). To leave a file out of a
//! look is another thing, and is not said here.
//!
//! The rule, in the order it is asked:
//!
//! 1. A path the folder says is its own is never left out: an entry
//!    of `ignore` that starts with `!` (`"!app/vendor/**"`).
//! 2. A path an entry of `ignore` names is left out: a glob from the
//!    folder, as `only_in` writes one (`"thirdparty/**"`,
//!    `"lib/generated"`).
//! 3. A path under a directory called `node_modules`, `vendor`,
//!    `third_party` or `thirdparty`, at any depth, is left out: drift
//!    takes a directory of such a name to be someone else's code
//!    unless the folder says it is its own (1).
//! 4. So is a path under `.github`, `benches` or `benchsuite`: what
//!    builds, checks or measures the program and is not the program,
//!    as its tests are not (docs/flow.md, Tests are left out); and of
//!    a Rust file of the folder's, what is written for its tests
//!    inside it (`#[cfg(test)]` items, `mod tests`), [`Left::tests_in`].
//!
//! **Under a requirement over a capability, a name alone is no free
//! pass.** Rules 3 and 4, and a file its pack calls a test, leave a
//! file out by nothing an owner signed: anyone can make a directory
//! called `vendor`. So a check asks which of those files the folder's
//! own code reaches ([`crate::left_reach`]: an import that names the
//! file, a load of it by a name or a path written out, or a call
//! worked out surely to be into it, from the folder's own code or
//! from a file reached so), and holds those as the
//! folder's own ([`Left::judging`]). What stays out is what nothing
//! of the folder's reaches, a copy of a package kept where its
//! language keeps packages, and what `ignore` lists (2): that file is
//! sealed, so that exemption is an owner's.
//!
//! Beside these, tooling folders are listed last: a way under
//! `script/`, `scripts/`, `tools/` or `hack/` at the folder's top is
//! ranked after the program's own in the census ([`Left::listed_last`]),
//! and is left out of nothing.

use std::collections::{BTreeMap, BTreeSet};

use crate::catalog::Project;
use crate::only::glob;

/// The names of directories taken to hold someone else's code.
pub const KEPT_FOR_OTHERS: [&str; 4] = ["node_modules", "vendor", "third_party", "thirdparty"];

/// The names of directories taken to hold what builds, checks or
/// measures a program, and is not it.
pub const TOOLING: [&str; 3] = [".github", "benches", "benchsuite"];

/// The names of directories at the top of a folder taken to hold its
/// tooling (`script/ghmock`, a mock server for its tests; `scripts/`,
/// `tools/`, and Go's `hack/`): listed last in the census over
/// capabilities, after the program's own ways ([`Left::listed_last`]),
/// and neither left out of it nor of anything else.
pub const LISTED_LAST: [&str; 4] = ["script", "scripts", "tools", "hack"];

/// What a folder leaves out of its ways. The default leaves nothing
/// out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Left {
    /// The globs the folder says to leave out.
    ignore: Vec<String>,
    /// The globs the folder says are its own.
    own: Vec<String>,
    /// Whether directories of the usual names are left out.
    usual: bool,
    /// The files a pack calls tests, where a check read them
    /// ([`Left::judging`]): left out as tests are.
    tests: BTreeSet<String>,
    /// The files left out by a name alone, or as tests, that the
    /// folder's own code reaches, each with the file that reaches it:
    /// held as the folder's own ([`Left::judging`]).
    judged: BTreeMap<String, String>,
}

/// The rule a file is left out by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LeftBy {
    /// The folder's own rules list it (`ignore`): what an owner
    /// sealed.
    Ignore,
    /// It is under a directory of a usual name (`vendor`,
    /// `node_modules`, `.github`, ...), and nothing of the folder's
    /// own code reaches it.
    Name,
    /// Its language's pack calls it a test, and nothing of the
    /// folder's own code reaches it.
    Tests,
}

impl LeftBy {
    /// The word a report says it by: `ignore`, `name`, `tests`.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Ignore => "ignore",
            Self::Name => "name",
            Self::Tests => "tests",
        }
    }
}

impl Left {
    /// What the folder whose rules are `project` leaves out: what it
    /// says (`ignore`), and the directories of the usual names. A
    /// folder with no rules leaves out those directories.
    #[must_use]
    pub fn of(project: Option<&Project>) -> Self {
        let mut left = Self {
            usual: true,
            ..Self::default()
        };
        for entry in project.map(Project::ignore).unwrap_or_default() {
            let entry = entry.trim();
            match entry.strip_prefix('!') {
                Some(own) => left.own.push(own.trim().to_string()),
                None => left.ignore.push(entry.to_string()),
            }
        }
        left
    }

    /// Whether `path`, from the folder, is left out.
    #[must_use]
    pub fn out(&self, path: &str) -> bool {
        self.by(path).is_some()
    }

    /// The rule `path`, from the folder, is left out by; None for one
    /// that is not: the folder's own code, and what its own code
    /// reaches ([`Left::judging`]).
    #[must_use]
    pub fn by(&self, path: &str) -> Option<LeftBy> {
        if self.says_own(path) {
            return None;
        }
        if self.listed(path) {
            return Some(LeftBy::Ignore);
        }
        if self.judged.contains_key(path) {
            return None;
        }
        if self.tests.contains(path) {
            return Some(LeftBy::Tests);
        }
        self.named(path).map(|_| LeftBy::Name)
    }

    /// Whether the folder says `path` is its own (`"!app/vendor/**"`).
    #[must_use]
    pub fn says_own(&self, path: &str) -> bool {
        self.own.iter().any(|pattern| glob(pattern, path))
    }

    /// Whether the folder's rules list `path` in `ignore`: left out
    /// by what an owner sealed, whatever reaches it.
    #[must_use]
    pub fn listed(&self, path: &str) -> bool {
        !self.says_own(path) && self.ignore.iter().any(|pattern| glob(pattern, path))
    }

    /// The directory of a usual name `path` is under, the outermost:
    /// `vendor` of `app/vendor/six.py`. None where there is none, or
    /// nothing is left out by default.
    #[must_use]
    pub fn named<'a>(&self, path: &'a str) -> Option<&'a str> {
        if !self.usual {
            return None;
        }
        let mut names: Vec<&str> = path.split(['/', '\\']).collect();
        // The last is the file's own name.
        names.pop();
        names
            .into_iter()
            .find(|name| KEPT_FOR_OTHERS.contains(name) || TOOLING.contains(name))
    }

    /// This, as a check of requirements over capabilities has it:
    /// with `tests`, the files a pack calls tests that were read, left
    /// out as tests are; and with `reached`, the files left out by a
    /// name alone or as tests that the folder's own code reaches
    /// ([`crate::left_reach`]), each with the file that reaches it,
    /// left out no longer.
    #[must_use]
    pub fn judging(mut self, tests: BTreeSet<String>, reached: BTreeMap<String, String>) -> Self {
        self.tests = tests;
        self.judged = reached;
        self
    }

    /// Of a file held because the folder's own code reaches it though
    /// a name alone, or its being a test, would leave it out: the file
    /// that reaches it.
    #[must_use]
    pub fn judged(&self, path: &str) -> Option<&str> {
        if self.says_own(path) || self.listed(path) {
            return None;
        }
        self.judged.get(path).map(String::as_str)
    }

    /// Every file held so, with the file that reaches it.
    pub fn all_judged(&self) -> impl Iterator<Item = (&str, &str)> {
        self.judged
            .iter()
            .filter(|(path, _)| self.judged(path).is_some())
            .map(|(path, by)| (path.as_str(), by.as_str()))
    }

    /// Whether `path` is one a pack calls a test, as a check was told
    /// ([`Left::judging`]).
    #[must_use]
    pub fn is_test(&self, path: &str) -> bool {
        self.tests.contains(path)
    }

    /// The bytes of `text`, the file at `path`, that are written for
    /// its tests and left out with them: in Rust, an item marked
    /// `#[cfg(test)]` and a `mod tests` (or `mod test`), whole. None
    /// for another language, where the folder says the file is its
    /// own, or where nothing is left out by default.
    #[must_use]
    pub fn tests_in(&self, path: &str, text: &str) -> Vec<std::ops::Range<usize>> {
        if !self.usual || !path.ends_with(".rs") || self.says_own(path) {
            return Vec::new();
        }
        written_for_tests(text)
    }

    /// Whether `path`, from the folder, is under one of the tooling
    /// folders at its top ([`LISTED_LAST`]) and not one the folder
    /// says is its own: its ways are listed after the program's own.
    /// Nothing is left out for it.
    #[must_use]
    pub fn listed_last(&self, path: &str) -> bool {
        self.usual
            && !self.own.iter().any(|pattern| glob(pattern, path))
            && path
                .split_once(['/', '\\'])
                .is_some_and(|(top, _)| LISTED_LAST.contains(&top))
    }

    /// Whether anything can be left out.
    #[must_use]
    pub fn any(&self) -> bool {
        self.usual || !self.ignore.is_empty()
    }

    /// What of the file at `path`, whose text is `text`, is left out:
    /// all of it ([`Left::out`]), or what it writes for its tests
    /// ([`Left::tests_in`]). The one answer the census over
    /// capabilities and a requirement over a capability both ask, so
    /// that what is no way is never a break either.
    #[must_use]
    pub fn in_file(&self, path: &str, text: &str) -> LeftIn {
        if self.out(path) {
            return LeftIn {
                all: true,
                tests: Vec::new(),
            };
        }
        LeftIn {
            all: false,
            tests: self.tests_in(path, text),
        }
    }
}

/// The bytes of `text`, a Rust file's, that are written for its
/// tests: an item marked `#[cfg(test)]` and a `mod tests` (or `mod
/// test`), whole ([`Left::tests_in`]).
pub(crate) fn written_for_tests(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut found: Vec<std::ops::Range<usize>> = Vec::new();
    let mut from = 0;
    while from < text.len() {
        let marked = text[from..].find("#[cfg(test)]").map(|at| from + at);
        let module = ["mod tests", "mod test "]
            .iter()
            .filter_map(|lead| {
                let mut at = from;
                while let Some(found) = text[at..].find(lead) {
                    let start = at + found;
                    let before = text[..start].chars().next_back();
                    let after = text[start + lead.len()..].trim_start();
                    if before.is_none_or(|c| !c.is_alphanumeric() && c != '_')
                        && after.starts_with('{')
                    {
                        return Some(start);
                    }
                    at = start + lead.len();
                }
                None
            })
            .min();
        let Some(start) = [marked, module].into_iter().flatten().min() else {
            break;
        };
        let end = item_end(text, start);
        found.push(start..end);
        from = end.max(start + 1);
    }
    found
}

/// What of one file is left out ([`Left::in_file`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeftIn {
    all: bool,
    tests: Vec<std::ops::Range<usize>>,
}

impl LeftIn {
    /// Whether all of the file is.
    #[must_use]
    pub fn all(&self) -> bool {
        self.all
    }

    /// Whether the byte `at` of the file is.
    #[must_use]
    pub fn at(&self, at: usize) -> bool {
        self.all || self.tests.iter().any(|range| range.contains(&at))
    }
}

/// Where the item that starts at `start` of `text` ends: past its
/// block's closing brace, or its `;`, whichever comes first outside
/// brackets; strings, characters and comments are passed over.
fn item_end(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let mut index = start;
    // Past the attribute itself.
    if text[start..].starts_with("#[") {
        let mut depth = 0i32;
        while index < bytes.len() {
            match bytes[index] {
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        index += 1;
                        break;
                    }
                }
                _ => {}
            }
            index += 1;
        }
    }
    let mut depth = 0i32;
    while index < bytes.len() {
        match bytes[index] {
            b'/' if bytes.get(index + 1) == Some(&b'/') => {
                index = text[index..]
                    .find('\n')
                    .map_or(bytes.len(), |end| index + end);
                continue;
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                index = text[index + 2..]
                    .find("*/")
                    .map_or(bytes.len(), |end| index + end + 4);
                continue;
            }
            b'"' => {
                index += 1;
                while index < bytes.len() && bytes[index] != b'"' {
                    index += if bytes[index] == b'\\' { 2 } else { 1 };
                }
            }
            // A character, not a lifetime: `'{'`, `'\''`.
            b'\'' if bytes.get(index + 2) == Some(&b'\'') => index += 2,
            b'\'' if bytes.get(index + 1) == Some(&b'\\') => {
                index += 2;
                while index < bytes.len() && bytes[index] != b'\'' {
                    index += 1;
                }
            }
            b'{' | b'(' | b'[' => depth += 1,
            b'}' | b')' | b']' => {
                depth -= 1;
                if depth == 0 && bytes[index] == b'}' {
                    return index + 1;
                }
            }
            b';' if depth == 0 => return index + 1,
            _ => {}
        }
        index += 1;
    }
    bytes.len()
}

#[cfg(test)]
mod item_tests {
    use super::*;

    #[test]
    fn what_a_rust_file_writes_for_its_tests_is_found_whole() {
        let text = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn b() { let c = '}'; let s = \"}\"; }\n}\nfn d() {}\n#[cfg(test)]\nuse std::fs;\nfn e() {}\n";
        let found = Left::of(None).tests_in("src/lib.rs", text);
        let said: Vec<&str> = found.iter().map(|range| &text[range.clone()]).collect();
        assert_eq!(
            said,
            [
                "#[cfg(test)]\nmod tests {\n    fn b() { let c = '}'; let s = \"}\"; }\n}",
                "#[cfg(test)]\nuse std::fs;",
            ]
        );
        assert!(Left::default().tests_in("src/lib.rs", text).is_empty());
        assert!(Left::of(None).tests_in("src/lib.py", text).is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(text: &str) -> Left {
        let project = Project::parse(text).unwrap();
        Left::of(Some(&project))
    }

    #[test]
    fn a_folder_leaves_out_what_it_says_and_directories_kept_for_others() {
        let left = left("ignore = [\"thirdparty/**\", \"lib/generated\"]\n");
        assert!(left.out("thirdparty/six.py"));
        assert!(left.out("lib/generated/api.py"));
        assert!(!left.out("lib/app.py"));
        // The usual names, at any depth, with nothing said.
        assert!(left.out("web/node_modules/left-pad/index.js"));
        assert!(left.out("vendor/github.com/acme/kit/kit.go"));
        assert!(left.out("src/third_party/zlib/inflate.c"));
        // A file of such a name is a file.
        assert!(!left.out("app/vendor.py"));
        assert!(!left.out("vendor"));
    }

    #[test]
    fn a_directory_the_folder_says_is_its_own_stays_whatever_it_is_called() {
        let left = left("ignore = [\"!app/vendor/**\", \"app/vendor/old/**\"]\n");
        assert!(!left.out("app/vendor/models.py"));
        // Its own first: nothing under it is left out after.
        assert!(!left.out("app/vendor/old/models.py"));
        assert!(left.out("vendor/six.py"));
    }

    #[test]
    fn an_entry_that_names_nothing_is_refused() {
        for text in ["ignore = [\"\"]\n", "ignore = [\" ! \"]\n"] {
            let Err(why) = Project::parse(text) else {
                panic!("{text} is read");
            };
            assert!(why.contains("ignore"), "{why}");
        }
        assert!(Project::parse("ignore = \"vendor\"\n").is_err());
    }

    #[test]
    fn with_no_rules_the_usual_directories_are_left_out_and_by_default_nothing_is() {
        assert!(Left::of(None).out("node_modules/a/index.js"));
        assert!(!Left::of(None).out("src/a.js"));
        assert!(!Left::default().out("node_modules/a/index.js"));
        assert!(!Left::default().any());
    }
}
