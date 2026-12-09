//! What a mark made: a requirement by value (`by = "value"`) is held
//! by what a sink is handed being what a mark made, and every write
//! (`to` with no `from`) is judged the same way.
//!
//! What a mark that is a call makes is taken out of the text a look
//! reads (each byte of it a space, the lines kept), so that nothing of
//! what it was handed is followed out of it: in `sealed =
//! encrypt(row)`, `sealed` holds none of `row`, and `db.save(encrypt(
//! row))` is handed none of it. A function of the folder's whose every
//! `return` hands back only what a mark made (`return encrypt(r)`) is
//! as a mark: its calls are taken out too, and so on, a few times
//! over. A mark that is not a call (one of all of a function) makes
//! nothing that can be told apart: it is passed by call still.

use std::collections::HashSet;
use std::ops::Range;

use crate::graph::{Map, Node, innermost};
use crate::link::{self, Statements};
use crate::{Bounds, File, Known};

/// Files with what marks made taken out of their text.
pub(crate) struct Sealed {
    /// The files. A source written inside what a mark made is no
    /// longer one; what each source is put in and each sink is handed
    /// is read again from the text without it.
    pub(crate) files: Vec<File>,
    /// Where in each file what marks made was: the marks that are
    /// calls, and the calls of functions that hand back only that.
    pub(crate) spans: Vec<Vec<Range<usize>>>,
}

/// Whether `bytes` are inside one of `spans`.
pub(crate) fn inside(spans: &[Range<usize>], bytes: &Range<usize>) -> bool {
    spans
        .iter()
        .any(|span| span.start <= bytes.start && bytes.end <= span.end)
}

/// `text` with `spans` made spaces, its lines kept.
fn blanked(text: &str, spans: &[Range<usize>]) -> String {
    let mut bytes = text.as_bytes().to_vec();
    for span in spans {
        let span = span.start.min(bytes.len())..span.end.min(bytes.len());
        for byte in &mut bytes[span] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }
    // Every span is a whole node of the file, so what is left is text.
    String::from_utf8(bytes).unwrap_or_else(|_| text.to_string())
}

/// Whether function `index` of `read`, whose text is `text`, hands
/// back only what a mark made: it has a `return`, none of them names
/// anything, and one is of what `spans` says a mark made.
fn seals(
    read: &File,
    index: usize,
    text: &str,
    statements: &Statements,
    spans: &[Range<usize>],
) -> bool {
    let functions = &read.facts.functions;
    let function = &functions[index];
    let mut made = false;
    let mut any = false;
    for statement in statements.within(&function.bytes) {
        if innermost(functions, statement, None) != Some(index) {
            continue;
        }
        let written = &text[statement.clone()];
        let lead = written.len() - written.trim_start().len();
        let Some(rest) = written[lead..].strip_prefix("return") else {
            continue;
        };
        if rest.starts_with(|next: char| next.is_alphanumeric() || next == '_') {
            continue;
        }
        any = true;
        if !link::named(rest).is_empty() {
            return false;
        }
        let value = statement.start + lead + "return".len()..statement.end;
        made |= spans
            .iter()
            .any(|span| span.start < value.end && value.start < span.end);
    }
    any && made
}

/// `files`, whose marks are those of one requirement, with what each
/// mark that is a call made taken out. The marks that are calls are
/// left among the marks (to be passed by call too) if `keep`.
pub(crate) fn sealed(files: &[File], bounds: &Bounds, known: &[Known], keep: bool) -> Sealed {
    let map = Map::new(files, bounds, known);
    let calls_marked: Vec<Vec<Range<usize>>> = files
        .iter()
        .map(|read| {
            read.facts
                .marks
                .iter()
                .filter(|mark| read.facts.calls.iter().any(|call| call.bytes == mark.bytes))
                .map(|mark| mark.bytes.clone())
                .collect()
        })
        .collect();
    let mut spans = calls_marked.clone();
    // Functions that hand back only what a mark made, and those that
    // hand back only what they make, a few deep.
    let mut sealing: HashSet<Node> = HashSet::new();
    for _ in 0..bounds.depth.clamp(1, 4) {
        let mut more = false;
        for (file, read) in files.iter().enumerate() {
            if read.facts.text.is_empty() || spans[file].is_empty() {
                continue;
            }
            let text = blanked(&read.facts.text, &spans[file]);
            let statements = Statements::of(&text);
            for index in 0..read.facts.functions.len() {
                let node = Node {
                    file,
                    function: Some(index),
                };
                if !sealing.contains(&node) && seals(read, index, &text, &statements, &spans[file])
                {
                    sealing.insert(node);
                    more = true;
                }
            }
        }
        if !more {
            break;
        }
        for (file, read) in files.iter().enumerate() {
            for call in &read.facts.calls {
                if inside(&spans[file], &call.bytes) {
                    continue;
                }
                let targets = map.targets(file, call, bounds);
                if !targets.is_empty()
                    && targets.iter().all(|target| sealing.contains(&target.node))
                {
                    spans[file].push(call.bytes.clone());
                }
            }
        }
    }
    let files = files
        .iter()
        .enumerate()
        .map(|(file, read)| {
            let mut read = read.clone();
            if !keep {
                read.facts
                    .marks
                    .retain(|mark| !calls_marked[file].contains(&mark.bytes));
            }
            if spans[file].is_empty() || read.facts.text.is_empty() {
                return read;
            }
            let text = blanked(&read.facts.text, &spans[file]);
            let statements = Statements::of(&text);
            let facts = &mut read.facts;
            facts
                .sources
                .retain(|source| !inside(&spans[file], &source.bytes));
            for source in &mut facts.sources {
                if source.carried.is_some() {
                    let within = innermost(&facts.functions, &source.bytes, None)
                        .map_or(0..text.len(), |index| facts.functions[index].bytes.clone());
                    source.carried = Some(link::carried(
                        &text,
                        &statements,
                        &within,
                        &source.bytes,
                        true,
                    ));
                }
            }
            for sink in &mut facts.sinks {
                if let Some((bytes, _)) = &sink.handed {
                    let names = link::named(&text[bytes.clone()]);
                    sink.handed = Some((bytes.clone(), names));
                }
            }
            facts.text = text.into();
            read
        })
        .collect();
    Sealed { files, spans }
}
