//! Whose a name is: a library's, or the file's own.
//!
//! A family (`crate::census`, `crate::only`) names a library's calls
//! as they are written, and some are written as one bare word:
//! `fetch`, `execSync`, `urlopen`, `Fernet`. A file that makes that
//! word itself means its own thing by it: a function it defines
//! (`const exec = async (step, run) => ...`), a name a function is
//! handed (`run(fetch)`), a name something is put in (`var exec =
//! uncurry(pattern.exec)`, `const { fetch } = this.props`), or a name
//! it imports from a file beside it (`import { exec } from
//! "./steps"`). A call of it there is not the library's, and a gate
//! that blocked on it would block on a guess.
//!
//! The other way round, a name a file imports from a library is that
//! library's whatever the file calls it: `import JWT from
//! "jsonwebtoken"` makes `JWT.decode` a call of `jsonwebtoken.decode`,
//! and `from subprocess import Popen` makes `Popen` a call of
//! `subprocess.Popen`.
//!
//! All of it is by how the file is written, roughly, and errs toward
//! saying a name is the file's own: a call missed is said by nobody; a
//! call wrongly found stops a commit.

use std::ops::Range;

use crate::link;
use crate::{Function, Import};

/// Whether `module`, as an import writes it, is a file of the
/// folder's by how it is written: `./steps`, `..db`, `~/utils`.
fn beside(module: &str) -> bool {
    module.starts_with(['.', '/', '~', '#']) || module.starts_with("@/")
}

fn word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80
}

/// `callee` as it is written, if it is one bare name.
fn bare(callee: &str) -> Option<&str> {
    let callee = callee.trim();
    (!callee.is_empty() && callee.bytes().all(word)).then_some(callee)
}

/// `callee` with the name it starts with written out as what the file
/// imports it as: `JWT.decode` as `jsonwebtoken.decode`, `Popen` as
/// `subprocess.Popen`. None if it starts with no name the file
/// imports from a library, or is written that way already.
pub(crate) fn imported_as(callee: &str, imports: &[Import]) -> Option<String> {
    if imports.is_empty() {
        return None;
    }
    let spaced: String = callee.chars().filter(|c| !c.is_whitespace()).collect();
    let end = spaced
        .bytes()
        .position(|byte| !word(byte))
        .unwrap_or(spaced.len());
    let (head, rest) = spaced.split_at(end);
    if head.is_empty() {
        return None;
    }
    let import = imports.iter().find(|import| import.local == head)?;
    if beside(&import.module) {
        return None;
    }
    let module = import
        .module
        .strip_prefix("node:")
        .unwrap_or(&import.module);
    let full = match &import.name {
        Some(name) => format!("{module}.{name}{rest}"),
        None => format!("{module}{rest}"),
    };
    (full != spaced).then_some(full)
}

/// Whether `callee`, called at byte `at` of `text`, is one bare name
/// that the file makes itself (above). A name the file imports from a
/// library is the library's.
pub(crate) fn made_here(
    callee: &str,
    at: usize,
    functions: &[Function],
    imports: &[Import],
    text: &str,
) -> bool {
    let Some(name) = bare(callee) else {
        return false;
    };
    if let Some(import) = imports.iter().find(|import| import.local == name) {
        return beside(&import.module);
    }
    let around = |range: &Range<usize>| range.start <= at && at < range.end;
    functions.iter().any(|function| {
        (function.name == name && !method(text, function, name))
            || (around(&function.bytes) && handed(text, &function.bytes, name))
    }) || put_in(name, at, functions, text)
}

/// Whether `function`, called `name`, is written as a method is in a
/// class or an object (`fetch(id) {`, `async fetch(id) {`): one that
/// a bare `fetch()` does not call.
pub(crate) fn method(text: &str, function: &Function, name: &str) -> bool {
    let Some(mut written) = text.get(function.bytes.clone()) else {
        return false;
    };
    loop {
        written = written.trim_start();
        let Some(rest) = [
            "async ",
            "static ",
            "public ",
            "private ",
            "protected ",
            "override ",
            "get ",
            "set ",
            "*",
        ]
        .iter()
        .find_map(|lead| written.strip_prefix(lead)) else {
            break;
        };
        written = rest;
    }
    written
        .strip_prefix(name)
        .is_some_and(|rest| rest.trim_start().starts_with(['(', '<']))
}

