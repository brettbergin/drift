//! The ways by calls from a source to a sink.
//!
//! Every function is a place data can be, and so is the top of every
//! file. Data moves from one to another three ways: down a call, to
//! the function called; back up a call, to the caller, as what the
//! function called hands back; and from a function to one written
//! inside it, which sees what the outer one holds. A path is a source,
//! some of those moves, and a sink in the place they end at.
//!
//! Inside a function nothing is followed, but order is kept to: what
//! is written wholly before the data is there cannot be reached by it.
//! And a path goes back up before it goes down, never after: what a
//! function is handed, it is not taken to hand back to its other
//! callers.

use std::borrow::Borrow;
use std::collections::{HashMap, VecDeque};

use serde::Serialize;

use crate::imports::{Files, under};
use crate::{Call, Facts, Function, Imported, Modules, Place, Site};

/// A file, read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct File {
    /// Its path, as a report names it.
    pub path: String,
    /// The languages whose code calls each other's that it is one of:
    /// a call is looked for among the functions of its own family.
    pub family: String,
    /// Its language: the name of the pack whose catalog read it.
    pub language: String,
    /// What was found in it.
    pub facts: Facts,
}

/// A call a language server says a function makes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToldCall {
    /// Where the call is written, in the function that makes it: the
    /// name called, as the server marks it.
    pub at: Place,
    /// The file the function called is in, as a report names it.
    pub to_file: String,
    /// Where that function's name is.
    pub to: Place,
}

/// What a language server said one function calls: everything it
/// knows the function to call, so a call it does not list is one it
/// could not place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    /// The file the function is in, as a report names it.
    pub file: String,
    /// Where the function's name is, or all of it if it has none
    /// ([`Function::at`]).
    pub function: Place,
    /// The calls it makes.
    pub calls: Vec<ToldCall>,
}

/// How far to look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// The most hops a path may have.
    pub depth: usize,
    /// The most of those that may go back to a caller: data that a
    /// function hands back to whoever called it.
    pub returns: usize,
    /// The most paths kept from one source to one sink: the shortest.
    pub each: usize,
    /// The most paths kept in all.
    pub limit: usize,
    /// The most functions of one name a call may be to: a name more
    /// have than that says too little about which is meant, and the
    /// call is not followed.
    pub ambiguity: usize,
    /// The most steps taken looking, in all.
    pub steps: usize,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            depth: 8,
            returns: 1,
            each: 3,
            limit: 500,
            ambiguity: 4,
            steps: 200_000,
        }
    }
}

/// One end of a path: its source, or its sink.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct End {
    /// The rule that makes the place what it is.
    pub rule: String,
    /// That rule's kind.
    pub kind: String,
    /// The file it is in.
    pub file: String,
    /// The function it is in: empty for one with no name. None for
    /// what is in no function.
    pub function: Option<String>,
    /// Where that function is: its name, or all of it if it has none.
    /// None for what is in no function.
    pub function_at: Option<Place>,
    /// Where it is.
    pub at: Place,
    /// Its line, to show.
    pub text: String,
}

/// What a hop is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HopKind {
    /// A call: what the caller has, the function called is handed.
    Calls,
    /// A call, the other way: what the function called has, it hands
    /// back to the caller.
    Returns,
    /// A function written inside another: what the outer one has, the
    /// inner one can see.
    Encloses,
}

/// How a hop was worked out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "how", rename_all = "snake_case")]
pub enum Resolved {
    /// By name: the function called is one of `candidates` functions
    /// with the name called, all in the calling file if `same_file`.
    Name {
        /// How many functions have the name.
        candidates: usize,
        /// Whether they are in the file the call is in.
        same_file: bool,
    },
    /// By what the calling file imports: the function called is one
    /// of `candidates` functions of the name in the module the import
    /// names.
    Import {
        /// How many functions of the name the module has.
        candidates: usize,
    },
    /// By a language server, which was asked what the calling
    /// function calls.
    Server,
    /// By where it is written: one function is inside the other.
    Written,
}

