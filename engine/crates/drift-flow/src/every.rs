//! Every write goes through it: a requirement with a sink and no
//! source is about every call of the sink, whatever it is handed.
//!
//! What a sink is handed is judged where it is written, from the text
//! with what marks made taken out (`crate::value`), by name:
//!
//! - What a mark made, or a function that hands back only that, is
//!   sealed. What is written out in full is not judged.
//! - A name is what it was last put in, above, in the same function
//!   (`sealed = encrypt(row)`), and what was added to it since
//!   (`rows.append(x)`).
//! - A name the function is handed is judged at each call of it, by
//!   where it stands among what the call hands (or by its name, if the
//!   call names it), and so on up. One no call in the folder hands is
//!   from outside, and did not pass the mark.
//! - What a source reads (a request's data) is from outside.
//! - A call of the folder's own function is what that hands back; a
//!   library's is what it is handed, or, handed nothing, what it is
//!   called on; and if neither, something from outside.
//! - A field of `self` or `this`, a name from another file, and what
//!   cannot be told apart are not known: the sink is said, uncertain,
//!   and not as broken.
//!
//! A mark written above, in a function on the way, is passed by call
//! as a path's is (by value, only a mark that is not a call).

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::ops::Range;

use crate::graph::{Map, Node, Target, innermost};
use crate::link::{self, Statements};
use crate::review::fingerprint;
use crate::value::inside;
use crate::{Bounds, End, File, Hop, HopKind, Known, Path, Place, Site, indent, shown};

/// A sink's call that breaks the requirement, or may.
pub(crate) struct Written {
    /// Where what it is handed is from, the calls on the way, and it.
    pub(crate) path: Path,
    /// Whether drift could not tell.
    pub(crate) uncertain: bool,
}

/// Where a value that did not pass the mark is from: the calls up from
/// it, the first first, and the place in the function they start in.
#[derive(Clone)]
struct Chain {
    ups: Vec<(Node, usize, Target)>,
    origin: Node,
    at: Place,
}

/// What a value is.
enum Verdict {
    /// Written out, or nothing at all.
    Nothing,
    /// Made by the mark, or it passed one by call.
    Sealed,
    /// Not known.
    Unsure,
    /// Not made by it: where from, each way.
    Broken(Vec<Chain>),
}

impl Verdict {
    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Broken(mut one), Self::Broken(other)) => {
                one.extend(other);
                Self::Broken(one)
            }
            (Self::Broken(one), _) | (_, Self::Broken(one)) => Self::Broken(one),
            (Self::Unsure, _) | (_, Self::Unsure) => Self::Unsure,
            (Self::Sealed, _) | (_, Self::Sealed) => Self::Sealed,
            _ => Self::Nothing,
        }
    }

    fn broken(origin: Node, at: Place) -> Self {
        Self::Broken(vec![Chain {
            ups: Vec::new(),
            origin,
            at,
        }])
    }
}

/// Where a parameter of a function is among what a call hands it.
enum Handed {
    At(Range<usize>),
    /// Not handed: what it is when it is not.
    Not,
    Unknown,
}

/// What `self` and the like name: what holds them is not followed.
const HELD_BY_AN_OBJECT: &[&str] = &["self", "this", "cls", "super", "arguments"];

struct Judge<'a> {
    unknown: &'a crate::secure::Unknown,
    files: &'a [File],
    map: Map<'a>,
    sealed: &'a [Vec<Range<usize>>],
    bounds: &'a Bounds,
    statements: Vec<OnceCell<Statements>>,
    steps: Cell<usize>,
    /// How often each name is written in each family's files.
    written: RefCell<HashMap<(String, String), usize>>,
}

