//! Only Here: where the calls a mark names may be made.
//!
//! A requirement with `calls` and `only_in` says that every call of a
//! mark (a family, `cipher`, made of the calls that carry its
//! capability, a pack's mark, or a mark of the folder's own) is made
//! inside one of the places listed, and nowhere else.
//! Each call outside them breaks it, at the call. It is not about
//! paths: a call is there or it is not, whatever reaches it.
//!
//! A place is a glob of files from the folder (`app/security/*.py`,
//! `lib/**`, a folder's name for all of it), or one function of them,
//! `file::function`. A function's name can be dotted with what it is
//! written in, `file::Vault.seal`: the parts before its name are the
//! functions, classes, modules, or impls it is written in, as the
//! lines it is indented under name them, innermost last. A Go method's
//! receiver counts as what it is written in.

use crate::families::names_site;
use crate::graph::End;
use crate::{File, Function, Requirement, Site};

/// A call made where a requirement says it may not be.
pub(crate) struct Outside {
    /// Where it is, as the end of a path says a place.
    pub site: End,
    /// What is called, as it is written: `Fernet`, `AES.new`.
    pub callee: String,
    /// What is called with what it is sent to, to show ([`shown`]).
    pub shown: String,
    /// What it is known by from one check to the next, lines apart.
    pub fingerprint: String,
    /// What else it is known by: of a mark made of a capability
    /// (`crate::families`), as each other rule of its family was.
    pub also: Vec<String>,
    /// Whether it may not block: a mark made of a capability whose
    /// call does not hold.
    pub uncertain: bool,
}

/// The calls of the marks `requirement` names in `files` that are made
/// outside every place its `only_in` lists, in the order of the files.
pub(crate) fn outside(files: &[File], requirement: &Requirement) -> Vec<Outside> {
    let Some(calls) = &requirement.calls else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for file in files {
        // How many times each fingerprint has been seen in this file:
        // two such calls in one function are two breaks, each known
        // by its turn.
        let mut seen: Vec<String> = Vec::new();
        for site in &file.facts.marks {
            if !names_site(calls, site) {
                continue;
            }
            if requirement
                .only_in
                .iter()
                .any(|place| inside(file, site, place))
            {
                continue;
            }
            let within = enclosing(file, site);
            let innermost = within.last().copied();
            let callee = callee(file, site);
            let names: Vec<&str> = within
                .iter()
                .map(|function| function.name.as_str())
                .collect();
            let known = |rule: &str| {
                format!(
                    "only\n{}\n{}\n{}\n{}\n{}",
                    requirement.name,
                    rule,
                    file.path,
                    names.join("/"),
                    callee
                )
            };
            let mut turned = |said: String| {
                let turn = seen.iter().filter(|had| **had == said).count();
                seen.push(said.clone());
                let said = if turn == 0 {
                    said
                } else {
                    format!("{said}\n#{turn}")
                };
                format!("{:016x}", crate::review::fnv(&said))
            };
            let fingerprint = turned(known(&site.rule));
            let also: Vec<String> = site
                .derived
                .iter()
                .flat_map(|derived| &derived.also)
                .map(|rule| turned(known(rule)))
                .collect();
            found.push(Outside {
                site: End {
                    rule: site.rule.clone(),
                    kind: site.kind.clone(),
                    file: file.path.clone(),
                    function: innermost.map(|function| function.name.clone()),
                    function_at: innermost.map(|function| function.at),
                    at: site.at,
                    text: site.text.clone(),
                    indent: site.indent,
                },
                callee,
                shown: shown(file, site),
                fingerprint,
                also,
                uncertain: site.derived.as_ref().is_some_and(|derived| !derived.holds),
            });
        }
    }
    found
}

/// The functions `site` is written in, outermost first.
pub(crate) fn enclosing<'a>(file: &'a File, site: &Site) -> Vec<&'a Function> {
    let mut within: Vec<&Function> = file
        .facts
        .functions
        .iter()
        .filter(|function| {
            function.bytes.start <= site.bytes.start && site.bytes.end <= function.bytes.end
        })
        .collect();
    within.sort_by_key(|function| std::cmp::Reverse(function.bytes.len()));
    within
}

