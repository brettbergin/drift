//! Constants as evidence: the numbers and strings of algorithms and
//! wire protocols that a package's own code writes (docs/flow.md,
//! "Constants as evidence"; `packs/constants.toml`).
//!
//! A library written in the language itself reaches no door that says
//! what it does: a digest is arithmetic, and a database driver opens a
//! socket like any other. What it cannot help writing is its
//! algorithm's or its protocol's constants: SHA-256's 64 round
//! constants, Blowfish's P-array, Postgres's startup codes, MySQL's
//! auth plugin names. These are never names of libraries, and the same
//! in every language.
//!
//! A [`Set`] is one such thing: its values (integers in any base,
//! strings, or a table of numbers found as a run in one array), how
//! many of them must be written for it to count (`at_least`), so that
//! one common number never does, and the capability it is evidence of.
//! A file's literals, as its grammar gives them, are matched as the
//! file is read ([`Constants::matched`], kept with the file's scan),
//! and a package's files together say which sets it writes
//! ([`Constants::evidence`]).
//!
//! What it comes to is evidence for a suggestion (`crate::unclaimed`)
//! and nothing more: it never makes a call carry a capability, and
//! never blocks.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::ops::Range;

use drift_syntax::Packs;
use serde::{Deserialize, Serialize};

use crate::catalog::said;

/// The file of the shipped sets, in the folder the packs are in.
pub const CONSTANTS_FILE: &str = "constants.toml";

/// The shortest run of a table that is kept of a file: shorter ones
/// are every array of small numbers.
const LEAST_RUN: u32 = 4;

/// The longest gap between two numbers of one run, in bytes: a comma
/// and the blanks around it, a line's end and its indent.
const MOST_GAP: usize = 64;

/// Values of another kind that must be written in the same package too
/// (a set's `with`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    /// Its integers.
    pub integers: Vec<u64>,
    /// Its strings.
    pub strings: Vec<String>,
    /// How many of them must be written.
    pub at_least: usize,
}

impl Group {
    fn len(&self) -> usize {
        self.integers.len() + self.strings.len()
    }
}

/// One thing a package's code may write the constants of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Set {
    /// What it is called, as evidence says it: "SHA-256 round
    /// constants".
    pub name: String,
    /// The capability it is evidence of, by its name: `hashing`.
    pub capability: String,
    /// Its integers.
    pub integers: Vec<u64>,
    /// Its strings: the text inside the quotes.
    pub strings: Vec<String>,
    /// Its table: numbers found as a run, in this order, in one array
    /// literal. A set is a table or values, not both.
    pub table: Vec<u64>,
    /// Whether each of its integers, 64 bits wide, is found too where
    /// its two 32-bit halves are both written in one file.
    pub halves: bool,
    /// How many of its values must be written; of a table, how long a
    /// run.
    pub at_least: usize,
    /// Values of another kind that must be written too.
    pub with: Option<Group>,
}

impl Set {
    /// How many values of its own it has (a table's length).
    fn own(&self) -> usize {
        if self.table.is_empty() {
            self.integers.len() + self.strings.len()
        } else {
            self.table.len()
        }
    }
}

/// What a package's files write of one set: evidence that it may do
/// the set's capability.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    /// The set, by its name.
    pub set: String,
    /// The capability it is evidence of.
    pub capability: String,
    /// How many of its values are written (of a table, the longest
    /// run), with those of its `with`.
    pub found: usize,
    /// How many must be.
    pub needed: usize,
    /// How many it has.
    pub of: usize,
    /// One file that writes them, as the package's files are named
    /// where they are read.
    pub file: String,
    /// The line the first of them is on there, from 0.
    pub line: u32,
    /// All of it in words: "contains 64 of 64 SHA-256 round constants
    /// (tinysha/index.js:4)".
    pub said: String,
}

/// What a file writes of a set's: one of its values, by its number
/// among them (its own integers, its own strings, its `with`'s
/// integers, its `with`'s strings), or of a table the longest run in
/// the file; and the line it is on, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Hit {
    /// Which set.
    pub set: u16,
    /// Which value; of a table, how long the run is.
    pub value: u32,
    /// The line, from 0.
    pub line: u32,
}

