//! Effect summaries: what each function of a folder reaches through
//! the functions it calls.
//!
//! A file's effect sites ([`crate::EffectSite`]) say what a function
//! does itself. A function has, besides, the effects of what it
//! calls: [`summaries`] takes them up the call graph a look follows
//! (`crate::graph`: imports, a language server's answers, then
//! names), and says for every function each effect it reaches, how
//! many calls away the door is, the chain of calls that gets there,
//! and whether every link of the chain is sure.
//!
//! **Whose a place is.** The places are the folder's functions that
//! have a name, and the top of each file ([`Scope`]). A call or an
//! effect site belongs to the innermost function with a name that it
//! is written in, and to the top of its file if it is in none: what a
//! lambda or a closure does, the function it is written in does. A
//! function with a name written inside another is a place of its own,
//! and the outer one reaches what it does only by calling it.
//!
//! **Sure.** An effect is sure for a function when there is a chain
//! from it to a door, no longer than the depth kept, in which every
//! call is sure and the door's site is. A call is sure when
//!
//! - a language server said what it reaches, and that is one function;
//! - or the file's imports say (`from app.client import get`,
//!   `client.get(...)` of a module), the name is imported once, by a
//!   path that names the file and not by a single name that only ends
//!   its path, and the file has one function of the name, which is no
//!   method;
//! - or it is a bare name (`fetch(url)`) and the calling file has one
//!   function of that name, which is no method, and the name is
//!   nothing the calling function is handed and nothing the file puts
//!   a value in;
//! - or it is a call on the function's own (`self.run()`, `this.run()`,
//!   `cls.run()`, `Self::run()`), and the calling file has one function
//!   of the name, a method written in what the caller is written in.
//!
//! Ruby keeps what is called as the method's name alone, so what a
//! call is sent to is read from before it: one sent to anything but
//! `self` is to a value, and never sure; one sent to nothing from a
//! method is to a method of the same class of the same kind (`def
//! self.` or not), as one sent to `self` is.
//!
//! Everything else a look would follow is followed and is not sure: a
//! name matched in another file, a name several functions have, a
//! method of a value (`worker.fetch()`). A site is sure as its file
//! said ([`crate::EffectSite::sure`]), unless the file's import of the
//! door's package is worked out to be a file of the folder's (`import
//! random` beside a `random.py`): which of the two a program gets is
//! decided where it is started, so the site is said and is not sure.
//! A site that is a call of a package's name
//! ([`crate::EffectSite::origin`]) is not sure either where a call
//! inside the package was worked out by a name alone
//! ([`crate::EffectSite::certain`]). That holds here
//! whatever the folder's effects lock records: a chain inside the
//! folder is sure only by what was worked out, and what a lock makes
//! of a site ([`crate::EffectSite::holds`]) is for the ways of a
//! capability to count (`crate::ways`), not for a chain.
//!
//! Where there is no sure chain the shortest chain is kept, and the
//! effect is not sure. The chain kept is the shortest of its kind,
//! found nearest first, so a function that calls itself or one that
//! calls it back ends like any other.
//!
//! **Bounds.** A chain longer than [`Bounds::depth`] calls is not
//! kept: the effect is still said, not sure, with the start of its
//! chain and no door ([`Reached::cut`]). The work is one pass and a
//! half over the calls for each effect; past [`Bounds::steps`] times
//! [`WORK_PER_STEP`] calls looked at, the effects not yet followed
//! are named ([`Summaries::unfinished`]) and have only what each
//! function does itself. Either way [`Summaries::truncated`] says so.
//!
//! This is reachability by calls, as a look is: a function that is
//! only handed on, never called (`map(fetch, urls)`), a class made
//! (`Client()`, whose `__init__` runs), and code that runs because a
//! module is imported are not followed.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::rc::Rc;

use serde::Serialize;

use crate::census;
use crate::graph::{Bounds, File, Known, Map, Node, Resolved, Target, innermost};
use crate::only::written_in;
use crate::own;
use crate::{Call, EffectHow, EffectSite, Origin, Place, indent, shown};

/// How many calls are looked at for each of [`Bounds::steps`]: a
/// look's steps each weigh what is handed on, and these do not.
pub const WORK_PER_STEP: usize = 256;

/// No number: a place not reached, or a chain's end.
const NONE: u32 = u32::MAX;

/// What a function's own is called in the languages drift reads.
const SELVES: [&str; 4] = ["self", "cls", "this", "Self"];

/// The family of languages in which a bare name written in a method
/// is sent to the method's own.
const IMPLICIT: &str = "ruby";

/// What `call` is sent to, where what is called is kept without it
/// (Ruby keeps the method's name alone): what is written before the
/// name, without its dot. None where nothing is, which is every call
/// of a language whose calls are kept whole (`store.load`).
fn sent_to<'a>(text: &'a str, call: &Call) -> Option<&'a str> {
    let start = call.arguments.start.checked_sub(call.callee.len())?;
    let before = text.get(call.bytes.start..start)?.trim();
    let on = before
        .strip_suffix("&.")
        .or_else(|| before.strip_suffix('.'))
        .or_else(|| before.strip_suffix("::"))?;
    Some(on.trim_end())
}

/// A place effects are summed up for: a function of a file that has a
/// name, or the top of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct Scope {
    /// Which of the files.
    pub file: usize,
    /// Which of the file's functions. None is the top of the file.
    pub function: Option<usize>,
}

/// One call of a chain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Link {
    /// The file the call is written in.
    pub file: String,
    /// The function it is written in: the nearest with a name. None at
    /// the top of a file.
    pub function: Option<String>,
    /// Where what is called is written.
    pub at: Place,
    /// What is called, as it is written: `client.get`.
    pub callee: String,
    /// The line it starts on, to show.
    pub text: String,
    /// Where `text` starts on the line, in UTF-16 units.
    pub indent: u32,
    /// The file the function called is in.
    pub to_file: String,
    /// The function called.
    pub to: Option<String>,
    /// Where that function's name is.
    pub to_at: Place,
    /// How the call was worked out.
    pub resolved: Resolved,
    /// Whether it is sure to be a call of that function.
    pub sure: bool,
}

