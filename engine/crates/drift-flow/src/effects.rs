//! Effects: what a program does to the world outside itself, told at
//! the doors its runtime gives it.
//!
//! A pack's `effects.toml` is its boundary table: the names of the
//! language's own runtime and standard library that are doors
//! ([`Door`]), each with the one effect it has ([`EFFECTS`]). A call
//! in a file that the file's imports say is a call of a door, or of
//! one of the language's own names that the file has not made its
//! own, is an [`EffectSite`]; so is a mention of a door that says a
//! mention is enough (`os.environ`). They are judged from what a
//! file's tree said ([`crate::Scanned`]), as marks are, so a table
//! changed reads no file through again.
//!
//! A site is found only where the file itself says what is called: a
//! method of a value (`conn.request(...)`) is none, and the call that
//! made the value is. A library that reaches a door (`requests.get`)
//! is in no table: its effects are for reading it to say.

use std::collections::HashMap;
use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::catalog::said;
use crate::link;
use crate::own;
use crate::{Call, Function, Import, Place};

pub use mentions::{Loaded, Loader, Marked, Mention, MentionKind, UseAs, held_said};

#[path = "effects_mentions.rs"]
mod mentions;
#[path = "effects_ruby.rs"]
mod ruby;
#[path = "effects_rust.rs"]
mod rust;

/// Every effect a door can have (docs/capabilities.md).
pub const EFFECTS: &[&str] = &[
    "net",
    "net.http",
    "net.smtp",
    "net.dns",
    "net.raw",
    "fs.read",
    "fs.write",
    "env",
    "env.write",
    "proc",
    "clock",
    "clock.sleep",
    "random",
    "random.secure",
    "crypto.cipher",
    "crypto.digest",
    "crypto.sign",
    "crypto.kdf",
    "db",
    "stream",
    "native",
];

/// The most of a mention that is kept, in bytes: a chain of names
/// longer than this is nobody's door.
const MOST_USE_BYTES: usize = 200;

/// The name that is a module itself, called or constructed: what
/// `require("better-sqlite3")` hands back, or a default import.
const DEFAULT: &str = "default";

/// What one thing a door's call is handed says of it: which of
/// `fs.read` and `fs.write` an `open` is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mode {
    /// Which thing the call is handed decides, from 0.
    pub arg: usize,
    /// The name it may be handed by instead (`mode="w"`, `mode: "w"`).
    pub name: Option<String>,
    /// What a string written out there has when the call writes:
    /// `[wax+]` is any one of those characters, anything else is
    /// itself, somewhere in the string.
    pub write: String,
}

/// Names of one module that are doors, with the one effect they have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Door {
    /// The effect: one of [`EFFECTS`].
    pub effect: String,
    /// The module, as a file imports it: `http.client`. Empty for the
    /// language's own names, which no file imports (`open`, `print`).
    /// One that ends in `.*` or `::*` is every module one name further
    /// in (`Digest::*`: `Digest::SHA256`, and not `Digest::SHA256::X`).
    pub module: String,
    /// The names in the module: `urlopen`, or a member of one
    /// (`environ.get`). `*` is every name of the module, and of what
    /// is in it. `default` is the module itself, called or constructed.
    pub names: Vec<String>,
    /// Whether a mention of a name is the effect, and not only a call
    /// of it: `os.environ["HOME"]`.
    pub uses: bool,
    /// Whether it is a package drift cannot read (compiled code) that
    /// is itself the door: only for `crypto.*`, `random.secure` and
    /// `db`.
    pub native: bool,
    /// How many things a call must be handed to be the door: `new
    /// Date()` reads the clock, `new Date(0)` does not. None: any.
    pub args: Option<usize>,
    /// What one thing the call is handed says of which effect it has.
    pub mode: Option<Mode>,
    /// With `uses`: only a mention that a value is put in, or that is
    /// deleted, is the door (`os.environ["X"] = v`, `delete
    /// process.env.X`).
    pub writes: bool,
    /// Whether each name is a method of a type (`Client.Do`): a door
    /// only by what a value's type is, which nothing here knows. A
    /// call of the method on anything, in a file that imports the
    /// module, is said and is never sure.
    pub typed: bool,
    /// Whether a call of it may as well have another effect, decided
    /// by what is done after it and not by what it is handed
    /// (`OpenOptions::new` opens for whatever `.read(true)` or
    /// `.write(true)` says after it; `libc::open` by its flags): it is
    /// said as the door's effect, and is never sure.
    pub unsure: bool,
}