/// What `site` calls, as it is written: the call's callee if a call is
/// the place, or else the place's text up to what it is handed.
pub(crate) fn callee(file: &File, site: &Site) -> String {
    let written: String = file
        .facts
        .calls
        .iter()
        .find(|call| call.bytes == site.bytes)
        .map(|call| call.callee.clone())
        .or_else(|| file.facts.text.get(site.bytes.clone()).map(str::to_string))
        .unwrap_or_else(|| site.text.clone());
    let cut = written
        .find(['(', '\n', ' ', '\t'])
        .map_or(written.as_str(), |at| &written[..at]);
    let cut: String = cut.chars().filter(|c| !c.is_whitespace()).collect();
    if cut.is_empty() {
        site.rule.clone()
    } else {
        cut
    }
}

/// The longest a call is shown with what it is sent to.
const MOST_SHOWN: usize = 120;

/// What `site` calls, to show: as [`callee`] says it, and with what it
/// is sent to where the catalog takes a call's name alone as what is
/// called (Ruby's `OpenSSL::Cipher.new` is `new` there). A call sent to
/// what is not a plain name (another call, something over lines) is
/// shown as [`callee`] says it. Nothing is known by this: a break's
/// fingerprint is made of [`callee`], so what is accepted stays so.
pub(crate) fn shown(file: &File, site: &Site) -> String {
    let callee = callee(file, site);
    let written = file.facts.text.get(site.bytes.clone()).unwrap_or_default();
    let cut = written
        .find(['(', '\n', ' ', '\t'])
        .map_or(written, |at| &written[..at]);
    let Some(before) = cut.strip_suffix(callee.as_str()) else {
        return callee;
    };
    let sent = before.ends_with('.') || before.ends_with("::");
    let plain = before
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | ':' | '@' | '$' | '&'));
    if sent && plain && cut.len() <= MOST_SHOWN {
        cut.to_string()
    } else {
        callee
    }
}

/// Whether `site` of `file` is inside `place`: a glob of files, or a
/// function of them as `file::function`.
pub(crate) fn inside(file: &File, site: &Site, place: &str) -> bool {
    let (files, function) = match place.split_once("::") {
        None => (place, None),
        Some((files, function)) => (files, Some(function)),
    };
    if !glob(files.trim(), &file.path) {
        return false;
    }
    let Some(function) = function else {
        return true;
    };
    let function = function.trim().replace("::", ".");
    let mut parts: Vec<&str> = function.split('.').map(str::trim).collect();
    let Some(name) = parts.pop() else {
        return false;
    };
    enclosing(file, site)
        .into_iter()
        .filter(|candidate| candidate.name == name)
        .any(|candidate| {
            if parts.is_empty() {
                return true;
            }
            let outer = written_in(&file.facts.text, candidate);
            outer.len() >= parts.len() && outer[outer.len() - parts.len()..] == parts[..]
        })
}

/// The words that start what is written around a function, as a name
/// follows them.
const OPENS: [&str; 14] = [
    "class",
    "module",
    "impl",
    "struct",
    "trait",
    "interface",
    "object",
    "enum",
    "namespace",
    "def",
    "fn",
    "function",
    "func",
    "mod",
];

/// The names of what `function` is written in, outermost first: each
/// line it is indented under that opens a class, a module, an impl, or
/// a function, and a Go method's receiver.
pub(crate) fn written_in(text: &str, function: &Function) -> Vec<String> {
    let start = function.bytes.start.min(text.len());
    let Some(line_start) = text
        .get(..start)
        .map(|before| before.rfind('\n').map_or(0, |at| at + 1))
    else {
        return Vec::new();
    };
    let first = text[line_start..].lines().next().unwrap_or("");
    let mut names: Vec<String> = Vec::new();
    if let Some(receiver) = receiver(first) {
        names.push(receiver);
    }
    let mut indent = width(first);
    for line in text[..line_start].lines().rev() {
        if indent == 0 {
            break;
        }
        if line.trim().is_empty() {
            continue;
        }
        let here = width(line);
        if here >= indent {
            continue;
        }
        indent = here;
        if let Some(name) = opened(line) {
            names.push(name);
        }
    }
    names.reverse();
    names
}

