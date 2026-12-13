//! Whether a source's data is handed on: to a sink in the same
//! function, to a call, back to a caller.
//!
//! Calls alone say too little: a function that reads a file and,
//! further on, opens another by a name of its own would be a path
//! though nothing of the one reaches the other, and so would every
//! function called after a request was read. So in
//! a function a source's data is followed through what is written,
//! roughly: the names it is put in (`q = request.args`), the names
//! those are put in (`sql = "..." + q`), a list it is added to
//! (`parts.push(q)`). A sink in the same function is reached only if
//! what it is handed names one of them, or holds the source itself.
//!
//! It reads text, not the tree, the same way in every language: a
//! statement ends at a line's end, a `;`, or a block's brace, outside
//! brackets; it is an assignment if it has an `=` of its own outside
//! brackets; a loop's `for x in y` and `with y as x` put `y` in `x`.
//! Where a source is put in nothing it can be told (`read -r line`, an
//! extractor in a handler's parameters), the names written in it are
//! taken to be what holds its data.

use std::collections::HashSet;
use std::ops::Range;

/// Words that are a language's own and never a name data is put in.
const WORDS: &[&str] = &[
    "and",
    "as",
    "async",
    "await",
    "const",
    "declare",
    "def",
    "do",
    "done",
    "elif",
    "else",
    "export",
    "false",
    "fi",
    "fn",
    "for",
    "func",
    "function",
    "if",
    "in",
    "let",
    "local",
    "mut",
    "new",
    "not",
    "nil",
    "None",
    "null",
    "of",
    "or",
    "pub",
    "range",
    "readonly",
    "ref",
    "return",
    "then",
    "true",
    "True",
    "False",
    "typeset",
    "undefined",
    "var",
    "while",
    "with",
    "yield",
];

/// Methods that put what they are handed in what they are called on.
const ADDS: &[&str] = &[
    "add", "append", "extend", "insert", "push", "put", "set", "unshift", "update", "write",
];

/// A file's statements, as bytes of it, in order.
pub(crate) struct Statements {
    all: Vec<Range<usize>>,
}

impl Statements {
    /// The statements of `text`.
    pub(crate) fn of(text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut all = Vec::new();
        let mut start = 0;
        // What is open: true for a bracket or a brace that is a value
        // (`{ a: 1 }`, `${x}`), false for a block's brace.
        let mut open: Vec<bool> = Vec::new();
        let mut index = 0;
        let mut last = b'\n';
        let end = |all: &mut Vec<Range<usize>>, from: usize, to: usize| {
            if text[from..to].trim().is_empty() {
                return;
            }
            all.push(from..to);
        };
        while index < bytes.len() {
            let byte = bytes[index];
            match byte {
                b'"' | b'\'' | b'`' => {
                    // A quote in a word is an apostrophe in a comment
                    // that was not seen as one, or a Rust lifetime.
                    if byte == b'\'' && last.is_ascii_alphanumeric() && !prefixed(bytes, index) {
                        index += 1;
                        continue;
                    }
                    // A long string (`'''...'''`) ends at three.
                    if byte != b'`'
                        && bytes.get(index + 1) == Some(&byte)
                        && bytes.get(index + 2) == Some(&byte)
                    {
                        index = string(bytes, index).0;
                        last = byte;
                        continue;
                    }
                    let mut at = index + 1;
                    while at < bytes.len() && bytes[at] != byte {
                        if bytes[at] == b'\\' {
                            at += 1;
                        } else if bytes[at] == b'\n' && byte != b'`' && byte != b'"' {
                            break;
                        }
                        at += 1;
                    }
                    index = at.min(bytes.len());
                    last = byte;
                }
                b'#' if last.is_ascii_whitespace() || last == b'\n' => {
                    while index < bytes.len() && bytes[index] != b'\n' {
                        index += 1;
                    }
                    continue;
                }
                b'/' if bytes.get(index + 1) == Some(&b'/') => {
                    while index < bytes.len() && bytes[index] != b'\n' {
                        index += 1;
                    }
                    continue;
                }
                // A pattern written between slashes (`/"|'/i`): a quote
                // in it opens no string.
                b'/' if matches!(
                    last,
                    b'=' | b'(' | b',' | b':' | b'!' | b'&' | b'|' | b'?' | b'[' | b'\n'
                ) =>
                {
                    if let Some(end) = pattern_end(bytes, index) {
                        index = end;
                        last = b'/';
                        continue;
                    }
                }
                b'(' | b'[' => {
                    open.push(true);
                    last = byte;
                }
                b')' | b']' => {
                    // Close what is open up to the bracket, braces a
                    // stray one left open with it.
                    while let Some(value) = open.pop() {
                        if value {
                            break;
                        }
                    }
                    last = byte;
                }
                b'{' => {
                    // A function's body, or a block's, is a block even
                    // inside brackets: `get('/', (req, res) => { ... })`.
                    let before = text[..index].trim_end();
                    let block = last == b')'
                        || before.ends_with("=>")
                        || ["else", "try", "do", "finally"].iter().any(|word| {
                            before.strip_suffix(word).is_some_and(|rest| {
                                !rest.ends_with(|c: char| c.is_alphanumeric() || c == '_')
                            })
                        });
                    let value = matches!(
                        last,
                        b'=' | b'(' | b',' | b':' | b'[' | b'$' | b'?' | b'|' | b'&'
                    ) || (inside(&open) && !block);
                    if !value {
                        end(&mut all, start, index);
                        start = index + 1;
                    }
                    open.push(value);
                    last = byte;
                }
                b'}' => {
                    let value = open.pop().unwrap_or(false);
                    if !value {
                        end(&mut all, start, index);
                        start = index + 1;
                    }
                    last = byte;
                }
                b'\n' | b';' if !inside(&open) => {
                    end(&mut all, start, index);
                    start = index + 1;
                    last = b'\n';
                }
                _ => {
                    if !byte.is_ascii_whitespace() {
                        last = byte;
                    }
                }
            }
            index += 1;
        }
        end(&mut all, start, bytes.len());
        Self { all }
    }

