//! Which door a call in Rust is.
//!
//! What is called in Rust is a path (`fs::read`, `Command::new`,
//! `std::env::var`), and a file says what a path starts with by its
//! `use`s. A call is a door where its path, written out from the
//! crate by them, is a door's module and one of its names; a macro is
//! one by its name with its `!`.
//!
//! What a file says is read from its text, roughly, and not from its
//! tree: each `use` (a name, `as`, `{self, a, b::{c}}`, `*`), each
//! item it makes (`mod`, `struct`, `enum`, `union`, `trait`, `type`,
//! `const`, `static`, `fn`), and each `macro_rules!`, with the braces
//! it is written in. A name is looked for from the braces a call is
//! in outward, as far as the module the call is in (the file, or a
//! `mod name { }` in it): an item there is the program's own; a name
//! `use` brings in is what it says; a glob (`use std::process::*`)
//! may be what has a name only where neither of those does. What no
//! `use` says is a crate (`std::fs::read`, `libc::getenv`).
//!
//! It errs toward no site: a path that starts at `crate`, `self`,
//! `super` or `Self`, at an item of the file's, or at a crate that is
//! not a door's, is none, and a method of a value (`child.wait()`) is
//! none. A site is not sure where the file brings the name in from
//! two places (under two `cfg`s), or where a glob nearer the call
//! could have the name too.
//!
//! What is not seen, and so can be wrong: a call written inside a
//! macro's brackets (`assert!(fs::read(p).is_ok())`), which is no call
//! in the tree; a macro a crate makes for all its files under a name
//! std has (`println!` in a program without std); an item a macro
//! writes; and a glob of one of the program's own modules that has a
//! name a `use` further out brings in.

use std::cell::OnceCell;
use std::collections::HashSet;
use std::ops::Range;

use super::{Doors, EffectHow, Hit, Named, Written};
use crate::Call;

/// The most `use`s that are followed one into another
/// (`use std::fs; use fs::File;`).
const MOST_FOLLOWED: usize = 4;

/// A name a `use` brings in.
struct Brought {
    /// What the file calls it.
    local: String,
    /// The path it is, as written. A first part that is empty says
    /// the path was written from the top (`::std::fs`).
    full: Vec<String>,
    /// Where the `use` is, as a byte of the file.
    at: usize,
}

/// Braces, and what is said between them and not in braces inside.
#[derive(Default)]
struct Scope {
    bytes: Range<usize>,
    /// The braces these are in. None for the file.
    parent: Option<usize>,
    /// Whether they are a module's (`mod name { }`), or the file:
    /// what is said outside is not seen inside.
    module: bool,
    brought: Vec<Brought>,
    /// The paths every name of which is brought in, and where.
    globs: Vec<(Vec<String>, usize)>,
    /// The items made here, by name.
    items: Vec<String>,
}

/// What a file says of its names.
struct Said {
    /// In the order they start.
    scopes: Vec<Scope>,
    /// The macros the file makes.
    macros: HashSet<String>,
}

