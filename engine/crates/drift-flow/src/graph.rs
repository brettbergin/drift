//! The ways by calls from a source to a sink.
//!
//! Every function is a place data can be, and so is the top of every
//! file. Data moves from one to another three ways: down a call, to
//! the function called; back up a call, to the caller, as what the
//! function called hands back; and from a function to one written
//! inside it, which sees what the outer one holds. A path is a source,
//! some of those moves, and a sink in the place they end at.
//!
//! At each move something that holds the data must be handed on, by
//! name (`crate::link`): a call names it, a function hands it back,
//! the sink is handed it. And order is kept to: what is written
//! wholly before the data is there cannot be reached by it. A path goes back up before it goes down, never after: what a
//! function is handed, it is not taken to hand back to its other
//! callers.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::rc::Rc;

use serde::Serialize;

use crate::link::{self, Statements};
use crate::resolve::Folder;
use crate::review::fingerprint;
use crate::{Call, Facts, Function, Place, Review, Site, indent, shown};

/// A file, read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct File {
    /// Its path, as a report names it.
    pub path: String,
    /// The languages whose code calls each other's that it is one of:
    /// a call is looked for among the functions of its own family.
    pub family: String,
    /// What was found in it.
    pub facts: Facts,
}

/// The family of a file that is no code but says where a folder's
/// packages are: a `go.mod`, a `Cargo.toml` ([`File::manifest`]).
pub const MANIFEST: &str = "manifest";

/// The name of the file that says where the packages of `family`'s
/// languages are, if one does.
#[must_use]
pub fn manifest_of(family: &str) -> Option<&'static str> {
    match family {
        "go" => Some("go.mod"),
        "rust" => Some("Cargo.toml"),
        _ => None,
    }
}

impl File {
    /// A `go.mod` or a `Cargo.toml` at `path`, whose text is `text`,
    /// as a file among those read: it has no functions and no calls,
    /// and what a call into another file of its language is to is
    /// worked out with it (`crate::resolve`).
    #[must_use]
    pub fn manifest(path: &str, text: &str) -> Self {
        Self {
            path: path.to_string(),
            family: MANIFEST.to_string(),
            facts: Facts {
                text: text.into(),
                ..Facts::default()
            },
        }
    }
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
    /// How much space was taken from the start of its line to show it,
    /// in UTF-16 units: where `text` starts on the line.
    pub indent: u32,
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
    /// By import: the function called is one of `candidates` of the
    /// name imported, in the file the import names.
    Import {
        /// How many functions of the name that file has.
        candidates: usize,
    },
    /// By where it is written: one function is inside the other.
    Written,
    /// By a language server: the function called is one of
    /// `candidates` the server said the call reaches.
    Server {
        /// How many functions the server said it may reach.
        candidates: usize,
    },
}

/// A place in a file a language server named. Lines count from 0, and
/// columns are in UTF-16 units, as in [`Place`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spot {
    /// The file, by the path it has among those looked through.
    pub file: String,
    /// Its line.
    pub line: u32,
    /// Its column.
    pub column: u32,
}

/// What a language server said a call reaches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// Where the call is: somewhere in what it calls (the name, for
    /// `db.run`, `run`).
    pub at: Spot,
    /// The name of the function it reaches. None for a call the server
    /// says reaches nothing in the folder, as does one to a file not
    /// looked through: a library's. A call no answer is about is
    /// worked out by name.
    pub to: Option<Spot>,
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
    /// How much space was taken from the start of its line to show it,
    /// in UTF-16 units: where `text` starts on the line.
    pub indent: u32,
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
    /// What it is known by from one look to the next: the rule at each
    /// end and the functions it goes through, and not where any of it
    /// is, so that it stays the same while lines move about it.
    pub fingerprint: String,
    /// What a person has said of it, if anything ([`Found::reviewed`]).
    pub review: Option<Review>,
    /// How it stands against a change, if the look was compared with
    /// what the folder was before one ([`Found::compared`]).
    pub changed: Option<Changed>,
}

/// How a path stands against a change to the folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Changed {
    /// Whether a step of it is on a line the change wrote.
    pub touched: bool,
    /// Whether it was not there before the change: no path of its
    /// fingerprint was.
    pub new: bool,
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
    /// Says of each path how it stands against a change: `touched`
    /// answers whether any of lines `1` to `2` of file `0` (from 0,
    /// both counted) changed, and `before` is the fingerprint of every
    /// path there was before the change.
    pub fn compared(
        &mut self,
        touched: impl Fn(&str, u32, u32) -> bool,
        before: &std::collections::HashSet<String>,
    ) {
        for path in &mut self.paths {
            let ends = [&path.source, &path.sink];
            let on_a_line = ends
                .iter()
                .any(|end| touched(&end.file, end.at.line, end.at.end_line))
                || path
                    .hops
                    .iter()
                    .any(|hop| touched(&hop.file, hop.at.line, hop.at.end_line));
            path.changed = Some(Changed {
                touched: on_a_line,
                new: !before.contains(&path.fingerprint),
            });
        }
    }

    /// Fills in the line of every hop, asking `line` for line `1` of
    /// file `0` (counted from 0), as it is in the file: it is made fit
    /// to show here.
    pub fn show(&mut self, mut line: impl FnMut(&str, u32) -> Option<String>) {
        for hop in self.paths.iter_mut().flat_map(|path| &mut path.hops) {
            if let Some(text) = line(&hop.file, hop.at.line) {
                hop.text = shown(&text);
                hop.indent = indent(&text);
            }
        }
    }
}