/// The end of a chain: the effect site in the last function of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Arrival {
    /// The file the site is in.
    pub file: String,
    /// The function it is in: the nearest with a name. None at the top
    /// of a file.
    pub function: Option<String>,
    /// The effect.
    pub effect: String,
    /// The door's module, as its table writes it. Empty for one of
    /// the language's own names.
    pub module: String,
    /// The door's name in that module.
    pub name: String,
    /// Where it is.
    pub at: Place,
    /// The line it starts on, to show.
    pub text: String,
    /// Where `text` starts on the line, in UTF-16 units.
    pub indent: u32,
    /// Whether it is a call. False: a mention of a door.
    pub call: bool,
    /// Whether the door is a package that cannot be read.
    pub native: bool,
    /// Whether it is sure to be the door: as its file said, and the
    /// folder has no file the door's package could be instead.
    pub sure: bool,
    /// Where the door comes from: a pack's table, or what was read or
    /// recorded of a package ([`crate::Origin`]). Not written out
    /// with the rest: a door of a pack's table is as it was before a
    /// package could be one, and who answers says it of the others.
    #[serde(skip)]
    pub origin: Origin,
    /// Of a door read of a package: whether no call between the name
    /// and the runtime's door was worked out by a name alone.
    #[serde(skip)]
    pub certain: bool,
}

/// One effect a place reaches, without its chain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Reach {
    /// The effect.
    pub effect: String,
    /// Whether a chain of sure calls to a sure site was found, within
    /// the depth kept.
    pub sure: bool,
    /// How many calls away the door is: 0 where the place has the
    /// site itself.
    pub depth: usize,
    /// Whether the door is further than the depth kept.
    pub cut: bool,
}

/// One effect a place reaches, with the chain that reaches it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Reached {
    /// The effect.
    pub effect: String,
    /// Whether every link of the chain is sure, and its door.
    pub sure: bool,
    /// How many calls away the door is.
    pub depth: usize,
    /// Whether the door is further than the depth kept: the chain is
    /// then its start, and there is no door.
    pub cut: bool,
    /// The calls, in order: the shortest chain of sure calls if there
    /// is one, or else the shortest.
    pub chain: Vec<Link>,
    /// The site the chain ends at. None where it was cut.
    pub door: Option<Arrival>,
}

impl Reached {
    /// The chain as lines to show, one for each call and one for the
    /// door, each starting with its file and line (from 1).
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let within = |function: &Option<String>| match function.as_deref() {
            None => "the file".to_string(),
            Some("") => "a function".to_string(),
            Some(name) => name.to_string(),
        };
        let compact = |written: &str| written.split_whitespace().collect::<String>();
        let mut lines: Vec<String> = self
            .chain
            .iter()
            .map(|link| {
                let how = match (link.sure, link.resolved) {
                    (true, _) => "",
                    (false, Resolved::Import { .. }) => " (by import, not sure)",
                    (false, Resolved::Server { .. }) => " (by a language server, not sure)",
                    (false, _) => " (by name, not sure)",
                };
                format!(
                    "{}:{}  {} calls {}{how}",
                    link.file,
                    link.at.line + 1,
                    within(&link.function),
                    compact(&link.callee),
                )
            })
            .collect();
        match &self.door {
            Some(door) => {
                let named = if door.module.is_empty() {
                    door.name.clone()
                } else {
                    format!("{}.{}", door.module, door.name)
                };
                // What says so, where it is no pack's table.
                let from = match door.origin {
                    Origin::Table => "",
                    Origin::Read => " (read of its package)",
                    Origin::Lock => " (by the effects lock)",
                    Origin::Declared => " (declared in the effects lock)",
                };
                lines.push(format!(
                    "{}:{}  {} reaches {named}: {}{}{from}",
                    door.file,
                    door.at.line + 1,
                    within(&door.function),
                    door.effect,
                    if door.sure { "" } else { " (not sure)" },
                ));
            }
            None => lines.push(format!(
                "and on to {}, {} calls away: further than is kept",
                self.effect, self.depth
            )),
        }
        lines
    }
}

/// The sites of one effect that a place has itself, through one
/// package: where the folder's code crosses its edge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Crossing {
    /// The package the doors are of: the first name of their module
    /// (`urllib` of `urllib.request`). Empty for the language's own
    /// names.
    pub via: String,
    /// The effect.
    pub effect: String,
    /// The sites, as which of the file's effect sites each is
    /// ([`crate::Facts::effects`]).
    pub sites: Vec<usize>,
    /// How many of them are sure.
    pub sure: usize,
}

/// Everything about one place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Summary {
    /// The file.
    pub file: String,
    /// The function, with what it is written in (`Vault.seal`). None
    /// for the top of the file.
    pub function: Option<String>,
    /// The place as a requirement's `only_in` writes it:
    /// `file::function`, or the file for the top of one.
    pub place: String,
    /// Where the function's name is. None for the top of a file.
    pub at: Option<Place>,
    /// Each effect it reaches, by the effect's name.
    pub effects: Vec<Reached>,
    /// Where it reaches a door itself.
    pub crossings: Vec<Crossing>,
    /// Whether calls elsewhere in the folder are worked out to be to
    /// it.
    pub wrapper: bool,
    /// How many are.
    pub callers: usize,
    /// How many of those are not sure to be to it.
    pub unsure_callers: usize,
}

/// One call, and what it reaches.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Carried {
    /// The file the call is in.
    pub file: String,
    /// The function it is in: the nearest with a name.
    pub function: Option<String>,
    /// Where what is called is written.
    pub at: Place,
    /// What is called, as it is written.
    pub callee: String,
    /// The line it starts on, to show.
    pub text: String,
    /// Where `text` starts on the line, in UTF-16 units.
    pub indent: u32,
    /// The effect site the call is itself, if it is a call of a door.
    pub door: Option<Arrival>,
    /// Each effect it reaches: as a door itself, or through what it
    /// is worked out to call. Every chain starts with the call.
    pub effects: Vec<Reached>,
}

/// How many places have one effect.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Count {
    /// The effect.
    pub effect: String,
    /// How many functions, and tops of files, surely reach it.
    pub sure: usize,
    /// How many reach it, not surely.
    pub unsure: usize,
}

/// One call worked out to be to a function.
#[derive(Clone, Copy, Debug)]
struct Edge {
    from: u32,
    to: u32,
    /// Which of its file's calls.
    call: u32,
    resolved: Resolved,
    sure: bool,
}

/// What a place has of one effect: how far the door is and the call
/// towards it, by sure calls alone and by any. The call is [`NONE`]
/// where the place has the site itself.
#[derive(Clone, Copy, Debug)]
struct Got {
    effect: u16,
    sure: (u32, u32),
    any: (u32, u32),
}

