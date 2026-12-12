//! Which door a call in Ruby is.
//!
//! Ruby has no import that says where a name comes from, and what is
//! called is kept as the method's name alone. So a call is a door by
//! what it is sent to, as it is written: `Net::HTTP.get` is the door
//! whose module is `Net::HTTP` and which names `get`, and so is
//! `::Net::HTTP.get`. What it is sent to has to be a constant, or
//! what a table names letter for letter (`$stderr`): a call sent to
//! a variable or to what another call gave back is none.
//!
//! A call sent to nothing (`system("ls")`, `puts line`) is Kernel's,
//! a door with no module, unless the file defines a method of that
//! name anywhere: then it may be the file's own, and is no site.
//! What is run in backticks, or `%x(..)`, is a call of Kernel's
//! method named with one backtick.
//!
//! A constant the file itself defines (`class Random`, `module
//! Logger`, `Random = ...`), wherever in the file, is taken to be
//! what the file means by that name: `Random.rand` is then no door,
//! and `::Random.rand` still is.
//!
//! What is not seen, and so can be wrong: a class or a method of
//! that name defined in another file of the program (`Gitlab::File`
//! beside a `File.read` written inside `module Gitlab`), or come by
//! from a class it is made from or a module it takes in; and a call
//! sent to nothing that is handed nothing and has no brackets
//! (`fork`), which is no call in the tree.

use std::collections::HashSet;

use super::{Doors, EffectHow, Hit, Kind, Written, dotted};
use crate::Call;

/// The most of what is called that a scan keeps, in bytes.
const MOST_KEPT: usize = 200;

/// A file of Ruby: the names it makes its own.
pub(super) struct File {
    /// The constants it defines, each by its last name.
    constants: HashSet<String>,
    /// The methods it defines.
    methods: HashSet<String>,
}

fn word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

/// The constant a line defines, if it does: `class Billing::Random <
/// Base` and `Random = Struct.new(:seed)` both define `Random`.
fn defined(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let named = |rest: &str| -> Option<(usize, usize)> {
        let end = rest
            .bytes()
            .position(|byte| !(word(byte) || byte == b':'))
            .unwrap_or(rest.len());
        let name = rest[..end].trim_end_matches(':');
        let start = name.rfind("::").map_or(0, |at| at + 2);
        name[start..]
            .starts_with(|first: char| first.is_ascii_uppercase())
            .then_some((start, name.len()))
    };
    for lead in ["class ", "module "] {
        if let Some(rest) = line.strip_prefix(lead) {
            let rest = rest.trim_start();
            let (start, end) = named(rest)?;
            return Some(&rest[start..end]);
        }
    }
    let (start, end) = named(line)?;
    let after = line[end..].trim_start();
    let put = after.starts_with('=') && !after.starts_with("==") && !after.starts_with("=~");
    (put && !after.starts_with("=>")).then_some(&line[start..end])
}

/// What a call is sent to, from what is written before the method's
/// name: without the dot, and without the `::` it starts with if it
/// does, and whether it did. None if it is not a constant or one
/// name: `config.file`, `File.new(path)`, `@out`.
fn sent_to(before: &str) -> Option<(&str, bool)> {
    let on = before
        .strip_suffix("&.")
        .or_else(|| before.strip_suffix('.'))
        .or_else(|| before.strip_suffix("::"))?
        .trim_end();
    let (on, top) = match on.strip_prefix("::") {
        Some(on) => (on, true),
        None => (on, false),
    };
    let names = on.strip_prefix('$').unwrap_or(on);
    let right = !names.is_empty()
        && names
            .split("::")
            .all(|part| !part.is_empty() && part.bytes().all(word));
    right.then_some((on, top))
}

impl File {
    /// The names the file that is `written` makes its own.
    pub(super) fn new(written: &Written<'_>) -> Self {
        Self {
            constants: written
                .text
                .lines()
                .filter_map(defined)
                .map(str::to_string)
                .collect(),
            methods: written
                .functions
                .iter()
                .filter(|function| !function.name.is_empty())
                .map(|function| function.name.clone())
                .collect(),
        }
    }

    /// Whether the file itself defines the constant `first`: what it
    /// means by that name is then its own.
    pub(super) fn owns(&self, first: &str) -> bool {
        self.constants.contains(first)
    }

    /// The door `call` is, in the file that is `written`.
    pub(super) fn hit<'a>(
        &self,
        doors: &'a Doors,
        call: &Call,
        kind: Kind,
        written: &Written<'_>,
    ) -> Option<Hit<'a>> {
        let all = written.text.get(call.bytes.clone())?;
        let method = call.callee.as_str();
        // What is run in backticks is kept whole as what is called,
        // or as its end if it is long.
        let run = (all.starts_with('`') || all.starts_with("%x"))
            && call.arguments.is_empty()
            && all.ends_with(method)
            && (method.len() == all.len() || method.len() + 4 > MOST_KEPT);
        let before = if run {
            ""
        } else {
            let start = call.arguments.start.checked_sub(method.len())?;
            written.text.get(call.bytes.start..start)?.trim()
        };
        if before.is_empty() {
            let name = if run { "`" } else { method };
            let door = doors
                .global
                .get(name)?
                .iter()
                .find(|door| door.fits(kind))?;
            if self.methods.contains(name) {
                return None;
            }
            return Some(Hit {
                door,
                module: String::new(),
                name: name.to_string(),
                names: None,
                how: EffectHow::Global,
                sure: true,
            });
        }
        let (on, top) = sent_to(before)?;
        let first = on.split("::").next().unwrap_or(on);
        if !top && self.constants.contains(first) {
            return None;
        }
        let module = dotted(on);
        // A door's module is what a call is sent to, letter for
        // letter: `Net::HTTP`, and not `Net` with a name `HTTP.get`.
        // One of every module one name further in (`Digest::*`) says
        // the module it was.
        let (door, said, name) = doors.sent(&format!("{module}.{method}"), kind)?;
        (dotted(&said) == module && name == method).then_some(Hit {
            door,
            module: said,
            name,
            names: None,
            how: EffectHow::Global,
            sure: true,
        })
    }
}
