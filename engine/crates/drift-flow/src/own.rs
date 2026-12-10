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
/// something as `name`: `name` is the name of one of its parameters
/// (or of its receiver, in Go). Only the names: a type a parameter or
/// the result is said to have (`func gitCmd() *exec.Cmd`, `def f(p:
/// os.PathLike)`, `(a: http.Agent)`), and a default (`def f(x =
/// os.environ)`), name nothing it is handed.
pub(crate) fn handed(text: &str, function: &Range<usize>, name: &str) -> bool {
    parameters(text, function).iter().any(|had| had == name)
}

/// The names the function that is `function` of `text` is handed, in
/// the order they are written: each parameter's name, all of the
/// names of one taken apart where it is handed (`{ a, b }`), and a Go
/// method's receiver.
pub(crate) fn parameters(text: &str, function: &Range<usize>) -> Vec<String> {
    let Some(written) = text.get(function.clone()) else {
        return Vec::new();
    };
    let head = &written[..link::header_end(written)];
    groups(head)
        .into_iter()
        .flat_map(pieces)
        .flat_map(piece_names)
        .collect()
}

/// `text` after the word `word` it starts with, if it does.
fn after_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(word)?;
    (!rest.bytes().next().is_some_and(self::word)).then_some(rest)
}

/// Where the bracket that opens at the start of `text` closes: what is
/// inside it, and what is after it. None if it opens none, or does not
/// close.
fn bracketed(text: &str) -> Option<(&str, &str)> {
    let bytes = text.as_bytes();
    if !matches!(bytes.first(), Some(b'(' | b'[' | b'{')) {
        return None;
    }
    let mut depth = 0_i32;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\'' if lifetime(bytes, index) => {}
            b'"' | b'\'' | b'`' => {
                index = link::string(bytes, index).0;
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&text[1..index], &text[index + 1..]));
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

/// Whether the quote at `at` is a Rust lifetime's (`<'a>`, `&'a str`)
/// and opens no string.
fn lifetime(bytes: &[u8], at: usize) -> bool {
    let named = bytes[at + 1..]
        .iter()
        .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_')
        .count();
    at > 0
        && (bytes[at - 1].is_ascii_alphanumeric()
            || matches!(bytes[at - 1], b'<' | b'&' | b' ' | b','))
        && bytes
            .get(at + 1)
            .is_some_and(|next| next.is_ascii_alphabetic() || *next == b'_')
        && bytes.get(at + 1 + named) != Some(&b'\'')
}

/// What a function's header, `head`, lists what it is handed in: the
/// inside of its parameters' brackets, and of a Go method's receiver
/// too; what is between a closure's bars; what is before a lambda's
/// colon or a bare arrow; what follows a Ruby method's name with no
/// brackets.
fn groups(head: &str) -> Vec<&str> {
    let mut head = head.trim_start();
    // A closure's bars (Rust).
    let bars = head.strip_prefix("async").map_or(head, str::trim_start);
    let bars = after_word(bars, "move").map_or(bars, str::trim_start);
    if let Some(rest) = bars.strip_prefix('|') {
        return vec![&rest[..rest.find('|').unwrap_or(rest.len())]];
    }
    // A lambda (Python).
    if let Some(rest) = after_word(head, "lambda") {
        let end = top_level(rest, b':').unwrap_or(rest.len());
        return vec![&rest[..end]];
    }
    // What is visible where (Rust's `pub(crate)`) is no parameter.
    if let Some(rest) = head.strip_prefix("pub")
        && rest.starts_with('(')
        && let Some((_, after)) = bracketed(rest)
    {
        head = after.trim_start();
    }
    // Go: a method's receiver, then its name and parameters; or a
    // function literal's parameters.
    if let Some(rest) = after_word(head, "func") {
        let rest = rest.trim_start();
        if rest.starts_with('(') {
            let Some((first, after)) = bracketed(rest) else {
                return Vec::new();
            };
            let after = after.trim_start();
            let name = after.bytes().take_while(|byte| word(*byte)).count();
            if name == 0 {
                return vec![first];
            }
            let mut found = vec![first];
            found.extend(first_group(&after[name..]));
            return found;
        }
    }
    // Ruby, whose parameters may be written with no brackets.
    if let Some(rest) = after_word(head, "def") {
        let rest = rest.trim_start();
        let end = rest
            .find(|c: char| c == '(' || c.is_whitespace())
            .unwrap_or(rest.len());
        let after = rest[end..].trim_start();
        if after.starts_with('(') {
            return bracketed(after)
                .map(|(inside, _)| vec![inside])
                .unwrap_or_default();
        }
        let line = after.lines().next().unwrap_or("").trim();
        return if line.is_empty() {
            Vec::new()
        } else {
            vec![line]
        };
    }
    first_group(head).into_iter().collect()
}

/// The first bracket of parameters in `head`, past a name and what a
/// generic is handed (`<T extends X>`, `[T any]`); or, where a bare
/// arrow comes first (`row => ..`), what is before it.
fn first_group(head: &str) -> Option<&str> {
    let bytes = head.as_bytes();
    let (mut angle, mut depth) = (0_i32, 0_i32);
    let mut index = 0;
    while index < bytes.len() {
        let before = index.checked_sub(1).map(|at| bytes[at]);
        match bytes[index] {
            b'\'' if lifetime(bytes, index) => {}
            b'"' | b'\'' | b'`' => {
                index = link::string(bytes, index).0;
                continue;
            }
            b'<' if before.is_none_or(word) => angle += 1,
            b'>' if angle > 0 && !matches!(before, Some(b'-' | b'=')) => angle -= 1,
            b'=' if angle == 0 && depth == 0 && bytes.get(index + 1) == Some(&b'>') => {
                return Some(&head[..index]);
            }
            b'[' | b'{' => depth += 1,
            b']' | b'}' => depth -= 1,
            b'(' if angle == 0 && depth == 0 => {
                return bracketed(&head[index..]).map(|(inside, _)| inside);
            }
            _ => {}
        }
        index += 1;
    }
    None
}