/// How far a hop is trusted: a call to a function of the right name in
/// the calling file, one to a function elsewhere, one to a function of
/// the file a name is imported from, one function written inside
/// another; and what handing back is trusted less than handing on by.
const IN_THE_FILE: f32 = 0.8;
const IMPORTED: f32 = 0.9;
const ELSEWHERE: f32 = 0.6;
const WRITTEN_INSIDE: f32 = 0.9;
const HANDED_BACK: f32 = 0.7;
/// How far a call a language server worked out is trusted.
const BY_THE_SERVER: f32 = 0.95;

/// A place data can be: a function of a file, or the top of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Node {
    pub(crate) file: usize,
    /// Which of the file's functions. None is the top of the file.
    pub(crate) function: Option<usize>,
}

/// One function a call may be to.
#[derive(Clone, Copy)]
pub(crate) struct Target {
    pub(crate) node: Node,
    pub(crate) resolved: Resolved,
    pub(crate) confidence: f32,
    /// Whether it was worked out by where its language says names are
    /// (`crate::resolve`): nothing more of the import that led to it
    /// needs asking.
    pub(crate) exact: bool,
}

/// The name a callee ends in, if it ends in one: `run` of
/// `self.db.run`. None for what is called but is not a name.
pub(crate) fn last_name(callee: &str) -> Option<&str> {
    // `db.run`, and Rust's `db::run`, are both `run`.
    let name = callee
        .rsplit(['.', ':'])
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

/// Where a name a file imports is from.
struct Bound<'a> {
    /// The files of the folder the module is: none if it is from
    /// outside the folder.
    files: Vec<usize>,
    /// The name it has there. None if it is the module itself.
    name: Option<&'a str>,
}

/// The folder a path is in: empty for the top.
fn folder(path: &str) -> &str {
    path.rfind('/').map_or("", |slash| &path[..slash])
}

/// `path`, which is `folder`'s `relative`, with `.` and `..` gone.
/// None if it goes above the top.
fn joined(folder: &str, relative: &str) -> Option<String> {
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// Whether the imports of `family`'s languages are read ([`modules`],
/// `crate::resolve`): where they are not, a call from another file
/// can only be told by its name. Ruby's are not: a constant says
/// whose a call sent to it is, and nothing says whose a bare name is.
pub(crate) fn imports_known(family: &str) -> bool {
    matches!(family, "python" | "javascript" | "go" | "rust")
}

/// The files of `paths` that `module`, imported in the file at `from`,
/// is: by the way `family` names modules. None if that cannot be told
/// (a family whose imports are not known, a name a build tool makes
/// up); empty if it is outside the folder.
fn modules<'a>(
    family: &str,
    from: &str,
    module: &str,
    paths: &HashMap<&'a str, usize>,
    tails: &HashMap<&'a str, Vec<(&'a str, usize)>>,
) -> Option<Vec<usize>> {
    let file = |path: &str| paths.get(path).copied();
    match family {
        "python" => {
            let dots = module.len() - module.trim_start_matches('.').len();
            let dotted = module[dots..].replace('.', "/");
            let as_file = |path: &str| {
                let package = joined(path, "__init__.py")?;
                file(&format!("{path}.py")).or_else(|| file(&package))
            };
            if dots > 0 {
                // From the importing file's package, or one above it.
                let mut base = folder(from).to_string();
                for _ in 1..dots {
                    base = joined(&base, "..").unwrap_or_default();
                }
                let path = joined(&base, &dotted)?;
                return Some(as_file(&path).into_iter().collect());
            }
            // Beside the importing file, from the top, or anywhere a
            // path could be made to start.
            if let Some(found) = joined(folder(from), &dotted)
                .and_then(|path| as_file(&path))
                .or_else(|| as_file(&dotted))
            {
                return Some(vec![found]);
            }
            let ends = [format!("/{dotted}.py"), format!("/{dotted}/__init__.py")];
            // Only a file whose own name, or whose package's, is the
            // module's last can end so: the rest are not gone through.
            let last = dotted.rsplit('/').next().unwrap_or(&dotted);
            let mut found: Vec<usize> = tails
                .get(last)
                .into_iter()
                .flatten()
                .filter(|(path, _)| ends.iter().any(|end| path.ends_with(end.as_str())))
                .map(|(_, file)| *file)
                .collect();
            found.sort_unstable();
            Some(found)
        }
        "javascript" => {
            if !module.starts_with("./") && !module.starts_with("../") && module != "." {
                // A package, unless a build tool says what it is.
                let made_up = ["@/", "~/", "#", "/"]
                    .iter()
                    .any(|start| module.starts_with(start));
                return (!made_up).then(Vec::new);
            }
            let Some(path) = joined(folder(from), module) else {
                return Some(Vec::new());
            };
            let ends = ["", ".js", ".ts", ".tsx", ".jsx", ".mjs", ".cjs"];
            let found = ends
                .iter()
                .map(|end| format!("{path}{end}"))
                .chain(ends[1..].iter().map(|end| format!("{path}/index{end}")))
                .find_map(|path| file(&path));
            Some(found.into_iter().collect())
        }
        _ => None,
    }
}

