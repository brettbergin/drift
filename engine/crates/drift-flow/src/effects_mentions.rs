//! Mentions of a door: where a door of the runtime's table is named
//! and not called, so that a call of it somewhere else would be lost.
//!
//! A call counts as a door's only where the file's imports say what
//! is called (`crate::effects`). Anything a door's value flows
//! through on the way to the call loses it: `K =
//! http.client.HTTPSConnection` and then `K(host)`; the module put in
//! another name, on `self`, in a dict, or handed to a call; a name
//! looked up by a string; a module taken in by a call. So the places
//! a door can be lost through are found too, each a [`Mention`]. They
//! are kept apart from a file's effect sites: no summary, no package
//! and no lock is made of them, and only a requirement over a
//! capability and the census read them (`crate::held`, `crate::ways`).
//!
//! **What is a lookup, and so may block** (`sure`): the name is
//! worked out by the file's imports to an entry of the table, as a
//! call's is.
//!
//! - [`MentionKind::Door`]: a door named as a value: put in a name,
//!   an attribute, a dict or a list, handed to a call, handed back;
//!   or looked up by a string written out (`getattr(http.client,
//!   "HTTPSConnection")`, `https["get"]`, `Net::HTTP.send(:get, u)`).
//! - [`MentionKind::Holder`]: the module that holds doors, itself a
//!   value: `c = h`, `self.h = https`, `make(http.client)`. A module
//!   is no type, so handing it on has no reading but that its doors
//!   go with it.
//! - [`MentionKind::Made`]: a type whose methods are doors
//!   ([`super::Door::typed`]), made: Go's `&http.Client{}`,
//!   `new(http.Client)`, `var c http.Client`.
//! - [`MentionKind::Imported`]: a door imported by name and used
//!   nowhere in the file: it is there for whoever imports it from
//!   this file.
//! - [`MentionKind::Loaded`]: a module that holds doors taken in by a
//!   call that names it with strings written out
//!   (`importlib.import_module("http.client")`, `await
//!   import("node:https")`, `require("node:" + "https")`).
//!
//! **What is no lookup, and is only said** (`sure` false):
//!
//! - [`MentionKind::Hidden`]: text run as code (`exec`, `eval`), and
//!   a module taken in by a name worked out as the program runs. It
//!   has no effect drift can name, so it is said of every capability
//!   that is required.
//! - A holder whose name is looked up by a string worked out as the
//!   program runs (`getattr(http.client, name)`); a class or a value
//!   that holds doors and is no module ([`MentionKind::Member`]:
//!   `http.DefaultClient`, `sys.stdout`), which may be only a type or
//!   a stream handed on; in Ruby, where a module is a class too, a
//!   constant handed to a call (`is_a?` and `rescue` aside); one of
//!   the language's own names (`print`, `fetch`), which a file may
//!   use for something of its own; a door whose effect is told by
//!   what a call is handed.
//!
//! **What is no mention.** A call (it is an effect site already). A
//! type only named: an annotation, what `isinstance` is handed, a
//! parameter's or a field's type in Go, `import type` and
//! `TYPE_CHECKING` (a pack's `uses` query says which, as `@typed`):
//! being handed a client someone else made is not a second way to
//! make one, and a door called on it is found as a call. A name only
//! asked about (`if ssl:`, `h is None`, `hasattr`). An import alone,
//! of a module or of a door that the file then calls or uses as a
//! type. A name of a module that is no door (`http.client.responses`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::{
    Door, Doors, EffectHow, Kind, Told, Use, Whose, Written, beside, chain, dotted, handed_apart,
    one_further, spellings, whose, word, written_out,
};
use crate::{Call, Import, Place};

/// What takes a module in by a name it is handed, or runs text as
/// code: names of one module, as a table's `[[load]]` and `[[run]]`
/// write them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loader {
    /// The module, as a file imports it. Empty for the language's own
    /// names (`__import__`, `require`, `eval`).
    pub module: String,
    /// The names in it.
    pub names: Vec<String>,
    /// Whether it runs text as code (`exec`), and takes in no module
    /// by its name.
    pub runs: bool,
    /// Whether what it is handed is a file's path and no module's
    /// name (`runpy.run_path`, Ruby's `require_relative`): it holds
    /// no door of the table, so it is no mention of one, and says
    /// only which file of the folder's is taken in ([`Loaded`]).
    pub path: bool,
    /// Which thing it is handed says what is taken in, from 0.
    pub arg: usize,
}

/// A file or a module taken in by a call the runtime's table says
/// takes one in (`[[load]]`), where what it is handed is strings
/// written out: `importlib.import_module("app.vendor.wire")`,
/// `require("./vendor/wire")`, `runpy.run_path("tools/wire.py")`; or by
/// an import that gives it no name (`from m import *`, `import "./m"`,
/// `export * from "./m"`). What the folder's own code reaches is
/// worked out from these beside its imports (`crate::left_reach`);
/// nothing else reads them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Loaded {
    /// What is handed, as one string.
    pub handed: String,
    /// Whether it is a file's path, and no module's name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub path: bool,
}

/// Where a chain of names is written: what is done with what it
/// names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UseAs {
    /// A value, used some way that is none of the others: handed to a
    /// call, handed back, kept in a list.
    #[default]
    Value,
    /// Put in a name, an attribute or a part of something: `K = ...`.
    Stored,
    /// Called, or what a method is sent to.
    Called,
    /// Only a type: an annotation, what `isinstance` is handed.
    Typed,
    /// Only asked about (`if ssl:`, `h is None`), or what a value is
    /// put in (`ssl = None`).
    Tested,
    /// A type made: `http.Client{}`, `new(http.Client)`.
    Made,
    /// Inside an import: where a name is brought in.
    Import,
    /// A name of it is looked up by something that is no string
    /// written out: `getattr(module, name)`, `module[name]`.
    Looked,
}

impl UseAs {
    /// Whether it is [`UseAs::Value`]: what is not written out.
    #[must_use]
    pub fn is_value(&self) -> bool {
        *self == Self::Value
    }
}