/// What a pack's `effects.toml` says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Effects {
    /// Its doors, in the order it writes them.
    pub doors: Vec<Door>,
    /// What takes a module in by a name handed to it, or runs text as
    /// code (`[[load]]`, `[[run]]`): no doors, and what a door can be
    /// lost through ([`Mention`]).
    pub loaders: Vec<Loader>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModeFile {
    arg: usize,
    name: Option<String>,
    write: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DoorFile {
    effect: String,
    module: String,
    names: Vec<String>,
    #[serde(default)]
    uses: bool,
    #[serde(default)]
    native: bool,
    args: Option<usize>,
    mode: Option<ModeFile>,
    #[serde(default)]
    writes: bool,
    #[serde(default)]
    typed: bool,
    #[serde(default)]
    unsure: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EffectsFile {
    #[serde(default, rename = "door")]
    doors: Vec<DoorFile>,
    #[serde(default, rename = "load")]
    loads: Vec<LoaderFile>,
    #[serde(default, rename = "run")]
    runs: Vec<LoaderFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LoaderFile {
    module: String,
    names: Vec<String>,
    /// Whether what it is handed is a file's path, and no module's
    /// name: `runpy.run_path`, `require_relative`.
    #[serde(default)]
    path: bool,
    /// Which thing it is handed says what is taken in, from 0.
    #[serde(default)]
    arg: usize,
}

/// `module` without the `.*` or `::*` it ends in, if it ends in one:
/// every module one name further in.
fn one_further(module: &str) -> Option<&str> {
    module
        .strip_suffix("::*")
        .or_else(|| module.strip_suffix(".*"))
}

/// `door` as a table writes it, if it can find something.
fn checked(door: DoorFile) -> Result<Door, String> {
    let module = door.module.trim().to_string();
    let of = if module.is_empty() {
        "the door of the language's own names".to_string()
    } else {
        format!("the door of {module}")
    };
    let effect = door.effect.trim().to_string();
    if !EFFECTS.contains(&effect.as_str()) {
        return Err(format!(
            "{of} has the effect \"{effect}\", which is none: an effect is one of {}",
            EFFECTS.join(", ")
        ));
    }
    let names: Vec<String> = door
        .names
        .iter()
        .map(|name| name.trim().to_string())
        .collect();
    if names.is_empty() {
        return Err(format!(
            "{of} ({effect}) has no names: it would find nothing"
        ));
    }
    if names.iter().any(|name| {
        name.is_empty()
            || dotted(name)
                .split('.')
                .any(|part| part.is_empty() || (part.contains('*') && name != "*"))
    }) {
        return Err(format!(
            "{of} ({effect}) has a name that is none: a name is a word, a member of one \
             (environ.get), or * alone"
        ));
    }
    let star = names.iter().any(|name| name == "*");
    if module.is_empty() && star {
        return Err(format!(
            "{of} ({effect}) has *: every name a file does not import cannot be a door"
        ));
    }
    let inner = one_further(&module).unwrap_or(&module);
    if inner.contains('*') || (inner.is_empty() && !module.is_empty()) {
        return Err(format!(
            "{of} ({effect}) has a module that is none: * is only what a module ends in, after \
             a name (Digest::*, a.*), and is every module one name further in"
        ));
    }
    if door.native
        && !(effect.starts_with("crypto.") || effect == "db" || effect == "random.secure")
    {
        return Err(format!(
            "{of} ({effect}) is native: only a door of crypto.*, random.secure or db is a \
             package that cannot be read"
        ));
    }
    if door.native && module.is_empty() {
        return Err(format!("{of} ({effect}) is native and names no package"));
    }
    if star && door.uses {
        return Err(format!(
            "{of} ({effect}) has * and uses: every name of a module is a door only where it is \
             called"
        ));
    }
    if door.writes && !door.uses {
        return Err(format!(
            "{of} ({effect}) has writes without uses: it is a mention that a value is put in"
        ));
    }
    if door.uses && (door.args.is_some() || door.mode.is_some() || door.typed) {
        return Err(format!(
            "{of} ({effect}) has uses with args, mode or typed, which are said of a call"
        ));
    }
    let mode = match door.mode {
        None => None,
        Some(mode) => {
            if !effect.starts_with("fs.") {
                return Err(format!(
                    "{of} ({effect}) has a mode: only a door of fs.read or fs.write is told \
                     apart by what it is handed"
                ));
            }
            let write = mode.write.trim().to_string();
            let name = mode.name.map(|name| name.trim().to_string());
            if write.is_empty() || write == "[]" || name.as_ref().is_some_and(String::is_empty) {
                return Err(format!(
                    "{of} ({effect}) has a mode that says nothing: write is what a string has \
                     when the call writes ([wax+]), and name a word"
                ));
            }
            Some(Mode {
                arg: mode.arg,
                name,
                write,
            })
        }
    };
    if door.typed
        && (module.is_empty()
            || one_further(&module).is_some()
            || names.iter().any(|name| dotted(name).split('.').count() < 2))
    {
        return Err(format!(
            "{of} ({effect}) is typed: each name is then a method of a type of one module \
             (Client.Do)"
        ));
    }
    Ok(Door {
        effect,
        module,
        names,
        uses: door.uses,
        native: door.native,
        args: door.args,
        mode,
        writes: door.writes,
        typed: door.typed,
        unsure: door.unsure,
    })
}

impl Effects {
    /// Reads an `effects.toml`: its doors, and what is wrong with it.
    /// A door that is wrong is left out and said; the rest stand. A
    /// file that cannot be read at all has no doors.
    #[must_use]
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let file: EffectsFile = match toml::from_str(text) {
            Ok(file) => file,
            Err(wrong) => return (Self::default(), vec![said(&wrong, text)]),
        };
        let mut doors = Vec::new();
        let mut problems = Vec::new();
        for door in file.doors {
            match checked(door) {
                Ok(door) => doors.push(door),
                Err(why) => problems.push(why),
            }
        }
        let mut loaders = Vec::new();
        for (runs, files) in [(false, file.loads), (true, file.runs)] {
            for loader in files {
                let names: Vec<String> = loader
                    .names
                    .iter()
                    .map(|name| name.trim().to_string())
                    .filter(|name| !name.is_empty())
                    .collect();
                if names.is_empty() {
                    problems.push(format!(
                        "what {} of {} has no names: it would find nothing",
                        if runs {
                            "runs text"
                        } else {
                            "takes a module in"
                        },
                        loader.module.trim()
                    ));
                    continue;
                }
                if runs && (loader.path || loader.arg != 0) {
                    problems.push(format!(
                        "what runs text of {} says `path` or `arg`: only what takes a module in has them",
                        loader.module.trim()
                    ));
                    continue;
                }
                loaders.push(Loader {
                    module: loader.module.trim().to_string(),
                    names,
                    runs,
                    path: loader.path,
                    arg: loader.arg,
                });
            }
        }
        (Self { doors, loaders }, problems)
    }
}

/// How a place was worked out to be a door.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectHow {
    /// The file imports the door, or the module it is in, and what is
    /// written starts with the name it imports it as.
    Import,
    /// It is one of the language's own names, which no file imports,
    /// and the file makes nothing of that name.
    Global,
    /// By a method's name alone, in a file that imports the module of
    /// the type that has the method ([`Door::typed`]): `client.Do`.
    /// Never sure.
    Name,
}

impl EffectHow {
    /// How a report writes it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::Global => "global",
            Self::Name => "name",
        }
    }
}

/// Where what says a place has its effect comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// A pack's boundary table (`effects.toml`).
    #[default]
    Table,
    /// A package read where it is installed, now (`crate::packages`).
    Read,
    /// The folder's `.drift/effects.lock`: what was read when it was
    /// written.
    Lock,
    /// An entry of the lock that a person wrote.
    Declared,
}

impl Origin {
    /// How a report writes it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Table => "table",
            Self::Read => "read",
            Self::Lock => "lock",
            Self::Declared => "declared",
        }
    }
}

fn yes() -> bool {
    true
}

/// A place in a file that has an effect: a call of a door, or a
/// mention of one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectSite {
    /// The effect: one of [`EFFECTS`].
    pub effect: String,
    /// The door's module, as its table writes it. Empty for one of
    /// the language's own names. Of a door of every module one name
    /// further in (`Digest::*`), the module it was.
    pub module: String,
    /// The door's name in that module, as the place was worked out to
    /// be: `urlopen`, `environ`, and under a table's `*` what was
    /// written after the module (`fernet.Fernet`).
    pub name: String,
    /// All of it, as bytes of the file: the whole call, or of a
    /// mention as much as names the door.
    pub bytes: Range<usize>,
    /// Where it is: what is called, or the mention.
    pub at: Place,
    /// The line it starts on, to show.
    pub text: String,
    /// Where `text` starts on the line, in UTF-16 units.
    pub indent: u32,
    /// Whether it is certain to be the door, with the effect said:
    /// worked out by the file's imports or as the language's own
    /// name. False where the file imports the name from more than one
    /// place, of which the door is one (`try: from Crypto.Cipher.DES
    /// import new as des`, and `except ImportError: from pydes import
    /// des`); where what decides between reading and writing is not
    /// written out (`open(path, mode)`, [`Door::mode`]); and where
    /// only a method's name says so ([`EffectHow::Name`]). Only a sure
    /// site can ever stop a commit.
    pub sure: bool,
    /// How it was worked out.
    pub how: EffectHow,
    /// Whether it is a call. False: a mention of a door whose mention
    /// is the effect.
    pub call: bool,
    /// Whether the door is a package that cannot be read
    /// ([`Door::native`]).
    pub native: bool,
    /// Where the door comes from: a pack's table, or what was read or
    /// recorded of a package the file imports.
    #[serde(default)]
    pub origin: Origin,
    /// Of a door that was read of a package: whether every call
    /// between the name and the runtime's door was worked out by an
    /// import or as the function's own, and none by a name alone.
    /// True of a table's door.
    #[serde(default = "yes")]
    pub certain: bool,
    /// Of a door read of a package, of an effect configuration is told
    /// by (`env`): every call on the way is certain, and the package
    /// uses what it read inside and does not hand it out of the name
    /// called (a debug switch). `certain` is then false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inside: bool,
    /// Of a door read of a package: whether a person confirmed its
    /// effect of that package in the folder's effects lock (its entry's
    /// `confirmed`, or a lock of layout 1, every effect of which
    /// recorded as certain counts as confirmed). By the effect's exact
    /// name. False of a table's door and of a declared one, which
    /// need none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
}