/// The effect summaries of a folder's files ([`summaries`]). They say
/// which file and function by number, so the files they were worked
/// out from are handed to whatever writes one out.
#[derive(Clone, Debug, Default)]
pub struct Summaries {
    /// Whether a bound was met: an effect is further than the depth
    /// kept from some function, or the work ran out.
    pub truncated: bool,
    /// The effects not followed up the calls, because the work ran
    /// out: of these, a function has only what it does itself.
    pub unfinished: Vec<String>,
    /// The most calls a chain is kept with.
    depth: usize,
    /// The effects with a site in the folder, by name.
    effects: Vec<String>,
    scopes: Vec<Scope>,
    /// For each file, the place of its top.
    top: Vec<u32>,
    /// For each file, for each of its functions, the place it is or
    /// belongs to.
    owner: Vec<Vec<u32>>,
    /// For each place, the effect sites it has itself: which of its
    /// file's, and whether sure here.
    own: Vec<Vec<(u32, bool)>>,
    /// The effect sites whose door's package is worked out to be a
    /// file of the folder's, and so are not sure whatever else is
    /// known of them: by file, and which of its sites.
    shadowed: HashSet<(usize, u32)>,
    /// The calls, by the file they are written in, then by which of
    /// its calls, then by where they go.
    edges: Vec<Edge>,
    /// For each place, what it reaches, by effect.
    got: Vec<Vec<Got>>,
    /// For each place, how many calls are to it from outside it, and
    /// how many of those are not sure.
    callers: Vec<(u32, u32)>,
    /// The calls into each place: where each place's start among
    /// them, and which of `edges` each is.
    into: (Vec<u32>, Vec<u32>),
}

/// The first name of `module`: the package a door is of.
pub(crate) fn package(module: &str) -> &str {
    // A package of a scope is named by both (`@aws-sdk/client-s3`).
    if module.starts_with('@')
        && let Some((scope, rest)) = module.split_once('/')
    {
        let name = rest.split(['.', '/']).next().unwrap_or("");
        return &module[..scope.len() + 1 + name.len()];
    }
    module
        .strip_prefix("node:")
        .unwrap_or(module)
        .split(['.', ':', '/'])
        .find(|part| !part.is_empty())
        .unwrap_or("")
}

/// The packages file `file` (`read`) imports that are worked out to
/// be files of the folder's (`import random` beside a `random.py`).
pub(crate) fn folders_packages<'a>(map: &Map<'_>, file: usize, read: &'a File) -> HashSet<&'a str> {
    read.facts
        .imports
        .iter()
        .filter(|import| {
            !import.module.starts_with('.') && map.imported_from_folder(file, &import.local)
        })
        .map(|import| package(&import.module))
        .collect()
}

/// Whether `site` is of a door whose package is one of `folders`
/// ([`folders_packages`]): then it is not the door, and nothing
/// recorded of a package of that name makes it count.
pub(crate) fn folders_door(folders: &HashSet<&str>, site: &EffectSite) -> bool {
    site.how == EffectHow::Import && folders.contains(package(&site.module))
}

/// What is called, without space and with one way of writing a dot.
fn chain_of(callee: &str) -> String {
    let callee: String = callee.chars().filter(|c| !c.is_whitespace()).collect();
    callee
        .replace("?.", ".")
        .replace("!.", ".")
        .replace("::", ".")
}

/// Line `line` of `text` (from 0) as it is shown, and its indent.
fn line_of(text: &str, line: u32) -> (String, u32) {
    text.split('\n')
        .nth(line as usize)
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .map_or((String::new(), 0), |line| (shown(line), indent(line)))
}

/// The names of what a function is written in, outermost first.
type Within = Rc<Vec<String>>;

/// What judges whether a call is sure, with what it has worked out of
/// each file so far.
struct Judge<'a> {
    files: &'a [File],
    map: &'a Map<'a>,
    /// What each function is written in ([`written_in`]).
    within: RefCell<HashMap<(usize, usize), Within>>,
    /// Whether a file puts a value in a name.
    put: RefCell<HashMap<(usize, String), bool>>,
}