/// What a mention of a door is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MentionKind {
    /// A door named as a value, and not called there.
    Door,
    /// The module that holds doors, handed on as a value.
    Holder,
    /// A class or a value that holds doors and is no module, handed
    /// on. Never sure.
    Member,
    /// A type whose methods are doors, made.
    Made,
    /// A door imported by name and used nowhere in the file.
    Imported,
    /// A module that holds doors taken in by a call that names it.
    Loaded,
    /// Text run as code, or a module taken in by a name worked out as
    /// the program runs: what it reaches cannot be told. Never sure.
    Hidden,
}

impl MentionKind {
    /// What is done with what is named, as a break says it after the
    /// name: `http.client.HTTPSConnection is named here`.
    #[must_use]
    pub fn done(self) -> &'static str {
        match self {
            Self::Door => "is named here",
            Self::Holder | Self::Member => "is handed on here",
            Self::Made => "is made here",
            Self::Imported => "is imported here",
            Self::Loaded => "is taken in here",
            Self::Hidden => "hides what it reaches here",
        }
    }

    /// The kind a report wrote as `word`.
    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        [
            Self::Door,
            Self::Holder,
            Self::Member,
            Self::Made,
            Self::Imported,
            Self::Loaded,
            Self::Hidden,
        ]
        .into_iter()
        .find(|kind| kind.word() == word)
    }

    /// How a report writes it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Door => "door",
            Self::Holder => "holder",
            Self::Member => "member",
            Self::Made => "made",
            Self::Imported => "imported",
            Self::Loaded => "loaded",
            Self::Hidden => "hidden",
        }
    }
}

/// A place in a file where a door is named and not called, or where
/// one may be hidden.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mention {
    /// What kind of mention it is.
    pub kind: MentionKind,
    /// The effects of what is named: a door's one, each effect of the
    /// doors a holder holds. Empty of [`MentionKind::Hidden`].
    pub effects: Vec<String>,
    /// The module, as its table writes it: of the door, or the holder
    /// itself. Of [`MentionKind::Hidden`], the module of what takes in
    /// or runs.
    pub module: String,
    /// The door's name in the module (`HTTPSConnection`), the type's
    /// (`Client`), or what takes in or runs (`import_module`). Empty
    /// of a holder that is a module.
    pub name: String,
    /// The names of the doors it holds, for a holder: a few, to say.
    pub holds: Vec<String>,
    /// What does the loading, of [`MentionKind::Loaded`]:
    /// `importlib.import_module`. Of [`MentionKind::Hidden`], `run`
    /// where text is run as code and `load` where a module is taken
    /// in.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    /// All of it, as bytes of the file.
    pub bytes: Range<usize>,
    /// Where it is.
    pub at: Place,
    /// The line it starts on, to show.
    pub text: String,
    /// Where `text` starts on the line, in UTF-16 units.
    pub indent: u32,
    /// Whether it is a lookup: worked out by the file's imports to an
    /// entry of the table, with nothing left to guess. Only a sure
    /// mention can stop a commit.
    pub sure: bool,
    /// Why it is not sure, where it is not: in words that follow "it
    /// is not sure:".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unsure: String,
}

impl Mention {
    /// What is named, written out from its module:
    /// `http.client.HTTPSConnection`, `http.client`, `exec`.
    #[must_use]
    pub fn door(&self) -> String {
        if self.module.is_empty() {
            self.name.clone()
        } else if self.name.is_empty() {
            self.module.clone()
        } else {
            format!("{}.{}", self.module, self.name)
        }
    }
}

/// What a pack's `uses` query marks beside the chains of names: the
/// places that say what is done with a chain written in them. Each is
/// kept as places that do not overlap, in the order of the file.
#[derive(Clone, Debug, Default)]
pub struct Marked {
    /// What holds names that are no mention: an import (`@skip`).
    pub skipped: Vec<Range<usize>>,
    /// Where a name is only a type (`@typed`).
    pub typed: Vec<Range<usize>>,
    /// Where a name is only asked about (`@tested`).
    pub tested: Vec<Range<usize>>,
    /// Where a type is made (`@made`).
    pub made: Vec<Range<usize>>,
    /// What a call that looks a name up in the first thing it is
    /// handed is handed (`@looked`): `getattr`'s.
    pub looked: Vec<Range<usize>>,
}

/// How a chain is placed, beside what is written round it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Placed {
    /// A value is put in the chain itself, or the line declares it.
    pub put: bool,
    /// Nothing but space is written before it on its line.
    pub starts_line: bool,
}

/// `places` as places that do not overlap, in the order of the file.
fn merged(mut places: Vec<Range<usize>>) -> Vec<Range<usize>> {
    places.sort_by_key(|place| (place.start, place.end));
    let mut all: Vec<Range<usize>> = Vec::new();
    for place in places {
        match all.last_mut() {
            Some(last) if place.start <= last.end => last.end = last.end.max(place.end),
            _ => all.push(place),
        }
    }
    all
}

/// Whether `bytes` is inside one of `places`, which do not overlap
/// and are in order.
fn within(places: &[Range<usize>], bytes: &Range<usize>) -> bool {
    let after = places.partition_point(|place| place.start <= bytes.start);
    after > 0 && bytes.end <= places[after - 1].end
}

/// Whether `text` ends with `word_` as a whole word.
fn ends_word(text: &str, word_: &str) -> bool {
    text.strip_suffix(word_).is_some_and(|rest| {
        rest.is_empty() || !rest.ends_with(|c: char| c.is_ascii() && word(c as u8))
    })
}

/// Whether `text` starts with `word_` as a whole word.
fn starts_word(text: &str, word_: &str) -> bool {
    text.strip_prefix(word_).is_some_and(|rest| {
        rest.is_empty() || !rest.starts_with(|c: char| c.is_ascii() && word(c as u8))
    })
}

/// A string or a symbol written out at the start of `text`, with
/// nothing put in it, and what follows it: `"get"`, `'get'`, `:get`.
fn literal(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    if let Some(rest) = text.strip_prefix(':') {
        let end = rest
            .bytes()
            .position(|byte| !(word(byte) || byte == b'?' || byte == b'!'))
            .unwrap_or(rest.len());
        return (end > 0 && !rest.starts_with(':')).then(|| (&rest[..end], &rest[end..]));
    }
    let quote = text.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let (inside, rest) = text[1..].split_once(quote)?;
    let plain = !inside.is_empty() && !inside.contains(['\\', '\n']) && !inside.contains("#{");
    plain.then_some((inside, rest))
}