impl EffectSite {
    /// Whether the site counts as recorded: what may stop a commit,
    /// and what the ways of a capability count as sure. Only a lookup
    /// holds. It is sure to be the door, and either the door is in a
    /// pack's table (`certain`, as every such door is), or a person
    /// said what it does: declared it in the folder's effects lock, or
    /// confirmed of its package the effect the lock records it to
    /// reach certainly.
    ///
    /// What drift works out by reading a package's code is a
    /// suggestion, said and never blocking, until a person confirms
    /// it: read live (`Origin::Read`) it never holds, and recorded in
    /// the lock it holds only for an effect its package's entry
    /// confirms. A guess (an effect reached through a link by a name
    /// alone, `certain = false`) never holds even then: a person who
    /// knows what the name does declares it (`how = "declared"`), and
    /// what they declare holds, as theirs. Everything that asks
    /// whether a site counts asks this, and nothing works it out
    /// again.
    #[must_use]
    pub fn holds(&self) -> bool {
        self.sure
            && match self.origin {
                Origin::Table => self.certain,
                Origin::Declared => true,
                Origin::Lock => self.certain && self.confirmed,
                Origin::Read => false,
            }
    }

    /// Whether the site would hold if a person confirmed its effect
    /// of its package, recorded in the lock: sure, and certain or
    /// declared. What a claim of its package holds it to
    /// ([`crate::CarriedBy::holds`]), and what the gate says would
    /// block once confirmed.
    #[must_use]
    pub fn holds_once_confirmed(&self) -> bool {
        self.sure && (self.certain || self.origin == Origin::Declared)
    }

    /// Whether what the site does was read of a package, and holds
    /// only once confirmed: of the lock or read live, sure, certain,
    /// and not confirmed.
    #[must_use]
    pub fn awaits_confirmation(&self) -> bool {
        matches!(self.origin, Origin::Lock | Origin::Read)
            && self.holds_once_confirmed()
            && !self.holds()
    }
}

/// A chain of names written in a file that is not what a call calls,
/// or not only: `os.environ`, `environ`, `sys.stdout.write`. Kept of
/// a file only where it names a door whose mention is the effect.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Use {
    /// Whether the receiver is ambiguous even though its members match.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub uncertain: bool,
    /// The chain without space, expanded for a resolved type alias.
    pub written: String,
    /// All of it, as bytes of the file.
    pub bytes: Range<usize>,
    /// Whether a value is put in what it names, or in a part of that
    /// (`os.environ["X"] = v`, `process.env.X = "1"`), or it is
    /// deleted (`del os.environ["X"]`).
    #[serde(default)]
    pub put: bool,
    /// Whether it is the chain itself that a value is put in
    /// (`process.env.X = "1"`), and no part of it written after
    /// (`os.environ["X"] = v`).
    #[serde(default)]
    pub whole: bool,
    /// Where it is written: what is done with what it names
    /// ([`UseAs`]). What a mention of a door that is called is told
    /// by ([`Mention`]).
    #[serde(default, skip_serializing_if = "UseAs::is_value")]
    pub how: UseAs,
    /// A name looked up in it by a string written out, where one is:
    /// `"HTTPSConnection"` of `getattr(http.client, "HTTPSConnection")`,
    /// `get` of `https["get"]` and of `Net::HTTP.send(:get, uri)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// One name of a door, made ready.
#[derive(Clone, Debug)]
struct Named {
    effect: String,
    module: String,
    uses: bool,
    native: bool,
    args: Option<usize>,
    mode: Option<Mode>,
    writes: bool,
    unsure: bool,
}

/// What kind of place is asked about.
#[derive(Clone, Copy, Debug)]
enum Kind {
    /// A call, handed so many things: None where that cannot be told.
    Call { args: Option<usize> },
    /// A mention, and whether a value is put in it ([`Use::put`]).
    Use { put: bool },
    /// A door that is called, named and not called ([`Mention`]):
    /// whatever a call of it would be handed.
    Named,
}

impl Named {
    /// Whether it is a door of a place of `kind`.
    fn fits(&self, kind: Kind) -> bool {
        match kind {
            Kind::Call { args } => {
                !self.writes && self.args.is_none_or(|wanted| args == Some(wanted))
            }
            Kind::Use { put } => self.uses && self.writes == put,
            Kind::Named => !self.uses,
        }
    }
}

/// A pack's doors made ready to judge what a file writes.
#[derive(Clone, Debug, Default)]
pub(crate) struct Doors {
    /// By module and name together (`os.environ`, `os.path.exists`),
    /// and by the module alone for the name `default`: the doors of
    /// names a file imports. Of several, the one of the longest
    /// module first.
    imported: HashMap<String, Vec<Named>>,
    /// By name: the doors that are the language's own names.
    global: HashMap<String, Vec<Named>>,
    /// The doors of every module one name further in than a module
    /// (`Digest::*`), by that module and the door's name: the longest
    /// module first.
    further: Vec<(String, String, Named)>,
    /// The modules every name of which is a door, the longest first.
    /// One that ends in `.*` is every module one name further in.
    whole: Vec<(String, Named)>,
    /// The doors that are methods of a type, by the method's name:
    /// each with its name in the module (`Client.Do`).
    typed: HashMap<String, Vec<(String, Named)>>,
    /// The names of the object every global name is a member of too:
    /// `globalThis`, `window`.
    globals: Vec<String>,
    /// Whether any door is one by a mention.
    any_uses: bool,
    /// How a call is told to be one.
    told: Told,
    /// What a door can be named through, and not called ([`Mention`]).
    named: mentions::Named,
}

/// What says which door a call of one file is.
type Own<'a> = Box<dyn Fn(&Call, Kind) -> Option<Hit<'a>> + 'a>;

/// How a language's calls are told to be doors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Told {
    /// By what the file imports ([`Import`]), and as the language's
    /// own names.
    #[default]
    Imports,
    /// Rust: a path, written out by the file's `use`s (`rust`).
    Paths,
    /// Ruby: by what a call is sent to, as it is written (`ruby`).
    Receivers,
}

/// `written` with `::` as a dot: how a chain is told apart into its
/// names in every language.
fn dotted(written: &str) -> String {
    written.replace("::", ".")
}

fn word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80
}

/// What is written as a chain of names, without its space and with
/// one way of writing a dot: `os.environ.get`. None if it is not
/// names alone (`f(x).y`, `rows[0].get`).
fn chain(written: &str) -> Option<String> {
    let spaced: String = written.chars().filter(|c| !c.is_whitespace()).collect();
    let chain = dotted(&spaced.replace("?.", ".").replace("!.", "."));
    let right = !chain.is_empty()
        && chain
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(word));
    right.then_some(chain)
}

/// Whether `module`, as an import writes it, is a file of the
/// folder's by how it is written.
fn beside(module: &str) -> bool {
    module.starts_with(['.', '/', '~', '#']) || module.starts_with("@/")
}

/// What a chain was worked out to be.
enum Whose {
    /// Something the file imports: all of it written out from the
    /// module (`urllib.request.urlopen`), and how many of the chain's
    /// names the import stood for, and how many it stands for written
    /// out.
    Imported {
        full: String,
        short: usize,
        long: usize,
    },
    /// A name of a module whose names the file takes in bare (Go's
    /// `import . "os"`), if the file does not make the name itself:
    /// all of it written out from the module, and how many names the
    /// module is.
    Poured { full: String, long: usize },
    /// The folder's own, by how its import is written.
    Folder,
    /// Nothing the file imports: one of the language's own names, if
    /// the file does not make the name itself.
    Unbound,
}