/// A piece of a file that is not space, a comment, or text in quotes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Piece<'a> {
    /// A name or a keyword.
    Word(&'a str),
    /// A name written `r#name`: never a keyword.
    Raw(&'a str),
    /// `::`
    Sep,
    Mark(u8),
}

fn word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

/// Where the text in quotes that starts before `from` ends: past its
/// closing quote.
fn quoted(bytes: &[u8], mut from: usize) -> usize {
    while from < bytes.len() {
        match bytes[from] {
            b'\\' => from += 2,
            b'"' => return from + 1,
            _ => from += 1,
        }
    }
    bytes.len()
}

/// Where what starts with the `'` at `at` ends: a character in
/// quotes, or the name of a lifetime.
fn ticked(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    if bytes.get(at + 1) == Some(&b'\\') {
        let mut end = at + 3;
        while end < bytes.len() && bytes[end] != b'\'' && bytes[end] != b'\n' {
            end += 1;
        }
        return (end + 1).min(bytes.len());
    }
    let wide = text[at + 1..].chars().next().map_or(0, char::len_utf8);
    if wide > 0 && bytes.get(at + 1 + wide) == Some(&b'\'') {
        return at + 2 + wide;
    }
    let mut end = at + 1;
    while end < bytes.len() && word(bytes[end]) {
        end += 1;
    }
    end
}

/// The pieces of `text`, each with where it starts.
fn pieces(text: &str) -> Vec<(Piece<'_>, usize)> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        let next = bytes.get(at + 1).copied();
        if byte.is_ascii_whitespace() {
            at += 1;
        } else if byte == b'/' && next == Some(b'/') {
            at = text[at..].find('\n').map_or(bytes.len(), |end| at + end);
        } else if byte == b'/' && next == Some(b'*') {
            let mut deep = 1;
            at += 2;
            while at < bytes.len() && deep > 0 {
                if bytes[at..].starts_with(b"/*") {
                    deep += 1;
                    at += 2;
                } else if bytes[at..].starts_with(b"*/") {
                    deep -= 1;
                    at += 2;
                } else {
                    at += 1;
                }
            }
        } else if byte == b'"' {
            at = quoted(bytes, at + 1);
        } else if byte == b'\'' {
            at = ticked(text, at);
        } else if word(byte) {
            let start = at;
            while at < bytes.len() && word(bytes[at]) {
                at += 1;
            }
            let written = &text[start..at];
            let mut after = at;
            while bytes.get(after) == Some(&b'#') {
                after += 1;
            }
            let hashes = after - at;
            if matches!(written, "r" | "br" | "cr") && bytes.get(after) == Some(&b'"') {
                // Text written raw: up to a quote and as many hashes.
                let mut close = String::from("\"");
                close.push_str(&"#".repeat(hashes));
                at = text[after + 1..]
                    .find(&close)
                    .map_or(bytes.len(), |end| after + 1 + end + close.len());
            } else if written == "r" && hashes == 1 && bytes.get(after).copied().is_some_and(word) {
                let start = after;
                at = after;
                while at < bytes.len() && word(bytes[at]) {
                    at += 1;
                }
                found.push((Piece::Raw(&text[start..at]), start));
            } else if matches!(written, "b" | "c") && bytes.get(at) == Some(&b'"') {
                at = quoted(bytes, at + 1);
            } else if written == "b" && bytes.get(at) == Some(&b'\'') {
                at = ticked(text, at);
            } else {
                found.push((Piece::Word(written), start));
            }
        } else if byte == b':' && next == Some(b':') {
            found.push((Piece::Sep, at));
            at += 2;
        } else {
            found.push((Piece::Mark(byte), at));
            at += 1;
        }
    }
    found
}

/// Whether `word` starts a path at the program's own: `crate::net`.
fn own(word: &str) -> bool {
    matches!(word, "crate" | "self" | "super" | "Self")
}

