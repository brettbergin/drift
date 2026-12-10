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

use super::{Doors, EffectHow, Hit, Kind, Written};
use crate::Call;
use crate::rust_names::{Bound, MOST_FOLLOWED, Said, own, path};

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
        kind: Kind,
        written: &Written<'_>,
    ) -> Option<Hit<'a>> {
        let (names, top, mac) = path(&call.callee)?;
        let at = call.bytes.start;
        let said = written
            .said
            .unwrap_or_else(|| self.said.get_or_init(|| Said::new(written.text)));
        let whole = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
        if top {
            return found(doors, &[whole(&names)], mac, kind, true);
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
                    found(doors, &all, true, kind, sure && certain)
                }
                _ => doors
                    .global
                    .get(&format!("{}!", names[0]))
                    .and_then(|doors| doors.iter().find(|door| door.fits(kind)))
                    .map(|door| Hit {
                        door,
                        module: String::new(),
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
                found(doors, &all, mac, kind, sure && certain)
            }
            Bound::Globs(globs) => {
                // A crate by its name, before what a glob may have.
                if names.len() > 1
                    && let Some(hit) = found(doors, &[whole(&names)], mac, kind, true)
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
                    hits.extend(found(doors, &all, mac, kind, sure && certain));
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

/// The door one of `paths` is, each written out from its crate: the
/// first that is one. It is sure only if `sure` and there is one path.
fn found<'a>(
    doors: &'a Doors,
    paths: &[Vec<String>],
    mac: bool,
    kind: Kind,
    sure: bool,
) -> Option<Hit<'a>> {
    let sure = sure && paths.len() == 1;
    paths.iter().find_map(|path| {
        let mut full = path.join(".");
        if mac {
            full.push('!');
        }
        let (door, module, name) = doors.sent(&full, kind)?;
        Some(Hit {
            door,
            module,
            name: name.replace('.', "::"),
            names: None,
            how: EffectHow::Import,
            sure,
        })
    })
}