/// How far back a bracket that holds a name is looked for.
const MOST_BACK: usize = 240;

/// Whether what is written before a name leaves it inside brackets
/// that follow `in`: one of the things something is looked for among
/// (`if func in (os.remove, os.rmdir)`), which is only asked about.
fn among_asked(before: &str) -> bool {
    let mut depth = 0_usize;
    for (at, byte) in before.bytes().enumerate().rev().take(MOST_BACK) {
        match byte {
            b')' | b']' | b'}' => depth += 1,
            b'(' | b'[' | b'{' => {
                if depth == 0 {
                    return ends_word(before[..at].trim_end(), "in");
                }
                depth -= 1;
            }
            b'\n' if depth == 0 => return false,
            _ => {}
        }
    }
    false
}

/// The methods that send a message named by what they are handed:
/// Ruby's `send` and its like.
const SENDS: [&str; 5] = [
    ".send(",
    ".public_send(",
    ".__send__(",
    ".method(",
    ".public_method(",
];

impl Marked {
    /// These, each as places that do not overlap.
    #[must_use]
    pub fn ready(self) -> Self {
        Self {
            skipped: self.skipped,
            typed: merged(self.typed),
            tested: merged(self.tested),
            made: merged(self.made),
            looked: merged(self.looked),
        }
    }

    /// What is done with the chain at `bytes`, written between
    /// `before` (without the space it ends in) and `after`: and a
    /// name looked up in it by a string written out, where one is.
    /// `imported`: it is inside an import. `put`: a value is put in
    /// the chain itself.
    pub(super) fn how(
        &self,
        bytes: &Range<usize>,
        imported: bool,
        before: &str,
        after: &str,
        placed: Placed,
    ) -> (UseAs, Option<String>) {
        let Placed { put, starts_line } = placed;
        if within(&self.typed, bytes) {
            return (UseAs::Typed, None);
        }
        if imported {
            return (UseAs::Import, None);
        }
        if within(&self.tested, bytes) || put {
            return (UseAs::Tested, None);
        }
        if within(&self.made, bytes) {
            return (UseAs::Made, None);
        }
        let near = after.trim_start_matches([' ', '\t']);
        // What a value is put in, with `:=`; and what a line starts
        // with and says the type of (`time: float = ...`).
        if near.starts_with(":=")
            || (starts_line && near.starts_with(':') && !near.starts_with("::"))
        {
            return (UseAs::Tested, None);
        }
        // The first thing a call that looks a name up is handed.
        if before.ends_with('(') && within(&self.looked, bytes) {
            return match near.strip_prefix(',').and_then(literal) {
                Some((key, _)) => (UseAs::Value, Some(key.to_string())),
                None => (UseAs::Looked, None),
            };
        }
        // A part of it, by a string written out or by anything else.
        if let Some(inside) = near.strip_prefix('[') {
            return match literal(inside) {
                Some((key, rest)) if rest.trim_start().starts_with(']') => {
                    (UseAs::Value, Some(key.to_string()))
                }
                _ => (UseAs::Looked, None),
            };
        }
        if let Some(handed) = SENDS.iter().find_map(|send| near.strip_prefix(send)) {
            return match literal(handed) {
                Some((key, _)) => (UseAs::Value, Some(key.to_string())),
                None => (UseAs::Looked, None),
            };
        }
        // What something is sent to, or the start of a longer name
        // (`Digest::SHA512`).
        let sent = near.starts_with('.') || near.starts_with("&.") || near.starts_with("::");
        if near.starts_with('(') || near.starts_with("?.(") || sent || ends_word(before, "new") {
            return (UseAs::Called, None);
        }
        let compared = ["===", "!==", "==", "!="];
        let asked_after = compared.iter().any(|sign| near.starts_with(sign))
            || ["is", "and", "in", "not"]
                .iter()
                .any(|word_| starts_word(near, word_))
            || near.starts_with("&&")
            || (near.starts_with('?') && !near.starts_with("?.") && !near.starts_with("??"));
        let asked_before = compared.iter().any(|sign| before.ends_with(sign))
            || ["is", "not", "typeof", "instanceof"]
                .iter()
                .any(|word_| ends_word(before, word_))
            || (before.ends_with('!') && !before.ends_with("!!"))
            || ((["if", "elif", "while", "assert"]
                .iter()
                .any(|word_| ends_word(before, word_))
                || ["if (", "while ("]
                    .iter()
                    .any(|lead| before.ends_with(lead)))
                && (near.starts_with([':', ')', '{']) || near.trim().is_empty()));
        if asked_after || asked_before || among_asked(before) {
            return (UseAs::Tested, None);
        }
        let stored = (before.ends_with('=')
            && !["==", "!=", "<=", ">="]
                .iter()
                .any(|not| before.ends_with(not)))
            || before.ends_with("=>")
            || (before.ends_with(':') && !before.ends_with("::"));
        (if stored { UseAs::Stored } else { UseAs::Value }, None)
    }
}

/// What holds doors: a module, a class or a value of one, or a type
/// whose methods are doors.
#[derive(Clone, Debug, Default)]
struct Holder {
    /// The module, as its table writes it.
    module: String,
    /// What it is in the module, where it is not the module itself:
    /// `DefaultClient`, `Client`.
    name: String,
    /// The doors it holds, by their effect.
    effects: BTreeMap<String, BTreeSet<String>>,
}

/// What a door can be named through, made ready.
#[derive(Clone, Debug, Default)]
pub(super) struct Named {
    /// The modules that hold doors, and what each is inside
    /// (`http.client`, and `http`), by their names with one way of
    /// writing a dot.
    holders: HashMap<String, Holder>,
    /// What holds doors in a module and is no module, by its name
    /// written out from the module: `sys.stdout`, `net/http.DefaultClient`.
    members: HashMap<String, Holder>,
    /// The types whose methods are doors, likewise:
    /// `net/http.Client`.
    types: HashMap<String, Holder>,
    /// What takes in or runs, of a module, by its name written out,
    /// and whether it runs.
    loaders: HashMap<String, (Loader, String)>,
    /// What takes in or runs among the language's own names.
    global_loaders: HashMap<String, Loader>,
    /// The last name of each door that is called: what a chain in a
    /// language told by paths may end in.
    lasts: HashSet<String>,
}