/// Reads what follows a `use`, or one part of what its braces hold,
/// from piece `at`, with `before` the path the braces it is in
/// follow. Leaves `at` past what it read.
fn brought(
    pieces: &[(Piece<'_>, usize)],
    at: &mut usize,
    before: &[String],
    start: usize,
    deep: usize,
    scope: &mut Scope,
) {
    let mut path: Vec<String> = before.to_vec();
    if before.is_empty() && pieces.get(*at).map(|piece| piece.0) == Some(Piece::Sep) {
        path.push(String::new());
        *at += 1;
    }
    loop {
        match pieces.get(*at).map(|piece| piece.0) {
            Some(Piece::Word(name) | Piece::Raw(name)) => {
                *at += 1;
                path.push(name.to_string());
                match pieces.get(*at).map(|piece| piece.0) {
                    Some(Piece::Sep) => *at += 1,
                    other => {
                        // `self` in braces is what the braces follow.
                        if name == "self" && path.len() > 1 {
                            path.pop();
                        }
                        let mut local = path.last().cloned().unwrap_or_default();
                        if other == Some(Piece::Word("as")) {
                            if let Some(Piece::Word(name) | Piece::Raw(name)) =
                                pieces.get(*at + 1).map(|piece| piece.0)
                            {
                                local = name.to_string();
                            }
                            *at += 2;
                        }
                        if local != "_" && !local.is_empty() {
                            scope.brought.push(Brought {
                                local,
                                full: path,
                                at: start,
                            });
                        }
                        return;
                    }
                }
            }
            Some(Piece::Mark(b'{')) => {
                *at += 1;
                if deep == 0 {
                    return;
                }
                loop {
                    match pieces.get(*at).map(|piece| piece.0) {
                        Some(Piece::Mark(b'}')) => {
                            *at += 1;
                            return;
                        }
                        Some(Piece::Mark(b',')) => *at += 1,
                        Some(Piece::Word(_) | Piece::Raw(_) | Piece::Mark(b'{' | b'*')) => {
                            brought(pieces, at, &path, start, deep - 1, scope);
                        }
                        _ => return,
                    }
                }
            }
            Some(Piece::Mark(b'*')) => {
                *at += 1;
                scope.globs.push((path, start));
                return;
            }
            _ => return,
        }
    }
}

impl Said {
    /// What `text` says.
    fn new(text: &str) -> Self {
        let pieces = pieces(text);
        let mut scopes = vec![Scope {
            bytes: 0..text.len(),
            module: true,
            ..Scope::default()
        }];
        let mut macros = HashSet::new();
        let mut current = 0;
        // Whether the braces that open next are a module's.
        let mut module = false;
        let piece = |at: usize| pieces.get(at).map(|piece| piece.0);
        let mut at = 0;
        while at < pieces.len() {
            let (this, start) = pieces[at];
            at += 1;
            match this {
                Piece::Mark(b'{') => {
                    scopes.push(Scope {
                        bytes: start..text.len(),
                        parent: Some(current),
                        module,
                        ..Scope::default()
                    });
                    current = scopes.len() - 1;
                    module = false;
                }
                Piece::Mark(b'}') => {
                    scopes[current].bytes.end = start + 1;
                    current = scopes[current].parent.unwrap_or(0);
                }
                Piece::Mark(b';') => module = false,
                // `use<'a, T>` says what a returned type holds.
                Piece::Word("use") if piece(at) != Some(Piece::Mark(b'<')) => {
                    brought(&pieces, &mut at, &[], start, 8, &mut scopes[current]);
                }
                Piece::Word("extern") if piece(at) == Some(Piece::Word("crate")) => {
                    let Some(Piece::Word(name) | Piece::Raw(name)) = piece(at + 1) else {
                        continue;
                    };
                    let mut local = name;
                    if piece(at + 2) == Some(Piece::Word("as"))
                        && let Some(Piece::Word(name) | Piece::Raw(name)) = piece(at + 3)
                    {
                        local = name;
                    }
                    if name != "self" && local != "_" {
                        scopes[current].brought.push(Brought {
                            local: local.to_string(),
                            full: vec![String::new(), name.to_string()],
                            at: start,
                        });
                    }
                    at += 2;
                }
                Piece::Word("macro_rules") if piece(at) == Some(Piece::Mark(b'!')) => {
                    if let Some(Piece::Word(name) | Piece::Raw(name)) = piece(at + 1) {
                        macros.insert(name.to_string());
                    }
                }
                Piece::Word(
                    kind @ ("mod" | "struct" | "enum" | "union" | "trait" | "type" | "const"
                    | "static" | "fn"),
                ) => {
                    if kind == "static" && piece(at) == Some(Piece::Word("mut")) {
                        at += 1;
                    }
                    let name = match piece(at) {
                        Some(Piece::Raw(name)) => name,
                        Some(Piece::Word(name))
                            if !matches!(
                                name,
                                "fn" | "unsafe" | "async" | "extern" | "mut" | "_" | "impl"
                            ) =>
                        {
                            name
                        }
                        _ => continue,
                    };
                    scopes[current].items.push(name.to_string());
                    module = kind == "mod";
                    at += 1;
                }
                _ => {}
            }
        }
        Self { scopes, macros }
    }

    /// The braces nearest round byte `at`.
    fn around(&self, at: usize) -> usize {
        let mut scope = self
            .scopes
            .partition_point(|scope| scope.bytes.start <= at)
            .saturating_sub(1);
        while !(self.scopes[scope].bytes.start <= at && at < self.scopes[scope].bytes.end) {
            match self.scopes[scope].parent {
                Some(parent) => scope = parent,
                None => break,
            }
        }
        scope
    }

    /// What `name` is where it is written at byte `at`. An item is
    /// looked for only if `items`: a macro's name is no item's.
    fn bound(&self, name: &str, at: usize, items: bool) -> Bound<'_> {
        let mut globs = Vec::new();
        let mut nearer = false;
        let mut scope = Some(self.around(at));
        while let Some(index) = scope {
            let here = &self.scopes[index];
            if items && here.items.iter().any(|item| item == name) {
                return Bound::Own;
            }
            let mut brought: Vec<&Brought> = Vec::new();
            for one in here.brought.iter().filter(|one| one.local == name) {
                if !brought.iter().any(|had| had.full == one.full) {
                    brought.push(one);
                }
            }
            if !brought.is_empty() {
                return Bound::Brought(brought, !nearer);
            }
            globs.extend(here.globs.iter().map(|(path, at)| (path, *at, !nearer)));
            nearer |= !here.globs.is_empty();
            scope = if here.module { None } else { here.parent };
        }
        Bound::Globs(globs)
    }

    /// `path`, as a `use` at byte `at` writes it, written out from
    /// the crate it starts at: each thing it may be, and whether that
    /// is all it may be. Nothing where it is the program's own.
    fn written_out(&self, path: &[String], at: usize, deep: usize) -> (Vec<Vec<String>>, bool) {
        let Some(first) = path.first() else {
            return (Vec::new(), true);
        };
        if first.is_empty() {
            return (vec![path[1..].to_vec()], true);
        }
        if own(first) {
            return (Vec::new(), true);
        }
        match self.bound(first, at, true) {
            Bound::Own => (Vec::new(), true),
            Bound::Brought(brought, sure) if deep > 0 => {
                let mut all = Vec::new();
                let mut sure = sure && brought.len() == 1;
                for one in brought {
                    // `use libc;` says only that `libc` is a crate.
                    if one.full == path || one.full.as_slice() == [first.clone()] {
                        all.push(path.to_vec());
                        continue;
                    }
                    let mut longer = one.full.clone();
                    longer.extend_from_slice(&path[1..]);
                    let (found, certain) = self.written_out(&longer, one.at, deep - 1);
                    sure &= certain && found.len() == 1;
                    all.extend(found);
                }
                (all, sure)
            }
            Bound::Brought(..) => (Vec::new(), false),
            Bound::Globs(_) => (vec![path.to_vec()], true),
        }
    }
}

/// What a name is, by what the file says round where it is written.
enum Bound<'a> {
    /// An item of the file's.
    Own,
    /// What a `use` brings in: each thing it is brought in as, and
    /// whether no glob nearer could have the name too.
    Brought(Vec<&'a Brought>, bool),
    /// Nothing the file names. Each glob may have it: its path, where
    /// it is, and whether no glob nearer could have it too.
    Globs(Vec<(&'a Vec<String>, usize, bool)>),
}

/// What is called, apart: the names of its path, whether it is
/// written from the top (`::std::env::var`), and whether it is a
/// macro. None if it is no path: a method of a value, or a path
/// through a type (`<T as Read>::read`).
fn path(callee: &str) -> Option<(Vec<&str>, bool, bool)> {
    let callee = callee.trim();
    let (callee, mac) = match callee.strip_suffix('!') {
        Some(callee) => (callee.trim_end(), true),
        None => (callee, false),
    };
    let (callee, top) = match callee.strip_prefix("::") {
        Some(callee) => (callee, true),
        None => (callee, false),
    };
    let mut names = Vec::new();
    for part in callee.split("::") {
        let part = part.trim();
        // What says a type is no name: `collect::<Vec<_>>`. Only
        // where nothing inside it is a path.
        if part.starts_with('<') && part.ends_with('>') && !names.is_empty() {
            continue;
        }
        if part.is_empty() || !part.bytes().all(word) || part.as_bytes()[0].is_ascii_digit() {
            return None;
        }
        names.push(part);
    }
    (!names.is_empty()).then_some((names, top, mac))
}

/// A file of Rust: what it says, read the first time a call asks.
#[derive(Default)]
pub(super) struct File {
    said: OnceCell<Said>,
}

impl File {
    /// The door `call` is, in the file that is `written`.
    pub(super) fn hit<'a>(
        &self,
        doors: &'a Doors,
        call: &Call,
        written: &Written<'_>,
    ) -> Option<Hit<'a>> {
        let (names, top, mac) = path(&call.callee)?;
        let at = call.bytes.start;
        let said = self.said.get_or_init(|| Said::new(written.text));
        let whole = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
        if top {
            return found(doors, &[whole(&names)], mac, true, EffectHow::Import);
        }
        if own(names[0]) {
            return None;
        }
        if mac && names.len() == 1 {
            if said.macros.contains(names[0]) {
                return None;
            }
            return match said.bound(names[0], at, false) {
                Bound::Brought(brought, sure) => {
                    let (all, certain) = said.all(&brought, &[]);
                    found(doors, &all, true, sure && certain, EffectHow::Import)
                }
                _ => doors.global.get(&format!("{}!", names[0])).map(|door| Hit {
                    door,
                    name: format!("{}!", names[0]),
                    names: None,
                    how: EffectHow::Global,
                    sure: true,
                }),
            };
        }
        // One bare name that the function is handed, or makes.
        if names.len() == 1 && written.made_here(names[0], at) {
            return None;
        }
        match said.bound(names[0], at, true) {
            Bound::Own => None,
            Bound::Brought(brought, sure) => {
                let rest = whole(&names[1..]);
                let (all, certain) = said.all(&brought, &rest);
                found(doors, &all, mac, sure && certain, EffectHow::Import)
            }
            Bound::Globs(globs) => {
                // A crate by its name, before what a glob may have.
                if names.len() > 1
                    && let Some(hit) = found(doors, &[whole(&names)], mac, true, EffectHow::Import)
                {
                    return Some(hit);
                }
                let mut hits = Vec::new();
                for (glob, at, sure) in globs {
                    let (tops, certain) = said.written_out(glob, at, MOST_FOLLOWED);
                    let all: Vec<Vec<String>> = tops
                        .into_iter()
                        .map(|mut top| {
                            top.extend(whole(&names));
                            top
                        })
                        .collect();
                    hits.extend(found(doors, &all, mac, sure && certain, EffectHow::Import));
                }
                let sure = hits.len() == 1;
                let hit = hits.into_iter().next()?;
                Some(Hit {
                    sure: hit.sure && sure,
                    ..hit
                })
            }
        }
    }
}

impl Said {
    /// Each thing a name `brought` in, with `rest` after it, may be,
    /// written out from its crate; and whether the file says only one.
    fn all(&self, brought: &[&Brought], rest: &[String]) -> (Vec<Vec<String>>, bool) {
        let mut all = Vec::new();
        let mut sure = brought.len() == 1;
        for one in brought {
            let mut longer = one.full.clone();
            longer.extend_from_slice(rest);
            let (found, certain) = self.written_out(&longer, one.at, MOST_FOLLOWED);
            sure &= certain && found.len() == 1;
            all.extend(found);
        }
        (all, sure)
    }
}

/// The door one of `paths` is, each written out from its crate: the
/// first that is one. It is sure only if `sure` and there is one path.
fn found<'a>(
    doors: &'a Doors,
    paths: &[Vec<String>],
    mac: bool,
    sure: bool,
    how: EffectHow,
) -> Option<Hit<'a>> {
    let sure = sure && paths.len() == 1;
    paths.iter().find_map(|path| {
        let mut full = path.join(".");
        if mac {
            full.push('!');
        }
        let (door, name): (&Named, String) = match doors.imported.get(&full) {
            Some(door) => {
                let module = super::dotted(&door.module);
                (door, full[module.len() + 1..].to_string())
            }
            None => doors.of_whole(&full)?,
        };
        Some(Hit {
            door,
            name: name.replace('.', "::"),
            names: None,
            how,
            sure,
        })
    })
}