/// One step of a path.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Hop {
    /// What it is.
    pub kind: HopKind,
    /// The file the call, or the inner function, is written in.
    pub file: String,
    /// Where that is.
    pub at: Place,
    /// Its line, to show. Empty until it is filled in ([`Found::show`]):
    /// only the lines of the hops that are found are ever wanted.
    pub text: String,
    /// The function the hop is from: empty for one with no name, None
    /// for the top of a file.
    pub from: Option<String>,
    /// The function it is to.
    pub to: Option<String>,
    /// The file that function is in.
    pub to_file: String,
    /// Where that function is.
    pub to_at: Place,
    /// How it was worked out.
    pub resolved: Resolved,
    /// How far to trust it, from 0 to 1.
    pub confidence: f32,
}

/// A way from a source to a sink.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Path {
    /// Where the data comes in.
    pub source: End,
    /// The hops from there, in order.
    pub hops: Vec<Hop>,
    /// Where it must not reach.
    pub sink: End,
    /// How far to trust the whole of it: every hop's trust, multiplied.
    pub confidence: f32,
}

/// What was found.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Found {
    /// The paths, the shortest first.
    pub paths: Vec<Path>,
    /// Whether looking stopped at a bound, so that there may be more.
    pub truncated: bool,
}

impl Found {
    /// Fills in the line of every hop, asking `line` for line `1` of
    /// file `0` (counted from 0), already made fit to show.
    pub fn show(&mut self, mut line: impl FnMut(&str, u32) -> Option<String>) {
        for hop in self.paths.iter_mut().flat_map(|path| &mut path.hops) {
            if let Some(text) = line(&hop.file, hop.at.line) {
                hop.text = text;
            }
        }
    }
}

/// How far a hop is trusted: a call a language server placed, one to
/// what the calling file imports, one to a function of the right name
/// in the calling file, one to a function elsewhere, one function
/// written inside another; and what handing back is trusted less than
/// handing on by.
const BY_THE_SERVER: f32 = 0.95;
const IMPORTED: f32 = 0.9;
const IN_THE_FILE: f32 = 0.8;
const ELSEWHERE: f32 = 0.6;
const WRITTEN_INSIDE: f32 = 0.9;
const HANDED_BACK: f32 = 0.7;

/// A place data can be: a function of a file, or the top of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Node {
    file: usize,
    /// Which of the file's functions. None is the top of the file.
    function: Option<usize>,
}

/// One function a call may be to.
#[derive(Clone, Copy)]
struct Target {
    node: Node,
    resolved: Resolved,
    confidence: f32,
}

/// The name a callee ends in, if it ends in one: `run` of
/// `self.db.run`. None for what is called but is not a name.
fn last_name(callee: &str) -> Option<&str> {
    let name = callee
        .rsplit('.')
        .next()?
        .trim()
        .trim_end_matches(['?', '!']);
    let named = !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_alphanumeric() || character == '_' || character == '$')
        && !name.starts_with(|first: char| first.is_ascii_digit());
    named.then_some(name)
}

/// How many times one import may lead to another before the name is
/// given up on: `from web import page`, which `web` has from
/// `.render`.
const MOST_HANDED_ON: usize = 4;

/// Everything read, laid out for looking through.
struct Map<'a> {
    files: &'a [&'a File],
    /// The files by path, to find a module's among.
    modules: Files<'a>,
    /// What a language server said each function it was asked about
    /// calls: for each call it placed, by where the call's name ends,
    /// the functions it is to.
    told: HashMap<Node, HashMap<(u32, u32), Vec<Node>>>,
    /// For each file, for each of its functions, the function it is
    /// written inside, if it is inside one.
    outer: Vec<Vec<Option<usize>>>,
    /// The functions of each name, in each family.
    named: HashMap<(&'a str, &'a str), Vec<Node>>,
    /// For each node, the calls written in it and in no function
    /// inside it; and its sinks, the same.
    calls: HashMap<Node, Vec<usize>>,
    sinks: HashMap<Node, Vec<usize>>,
    /// For each node, the functions written straight inside it.
    inner: HashMap<Node, Vec<usize>>,
    /// For each node, the calls that may be to it: the node the call
    /// is written in, which of its file's calls it is, and how it was
    /// worked out.
    callers: HashMap<Node, Vec<(Node, usize, Target)>>,
}