impl Judge<'_> {
    fn text(&self, file: usize) -> &str {
        &self.files[file].facts.text
    }

    fn statements(&self, file: usize) -> &Statements {
        self.statements[file].get_or_init(|| Statements::of(self.text(file)))
    }

    fn step(&self) -> bool {
        self.steps.set(self.steps.get() + 1);
        self.steps.get() <= self.bounds.steps
    }

    /// Whether a mark in `node` begins before `end`.
    fn passes(&self, node: Node, end: usize) -> bool {
        self.map
            .marks
            .get(&node)
            .into_iter()
            .flatten()
            .any(|mark| self.files[node.file].facts.marks[*mark].bytes.start < end)
    }

    /// The statements of `node` itself, not of a function inside it.
    fn own(&self, node: Node) -> impl Iterator<Item = &Range<usize>> {
        let text = self.text(node.file);
        let functions = &self.files[node.file].facts.functions;
        let extent = node
            .function
            .map_or(0..text.len(), |index| functions[index].bytes.clone());
        self.statements(node.file)
            .within(&extent)
            .iter()
            .filter(move |statement| innermost(functions, statement, None) == node.function)
    }

    /// What `name` was last put in, in `node`, before `before`: the
    /// statement, and what was put in it.
    fn assigned(
        &self,
        node: Node,
        name: &str,
        before: usize,
    ) -> Option<(Range<usize>, Range<usize>)> {
        let text = self.text(node.file);
        self.own(node)
            .filter(|statement| statement.end <= before)
            .filter_map(|statement| {
                let (from, into) = link::assignment(&text[statement.clone()])?;
                into.contains(&name).then(|| {
                    (
                        statement.clone(),
                        statement.start + from.start..statement.start + from.end,
                    )
                })
            })
            .last()
    }

    /// What is added to `name` (`name.append(x)`) in `node` between
    /// `from` and `to`: the bytes of what each hands it.
    fn added(&self, node: Node, name: &str, from: usize, to: usize) -> Vec<Range<usize>> {
        let text = self.text(node.file);
        self.own(node)
            .filter(|statement| from <= statement.start && statement.end <= to)
            .filter_map(|statement| {
                let written = &text[statement.clone()];
                let lead = written.len() - written.trim_start().len();
                let rest = written[lead..].strip_prefix(name)?.strip_prefix('.')?;
                let open = rest.find('(')?;
                let method = rest[..open].trim();
                [
                    "add", "append", "extend", "insert", "push", "unshift", "update", "write",
                ]
                .contains(&method)
                .then(|| statement.start + lead + name.len() + 1 + open..statement.end)
            })
            .collect()
    }

    /// The names function `node` is handed things as, in order.
    fn parameters(&self, node: Node) -> Option<Vec<Option<String>>> {
        let function = self.map.function(node)?;
        link::parameters(
            self.text(node.file),
            &function.bytes,
            &function.name,
            &self.files[node.file].family,
        )
    }

    /// Where parameter `position` of the function `callee` is among
    /// what call `index` of `caller` hands it.
    fn handed(&self, caller: Node, index: usize, callee: Node, position: usize) -> Handed {
        let Some(parameters) = self.parameters(callee) else {
            return Handed::Unknown;
        };
        let Some(Some(name)) = parameters.get(position) else {
            return Handed::Unknown;
        };
        let call = &self.files[caller.file].facts.calls[index];
        let mut position = position;
        if self.files[callee.file].family == "python"
            && parameters
                .first()
                .is_some_and(|first| matches!(first.as_deref(), Some("self" | "cls")))
            && call.callee.contains('.')
        {
            if position == 0 {
                return Handed::Unknown;
            }
            position -= 1;
        }
        let text = self.text(caller.file);
        let written = &text[call.arguments.clone()];
        let (pieces, apart) = link::pieces(written);
        if !apart {
            return Handed::Unknown;
        }
        let at = |piece: &Range<usize>| {
            call.arguments.start + piece.start..call.arguments.start + piece.end
        };
        for piece in &pieces {
            let said = &written[piece.clone()];
            if link::placed(said) {
                let trimmed = said.trim_start();
                let key: String = trimmed
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if !key.is_empty() && key == *name {
                    let value = link::unnamed(said);
                    let whole = at(piece);
                    return Handed::At(whole.end - value.len()..whole.end);
                }
            }
        }
        let counted = pieces
            .iter()
            .take(position + 1)
            .all(|piece| !link::placed(&written[piece.clone()]));
        if !counted {
            let spread = pieces.iter().any(|piece| {
                let said = written[piece.clone()].trim_start();
                said.starts_with('*') || said.starts_with("...")
            });
            return if spread { Handed::Unknown } else { Handed::Not };
        }
        pieces
            .get(position)
            .map_or(Handed::Not, |piece| Handed::At(at(piece)))
    }

    /// Whether function `node`'s name is written more often than its
    /// definition and the calls that are worked out to be to it: it
    /// may be called some way that was not worked out, or handed on.
    fn called_otherwise(&self, node: Node, callers: usize) -> bool {
        let Some(function) = self.map.function(node) else {
            return true;
        };
        let name = &function.name;
        if name.is_empty() {
            return true;
        }
        let family = &self.files[node.file].family;
        let key = (family.clone(), name.clone());
        let count = *self.written.borrow_mut().entry(key).or_insert_with(|| {
            self.files
                .iter()
                .filter(|read| &read.family == family)
                .map(|read| {
                    let text: &str = &read.facts.text;
                    text.match_indices(name.as_str())
                        .filter(|(at, _)| {
                            let before = text[..*at].chars().next_back();
                            let next = text[at + name.len()..].chars().next();
                            let word = |c: Option<char>| {
                                c.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$')
                            };
                            !word(before) && !word(next)
                        })
                        .count()
                })
                .sum()
        });
        count > 1 + callers
    }

    /// What the value written at `range` of `node` is made from.
    /// `through` is the calls the judging came down by into `node`,
    /// the last last: a parameter of `node` is what the last hands it.
    fn value(
        &self,
        node: Node,
        range: &Range<usize>,
        through: &[(Node, usize)],
        stack: &mut Vec<Node>,
    ) -> Verdict {
        if !self.step() {
            return Verdict::Unsure;
        }
        let file = node.file;
        let spans = &self.sealed[file];
        let mut verdict = Verdict::Nothing;
        if spans
            .iter()
            .any(|span| span.start < range.end && range.start < span.end)
        {
            verdict = Verdict::Sealed;
        }
        let calls = &self.files[file].facts.calls;
        let within: Vec<usize> = (0..calls.len())
            .filter(|&index| {
                let bytes = &calls[index].bytes;
                range.start <= bytes.start && bytes.end <= range.end && !inside(spans, bytes)
            })
            .collect();
        let mut top: Vec<usize> = Vec::new();
        for &index in &within {
            let bytes = &calls[index].bytes;
            let around = within.iter().any(|&other| {
                let outer = &calls[other].bytes;
                outer != bytes && outer.start <= bytes.start && bytes.end <= outer.end
            });
            if !around && !top.iter().any(|&had| calls[had].bytes == *bytes) {
                top.push(index);
            }
        }
        let mut skip: Vec<Range<usize>> = top
            .iter()
            .map(|&index| calls[index].bytes.clone())
            .collect();
        skip.extend(spans.iter().cloned());
        // A source written in it is from outside.
        for source in &self.files[file].facts.sources {
            let bytes = &source.bytes;
            if range.start <= bytes.start && bytes.end <= range.end && !inside(&skip, bytes) {
                verdict = verdict.and(Verdict::broken(node, source.at));
                skip.push(bytes.clone());
            }
        }
        for &index in &top {
            verdict = verdict.and(self.call(node, index, through, stack));
        }
        for root in link::roots(self.text(file), range, &skip) {
            verdict = verdict.and(self.root(node, &root, through, stack));
        }
        verdict
    }

    /// What call `index` of `node` makes.
    fn call(
        &self,
        node: Node,
        index: usize,
        through: &[(Node, usize)],
        stack: &mut Vec<Node>,
    ) -> Verdict {
        let call = &self.files[node.file].facts.calls[index];
        if self.unknown.contains(&(node.file, call.bytes.start)) {
            return Verdict::Unsure;
        }
        let targets = self.map.targets(node.file, call, self.bounds);
        if !targets.is_empty() {
            let mut down: Vec<(Node, usize)> = through.to_vec();
            down.push((node, index));
            let mut verdict = Verdict::Nothing;
            for target in targets {
                if stack.contains(&target.node) || stack.len() > self.bounds.depth {
                    verdict = verdict.and(Verdict::Unsure);
                    continue;
                }
                stack.push(target.node);
                verdict = verdict.and(self.hands_back(target.node, &down, stack));
                stack.pop();
            }
            // What breaks inside what it calls is said where it is
            // called.
            return match verdict {
                Verdict::Broken(chains) => Verdict::Broken(
                    chains
                        .into_iter()
                        .map(|chain| {
                            if chain.ups.is_empty()
                                && chain.origin != node
                                && !stack.contains(&chain.origin)
                            {
                                Chain {
                                    ups: Vec::new(),
                                    origin: node,
                                    at: call.at,
                                }
                            } else {
                                chain
                            }
                        })
                        .collect(),
                ),
                other => other,
            };
        }
        // A library's: what it is handed, or what it is called on.
        let handed = self.value(node, &call.arguments, through, stack);
        if !matches!(handed, Verdict::Nothing) {
            return handed;
        }
        if call.callee.contains('.') {
            let callee = call.bytes.start..call.arguments.start;
            if let Some(root) = link::roots(self.text(node.file), &callee, &[])
                .into_iter()
                .next()
                && self.known(node, &root.name, root.bytes.start)
            {
                return self.root(node, &root, through, stack);
            }
        }
        Verdict::broken(node, call.at)
    }

    /// Whether `name` is something `node` holds: put in there, handed
    /// to it, or seen from where it is written.
    fn known(&self, node: Node, name: &str, before: usize) -> bool {
        self.assigned(node, name, before).is_some()
            || self
                .parameters(node)
                .is_some_and(|all| all.iter().flatten().any(|one| one == name))
    }

    /// What function `node` hands back, as `through` came down to it.
    fn hands_back(&self, node: Node, through: &[(Node, usize)], stack: &mut Vec<Node>) -> Verdict {
        if self.passes(node, usize::MAX) {
            return Verdict::Sealed;
        }
        let text = self.text(node.file);
        let returns: Vec<Range<usize>> = self
            .own(node)
            .filter_map(|statement| {
                let written = &text[statement.clone()];
                let lead = written.len() - written.trim_start().len();
                let rest = written[lead..].strip_prefix("return")?;
                (!rest.starts_with(|next: char| next.is_alphanumeric() || next == '_'))
                    .then(|| statement.start + lead + "return".len()..statement.end)
            })
            .collect();
        if returns.is_empty() {
            return Verdict::Unsure;
        }
        let mut verdict = Verdict::Nothing;
        for value in returns {
            verdict = verdict.and(self.value(node, &value, through, stack));
        }
        verdict
    }

    /// What `root`, written in `node`, is.
    fn root(
        &self,
        node: Node,
        root: &link::Root,
        through: &[(Node, usize)],
        stack: &mut Vec<Node>,
    ) -> Verdict {
        let name = root.name.as_str();
        if HELD_BY_AN_OBJECT.contains(&name) {
            return Verdict::Unsure;
        }
        if let Some((statement, value)) = self.assigned(node, name, root.bytes.start) {
            let mut verdict = self.value(node, &value, through, stack);
            for added in self.added(node, name, statement.end, root.bytes.start) {
                verdict = verdict.and(self.value(node, &added, through, stack));
            }
            return verdict;
        }
        if let Some(position) = self
            .parameters(node)
            .and_then(|all| all.iter().position(|one| one.as_deref() == Some(name)))
        {
            return self.parameter(node, position, through, stack);
        }
        // Seen from a function it is written inside, or the top of its
        // file.
        let functions = &self.files[node.file].facts.functions;
        let mut at = node;
        while let Some(index) = at.function {
            let start = functions[index].bytes.start;
            at = Node {
                file: node.file,
                function: self.map.outer[node.file][index],
            };
            let before = if at.function.is_none() {
                self.text(node.file).len()
            } else {
                start
            };
            if let Some((_, value)) = self.assigned(at, name, before) {
                return self.value(at, &value, &[], stack);
            }
            if let Some(position) = self
                .parameters(at)
                .and_then(|all| all.iter().position(|one| one.as_deref() == Some(name)))
            {
                return self.parameter(at, position, &[], stack);
            }
        }
        Verdict::Unsure
    }

    /// What parameter `position` of function `node` is handed.
    fn parameter(
        &self,
        node: Node,
        position: usize,
        through: &[(Node, usize)],
        stack: &mut Vec<Node>,
    ) -> Verdict {
        if let Some((&(caller, index), rest)) = through.split_last() {
            return match self.handed(caller, index, node, position) {
                Handed::At(piece) => self.value(caller, &piece, rest, stack),
                Handed::Not => Verdict::Nothing,
                Handed::Unknown => Verdict::Unsure,
            };
        }
        let callers: &[(Node, usize, Target)] =
            self.map.callers.get(&node).map_or(&[], Vec::as_slice);
        if self.called_otherwise(node, callers.len()) {
            return Verdict::Unsure;
        }
        if callers.is_empty() {
            return Verdict::broken(node, self.map.at(node));
        }
        let mut verdict = Verdict::Nothing;
        for &(caller, index, target) in callers {
            if stack.contains(&caller) {
                continue;
            }
            if stack.len() > self.bounds.depth {
                verdict = verdict.and(Verdict::Unsure);
                continue;
            }
            let call = &self.files[caller.file].facts.calls[index];
            if inside(&self.sealed[caller.file], &call.bytes) || self.passes(caller, call.bytes.end)
            {
                verdict = verdict.and(Verdict::Sealed);
                continue;
            }
            let found = match self.handed(caller, index, node, position) {
                Handed::At(piece) => {
                    stack.push(caller);
                    let found = self.value(caller, &piece, &[], stack);
                    stack.pop();
                    found
                }
                Handed::Not => Verdict::Nothing,
                Handed::Unknown => Verdict::Unsure,
            };
            verdict = verdict.and(match found {
                Verdict::Broken(chains) => Verdict::Broken(
                    chains
                        .into_iter()
                        .map(|mut chain| {
                            chain.ups.push((caller, index, target));
                            chain
                        })
                        .collect(),
                ),
                other => other,
            });
        }
        verdict
    }

    /// What `node`'s sink `site`, a call, is handed: what its rule says
    /// is the one that matters, or all of it. None if it is no call, or
    /// is handed nothing.
    fn handed_to(&self, file: usize, site: &Site) -> Option<Range<usize>> {
        let call = self.files[file]
            .facts
            .calls
            .iter()
            .find(|call| call.bytes == site.bytes)?;
        let arguments = call.arguments.clone();
        let one = site
            .handed
            .as_ref()
            .map(|(bytes, _)| bytes.clone())
            .filter(|bytes| {
                arguments.start <= bytes.start && bytes.end <= arguments.end && *bytes != arguments
            });
        let range = one.unwrap_or(arguments);
        let text = self.text(file);
        let written = text[range.clone()].trim();
        let empty = written.is_empty() || written.chars().all(|c| matches!(c, '(' | ')' | ' '));
        (!empty).then_some(range)
    }
}