/// Whether the function that is `function` of `text` is handed
/// something as `name`: it is written where the function starts, up
/// to its body.
pub(crate) fn handed(text: &str, function: &Range<usize>, name: &str) -> bool {
    let Some(written) = text.get(function.clone()) else {
        return false;
    };
    let first = written.lines().next().unwrap_or("");
    let open = first.matches('(').count();
    if open > first.matches(')').count() {
        // What it is handed goes on over lines: all of it, up to the
        // body, but for the function's own name.
        let own = usize::from(
            first
                .find('(')
                .is_some_and(|open| link::named(&first[..open]).iter().any(|had| had == name)),
        );
        let said = link::header(text, function);
        return said.iter().filter(|had| *had == name).count() > own;
    }
    // Up to the body, where one line holds both: `(fetch) => fetch()`,
    // `lambda run: run()`, `def f(run): return run()`.
    let mut head = first;
    if let Some(arrow) = head.find("=>") {
        head = &head[..arrow];
    } else if head.trim_start().starts_with("lambda") {
        head = &head[..head.find(':').unwrap_or(head.len())];
    } else if let Some(close) = head.find("):") {
        head = &head[..close];
    } else if head.trim_end().ends_with('{') {
        head = &head[..head.rfind('{').unwrap_or(head.len())];
    } else if let Some(close) = head.find(')')
        && let Some(body) = head[close..].find('{')
    {
        // A body on the same line: `function go() { cp.exec(x); }`.
        head = &head[..close + body];
    }
    // Past the function's own name: only what it is handed.
    if let Some(open) = head.find('(') {
        head = &head[open..];
    }
    link::named(head).iter().any(|had| had == name)
}

/// Whether something is put in `name` where a call at `at` would see
/// it: at the top of the file, or in a function the call is in.
/// `name = ...`, `name := ...`, and `{ a, name } = ...`.
fn put_in(name: &str, at: usize, functions: &[Function], text: &str) -> bool {
    let bytes = text.as_bytes();
    let assigned = |rest: &str| {
        (rest.starts_with('=') && !rest.starts_with("==") && !rest.starts_with("=>"))
            || rest.starts_with(":=")
    };
    for (found, _) in text.match_indices(name) {
        let end = found + name.len();
        if found > 0 && (word(bytes[found - 1]) || matches!(bytes[found - 1], b'.' | b'@')) {
            continue;
        }
        if end < bytes.len() && word(bytes[end]) {
            continue;
        }
        let rest = text[end..].trim_start_matches([' ', '\t']);
        let apart = || {
            if !rest.starts_with([',', '}']) {
                return false;
            }
            let Some(open) = text[..found].rfind('{') else {
                return false;
            };
            if text[open..found].contains(['}', ';']) {
                return false;
            }
            text[end..]
                .find('}')
                .is_some_and(|close| assigned(text[end + close + 1..].trim_start()))
        };
        if !(assigned(rest) || apart()) {
            continue;
        }
        // The type something is said to have is not what the value is
        // put in: `const at: Date = new Date()`.
        let lead = text[..found].trim_end_matches([' ', '\t']);
        if assigned(rest)
            && lead
                .strip_suffix(':')
                .is_some_and(|name| name.bytes().next_back().is_some_and(word))
        {
            continue;
        }
        // The library's own, under its own name: `urlopen =
        // urllib.request.urlopen`.
        let put = rest.trim_start_matches([':', '=', ' ', '\t']);
        let put = put
            .lines()
            .next()
            .unwrap_or("")
            .trim_end_matches([';', ' ']);
        if put.strip_suffix(name).is_some_and(|before| {
            before.ends_with('.') && before.bytes().all(|b| word(b) || b == b'.')
        }) {
            continue;
        }
        let inner = functions
            .iter()
            .filter(|function| function.bytes.start <= found && found < function.bytes.end)
            .min_by_key(|function| function.bytes.len());
        // A field of a class (`fetch = async (path) => ...` among its
        // methods) is not what a bare call reaches.
        let line = &text[text[..found].rfind('\n').map_or(0, |at| at + 1)..found];
        let lead = line.trim_start();
        let field = inner.is_none()
            && line.len() > lead.len()
            && lead.split_whitespace().all(|word| {
                matches!(
                    word,
                    "public" | "private" | "protected" | "readonly" | "static"
                )
            });
        if field {
            continue;
        }
        if inner.is_none_or(|function| function.bytes.start <= at && at < function.bytes.end) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{Import, imported_as};

    fn import(local: &str, module: &str, name: Option<&str>) -> Import {
        Import {
            local: local.to_string(),
            module: module.to_string(),
            name: name.map(str::to_string),
        }
    }

    #[test]
    fn a_name_is_what_it_is_imported_as() {
        let imports = [
            import("JWT", "jsonwebtoken", None),
            import("sh", "node:child_process", Some("exec")),
            import("steps", "./steps", None),
            import("jwt", "jwt", None),
        ];
        assert_eq!(
            imported_as("JWT.decode", &imports).as_deref(),
            Some("jsonwebtoken.decode")
        );
        assert_eq!(
            imported_as("sh", &imports).as_deref(),
            Some("child_process.exec")
        );
        assert_eq!(imported_as("steps.exec", &imports), None);
        assert_eq!(imported_as("jwt.sign", &imports), None);
        assert_eq!(imported_as("other.sign", &imports), None);
    }
}