/// The function of `functions` that `bytes` is inside and that is
/// inside every other it is inside of. `not` is one to leave out: a
/// function is not inside itself.
fn innermost(
    functions: &[Function],
    bytes: &std::ops::Range<usize>,
    not: Option<usize>,
) -> Option<usize> {
    functions
        .iter()
        .enumerate()
        .filter(|(index, function)| {
            Some(*index) != not
                && function.bytes.start <= bytes.start
                && bytes.end <= function.bytes.end
        })
        // One function of the same extent as another is not inside it.
        .filter(|(_, function)| not.is_none_or(|not| functions[not].bytes != function.bytes))
        .min_by_key(|(_, function)| function.bytes.len())
        .map(|(index, _)| index)
}

/// Which of a file's functions have a name and make a call that is
/// written in them and in no function inside them: the ones a
/// language server can usefully be asked about, in the order of the
/// file.
#[must_use]
pub fn calling(facts: &Facts) -> Vec<usize> {
    let mut calling: Vec<usize> = facts
        .calls
        .iter()
        .filter_map(|call| innermost(&facts.functions, &call.bytes, None))
        .filter(|function| !facts.functions[*function].name.is_empty())
        .collect();
    calling.sort_unstable();
    calling.dedup();
    calling
}

impl<'a> Map<'a> {
    fn new(files: &'a [&'a File], told: &[Told], bounds: &Bounds) -> Self {
        let mut map = Self {
            files,
            modules: Files::new(files.iter().map(|file| file.path.as_str())),
            told: HashMap::new(),
            outer: Vec::new(),
            named: HashMap::new(),
            calls: HashMap::new(),
            sinks: HashMap::new(),
            inner: HashMap::new(),
            callers: HashMap::new(),
        };
        for (file, read) in files.iter().enumerate() {
            let functions = &read.facts.functions;
            let node = |function: Option<usize>| Node { file, function };
            let outer: Vec<Option<usize>> = (0..functions.len())
                .map(|index| innermost(functions, &functions[index].bytes, Some(index)))
                .collect();
            for (index, function) in functions.iter().enumerate() {
                if !function.name.is_empty() {
                    map.named
                        .entry((read.family.as_str(), function.name.as_str()))
                        .or_default()
                        .push(node(Some(index)));
                }
                // The top of a file is not a function its functions are
                // written inside: what is read there is not, for that,
                // within reach of all of them.
                if let Some(outer) = outer[index] {
                    map.inner.entry(node(Some(outer))).or_default().push(index);
                }
            }
            map.outer.push(outer);
            for (index, call) in read.facts.calls.iter().enumerate() {
                map.calls
                    .entry(node(innermost(functions, &call.bytes, None)))
                    .or_default()
                    .push(index);
            }
            for (index, sink) in read.facts.sinks.iter().enumerate() {
                map.sinks
                    .entry(node(innermost(functions, &sink.bytes, None)))
                    .or_default()
                    .push(index);
            }
        }
        map.told = map.said(told);
        // Who may call whom, the other way round.
        let mut callers: HashMap<Node, Vec<(Node, usize, Target)>> = HashMap::new();
        for (file, read) in files.iter().enumerate() {
            for (index, call) in read.facts.calls.iter().enumerate() {
                let from = Node {
                    file,
                    function: innermost(&read.facts.functions, &call.bytes, None),
                };
                for target in map.targets(file, call, bounds) {
                    callers
                        .entry(target.node)
                        .or_default()
                        .push((from, index, target));
                }
            }
        }
        map.callers = callers;
        map
    }

    /// What `told`, a language server's word on who calls whom, says
    /// in terms of what was read: for each function it was asked
    /// about that is one of these, each call it placed in one of
    /// these.
    fn said(&self, told: &[Told]) -> HashMap<Node, HashMap<(u32, u32), Vec<Node>>> {
        if told.is_empty() {
            return HashMap::new();
        }
        let by_path: HashMap<&str, usize> = self
            .files
            .iter()
            .enumerate()
            .map(|(index, file)| (file.path.as_str(), index))
            .collect();
        // The function of a file whose name is at a place, or holds it.
        let function_at = |file: usize, at: Place| {
            let functions = &self.files[file].facts.functions;
            let starts = (at.line, at.column);
            functions
                .iter()
                .position(|function| function.at == at)
                .or_else(|| {
                    functions.iter().position(|function| {
                        (function.at.line, function.at.column) <= starts
                            && starts < (function.at.end_line, function.at.end_column)
                    })
                })
        };
        let mut said: HashMap<Node, HashMap<(u32, u32), Vec<Node>>> = HashMap::new();
        for one in told {
            let Some(&file) = by_path.get(one.file.as_str()) else {
                continue;
            };
            let Some(function) = function_at(file, one.function) else {
                continue;
            };
            let calls = said
                .entry(Node {
                    file,
                    function: Some(function),
                })
                .or_default();
            for call in &one.calls {
                // A call to what is not a function that was read (a
                // class, something outside the folder) is placed all
                // the same: it is known not to be to any of these.
                let to = calls
                    .entry((call.at.end_line, call.at.end_column))
                    .or_default();
                if let Some(&to_file) = by_path.get(call.to_file.as_str())
                    && let Some(function) = function_at(to_file, call.to)
                {
                    let node = Node {
                        file: to_file,
                        function: Some(function),
                    };
                    if !to.contains(&node) {
                        to.push(node);
                    }
                }
            }
        }
        said
    }

    /// The functions the call `call`, written in file `file`, may be
    /// to. What a language server said of it comes first; then what
    /// the file imports; and failing both, the functions of the name
    /// it ends in.
    fn targets(&self, file: usize, call: &Call, bounds: &Bounds) -> Vec<Target> {
        if let Some(told) = self.told_of(file, call) {
            return told;
        }
        if let Some(imported) = self.imported(file, call, bounds) {
            return imported;
        }
        self.named_alike(file, call, bounds)
    }

    /// What a language server said the call `call`, written in file
    /// `file`, is to. None if the function it is written in was not
    /// asked about, or the server did not place this call.
    fn told_of(&self, file: usize, call: &Call) -> Option<Vec<Target>> {
        if self.told.is_empty() {
            return None;
        }
        let from = Node {
            file,
            function: innermost(&self.files[file].facts.functions, &call.bytes, None),
        };
        // What is called ends in its name, which is what a server
        // marks.
        let to = self
            .told
            .get(&from)?
            .get(&(call.at.end_line, call.at.end_column))?;
        Some(
            to.iter()
                .map(|node| Target {
                    node: *node,
                    resolved: Resolved::Server,
                    confidence: BY_THE_SERVER,
                })
                .collect(),
        )
    }

    /// The functions the call `call`, written in file `file`, is to by
    /// what the file imports. None if it is not a call of anything
    /// imported, or the import does not say which function is meant:
    /// its module is not among the files, or has nothing of the name.
    fn imported(&self, file: usize, call: &Call, bounds: &Bounds) -> Option<Vec<Target>> {
        let facts = &self.files[file].facts;
        let how = facts.modules?;
        if facts.imports.is_empty() {
            return None;
        }
        let callee: String = call
            .callee
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect();
        let callee = callee.replace("?.", ".").replace("!.", ".");
        // What is called starts with what the file calls an import:
        // the longest such, for `a.b` of `import a.b`.
        let (import, rest) = facts
            .imports
            .iter()
            .filter_map(|import| {
                let rest = callee.strip_prefix(import.local.as_str())?;
                (rest.is_empty() || rest.starts_with('.')).then_some((import, rest))
            })
            .max_by_key(|(import, _)| import.local.len())?;
        let rest: Vec<&str> = rest.split('.').filter(|part| !part.is_empty()).collect();
        let importer = self.files[file].path.as_str();
        let meant = match (&import.what, rest.as_slice()) {
            (Imported::Name(name), []) => self.named_in(how, importer, &import.module, name, 0),
            (Imported::Module | Imported::Default, []) => {
                self.default_of(how, importer, &import.module, 0)
            }
            (Imported::Module | Imported::Default, [name]) => {
                self.named_in(how, importer, &import.module, name, 0)
            }
            // `store.db.run(q)` of `import store`, and `db.run(q)` of
            // `from store import db`: a module under the one named.
            (what, [between @ .., name]) if how == Modules::Python => {
                let mut module = import.module.clone();
                if let Imported::Name(part) = what {
                    module = under(&module, part);
                }
                for part in between {
                    module = under(&module, part);
                }
                self.named_in(how, importer, &module, name, 0)
            }
            _ => None,
        }?;
        if meant.len() > bounds.ambiguity {
            return Some(Vec::new());
        }
        let resolved = Resolved::Import {
            candidates: meant.len(),
        };
        let confidence = IMPORTED / meant.len() as f32;
        Some(
            meant
                .into_iter()
                .map(|node| Target {
                    node,
                    resolved,
                    confidence,
                })
                .collect(),
        )
    }

    /// The functions called `name` in file `file`: those at its top,
    /// if any are, and else all of them.
    fn functions_named(&self, file: usize, name: &str) -> Vec<Node> {
        let named: Vec<usize> = self.files[file]
            .facts
            .functions
            .iter()
            .enumerate()
            .filter(|(_, function)| function.name == name)
            .map(|(index, _)| index)
            .collect();
        let top: Vec<usize> = named
            .iter()
            .copied()
            .filter(|index| self.outer[file][*index].is_none())
            .collect();
        if top.is_empty() { named } else { top }
            .into_iter()
            .map(|index| Node {
                file,
                function: Some(index),
            })
            .collect()
    }

    /// The functions the module `module`, imported by the file at
    /// `importer`, hands out as `name`. None if the module is not
    /// among the files or has nothing of the name.
    fn named_in(
        &self,
        how: Modules,
        importer: &str,
        module: &str,
        name: &str,
        handed_on: usize,
    ) -> Option<Vec<Node>> {
        let file = self.modules.module(how, importer, module)?;
        let facts = &self.files[file].facts;
        // What it hands out under that name, written under another.
        let mut meant: Vec<Node> = Vec::new();
        for export in &facts.exports {
            if export.name.as_deref() != Some(name) {
                continue;
            }
            match export.function {
                Some(function) => meant.push(Node {
                    file,
                    function: Some(function),
                }),
                None => meant.extend(self.functions_named(file, &export.local)),
            }
        }
        if meant.is_empty() {
            meant = self.functions_named(file, name);
        }
        if !meant.is_empty() {
            return Some(meant);
        }
        // Or what it has from another module and hands on.
        if handed_on >= MOST_HANDED_ON {
            return None;
        }
        let import = facts.imports.iter().find(|import| import.local == name)?;
        let (how, importer) = (facts.modules?, self.files[file].path.as_str());
        match &import.what {
            Imported::Name(name) => {
                self.named_in(how, importer, &import.module, name, handed_on + 1)
            }
            Imported::Default => self.default_of(how, importer, &import.module, handed_on + 1),
            Imported::Module => None,
        }
    }

    /// The function the module `module`, imported by the file at
    /// `importer`, hands out as its default. None if the module is not
    /// among the files or does not say.
    fn default_of(
        &self,
        how: Modules,
        importer: &str,
        module: &str,
        handed_on: usize,
    ) -> Option<Vec<Node>> {
        let file = self.modules.module(how, importer, module)?;
        let facts = &self.files[file].facts;
        let export = facts.exports.iter().find(|export| export.name.is_none())?;
        if let Some(function) = export.function {
            return Some(vec![Node {
                file,
                function: Some(function),
            }]);
        }
        let meant = self.functions_named(file, &export.local);
        if !meant.is_empty() {
            return Some(meant);
        }
        if handed_on >= MOST_HANDED_ON {
            return None;
        }
        let import = facts
            .imports
            .iter()
            .find(|import| import.local == export.local)?;
        let (how, importer) = (facts.modules?, self.files[file].path.as_str());
        match &import.what {
            Imported::Name(name) => {
                self.named_in(how, importer, &import.module, name, handed_on + 1)
            }
            Imported::Default => self.default_of(how, importer, &import.module, handed_on + 1),
            Imported::Module => None,
        }
    }

    /// The functions the call `call`, written in file `file`, may be
    /// to by its name alone: those of the name it ends in. One in the
    /// calling file is taken to be the one meant; failing that, each
    /// one there is, unless there are too many for the name to say
    /// anything.
    fn named_alike(&self, file: usize, call: &Call, bounds: &Bounds) -> Vec<Target> {
        let Some(name) = last_name(&call.callee) else {
            return Vec::new();
        };
        let Some(all) = self.named.get(&(self.files[file].family.as_str(), name)) else {
            return Vec::new();
        };
        let here: Vec<Node> = all
            .iter()
            .copied()
            .filter(|node| node.file == file)
            .collect();
        let (same_file, meant) = if here.is_empty() {
            (false, all.clone())
        } else {
            (true, here)
        };
        if meant.len() > bounds.ambiguity {
            return Vec::new();
        }
        let resolved = Resolved::Name {
            candidates: meant.len(),
            same_file,
        };
        let confidence = if same_file { IN_THE_FILE } else { ELSEWHERE } / meant.len() as f32;
        meant
            .into_iter()
            .map(|node| Target {
                node,
                resolved,
                confidence,
            })
            .collect()
    }

    fn function(&self, node: Node) -> Option<&'a Function> {
        node.function
            .map(|index| &self.files[node.file].facts.functions[index])
    }

    /// What a report calls the function `node` is: its name, empty if
    /// it has none, or None for the top of a file.
    fn name(&self, node: Node) -> Option<String> {
        self.function(node).map(|function| function.name.clone())
    }

    /// Where `node` is: its function's name, or the top of its file.
    fn at(&self, node: Node) -> Place {
        self.function(node)
            .map_or(Place::default(), |function| function.at)
    }

    fn end(&self, node: Node, site: &Site) -> End {
        End {
            rule: site.rule.clone(),
            kind: site.kind.clone(),
            file: self.files[node.file].path.clone(),
            function: self.name(node),
            function_at: self.function(node).map(|function| function.at),
            at: site.at,
            text: site.text.clone(),
        }
    }
}