/// Everything read, laid out for looking through.
pub(crate) struct Map<'a> {
    files: &'a [File],
    /// For each file, for each of its functions, the function it is
    /// written inside, if it is inside one.
    pub(crate) outer: Vec<Vec<Option<usize>>>,
    /// The functions of each name, in each family.
    named: HashMap<(&'a str, &'a str), Vec<Node>>,
    /// For each file, where each name it imports is from, where that
    /// can be told.
    bound: Vec<HashMap<&'a str, Bound<'a>>>,
    /// The files laid out by where Go, Rust and Ruby say names are.
    folder: Option<Folder<'a>>,
    /// The files by their paths; and the Python files by the name a
    /// module would know each by.
    paths: HashMap<&'a str, usize>,
    tails: HashMap<&'a str, Vec<(&'a str, usize)>>,
    /// For each node, the calls written in it and in no function
    /// inside it; and its sinks, the same.
    calls: HashMap<Node, Vec<usize>>,
    sinks: HashMap<Node, Vec<usize>>,
    /// For each node, the places marked in it, the same; a mark of
    /// all of a function is in that function.
    pub(crate) marks: HashMap<Node, Vec<usize>>,
    /// For each node, the functions written straight inside it.
    inner: HashMap<Node, Vec<usize>>,
    /// For each node, the calls that may be to it: the node the call
    /// is written in, which of its file's calls it is, and how it was
    /// worked out.
    pub(crate) callers: HashMap<Node, Vec<(Node, usize, Target)>>,
    /// For the calls a language server answered for, by their file and
    /// bytes, the functions it said they reach.
    known: HashMap<(usize, usize, usize), Vec<Node>>,
    /// Each file's statements, once they are wanted.
    statements: Vec<OnceCell<Statements>>,
    /// What each function holds what it is called with in, and what
    /// each call's answer is put in, once worked out.
    called: RefCell<HashMap<Node, Names>>,
    returned: RefCell<HashMap<(usize, usize), Names>>,
    /// The names written in each call, once wanted.
    written: RefCell<HashMap<(usize, usize), Names>>,
}

/// Names that hold a source's data.
type Names = Rc<HashSet<String>>;

/// What holds a source's data at a step of a path. None where that
/// cannot be told (a file whose text was not kept): everything there
/// is then taken to.
type Held = Option<Names>;

/// Whether `spot` is in `place`: on or after its start, before its end.
fn holds(place: &Place, spot: &Spot) -> bool {
    let (at, start, end) = (
        (spot.line, spot.column),
        (place.line, place.column),
        (place.end_line, place.end_column),
    );
    start <= at && (at < end || start == end)
}