/// Where `byte` is first written in `text` outside brackets.
fn top_level(text: &str, byte: u8) -> Option<usize> {
    let mut depth = 0_i32;
    for (index, &at) in text.as_bytes().iter().enumerate() {
        match at {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ if at == byte && depth == 0 => return Some(index),
            _ => {}
        }
    }
    None
}

/// What a list of parameters is, taken apart at its commas: each
/// parameter as it is written.
fn pieces(list: &str) -> Vec<&str> {
    let bytes = list.as_bytes();
    let (mut angle, mut depth) = (0_i32, 0_i32);
    let (mut start, mut index) = (0, 0);
    let mut found = Vec::new();
    while index < bytes.len() {
        let before = index.checked_sub(1).map(|at| bytes[at]);
        match bytes[index] {
            b'\'' if lifetime(bytes, index) => {}
            b'"' | b'\'' | b'`' => {
                index = link::string(bytes, index).0;
                continue;
            }
            b'<' if before.is_some_and(word) => angle += 1,
            b'>' if angle > 0 && !matches!(before, Some(b'-' | b'=')) => angle -= 1,
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if angle == 0 && depth == 0 => {
                found.push(&list[start..index]);
                start = index + 1;
            }
            _ => {}
        }
        index += 1;
    }
    found.push(&list[start.min(list.len())..]);
    found
}

/// The names one parameter, as it is written, is handed by: its first
/// name, past what says how it is handed (`*`, `**`, `...`, `&`, `mut`,
/// `public`); all the names of one taken apart (`{ a, b }`).
fn piece_names(piece: &str) -> Vec<String> {
    let mut piece = piece.trim();
    loop {
        let before = piece;
        for lead in ["...", "**", "*", "&"] {
            piece = piece.strip_prefix(lead).unwrap_or(piece).trim_start();
        }
        // A Rust lifetime: `&'a mut self`.
        if let Some(rest) = piece.strip_prefix('\'')
            && let Some(space) = rest.find(char::is_whitespace)
            && rest[..space].bytes().all(word)
        {
            piece = rest[space..].trim_start();
        }
        for lead in [
            "mut",
            "ref",
            "async",
            "public",
            "private",
            "protected",
            "readonly",
            "override",
        ] {
            if let Some(rest) = after_word(piece, lead)
                && rest.starts_with(char::is_whitespace)
            {
                piece = rest.trim_start();
            }
        }
        if piece == before {
            break;
        }
    }
    if let Some((inside, _)) = bracketed(piece) {
        return link::named(inside);
    }
    let name: String = piece
        .bytes()
        .take_while(|byte| word(*byte))
        .map(char::from)
        .collect();
    if name.starts_with(|c: char| c.is_ascii_digit()) || name.is_empty() {
        return Vec::new();
    }
    vec![name]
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
    use super::{Import, imported_as, parameters};

    /// The names a function written `text` (all of it the function) is
    /// handed.
    fn handed_in(text: &str) -> Vec<String> {
        parameters(text, &(0..text.len()))
    }

    #[test]
    fn a_function_is_handed_its_parameters_names_and_not_their_types() {
        let cases: &[(&str, &[&str])] = &[
            // Go: the receiver, the parameters, not the result.
            (
                "func (c *Client) Get(url string, n ...int) (*http.Response, error) {",
                &["c", "url", "n"],
            ),
            ("func gitCmd() *exec.Cmd {", &[]),
            ("func Map[T any](xs []T, f func(T) T) []T {", &["xs", "f"]),
            ("func(r *http.Request) *exec.Cmd { return nil }", &["r"]),
            ("func f(a, b int,\n\tc map[string]int) {", &["a", "b", "c"]),
            // Python: names, not annotations or defaults.
            (
                "def f(self, path: os.PathLike = os.curdir, *args, key=None, **rest) -> requests.Response:",
                &["self", "path", "args", "key", "rest"],
            ),
            ("async def g(*, os: 'Fake', /) -> os.PathLike:", &["os"]),
            ("lambda run, os=os: run()", &["run", "os"]),
            ("def one(x: dict[str, int]): return x", &["x"]),
            // TypeScript and JavaScript.
            (
                "function f<T extends Map<string, number>>(a: http.Agent, b = https.globalAgent): http.ClientRequest {",
                &["a", "b"],
            ),
            (
                "async (url: string): Promise<https.Agent> => https.get(url)",
                &["url"],
            ),
            ("async url => fetch(url)", &["url"]),
            (
                "({ fetch, exec: run }, [a, b], ...more) => fetch()",
                &["fetch", "exec", "run", "a", "b", "more"],
            ),
            (
                "constructor(private readonly http: HttpClient, public name = 'x') {",
                &["http", "name"],
            ),
            ("get value(): string {", &[]),
            // Rust.
            (
                "pub(crate) fn k<'a, P: AsRef<Path>>(&'a mut self, mut x: P, (a, b): (u8, u8)) -> env::Args {",
                &["self", "x", "a", "b"],
            ),
            ("move |fs: Fake, n| fs.len() + n", &["fs", "n"]),
            // Ruby.
            (
                "def run(cmd = system('true'), *rest, key: 1, &done)",
                &["cmd", "rest", "key", "done"],
            ),
            ("def self.go a, b = ENV['X']", &["a", "b"]),
        ];
        for (text, names) in cases {
            assert_eq!(handed_in(text), *names, "{text}");
        }
    }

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