impl Judge<'_> {
    fn within(&self, file: usize, function: usize) -> Within {
        Rc::clone(
            self.within
                .borrow_mut()
                .entry((file, function))
                .or_insert_with(|| {
                    let read = &self.files[file];
                    Rc::new(written_in(
                        &read.facts.text,
                        &read.facts.functions[function],
                    ))
                }),
        )
    }

    /// The nearest function with a name that `function` is, or is
    /// written in.
    fn named(&self, file: usize, mut function: Option<usize>) -> Option<usize> {
        while let Some(index) = function {
            if !self.files[file].facts.functions[index].name.is_empty() {
                return Some(index);
            }
            function = self.map.outer[file][index];
        }
        None
    }

    /// Whether `function` is a method: written straight in a class, an
    /// impl, or an object, and not in a function or at the top of its
    /// file. A bare name does not call one.
    fn method(&self, file: usize, function: usize) -> bool {
        let read = &self.files[file];
        let written = &read.facts.functions[function];
        if own::method(&read.facts.text, written, &written.name) {
            return true;
        }
        let inside = self.within(file, function);
        match self.named(file, self.map.outer[file][function]) {
            None => !inside.is_empty(),
            // More than the function round it: something that is no
            // function is between them.
            Some(outer) => inside.len() > self.within(file, outer).len() + 1,
        }
    }

    /// Whether `function` is written as a method of the class itself
    /// and not of what the class makes: Ruby's `def self.name`.
    fn of_the_class(&self, file: usize, function: usize) -> bool {
        let read = &self.files[file];
        read.facts
            .text
            .get(read.facts.functions[function].bytes.clone())
            .is_some_and(|written| {
                written
                    .strip_prefix("def")
                    .is_some_and(|rest| rest.trim_start().starts_with("self."))
            })
    }

    /// Whether a function the call at `from` is written in is handed
    /// something as `name`.
    fn handed(&self, from: Node, name: &str) -> bool {
        let read = &self.files[from.file];
        let mut function = from.function;
        while let Some(index) = function {
            if own::handed(&read.facts.text, &read.facts.functions[index].bytes, name) {
                return true;
            }
            function = self.map.outer[from.file][index];
        }
        false
    }

    /// Whether `file` puts a value in `name` anywhere.
    fn put(&self, file: usize, name: &str) -> bool {
        *self
            .put
            .borrow_mut()
            .entry((file, name.to_string()))
            .or_insert_with(|| own::made_here(name, 0, &[], &[], &self.files[file].facts.text))
    }

    /// Whether `file` imports `local` from more than one place.
    fn twice(&self, file: usize, local: &str) -> bool {
        let mut imports = self.files[file]
            .facts
            .imports
            .iter()
            .filter(|import| import.local == local);
        let Some(first) = imports.next() else {
            return false;
        };
        imports.any(|other| other.module != first.module || other.name != first.name)
    }

    /// Whether the import by which a call written as `parts` in file
    /// `from` was worked out to be to a function of file `to` names
    /// that file by a path: it is written from the importing file
    /// (`.db`, `./db`), or is the file's path from the top of the
    /// folder or from beside the importing file, or ends the file's
    /// path with more than one name (`app.client` for
    /// `src/app/client.py`). A single name that only ends the path
    /// (`import yaml`, with a `tools/deep/yaml.py`) may as well be a
    /// library the folder does not hold.
    fn by_path(&self, from: usize, parts: &[&str], to: usize) -> bool {
        let read = &self.files[from];
        let whole = parts.join(".");
        let module = parts[..parts.len() - 1].join(".");
        let Some(import) = read.facts.imports.iter().rev().find(|import| {
            let local = chain_of(&import.local);
            local == whole || (!module.is_empty() && local == module)
        }) else {
            return false;
        };
        if import.module.starts_with('.') {
            return true;
        }
        // The file without what its name ends in, and the folder it is
        // in: a package is known by either.
        let path = self.files[to].path.as_str();
        let slash = path.rfind('/').map_or(0, |slash| slash + 1);
        let stem = path[slash..]
            .rfind('.')
            .map_or(path, |dot| &path[..slash + dot]);
        let parent = &path[..slash.saturating_sub(1)];
        let beside = read.path.rfind('/').map_or("", |slash| &read.path[..slash]);
        let named = chain_of(&import.module).replace('.', "/");
        // What is taken from a package may be a module of it.
        let inner = import
            .name
            .as_deref()
            .map(|name| format!("{named}/{}", chain_of(name).replace('.', "/")));
        for named in inner.iter().chain(std::iter::once(&named)) {
            let from_beside = format!("{beside}/{named}");
            if [stem, parent]
                .iter()
                .any(|path| *path == named || (!beside.is_empty() && *path == from_beside))
            {
                return true;
            }
            let end = format!("/{named}");
            if stem.ends_with(&end) || parent.ends_with(&end) {
                return named.contains('/');
            }
        }
        false
    }

    /// Whether `call`, written at `from` and worked out to be to
    /// `target`, is sure to be (see the top of this file).
    fn sure(&self, from: Node, call: &Call, target: &Target) -> bool {
        let read = &self.files[from.file];
        if !census::sure(target, call, &read.family) {
            return false;
        }
        let Some(index) = target.node.function else {
            return false;
        };
        let to = target.node.file;
        if self.files[to].facts.functions[index].name.is_empty() {
            return false;
        }
        if matches!(target.resolved, Resolved::Server { .. }) {
            return true;
        }
        let callee = chain_of(&call.callee);
        let parts: Vec<&str> = callee.split('.').collect();
        let head = parts[0];
        // Worked out by where the language says names are
        // (`crate::resolve`): it is what was written, unless the name
        // it starts with is one the function is handed, or one the
        // file puts a value in. No value hides a constant, nor what a
        // path in Rust starts with (`store::load`), which is a module
        // or a type.
        if target.exact {
            let named_apart = sent_to(&read.facts.text, call).is_some()
                || (parts.len() > 1 && call.callee.contains("::"));
            // What hides a package in Go was looked for where the
            // call was worked out (`Map::targets`), by the names a
            // function is handed and not the types after them.
            let package = read.family == "go" && parts.len() > 1;
            return named_apart
                || ((package || !self.handed(from, head)) && !self.put(from.file, head));
        }
        // What the function is handed under a name is not the folder's
        // function of that name; its own (`self`) is what it is.
        // Where what is called is kept as the method's name alone
        // (Ruby), what it is sent to is written before it: a call
        // sent to anything but the function's own is to a value.
        let sent = sent_to(&read.facts.text, call);
        let own = match sent {
            Some(on) => parts.len() == 1 && SELVES.contains(&on),
            None => parts.len() == 2 && SELVES.contains(&head),
        };
        if sent.is_some() && !own {
            return false;
        }
        if !own && self.handed(from, head) {
            return false;
        }
        // Whether the call is from a method to one of the class it is
        // written in.
        let beside = || {
            let Some(caller) = self.named(from.file, from.function) else {
                return false;
            };
            self.method(to, index)
                && self
                    .within(from.file, caller)
                    .starts_with(&self.within(to, index))
        };
        match target.resolved {
            Resolved::Server { .. } => true,
            Resolved::Written => false,
            Resolved::Import { .. } => {
                !self.twice(from.file, head)
                    && !self.method(to, index)
                    && self.by_path(from.file, &parts, to)
            }
            Resolved::Name { same_file, .. } => {
                if !same_file {
                    return false;
                }
                match parts.len() {
                    1 | 2 if own => beside(),
                    // A bare name in a method is sent to the method's
                    // own in Ruby, and calls a method of its class
                    // that is one of the same kind (`def self.`).
                    1 if self.method(to, index) => {
                        read.family == IMPLICIT
                            && !self.put(from.file, head)
                            && self.named(from.file, from.function).is_some_and(|caller| {
                                self.of_the_class(from.file, caller) == self.of_the_class(to, index)
                            })
                            && beside()
                    }
                    1 => !self.put(from.file, head),
                    _ => false,
                }
            }
        }
    }
}

/// From `seeds`, each place that reaches one of them by the calls of
/// `edges` (only the sure ones, if `only_sure`), the nearest first:
/// how far it is in `depth` and the call towards it in `via`. False
/// if `work` came to `budget` before the end.
#[allow(clippy::too_many_arguments)]
fn spread(
    seeds: impl Iterator<Item = u32>,
    only_sure: bool,
    edges: &[Edge],
    into: &(Vec<u32>, Vec<u32>),
    depth: &mut [u32],
    via: &mut [u32],
    touched: &mut Vec<u32>,
    work: &mut usize,
    budget: usize,
) -> bool {
    let (start, calls) = into;
    let mut queue: VecDeque<u32> = VecDeque::new();
    for seed in seeds {
        if depth[seed as usize] == NONE {
            depth[seed as usize] = 0;
            via[seed as usize] = NONE;
            touched.push(seed);
            queue.push_back(seed);
        }
    }
    while let Some(at) = queue.pop_front() {
        let range = start[at as usize] as usize..start[at as usize + 1] as usize;
        for &index in &calls[range] {
            if *work >= budget {
                return false;
            }
            *work += 1;
            let edge = &edges[index as usize];
            if only_sure && !edge.sure {
                continue;
            }
            if depth[edge.from as usize] == NONE {
                depth[edge.from as usize] = depth[at as usize] + 1;
                via[edge.from as usize] = index;
                touched.push(edge.from);
                queue.push_back(edge.from);
            }
        }
    }
    true
}