/// The most doors a holder says by name.
const MOST_HELD: usize = 4;

impl Named {
    pub(super) fn new(doors: &[Door], loaders: &[Loader]) -> Self {
        let mut ready = Self::default();
        for door in doors {
            if door.module.is_empty() {
                continue;
            }
            let said = one_further(&door.module).unwrap_or(&door.module);
            let between = if said.contains("::") { "::" } else { "." };
            let parts: Vec<&str> = said.split(between).collect();
            for name in &door.names {
                let name_dotted = dotted(name);
                ready.lasts.insert(
                    name_dotted
                        .rsplit('.')
                        .next()
                        .unwrap_or(&name_dotted)
                        .to_string(),
                );
                if door.typed {
                    // `Client.Do`: the type is what holds it.
                    if let Some((kind, method)) = name_dotted.rsplit_once('.') {
                        let holder = ready
                            .types
                            .entry(format!("{}.{kind}", dotted(said)))
                            .or_default();
                        holder.module = said.to_string();
                        holder.name = kind.to_string();
                        holder
                            .effects
                            .entry(door.effect.clone())
                            .or_default()
                            .insert(method.to_string());
                    }
                    continue;
                }
                for count in 1..=parts.len() {
                    let module = parts[..count].join(between);
                    let holder = ready.holders.entry(dotted(&module)).or_default();
                    holder.module = module;
                    holder
                        .effects
                        .entry(door.effect.clone())
                        .or_default()
                        .insert(name.clone());
                }
                // What holds a member that is a door: `stdout` of
                // `stdout.write`.
                let inner: Vec<&str> = name_dotted.split('.').collect();
                for count in 1..inner.len() {
                    let member = inner[..count].join(".");
                    let holder = ready
                        .members
                        .entry(format!("{}.{member}", dotted(said)))
                        .or_default();
                    holder.module = said.to_string();
                    holder.name = member;
                    holder
                        .effects
                        .entry(door.effect.clone())
                        .or_default()
                        .insert(inner[count..].join("."));
                }
            }
        }
        for loader in loaders {
            for name in &loader.names {
                if loader.module.is_empty() {
                    ready.global_loaders.insert(name.clone(), loader.clone());
                } else {
                    ready.loaders.insert(
                        format!("{}.{}", dotted(&loader.module), dotted(name)),
                        (loader.clone(), name.clone()),
                    );
                }
            }
        }
        ready
    }
}

/// What a mention is made of, before where it is is known.
struct Found {
    kind: MentionKind,
    effects: Vec<String>,
    module: String,
    name: String,
    holds: Vec<String>,
    by: String,
    sure: bool,
    unsure: &'static str,
}

impl Found {
    fn of_holder(holder: &Holder, kind: MentionKind, sure: bool, unsure: &'static str) -> Self {
        Self {
            kind,
            effects: holder.effects.keys().cloned().collect(),
            module: holder.module.clone(),
            name: holder.name.clone(),
            holds: Vec::new(),
            by: String::new(),
            sure,
            unsure,
        }
    }
}

const BY_A_NAME_WORKED_OUT: &str = "a name of it is looked up by a string worked out as the program runs, and drift cannot \
     tell which";
const MAY_BE_A_TYPE: &str = "it may be only a type named, or a value handed on that nothing \
                             is done through";
const ITS_OWN_NAME: &str = "it is one of the language's own names, which a file may use for \
                            something of its own";
const TOLD_BY_THE_CALL: &str = "what a call of it does is told by what the call is handed";
const TWO_IMPORTS: &str = "the file imports the name from more than one place";
const ITS_OWN_TOO: &str = "the file puts something of its own in the name it imports it by too";
const ONLY_IN_WORDS: &str = "the file writes the name again only in a string or a comment: \
                             it may be a type in quotes, or the name handed on to what imports \
                             this file";
const NOT_READ: &str = "it is no lookup, and what is reached through it cannot be told";

/// A piece a call is handed, as one string, if it is strings written
/// out and joined with `+`: `"node:" + "https"`.
fn folded(piece: &str) -> Option<String> {
    let mut all = String::new();
    for part in piece.split('+') {
        let part = part.trim();
        if let Some(symbol) = part.strip_prefix(':')
            && !symbol.is_empty()
            && symbol.bytes().all(word)
        {
            all.push_str(symbol);
            continue;
        }
        all.push_str(written_out(part)?);
    }
    (!all.is_empty()).then_some(all)
}

/// Whether `piece` is a string, written out or put together, that
/// starts as a file of the folder's does: `"./x"`, `` `./pages/${n}` ``.
fn folders_own(piece: &str) -> bool {
    let piece = piece.trim();
    piece.strip_prefix(['"', '\'', '`']).is_some_and(beside)
}

/// Whether `name` is written as a word anywhere in `text` but at
/// `here`: in code, or in a string (an annotation in quotes names a
/// type so).
fn written_elsewhere(text: &str, name: &str, here: &Range<usize>) -> bool {
    text.match_indices(name).any(|(found, _)| {
        found != here.start
            && !text[..found].ends_with(|c: char| c.is_ascii() && word(c as u8))
            && !text[found + name.len()..].starts_with(|c: char| c.is_ascii() && word(c as u8))
    })
}

/// The innermost function of the file that is `written` that byte
/// `at` is in.
fn function_at<'a>(written: &'a Written<'_>, at: usize) -> Option<&'a crate::Function> {
    written
        .functions
        .iter()
        .filter(|function| function.bytes.start <= at && at < function.bytes.end)
        .min_by_key(|function| function.bytes.len())
}