/// Whose `chain` is, by `imports`: each thing it may be, and whether
/// the file says only one thing its name is. It says more than one
/// where it imports the name the chain starts with from more than one
/// place (`try: from a import f` and `except ImportError: from b
/// import f`).
fn whose(chain: &str, imports: &[Import]) -> (Vec<Whose>, bool) {
    let parts: Vec<&str> = chain.split('.').collect();
    // The import whose name in the file is the most of the chain's
    // start: `os.path` before `os`.
    let mut best: Vec<&Import> = Vec::new();
    let mut short = 0;
    for import in imports {
        let local = dotted(&import.local);
        let count = local.split('.').count();
        let starts = count <= parts.len() && local.split('.').eq(parts[..count].iter().copied());
        if starts && count > short {
            best.clear();
            short = count;
        }
        if starts && count == short {
            best.push(import);
        }
    }
    let one = |import: &Import| {
        if beside(&import.module) {
            return Whose::Folder;
        }
        let mut full = dotted(&import.module);
        if let Some(name) = &import.name {
            full.push('.');
            full.push_str(&dotted(name));
        }
        let long = full.split('.').count();
        for part in &parts[short..] {
            full.push('.');
            full.push_str(part);
        }
        Whose::Imported { full, short, long }
    };
    if !best.is_empty() {
        let sure = best.len() == 1;
        return (best.into_iter().map(one).collect(), sure);
    }
    // `import os.path` makes `os` a name too: what follows it is
    // written out already.
    let bound = imports.iter().any(|import| {
        import.name.is_none()
            && import.local == import.module
            && !beside(&import.module)
            && dotted(&import.module).split('.').next() == Some(parts[0])
    });
    if bound {
        let all = vec![Whose::Imported {
            full: chain.to_string(),
            short: 1,
            long: 1,
        }];
        return (all, true);
    }
    // Two modules taken in bare cannot both have the name: the
    // language refuses the file.
    let mut all = poured(chain, imports);
    all.push(Whose::Unbound);
    (all, true)
}

// ---- Go: a module whose names a file takes in bare ----

/// What a file knows a module by whose names it takes in bare: Go's
/// `import . "os"`.
pub(crate) const BARE: &str = ".";

/// `chain` as a name of each module `imports` takes in bare.
fn poured(chain: &str, imports: &[Import]) -> Vec<Whose> {
    imports
        .iter()
        .filter(|import| import.local == BARE && import.name.is_none() && !beside(&import.module))
        .map(|import| {
            let module = dotted(&import.module);
            Whose::Poured {
                long: module.split('.').count(),
                full: format!("{module}.{chain}"),
            }
        })
        .collect()
}

/// What a file knows the module at `path` by when it gives it no
/// name, in Go: the last part of the path, or the one before where
/// the last is a version (`math/rand/v2` is `rand`, `gopkg.in/yaml.v3`
/// is `yaml`, `github.com/mattn/go-sqlite3` is `sqlite3`). A package
/// may name itself otherwise; the standard library's do not.
pub(crate) fn last_part(path: &str) -> String {
    let version = |part: &str| {
        part.strip_prefix('v')
            .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
    };
    let mut parts = path.rsplit('/');
    let mut last = parts.next().unwrap_or(path);
    if version(last) {
        last = parts.next().unwrap_or(last);
    }
    if let Some((name, after)) = last.rsplit_once('.')
        && version(after)
    {
        last = name;
    }
    let last = last.strip_prefix("go-").unwrap_or(last);
    let last = last.strip_suffix("-go").unwrap_or(last);
    last.replace('-', "_")
}

/// Whether `function` is written as a method is in Go: with what it
/// is a method of before its name (`func (s *store) Open(...)`). A
/// bare call of the name is never a call of it.
fn has_receiver(text: &str, function: &Function) -> bool {
    text.get(function.bytes.clone()).is_some_and(|written| {
        written
            .strip_prefix("func")
            .is_some_and(|rest| rest.trim_start().starts_with('('))
    })
}

// ---- JavaScript: a module asked for where it is used ----

/// What `callee` comes to if it is written from a module asked for in
/// place: `require("fs").readFileSync` is `fs.readFileSync`. The name
/// written out from the module, and how many names the module is.
fn required(callee: &str) -> Option<(String, usize)> {
    let spaced: String = callee.chars().filter(|c| !c.is_whitespace()).collect();
    let rest = spaced.strip_prefix("require(")?;
    let quote = rest
        .chars()
        .next()
        .filter(|c| matches!(c, '"' | '\'' | '`'))?;
    let (module, rest) = rest[1..].split_once(quote)?;
    let names = chain(rest.strip_prefix(")")?.strip_prefix('.')?)?;
    if module.is_empty() || beside(module) || module.contains(['$', '\\']) {
        return None;
    }
    let module = dotted(module);
    Some((format!("{module}.{names}"), module.split('.').count()))
}

/// `full`, a name written out from its module, as each way the module
/// may be a door's: as it is written, and a built-in of Node's asked
/// for as `node:fs` as `fs` too. A door that says `node:` itself
/// (`node:sqlite`) is one only for a module written so.
fn spellings(full: &str) -> impl Iterator<Item = &str> {
    std::iter::once(full).chain(full.strip_prefix("node:"))
}

// ---- Python: a method of a class ----

/// Whether `function`, called `name`, is written as a method of a
/// class is in Python: handed `self` or `cls` first. A bare call of
/// the name is never a call of it.
fn handed_itself(text: &str, function: &Function, name: &str) -> bool {
    let Some(written) = text.get(function.bytes.clone()) else {
        return false;
    };
    let written = written.trim_start();
    let written = written
        .strip_prefix("async ")
        .unwrap_or(written)
        .trim_start();
    let Some(rest) = written.strip_prefix("def ") else {
        return false;
    };
    let Some(rest) = rest.trim_start().strip_prefix(name) else {
        return false;
    };
    let Some(rest) = rest.trim_start().strip_prefix('(') else {
        return false;
    };
    let first: String = rest
        .trim_start()
        .bytes()
        .take_while(|byte| word(*byte))
        .map(char::from)
        .collect();
    first == "self" || first == "cls"
}

/// What a file says, for judging whose a name is.
pub(crate) struct Written<'a> {
    pub layout: &'a crate::Layout,
    pub functions: &'a [Function],
    pub imports: &'a [Import],
    pub text: &'a str,
    /// What the file says of its names, if it is Rust and that was
    /// read with its tree (`crate::rust_names`): read from the text
    /// where it was not.
    pub said: Option<&'a crate::rust_names::Said>,
}

impl Written<'_> {
    fn local_target(&self, name: &str, at: usize) -> bool {
        self.layout
            .local_targets
            .iter()
            .any(|(scope, local)| local == name && scope.contains(&at))
    }

    /// Whether `name`, written at byte `at`, is a name the file makes
    /// itself: a function it defines, something it is handed or puts
    /// a value in.
    fn made_here(&self, name: &str, at: usize) -> bool {
        if self.local_target(name, at) {
            return true;
        }
        let method = |function: &Function| {
            function.name == name
                && (handed_itself(self.text, function, name) || has_receiver(self.text, function))
        };
        let methods: Vec<Function>;
        let functions = if self.functions.iter().any(method) {
            methods = self
                .functions
                .iter()
                .map(|function| {
                    let mut function = function.clone();
                    if method(&function) {
                        function.name.clear();
                    }
                    function
                })
                .collect();
            &methods[..]
        } else {
            self.functions
        };
        own::made_here(name, at, functions, &[], self.text)
    }

    /// Whether `name`, written at byte `at`, is what a function round
    /// it is handed: `def wait(time): time.sleep(1)`.
    fn handed(&self, name: &str, at: usize) -> bool {
        self.functions.iter().any(|function| {
            function.bytes.start <= at
                && at < function.bytes.end
                && own::handed(self.text, &function.bytes, name)
        })
    }

    /// Whether `name`, written at byte `at`, is declared before it in
    /// a function round it, as a name of the function's own: `http :=
    /// client()`, `http, err := dial()`, `const fs = fake()`. A name
    /// declared to be what a module hands over (`const fs =
    /// require("fs")`) is the module still.
    fn declared(&self, name: &str, at: usize) -> bool {
        if self.local_target(name, at) {
            return true;
        }
        self.functions
            .iter()
            .filter(|function| function.bytes.start <= at && at < function.bytes.end)
            .filter_map(|function| self.text.get(function.bytes.start..at))
            .any(|before| before.lines().any(|line| declares(line, name)))
    }
}