/// The effect summaries of the folder read into `files`: for every
/// function with a name, and the top of every file, each effect it
/// reaches through the calls a look follows, within `bounds`. The
/// calls `known` is about are taken to reach what a language server
/// said they do.
#[must_use]
pub fn summaries(files: &[File], known: &[Known], bounds: &Bounds) -> Summaries {
    let map = Map::new(files, bounds, known);
    // The places, and whose each function is.
    let mut scopes: Vec<Scope> = Vec::new();
    let mut top: Vec<u32> = Vec::with_capacity(files.len());
    let mut owner: Vec<Vec<u32>> = Vec::with_capacity(files.len());
    for (file, read) in files.iter().enumerate() {
        top.push(scopes.len() as u32);
        scopes.push(Scope {
            file,
            function: None,
        });
        let functions = &read.facts.functions;
        let mut of = vec![NONE; functions.len()];
        for (index, function) in functions.iter().enumerate() {
            if !function.name.is_empty() {
                of[index] = scopes.len() as u32;
                scopes.push(Scope {
                    file,
                    function: Some(index),
                });
            }
        }
        for index in 0..functions.len() {
            if of[index] != NONE {
                continue;
            }
            let mut outer = map.outer[file][index];
            of[index] = loop {
                match outer {
                    None => break top[file],
                    Some(around) if of[around] != NONE => break of[around],
                    Some(around) => outer = map.outer[file][around],
                }
            };
        }
        owner.push(of);
    }
    let count = scopes.len();
    // What each place does itself.
    let mut names: BTreeSet<&str> = BTreeSet::new();
    let mut own: Vec<Vec<(u32, bool)>> = vec![Vec::new(); count];
    let mut shadowed: HashSet<(usize, u32)> = HashSet::new();
    // For each file, where its calls of doors start.
    let mut doors: Vec<Vec<usize>> = vec![Vec::new(); files.len()];
    for (file, read) in files.iter().enumerate() {
        if read.facts.effects.is_empty() {
            continue;
        }
        let folders = folders_packages(&map, file, read);
        for (index, site) in read.facts.effects.iter().enumerate() {
            names.insert(site.effect.as_str());
            let place = match innermost(&read.facts.functions, &site.bytes, None) {
                Some(function) => owner[file][function],
                None => top[file],
            };
            let folders_own = folders_door(&folders, site);
            if folders_own {
                shadowed.insert((file, index as u32));
            }
            let sure = site.sure && site.certain && !folders_own;
            own[place as usize].push((index as u32, sure));
            if site.call {
                doors[file].push(site.bytes.start);
            }
        }
        doors[file].sort_unstable();
    }
    let effects: Vec<String> = names.iter().map(|name| (*name).to_string()).collect();
    let number: HashMap<&str, u16> = names
        .iter()
        .enumerate()
        .map(|(index, name)| (*name, index as u16))
        .collect();
    // Who calls whom.
    let judge = Judge {
        files,
        map: &map,
        within: RefCell::default(),
        put: RefCell::default(),
    };
    let mut edges: Vec<Edge> = Vec::new();
    let mut callers: Vec<(u32, u32)> = vec![(0, 0); count];
    for (to_node, calls) in &map.callers {
        let Some(index) = to_node.function else {
            continue;
        };
        let to_file = &files[to_node.file];
        let function = &to_file.facts.functions[index];
        let to = owner[to_node.file][index];
        for (from, call_index, target) in calls {
            let from_file = &files[from.file];
            let call = &from_file.facts.calls[*call_index];
            // A name alone says less than what the file says of it:
            // that it is another's, or a door.
            if matches!(target.resolved, Resolved::Name { .. })
                && (doors[from.file].binary_search(&call.bytes.start).is_ok()
                    || (!map.hidden(from.file, call)
                        && census::anothers(call, from_file, to_file, function)))
            {
                continue;
            }
            let from_place = match from.function {
                Some(function) => owner[from.file][function],
                None => top[from.file],
            };
            let sure = judge.sure(*from, call, target);
            let inside = from.file == to_node.file
                && function.bytes.start <= call.bytes.start
                && call.bytes.end <= function.bytes.end;
            if !inside {
                callers[to as usize].0 += 1;
                callers[to as usize].1 += u32::from(!sure);
            }
            if from_place != to {
                edges.push(Edge {
                    from: from_place,
                    to,
                    call: *call_index as u32,
                    resolved: target.resolved,
                    sure,
                });
            }
        }
    }
    edges.sort_unstable_by_key(|edge| (scopes[edge.from as usize].file, edge.call, edge.to));
    // The calls into each place.
    let mut start = vec![0u32; count + 1];
    for edge in &edges {
        start[edge.to as usize + 1] += 1;
    }
    for place in 0..count {
        start[place + 1] += start[place];
    }
    let mut next = start.clone();
    let mut calls = vec![0u32; edges.len()];
    for (index, edge) in edges.iter().enumerate() {
        calls[next[edge.to as usize] as usize] = index as u32;
        next[edge.to as usize] += 1;
    }
    let into = (start, calls);
    // The places that have each effect themselves, and whether surely.
    let mut seeds: Vec<Vec<(u32, bool)>> = vec![Vec::new(); effects.len()];
    for (place, sites) in own.iter().enumerate() {
        for (site, sure) in sites {
            let read = &files[scopes[place].file];
            let effect = number[read.facts.effects[*site as usize].effect.as_str()] as usize;
            match seeds[effect].last_mut() {
                Some((last, any)) if *last == place as u32 => *any |= *sure,
                _ => seeds[effect].push((place as u32, *sure)),
            }
        }
    }
    // Each effect, up the calls.
    let budget = bounds.steps.saturating_mul(WORK_PER_STEP);
    let mut work = 0usize;
    let mut unfinished: Vec<String> = Vec::new();
    let mut got: Vec<Vec<Got>> = vec![Vec::new(); count];
    let mut sure_depth = vec![NONE; count];
    let mut sure_via = vec![NONE; count];
    let mut any_depth = vec![NONE; count];
    let mut any_via = vec![NONE; count];
    let (mut sure_touched, mut any_touched) = (Vec::new(), Vec::new());
    for (effect, seeds) in seeds.iter().enumerate() {
        // With nothing left to spend, only what each place does
        // itself is said.
        let spent = work >= budget;
        let limit = if spent { work } else { budget };
        let sure_done = spread(
            seeds
                .iter()
                .filter(|(_, sure)| *sure)
                .map(|(place, _)| *place),
            true,
            &edges,
            &into,
            &mut sure_depth,
            &mut sure_via,
            &mut sure_touched,
            &mut work,
            limit,
        );
        let any_done = spread(
            seeds.iter().map(|(place, _)| *place),
            false,
            &edges,
            &into,
            &mut any_depth,
            &mut any_via,
            &mut any_touched,
            &mut work,
            limit,
        );
        if spent || !sure_done || !any_done {
            unfinished.push(effects[effect].clone());
        }
        for &place in &any_touched {
            let place = place as usize;
            got[place].push(Got {
                effect: effect as u16,
                sure: (sure_depth[place], sure_via[place]),
                any: (any_depth[place], any_via[place]),
            });
        }
        // Where the work ran out between the two, a place reached
        // surely may not have been reached again.
        for &place in &sure_touched {
            let place = place as usize;
            if any_depth[place] == NONE {
                got[place].push(Got {
                    effect: effect as u16,
                    sure: (sure_depth[place], sure_via[place]),
                    any: (sure_depth[place], sure_via[place]),
                });
            }
        }
        for place in sure_touched.drain(..) {
            sure_depth[place as usize] = NONE;
            sure_via[place as usize] = NONE;
        }
        for place in any_touched.drain(..) {
            any_depth[place as usize] = NONE;
            any_via[place as usize] = NONE;
        }
    }
    let mut all = Summaries {
        truncated: !unfinished.is_empty(),
        unfinished,
        depth: bounds.depth,
        effects,
        scopes,
        top,
        owner,
        own,
        shadowed,
        edges,
        got,
        callers,
        into,
    };
    all.truncated |= all.got.iter().flatten().any(|got| all.said(got).cut);
    all
}