    /// The statements that end after `range` starts and start before
    /// it ends, in order.
    pub(crate) fn within(&self, range: &Range<usize>) -> &[Range<usize>] {
        let from = self
            .all
            .partition_point(|statement| statement.end <= range.start);
        let to = from + self.all[from..].partition_point(|statement| statement.start < range.end);
        &self.all[from..to]
    }

    /// The statement `at` is in, if it is in one.
    fn around(&self, at: usize) -> Option<usize> {
        let index = self.all.partition_point(|statement| statement.end <= at);
        (index < self.all.len() && self.all[index].start <= at).then_some(index)
    }
}

/// Whether the quote at `at` follows the letters a string may have
/// before it (`r'...'`, `b'...'`), and not a word it is an apostrophe
/// in.
fn prefixed(bytes: &[u8], at: usize) -> bool {
    let start = bytes[..at]
        .iter()
        .rposition(|byte| !(byte.is_ascii_alphanumeric() || *byte == b'_'))
        .map_or(0, |before| before + 1);
    std::str::from_utf8(&bytes[start..at])
        .is_ok_and(|word| PREFIXES.contains(&word.to_ascii_lowercase().as_str()))
}

/// Where the pattern whose slash opens at `at` ends, on its line: the
/// byte after its closing slash. None if no slash closes it there, or
/// it is a comment's.
fn pattern_end(bytes: &[u8], at: usize) -> Option<usize> {
    if matches!(bytes.get(at + 1), Some(b'/' | b'*' | b' ' | b'\n') | None) {
        return None;
    }
    let mut index = at + 1;
    let mut class = false;
    while index < bytes.len() && bytes[index] != b'\n' {
        match bytes[index] {
            b'\\' => index += 1,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => return Some(index + 1),
            _ => {}
        }
        index += 1;
    }
    None
}

/// Whether a bracket, or a brace that is a value, is open, with no
/// block opened inside it since.
fn inside(open: &[bool]) -> bool {
    open.last() == Some(&true)
}

/// What stands, among names, for what a shell's function or script is
/// handed: `$1`, `$@`, `$*`.
pub(crate) const POSITIONAL: &str = "$@";

/// Whether `text` names what a shell's function is handed: `$1`,
/// `${2}`, `$@`, `$*`.
fn positional(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.iter().enumerate().any(|(index, &byte)| {
        byte == b'$' && {
            let next = match bytes.get(index + 1) {
                Some(b'{') => bytes.get(index + 2),
                next => next,
            };
            next.is_some_and(|next| matches!(next, b'@' | b'*' | b'1'..=b'9'))
        }
    })
}

/// The names written in `text`: in code and in strings, where a
/// template or a shell puts them (`${q}`, `"$q"`). What a shell's
/// function is handed (`$1`, `$@`) is one name, [`POSITIONAL`].
fn names(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| {
            word.chars()
                .next()
                .is_some_and(|first| first.is_alphabetic() || first == '_')
                && !WORDS.contains(word)
        })
        .chain(positional(text).then_some(POSITIONAL))
}

/// A statement taken apart: where what is put somewhere is, and the
/// names it is put in. None if it puts nothing anywhere.
pub(crate) fn assignment(text: &str) -> Option<(Range<usize>, Vec<&str>)> {
    let trimmed = text.trim_start();
    let lead = text.len() - trimmed.len();
    // `for x in y`, `for (const x of y)`, `for _, x := range y`.
    if let Some(rest) = trimmed.strip_prefix("for")
        && rest.starts_with([' ', '('])
    {
        for word in [" in ", " of ", ":= range "] {
            if let Some(at) = rest.find(word) {
                let split = lead + 3 + at;
                return Some((
                    split + word.len()..text.len(),
                    names(&text[lead + 3..split]).collect(),
                ));
            }
        }
    }
    // `with open(y) as x:`.
    if trimmed.starts_with("with ")
        && let Some(at) = text.rfind(" as ")
    {
        return Some((0..at, names(&text[at + 4..]).collect()));
    }
    let bytes = text.as_bytes();
    let mut depth = 0_i32;
    let mut quote: Option<u8> = None;
    for (index, &byte) in bytes.iter().enumerate() {
        if let Some(open) = quote {
            if byte == open {
                quote = None;
            }
            continue;
        }
        match byte {
            b'"' | b'\'' | b'`' => quote = Some(byte),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'=' if depth == 0 => {
                let before = index.checked_sub(1).map(|at| bytes[at]);
                let after = bytes.get(index + 1).copied();
                if matches!(after, Some(b'=' | b'>' | b'~'))
                    || matches!(before, Some(b'=' | b'!' | b'<' | b'>'))
                {
                    continue;
                }
                return Some((index + 1..text.len(), names(&text[..index]).collect()));
            }
            _ => {}
        }
    }
    None
}