/// Whether `line` declares `name`: `name := ...`, `a, name := ...`,
/// `var name`, `let name`, `const name`.
fn declares(line: &str, name: &str) -> bool {
    if !line.contains(name) || line.contains("require(") || line.contains("import(") {
        return false;
    }
    let line = line.trim_start();
    if let Some(put) = line.find(":=") {
        let names = &line[..put];
        let names = names.rsplit([';', '{', '(']).next().unwrap_or(names);
        let names = ["if ", "for ", "switch ", "else if "]
            .iter()
            .find_map(|lead| names.trim_start().strip_prefix(lead))
            .unwrap_or(names);
        if names.split(',').any(|had| had.trim() == name) {
            return true;
        }
    }
    ["var ", "let ", "const "].iter().any(|lead| {
        line.strip_prefix(lead)
            .and_then(|rest| rest.trim_start().strip_prefix(name))
            .is_some_and(|rest| !rest.starts_with(|next: char| word(next as u8) && next.is_ascii()))
    })
}

/// A door found for what is written: its name ready, the module and
/// the name in it the place has, how many of the chain's names name
/// the door (None: all of them), and how it was worked out.
struct Hit<'a> {
    door: &'a Named,
    module: String,
    name: String,
    names: Option<usize>,
    how: EffectHow,
    /// Whether the file says only one thing the name can be.
    sure: bool,
}

impl Doors {
    /// `doors` made ready, with `globals` the names of the object
    /// every global name is a member of.
    pub(crate) fn new(doors: &[Door], loaders: &[Loader], globals: &[String]) -> Self {
        let mut ready = Self {
            globals: globals.to_vec(),
            named: mentions::Named::new(doors, loaders),
            ..Self::default()
        };
        for door in doors {
            let named = Named {
                effect: door.effect.clone(),
                module: door.module.clone(),
                uses: door.uses,
                native: door.native,
                args: door.args,
                mode: door.mode.clone(),
                writes: door.writes,
                unsure: door.unsure,
            };
            ready.any_uses |= door.uses;
            let module = dotted(&door.module);
            let further = one_further(&module);
            for name in &door.names {
                let name = dotted(name);
                if door.typed {
                    let method = name.rsplit('.').next().unwrap_or(&name).to_string();
                    let methods = ready.typed.entry(method).or_default();
                    methods.push((name, named.clone()));
                } else if name == "*" {
                    ready.whole.push((module.clone(), named.clone()));
                } else if module.is_empty() {
                    ready.global.entry(name).or_default().push(named.clone());
                } else if let Some(module) = further {
                    ready
                        .further
                        .push((module.to_string(), name, named.clone()));
                } else {
                    if name == DEFAULT {
                        let itself = ready.imported.entry(module.clone()).or_default();
                        itself.push(named.clone());
                    }
                    ready
                        .imported
                        .entry(format!("{module}.{name}"))
                        .or_default()
                        .push(named.clone());
                }
            }
        }
        // The longer module before the shorter, and otherwise as the
        // table has them.
        for doors in ready.imported.values_mut() {
            doors.sort_by_key(|named| std::cmp::Reverse(named.module.len()));
        }
        ready
            .further
            .sort_by_key(|(module, _, _)| std::cmp::Reverse(module.len()));
        ready
            .whole
            .sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
        ready
    }

    /// These doors, for files of the language whose pack is
    /// `language`: a call in Rust or in Ruby is told to be a door in
    /// that language's own way.
    #[must_use]
    pub(crate) fn told_as(mut self, language: &str) -> Self {
        self.told = match language {
            "rust" => Told::Paths,
            "ruby" => Told::Receivers,
            _ => Told::Imports,
        };
        self
    }