/// A move: where it went, and how.
struct Step {
    /// The step before it. None for where the source is.
    before: Option<usize>,
    node: Node,
    /// Whether the path may still go back up to a caller from here.
    rising: bool,
    /// How many times it has gone back up.
    risen: usize,
    /// How many moves it is from the source.
    depth: usize,
    /// The byte of the node's file from which the data is there: what
    /// ends before it is not reached.
    since: usize,
    /// The move that came here. None for where the source is.
    hop: Option<Hop>,
}

/// The paths from sources to sinks through `files`, within `bounds`.
///
/// From each source, the nearest places are looked at first, so the
/// paths kept from it to any one sink are the shortest there are. A
/// path never goes through one function twice.
#[must_use]
pub fn paths(files: &[File], bounds: &Bounds) -> Found {
    paths_told(files, &[], bounds)
}

/// The paths from sources to sinks through `files`, within `bounds`,
/// with what a language server said of who calls whom (`told`) taken
/// before what imports and names say.
#[must_use]
pub fn paths_told<F: Borrow<File>>(files: &[F], told: &[Told], bounds: &Bounds) -> Found {
    let files: Vec<&File> = files.iter().map(Borrow::borrow).collect();
    let files = files.as_slice();
    let map = Map::new(files, told, bounds);
    let mut found: Vec<Path> = Vec::new();
    let mut truncated = false;
    let mut taken = 0_usize;
    'sources: for (file, read) in files.iter().enumerate() {
        for source in &read.facts.sources {
            let start = Node {
                file,
                function: innermost(&read.facts.functions, &source.bytes, None),
            };
            let mut steps = vec![Step {
                before: None,
                node: start,
                rising: true,
                risen: 0,
                depth: 0,
                since: source.bytes.start,
                hop: None,
            }];
            let mut waiting: VecDeque<usize> = VecDeque::from([0]);
            // How many times each place has been come to, each way,
            // and how many paths each sink has been reached by.
            let mut come: HashMap<(Node, bool), usize> = HashMap::from([((start, true), 1)]);
            let mut reached: HashMap<(usize, usize), usize> = HashMap::new();
            while let Some(at) = waiting.pop_front() {
                taken += 1;
                if taken > bounds.steps {
                    truncated = true;
                    break 'sources;
                }
                let (node, rising, risen, depth, since) = {
                    let step = &steps[at];
                    (step.node, step.rising, step.risen, step.depth, step.since)
                };
                let here = &files[node.file].facts;
                for sink in map.sinks.get(&node).into_iter().flatten() {
                    let site = &here.sinks[*sink];
                    let count = reached.entry((node.file, *sink)).or_default();
                    // What is written inside the source's own expression
                    // ran before the source had anything to hand it.
                    let inside_the_source = at == 0
                        && source.bytes.start <= site.bytes.start
                        && site.bytes.end <= source.bytes.end;
                    if site.bytes.end <= since || inside_the_source || *count >= bounds.each {
                        continue;
                    }
                    *count += 1;
                    // The moves that came here, the first first.
                    let mut hops: Vec<Hop> = Vec::new();
                    let mut back = Some(at);
                    while let Some(step) = back {
                        hops.extend(steps[step].hop.clone());
                        back = steps[step].before;
                    }
                    hops.reverse();
                    found.push(Path {
                        source: map.end(start, source),
                        confidence: hops.iter().map(|hop| hop.confidence).product(),
                        hops,
                        sink: map.end(node, site),
                    });
                    if found.len() > bounds.limit {
                        truncated = true;
                        break 'sources;
                    }
                }
                if depth >= bounds.depth {
                    continue;
                }
                // Whether a place is already on the way here.
                let on_the_way = |steps: &[Step], to: Node| {
                    let mut back = Some(at);
                    while let Some(step) = back {
                        if steps[step].node == to {
                            return true;
                        }
                        back = steps[step].before;
                    }
                    false
                };
                let mut go = |steps: &mut Vec<Step>,
                              to: Node,
                              rising: bool,
                              risen: usize,
                              since: usize,
                              hop: Hop| {
                    let count = come.entry((to, rising)).or_default();
                    if *count >= bounds.each || on_the_way(steps, to) {
                        return;
                    }
                    *count += 1;
                    steps.push(Step {
                        before: Some(at),
                        node: to,
                        rising,
                        risen,
                        depth: depth + 1,
                        since,
                        hop: Some(hop),
                    });
                    waiting.push_back(steps.len() - 1);
                };
                let hop = |kind: HopKind,
                           written_in: usize,
                           at: Place,
                           from: Node,
                           to: Node,
                           target: &Target| Hop {
                    kind,
                    file: files[written_in].path.clone(),
                    at,
                    text: String::new(),
                    from: map.name(from),
                    to: map.name(to),
                    to_file: files[to.file].path.clone(),
                    to_at: map.at(to),
                    resolved: target.resolved,
                    confidence: target.confidence,
                };
                // Down: to what is called from here, once the data is
                // here.
                for index in map.calls.get(&node).into_iter().flatten() {
                    let call = &here.calls[*index];
                    if call.bytes.end <= since {
                        continue;
                    }
                    for target in map.targets(node.file, call, bounds) {
                        let hop = hop(
                            HopKind::Calls,
                            node.file,
                            call.at,
                            node,
                            target.node,
                            &target,
                        );
                        go(&mut steps, target.node, false, risen, 0, hop);
                    }
                }
                // Down: to the functions written inside this one.
                for inner in map.inner.get(&node).into_iter().flatten() {
                    let function = &here.functions[*inner];
                    if function.bytes.end <= since {
                        continue;
                    }
                    let to = Node {
                        file: node.file,
                        function: Some(*inner),
                    };
                    let written = Target {
                        node: to,
                        resolved: Resolved::Written,
                        confidence: WRITTEN_INSIDE,
                    };
                    let hop = hop(
                        HopKind::Encloses,
                        node.file,
                        function.at,
                        node,
                        to,
                        &written,
                    );
                    go(&mut steps, to, false, risen, 0, hop);
                }
                // Back up: to whoever calls this, as what it hands
                // back, from where they call it on.
                if rising && risen < bounds.returns {
                    for (caller, index, target) in map.callers.get(&node).into_iter().flatten() {
                        let call = &files[caller.file].facts.calls[*index];
                        let handed = Target {
                            confidence: target.confidence * HANDED_BACK,
                            ..*target
                        };
                        let hop = hop(
                            HopKind::Returns,
                            caller.file,
                            call.at,
                            node,
                            *caller,
                            &handed,
                        );
                        go(&mut steps, *caller, true, risen + 1, call.bytes.start, hop);
                    }
                }
            }
        }
    }
    // The shortest first; then as the files and what is in them are
    // in order. Looking went source by source, so they come in that
    // order already, and the sort keeps it.
    found.sort_by_key(|path| path.hops.len());
    if found.len() > bounds.limit {
        found.truncate(bounds.limit);
        truncated = true;
    }
    Found {
        paths: found,
        truncated,
    }
}