/// Follows what `held` names hold through `statements`, in order: a
/// statement that puts a name holding it in another, or adds it to a
/// list, makes that one hold it too.
fn spread<'a>(text: &'a str, statements: &[&Range<usize>], held: &mut HashSet<&'a str>) {
    // Twice through, for what a loop puts back before where it is.
    for _ in 0..2 {
        for statement in statements {
            let written = &text[(*statement).clone()];
            match assignment(written) {
                Some((from, into)) => {
                    if names(&written[from]).any(|name| held.contains(name)) {
                        held.extend(into);
                    }
                }
                None => {
                    // `parts.push(q)`: what it is added to holds it.
                    let trimmed = written.trim_start();
                    let receiver: &str = trimmed
                        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                        .next()
                        .unwrap_or("");
                    let rest = &trimmed[receiver.len()..];
                    let adds = rest.strip_prefix('.').is_some_and(|rest| {
                        ADDS.iter().any(|add| {
                            rest.strip_prefix(add)
                                .is_some_and(|after| after.trim_start().starts_with('('))
                        })
                    });
                    if !receiver.is_empty() && adds && names(rest).any(|name| held.contains(name)) {
                        held.insert(receiver);
                    }
                }
            }
        }
    }
}

/// What holds data in the function `within` (bytes of the file), if
/// `seed` names what holds it as the function starts: those, and what
/// they are put in.
pub(crate) fn held_within(
    text: &str,
    statements: &Statements,
    within: &Range<usize>,
    seed: &HashSet<String>,
) -> HashSet<String> {
    let mut held: HashSet<&str> = seed.iter().map(String::as_str).collect();
    let from = statements
        .all
        .partition_point(|statement| statement.end <= within.start);
    let inside: Vec<&Range<usize>> = statements.all[from..]
        .iter()
        .take_while(|statement| statement.start < within.end)
        .collect();
    spread(text, &inside, &mut held);
    held.into_iter().map(str::to_string).collect()
}

/// The names a function is handed what it is called with by: those
/// written where it starts, up to its body (`def find(name, limit):`,
/// `(req, res) => {`). `function` is all of it, as bytes of `text`.
pub(crate) fn header(text: &str, function: &Range<usize>) -> Vec<String> {
    let written = &text[function.clone()];
    named(&written[..header_end(written)])
}

/// Where the header of a function, all of it `written`, ends: at its
/// body's brace, or the end of its first line, outside brackets.
pub(crate) fn header_end(written: &str) -> usize {
    let bytes = written.as_bytes();
    let mut depth = 0_i32;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            // Not a Rust lifetime's (`<'a>`, `&'a str`).
            b'\''
                if index > 0
                    && (bytes[index - 1].is_ascii_alphanumeric()
                        || matches!(bytes[index - 1], b'<' | b'&' | b' ' | b',')) => {}
            b'"' | b'\'' | b'`' => {
                index = string(bytes, index).0;
                continue;
            }
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b'{' | b'\n' if depth <= 0 => break,
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        index += 1;
    }
    index.min(written.len())
}