/// Whether `name` is made a name of its own near byte `at`, in the
/// function `at` is in or, outside any, in the file: what a loop goes
/// over (`for name in`), or what something is known as (`as name`),
/// an import aside.
fn bound_near(written: &Written<'_>, name: &str, at: usize) -> bool {
    let within =
        function_at(written, at).map_or(0..written.text.len(), |function| function.bytes.clone());
    let Some(text) = written.text.get(within.clone()) else {
        return false;
    };
    let near = |text: &str| bound_in(text, name);
    // What the file puts in the name outside every function is seen
    // inside each.
    let top = within.start != 0 && {
        let mut start = 0;
        written.text.split_inclusive('\n').any(|line| {
            let at = start;
            start += line.len();
            function_at(written, at).is_none() && bound_in(line, name)
        })
    };
    near(text) || top
}

/// Whether `text` makes `name` a name of its own somewhere.
fn bound_in(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(found, _)| {
        let (before, after) = (&text[..found], &text[found + name.len()..]);
        if after.starts_with(|c: char| c.is_ascii() && word(c as u8))
            || before.ends_with(|c: char| c.is_ascii() && word(c as u8))
        {
            return false;
        }
        let before = before.trim_end_matches([' ', '\t']);
        let line = before.rsplit('\n').next().unwrap_or(before);
        // A value put in it, where that is no module asked for:
        // `mod = load()`, and not `const fs = require("fs")`.
        let rest = after.trim_start_matches([' ', '\t']);
        let put = rest.starts_with('=')
            && !rest.starts_with("==")
            && !rest.starts_with("=>")
            && !before.ends_with('.')
            && {
                let end = rest.find('\n').unwrap_or(rest.len());
                !rest[..end].contains("require(") && !rest[..end].contains("import(")
            };
        // One put at the top of the file is seen in every function.
        put || (ends_word(before, "for") && starts_word(after.trim_start(), "in"))
            || (ends_word(before, "as")
                && !line.trim_start().starts_with("import")
                && !line.trim_start().starts_with("from"))
    })
}

/// Whether the import that makes `name` a name reaches byte `at`:
/// one written at the top of the file does, and one a function makes
/// for itself only inside that function. `uses` has where each import
/// is written; a name whose import is not among them is taken to
/// reach.
fn imported_for(written: &Written<'_>, uses: &[Use], name: &str, at: usize) -> bool {
    let mut spots = uses
        .iter()
        .filter(|used| used.how == UseAs::Import && used.written.split('.').next() == Some(name))
        .peekable();
    if spots.peek().is_none() {
        return true;
    }
    spots.any(|spot| {
        function_at(written, spot.bytes.start)
            .is_none_or(|function| function.bytes.start <= at && at < function.bytes.end)
    })
}

impl Doors {
    /// Whether `used` may be a mention of a door that is called, a
    /// holder of doors, or a type whose methods are doors: what a scan
    /// keeps of a file, beside the mentions of doors whose mention is
    /// their effect. It errs toward keeping.
    pub(crate) fn may_name(&self, used: &Use, imports: &[Import]) -> bool {
        let Some(base) = chain(&used.written) else {
            return false;
        };
        let named = &self.named;
        match self.told {
            Told::Paths => {
                matches!(used.how, UseAs::Value | UseAs::Stored)
                    && base
                        .rsplit('.')
                        .next()
                        .is_some_and(|last| named.lasts.contains(last))
            }
            Told::Receivers => named.holders.contains_key(&base),
            Told::Imports => {
                let with_key = |full: &str| match &used.key {
                    Some(key) => format!("{full}.{key}"),
                    None => full.to_string(),
                };
                let (all, _) = whose(&base, imports);
                all.into_iter().any(|one| match one {
                    Whose::Imported { full, .. } | Whose::Poured { full, .. } => spellings(&full)
                        .any(|full| {
                            let full = with_key(full);
                            self.imported_hit(&full, 0, 0, Kind::Named).is_some()
                                || named.holders.contains_key(&full)
                                || (used.how != UseAs::Import
                                    && (named.members.contains_key(&full)
                                        || named.types.contains_key(&full)))
                        }),
                    Whose::Unbound => {
                        matches!(used.how, UseAs::Value | UseAs::Stored)
                            && used.key.is_none()
                            && self.global.get(&base).is_some_and(|doors| {
                                doors.iter().any(|door| door.fits(Kind::Named))
                            })
                    }
                    Whose::Folder => false,
                })
            }
        }
    }

    /// What `used` is a mention of, in a language whose calls are
    /// told by imports.
    fn named_by_imports(&self, used: &Use, uses: &[Use], written: &Written<'_>) -> Option<Found> {
        let base = chain(&used.written)?;
        let head = base.split('.').next().unwrap_or(&base);
        let at = used.bytes.start;
        let named = &self.named;
        let (all, one) = whose(&base, written.imports);
        let two = if one { "" } else { TWO_IMPORTS };
        for whose in all {
            let (full, poured) = match whose {
                Whose::Folder => continue,
                Whose::Imported { full, .. } => (full, false),
                Whose::Poured { full, .. } => (full, true),
                Whose::Unbound => {
                    if !matches!(used.how, UseAs::Value | UseAs::Stored) || used.key.is_some() {
                        continue;
                    }
                    let door = self
                        .global
                        .get(&base)?
                        .iter()
                        .find(|door| door.fits(Kind::Named))?;
                    if written.made_here(head, at) {
                        return None;
                    }
                    return Some(Found {
                        kind: MentionKind::Door,
                        effects: vec![door.effect.clone()],
                        module: String::new(),
                        name: base.clone(),
                        holds: Vec::new(),
                        by: String::new(),
                        sure: false,
                        unsure: ITS_OWN_NAME,
                    });
                }
            };
            // A name the function is handed or declares is not what
            // the file imports, and nor is one imported by another
            // function for itself.
            if (poured && written.made_here(head, at))
                || written.handed(head, at)
                || written.declared(head, at)
                || !imported_for(written, uses, head, at)
            {
                continue;
            }
            // One the file puts something else in too is no lookup.
            let (one, two) = if bound_near(written, head, at) {
                (false, ITS_OWN_TOO)
            } else {
                (one, two)
            };
            for full in spellings(&full) {
                let target = match &used.key {
                    Some(key) => format!("{full}.{key}"),
                    None => full.to_string(),
                };
                if let Some(hit) = self.imported_hit(&target, 0, 0, Kind::Named) {
                    if used.how == UseAs::Called && used.key.is_none() {
                        return None;
                    }
                    let told =
                        hit.door.args.is_some() || hit.door.mode.is_some() || hit.door.unsure;
                    return Some(Found {
                        kind: MentionKind::Door,
                        effects: vec![hit.door.effect.clone()],
                        module: hit.module,
                        name: hit.name,
                        holds: Vec::new(),
                        by: String::new(),
                        sure: one && !told,
                        unsure: if told { TOLD_BY_THE_CALL } else { two },
                    });
                }
                // A name looked up by a string written out that is no
                // door is nothing.
                if used.key.is_some() {
                    continue;
                }
                if let Some(holder) = named.types.get(full) {
                    if used.how == UseAs::Made {
                        return Some(Found::of_holder(holder, MentionKind::Made, one, two));
                    }
                    continue;
                }
                if let Some(holder) = named.holders.get(full) {
                    return match used.how {
                        UseAs::Value | UseAs::Stored => {
                            Some(Found::of_holder(holder, MentionKind::Holder, one, two))
                        }
                        UseAs::Looked => Some(Found::of_holder(
                            holder,
                            MentionKind::Holder,
                            false,
                            BY_A_NAME_WORKED_OUT,
                        )),
                        _ => None,
                    };
                }
                if let Some(holder) = named.members.get(full)
                    && matches!(used.how, UseAs::Value | UseAs::Stored | UseAs::Looked)
                {
                    return Some(Found::of_holder(
                        holder,
                        MentionKind::Member,
                        false,
                        MAY_BE_A_TYPE,
                    ));
                }
            }
        }
        None
    }