/// The line `at` is on in `read`, as a path shows it.
fn line_of(read: &File, at: Place) -> (String, u32) {
    read.facts
        .text
        .lines()
        .nth(at.line as usize)
        .map_or((String::new(), 0), |line| (shown(line), indent(line)))
}

/// The calls of each sink in `files` (sealed, `crate::value`) that are
/// not handed what passed the folder's marks: those that are, and
/// those that may be. `originals` are the files as read, for the lines
/// to show. Whether looking stopped at a bound.
pub(crate) fn every_write(
    files: &[File],
    originals: &[File],
    sealed: &[Vec<Range<usize>>],
    bounds: &Bounds,
    known: &[Known],
    unknown: &crate::secure::Unknown,
) -> (Vec<Written>, bool) {
    let judge = Judge {
        unknown,
        files,
        map: Map::new(files, bounds, known),
        sealed,
        bounds,
        statements: files.iter().map(|_| OnceCell::new()).collect(),
        steps: Cell::new(0),
        written: RefCell::default(),
    };
    let mut found: Vec<Written> = Vec::new();
    let mut truncated = false;
    for (file, read) in files.iter().enumerate() {
        if read.facts.text.is_empty() {
            continue;
        }
        for site in &read.facts.sinks {
            if site.fixed || inside(&sealed[file], &site.bytes) {
                continue;
            }
            let Some(range) = judge.handed_to(file, site) else {
                continue;
            };
            let node = Node {
                file,
                function: innermost(&read.facts.functions, &site.bytes, None),
            };
            if judge.passes(node, site.bytes.end) {
                continue;
            }
            let mut stack = vec![node];
            // Each thing it is handed, apart: one the mark made beside
            // one it did not (`save(key, encrypt(row))`) is not known
            // to be broken, for which of them the requirement is about
            // only the sink's `argument` says.
            // What the mark made is blank in this text: written back
            // as something, so that it is one of the things handed.
            let mut handed = judge.text(file)[range.clone()].as_bytes().to_vec();
            for span in &sealed[file] {
                let from = span.start.max(range.start);
                let to = span.end.min(range.end);
                for at in from..to {
                    if handed[at - range.start].is_ascii_whitespace() {
                        handed[at - range.start] = b'x';
                    }
                }
            }
            let (pieces, apart) = link::pieces(&String::from_utf8_lossy(&handed));
            let verdict = if apart && pieces.len() > 1 {
                let each: Vec<Verdict> = pieces
                    .iter()
                    .map(|piece| {
                        let piece = range.start + piece.start..range.start + piece.end;
                        judge.value(node, &piece, &[], &mut stack)
                    })
                    .collect();
                let made = each.iter().any(|one| matches!(one, Verdict::Sealed));
                let not = each.iter().any(|one| matches!(one, Verdict::Broken(_)));
                if made && not {
                    Verdict::Unsure
                } else {
                    each.into_iter().fold(Verdict::Nothing, Verdict::and)
                }
            } else {
                judge.value(node, &range, &[], &mut stack)
            };
            if judge.steps.get() > bounds.steps {
                truncated = true;
            }
            let sink = judge.map.end(node, site);
            let path = |chain: &Chain| -> Path {
                let origin = &originals[chain.origin.file];
                let (text, indent) = line_of(origin, chain.at);
                let hops: Vec<Hop> = chain
                    .ups
                    .iter()
                    .map(|(caller, index, target)| Hop {
                        kind: HopKind::Calls,
                        file: files[caller.file].path.clone(),
                        at: files[caller.file].facts.calls[*index].at,
                        text: String::new(),
                        indent: 0,
                        from: judge.map.name(*caller),
                        to: judge.map.name(target.node),
                        to_file: files[target.node.file].path.clone(),
                        to_at: judge.map.at(target.node),
                        resolved: target.resolved,
                        confidence: target.confidence,
                    })
                    .collect();
                let mut path = Path {
                    source: End {
                        rule: String::new(),
                        kind: String::new(),
                        file: origin.path.clone(),
                        function: judge.map.name(chain.origin),
                        function_at: judge.map.function(chain.origin).map(|function| function.at),
                        at: chain.at,
                        text,
                        indent,
                    },
                    confidence: hops.iter().map(|hop| hop.confidence).product(),
                    hops,
                    sink: sink.clone(),
                    fingerprint: String::new(),
                    review: None,
                    changed: None,
                };
                path.fingerprint = fingerprint(&path);
                path
            };
            match verdict {
                Verdict::Broken(chains) => {
                    let mut seen: Vec<String> = Vec::new();
                    for chain in &chains {
                        let path = path(chain);
                        if seen.contains(&path.fingerprint) {
                            continue;
                        }
                        if seen.len() >= bounds.each {
                            truncated = true;
                            break;
                        }
                        seen.push(path.fingerprint.clone());
                        found.push(Written {
                            path,
                            uncertain: false,
                        });
                    }
                }
                Verdict::Unsure => {
                    let chain = Chain {
                        ups: Vec::new(),
                        origin: node,
                        at: site.at,
                    };
                    found.push(Written {
                        path: path(&chain),
                        uncertain: true,
                    });
                }
                Verdict::Nothing | Verdict::Sealed => {}
            }
            if found.len() > bounds.limit {
                found.truncate(bounds.limit);
                return (found, true);
            }
        }
    }
    (found, truncated)
}
