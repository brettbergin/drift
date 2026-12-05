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

use std::collections::{HashMap, VecDeque};

use serde::Serialize;

use crate::{Call, Facts, Function, Place, Site};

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

/// How far a hop is trusted: a call to a function of the right name in
/// the calling file, one to a function elsewhere, one function written
/// inside another; and what handing back is trusted less than handing
/// on by.
const IN_THE_FILE: f32 = 0.8;
const ELSEWHERE: f32 = 0.6;
const WRITTEN_INSIDE: f32 = 0.9;
const HANDED_BACK: f32 = 0.7;
/// How far a call a language server worked out is trusted.
const BY_THE_SERVER: f32 = 0.95;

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

/// Everything read, laid out for looking through.
struct Map<'a> {
    files: &'a [File],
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
    /// For the calls a language server answered for, by their file and
    /// bytes, the functions it said they reach.
    known: HashMap<(usize, usize, usize), Vec<Node>>,
}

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

impl<'a> Map<'a> {
    fn new(files: &'a [File], bounds: &Bounds, known: &[Known]) -> Self {
        let mut map = Self {
            files,
            outer: Vec::new(),
            named: HashMap::new(),
            calls: HashMap::new(),
            sinks: HashMap::new(),
            inner: HashMap::new(),
            callers: HashMap::new(),
            known: HashMap::new(),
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
    /// to: those of the name it ends in. One in the calling file is
    /// taken to be the one meant; failing that, each one there is,
    /// unless there are too many for the name to say anything.
    fn targets(&self, file: usize, call: &Call, bounds: &Bounds) -> Vec<Target> {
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
                })
                .collect();
        }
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
    paths_with(files, bounds, &[])
}

/// The paths, as [`paths`] finds them, with the calls `known` is about
/// taken to reach what a language server said they do.
#[must_use]
pub fn paths_with(files: &[File], bounds: &Bounds, known: &[Known]) -> Found {
    let map = Map::new(files, bounds, known);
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