/// The names a function called `name`, all of it `function` (bytes of
/// `text`), is handed things as, in order: the first name written in
/// each of its parameters (`self`, `row` of `row: Row = None`). None
/// for one that is taken apart where it is handed (`{ a, b }`). None
/// in all if they cannot be told.
pub(crate) fn parameters(
    text: &str,
    function: &Range<usize>,
    name: &str,
    family: &str,
) -> Option<Vec<Option<String>>> {
    let written = &text[function.clone()];
    let head = &written[..header_end(written)];
    let first = |piece: &str| -> Option<String> {
        let piece = piece
            .trim_start()
            .trim_start_matches(['*', '&', '.'])
            .trim_start();
        if piece.starts_with(['{', '[', '(']) {
            return None;
        }
        // Swift's optional external argument label is distinct from
        // the local name that receives the value.
        if family == "swift"
            && let Some((labels, _)) = piece.split_once(':')
        {
            return names(labels).last().map(str::to_string);
        }
        if family == "php" {
            let (_, tail) = piece.split_once('$')?;
            return names(tail).next().map(|name| format!("${name}"));
        }
        if matches!(family, "c" | "cpp" | "csharp" | "java") {
            let declarator = piece.split('=').next()?;
            if declarator.contains(['(', '[']) {
                return None;
            }
            return names(declarator).last().map(str::to_string);
        }
        names(piece).next().map(str::to_string)
    };
    if let Some(rest) = head.trim_start().strip_prefix("lambda") {
        let end = rest.find(':').unwrap_or(rest.len());
        return Some(rest[..end].split(',').map(first).collect());
    }
    // The brackets after its name, if its name is written in it; else
    // the first.
    let after = if name.is_empty() {
        0
    } else {
        head.match_indices(name)
            .find(|(at, _)| {
                let before = head[..*at].chars().next_back();
                let next = head[at + name.len()..].chars().next();
                !before.is_some_and(|c| c.is_alphanumeric() || c == '_')
                    && !next.is_some_and(|c| c.is_alphanumeric() || c == '_')
            })
            .map_or(0, |(at, _)| at + name.len())
    };
    let Some(open) = head[after..].find('(').map(|at| after + at) else {
        // `row => ...`
        let arrow = head.find("=>")?;
        let one: Vec<&str> = names(&head[..arrow]).collect();
        return (one.len() == 1).then(|| vec![Some(one[0].to_string())]);
    };
    let bytes = head.as_bytes();
    let mut depth = 0_i32;
    let mut close = None;
    let mut index = open;
    while index < bytes.len() {
        match bytes[index] {
            b'"' | b'\'' | b'`' => {
                index = string(bytes, index).0;
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(index);
                    break;
                }
            }
            _ => {}
        }
        index += 1;
    }
    let group = &head[open..=close?];
    let (pieces, _) = pieces(group);
    Some(
        pieces
            .into_iter()
            .map(|piece| first(&group[piece]))
            .collect(),
    )
}

/// Words that are a language's own, beside [`WORDS`], that are never
/// what a value is made from.
const OWN: &[&str] = &[
    "is",
    "lambda",
    "typeof",
    "instanceof",
    "void",
    "delete",
    "in",
    "await",
];

/// A name a value is made from, as it is written in an expression.
pub(crate) struct Root {
    /// The name.
    pub(crate) name: String,
    /// Where it is written, as bytes of the file.
    pub(crate) bytes: Range<usize>,
}