/// How one effect of a place is said.
struct Said {
    sure: bool,
    depth: usize,
    cut: bool,
}

impl Summaries {
    /// How `got` is said, by the depth kept.
    fn said(&self, got: &Got) -> Said {
        if got.sure.0 != NONE && got.sure.0 as usize <= self.depth {
            return Said {
                sure: true,
                depth: got.sure.0 as usize,
                cut: false,
            };
        }
        Said {
            sure: false,
            depth: got.any.0 as usize,
            cut: got.any.0 as usize > self.depth,
        }
    }

    fn id(&self, scope: Scope) -> Option<usize> {
        let place = match scope.function {
            None => *self.top.get(scope.file)?,
            Some(function) => *self.owner.get(scope.file)?.get(function)?,
        };
        Some(place as usize)
    }

    /// Every place: each file's top, then its functions that have a
    /// name, in the order of the files.
    pub fn scopes(&self) -> impl Iterator<Item = Scope> + '_ {
        self.scopes.iter().copied()
    }

    /// How many places there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.scopes.len()
    }

    /// Whether there is no place: no file was read.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.scopes.is_empty()
    }

    /// The place that function `function` of file `file` is, or
    /// belongs to if it has no name; the top of the file for None.
    /// None if there is no such file or function.
    #[must_use]
    pub fn scope_of(&self, file: usize, function: Option<usize>) -> Option<Scope> {
        let place = self.id(Scope { file, function })?;
        Some(self.scopes[place])
    }

    /// The place byte `byte` of file `file` of `files` is written in.
    #[must_use]
    pub fn scope_around(&self, files: &[File], file: usize, byte: usize) -> Option<Scope> {
        self.scope_of(file, crate::function_at(files.get(file)?, byte))
    }

    /// The effects `scope` reaches, by name, without their chains.
    #[must_use]
    pub fn reached(&self, scope: Scope) -> Vec<Reach> {
        let Some(place) = self.id(scope) else {
            return Vec::new();
        };
        self.got[place]
            .iter()
            .map(|got| {
                let said = self.said(got);
                Reach {
                    effect: self.effects[got.effect as usize].clone(),
                    sure: said.sure,
                    depth: said.depth,
                    cut: said.cut,
                }
            })
            .collect()
    }

    /// How many calls are worked out to be to `scope` from outside
    /// it, and how many of those are not sure.
    #[must_use]
    pub fn callers(&self, scope: Scope) -> (usize, usize) {
        self.id(scope).map_or((0, 0), |place| {
            let (callers, unsure) = self.callers[place];
            (callers as usize, unsure as usize)
        })
    }

    /// For each effect with a site in the folder, how many places
    /// reach it surely and how many not.
    #[must_use]
    pub fn counts(&self) -> Vec<Count> {
        self.counts_where(|_| true)
    }

    /// As [`Summaries::counts`], of the places `keep` says alone.
    #[must_use]
    pub fn counts_where(&self, keep: impl Fn(Scope) -> bool) -> Vec<Count> {
        let mut counts: Vec<Count> = self
            .effects
            .iter()
            .map(|effect| Count {
                effect: effect.clone(),
                sure: 0,
                unsure: 0,
            })
            .collect();
        for (place, gots) in self.got.iter().enumerate() {
            if !keep(self.scopes[place]) {
                continue;
            }
            for got in gots {
                let count = &mut counts[got.effect as usize];
                if self.said(got).sure {
                    count.sure += 1;
                } else {
                    count.unsure += 1;
                }
            }
        }
        counts
    }

    /// The name of the function place `place` is. None for the top of
    /// a file.
    fn name(&self, files: &[File], place: usize) -> Option<String> {
        let scope = self.scopes[place];
        scope
            .function
            .map(|function| files[scope.file].facts.functions[function].name.clone())
    }

    fn link(&self, files: &[File], edge: &Edge) -> Link {
        let (from, to) = (
            self.scopes[edge.from as usize],
            self.scopes[edge.to as usize],
        );
        let read = &files[from.file];
        let call = &read.facts.calls[edge.call as usize];
        let (text, indent) = line_of(&read.facts.text, call.at.line);
        Link {
            file: read.path.clone(),
            function: self.name(files, edge.from as usize),
            at: call.at,
            callee: call.callee.clone(),
            text,
            indent,
            to_file: files[to.file].path.clone(),
            to: self.name(files, edge.to as usize),
            to_at: to.function.map_or(Place::default(), |function| {
                files[to.file].facts.functions[function].at
            }),
            resolved: edge.resolved,
            sure: edge.sure,
        }
    }

    /// Site `site` of place `place`'s file, as the end of a chain.
    fn arrival(&self, files: &[File], place: usize, site: u32, sure: bool) -> Arrival {
        let read = &files[self.scopes[place].file];
        let site = &read.facts.effects[site as usize];
        Arrival {
            file: read.path.clone(),
            function: self.name(files, place),
            effect: site.effect.clone(),
            module: site.module.clone(),
            name: site.name.clone(),
            at: site.at,
            text: site.text.clone(),
            indent: site.indent,
            call: site.call,
            native: site.native,
            sure,
            origin: site.origin,
            certain: site.certain,
        }
    }

    /// The chain from `place` to `effect`'s door, by sure calls if
    /// `sure`: as many of its calls as are kept, and the door if all
    /// of them are.
    fn follow(
        &self,
        files: &[File],
        mut place: usize,
        effect: u16,
        sure: bool,
        most: usize,
    ) -> (Vec<Link>, Option<Arrival>) {
        let mut links = Vec::new();
        loop {
            let Some(got) = self.got[place].iter().find(|got| got.effect == effect) else {
                return (links, None);
            };
            let (_, via) = if sure { got.sure } else { got.any };
            if via == NONE {
                let read = &files[self.scopes[place].file];
                let mut sites = self.own[place].iter().filter(|(site, _)| {
                    read.facts.effects[*site as usize].effect == self.effects[effect as usize]
                });
                let site = if sure {
                    sites.find(|(_, sure)| *sure)
                } else {
                    sites.next()
                };
                let door = site.map(|(site, sure)| self.arrival(files, place, *site, *sure));
                return (links, door);
            }
            if links.len() >= most {
                return (links, None);
            }
            let edge = &self.edges[via as usize];
            links.push(self.link(files, edge));
            place = edge.to as usize;
        }
    }

    fn reached_as(&self, files: &[File], place: usize, got: &Got) -> Reached {
        let said = self.said(got);
        let (chain, door) = self.follow(files, place, got.effect, said.sure, self.depth);
        Reached {
            effect: self.effects[got.effect as usize].clone(),
            sure: said.sure,
            depth: said.depth,
            cut: said.cut,
            chain,
            door,
        }
    }

    /// How `scope` reaches `effect`, with the chain. None if it does
    /// not.
    #[must_use]
    pub fn chain(&self, files: &[File], scope: Scope, effect: &str) -> Option<Reached> {
        let place = self.id(scope)?;
        let got = self.got[place]
            .iter()
            .find(|got| self.effects[got.effect as usize] == effect)?;
        Some(self.reached_as(files, place, got))
    }

    /// Where `scope` reaches a door itself: its own effect sites, by
    /// the package the door is of and then by effect.
    #[must_use]
    pub fn crossings(&self, files: &[File], scope: Scope) -> Vec<Crossing> {
        let Some(place) = self.id(scope) else {
            return Vec::new();
        };
        let read = &files[self.scopes[place].file];
        let mut found: BTreeMap<(&str, &str), Crossing> = BTreeMap::new();
        for (index, sure) in &self.own[place] {
            let site = &read.facts.effects[*index as usize];
            let via = package(&site.module);
            let crossing = found
                .entry((via, site.effect.as_str()))
                .or_insert_with(|| Crossing {
                    via: via.to_string(),
                    effect: site.effect.clone(),
                    sites: Vec::new(),
                    sure: 0,
                });
            crossing.sites.push(*index as usize);
            crossing.sure += usize::from(*sure);
        }
        found.into_values().collect()
    }

    /// Everything about `scope`: what it reaches, each with its chain,
    /// where it crosses the folder's edge itself, and who calls it.
    ///
    /// # Panics
    ///
    /// If `scope` is not one of these, or `files` are not the files
    /// they were worked out from.
    #[must_use]
    pub fn summary(&self, files: &[File], scope: Scope) -> Summary {
        let place = self.id(scope).expect("a place of these summaries");
        let scope = self.scopes[place];
        let read = &files[scope.file];
        let function = scope.function.map(|function| {
            let function = &read.facts.functions[function];
            let mut dotted = written_in(&read.facts.text, function);
            dotted.push(function.name.clone());
            dotted.join(".")
        });
        let (callers, unsure_callers) = self.callers(scope);
        Summary {
            file: read.path.clone(),
            place: match &function {
                Some(function) => format!("{}::{function}", read.path),
                None => read.path.clone(),
            },
            function,
            at: scope
                .function
                .map(|function| read.facts.functions[function].at),
            effects: self.got[place]
                .iter()
                .map(|got| self.reached_as(files, place, got))
                .collect(),
            crossings: self.crossings(files, scope),
            wrapper: callers > 0,
            callers,
            unsure_callers,
        }
    }

    /// Which of file `file`'s calls is written at `line` and `column`
    /// (from 0, columns in UTF-16 units): the smallest whose callee is
    /// there.
    #[must_use]
    pub fn call_at(&self, files: &[File], file: usize, line: u32, column: u32) -> Option<usize> {
        let at = (line, column);
        files
            .get(file)?
            .facts
            .calls
            .iter()
            .enumerate()
            .filter(|(_, call)| {
                let (start, end) = (
                    (call.at.line, call.at.column),
                    (call.at.end_line, call.at.end_column),
                );
                start <= at && (at < end || start == end)
            })
            .min_by_key(|(_, call)| call.bytes.len())
            .map(|(index, _)| index)
    }

    /// What call `call` of file `file` reaches: the door it is itself
    /// a call of, and each effect of each function it is worked out to
    /// be to, the chain starting with the call. Of two ways to one
    /// effect the sure one is kept, then the shorter.
    ///
    /// # Panics
    ///
    /// If there is no such file or call.
    #[must_use]
    pub fn call(&self, files: &[File], file: usize, call: usize) -> Carried {
        let read = &files[file];
        let written = &read.facts.calls[call];
        let place = match innermost(&read.facts.functions, &written.bytes, None) {
            Some(function) => self.owner[file][function],
            None => self.top[file],
        } as usize;
        let (text, indent) = line_of(&read.facts.text, written.at.line);
        let mut effects: BTreeMap<u16, Reached> = BTreeMap::new();
        // The door it is.
        let door = self.own[place]
            .iter()
            .find(|(site, _)| {
                let site = &read.facts.effects[*site as usize];
                site.call && site.bytes == written.bytes
            })
            .map(|(site, sure)| self.arrival(files, place, *site, *sure));
        // Each effect it has as one: a call of a name of a package
        // that was read has every effect the name reaches.
        let doors = self.own[place]
            .iter()
            .filter(|(site, _)| {
                let site = &read.facts.effects[*site as usize];
                site.call && site.bytes == written.bytes
            })
            .map(|(site, sure)| self.arrival(files, place, *site, *sure));
        for door in doors {
            if let Some(effect) = self.effects.iter().position(|name| *name == door.effect) {
                effects.entry(effect as u16).or_insert(Reached {
                    effect: door.effect.clone(),
                    sure: door.sure,
                    depth: 0,
                    cut: false,
                    chain: Vec::new(),
                    door: Some(door),
                });
            }
        }
        // What it calls.
        let key = |edge: &Edge| (self.scopes[edge.from as usize].file, edge.call as usize);
        let first = self.edges.partition_point(|edge| key(edge) < (file, call));
        for edge in self.edges[first..]
            .iter()
            .take_while(|edge| key(edge) == (file, call))
        {
            for got in &self.got[edge.to as usize] {
                let said = self.said(got);
                let depth = said.depth + 1;
                let cut = depth > self.depth;
                let sure = edge.sure && said.sure && !cut;
                let better = effects
                    .get(&got.effect)
                    .is_none_or(|had| (!sure, cut, depth) < (!had.sure, had.cut, had.depth));
                if !better {
                    continue;
                }
                let mut chain = vec![self.link(files, edge)];
                let (rest, door) = self.follow(
                    files,
                    edge.to as usize,
                    got.effect,
                    said.sure,
                    self.depth.saturating_sub(1),
                );
                chain.extend(rest);
                chain.truncate(self.depth);
                effects.insert(
                    got.effect,
                    Reached {
                        effect: self.effects[got.effect as usize].clone(),
                        sure,
                        depth,
                        cut,
                        chain,
                        door: if cut { None } else { door },
                    },
                );
            }
        }
        Carried {
            file: read.path.clone(),
            function: self.name(files, place),
            at: written.at,
            callee: written.callee.clone(),
            text,
            indent,
            door,
            effects: effects.into_values().collect(),
        }
    }
}