    /// What `used` is a mention of in Ruby: a constant that holds
    /// doors, by what is done with it.
    fn named_by_receiver(&self, used: &Use, file: &super::ruby::File) -> Option<Found> {
        let base = chain(&used.written)?;
        let first = base.split('.').next().unwrap_or(&base);
        if file.owns(first) {
            return None;
        }
        if let Some(key) = &used.key {
            let (door, said, name) = self.sent(&format!("{base}.{key}"), Kind::Named)?;
            return (dotted(&said) == base && name == *key).then(|| Found {
                kind: MentionKind::Door,
                effects: vec![door.effect.clone()],
                module: said,
                name,
                holds: Vec::new(),
                by: String::new(),
                sure: true,
                unsure: "",
            });
        }
        let holder = self.named.holders.get(&base)?;
        match used.how {
            UseAs::Stored => Some(Found::of_holder(holder, MentionKind::Holder, true, "")),
            UseAs::Value => Some(Found::of_holder(
                holder,
                MentionKind::Holder,
                false,
                MAY_BE_A_TYPE,
            )),
            UseAs::Looked => Some(Found::of_holder(
                holder,
                MentionKind::Holder,
                false,
                BY_A_NAME_WORKED_OUT,
            )),
            _ => None,
        }
    }

    /// The entry of the table's `[[load]]` and `[[run]]` that the call
    /// `call` is of, by the file's imports, and what it is said as.
    fn loader(&self, call: &Call, written: &Written<'_>) -> Option<(&Loader, String)> {
        let named = &self.named;
        let at = call.bytes.start;
        match self.told {
            Told::Paths => None,
            Told::Receivers => {
                let loader = named.global_loaders.get(call.callee.as_str())?;
                if written
                    .functions
                    .iter()
                    .any(|function| function.name == call.callee)
                {
                    return None;
                }
                Some((loader, call.callee.clone()))
            }
            Told::Imports => {
                let base = chain(&call.callee)?;
                let head = base.split('.').next().unwrap_or(&base);
                let (all, _) = whose(&base, written.imports);
                all.into_iter().find_map(|one| match one {
                    Whose::Imported { full, .. } => {
                        if written.handed(head, at) || written.declared(head, at) {
                            return None;
                        }
                        spellings(&full).find_map(|full| {
                            named
                                .loaders
                                .get(full)
                                .map(|(loader, name)| (loader, format!("{}.{name}", loader.module)))
                        })
                    }
                    Whose::Unbound => {
                        let loader = named.global_loaders.get(&base)?;
                        (!written.made_here(head, at)).then(|| (loader, base.clone()))
                    }
                    _ => None,
                })
            }
        }
    }

    /// The files and modules `calls` take in by a name or a path
    /// written out ([`Loaded`]), in the order of the file.
    pub(crate) fn taken_in(&self, calls: &[Call], written: &Written<'_>) -> Vec<Loaded> {
        let mut found: Vec<Loaded> = Vec::new();
        if self.named.loaders.is_empty() && self.named.global_loaders.is_empty() {
            return found;
        }
        for call in calls {
            let Some((loader, _)) = self.loader(call, written) else {
                continue;
            };
            if loader.runs {
                continue;
            }
            let Some(text) = written.text.get(call.arguments.clone()) else {
                continue;
            };
            // Ruby writes a call with no brackets: `require "x"`.
            let bracketed;
            let text = if self.told == Told::Receivers && !text.trim_start().starts_with('(') {
                bracketed = format!("({})", text.trim());
                bracketed.as_str()
            } else {
                text
            };
            let Some(pieces) = handed_apart(text) else {
                continue;
            };
            let Some(handed) = pieces.get(loader.arg).and_then(|piece| folded(piece)) else {
                continue;
            };
            let loaded = Loaded {
                handed,
                path: loader.path,
            };
            if !found.contains(&loaded) {
                found.push(loaded);
            }
        }
        found
    }

