//! Asking about one function without writing a rule: what reaches it,
//! or where what it has goes.
//!
//! The files are read as they are for any look; then the function
//! asked about is made the one sink of them all, or the one source,
//! and the paths are found as they always are. So what comes back is
//! paths like any others, to be listed, walked, and drawn the same
//! way; and it is reachability like any other, by calls and not by
//! values.
//!
//! - **What reaches it**: every source the rules know, and the
//!   function as the only sink. All of the function is the place, so a
//!   path that comes back up to it from a function it calls counts,
//!   and so does a source written in it.
//! - **Where it goes**: the function as the only source, from its
//!   first byte, and every sink the rules know. What it has it hands
//!   down its calls, to the functions written inside it, and back to
//!   its callers, as any source does.

use crate::{File, Place, Site, indent, shown};

/// What is asked of one function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// What reaches it: it is the one sink.
    Reaches,
    /// Where what it has goes: it is the one source.
    Goes,
}

/// The function asked about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskedOf {
    /// Its name. Empty if it has none.
    pub name: String,
    /// Where its name is, or all of it if it has none.
    pub at: Place,
}

/// The kind of the place a function asked about is made: no rule's.
const HERE: &str = "here";

/// The function of `file` that byte `byte` of it is in: the innermost,
/// if it is in several. None at the top of the file.
#[must_use]
pub fn function_at(file: &File, byte: usize) -> Option<usize> {
    file.facts
        .functions
        .iter()
        .enumerate()
        .filter(|(_, function)| function.bytes.start <= byte && byte < function.bytes.end)
        .min_by_key(|(_, function)| function.bytes.len())
        .map(|(index, _)| index)
}

/// The function of `file` called `name` whose name is nearest line
/// `line`: the one asked about before, in a file that has since been
/// written in.
#[must_use]
pub fn function_named(file: &File, name: &str, line: u32) -> Option<usize> {
    file.facts
        .functions
        .iter()
        .enumerate()
        .filter(|(_, function)| function.name == name)
        .min_by_key(|(_, function)| function.at.line.abs_diff(line))
        .map(|(index, _)| index)
}

/// Makes function `function` of `files[file]` the only sink of all the
/// files, or the only source, as `what` asks, and says which function
/// it is. `text` is its line, as it is in the file. Both must be
/// there.
///
/// # Panics
///
/// If there is no such file or function.
pub fn ask(files: &mut [File], file: usize, function: usize, what: Asked, text: &str) -> AskedOf {
    let asked = files[file].facts.functions[function].clone();
    let rule = if asked.name.is_empty() {
        "a function with no name".to_string()
    } else {
        asked.name.clone()
    };
    let site = |bytes| Site {
        rule: rule.clone(),
        kind: HERE.to_string(),
        bytes,
        at: asked.at,
        text: shown(text),
        indent: indent(text),
        defined: None,
        carried: None,
        handed: None,
        fixed: false,
        derived: None,
    };
    match what {
        Asked::Reaches => {
            for read in files.iter_mut() {
                read.facts.sinks.clear();
            }
            // All of it: whatever comes to be in it has reached it.
            files[file].facts.sinks.push(site(asked.bytes.clone()));
        }
        Asked::Goes => {
            for read in files.iter_mut() {
                read.facts.sources.clear();
            }
            // Its first byte: everything written in it comes after.
            files[file]
                .facts
                .sources
                .push(site(asked.bytes.start..asked.bytes.start));
        }
    }
    AskedOf {
        name: asked.name,
        at: asked.at,
    }
}