/// How many places reach one place by the calls worked out
/// ([`Summaries::users`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Users {
    /// How many places reach it, through any number of calls: the
    /// functions that call it, those that call them, and so on.
    pub users: usize,
    /// How many of those reach it only through a call that is not
    /// sure.
    pub unsure: usize,
    /// How many files those places are in.
    pub files: usize,
}

/// What a way of doing a capability needs of the summaries
/// (`crate::ways`).
impl Summaries {
    /// The effect sites `scope` has itself: which of its file's
    /// ([`crate::Facts::effects`]), and whether each is sure here.
    #[must_use]
    pub fn sites(&self, scope: Scope) -> &[(u32, bool)] {
        self.id(scope).map_or(&[], |place| &self.own[place])
    }

    /// Whether site `site` of file `file` is of a door whose package
    /// is worked out to be a file of the folder's (`import random`
    /// beside a `random.py`): it is then not sure, and nothing
    /// recorded of a package of that name makes it count.
    #[must_use]
    pub fn folders_own(&self, file: usize, site: u32) -> bool {
        self.shadowed.contains(&(file, site))
    }

    /// How many files the calls worked out to be to `scope` from
    /// another place are written in, and how many of those files
    /// have such a call that is sure.
    #[must_use]
    pub fn caller_files(&self, scope: Scope) -> (usize, usize) {
        let Some(place) = self.id(scope) else {
            return (0, 0);
        };
        let (start, calls) = &self.into;
        let (mut files, mut sure): (BTreeSet<usize>, BTreeSet<usize>) = Default::default();
        for index in &calls[start[place] as usize..start[place + 1] as usize] {
            let edge = &self.edges[*index as usize];
            let file = self.scopes[edge.from as usize].file;
            files.insert(file);
            if edge.sure {
                sure.insert(file);
            }
        }
        (files.len(), sure.len())
    }