    /// What the call `call` is a mention of, if it takes a module in
    /// or runs text as code.
    fn loaded(&self, call: &Call, written: &Written<'_>) -> Option<Found> {
        let named = &self.named;
        let at = call.bytes.start;
        let (loader, said) = self.loader(call, written)?;
        // A file taken in by its path holds no door of the table.
        if loader.path {
            return None;
        }
        let hidden = || Found {
            kind: MentionKind::Hidden,
            effects: Vec::new(),
            module: loader.module.clone(),
            name: said
                .strip_prefix(&format!("{}.", loader.module))
                .unwrap_or(&said)
                .to_string(),
            holds: Vec::new(),
            by: if loader.runs { "run" } else { "load" }.to_string(),
            sure: false,
            unsure: NOT_READ,
        };
        if loader.runs {
            return Some(hidden());
        }
        let handed = written
            .text
            .get(call.arguments.clone())
            .and_then(handed_apart)?;
        let first = handed.get(loader.arg)?;
        let Some(module) = folded(first) else {
            return (!folders_own(first)).then(hidden);
        };
        if beside(&module) {
            return None;
        }
        // JavaScript's `require`, where an import is what it is: `const
        // x = require("m")`, which the file's imports have, and
        // `require("m").name`, which is judged as the name is.
        let before = written.text.get(..at)?.trim_end();
        let after = written.text.get(call.bytes.end..)?;
        let bound = written_out(first).is_some()
            && before.ends_with('=')
            && written.imports.iter().any(|import| import.module == module);
        if said == "require" && (bound || after.starts_with('.')) {
            return None;
        }
        // In Ruby, a constant looked up in another: `Net.const_get(:HTTP)`.
        let mut full = dotted(&module);
        if self.told == Told::Receivers {
            let start = call.arguments.start.checked_sub(call.callee.len())?;
            let on = written
                .text
                .get(call.bytes.start..start)?
                .trim()
                .trim_end_matches(['.', ':', '&'])
                .trim_start_matches("::");
            if !on.is_empty() && !matches!(on, "Object" | "Kernel" | "Module" | "self") {
                full = format!("{}.{full}", chain(on)?);
            }
        }
        let Some(holder) = spellings(&full).find_map(|full| named.holders.get(full)) else {
            // A module that holds no door of the table, taken in by its
            // name written out: it has no effect to say, and is kept
            // for what holds a package to the places it is imported
            // (`crate::imports`), which asks which package it is of.
            // Nothing that goes by a mention's effects reads it.
            return (self.told == Told::Imports).then(|| Found {
                kind: MentionKind::Loaded,
                effects: Vec::new(),
                module,
                name: String::new(),
                holds: Vec::new(),
                by: said,
                sure: true,
                unsure: "",
            });
        };
        Some(Found {
            by: said,
            ..Found::of_holder(holder, MentionKind::Loaded, true, "")
        })
    }

    /// The mentions among `calls` and `uses`, in the order of the
    /// file. `place` says where bytes are, and `shown` what the line a
    /// place starts on is shown as, and its indent.
    pub(crate) fn mentioned(
        &self,
        calls: &[Call],
        uses: &[Use],
        written: &Written<'_>,
        place: &dyn Fn(&Range<usize>) -> Place,
        shown: &dyn Fn(u32) -> (String, u32),
    ) -> Vec<Mention> {
        if self.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<(Range<usize>, Found)> = Vec::new();
        let ruby = (self.told == Told::Receivers).then(|| super::ruby::File::new(written));
        let own = self.own(written);
        // The names the file uses, anywhere but where it imports them.
        let referenced: HashSet<&str> = uses
            .iter()
            .filter(|used| used.how != UseAs::Import)
            .filter_map(|used| used.written.split(['.', ':']).next())
            .collect();
        for used in uses {
            // A door whose mention is its effect is a site already.
            if used.how != UseAs::Import
                && self.mention(used, written.imports, Some(written)).is_some()
            {
                continue;
            }
            let one = match (self.told, used.how) {
                (_, UseAs::Typed | UseAs::Tested) => None,
                (Told::Imports, UseAs::Import) => {
                    // Imported by name, and used nowhere in the file.
                    let local = used.written.as_str();
                    let imported = written.imports.iter().any(|import| {
                        import.local == local && import.name.is_some() && !beside(&import.module)
                    });
                    // Written again only where no code is (a string, a
                    // comment): it may be a type in quotes, or a name
                    // handed on (`__all__`), and drift cannot tell.
                    let quoted = written_elsewhere(written.text, local, &used.bytes);
                    (imported && !referenced.contains(local))
                        .then(|| {
                            self.named_by_imports(
                                &Use {
                                    how: UseAs::Value,
                                    ..used.clone()
                                },
                                &[],
                                written,
                            )
                        })
                        .flatten()
                        .filter(|found| found.kind == MentionKind::Door)
                        .map(|found| Found {
                            kind: MentionKind::Imported,
                            sure: found.sure && !quoted,
                            unsure: if quoted { ONLY_IN_WORDS } else { found.unsure },
                            ..found
                        })
                }
                (_, UseAs::Import) => None,
                (Told::Imports, _) => self.named_by_imports(used, uses, written),
                (Told::Receivers, _) => ruby
                    .as_ref()
                    .and_then(|file| self.named_by_receiver(used, file)),
                (Told::Paths, UseAs::Value | UseAs::Stored) => own.as_ref().and_then(|own| {
                    let call = Call {
                        callee: used.written.replace('.', "::"),
                        bytes: used.bytes.clone(),
                        arguments: used.bytes.end..used.bytes.end,
                        ..Call::default()
                    };
                    let hit = own(&call, Kind::Named)?;
                    (hit.how == EffectHow::Import).then(|| Found {
                        kind: MentionKind::Door,
                        effects: vec![hit.door.effect.clone()],
                        module: hit.module,
                        name: hit.name,
                        holds: Vec::new(),
                        by: String::new(),
                        sure: hit.sure && !hit.door.unsure,
                        unsure: if hit.door.unsure {
                            TOLD_BY_THE_CALL
                        } else {
                            TWO_IMPORTS
                        },
                    })
                }),
                (Told::Paths, _) => None,
            };
            if let Some(one) = one {
                found.push((used.bytes.clone(), one));
            }
        }
        for call in calls {
            if let Some(one) = self.loaded(call, written) {
                found.push((call.bytes.clone(), one));
            }
        }
        found.sort_by_key(|(bytes, _)| (bytes.start, std::cmp::Reverse(bytes.end)));
        found.dedup_by(|(later, _), (earlier, _)| later.start == earlier.start);
        found
            .into_iter()
            .map(|(bytes, one)| {
                let at = place(&bytes);
                let (text, indent) = shown(at.line);
                let holds = if one.holds.is_empty() {
                    self.held_by(&one)
                } else {
                    one.holds
                };
                Mention {
                    kind: one.kind,
                    effects: one.effects,
                    module: one.module,
                    name: one.name,
                    holds,
                    by: one.by,
                    bytes,
                    at,
                    text,
                    indent,
                    sure: one.sure,
                    unsure: if one.sure {
                        String::new()
                    } else {
                        one.unsure.to_string()
                    },
                }
            })
            .collect()
    }