    /// What says which door a call in the file that is `written` is,
    /// where that is not told by imports. None where it is.
    fn own<'a>(&'a self, written: &'a Written<'a>) -> Option<Own<'a>> {
        match self.told {
            Told::Imports => None,
            Told::Paths => {
                let file = rust::File::default();
                Some(Box::new(move |call, kind| {
                    file.hit(self, call, kind, written)
                }))
            }
            Told::Receivers => {
                let file = ruby::File::new(written);
                Some(Box::new(move |call, kind| {
                    file.hit(self, call, kind, written)
                }))
            }
        }
    }

    /// Whether there is no door at all.
    pub(crate) fn is_empty(&self) -> bool {
        self.imported.is_empty()
            && self.global.is_empty()
            && self.whole.is_empty()
            && self.further.is_empty()
            && self.typed.is_empty()
    }

    /// The door that `full`, a name written out from its module, is
    /// by its name, for a place of `kind`: with the module and the
    /// name the place has. A name written out in a table before one
    /// of every module one name further in.
    fn by_name(&self, full: &str, kind: Kind) -> Option<(&Named, String, String)> {
        if let Some(named) = self
            .imported
            .get(full)
            .and_then(|doors| doors.iter().find(|named| named.fits(kind)))
        {
            let module = dotted(&named.module);
            let name = full
                .get(module.len() + 1..)
                .filter(|name| !name.is_empty())
                .unwrap_or(DEFAULT);
            return Some((named, named.module.clone(), name.to_string()));
        }
        self.further.iter().find_map(|(module, name, named)| {
            let rest = full.strip_prefix(module.as_str())?.strip_prefix('.')?;
            let (one, written) = rest.split_once('.')?;
            (written == name && named.fits(kind)).then(|| {
                let said = one_further(&named.module).unwrap_or(&named.module);
                let between = if named.module.ends_with("::*") {
                    "::"
                } else {
                    "."
                };
                (named, format!("{said}{between}{one}"), name.clone())
            })
        })
    }

    /// The door of a module every name of which is one, that `full`
    /// is a name of, for a place of `kind`: with the module and the
    /// name the place has.
    fn of_whole(&self, full: &str, kind: Kind) -> Option<(&Named, String, String)> {
        self.whole.iter().find_map(|(module, named)| {
            if !named.fits(kind) {
                return None;
            }
            let Some(inner) = one_further(module) else {
                let name = full.strip_prefix(module.as_str())?.strip_prefix('.')?;
                return Some((named, named.module.clone(), name.to_string()));
            };
            let rest = full.strip_prefix(inner)?.strip_prefix('.')?;
            let (one, name) = rest.split_once('.')?;
            let said = one_further(&named.module).unwrap_or(&named.module);
            let between = if named.module.ends_with("::*") {
                "::"
            } else {
                "."
            };
            Some((named, format!("{said}{between}{one}"), name.to_string()))
        })
    }

    /// The door that `full` is, a name written out from its module in
    /// a language that says what is called its own way (Rust's paths,
    /// what a call is sent to in Ruby), for a place of `kind`: with
    /// the module and the name the place has.
    fn sent(&self, full: &str, kind: Kind) -> Option<(&Named, String, String)> {
        self.by_name(full, kind)
            .or_else(|| self.of_whole(full, kind))
    }

    /// The door `chain`, written at byte `at`, is, for a place of
    /// `kind`: all of it if that is a call (a call is of the door
    /// itself), or its start if it is a mention. `written` is None
    /// where only the imports are known: a name of the language's own
    /// is then taken to be nobody else's.
    fn hit(
        &self,
        chain: &str,
        at: usize,
        kind: Kind,
        imports: &[Import],
        written: Option<&Written<'_>>,
    ) -> Option<Hit<'_>> {
        let (all, sure) = whose(chain, imports);
        let unbound = matches!(all.last(), Some(Whose::Unbound));
        all.into_iter()
            .find_map(|one| self.hit_one(chain, one, at, kind, written))
            .or_else(|| {
                unbound
                    .then(|| self.of_the_global(chain, at, kind, written))
                    .flatten()
            })
            .map(|hit| Hit {
                sure: sure && hit.sure,
                ..hit
            })
    }

    /// [`Doors::hit`], of a chain no import says anything of that
    /// starts with a name of the object every global name is a member
    /// of: `globalThis.fetch` is `fetch`, and nobody else's, whatever
    /// the file calls `fetch`.
    fn of_the_global(
        &self,
        chain: &str,
        at: usize,
        kind: Kind,
        written: Option<&Written<'_>>,
    ) -> Option<Hit<'_>> {
        let (head, rest) = chain.split_once('.')?;
        if !self.globals.iter().any(|global| global == head)
            || written.is_some_and(|written| written.made_here(head, at))
        {
            return None;
        }
        let hit = self.global_hit(rest, kind)?;
        Some(Hit {
            names: hit.names.map(|names| names + 1),
            ..hit
        })
    }

    /// The door among the language's own names that `chain` is, for a
    /// place of `kind`.
    fn global_hit(&self, chain: &str, kind: Kind) -> Option<Hit<'_>> {
        let fit = |name: &str| {
            self.global
                .get(name)
                .and_then(|doors| doors.iter().find(|named| named.fits(kind)))
        };
        let (named, name, names) = match kind {
            Kind::Call { .. } => (fit(chain)?, chain, None),
            Kind::Use { .. } | Kind::Named => {
                // The most of it that is a door.
                let mut end = chain.len();
                loop {
                    let start = &chain[..end];
                    if let Some(named) = fit(start) {
                        break (named, start, Some(start.split('.').count()));
                    }
                    end = start.rfind('.')?;
                }
            }
        };
        Some(Hit {
            door: named,
            module: String::new(),
            name: name.to_string(),
            names,
            how: EffectHow::Global,
            sure: true,
        })
    }

    /// The door that `full`, a name written out from the module the
    /// file imports, is, for a place of `kind`. The import stood for
    /// `short` of the names written, and stands for `long` written
    /// out.
    fn imported_hit(&self, full: &str, short: usize, long: usize, kind: Kind) -> Option<Hit<'_>> {
        let how = EffectHow::Import;
        if matches!(kind, Kind::Use { .. } | Kind::Named) {
            // A name of a module every name of which is a door, all
            // of it.
            if matches!(kind, Kind::Named)
                && self.by_name(full, kind).is_none()
                && let Some((named, module, name)) = self.of_whole(full, kind)
            {
                return Some(Hit {
                    door: named,
                    module,
                    name,
                    names: None,
                    how,
                    sure: true,
                });
            }
            // The most of it that is a door: `os.environ` of
            // `os.environ.get`.
            let mut end = full.len();
            loop {
                let start = &full[..end];
                if let Some((named, module, name)) = self.by_name(start, kind) {
                    // How many of the names written name it: the
                    // import stands for `long` of them.
                    let count = start.split('.').count();
                    let names = (count >= long).then(|| count - long + short);
                    return Some(Hit {
                        door: named,
                        module,
                        name,
                        names,
                        how,
                        sure: true,
                    });
                }
                end = start.rfind('.')?;
            }
        }
        let (named, module, name) = self
            .by_name(full, kind)
            .or_else(|| self.of_whole(full, kind))?;
        Some(Hit {
            door: named,
            module,
            name,
            names: None,
            how,
            sure: true,
        })
    }

    /// [`Doors::hit`], of one thing the chain may be.
    fn hit_one(
        &self,
        chain: &str,
        whose: Whose,
        at: usize,
        kind: Kind,
        written: Option<&Written<'_>>,
    ) -> Option<Hit<'_>> {
        let head = chain.split('.').next().unwrap_or(chain);
        match whose {
            Whose::Folder => None,
            Whose::Imported { full, short, long } => {
                let hit =
                    spellings(&full).find_map(|full| self.imported_hit(full, short, long, kind))?;
                if written
                    .is_some_and(|written| written.handed(head, at) || written.declared(head, at))
                {
                    return None;
                }
                Some(hit)
            }
            Whose::Poured { full, long } => {
                let hit =
                    spellings(&full).find_map(|full| self.imported_hit(full, 0, long, kind))?;
                if written.is_some_and(|written| written.made_here(head, at)) {
                    return None;
                }
                Some(hit)
            }
            Whose::Unbound => {
                let hit = self.global_hit(chain, kind)?;
                // Ruby constant bindings are read from the tree below. A
                // string mentioning an assignment cannot hide a global.
                let ruby_env = self.told == Told::Receivers
                    && head == "ENV"
                    && matches!(kind, Kind::Use { .. });
                if !ruby_env && written.is_some_and(|written| written.made_here(head, at)) {
                    return None;
                }
                Some(hit)
            }
        }
    }

    /// The door that the call of `callee`, written at byte `at` and
    /// handed `args` things, is by a module it asks for in place:
    /// `require("fs").readFileSync(path)`.
    fn required_hit(
        &self,
        callee: &str,
        at: usize,
        kind: Kind,
        written: &Written<'_>,
    ) -> Option<Hit<'_>> {
        let (full, long) = required(callee)?;
        if written.made_here("require", at) {
            return None;
        }
        spellings(&full).find_map(|full| self.imported_hit(full, 0, long, kind))
    }

    /// The door that a call of `callee` may be by the name of the
    /// method it calls alone ([`Door::typed`]): a method of a type of
    /// a module the file imports, called on anything. Never sure.
    fn typed_hit(&self, callee: &str, imports: &[Import]) -> Option<Hit<'_>> {
        if self.typed.is_empty() {
            return None;
        }
        let spaced: String = callee.chars().filter(|c| !c.is_whitespace()).collect();
        let (on, method) = spaced.rsplit_once('.')?;
        if on.is_empty() || method.is_empty() || !method.bytes().all(word) {
            return None;
        }
        // A name of a package is no method of a value.
        if imports.iter().any(|import| import.local == on) {
            return None;
        }
        let (name, named) = self.typed.get(method)?.iter().find(|(_, named)| {
            imports
                .iter()
                .any(|import| import.module == named.module && import.local != "_")
        })?;
        Some(Hit {
            door: named,
            module: named.module.clone(),
            name: name.clone(),
            names: None,
            how: EffectHow::Name,
            sure: false,
        })
    }

    /// Whether `used`, a chain of names in a file with `imports`, may
    /// be a mention of a door: what a scan keeps of a file.
    pub(crate) fn mentions(&self, used: &Use, imports: &[Import]) -> bool {
        self.any_uses && self.mention(used, imports, None).is_some()
    }

    /// The door `used` is a mention of. One a value is put in is a
    /// door that says so (`writes`); where no door does, a part of it
    /// that a value is put in (`os.environ["X"] = v`) is the mention
    /// it would be without, and a chain a value is itself put in is
    /// none.
    fn mention(
        &self,
        used: &Use,
        imports: &[Import],
        written: Option<&Written<'_>>,
    ) -> Option<Hit<'_>> {
        let chain = chain(&used.written)?;
        let hit = |put: bool| {
            self.hit(
                &chain,
                used.bytes.start,
                Kind::Use { put },
                imports,
                written,
            )
        };
        if !used.put {
            return hit(false);
        }
        hit(true).or_else(|| (!used.whole).then(|| hit(false)).flatten())
    }

    /// The effect sites among `calls`, `macros` (calls of macros) and
    /// `uses`, in the order of the file. `place` says where bytes are,
    /// and `shown` what the line a place starts on is shown as, and
    /// its indent.
    pub(crate) fn sites(
        &self,
        calls: &[Call],
        macros: &[Call],
        uses: &[Use],
        written: &Written<'_>,
        place: &dyn Fn(&Range<usize>) -> Place,
        shown: &dyn Fn(u32) -> (String, u32),
    ) -> Vec<EffectSite> {
        if self.is_empty() {
            return Vec::new();
        }
        let site = |hit: Hit<'_>, effect: Option<&str>, bytes: Range<usize>, at: Place, call| {
            let (text, indent) = shown(at.line);
            EffectSite {
                effect: effect.unwrap_or(&hit.door.effect).to_string(),
                module: hit.module,
                name: hit.name,
                bytes,
                at,
                text,
                indent,
                sure: hit.sure,
                how: hit.how,
                call,
                native: hit.door.native,
                origin: Origin::Table,
                certain: true,
                inside: false,
                confirmed: false,
            }
        };
        let mut found: Vec<EffectSite> = Vec::new();
        let own = self.own(written);
        for call in calls.iter().chain(macros) {
            let handed = written
                .text
                .get(call.arguments.clone())
                .and_then(handed_apart);
            let kind = Kind::Call {
                args: handed
                    .as_ref()
                    .filter(|handed| !handed.iter().any(|piece| spread(piece)))
                    .map(Vec::len),
            };
            let at = call.bytes.start;
            use crate::bindings::Binding;
            let hit = match written.layout.bindings.get(&at) {
                Some(Binding::Local) => continue,
                Some(Binding::Direct(name)) => self.global_hit(name, kind),
                Some(Binding::Possible(name)) => self.global_hit(name, kind).map(|mut hit| {
                    hit.sure = false;
                    hit
                }),
                None => match &own {
                    Some(own) => own(call, kind),
                    None => chain(&call.callee)
                        .and_then(|chain| {
                            self.hit(&chain, at, kind, written.imports, Some(written))
                        })
                        .or_else(|| self.required_hit(&call.callee, at, kind, written))
                        .or_else(|| self.typed_hit(&call.callee, written.imports)),
                },
            };
            let Some(mut hit) = hit else {
                continue;
            };
            if hit.door.effect == "stream" && matches!(hit.module.as_str(), "" | "builtins") {
                use crate::python_output::Output;
                match written.layout.python_output.get(&at) {
                    Some(Output::Silent) => continue,
                    Some(Output::Unknown) => hit.sure = false,
                    None => {}
                }
            }
            // Which of reading and writing it is, where what it is
            // handed says.
            let effect = hit.door.mode.as_ref().and_then(|mode| {
                match handed.as_deref().and_then(|handed| writes(mode, handed)) {
                    Some(true) => Some("fs.write"),
                    Some(false) => Some("fs.read"),
                    None => {
                        hit.sure = false;
                        None
                    }
                }
            });
            // A door that may be another effect by what is done after
            // it is never sure.
            if hit.door.unsure {
                hit.sure = false;
            }
            found.push(site(hit, effect, call.bytes.clone(), call.at, true));
        }
        let called = found.len();
        for used in uses {
            // What an import holds is no mention.
            if used.how == UseAs::Import {
                continue;
            }
            // A call found already is the one place.
            if found[..called]
                .iter()
                .any(|site| site.bytes.start == used.bytes.start)
            {
                continue;
            }
            let Some(mut hit) = self.mention(used, written.imports, Some(written)) else {
                continue;
            };
            if hit.door.unsure || used.uncertain {
                hit.sure = false;
            }
            if hit.name == "ENV"
                && used.written == "ENV"
                && written.text.get(used.bytes.clone()) == Some("ENV")
                && !written
                    .text
                    .get(..used.bytes.start)
                    .is_some_and(|before| before.ends_with("::"))
                && let Some(binding) = written.layout.ruby_environment.iter().rev().find(|entry| {
                    entry.binding == used.bytes || entry.scope.contains(&used.bytes.start)
                })
            {
                if binding.binding == used.bytes || binding.global == Some(false) {
                    continue;
                }
                hit.sure &= binding.global == Some(true);
            }
            // As much of it as names the door, where that can be
            // told: what is written has no space in it.
            let mut bytes = used.bytes.clone();
            let text = written.text.get(bytes.clone()).unwrap_or_default();
            if let Some(names) = hit.names
                && !text.contains("::")
                && text.bytes().all(|byte| word(byte) || byte == b'.')
            {
                let end: usize = text
                    .split('.')
                    .take(names)
                    .map(|part| part.len() + 1)
                    .sum::<usize>()
                    .saturating_sub(1);
                bytes.end = bytes.start + end.min(text.len());
            }
            let at = place(&bytes);
            found.push(site(hit, None, bytes, at, false));
        }
        found.sort_by_key(|site| (site.bytes.start, std::cmp::Reverse(site.bytes.end)));
        found
    }
}