    /// The places that reach `scope` through the calls worked out,
    /// however many calls away: what would have to change if what
    /// `scope` does were done another way. A place counts once; it is
    /// sure where every call of some chain from it is.
    #[must_use]
    pub fn users(&self, scope: Scope) -> Users {
        let Some(seed) = self.id(scope) else {
            return Users::default();
        };
        let (start, calls) = &self.into;
        // 1: reached by any calls; 2: by sure calls alone.
        let mut seen: HashMap<u32, u8> = HashMap::new();
        for only_sure in [true, false] {
            let mark = if only_sure { 2 } else { 1 };
            let mut queue: VecDeque<u32> = VecDeque::from([seed as u32]);
            let mut been: HashSet<u32> = HashSet::from([seed as u32]);
            while let Some(at) = queue.pop_front() {
                let range = start[at as usize] as usize..start[at as usize + 1] as usize;
                for &index in &calls[range] {
                    let edge = &self.edges[index as usize];
                    if (only_sure && !edge.sure) || !been.insert(edge.from) {
                        continue;
                    }
                    seen.entry(edge.from).or_insert(mark);
                    queue.push_back(edge.from);
                }
            }
        }
        let files: BTreeSet<usize> = seen
            .keys()
            .map(|place| self.scopes[*place as usize].file)
            .collect();
        Users {
            users: seen.len(),
            unsure: seen.values().filter(|mark| **mark == 1).count(),
            files: files.len(),
        }
    }
}

/// What a fingerprint (`crate::shape`) and a requirement over the
/// functions a person pointed at (`crate::held`) need of the
/// summaries: the calls worked out, by where they are from and to.
impl Summaries {
    /// Each call worked out to be to a function of the folder: the
    /// place it is written in, which of that file's calls it is
    /// ([`crate::Facts::calls`]), the place it is to, and whether it
    /// is sure.
    pub fn calls_worked_out(&self) -> impl Iterator<Item = (Scope, usize, Scope, bool)> + '_ {
        self.edges.iter().map(|edge| {
            (
                self.scopes[edge.from as usize],
                edge.call as usize,
                self.scopes[edge.to as usize],
                edge.sure,
            )
        })
    }

    /// The calls worked out to be to `scope` from another place: where
    /// each is written, which of that file's calls it is, and whether
    /// it is sure.
    #[must_use]
    pub fn calls_into(&self, scope: Scope) -> Vec<(Scope, usize, bool)> {
        let Some(place) = self.id(scope) else {
            return Vec::new();
        };
        let (start, calls) = &self.into;
        calls[start[place] as usize..start[place + 1] as usize]
            .iter()
            .map(|index| {
                let edge = &self.edges[*index as usize];
                (
                    self.scopes[edge.from as usize],
                    edge.call as usize,
                    edge.sure,
                )
            })
            .collect()
    }
}