/// The function of `functions` that `bytes` is inside and that is
/// inside every other it is inside of. `not` is one to leave out: a
/// function is not inside itself.
pub(crate) fn innermost(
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

impl<'a> Map<'a> {
    pub(crate) fn new(files: &'a [File], bounds: &Bounds, known: &[Known]) -> Self {
        let mut map = Self {
            files,
            outer: Vec::new(),
            named: HashMap::new(),
            bound: Vec::new(),
            folder: None,
            paths: HashMap::new(),
            tails: HashMap::new(),
            calls: HashMap::new(),
            sinks: HashMap::new(),
            marks: HashMap::new(),
            inner: HashMap::new(),
            callers: HashMap::new(),
            known: HashMap::new(),
            statements: files.iter().map(|_| OnceCell::new()).collect(),
            called: RefCell::default(),
            returned: RefCell::default(),
            written: RefCell::default(),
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
            for (index, mark) in read.facts.marks.iter().enumerate() {
                map.marks
                    .entry(node(innermost(functions, &mark.bytes, None)))
                    .or_default()
                    .push(index);
            }
        }
        map.folder = Some(Folder::new(files, &map.outer));
        let paths: HashMap<&str, usize> = files
            .iter()
            .enumerate()
            .map(|(file, read)| (read.path.as_str(), file))
            .collect();
        // The Python files by the name a module would know each by:
        // its own, or its folder's if it is a package's `__init__.py`.
        let mut tails: HashMap<&str, Vec<(&str, usize)>> = HashMap::new();
        for (path, file) in &paths {
            let tail = match path.strip_suffix("/__init__.py") {
                Some(package) => Some(package),
                None => path.strip_suffix(".py"),
            };
            if let Some(tail) = tail {
                let name = tail.rsplit('/').next().unwrap_or(tail);
                tails.entry(name).or_default().push((path, *file));
            }
        }
        for read in files {
            let mut bound = HashMap::new();
            for import in &read.facts.imports {
                let module =
                    |module: &str| modules(&read.family, &read.path, module, &paths, &tails);
                // What is taken from a package may be a module of it.
                let inner = import.name.as_deref().and_then(|name| {
                    let dot = if import.module.ends_with('.') {
                        ""
                    } else {
                        "."
                    };
                    let files = module(&format!("{}{dot}{name}", import.module))?;
                    (read.family == "python" && !files.is_empty()).then_some(files)
                });
                let bound_to = match inner {
                    Some(files) => Some(Bound { files, name: None }),
                    None => module(&import.module).map(|files| Bound {
                        files,
                        name: import.name.as_deref(),
                    }),
                };
                if let Some(to) = bound_to {
                    bound.insert(import.local.as_str(), to);
                }
            }
            map.bound.push(bound);
        }
        map.paths = paths;
        map.tails = tails;
        // What a server said, on the calls and the functions it is
        // about. A call it answered for reaches what it said and no
        // more: none, if that is in no file looked through.
        let file_of = |path: &str| files.iter().position(|read| read.path == path);
        for answer in known {
            let Some(file) = file_of(&answer.at.file) else {
                continue;
            };
            let Some(call) = files[file]
                .facts
                .calls
                .iter()
                .filter(|call| holds(&call.at, &answer.at))
                .min_by_key(|call| call.bytes.len())
            else {
                continue;
            };
            let reached = map
                .known
                .entry((file, call.bytes.start, call.bytes.end))
                .or_default();
            let to = answer.to.as_ref().and_then(|to| {
                let file = file_of(&to.file)?;
                let function = files[file]
                    .facts
                    .functions
                    .iter()
                    .position(|function| holds(&function.at, to))?;
                Some(Node {
                    file,
                    function: Some(function),
                })
            });
            if let Some(to) = to
                && !reached.contains(&to)
            {
                reached.push(to);
            }
        }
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

    /// The functions the call `call`, written in file `file`, may be
    /// to. Of a name the file imports, or a module's (`m.run`), those
    /// of the name in the file it is imported from, and none if it is
    /// from outside the folder. Otherwise those of the name it ends in:
    /// one in the calling file is taken to be the one meant; failing
    /// that, each one there is, unless there are too many for the name
    /// to say anything, or the call is of a method of the language's
    /// own (`Call::builtin`), whose name says nothing of the folder's.
    pub(crate) fn targets(&self, file: usize, call: &Call, bounds: &Bounds) -> Vec<Target> {
        if let Some(reached) = self.known.get(&(file, call.bytes.start, call.bytes.end)) {
            let resolved = Resolved::Server {
                candidates: reached.len(),
            };
            let confidence = BY_THE_SERVER / reached.len().max(1) as f32;
            return reached
                .iter()
                .map(|&node| Target {
                    node,
                    resolved,
                    confidence,
                    exact: false,
                })
                .collect();
        }
        if let Some(reached) = self
            .folder
            .as_ref()
            .and_then(|folder| folder.reached(file, call))
            && !self.hidden(file, call)
        {
            return Self::told(file, &reached.nodes, reached.beside, bounds);
        }
        let Some(name) = last_name(&call.callee) else {
            return Vec::new();
        };
        // A Go parameter that shadows a package still shadows it in
        // the fallback resolver. Only name-based evidence remains.
        if let Some(targets) = self.imported(file, &call.callee, name, bounds)
            && !self.hidden(file, call)
        {
            return targets;
        }
        let Some(all) = self.named.get(&(self.files[file].family.as_str(), name)) else {
            return Vec::new();
        };
        let all: Vec<Node> = all
            .iter()
            .copied()
            .filter(|&node| self.callable(node, file, &call.bytes))
            .collect();
        if all.is_empty() {
            return Vec::new();
        }
        let here: Vec<Node> = all
            .iter()
            .copied()
            .filter(|node| node.file == file)
            .collect();
        let (same_file, meant) = if here.is_empty() {
            if call.builtin {
                return Vec::new();
            }
            (false, all)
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
                exact: false,
            })
            .collect()
    }

    /// Whether what `call`, written in file `file`, is called on is
    /// a value and no package, though the file imports a package of
    /// its name: in Go, something a function round the call is handed
    /// (`func wait(time clock) { time.Now() }`).
    pub(crate) fn hidden(&self, file: usize, call: &Call) -> bool {
        let read = &self.files[file];
        let Some((head, _)) = call.callee.split_once('.') else {
            return false;
        };
        if read.family != "go" {
            return false;
        }
        let functions = &read.facts.functions;
        let mut function = innermost(functions, &call.bytes, None);
        while let Some(index) = function {
            let handed = read
                .facts
                .text
                .get(functions[index].bytes.clone())
                .is_some_and(|written| crate::resolve::handed_in_go(written, head.trim()));
            if handed {
                return true;
            }
            function = self.outer[file][index];
        }
        false
    }

    /// The functions `reached`, which a call in file `file` was worked
    /// out to be to by where its language says names are: by import;
    /// or as names of the calling file if they are all in it; or, if
    /// `beside`, as names of the files of its own package, which is
    /// by name and trusted as an import is. None of them if there are
    /// too many for that to say anything.
    fn told(file: usize, reached: &[Node], beside: bool, bounds: &Bounds) -> Vec<Target> {
        if reached.is_empty() || reached.len() > bounds.ambiguity {
            return Vec::new();
        }
        let candidates = reached.len();
        let same_file = reached.iter().all(|node| node.file == file);
        let (resolved, trust) = if same_file || beside {
            (
                Resolved::Name {
                    candidates,
                    same_file,
                },
                if same_file { IN_THE_FILE } else { IMPORTED },
            )
        } else {
            (Resolved::Import { candidates }, IMPORTED)
        };
        reached
            .iter()
            .map(|&node| Target {
                node,
                resolved,
                confidence: trust / candidates as f32,
                exact: true,
            })
            .collect()
    }

    /// Whether `node` can be called by its name from `bytes` of `file`:
    /// a function whose name is bound inside another function is that
    /// function's own, and is called by it only from inside that one.
    fn callable(&self, node: Node, file: usize, bytes: &std::ops::Range<usize>) -> bool {
        let Some(index) = node.function else {
            return true;
        };
        let functions = &self.files[node.file].facts.functions;
        if !functions[index].local {
            return true;
        }
        match self.outer[node.file][index] {
            None => true,
            Some(outer) => {
                let within = &functions[outer].bytes;
                node.file == file && within.start <= bytes.start && bytes.end <= within.end
            }
        }
    }

    /// The functions a call to `callee`, which ends in `name`, is to
    /// by what file `file` imports. None if no import says, or the file
    /// it names has no function of the name (it may hand on another's).
    fn imported(
        &self,
        file: usize,
        callee: &str,
        name: &str,
        bounds: &Bounds,
    ) -> Option<Vec<Target>> {
        let callee: String = callee
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect();
        let callee = callee.replace("?.", ".").replace("!.", ".");
        let bound = &self.bound[file];
        // Through a module from outside the folder, however far in:
        // `os.path.join` is the library's, as `os.getcwd` is.
        if let Some((head, _)) = callee.split_once('.')
            && let Some(Bound { files, name: None }) = bound.get(head)
            && files.is_empty()
        {
            return Some(Vec::new());
        }
        let (files, called) = match callee
            .strip_suffix(name)
            .and_then(|rest| rest.strip_suffix('.'))
        {
            // A module's: `m.run`.
            Some(module) => match bound.get(module) {
                Some(Bound { files, name: None }) => (files, name),
                _ => return None,
            },
            // A name: `run`, or a module called as a function.
            None => {
                let to = bound.get(name)?;
                (&to.files, to.name.unwrap_or(name))
            }
        };
        if files.is_empty() {
            return Some(Vec::new());
        }
        let mut meant = Vec::new();
        let mut candidates = 0;
        for &target in files {
            let aliases = &self.files[target].facts.layout.exports;
            let mut names = aliases
                .iter()
                .filter(|(public, _)| public == called)
                .map(|(_, local)| local.as_str())
                .peekable();
            let direct = names.peek().is_none().then_some(called);
            for local in names.chain(direct) {
                let before = meant.len();
                if let Some(nodes) = self.named.get(&(self.files[file].family.as_str(), local)) {
                    meant.extend(nodes.iter().copied().filter(|node| node.file == target));
                }
                // An unresolved alternative export still makes the binding
                // ambiguous. Ordinary package files need not each define it.
                candidates += (meant.len() - before).max(usize::from(direct.is_none()));
            }
        }
        if meant.is_empty() {
            return None;
        }
        if candidates > bounds.ambiguity {
            return Some(Vec::new());
        }
        let resolved = Resolved::Import { candidates };
        let confidence = IMPORTED / candidates as f32;
        Some(
            meant
                .into_iter()
                .map(|node| Target {
                    node,
                    resolved,
                    confidence,
                    exact: false,
                })
                .collect(),
        )
    }

    /// The files of the folder's that file `file` imports, where an
    /// import names exactly one.
    pub(crate) fn imported_files(&self, file: usize) -> impl Iterator<Item = usize> + '_ {
        self.bound[file]
            .values()
            .filter(|bound| bound.files.len() == 1)
            .map(|bound| bound.files[0])
    }

    /// The files of the folder's that file `file` takes in beside
    /// what its imports name: by a call the runtime's table says
    /// takes a module in by its name or a file in by its path, by an
    /// import that gives what it takes in no name, by a module it
    /// declares (`crate::Loaded`), and in Go by a package it imports,
    /// whatever it calls it. Each where what is written names files
    /// that are there: a name or a path that leads to none says
    /// nothing.
    pub(crate) fn taken_in_files(&self, file: usize) -> Vec<usize> {
        let read = &self.files[file];
        let mut found: Vec<usize> = self
            .folder
            .as_ref()
            .map(|folder| folder.imported_files(file))
            .unwrap_or_default();
        let here = folder(&read.path);
        let at = |path: &str| self.paths.get(path).copied();
        for loaded in &read.facts.loads {
            let handed = loaded.handed.as_str();
            let mut named: Vec<usize> = Vec::new();
            if loaded.path {
                // From the file's own folder, or from the top of the
                // folder, where a program is started; as it is
                // written, or with what its language's files end in.
                let ends: &[&str] = match read.family.as_str() {
                    "ruby" => &["", ".rb"],
                    _ => &[""],
                };
                for base in [here, ""] {
                    let Some(path) = joined(base, handed) else {
                        continue;
                    };
                    named.extend(ends.iter().filter_map(|end| at(&format!("{path}{end}"))));
                }
            } else if read.family == "rust" {
                // `mod wire;`: beside a file that is its folder's own
                // module, under the file's name otherwise.
                let stem = read
                    .path
                    .rsplit('/')
                    .next()
                    .and_then(|name| name.strip_suffix(".rs"))
                    .unwrap_or_default();
                let base = if matches!(stem, "mod" | "lib" | "main") {
                    here.to_string()
                } else {
                    joined(here, stem).unwrap_or_default()
                };
                for end in [".rs", "/mod.rs"] {
                    named
                        .extend(joined(&base, handed).and_then(|path| at(&format!("{path}{end}"))));
                }
            } else if let Some(files) =
                modules(&read.family, &read.path, handed, &self.paths, &self.tails)
            {
                named = files;
            }
            for one in named {
                if one != file && !found.contains(&one) {
                    found.push(one);
                }
            }
        }
        found
    }

    /// Whether `local`, a name file `file` imports, is worked out to
    /// be from a file of the folder's.
    pub(crate) fn imported_from_folder(&self, file: usize, local: &str) -> bool {
        self.bound[file]
            .get(local)
            .is_some_and(|bound| !bound.files.is_empty())
    }

    /// The text of `file`, if it was kept.
    fn text(&self, file: usize) -> Option<&'a str> {
        let text: &str = &self.files[file].facts.text;
        (!text.is_empty()).then_some(text)
    }

    fn statements(&self, file: usize, text: &str) -> &Statements {
        self.statements[file].get_or_init(|| Statements::of(text))
    }

    /// All of `node`, as bytes of its file: its function, or the file.
    fn extent(&self, node: Node, text: &str) -> Range<usize> {
        self.function(node)
            .map_or(0..text.len(), |function| function.bytes.clone())
    }

    /// Whether the sink at `site` is handed what `held` names,
    /// or what is written at `origin`.
    fn reached(site: &Site, held: &Held, origin: Option<&Range<usize>>) -> bool {
        let (Some(held), Some((bytes, names))) = (held, &site.handed) else {
            return true;
        };
        origin.is_some_and(|origin| bytes.start <= origin.start && origin.end <= bytes.end)
            || names.iter().any(|name| held.contains(name))
    }

    /// Whether call `index` of `file` is handed what `held` names, or
    /// what is written at `origin`: it names one, in what it is called
    /// on or what it is handed, or is around it.
    fn handed_on(
        &self,
        file: usize,
        index: usize,
        held: &Held,
        origin: Option<&Range<usize>>,
    ) -> bool {
        let (Some(held), Some(text)) = (held, self.text(file)) else {
            return true;
        };
        let call = &self.files[file].facts.calls[index];
        if origin
            .is_some_and(|origin| call.bytes.start <= origin.start && origin.end <= call.bytes.end)
        {
            return true;
        }
        let written = Rc::clone(
            self.written
                .borrow_mut()
                .entry((file, index))
                .or_insert_with(|| {
                    Rc::new(link::named(&text[call.bytes.clone()]).into_iter().collect())
                }),
        );
        written.iter().any(|name| held.contains(name))
    }

    /// The names a function starts with what it is called with in:
    /// those written where it starts, and what a shell's or
    /// JavaScript's function is handed without a name.
    fn handed_as(&self, node: Node, text: &str) -> HashSet<String> {
        let mut seed: HashSet<String> = self
            .function(node)
            .map(|function| link::header(text, &function.bytes))
            .unwrap_or_default()
            .into_iter()
            .collect();
        match self.files[node.file].family.as_str() {
            "javascript" => {
                seed.insert("arguments".to_string());
            }
            "python" => {}
            _ => {
                seed.insert(link::POSITIONAL.to_string());
            }
        }
        seed
    }

    /// What holds what the function `node` is called with: the names
    /// it is handed it as, and what those are put in.
    fn called(&self, node: Node) -> Held {
        let text = self.text(node.file)?;
        if let Some(had) = self.called.borrow().get(&node) {
            return Some(Rc::clone(had));
        }
        let held = Rc::new(link::held_within(
            text,
            self.statements(node.file, text),
            &self.extent(node, text),
            &self.handed_as(node, text),
        ));
        self.called.borrow_mut().insert(node, Rc::clone(&held));
        Some(held)
    }

    /// What holds data in the function `node` that the top of its
    /// file holds in `held`, if the function names any of it: what is
    /// put in a name outside every function is within reach of all of
    /// them. With what it is called with too, if `handed`.
    fn sees(&self, node: Node, held: &Names, handed: bool) -> Option<Names> {
        let text = self.text(node.file)?;
        let within = self.extent(node, text);
        let named: HashSet<String> = link::named(&text[within.clone()]).into_iter().collect();
        let mut seed: HashSet<String> = held
            .iter()
            .filter(|name| name.as_str() != link::POSITIONAL && named.contains(*name))
            .cloned()
            .collect();
        if seed.is_empty() {
            return None;
        }
        if handed {
            seed.extend(self.handed_as(node, text));
        }
        Some(Rc::new(link::held_within(
            text,
            self.statements(node.file, text),
            &within,
            &seed,
        )))
    }

    /// What holds data in function `inner` of `file`, written inside a
    /// function that holds it in `held`: the same names, which it
    /// sees; the names it is handed things as, if it is written in a
    /// statement that names one (`rows.forEach(row => ...)`); and what
    /// those are put in.
    fn enclosed(&self, file: usize, inner: usize, held: &Held) -> Held {
        let (Some(held), Some(text)) = (held, self.text(file)) else {
            return None;
        };
        let node = Node {
            file,
            function: Some(inner),
        };
        let within = self.extent(node, text);
        let statements = self.statements(file, text);
        let mut seed: HashSet<String> = held.iter().cloned().collect();
        let before = link::before(text, statements, within.start);
        if link::named(before).iter().any(|name| held.contains(name)) {
            seed.extend(self.handed_as(node, text));
        }
        Some(Rc::new(link::held_within(text, statements, &within, &seed)))
    }

    /// What the answer of call `index`, written in `caller`, is put
    /// in.
    fn returned(&self, caller: Node, index: usize) -> Held {
        let text = self.text(caller.file)?;
        if let Some(had) = self.returned.borrow().get(&(caller.file, index)) {
            return Some(Rc::clone(had));
        }
        let call = &self.files[caller.file].facts.calls[index];
        let held: Names = Rc::new(
            link::carried(
                text,
                self.statements(caller.file, text),
                &self.extent(caller, text),
                &call.bytes,
                false,
            )
            .into_iter()
            .collect(),
        );
        self.returned
            .borrow_mut()
            .insert((caller.file, index), Rc::clone(&held));
        Some(held)
    }

    /// Whether the function `node` hands back something of what
    /// `held` names, or of what is written at `origin`.
    fn hands_back(&self, node: Node, held: &Held, origin: Option<&Range<usize>>) -> bool {
        let (Some(held), Some(text)) = (held, self.text(node.file)) else {
            return true;
        };
        link::hands_back(
            text,
            self.statements(node.file, text),
            &self.extent(node, text),
            held,
            origin,
        )
    }

    pub(crate) fn function(&self, node: Node) -> Option<&'a Function> {
        node.function
            .map(|index| &self.files[node.file].facts.functions[index])
    }

    /// What a report calls the function `node` is: its name, empty if
    /// it has none, or None for the top of a file.
    pub(crate) fn name(&self, node: Node) -> Option<String> {
        self.function(node).map(|function| function.name.clone())
    }

    /// Where `node` is: its function's name, or the top of its file.
    pub(crate) fn at(&self, node: Node) -> Place {
        self.function(node)
            .map_or(Place::default(), |function| function.at)
    }

    pub(crate) fn end(&self, node: Node, site: &Site) -> End {
        End {
            rule: site.rule.clone(),
            kind: site.kind.clone(),
            file: self.files[node.file].path.clone(),
            function: self.name(node),
            function_at: self.function(node).map(|function| function.at),
            at: site.at,
            text: site.text.clone(),
            indent: site.indent,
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
    /// What holds the data here.
    held: Held,
    /// Where in the node's file the data is first written, if it is
    /// written there: the source, or the call that handed it back.
    origin: Option<Range<usize>>,
}

/// The paths from sources to sinks through `files`, within `bounds`.
///
/// From each source, the nearest places are looked at first, so the
/// paths kept from it to any one sink are the shortest there are. A
/// path never goes through one function twice.
#[must_use]
pub fn paths(files: &[File], bounds: &Bounds) -> Found {
    paths_with(files, bounds, &[])
}

/// The paths, as [`paths`] finds them, with the calls `known` is about
/// taken to reach what a language server said they do.
#[must_use]
pub fn paths_with(files: &[File], bounds: &Bounds, known: &[Known]) -> Found {
    paths_guarded(files, bounds, known, false)
}

/// The paths, as [`paths_with`] finds them; and if `guarded`, only
/// those that pass no place marked in their files: a path that leaves
/// a function it goes through, or reaches its sink there, by what is
/// written after a mark there begins, passes it.
pub(crate) fn paths_guarded(
    files: &[File],
    bounds: &Bounds,
    known: &[Known],
    guarded: bool,
) -> Found {
    paths_sealed(files, bounds, known, guarded, &[])
}

/// The paths, as [`paths_guarded`] finds them, in files whose text
/// has what marks made taken out of it (`crate::value`): `sealed` is
/// where that was, file by file. A path does not go back up to a call
/// written there: what it hands back went into the mark.
pub(crate) fn paths_sealed(
    files: &[File],
    bounds: &Bounds,
    known: &[Known],
    guarded: bool,
    sealed: &[Vec<Range<usize>>],
) -> Found {
    match tied(files, bounds, known) {
        None => search(files, bounds, known, guarded, sealed),
        Some(kept) => search(&kept, bounds, known, guarded, sealed),
    }
}

/// `files` with the places a rule tied to one definition found kept
/// only where their call is worked out to be to it; None if no rule
/// is tied to one, and they are as they are.
pub(crate) fn tied(files: &[File], bounds: &Bounds, known: &[Known]) -> Option<Vec<File>> {
    let tied = files.iter().any(|read| {
        read.facts
            .sources
            .iter()
            .chain(&read.facts.sinks)
            .any(|site| site.defined.is_some())
    });
    if !tied {
        return None;
    }
    // A place a rule tied to one definition found is one only where
    // its call is worked out to be to that definition.
    let map = Map::new(files, bounds, known);
    let to_it = |file: usize, site: &Site| -> bool {
        let Some(defined) = &site.defined else {
            return true;
        };
        let Some(call) = files[file]
            .facts
            .calls
            .iter()
            .find(|call| call.bytes == site.bytes)
        else {
            return false;
        };
        map.targets(file, call, bounds).iter().any(|target| {
            let read = &files[target.node.file];
            read.path == defined.file
                && target
                    .node
                    .function
                    .is_some_and(|function| read.facts.functions[function].at.line == defined.line)
        })
    };
    let kept: Vec<File> = files
        .iter()
        .enumerate()
        .map(|(file, read)| {
            let mut read = read.clone();
            read.facts.sources.retain(|site| to_it(file, site));
            read.facts.sinks.retain(|site| to_it(file, site));
            read
        })
        .collect();
    Some(kept)
}

/// The paths through `files`, as [`paths_with`] finds them, every
/// place in them a source or a sink.
fn search(
    files: &[File],
    bounds: &Bounds,
    known: &[Known],
    guarded: bool,
    sealed: &[Vec<Range<usize>>],
) -> Found {
    let map = Map::new(files, bounds, known);
    // Whether `bytes` of `file` are inside what a mark made.
    let in_a_mark = |file: usize, bytes: &Range<usize>| {
        sealed.get(file).is_some_and(|spans| {
            spans
                .iter()
                .any(|span| span.start <= bytes.start && bytes.end <= span.end)
        })
    };
    // Whether data that leaves `node` by what ends at byte `end` has
    // passed a mark there: one that begins before that. What is written
    // inside a call (`run(escape(q))`) is passed before the call is.
    let passes = |node: Node, end: usize| {
        guarded
            && map
                .marks
                .get(&node)
                .into_iter()
                .flatten()
                .any(|mark| files[node.file].facts.marks[*mark].bytes.start < end)
    };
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
                held: source
                    .carried
                    .as_ref()
                    .map(|carried| Rc::new(carried.iter().cloned().collect())),
                origin: Some(source.bytes.clone()),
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
                let (node, rising, risen, depth, since, held, origin) = {
                    let step = &steps[at];
                    (
                        step.node,
                        step.rising,
                        step.risen,
                        step.depth,
                        step.since,
                        step.held.clone(),
                        step.origin.clone(),
                    )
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
                    if site.fixed
                        || site.bytes.end <= since
                        || inside_the_source
                        || !Map::reached(site, &held, origin.as_ref())
                        || *count >= bounds.each
                        || passes(node, site.bytes.end)
                    {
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
                    let mut path = Path {
                        source: map.end(start, source),
                        confidence: hops.iter().map(|hop| hop.confidence).product(),
                        hops,
                        sink: map.end(node, site),
                        fingerprint: String::new(),
                        review: None,
                        changed: None,
                    };
                    path.fingerprint = fingerprint(&path);
                    found.push(path);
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
                              hop: Hop,
                              held: Held,
                              origin: Option<Range<usize>>| {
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
                        held,
                        origin,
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
                    indent: 0,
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
                    if call.bytes.end <= since || passes(node, call.bytes.end) {
                        continue;
                    }
                    let handed = map.handed_on(node.file, *index, &held, origin.as_ref());
                    for target in map.targets(node.file, call, bounds) {
                        // What the top of a file holds, a function of
                        // the file sees without being handed it.
                        let seen = match &held {
                            Some(held)
                                if node.function.is_none() && target.node.file == node.file =>
                            {
                                map.sees(target.node, held, handed)
                            }
                            _ => None,
                        };
                        let there = match seen {
                            Some(seen) => Some(seen),
                            None if handed => map.called(target.node),
                            None => continue,
                        };
                        let hop = hop(
                            HopKind::Calls,
                            node.file,
                            call.at,
                            node,
                            target.node,
                            &target,
                        );
                        go(&mut steps, target.node, false, risen, 0, hop, there, None);
                    }
                }
                // Down: to the functions written inside this one.
                for inner in map.inner.get(&node).into_iter().flatten() {
                    let function = &here.functions[*inner];
                    if function.bytes.end <= since || passes(node, function.bytes.end) {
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
                        exact: false,
                    };
                    let hop = hop(
                        HopKind::Encloses,
                        node.file,
                        function.at,
                        node,
                        to,
                        &written,
                    );
                    let there = map.enclosed(node.file, *inner, &held);
                    go(&mut steps, to, false, risen, 0, hop, there, None);
                }
                // Back up: to whoever calls this, as what it hands
                // back, from where they call it on.
                // What is handed back leaves by the end of the function.
                if rising
                    && risen < bounds.returns
                    && !passes(node, usize::MAX)
                    && map.hands_back(node, &held, origin.as_ref())
                {
                    for (caller, index, target) in map.callers.get(&node).into_iter().flatten() {
                        let call = &files[caller.file].facts.calls[*index];
                        if in_a_mark(caller.file, &call.bytes) {
                            continue;
                        }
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
                        let there = map.returned(*caller, *index);
                        go(
                            &mut steps,
                            *caller,
                            true,
                            risen + 1,
                            call.bytes.start,
                            hop,
                            there,
                            Some(call.bytes.clone()),
                        );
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