/// How far `line` is indented, a tab as four.
pub(crate) fn width(line: &str) -> usize {
    line.chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

/// The words of `line` that could be names.
fn words(line: &str) -> Vec<&str> {
    line.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
        .filter(|word| !word.is_empty())
        .collect()
}

/// The name of what `line` opens, if it opens something: the word
/// after `class`, `def`, `fn`, and the like, or of `impl A for B`, B.
fn opened(line: &str) -> Option<String> {
    let line = line.trim();
    // Generics say nothing of the name.
    let mut plain = String::new();
    let mut depth = 0usize;
    for c in line.chars() {
        match c {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    let words = words(&plain);
    let at = words.iter().position(|word| OPENS.contains(word))?;
    if words[at] == "impl"
        && let Some(after) = words[at..].iter().position(|word| *word == "for")
    {
        return words.get(at + after + 1).map(|word| (*word).to_string());
    }
    words.get(at + 1).map(|word| (*word).to_string())
}

/// The type a Go method is of, from the line it starts on:
/// `func (v *Vault) Seal()` is of `Vault`.
fn receiver(line: &str) -> Option<String> {
    let rest = line.trim_start().strip_prefix("func")?.trim_start();
    let inside = rest.strip_prefix('(')?;
    let inside = &inside[..inside.find(')')?];
    let kind = inside.split_whitespace().last()?;
    let kind = kind.trim_start_matches('*');
    let kind = kind.split('[').next().unwrap_or(kind);
    (!kind.is_empty()).then(|| kind.to_string())
}

/// Whether `pattern`, a glob of files from the folder, names `path`: `*`
/// is any of one name, `?` one character of it, `**` any names, or
/// none; a pattern that names a folder names all that is in it.
#[must_use]
pub(crate) fn glob(pattern: &str, path: &str) -> bool {
    let pattern = pattern.trim_start_matches("./");
    let path = path.trim_start_matches("./");
    let pattern = pattern.trim_end_matches('/');
    if pattern.is_empty() {
        return false;
    }
    let pieces: Vec<&str> = pattern.split('/').collect();
    let names: Vec<&str> = path.split('/').collect();
    if names_match(&pieces, &names) {
        return true;
    }
    // A folder: what is in it.
    let mut folder = pieces.clone();
    folder.push("**");
    names_match(&folder, &names)
}

fn names_match(pieces: &[&str], names: &[&str]) -> bool {
    match pieces.split_first() {
        None => names.is_empty(),
        Some((&"**", rest)) => (0..=names.len()).any(|skip| names_match(rest, &names[skip..])),
        Some((piece, rest)) => names
            .split_first()
            .is_some_and(|(name, names)| one(piece, name) && names_match(rest, names)),
    }
}

/// Whether `pattern`, with `*` and `?`, is all of `name`.
fn one(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, n));
                p += 1;
            }
            Some('?') => {
                p += 1;
                n += 1;
            }
            Some(c) if *c == name[n] => {
                p += 1;
                n += 1;
            }
            _ => {
                let Some((at, taken)) = star else {
                    return false;
                };
                star = Some((at, taken + 1));
                p = at + 1;
                n = taken + 1;
            }
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::{glob, opened, receiver};

    #[test]
    fn globs() {
        assert!(glob("app/security/crypto.py", "app/security/crypto.py"));
        assert!(glob("app/security", "app/security/crypto.py"));
        assert!(glob("app/security/", "app/security/x/crypto.py"));
        assert!(glob("app/*/crypto.py", "app/security/crypto.py"));
        assert!(!glob("app/*/crypto.py", "app/a/b/crypto.py"));
        assert!(glob("app/**/crypto.py", "app/a/b/crypto.py"));
        assert!(glob("app/**/crypto.py", "app/crypto.py"));
        assert!(glob("**/crypto.py", "crypto.py"));
        assert!(glob("app/*.py", "app/x.py"));
        assert!(!glob("app/*.py", "app/x.js"));
        assert!(glob("app/cr?pto.py", "app/crypto.py"));
        assert!(!glob("app/security/crypto.py", "app/security/crypto.pyc"));
        assert!(!glob("app", "application/x.py"));
    }

    #[test]
    fn what_a_line_opens() {
        assert_eq!(opened("class Vault(Base):").as_deref(), Some("Vault"));
        assert_eq!(
            opened("export default class Vault {").as_deref(),
            Some("Vault")
        );
        assert_eq!(
            opened("impl<T: X> Seal for Vault<T> {").as_deref(),
            Some("Vault")
        );
        assert_eq!(opened("impl Vault {").as_deref(), Some("Vault"));
        assert_eq!(opened("    def seal(self):").as_deref(), Some("seal"));
        assert_eq!(opened("module Crypto").as_deref(), Some("Crypto"));
        assert_eq!(opened("x = 1"), None);
        assert_eq!(
            receiver("func (v *Vault) Seal() {").as_deref(),
            Some("Vault")
        );
        assert_eq!(receiver("func (Vault) Seal() {").as_deref(), Some("Vault"));
        assert_eq!(receiver("func Seal() {"), None);
    }
}