/// The names the value written at `within` (bytes of `text`) is made
/// from, leaving out what `skip` says: a field's name after a dot, a
/// name a call is handed something by (`key=value`), a key of an
/// object written out, what is called, and what a string written out
/// holds. What is put in a string (`f"{row}"`, `"$row"`) is.
pub(crate) fn roots(text: &str, within: &Range<usize>, skip: &[Range<usize>]) -> Vec<Root> {
    let bytes = text.as_bytes();
    let end = within.end.min(bytes.len());
    let mut found = Vec::new();
    let mut index = within.start;
    let ident =
        |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80;
    let before = |at: usize| {
        bytes[within.start..at]
            .iter()
            .rev()
            .find(|b| !b.is_ascii_whitespace())
            .copied()
    };
    let after = |at: usize| {
        bytes[at..end]
            .iter()
            .find(|b| !b.is_ascii_whitespace())
            .copied()
    };
    let put_in = |found: &mut Vec<Root>, inside: Range<usize>, format: bool| {
        if filled(&text[inside.clone()], format) {
            for name in names(&text[inside.clone()]) {
                if !VALUES.contains(&name) && !OWN.contains(&name) {
                    found.push(Root {
                        name: name.to_string(),
                        bytes: inside.clone(),
                    });
                }
            }
        }
    };
    while index < end {
        if let Some(over) = skip
            .iter()
            .find(|over| over.start <= index && index < over.end)
        {
            index = over.end;
            continue;
        }
        let byte = bytes[index];
        match byte {
            b'"' | b'\'' | b'`' => {
                let (next, inside) = string(bytes, index);
                put_in(&mut found, inside, false);
                index = next;
            }
            b'#' if index == within.start || bytes[index - 1].is_ascii_whitespace() => {
                while index < end && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            b'/' if bytes.get(index + 1) == Some(&b'/') => {
                while index < end && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            _ if byte.is_ascii_digit() => {
                while index < end && (ident(bytes[index]) || bytes[index] == b'.') {
                    index += 1;
                }
            }
            _ if ident(byte) => {
                let start = index;
                while index < end && ident(bytes[index]) {
                    index += 1;
                }
                let word = &text[start..index];
                if matches!(bytes.get(index), Some(b'"' | b'\''))
                    && PREFIXES.contains(&word.to_ascii_lowercase().as_str())
                {
                    let (next, inside) = string(bytes, index);
                    put_in(&mut found, inside, word.to_ascii_lowercase().contains('f'));
                    index = next;
                    continue;
                }
                if WORDS.contains(&word) || VALUES.contains(&word) || OWN.contains(&word) {
                    continue;
                }
                let spread = start >= 3 && &text[start - 3..start] == "...";
                let (was, next) = (before(start), after(index));
                let field_name = was == Some(b'.') && !spread;
                let path = start >= 2 && &text[start - 2..start] == "::";
                let called = next == Some(b'(');
                let rest = &text[index..end];
                let rest = rest.trim_start();
                let keyed =
                    (rest.starts_with('=') && !rest.starts_with("==") && !rest.starts_with("=>"))
                        || (rest.starts_with(':')
                            && !rest.starts_with("::")
                            && matches!(was, Some(b'{' | b',')));
                if field_name || path || called || keyed {
                    continue;
                }
                found.push(Root {
                    name: word.to_string(),
                    bytes: start..index,
                });
            }
            _ => index += 1,
        }
    }
    found
}

/// Whether the function `within` hands back something of what `held`
/// names, or of what is written at `origin`: a `return` of its names
/// one, or is around it. A function with no `return` written in it is
/// taken to hand back what it ends with.
pub(crate) fn hands_back(
    text: &str,
    statements: &Statements,
    within: &Range<usize>,
    held: &HashSet<String>,
    origin: Option<&Range<usize>>,
) -> bool {
    let from = statements
        .all
        .partition_point(|statement| statement.end <= within.start);
    let mut any = false;
    for statement in statements.all[from..]
        .iter()
        .take_while(|statement| statement.start < within.end)
    {
        let written = text[statement.clone()].trim_start();
        let Some(rest) = written.strip_prefix("return") else {
            continue;
        };
        if rest.starts_with(|next: char| next.is_alphanumeric() || next == '_') {
            continue;
        }
        any = true;
        let around = origin
            .is_some_and(|origin| statement.start <= origin.start && origin.end <= statement.end);
        if around || names(rest).any(|name| held.contains(name)) {
            return true;
        }
    }
    !any
}

/// What a source's data is in, in the function `within` (bytes of the
/// file) after it: the names that hold it. `source` is the source's
/// bytes; `names_it` is whether, put in nothing, it is taken to be in
/// the names written in it, as a source is and a call's answer is not.
pub(crate) fn carried(
    text: &str,
    statements: &Statements,
    within: &Range<usize>,
    source: &Range<usize>,
    names_it: bool,
) -> Vec<String> {
    let mut held: HashSet<&str> = HashSet::new();
    let first = statements.around(source.start);
    match first.and_then(|index| {
        let statement = &statements.all[index];
        let written = &text[statement.clone()];
        assignment(written).map(|(from, into)| (statement.start + from.start, into))
    }) {
        // Put in names, from what holds the source.
        Some((from, into)) if from <= source.start => held.extend(into),
        // Put in nothing that can be told: what is written in it.
        _ if names_it => held.extend(names(&text[source.clone()])),
        // A call's answer put in nothing is only where it is written.
        _ => {}
    }
    let Some(first) = first else {
        return held.into_iter().map(str::to_string).collect();
    };
    let after: Vec<&Range<usize>> = statements.all[first + 1..]
        .iter()
        .take_while(|statement| statement.start < within.end)
        .collect();
    spread(text, &after, &mut held);
    held.into_iter().map(str::to_string).collect()
}

/// Whether what is written at `origin` (a door, or a call) in the
/// function `within` is handed out of it to whoever called it: the
/// value is in what a `return` hands back, or is put in a member of
/// what the function was handed or calls its own (`self.home = x`,
/// `this.home = x`, `s.Home = x` with `s` returned), by the names
/// [`carried`] follows. A function whose body is a value
/// (`lambda: x`, `(n) => x`), or of a language whose functions hand
/// back what they end with (`implicit`), hands out what its last
/// statement holds. What is only tested (`if os.Getenv("X") != ""`),
/// or put in a name that is only tested, is used inside and not
/// handed out. In Ruby (`ruby`) what a statement's trailing `if`,
/// `unless`, `while` or `until` tests is only tested (`return unless
/// ENV["X"]`, `return false if ENV["X"] == "0"`), a member is written
/// `@home`, and a block is closed by `end`, which is no value.
pub(crate) fn handed_out(
    text: &str,
    statements: &Statements,
    within: &Range<usize>,
    origin: &Range<usize>,
    selves: &[&str],
    implicit: bool,
    ruby: bool,
) -> bool {
    // A value written out with a brace round the door (Go's `return
    // &Config{Home: os.Getenv("X")}`, `c := Config{...}`) is the
    // statement before the brace.
    let (held, origin) = match written_round(text, statements, within, origin, implicit) {
        Some((_, None)) => return true,
        Some((round, Some(into))) => {
            let seed: HashSet<String> = into.into_iter().collect();
            (
                held_within(text, statements, &(round.end..within.end), &seed),
                round,
            )
        }
        None => (
            carried(text, statements, within, origin, false)
                .into_iter()
                .collect(),
            origin.clone(),
        ),
    };
    let held: HashSet<String> = held.into_iter().filter(|name| name != "_").collect();
    let origin = &origin;
    // Put in what the caller has a hold of.
    let handed = crate::own::parameters(text, within);
    if held
        .iter()
        .any(|name| selves.contains(&name.as_str()) || handed.contains(name))
    {
        return true;
    }
    // What a part of a statement holds: the origin itself, or a name
    // that holds it. In Ruby, not what a trailing `if` tests.
    let holds = |part: Range<usize>| {
        let part = if ruby { untested(text, part) } else { part };
        (part.start <= origin.start && origin.end <= part.end)
            || names(&text[part]).any(|name| held.contains(name))
    };
    let from = statements
        .all
        .partition_point(|statement| statement.end <= within.start);
    let mut any = false;
    let mut last: Option<&Range<usize>> = None;
    for statement in statements.all[from..]
        .iter()
        .take_while(|statement| statement.start < within.end)
    {
        let whole = &text[statement.clone()];
        let written = whole.trim_start();
        last = Some(statement);
        let lead = statement.start + (whole.len() - written.len());
        // A Ruby member (`@home = ENV["HOME"]`) is the object's.
        if ruby
            && written.starts_with('@')
            && let Some((value, _)) = assignment(written)
            && holds(lead + value.start..statement.end)
        {
            return true;
        }
        let Some(rest) = written.strip_prefix("return") else {
            continue;
        };
        if rest.starts_with(|next: char| next.is_alphanumeric() || next == '_') {
            continue;
        }
        any = true;
        if holds(lead + "return".len()..statement.end) {
            return true;
        }
    }
    if any {
        return false;
    }
    // A body that is a value.
    let written = &text[within.clone()];
    let valued = written.trim_start().starts_with("lambda")
        || written.find("=>").is_some_and(|arrow| {
            !written[arrow + 2..].trim_start().starts_with('{') && !written[..arrow].contains('{')
        });
    if valued {
        return true;
    }
    if ruby {
        let body: Vec<&Range<usize>> = statements.all[from..]
            .iter()
            .take_while(|statement| statement.start < within.end)
            .collect();
        return implicit && ruby_last(text, &body).is_some_and(holds);
    }
    implicit && last.is_some_and(|last| holds(last.clone()))
}

/// What a Ruby method ends with, as bytes of `text`, of its
/// statements `all` (its `def` line first): from the last statement
/// as far out as any of its body to the end of the body, its `end`s
/// left out, so that a block a call takes is the call's
/// (`ENV.fetch("X") { "d" }`). A method of one line is its line.
fn ruby_last(text: &str, all: &[&Range<usize>]) -> Option<Range<usize>> {
    let ends = |statement: &&&Range<usize>| text[(**statement).clone()].trim() == "end";
    let mut body: &[&Range<usize>] = all.get(1..).unwrap_or_default();
    while body.last().is_some_and(|last| ends(&last)) {
        body = &body[..body.len() - 1];
    }
    if body.is_empty() {
        return all.first().map(|only| (*only).clone());
    }
    // How far in a statement starts, where it starts its line; one
    // that starts after another on its line is in that one.
    let column = |statement: &Range<usize>| {
        let written = &text[statement.clone()];
        let start = statement.start + (written.len() - written.trim_start().len());
        let line = text[..start].rfind('\n').map_or(0, |at| at + 1);
        if text[line..start].trim().is_empty() {
            start - line
        } else {
            usize::MAX
        }
    };
    let least = body.iter().map(|statement| column(statement)).min()?;
    let first = body
        .iter()
        .rev()
        .find(|statement| column(statement) == least)?;
    Some(first.start..body.last()?.end)
}

/// The part of a Ruby statement at `part` (bytes of `text`) before a
/// trailing `if`, `unless`, `while` or `until` (`return x if y`: `
/// x`), outside strings and brackets: what follows the word is only
/// tested. All of it where there is none.
fn untested(text: &str, part: Range<usize>) -> Range<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0_i32;
    let mut index = part.start;
    while index < part.end {
        match bytes[index] {
            b'"' | b'\'' | b'`' => {
                index = string(bytes, index).0.min(part.end);
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            byte if depth == 0
                && byte.is_ascii_alphabetic()
                && (index == part.start || bytes[index - 1].is_ascii_whitespace()) =>
            {
                let word_end = bytes[index..part.end]
                    .iter()
                    .position(|byte| !(byte.is_ascii_alphanumeric() || *byte == b'_'))
                    .map_or(part.end, |length| index + length);
                if matches!(&text[index..word_end], "if" | "unless" | "while" | "until")
                    && bytes.get(word_end).is_none_or(u8::is_ascii_whitespace)
                {
                    return part.start..index;
                }
                index = word_end;
                continue;
            }
            _ => {}
        }
        index += 1;
    }
    part
}

/// The statement that a brace written after it holds `origin` in, if
/// it is a `return` or puts what is in the brace in names (`return
/// &T{...}`, `x := T{...}`, `return {...}`): all of it, to the brace's
/// close, and the names it puts it in (none for a `return`, or for
/// what a function that hands back what it ends with, `implicit`,
/// ends with: Rust's `Client { proxy: env::var(..).ok() }`). The
/// reader of statements takes such a brace for a block's.
fn written_round(
    text: &str,
    statements: &Statements,
    within: &Range<usize>,
    origin: &Range<usize>,
    implicit: bool,
) -> Option<(Range<usize>, Option<Vec<String>>)> {
    let bytes = text.as_bytes();
    let from = statements
        .all
        .partition_point(|statement| statement.end <= within.start);
    for statement in statements.all[from..]
        .iter()
        .take_while(|statement| statement.start < origin.start)
    {
        if statement.end >= origin.start || bytes.get(statement.end) != Some(&b'{') {
            continue;
        }
        let close = closing_brace(bytes, statement.end)?;
        if close < origin.end {
            continue;
        }
        let written = text[statement.clone()].trim_start();
        let word = written
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .next()
            .unwrap_or("");
        let round = statement.start..close + 1;
        if word == "return" {
            return Some((round, None));
        }
        // The function's own body, or a block's.
        if close + 1 >= within.end
            || matches!(
                word,
                "if" | "for"
                    | "while"
                    | "loop"
                    | "switch"
                    | "select"
                    | "match"
                    | "func"
                    | "fn"
                    | "pub"
                    | "impl"
                    | "async"
                    | "unsafe"
                    | "def"
                    | "else"
                    | "try"
                    | "do"
            )
            || written.trim_end().ends_with(')')
        {
            continue;
        }
        if let Some((_, into)) = assignment(written) {
            return Some((round, Some(into.into_iter().map(str::to_string).collect())));
        }
        // What the function ends with.
        if implicit
            && text[close + 1..within.end]
                .bytes()
                .all(|byte| byte.is_ascii_whitespace() || byte == b'}')
        {
            return Some((round, None));
        }
    }
    None
}

/// The brace that closes the one at `open`, outside strings.
fn closing_brace(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0_i32;
    let mut index = open;
    while index < bytes.len() {
        match bytes[index] {
            b'"' | b'\'' | b'`' => {
                index = string(bytes, index).0;
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

/// What a sink at `sink` (bytes of the file) is handed: the statement
/// it is in, from what is put somewhere if it is an assignment, and
/// all of the sink. Its bytes, and the names written there.
pub(crate) fn handed(
    text: &str,
    statements: &Statements,
    sink: &Range<usize>,
) -> (Range<usize>, Vec<String>) {
    let mut bytes = sink.clone();
    if let Some(index) = statements.around(sink.start) {
        let statement = statements.all[index].clone();
        let from = assignment(&text[statement.clone()])
            .map_or(statement.start, |(from, _)| statement.start + from.start)
            .min(sink.start);
        bytes = from..statement.end.max(sink.end);
    }
    let names = names(&text[bytes.clone()]).map(str::to_string).collect();
    (bytes, names)
}

/// Words that are a value written out, not a name data is put in.
const VALUES: &[&str] = &[
    "True",
    "False",
    "None",
    "true",
    "false",
    "null",
    "nil",
    "undefined",
];

/// The letters a string may have before its quote and still be a
/// string written out (`r"..."`, `b'...'`); with an `f` among them
/// what is in braces is put in it.
const PREFIXES: &[&str] = &["r", "b", "u", "c", "br", "rb", "f", "fr", "rf"];

/// Where the string whose quote opens at `at` ends: the byte after
/// its closing quote, and what is between the quotes. One of three
/// quotes (`"""`) ends at three.
pub(crate) fn string(bytes: &[u8], at: usize) -> (usize, Range<usize>) {
    let quote = bytes[at];
    let three = |index: usize| {
        bytes.get(index) == Some(&quote)
            && bytes.get(index + 1) == Some(&quote)
            && bytes.get(index + 2) == Some(&quote)
    };
    let width = if quote != b'`' && three(at) { 3 } else { 1 };
    let mut index = at + width;
    while index < bytes.len() {
        if bytes[index] == b'\\' {
            index += 2;
            continue;
        }
        if (width == 3 && three(index)) || (width == 1 && bytes[index] == quote) {
            return (index + width, at + width..index);
        }
        index += 1;
    }
    (bytes.len(), (at + width).min(bytes.len())..bytes.len())
}

/// Whether something is put in a string when it is made: `inside` is
/// what is between its quotes, and `format` whether braces put things
/// in it (an f-string). A template's `${x}`, a shell's `$x` and
/// `$(x)`, Ruby's `#{x}`, Swift's `\(x)`: in any language, since a
/// string taken to have something put in it only stays what it was, a
/// sink.
fn filled(inside: &str, format: bool) -> bool {
    let bytes = inside.as_bytes();
    for (index, &byte) in bytes.iter().enumerate() {
        let next = bytes.get(index + 1).copied();
        match byte {
            b'$' if next.is_some_and(|next| {
                next == b'{' || next == b'(' || next == b'_' || next.is_ascii_alphabetic()
            }) =>
            {
                return true;
            }
            b'$' if matches!(next, Some(b'@' | b'*' | b'#' | b'?' | b'$' | b'!' | b'-'))
                || next.is_some_and(|next| next.is_ascii_digit()) && !format =>
            {
                // A shell's `$@` and `$1`. A database's `$1` looks the
                // same, and is taken for the shell's: it stays a sink.
                return true;
            }
            b'#' if next == Some(b'{') => return true,
            b'\\' if next == Some(b'(') => return true,
            b'{' if format => {
                // `{{` is a brace written out.
                let before = index > 0 && bytes[index - 1] == b'{';
                if next != Some(b'{') && !before {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Whether `text`, something a call is handed, is written out in
/// full: strings with nothing put in them, numbers, and the brackets
/// and commas about them, and no name at all. Nothing a program is
/// sent can be in it. What cannot be told is taken not to be.
pub(crate) fn fixed(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut index = 0;
    let mut any = false;
    while index < bytes.len() {
        let byte = bytes[index];
        match byte {
            b'"' | b'\'' | b'`' => {
                let (end, inside) = string(bytes, index);
                if filled(&text[inside], false) {
                    return false;
                }
                index = end;
                any = true;
            }
            b'#' if index == 0 || bytes[index - 1].is_ascii_whitespace() => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            _ if byte.is_ascii_digit() => {
                while index < bytes.len()
                    && (bytes[index].is_ascii_alphanumeric() || matches!(bytes[index], b'_' | b'.'))
                {
                    index += 1;
                }
                any = true;
            }
            _ if byte.is_ascii_alphabetic() || byte == b'_' || byte >= 0x80 => {
                let start = index;
                while index < bytes.len()
                    && (bytes[index].is_ascii_alphanumeric()
                        || bytes[index] == b'_'
                        || bytes[index] >= 0x80)
                {
                    index += 1;
                }
                let word = &text[start..index];
                let quote = matches!(bytes.get(index), Some(b'"' | b'\''));
                let prefix = word.to_ascii_lowercase();
                if quote && PREFIXES.contains(&prefix.as_str()) {
                    let (end, inside) = string(bytes, index);
                    if filled(&text[inside], prefix.contains('f')) {
                        return false;
                    }
                    index = end;
                } else if !VALUES.contains(&word) {
                    return false;
                }
                any = true;
            }
            _ => index += 1,
        }
    }
    any
}

/// What a call is handed, taken apart. `text` is what follows what is
/// called: `(query, values)`, or a shell's ` -l "$dir"`. Each thing it
/// is handed, as bytes of `text`, and whether they could be told
/// apart: in brackets, with commas between.
pub(crate) fn pieces(text: &str) -> (Vec<Range<usize>>, bool) {
    let lead = text.len() - text.trim_start().len();
    let trimmed = text.trim();
    let whole = lead..lead + trimmed.len();
    if !(trimmed.starts_with('(') && trimmed.ends_with(')') && trimmed.len() >= 2) {
        let all = if trimmed.is_empty() {
            Vec::new()
        } else {
            vec![whole]
        };
        return (all, false);
    }
    let bytes = text.as_bytes();
    let (from, to) = (whole.start + 1, whole.end - 1);
    let mut all = Vec::new();
    let mut start = from;
    let mut depth = 0_i32;
    let mut index = from;
    let end = |all: &mut Vec<Range<usize>>, start: usize, index: usize| {
        if !text[start..index].trim().is_empty() {
            all.push(start..index);
        }
    };
    while index < to {
        match bytes[index] {
            b'"' | b'\'' | b'`' => {
                index = string(bytes, index).0.min(to);
                continue;
            }
            b'#' if bytes[index - 1].is_ascii_whitespace() => {
                while index < to && bytes[index] != b'\n' {
                    index += 1;
                }
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                end(&mut all, start, index);
                start = index + 1;
            }
            _ => {}
        }
        index += 1;
    }
    end(&mut all, start, to);
    (all, true)
}

/// Whether `piece`, one thing a call is handed, says where it goes
/// itself, so that counting does not: one handed by a name
/// (`sql=query`, `sql: query`), or spread out (`*parts`, `...parts`).
pub(crate) fn placed(piece: &str) -> bool {
    let piece = piece.trim_start();
    if piece.starts_with('*') || piece.starts_with("...") {
        return true;
    }
    let name = piece
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(piece.len());
    if name == 0 || piece.starts_with(|first: char| first.is_ascii_digit()) {
        return false;
    }
    let rest = piece[name..].trim_start();
    (rest.starts_with('=') && !rest.starts_with("==") && !rest.starts_with("=>"))
        || (rest.starts_with(':') && !rest.starts_with("::"))
}

/// What is left of `piece` without the name it is handed by, if it is
/// handed by one: `True` of `check=True`.
pub(crate) fn unnamed(piece: &str) -> &str {
    let trimmed = piece.trim_start();
    if trimmed.starts_with('*') || trimmed.starts_with("...") || !placed(piece) {
        return piece;
    }
    let at = trimmed.find(['=', ':']).unwrap_or(0);
    &trimmed[at + 1..]
}

/// The names written in `text`, for what a sink is handed.
pub(crate) fn named(text: &str) -> Vec<String> {
    names(text).map(str::to_string).collect()
}

/// What is written of the statement around `at` before it: `rows.forEach(`
/// of `rows.forEach(row => ...)`. Empty if it is in none.
pub(crate) fn before<'a>(text: &'a str, statements: &Statements, at: usize) -> &'a str {
    statements
        .around(at)
        .map_or("", |index| &text[statements.all[index].start..at])
}