/// What a call of `callee`, written at byte `at`, is a call of by
/// what the file imports from outside the folder, written out from
/// its module (`requests.get` for `get` after `from requests import
/// get`): each thing it may be, and whether the file says only one.
/// None where no import says: a name of the folder's own, one a
/// function round the call is handed or declares, or what is no chain
/// of names.
pub(crate) fn imported_name(
    callee: &str,
    at: usize,
    written: &Written<'_>,
) -> Option<(Vec<String>, bool)> {
    let chain = chain(callee)?;
    let head = chain.split('.').next().unwrap_or(&chain);
    if written.handed(head, at) || written.declared(head, at) {
        return None;
    }
    let (all, sure) = whose(&chain, written.imports);
    let full: Vec<String> = all
        .into_iter()
        .filter_map(|one| match one {
            Whose::Imported { full, .. } => Some(full),
            _ => None,
        })
        .collect();
    (!full.is_empty()).then_some((full, sure))
}

// ---- What a call is handed ----

/// Where the bracket that opens at `open` of `text` closes: the byte
/// after it. Strings are stepped over.
fn closes(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let (mut depth, mut index) = (0_usize, open);
    while index < bytes.len() {
        match bytes[index] {
            quote @ (b'"' | b'\'' | b'`') => {
                index += 1;
                while index < bytes.len() && bytes[index] != quote {
                    index += 1 + usize::from(bytes[index] == b'\\');
                }
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

/// Each thing a call is handed, where they can be told apart:
/// `text` is what follows what is called (`(path, "w")`, and a block
/// after it, or a type's own brackets before it). Empty for a call
/// handed nothing, or written with no brackets and nothing after it
/// (`new Date`). None where they cannot be told apart.
fn handed_apart(text: &str) -> Option<Vec<&str>> {
    let mut text = text.trim();
    if text.is_empty() {
        return Some(Vec::new());
    }
    // What a type is handed: `new Map<string, Date>()`.
    if text.starts_with('<') {
        let mut depth = 0_usize;
        let close = text.bytes().position(|byte| {
            depth += usize::from(byte == b'<');
            depth -= usize::from(byte == b'>' && depth > 0);
            depth == 0
        })?;
        text = text[close + 1..].trim_start();
    }
    if !text.starts_with('(') {
        return None;
    }
    let inside = &text[..closes(text, 0)?];
    let (pieces, apart) = link::pieces(inside);
    apart.then(|| {
        pieces
            .into_iter()
            .map(|piece| inside[piece].trim())
            .collect()
    })
}

/// Whether `piece`, one thing a call is handed, is any number of
/// things spread out: `*parts`, `...parts`.
fn spread(piece: &str) -> bool {
    piece.starts_with('*') || piece.starts_with("...")
}

/// What `piece` is if it is a string written out in full, with
/// nothing put in it: `"w"`, `'rb'`.
fn written_out(piece: &str) -> Option<&str> {
    let piece = piece
        .trim()
        .trim_start_matches(['r', 'R', 'u', 'U', 'b', 'B']);
    let quote = piece
        .chars()
        .next()
        .filter(|c| matches!(c, '"' | '\'' | '`'))?;
    let inside = piece.get(1..)?.strip_suffix(quote)?;
    (!inside.contains(quote) && !inside.contains("${") && !inside.contains("#{")).then_some(inside)
}

/// Whether a call handed `handed` writes, by `mode`: None where what
/// decides it is not a string written out, so that it cannot be told.
/// A call not handed it at all reads.
fn writes(mode: &Mode, handed: &[&str]) -> Option<bool> {
    fn by_name<'a>(mode: &Mode, piece: &'a str) -> Option<&'a str> {
        let rest = piece.strip_prefix(mode.name.as_deref()?)?.trim_start();
        let rest = rest.strip_prefix(['=', ':'])?;
        (!rest.starts_with('=')).then(|| rest.trim_start())
    }
    let counted = || {
        let piece = handed.get(mode.arg)?;
        handed[..=mode.arg]
            .iter()
            .all(|piece| !link::placed(piece))
            .then_some(*piece)
    };
    let Some(said) = handed
        .iter()
        .find_map(|piece| by_name(mode, piece))
        .or_else(counted)
    else {
        // Not handed it, unless what it is handed is spread out.
        return (!handed.iter().any(|piece| spread(piece))).then_some(false);
    };
    // A function is no mode: `fs.open(path, (err, fd) => ...)`.
    if said.contains("=>") || said.starts_with("function") {
        return Some(false);
    }
    let inside = written_out(said)?;
    Some(
        match mode
            .write
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            Some(any) => inside.contains(|c: char| any.contains(c)),
            None => inside.contains(&mode.write),
        },
    )
}

// ---- What a scan keeps of a file's mentions ----

/// Whether a value is put in what was written just before `after`, a
/// chain of names or a part of it: and whether it is put in the chain
/// itself.
fn put_in(after: &str) -> (bool, bool) {
    let assigned = |rest: &str| {
        let rest = ["||", "&&", "??", "+", "-", "*", "/", "%", "|", "&", "^"]
            .iter()
            .find_map(|lead| rest.strip_prefix(lead))
            .unwrap_or(rest);
        rest.starts_with('=') && !["==", "=>", "=~"].iter().any(|not| rest.starts_with(not))
    };
    let mut rest = after.trim_start_matches([' ', '\t']);
    if assigned(rest) {
        return (true, true);
    }
    let mut part = false;
    while rest.starts_with('[') {
        let Some(close) = closes(rest, 0) else {
            return (false, false);
        };
        rest = rest[close..].trim_start_matches([' ', '\t']);
        part = true;
    }
    (part && assigned(rest), false)
}

/// The chains among `captured`, places a catalog's `uses` query found
/// in a file whose text is `text`, that may be mentions of a door of
/// `doors`: the longest of those that start in one place, and none
/// that is inside one of `skipped` (an import).
pub(crate) fn uses(
    doors: &Doors,
    mut captured: Vec<Range<usize>>,
    marked: &Marked,
    imports: &[Import],
    text: &str,
) -> Vec<Use> {
    let skipped = &marked.skipped;
    captured.sort_by_key(|bytes| (bytes.start, std::cmp::Reverse(bytes.end)));
    captured.dedup();
    let mut found: Vec<Use> = Vec::new();
    let mut judged: Option<usize> = None;
    let mut covered: Option<Range<usize>> = None;
    for bytes in captured {
        // The longest chain that starts in one place is the one
        // judged, whether or not it is kept.
        if bytes.len() > MOST_USE_BYTES || judged == Some(bytes.start) {
            continue;
        }
        // What an import holds is no mention of a door whose mention
        // is its effect; it is where a door is imported by name.
        let imported = skipped
            .iter()
            .any(|skip| skip.start <= bytes.start && bytes.end <= skip.end);
        let (Some(before), Some(after), Some(written)) = (
            text.get(..bytes.start),
            text.get(bytes.end..),
            text.get(bytes.clone()),
        ) else {
            continue;
        };
        // A name after a dot is a part of something else; one spread
        // out (`...process.env`) is itself. A dot that ends the line
        // before is one only where that line is no comment.
        let same = before.trim_end_matches([' ', '\t']);
        let starts_line = same.is_empty() || same.ends_with('\n');
        let before = before.trim_end();
        if before.ends_with('.') && !before.ends_with("...") {
            let line = before.rsplit('\n').next().unwrap_or(before);
            let comment =
                line.contains('#') || line.contains("//") || line.trim_start().starts_with('*');
            if !starts_line || !comment {
                continue;
            }
        }
        // A name said from the top (`::Net::HTTP`) is the name.
        let Some(written) = chain(written.trim_start().trim_start_matches("::")) else {
            continue;
        };
        // The name after the `::` a name said from the top starts
        // with is that name, judged already.
        if before.ends_with("::")
            && covered.as_ref().is_some_and(|had: &Range<usize>| {
                had.start + 2 == bytes.start && bytes.end <= had.end
            })
        {
            continue;
        }
        judged = Some(bytes.start);
        covered = Some(bytes.clone());
        // One that a value is put in, or that is deleted, is not
        // read.
        let mut near = after.len().min(MOST_USE_BYTES);
        while !after.is_char_boundary(near) {
            near -= 1;
        }
        let (mut put, whole) = put_in(&after[..near]);
        put |= ["del", "delete"].iter().any(|word_| {
            before.strip_suffix(word_).is_some_and(|rest| {
                rest.is_empty() || !rest.ends_with(|c: char| c.is_ascii() && word(c as u8))
            })
        });
        // What declares the name where it is written is no mention of
        // what it was: `time := took()`, `a, http := dial()`.
        let line_start = before.rfind('\n').map_or(0, |at| at + 1);
        let line_end = after.find('\n').map_or(text.len(), |at| bytes.end + at);
        let declared = text
            .get(line_start..line_end)
            .is_some_and(|line| !written.contains('.') && declares(line, &written));
        let (how, key) = marked.how(
            &bytes,
            imported,
            before.strip_suffix("::").map_or(before, str::trim_end),
            after,
            mentions::Placed {
                put: (put && whole) || declared,
                starts_line,
            },
        );
        let used = Use {
            uncertain: false,
            written,
            bytes,
            put,
            whole,
            how,
            key,
        };
        if (!imported && doors.mentions(&used, imports)) || doors.may_name(&used, imports) {
            found.push(used);
        }
    }
    found
}