    /// The doors what `found` names holds, by their effect and name
    /// (`net.http HTTPSConnection`): for a holder, to say.
    fn held_by(&self, found: &Found) -> Vec<String> {
        let named = &self.named;
        let key = if found.name.is_empty() {
            dotted(&found.module)
        } else {
            format!("{}.{}", dotted(&found.module), dotted(&found.name))
        };
        let holder = match found.kind {
            MentionKind::Holder | MentionKind::Loaded => named.holders.get(&key),
            MentionKind::Member => named.members.get(&key),
            MentionKind::Made => named.types.get(&key),
            _ => None,
        };
        holder
            .into_iter()
            .flat_map(|holder| &holder.effects)
            .flat_map(|(effect, names)| names.iter().map(move |name| format!("{effect} {name}")))
            .collect()
    }
}

/// The doors of `mention` that have `effects`, a few of them by name,
/// to say: `HTTPConnection, HTTPSConnection`.
#[must_use]
pub fn held_said(mention: &Mention, effects: &[String]) -> String {
    let names: Vec<&str> = mention
        .holds
        .iter()
        .filter_map(|held| held.split_once(' '))
        .filter(|(effect, _)| effects.iter().any(|wanted| wanted == effect))
        .map(|(_, name)| name)
        .collect();
    let mut said = names
        .iter()
        .take(MOST_HELD)
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    if names.len() > MOST_HELD {
        said.push_str(&format!(", and {} more", names.len() - MOST_HELD));
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    fn how(before: &str, after: &str) -> UseAs {
        Marked::default()
            .how(&(0..1), false, before.trim_end(), after, Placed::default())
            .0
    }

    #[test]
    fn what_is_done_with_a_name_is_told_by_what_is_written_round_it() {
        assert_eq!(how("K = ", "\n"), UseAs::Stored);
        assert_eq!(how("self.h = ", ";"), UseAs::Stored);
        assert_eq!(how("{\"https\": ", "}"), UseAs::Stored);
        assert_eq!(how("return ", "\n"), UseAs::Value);
        assert_eq!(how("make(", ", host)"), UseAs::Value);
        assert_eq!(how("x = ", "(host)"), UseAs::Called);
        assert_eq!(how("x = new ", ";"), UseAs::Called);
        assert_eq!(how("", ".get(uri)"), UseAs::Called);
        assert_eq!(how("if ", ":"), UseAs::Tested);
        assert_eq!(how("if (", ") {"), UseAs::Tested);
        assert_eq!(how("x = ", " is None"), UseAs::Tested);
        assert_eq!(how("if x is not ", ":"), UseAs::Tested);
        assert_eq!(how("ok = ", " and h.x"), UseAs::Tested);
        assert_eq!(how("ok = typeof ", " ;"), UseAs::Tested);
        assert_eq!(how("x = a or ", "\n"), UseAs::Value);
        assert_eq!(how("x = ", " || other"), UseAs::Stored);
        assert_eq!(how("x = ", "[name]"), UseAs::Looked);
        assert_eq!(how("ok = ", " in os.supports_fd"), UseAs::Tested);
        assert_eq!(
            how("if func in (os.unlink, ", ", os.rmdir):"),
            UseAs::Tested
        );
        assert_eq!(how("if func not in (", ",):"), UseAs::Tested);
        assert_eq!(how("x = run(", ", path)"), UseAs::Value);
        assert_eq!(how("sum = ", "::SHA512.file(path)"), UseAs::Called);
        assert_eq!(how("", " := took()"), UseAs::Tested);
        let starts = Placed {
            put: false,
            starts_line: true,
        };
        let marked = Marked::default();
        assert_eq!(
            marked.how(&(0..1), false, "", ": float = 0.0", starts).0,
            UseAs::Tested
        );
    }

    #[test]
    fn a_name_looked_up_by_a_string_written_out_is_kept() {
        let marked = Marked::default();
        let key = |after: &str| {
            marked
                .how(&(0..1), false, "x =", after, Placed::default())
                .1
        };
        assert_eq!(key("[\"get\"](url)").as_deref(), Some("get"));
        assert_eq!(key(".send(:get, uri)").as_deref(), Some("get"));
        assert_eq!(key(".method(\"get\")").as_deref(), Some("get"));
        assert_eq!(key("[name]"), None);
        assert_eq!(key(".send(name)"), None);
        let looked = Marked {
            looked: std::iter::once(0..40).collect(),
            ..Marked::default()
        };
        let (how, key) = looked.how(
            &(8..19),
            false,
            "getattr(",
            ", \"HTTPSConnection\")",
            Placed::default(),
        );
        assert_eq!(
            (how, key.as_deref()),
            (UseAs::Value, Some("HTTPSConnection"))
        );
        let (how, key) = looked.how(&(8..19), false, "getattr(", ", name)", Placed::default());
        assert_eq!((how, key), (UseAs::Looked, None));
    }

    #[test]
    fn strings_written_out_and_joined_are_one_string() {
        assert_eq!(
            folded("\"node:\" + \"https\"").as_deref(),
            Some("node:https")
        );
        assert_eq!(folded("'http.client'").as_deref(), Some("http.client"));
        assert_eq!(folded("\"node:\" + name"), None);
        assert_eq!(folded("name"), None);
        assert!(folders_own("`./pages/${name}.js`"));
        assert!(!folders_own("name"));
    }

    #[test]
    fn places_are_merged_and_looked_in() {
        let places = merged(vec![10..20, 0..5, 15..30]);
        assert_eq!(places, [0..5, 10..30]);
        assert!(within(&places, &(12..28)));
        assert!(!within(&places, &(4..11)));
        assert!(!within(&places, &(31..32)));
    }
}