/// A literal of a file, as its grammar gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Literal {
    /// Whether it is an integer; if not, a string.
    pub integer: bool,
    /// All of it, as bytes of the file.
    pub bytes: Range<usize>,
    /// Its line, from 0.
    pub line: u32,
}

/// Every set, read, and made ready to match a file's literals.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Constants {
    sets: Vec<Set>,
    /// Each integer of a set's: which set, and which of its values.
    integers: HashMap<u64, Vec<(u16, u32)>>,
    /// The 32-bit halves of the integers of a set that says `halves`:
    /// which set, which value, and whether it is the high half.
    halves: HashMap<u64, Vec<(u16, u32, bool)>>,
    /// Each string of a set's: which set, and which of its values.
    strings: HashMap<String, Vec<(u16, u32)>>,
    /// The sets that are tables, each with where each number is in it.
    tables: Vec<(u16, HashMap<u64, Vec<u32>>)>,
    /// The longest string of any set, in bytes.
    longest: usize,
    /// All of them as a number, the same in every run: what is kept of
    /// a file's scan is known by it too.
    digest: String,
}

impl std::fmt::Debug for Constants {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Constants({} sets, {})", self.sets.len(), self.digest)
    }
}

/// A value as `constants.toml` writes it: an integer, or a string that
/// is one in any base (for one too wide for TOML's integers).
#[derive(Deserialize)]
#[serde(untagged)]
enum Written {
    Number(i64),
    Text(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupFile {
    #[serde(default)]
    integers: Vec<Written>,
    #[serde(default)]
    strings: Vec<String>,
    at_least: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetFile {
    name: String,
    capability: String,
    #[serde(default)]
    integers: Vec<Written>,
    #[serde(default)]
    strings: Vec<String>,
    #[serde(default)]
    table: Vec<Written>,
    #[serde(default)]
    halves: bool,
    at_least: usize,
    with: Option<GroupFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConstantsFile {
    #[serde(default, rename = "set")]
    sets: Vec<SetFile>,
}

/// The integers `written`, or what is wrong with one.
fn integers(name: &str, written: Vec<Written>) -> Result<Vec<u64>, String> {
    written
        .into_iter()
        .map(|one| match one {
            Written::Number(number) => u64::try_from(number).map_err(|_| {
                format!("the set \"{name}\" has {number}, which is below 0: write it as it is in 64 bits")
            }),
            Written::Text(text) => integer_of(&text).ok_or_else(|| {
                format!("the set \"{name}\" has \"{text}\", which is not an integer")
            }),
        })
        .collect()
}

/// The strings `written`, each with what is at either end of it left
/// off, or what is wrong with one.
fn strings(name: &str, written: Vec<String>) -> Result<Vec<String>, String> {
    written
        .into_iter()
        .map(|text| {
            let trimmed = text.trim().to_string();
            if trimmed.is_empty() {
                Err(format!("the set \"{name}\" has an empty string"))
            } else {
                Ok(trimmed)
            }
        })
        .collect()
}

/// The set `file` writes, or what is wrong with it.
fn checked(file: SetFile) -> Result<Set, String> {
    let name = file.name.trim().to_string();
    if name.is_empty() {
        return Err("a set has no name".to_string());
    }
    if file.capability.trim().is_empty() {
        return Err(format!("the set \"{name}\" names no capability"));
    }
    let set = Set {
        integers: integers(&name, file.integers)?,
        strings: strings(&name, file.strings)?,
        table: integers(&name, file.table)?,
        halves: file.halves,
        at_least: file.at_least,
        with: match file.with {
            Some(group) => Some(Group {
                integers: integers(&name, group.integers)?,
                strings: strings(&name, group.strings)?,
                at_least: group.at_least,
            }),
            None => None,
        },
        capability: file.capability.trim().to_string(),
        name,
    };
    let name = &set.name;
    if !set.table.is_empty()
        && (!set.integers.is_empty() || !set.strings.is_empty() || set.with.is_some())
    {
        return Err(format!(
            "the set \"{name}\" has a table and values beside it: a set is one or the other"
        ));
    }
    if set.halves && set.integers.is_empty() {
        return Err(format!(
            "the set \"{name}\" says halves and has no integers to halve"
        ));
    }
    let own = set.own();
    if own == 0 {
        return Err(format!(
            "the set \"{name}\" has no values: it would find nothing"
        ));
    }
    if set.at_least == 0 || set.at_least > own {
        return Err(format!(
            "the set \"{name}\" needs {} of its {own} values: it would find {}",
            set.at_least,
            if set.at_least == 0 {
                "everything"
            } else {
                "nothing"
            }
        ));
    }
    if let Some(with) = &set.with
        && (with.len() == 0 || with.at_least == 0 || with.at_least > with.len())
    {
        return Err(format!(
            "the set \"{name}\" needs {} of the {} values of its with: it would find {}",
            with.at_least,
            with.len(),
            if with.at_least == 0 {
                "everything"
            } else {
                "nothing"
            }
        ));
    }
    Ok(set)
}

impl Constants {
    /// Reads a `constants.toml`, and says what was wrong with it: a set
    /// that is wrong is left out and said; a file that cannot be read
    /// at all is no sets.
    #[must_use]
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let file: ConstantsFile = match toml::from_str(text) {
            Ok(file) => file,
            Err(wrong) => return (Self::default(), vec![said(&wrong, text)]),
        };
        let mut sets: Vec<Set> = Vec::new();
        let mut problems = Vec::new();
        for one in file.sets {
            match checked(one) {
                Ok(set) if sets.iter().any(|had| had.name == set.name) => problems.push(format!(
                    "there are two sets called \"{}\": the first is kept",
                    set.name
                )),
                Ok(set) => sets.push(set),
                Err(why) => problems.push(why),
            }
        }
        (Self::of(sets), problems)
    }

    /// Reads the `constants.toml` in the folder `packs` are in, and says
    /// what was wrong with it. No file is no sets and nothing wrong.
    #[must_use]
    pub fn load(packs: &Packs) -> (Self, Vec<String>) {
        let Some(folder) = packs.all().iter().find_map(|pack| pack.root.parent()) else {
            return (Self::default(), Vec::new());
        };
        let Ok(text) = fs::read_to_string(folder.join(CONSTANTS_FILE)) else {
            return (Self::default(), Vec::new());
        };
        let (read, problems) = Self::parse(&text);
        let problems = problems
            .into_iter()
            .map(|why| format!("{CONSTANTS_FILE}: {}", why.trim()))
            .collect();
        (read, problems)
    }

    /// `sets`, made ready to match.
    fn of(sets: Vec<Set>) -> Self {
        let mut made = Self {
            digest: {
                let (high, low) = crate::lasting::stable(&format!("{sets:?}"));
                format!("{high:016x}{low:016x}")
            },
            ..Self::default()
        };
        for (at, set) in sets.iter().enumerate() {
            let at = at as u16;
            if !set.table.is_empty() {
                let mut places: HashMap<u64, Vec<u32>> = HashMap::new();
                for (place, value) in set.table.iter().enumerate() {
                    places.entry(*value).or_default().push(place as u32);
                }
                made.tables.push((at, places));
                continue;
            }
            let none = Group::default();
            let with = set.with.as_ref().unwrap_or(&none);
            let mut value: u32 = 0;
            for (integers, strings, halves) in [
                (&set.integers, &set.strings, set.halves),
                (&with.integers, &with.strings, false),
            ] {
                for integer in integers {
                    made.integers.entry(*integer).or_default().push((at, value));
                    if halves && *integer > u64::from(u32::MAX) {
                        made.halves
                            .entry(*integer >> 32)
                            .or_default()
                            .push((at, value, true));
                        made.halves
                            .entry(*integer & 0xffff_ffff)
                            .or_default()
                            .push((at, value, false));
                    }
                    value += 1;
                }
                for string in strings {
                    made.longest = made.longest.max(string.len());
                    made.strings
                        .entry(string.clone())
                        .or_default()
                        .push((at, value));
                    value += 1;
                }
            }
        }
        made.sets = sets;
        made
    }

    /// The names of the sets, in order.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        self.sets.iter().map(|set| set.name.as_str()).collect()
    }

    /// The sets, in order.
    #[must_use]
    pub fn sets(&self) -> &[Set] {
        &self.sets
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sets.is_empty()
    }

    /// All of them as a number, the same in every run.
    #[must_use]
    pub fn digest(&self) -> &str {
        &self.digest
    }

    /// What `literals`, a file's in the order of its text (`text`),
    /// write of the sets: each value once, at the first line it is on,
    /// and of each table the longest run.
    ///
    /// An integer is read in any base its language writes (`0x`, `0o`,
    /// `0b`, a leading `0` for octal), with `_` between its digits and
    /// a type after it (`u32`, `n`) left out; one with a `-` before it
    /// is its two's complement in 32 and in 64 bits too. A string is
    /// the text inside its quotes (`b"..."`, `r#"..."#`, `'''...'''`,
    /// `:symbol`), with blanks and a NUL at its end left off; one that
    /// is an integer (`'0x428a2f98d728ae22'`) is that integer too.
    /// Numbers are a run of a table where nothing but commas and blanks
    /// is between them.
    #[must_use]
    pub fn matched(&self, literals: &[Literal], text: &str) -> Vec<Hit> {
        if self.sets.is_empty() {
            return Vec::new();
        }
        let mut hits: BTreeMap<(u16, u32), u32> = BTreeMap::new();
        // Of each 64-bit value, whether its high and low halves are
        // written, and where the first was.
        let mut halved: HashMap<(u16, u32), (bool, bool, u32)> = HashMap::new();
        let mut best: BTreeMap<u16, (u32, u32)> = BTreeMap::new();
        let mut run: Vec<(u64, u32)> = Vec::new();
        let mut run_end: usize = 0;
        let mut found = |value: u64, line: u32, hits: &mut BTreeMap<(u16, u32), u32>| {
            if let Some(of) = self.integers.get(&value) {
                for (set, at) in of {
                    hits.entry((*set, *at)).or_insert(line);
                }
            }
            if let Some(of) = self.halves.get(&value) {
                for (set, at, high) in of {
                    let half = halved.entry((*set, *at)).or_insert((false, false, line));
                    if *high {
                        half.0 = true;
                    } else {
                        half.1 = true;
                    }
                }
            }
        };
        for literal in literals {
            let Some(written) = text.get(literal.bytes.clone()) else {
                continue;
            };
            if !literal.integer {
                self.flush(&run, &mut best);
                run.clear();
                if written.len() > self.longest + 16 && written.len() > 40 {
                    continue;
                }
                let inner = inner(written);
                if let Some(of) = self.strings.get(inner) {
                    for (set, at) in of {
                        hits.entry((*set, *at)).or_insert(literal.line);
                    }
                }
                if inner.len() <= 20
                    && inner.starts_with("0x")
                    && let Some(value) = integer_of(inner)
                {
                    found(value, literal.line, &mut hits);
                }
                continue;
            }
            let Some(value) = integer_of(written) else {
                self.flush(&run, &mut best);
                run.clear();
                continue;
            };
            found(value, literal.line, &mut hits);
            if minus_before(text, literal.bytes.start) {
                if value > 0 && value <= 1 << 31 {
                    found((1u64 << 32) - value, literal.line, &mut hits);
                }
                if value > 0 && value <= 1 << 63 {
                    found(value.wrapping_neg(), literal.line, &mut hits);
                }
            }
            if !self.tables.is_empty() {
                let next = !run.is_empty()
                    && literal.bytes.start >= run_end
                    && literal.bytes.start - run_end <= MOST_GAP
                    && text.get(run_end..literal.bytes.start).is_some_and(|gap| {
                        gap.bytes()
                            .all(|byte| byte == b',' || byte.is_ascii_whitespace())
                    });
                if !next {
                    self.flush(&run, &mut best);
                    run.clear();
                }
                run.push((value, literal.line));
                run_end = literal.bytes.end;
            }
        }
        self.flush(&run, &mut best);
        for ((set, at), (high, low, line)) in halved {
            if high && low {
                hits.entry((set, at)).or_insert(line);
            }
        }
        let mut all: Vec<Hit> = hits
            .into_iter()
            .map(|((set, value), line)| Hit { set, value, line })
            .collect();
        all.extend(
            best.into_iter()
                .map(|(set, (value, line))| Hit { set, value, line }),
        );
        all.sort();
        all
    }

    /// Keeps in `best` the longest run of each table that `run`, numbers
    /// written one after another, has.
    fn flush(&self, run: &[(u64, u32)], best: &mut BTreeMap<u16, (u32, u32)>) {
        if run.len() < LEAST_RUN as usize {
            return;
        }
        for (set, places) in &self.tables {
            let table = &self.sets[*set as usize].table;
            let mut longest: (u32, u32) = (0, 0);
            for (index, (value, line)) in run.iter().enumerate() {
                let Some(places) = places.get(value) else {
                    continue;
                };
                for &place in places {
                    let place = place as usize;
                    // Only from where a run starts.
                    if index > 0 && place > 0 && table[place - 1] == run[index - 1].0 {
                        continue;
                    }
                    let mut length = 0;
                    while index + length < run.len()
                        && place + length < table.len()
                        && table[place + length] == run[index + length].0
                    {
                        length += 1;
                    }
                    if length as u32 > longest.0 {
                        longest = (length as u32, *line);
                    }
                }
            }
            if longest.0 >= LEAST_RUN {
                let had = best.entry(*set).or_insert(longest);
                if longest.0 > had.0 {
                    *had = longest;
                }
            }
        }
    }

    /// What the files of one package, each its name and what it writes
    /// ([`Constants::matched`]), write of each set enough for it to
    /// count, in the order of the sets: of each, how many of its values
    /// (each once, from whichever file), and the file that writes the
    /// most of them, at the first of their lines.
    #[must_use]
    pub fn evidence<'a>(
        &self,
        files: impl IntoIterator<Item = (&'a str, &'a [Hit])>,
    ) -> Vec<Evidence> {
        let mut by_set: BTreeMap<u16, Vec<(&str, Hit)>> = BTreeMap::new();
        for (file, hits) in files {
            for hit in hits {
                if (hit.set as usize) < self.sets.len() {
                    by_set.entry(hit.set).or_default().push((file, *hit));
                }
            }
        }
        let mut found = Vec::new();
        for (at, hits) in by_set {
            let set = &self.sets[at as usize];
            let (count, needed, of, place) = if set.table.is_empty() {
                let own = set.own() as u32;
                let values: BTreeSet<u32> = hits.iter().map(|(_, hit)| hit.value).collect();
                let mine = values.iter().filter(|value| **value < own).count();
                let theirs = values.len() - mine;
                if mine < set.at_least {
                    continue;
                }
                let (with_needed, with_of) = match &set.with {
                    Some(with) if theirs < with.at_least => continue,
                    Some(with) => (with.at_least, with.len()),
                    None => (0, 0),
                };
                // The file that writes the most of them, the first by
                // name of those that write as many.
                let mut per_file: BTreeMap<&str, (BTreeSet<u32>, u32)> = BTreeMap::new();
                for (file, hit) in &hits {
                    let entry = per_file.entry(*file).or_insert((BTreeSet::new(), hit.line));
                    entry.0.insert(hit.value);
                    entry.1 = entry.1.min(hit.line);
                }
                let place = per_file
                    .iter()
                    .max_by(|a, b| a.1.0.len().cmp(&b.1.0.len()).then(b.0.cmp(a.0)))
                    .map(|(file, (_, line))| ((*file).to_string(), *line));
                (
                    values.len(),
                    set.at_least + with_needed,
                    set.own() + with_of,
                    place,
                )
            } else {
                let longest = hits
                    .iter()
                    .max_by(|a, b| a.1.value.cmp(&b.1.value).then(b.0.cmp(a.0)));
                let Some((file, hit)) = longest else {
                    continue;
                };
                if (hit.value as usize) < set.at_least {
                    continue;
                }
                (
                    hit.value as usize,
                    set.at_least,
                    set.table.len(),
                    Some(((*file).to_string(), hit.line)),
                )
            };
            let Some((file, line)) = place else {
                continue;
            };
            let said = format!(
                "contains {count} of {of} {}{} ({file}:{})",
                set.name,
                if set.table.is_empty() {
                    ""
                } else {
                    " in a row"
                },
                line + 1
            );
            found.push(Evidence {
                set: set.name.clone(),
                capability: set.capability.clone(),
                found: count,
                needed,
                of,
                file,
                line,
                said,
            });
        }
        found
    }
}

/// Whether the text before `at`, past blanks, ends in a minus that is
/// not one of two (`--`).
fn minus_before(text: &str, at: usize) -> bool {
    let before = text.get(..at).unwrap_or_default().trim_end();
    before.ends_with('-') && !before.ends_with("--")
}

/// The integer `written` is, in any base its language writes it: `0x`,
/// `0o`, `0b`, or a leading `0` for octal; with `_` between digits, and
/// a type after it (`u32`, `i64`, `usize`, `n`, `L`) left out. None for
/// what is no integer (a float, a number too wide).
#[must_use]
pub fn integer_of(written: &str) -> Option<u64> {
    let mut text: String = written
        .trim()
        .chars()
        .filter(|c| *c != '_' && *c != '\'')
        .collect();
    let hex = text.len() > 2 && (text.starts_with("0x") || text.starts_with("0X"));
    // A type written after it.
    for suffix in [
        "usize", "isize", "u128", "i128", "u64", "i64", "u32", "i32", "u16", "i16", "u8", "i8",
    ] {
        if text.len() > suffix.len() && text.ends_with(suffix) {
            text.truncate(text.len() - suffix.len());
            break;
        }
    }
    // `n` of a BigInt, `L` and `U` of C's; none is a hex digit.
    while text.ends_with(['n', 'L', 'l', 'U', 'u']) && text.len() > 1 {
        text.pop();
    }
    let (digits, radix) = if hex {
        (&text[2..], 16)
    } else if let Some(rest) = text.strip_prefix("0o").or_else(|| text.strip_prefix("0O")) {
        (rest, 8)
    } else if let Some(rest) = text.strip_prefix("0b").or_else(|| text.strip_prefix("0B")) {
        (rest, 2)
    } else if text.len() > 1
        && text.starts_with('0')
        && text.bytes().all(|b| (b'0'..=b'7').contains(&b))
    {
        (&text[1..], 8)
    } else {
        (text.as_str(), 10)
    };
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    u64::from_str_radix(digits, radix).ok()
}

/// The text inside the quotes of a string as written, with blanks and
/// a NUL (`\0`, `\x00`, `\u0000`) at its ends left off: `b"abc"`,
/// `r#"abc"#`, `'''abc'''`, `` `abc` ``, `%q(abc)`, `:abc` and
/// `:"abc"` are each `abc`.
#[must_use]
pub fn inner(written: &str) -> &str {
    let mut text = written.trim();
    if let Some(symbol) = text.strip_prefix(':') {
        text = symbol;
    } else {
        // A prefix before the opening quote: `b`, `rb`, `r#`, `%q`.
        let open = text.find(['"', '\'', '`', '(', '[', '{', '<', '|']);
        if let Some(open) = open
            && open <= 3
            && text[..open]
                .chars()
                .all(|c| c.is_ascii_alphabetic() || c == '#' || c == '%')
        {
            text = &text[open..];
        }
        text = text.trim_end_matches('#');
    }
    let Some(first) = text.chars().next() else {
        return text;
    };
    let close = match first {
        '"' | '\'' | '`' | '|' => first,
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '<' => '>',
        _ => return trim_nul(text),
    };
    let triple: String = std::iter::repeat_n(first, 3).collect();
    let body = if first == close
        && text.len() >= 6
        && text.starts_with(&triple)
        && text.ends_with(&triple)
    {
        &text[3..text.len() - 3]
    } else if text.len() >= 2 && text.ends_with(close) {
        &text[first.len_utf8()..text.len() - close.len_utf8()]
    } else {
        &text[first.len_utf8()..]
    };
    trim_nul(body)
}

/// `text` with blanks, and a NUL written at either end, left off.
fn trim_nul(text: &str) -> &str {
    let mut text = text.trim();
    loop {
        let before = text;
        for nul in ["\\0", "\\x00", "\\u0000", "\\000"] {
            text = text.strip_suffix(nul).unwrap_or(text);
            text = text.strip_prefix(nul).unwrap_or(text);
        }
        text = text.trim();
        if text == before {
            return text;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_integer_is_read_in_any_base_with_its_type_and_separators_left_out() {
        assert_eq!(integer_of("0x428a2f98"), Some(0x428a_2f98));
        assert_eq!(integer_of("0X428A2F98"), Some(0x428a_2f98));
        assert_eq!(integer_of("1116352408"), Some(0x428a_2f98));
        assert_eq!(integer_of("0x6170_7865"), Some(0x6170_7865));
        assert_eq!(integer_of("80_877_103"), Some(80_877_103));
        assert_eq!(integer_of("0x428a2f98u32"), Some(0x428a_2f98));
        assert_eq!(integer_of("80877103_i32"), Some(80_877_103));
        assert_eq!(
            integer_of("0x428a2f98d728ae22n"),
            Some(0x428a_2f98_d728_ae22)
        );
        assert_eq!(integer_of("0o17"), Some(15));
        assert_eq!(integer_of("017"), Some(15));
        assert_eq!(integer_of("0b101"), Some(5));
        assert_eq!(integer_of("0"), Some(0));
        assert_eq!(integer_of("1.5"), None);
        assert_eq!(integer_of("1e10"), None);
        assert_eq!(integer_of("0x"), None);
        assert_eq!(integer_of("0xfffffffffffffffff"), None);
        // A hex number's last digits are no type.
        assert_eq!(integer_of("0xc66363a5"), Some(0xc663_63a5));
        assert_eq!(integer_of("0xdeadbeef"), Some(0xdead_beef));
    }

    #[test]
    fn a_strings_text_is_inside_its_quotes() {
        assert_eq!(inner("\"expand 32-byte k\""), "expand 32-byte k");
        assert_eq!(inner("'abc'"), "abc");
        assert_eq!(inner("b\"abc\""), "abc");
        assert_eq!(inner("rb'abc'"), "abc");
        assert_eq!(inner("r#\"abc\"#"), "abc");
        assert_eq!(inner("'''abc'''"), "abc");
        assert_eq!(inner("`abc`"), "abc");
        assert_eq!(inner("%q(abc)"), "abc");
        assert_eq!(inner(":mysql_native_password"), "mysql_native_password");
        assert_eq!(inner(":\"abc\""), "abc");
        assert_eq!(inner("b\"SQLite format 3\\x00\""), "SQLite format 3");
        assert_eq!(inner("\"MOVED \""), "MOVED");
    }

    fn literals(text: &str) -> Vec<Literal> {
        // Every number and every quoted string, as a grammar would give
        // them, for these tests.
        let mut found = Vec::new();
        let bytes = text.as_bytes();
        let mut at = 0;
        while at < bytes.len() {
            let line = text[..at].matches('\n').count() as u32;
            if bytes[at] == b'"' {
                let end = text[at + 1..]
                    .find('"')
                    .map_or(bytes.len(), |end| at + end + 2);
                found.push(Literal {
                    integer: false,
                    bytes: at..end,
                    line,
                });
                at = end;
            } else if bytes[at].is_ascii_digit() {
                let end = text[at..]
                    .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .map_or(bytes.len(), |end| at + end);
                found.push(Literal {
                    integer: true,
                    bytes: at..end,
                    line,
                });
                at = end;
            } else {
                at += 1;
            }
        }
        found
    }

    const SETS: &str = r#"
[[set]]
name = "words"
capability = "encryption"
integers = [0x61707865, 0x3320646e, 0x79622d32, 0x6b206574]
at_least = 3

[[set]]
name = "wide"
capability = "hashing"
integers = ["0x428a2f98d728ae22", "0x7137449123ef65cd"]
halves = true
at_least = 2

[[set]]
name = "table"
capability = "encryption"
table = [0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5]
at_least = 6

[[set]]
name = "together"
capability = "database"
strings = ["mysql_native_password"]
at_least = 1
with = { integers = [0x200, 0x8000, 0x80000], at_least = 2 }

[[set]]
name = "signed"
capability = "hashing"
integers = [0xd76aa478, 0xe8c7b756]
at_least = 2
"#;

    fn hits(text: &str) -> Vec<Evidence> {
        let (sets, problems) = Constants::parse(SETS);
        assert!(problems.is_empty(), "{problems:?}");
        let matched = sets.matched(&literals(text), text);
        sets.evidence([("f.js", matched.as_slice())])
    }

    fn said(text: &str) -> Vec<String> {
        hits(text)
            .into_iter()
            .map(|evidence| evidence.said)
            .collect()
    }

    #[test]
    fn values_count_once_each_and_only_as_many_as_a_set_needs() {
        assert_eq!(
            said("a = [0x61707865, 0x3320646e,\n 2036477234]"),
            ["contains 3 of 4 words (f.js:1)"]
        );
        assert!(said("a = 0x61707865; b = 0x61707865; c = 0x3320646e").is_empty());
    }

    #[test]
    fn wide_values_are_found_whole_as_a_string_or_by_both_halves() {
        assert_eq!(
            said("[0x428a2f98d728ae22, 0x7137449123ef65cd]"),
            ["contains 2 of 2 wide (f.js:1)"]
        );
        assert_eq!(
            said("[\"0x428a2f98d728ae22\", \"0x7137449123ef65cd\"]"),
            ["contains 2 of 2 wide (f.js:1)"]
        );
        assert_eq!(
            said("x(0x428a2f98, 0xd728ae22);\nx(0x71374491, 0x23ef65cd)"),
            ["contains 2 of 2 wide (f.js:1)"]
        );
        // The high halves alone are another algorithm's.
        assert!(said("[0x428a2f98, 0x71374491]").is_empty());
    }

    #[test]
    fn a_table_is_a_run_of_its_numbers_in_one_array() {
        assert_eq!(
            said("s = [0x63, 0x7c, 0x77, 0x7b,\n  0xf2, 0x6b, 0x6f]"),
            ["contains 7 of 8 table in a row (f.js:1)"]
        );
        // The same numbers, out of order or apart, are no run.
        assert!(said("s = [0x63, 0x7c, 0x77]; t = [0x7b, 0xf2, 0x6b, 0x6f]").is_empty());
        assert!(said("s = [0x7c, 0x63, 0x77, 0x7b, 0xf2, 0x6b, 0x6f]").is_empty());
    }

    #[test]
    fn a_with_is_needed_beside_a_sets_own_values() {
        assert_eq!(
            said("p = \"mysql_native_password\"; f = [0x200, 0x80000]"),
            ["contains 3 of 4 together (f.js:1)"]
        );
        assert!(said("p = \"mysql_native_password\"; f = [0x200]").is_empty());
        assert!(said("f = [0x200, 0x8000, 0x80000]").is_empty());
    }

    #[test]
    fn a_negative_number_is_its_twos_complement() {
        assert_eq!(
            said("f(-680876936, -389564586)"),
            ["contains 2 of 2 signed (f.js:1)"]
        );
        assert!(said("f(680876936, 389564586)").is_empty());
    }

    #[test]
    fn the_file_that_writes_the_most_is_where_the_evidence_is() {
        let (sets, _) = Constants::parse(SETS);
        let one = "[0x61707865]";
        let two = "\n\n[0x3320646e, 0x79622d32, 0x6b206574]";
        let first = sets.matched(&literals(one), one);
        let second = sets.matched(&literals(two), two);
        let found = sets.evidence([("a.js", first.as_slice()), ("b.js", second.as_slice())]);
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].found, found[0].file.as_str(), found[0].line),
            (4, "b.js", 2)
        );
    }
}
