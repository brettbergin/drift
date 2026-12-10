//! Fingerprints: what a function looks like, so that functions shaped
//! like one a person pointed at can be found (`crate::lookalike`;
//! docs/flow.md, "Fingerprints and look-alikes").
//!
//! A function's [`Fingerprint`] is worked out from what the read of
//! its file already holds (its functions, calls and imports, and its
//! text) and from the folder's effect summaries: nothing is parsed
//! again, and nothing more is kept with a file's scan. It has four
//! parts.
//!
//! - **Effects**: what the function reaches ([`crate::Summaries::reached`]),
//!   the sure ones and the rest apart.
//! - **Shape**: its parameters (a receiver, `self`, `cls`, `this`,
//!   left out), each name in lower-case words joined by `_`
//!   (`maxRetries` and `max_retries` are both `max_retries`); whether
//!   it hands a value back; whether it is `async`.
//! - **Callees**: the functions of the folder its calls are surely
//!   worked out to be to, by place, and the name each call of it ends in, in lower
//!   case, with the package it is of where the file imports what the
//!   call starts with (`requests.get` is `get` of `requests`).
//! - **A normalised body**: the function's text as tokens, with
//!   comments and space dropped, each string `S` and each number `N`,
//!   the language's keywords, operators and brackets as written, every
//!   name it is handed or puts a value in (its parameters and locals)
//!   `$1`, `$2`, ... in the order each is first used, its own name `F`,
//!   a module the file imports whole where a name is taken from it
//!   (`requests` of `requests.get`) `M`, a Python docstring left out,
//!   and every other name (what it calls, a member after `.`, a type)
//!   as written: the package is the callees' to say. From it, the set of its k-grams ([`K`] tokens
//!   in a row), each hashed with the names it is handed numbered again
//!   from 1 inside the window, so that a name added early does not
//!   change every window after it.
//!
//! The tokens are read from the text by a small reader of each family
//! of languages (what a comment and a string are, and its keywords),
//! not from the tree: what tells a local from another name is that it
//! is handed in, or written to (`x = `, `let x`, `for x in`, `as x`,
//! `|x|`, `x =>`). Every number in a fingerprint is fixed arithmetic
//! on its text (FNV-1a of a token, SplitMix64's finish to mix a
//! window, [`crate::lasting::stable`] for its [`Fingerprint::id`]), so
//! it is the same in every run, on every machine.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::Serialize;

use crate::graph::{File, last_name};
use crate::lasting::stable;
use crate::left::Left;
use crate::only::written_in;
use crate::summary::{Scope, Summaries, package};
use crate::{Function, Place};

/// How many tokens in a row a k-gram is.
pub const K: usize = 5;

/// The version of the recipe, written at the start of a fingerprint's
/// [`Fingerprint::id`]: a change to how a function is read changes it.
pub const RECIPE: &str = "f1";

/// What a token is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Word,
    Text,
    Number,
    Mark,
}

/// A token of a function's text: where it is in it and on which of its
/// lines.
#[derive(Clone, Copy, Debug)]
struct Token {
    kind: Kind,
    start: usize,
    end: usize,
    line: u32,
}

/// The operators of more than one character, longest first.
const OPERATORS: &[&str] = &[
    "<<=", ">>=", "**=", "//=", "===", "!==", "...", "||=", "&&=", "??=", "->", "=>", "==", "!=",
    "<=", ">=", "&&", "||", "::", "+=", "-=", "*=", "/=", "%=", "|=", "&=", "^=", "**", "//", "<<",
    ">>", "?.", "??", ":=", "++", "--", "&.", "..",
];

/// The operators that put a value in what is written before them.
const ASSIGNS: &[&str] = &[
    "=", ":=", "+=", "-=", "*=", "/=", "%=", "|=", "&=", "^=", "<<=", ">>=", "**=", "//=", "||=",
    "&&=", "??=",
];

/// The receivers a function is handed that are no parameter of its
/// shape.
const RECEIVERS: &[&str] = &["self", "cls", "this"];

/// The modifiers written before a parameter's name.
const MODIFIERS: &[&str] = &[
    "mut",
    "ref",
    "const",
    "readonly",
    "public",
    "private",
    "protected",
    "var",
    "let",
    "val",
];

/// The keywords of a family of languages.
fn keywords(family: &str) -> &'static [&'static str] {
    match family {
        "python" => &[
            "def", "class", "return", "if", "elif", "else", "for", "while", "in", "not", "and",
            "or", "is", "None", "True", "False", "try", "except", "finally", "raise", "with", "as",
            "lambda", "yield", "await", "async", "pass", "break", "continue", "import", "from",
            "global", "nonlocal", "del", "assert", "self", "cls",
        ],
        "go" => &[
            "func",
            "return",
            "if",
            "else",
            "for",
            "range",
            "go",
            "defer",
            "select",
            "switch",
            "case",
            "default",
            "break",
            "continue",
            "var",
            "const",
            "type",
            "struct",
            "interface",
            "map",
            "chan",
            "nil",
            "true",
            "false",
            "fallthrough",
            "goto",
        ],
        "rust" => &[
            "fn", "return", "if", "else", "for", "while", "loop", "in", "let", "mut", "match",
            "impl", "self", "Self", "struct", "enum", "trait", "pub", "use", "mod", "crate",
            "super", "where", "as", "ref", "move", "async", "await", "true", "false", "break",
            "continue", "const", "static", "dyn", "unsafe", "Some", "None", "Ok", "Err",
        ],
        "ruby" => &[
            "def", "end", "return", "if", "elsif", "else", "unless", "while", "until", "for", "in",
            "do", "begin", "rescue", "ensure", "raise", "yield", "self", "nil", "true", "false",
            "and", "or", "not", "then", "case", "when", "class", "module", "super", "lambda",
            "proc", "next", "break", "redo", "retry", "loop",
        ],
        // The JavaScript family, and what has no reader of its own.
        _ => &[
            "function",
            "return",
            "if",
            "else",
            "for",
            "while",
            "do",
            "in",
            "of",
            "new",
            "this",
            "typeof",
            "instanceof",
            "var",
            "let",
            "const",
            "try",
            "catch",
            "finally",
            "throw",
            "await",
            "async",
            "yield",
            "null",
            "undefined",
            "true",
            "false",
            "class",
            "extends",
            "super",
            "switch",
            "case",
            "default",
            "break",
            "continue",
            "delete",
            "void",
            "static",
        ],
    }
}

/// The keywords that make a loop, and those that catch an error.
const LOOPS: &[&str] = &["for", "while", "until", "loop"];
const CATCHES: &[&str] = &["except", "catch", "rescue"];

/// Whether a comment starts with `#` in the family's languages.
fn hash_comments(family: &str) -> bool {
    matches!(family, "python" | "ruby")
}

fn word_start(c: char, family: &str) -> bool {
    c.is_alphabetic()
        || c == '_'
        || (c == '$' && family != "python")
        || (c == '@' && family == "ruby")
}

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// The tokens of `text`, a function written in a language of `family`.
#[allow(clippy::too_many_lines)]
fn lex(text: &str, family: &str) -> Vec<Token> {
    let bytes = text.as_bytes();
    let mut tokens: Vec<Token> = Vec::new();
    let mut line: u32 = 0;
    let mut at = 0usize;
    let hashes = hash_comments(family);
    let backticks = matches!(family, "javascript" | "go");
    let char_at = |at: usize| text[at..].chars().next().unwrap_or('\0');
    // To the end of a string that started before `from` with `quote`
    // (`"`, `'`, `` ` ``, or three of one), counting its lines.
    let to_end = |from: usize, quote: &str, line: &mut u32| -> usize {
        let mut at = from;
        // Go's raw strings say nothing by a backslash.
        let escapes = !(quote == "`" && family == "go");
        while at < bytes.len() {
            if bytes[at] == b'\\' && escapes {
                at += 2;
                continue;
            }
            if bytes[at..].starts_with(quote.as_bytes()) {
                return at + quote.len();
            }
            if bytes[at] == b'\n' {
                *line += 1;
                if quote.len() == 1 && quote != "`" && !matches!(family, "ruby" | "rust") {
                    // A quote left open ends with its line, but in the
                    // languages whose strings go on over lines.
                    return at;
                }
            }
            at += 1;
        }
        bytes.len()
    };
    while at < bytes.len() {
        let c = char_at(at);
        if c == '\n' {
            line += 1;
            at += 1;
            continue;
        }
        if c.is_whitespace() {
            at += c.len_utf8();
            continue;
        }
        let rest = &text[at..];
        if (hashes && c == '#') || (!hashes && rest.starts_with("//")) {
            at += rest.find('\n').unwrap_or(rest.len());
            continue;
        }
        if !hashes && rest.starts_with("/*") {
            let end = rest[2..].find("*/").map_or(rest.len(), |end| end + 4);
            line += u32::try_from(rest[..end].matches('\n').count()).unwrap_or(0);
            at += end;
            continue;
        }
        if family == "ruby" && rest.starts_with("=begin") && (at == 0 || bytes[at - 1] == b'\n') {
            let end = rest.find("\n=end").map_or(rest.len(), |end| end + 5);
            line += u32::try_from(rest[..end].matches('\n').count()).unwrap_or(0);
            at += end;
            continue;
        }
        let start_line = line;
        // Strings.
        let quote = if family == "python" && (rest.starts_with("\"\"\"") || rest.starts_with("'''"))
        {
            Some(&rest[..3])
        } else if c == '"' || (c == '`' && backticks) {
            Some(&rest[..1])
        } else if c == '\'' {
            // In Rust a quote is a lifetime unless it is a character.
            let character = family != "rust" || {
                let after: Vec<char> = rest.chars().skip(1).take(3).collect();
                after.first() == Some(&'\\') || after.get(1) == Some(&'\'')
            };
            character.then_some(&rest[..1])
        } else {
            None
        };
        if let Some(quote) = quote {
            let end = to_end(at + quote.len(), quote, &mut line);
            tokens.push(Token {
                kind: Kind::Text,
                start: at,
                end,
                line: start_line,
            });
            at = end;
            continue;
        }
        if c.is_ascii_digit() {
            let mut end = at;
            while end < bytes.len() {
                let here = bytes[end];
                let number = here.is_ascii_alphanumeric()
                    || here == b'_'
                    || (here == b'.' && bytes.get(end + 1).is_some_and(u8::is_ascii_digit));
                if !number {
                    break;
                }
                end += 1;
            }
            tokens.push(Token {
                kind: Kind::Number,
                start: at,
                end,
                line,
            });
            at = end;
            continue;
        }
        if word_start(c, family) {
            let mut end = at + c.len_utf8();
            while end < bytes.len() {
                let next = char_at(end);
                if !(word_char(next) || (family == "ruby" && next == '@' && end == at + 1)) {
                    break;
                }
                end += next.len_utf8();
            }
            // Ruby's `empty?` and `save!`, but not `a != b`.
            if family == "ruby"
                && matches!(bytes.get(end), Some(b'?' | b'!'))
                && bytes.get(end + 1) != Some(&b'=')
            {
                end += 1;
            }
            // A Python string's prefix (`f"`, `rb'`), and Rust's raw
            // strings (`r"`, `r#"`).
            let word = &text[at..end];
            let next = bytes.get(end).copied();
            if family == "python"
                && word.len() <= 2
                && word.chars().all(|c| "rbfuRBFU".contains(c))
                && matches!(next, Some(b'"' | b'\''))
            {
                let after = &text[end..];
                let quote = if after.starts_with("\"\"\"") || after.starts_with("'''") {
                    &after[..3]
                } else {
                    &after[..1]
                };
                let close = to_end(end + quote.len(), quote, &mut line);
                tokens.push(Token {
                    kind: Kind::Text,
                    start: at,
                    end: close,
                    line: start_line,
                });
                at = close;
                continue;
            }
            if family == "rust" && word == "r" && matches!(next, Some(b'"' | b'#')) {
                let hashes = text[end..].chars().take_while(|c| *c == '#').count();
                let close = format!("\"{}", "#".repeat(hashes));
                let from = end + hashes + 1;
                let close = text
                    .get(from..)
                    .and_then(|after| after.find(&close))
                    .map_or(bytes.len(), |found| from + found + close.len());
                line += u32::try_from(text[at..close].matches('\n').count()).unwrap_or(0);
                tokens.push(Token {
                    kind: Kind::Text,
                    start: at,
                    end: close,
                    line: start_line,
                });
                at = close;
                continue;
            }
            tokens.push(Token {
                kind: Kind::Word,
                start: at,
                end,
                line,
            });
            at = end;
            continue;
        }
        let length = OPERATORS
            .iter()
            .find(|operator| rest.starts_with(**operator))
            .map_or(c.len_utf8(), |operator| operator.len());
        tokens.push(Token {
            kind: Kind::Mark,
            start: at,
            end: at + length,
            line,
        });
        at += length;
    }
    tokens
}

/// `name` in lower-case words joined by `_`: `maxRetries`,
/// `max_retries` and `MaxRetries` are all `max_retries`.
#[must_use]
pub fn words(name: &str) -> String {
    let mut out = String::new();
    let mut previous: Option<char> = None;
    for c in name.trim_start_matches(['@', '$', '_', '*', '&']).chars() {
        if c == '_' || c == '-' {
            if !out.ends_with('_') && !out.is_empty() {
                out.push('_');
            }
            previous = Some(c);
            continue;
        }
        if c.is_uppercase()
            && previous.is_some_and(|before| before.is_lowercase() || before.is_ascii_digit())
            && !out.ends_with('_')
        {
            out.push('_');
        }
        out.extend(c.to_lowercase());
        previous = Some(c);
    }
    out.trim_end_matches('_').to_string()
}

/// A function's shape: what it takes, and what it hands back.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Shape {
    /// Its parameters' names, each in lower-case words joined by `_`,
    /// without a receiver.
    pub parameters: Vec<String>,
    /// Whether it hands a value back.
    pub returns: bool,
    /// Whether it is `async`.
    #[serde(rename = "async")]
    pub is_async: bool,
}

/// A call of a function, as a fingerprint has it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Callee {
    /// The name the call ends in, in lower case: `get` of
    /// `requests.get`.
    pub name: String,
    /// The package what it starts with is imported from, where the
    /// file imports it: `requests`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
}

/// What a function looks like.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fingerprint {
    /// The file, from the folder.
    pub file: String,
    /// The function, with what it is written in (`Client.get`).
    pub function: String,
    /// The place, as `functions` and `sanctioned` write it.
    pub place: String,
    /// Where its name is.
    pub at: Place,
    /// The effects it surely reaches.
    pub effects_sure: Vec<String>,
    /// The effects it reaches, not surely.
    pub effects_unsure: Vec<String>,
    /// What it takes and hands back.
    pub shape: Shape,
    /// The functions of the folder its calls are surely worked out to
    /// be to, by place.
    pub resolved: Vec<String>,
    /// Its calls, by the name each ends in.
    pub calls: Vec<Callee>,
    /// How many tokens its normalised body is.
    pub tokens: usize,
    /// Whether it loops, and whether it catches an error.
    pub loops: bool,
    /// Whether it catches an error.
    pub catches: bool,
    /// The short, versioned number of its normalised body and shape:
    /// the same where neither changed, whatever its names are called
    /// ([`RECIPE`]).
    pub id: String,
    /// Its normalised body, to show: the first tokens of it.
    #[serde(skip)]
    pub body: Vec<String>,
    /// The hashes of its k-grams, sorted, each once.
    #[serde(skip)]
    pub grams: Vec<u32>,
    /// The place it is among the summaries.
    #[serde(skip)]
    pub scope: Scope,
}

/// A function's text read as a fingerprint reads it.
pub(crate) struct Normalised {
    /// The tokens, normalised.
    pub tokens: Vec<String>,
    pub shape: Shape,
    pub loops: bool,
    pub catches: bool,
}

/// The parameters of a function whose tokens are `tokens`: the names
/// in the first list in brackets, or Ruby's list without, or the one
/// name before a JavaScript `=>`.
fn parameters(tokens: &[Token], text: &str, family: &str) -> Vec<String> {
    let at = |index: usize| &text[tokens[index].start..tokens[index].end];
    let mut open = None;
    let mut index = 0;
    // Go's receiver comes first, in brackets of its own.
    if family == "go" && tokens.len() > 1 && at(0) == "func" && at(1) == "(" {
        index = skip_brackets(tokens, text, 1);
    }
    while index < tokens.len() {
        let here = at(index);
        if here == "(" {
            open = Some(index);
            break;
        }
        // What a generic is handed (`<P: AsRef<Path>>`, `<T extends
        // X>`), before the parameters: passed over whole.
        if here == "<" && index > 0 {
            let mut depth = 0i32;
            while index < tokens.len() {
                match at(index) {
                    "<" => depth += 1,
                    ">" => depth -= 1,
                    ">>" => depth -= 2,
                    _ => {}
                }
                index += 1;
                if depth <= 0 {
                    break;
                }
            }
            continue;
        }
        if here == "=>" {
            // `x => x + 1`
            return index
                .checked_sub(1)
                .filter(|before| tokens[*before].kind == Kind::Word)
                .map(|before| vec![at(before).to_string()])
                .unwrap_or_default();
        }
        if matches!(here, "{" | ":" | "=")
            || (family == "ruby" && index > 1 && tokens[index].line > tokens[0].line)
        {
            break;
        }
        index += 1;
    }
    let (from, to) = match open {
        Some(open) => (
            open + 1,
            skip_brackets(tokens, text, open).saturating_sub(1),
        ),
        None if family == "ruby" => {
            // `def name a, b` to the end of its line.
            let line = tokens[0].line;
            // After `def`, `self.` and the name.
            let mut from = 1;
            if from + 1 < tokens.len() && at(from) == "self" && at(from + 1) == "." {
                from += 2;
            }
            let from = from + 1;
            let to = tokens
                .iter()
                .position(|token| token.line > line)
                .unwrap_or(tokens.len());
            (from.min(to), to)
        }
        None => return Vec::new(),
    };
    let mut names = Vec::new();
    let mut depth = 0i32;
    let mut taken = false;
    for token in tokens.get(from..to).unwrap_or_default() {
        let here = &text[token.start..token.end];
        match here {
            "(" | "[" | "{" | "<" => depth += 1,
            ")" | "]" | "}" | ">" => depth -= 1,
            "," if depth == 0 => {
                taken = false;
                continue;
            }
            ":" | "=" if depth == 0 => taken = true,
            _ => {}
        }
        if taken || depth != 0 || token.kind != Kind::Word {
            continue;
        }
        if MODIFIERS.contains(&here) {
            continue;
        }
        taken = true;
        if !RECEIVERS.contains(&here) {
            names.push(here.to_string());
        }
    }
    names
}

/// The index after the bracket that closes the one at `open`.
fn skip_brackets(tokens: &[Token], text: &str, open: usize) -> usize {
    let mut depth = 0i32;
    for (index, token) in tokens.iter().enumerate().skip(open) {
        match &text[token.start..token.end] {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth -= 1;
                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
    }
    tokens.len()
}

/// Reads `text`, a function of a language of `family` called `name`, as
/// a fingerprint reads it (see the top of this file).
#[allow(clippy::too_many_lines)]
pub(crate) fn normalised(
    text: &str,
    family: &str,
    name: &str,
    modules: &HashSet<&str>,
) -> Normalised {
    let tokens = lex(text, family);
    let keywords: HashSet<&str> = keywords(family).iter().copied().collect();
    let at = |index: usize| &text[tokens[index].start..tokens[index].end];
    let member = |index: usize| index > 0 && matches!(at(index - 1), "." | "?." | "::" | "&.");
    let parameters = parameters(&tokens, text, family);
    // The names it is handed or puts a value in.
    let mut locals: HashSet<&str> = parameters.iter().map(String::as_str).collect();
    let mut depth = 0i32;
    let mut list_from: Option<usize> = None;
    for index in 0..tokens.len() {
        let here = at(index);
        match here {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            _ => {}
        }
        let word = tokens[index].kind == Kind::Word;
        let next = (index + 1 < tokens.len()).then(|| at(index + 1));
        // `x = `, and `a, b = ` (not a keyword argument, `f(x=1)`).
        if word && !member(index) && next.is_some_and(|next| ASSIGNS.contains(&next)) {
            let keyword_argument = family == "python" && depth > 0 && next == Some("=");
            if !keyword_argument && !keywords.contains(&here) {
                locals.insert(here);
                let mut back = index;
                while back >= 2 && at(back - 1) == "," && tokens[back - 2].kind == Kind::Word {
                    back -= 2;
                    if !member(back) {
                        locals.insert(at(back));
                    }
                }
            }
        }
        // `let x`, `const x`, `var x`, `let mut x`, Python's `as x`.
        if word
            && index > 0
            && (matches!(at(index - 1), "let" | "const" | "var" | "mut")
                || (family == "python" && at(index - 1) == "as"))
            && !keywords.contains(&here)
        {
            locals.insert(here);
        }
        // `for a, b in`, `for (const x of`, `lambda x, y:`, `catch (e)`.
        if matches!(here, "for" | "lambda" | "catch") {
            list_from = Some(index);
        }
        if let Some(from) = list_from {
            if matches!(here, "in" | "of" | ":" | "=" | ";" | "{" | ")") && index > from + 1
                || index > from + 12
            {
                list_from = None;
            } else if word && !keywords.contains(&here) && !member(index) && index > from {
                locals.insert(here);
            }
        }
        // `x =>`, and `(a, b) =>`.
        if here == "=>" && index > 0 {
            if tokens[index - 1].kind == Kind::Word {
                locals.insert(at(index - 1));
            } else if at(index - 1) == ")" {
                let mut back = index - 1;
                while back > 0 && at(back) != "(" {
                    back -= 1;
                    if tokens[back].kind == Kind::Word && !keywords.contains(&at(back)) {
                        locals.insert(at(back));
                    }
                }
            }
        }
        // A block's or a closure's `|a, b|`.
        if here == "|"
            && matches!(family, "ruby" | "rust")
            && index > 0
            && matches!(at(index - 1), "do" | "{" | "(" | "," | "=" | "move")
        {
            let mut ahead = index + 1;
            while ahead < tokens.len() && at(ahead) != "|" {
                if tokens[ahead].kind == Kind::Word && !keywords.contains(&at(ahead)) {
                    locals.insert(at(ahead));
                }
                ahead += 1;
            }
        }
    }
    // The tokens, normalised.
    let mut numbered: HashMap<&str, usize> = HashMap::new();
    let mut out: Vec<String> = Vec::with_capacity(tokens.len());
    let mut loops = false;
    let mut catches = false;
    // A Python docstring: a string alone on the lines after the
    // header, before anything else.
    let docstring = (family == "python")
        .then(|| {
            let colon = (0..tokens.len()).find(|index| {
                at(*index) == ":"
                    && tokens
                        .get(index + 1)
                        .is_some_and(|next| next.line > tokens[*index].line)
            })?;
            let string = colon + 1;
            (tokens[string].kind == Kind::Text
                && tokens
                    .get(string + 1)
                    .is_none_or(|next| next.line > tokens[string].line))
            .then_some(string)
        })
        .flatten();
    for index in 0..tokens.len() {
        if Some(index) == docstring {
            continue;
        }
        let here = at(index);
        let said = match tokens[index].kind {
            Kind::Text => "S".to_string(),
            Kind::Number => "N".to_string(),
            Kind::Mark => here.to_string(),
            Kind::Word => {
                if keywords.contains(&here) {
                    loops |= LOOPS.contains(&here);
                    catches |= CATCHES.contains(&here);
                    here.to_string()
                } else if member(index) {
                    here.to_string()
                } else if here == name && !name.is_empty() {
                    "F".to_string()
                } else if modules.contains(here)
                    && !locals.contains(here)
                    && tokens
                        .get(index + 1)
                        .is_some_and(|next| matches!(&text[next.start..next.end], "." | "::"))
                {
                    "M".to_string()
                } else if locals.contains(here) {
                    let next = numbered.len() + 1;
                    format!("${}", numbered.entry(here).or_insert(next))
                } else {
                    here.to_string()
                }
            }
        };
        out.push(said);
    }
    // Ruby's `loop do` and `n.times do` loop too.
    if family == "ruby" {
        loops |= out
            .iter()
            .any(|token| matches!(token.as_str(), "times" | "each" | "loop"));
    }
    let is_async = tokens
        .iter()
        .take(4)
        .any(|token| &text[token.start..token.end] == "async");
    let returns = returns(&tokens, text, family);
    Normalised {
        tokens: out,
        shape: Shape {
            parameters: parameters.iter().map(|name| words(name)).collect(),
            returns,
            is_async,
        },
        loops,
        catches,
    }
}

/// Whether a function whose tokens are `tokens` hands a value back: it
/// says `return` and something after it on the line; a JavaScript
/// arrow function's body is no block; Rust says `->`, and Go writes
/// what it hands back before its body. Every Ruby method hands back
/// its last value, and is said to.
fn returns(tokens: &[Token], text: &str, family: &str) -> bool {
    let at = |index: usize| &text[tokens[index].start..tokens[index].end];
    if family == "ruby" {
        return true;
    }
    let body = (0..tokens.len()).find(|index| at(*index) == "{");
    match family {
        "rust" => {
            if (0..body.unwrap_or(0)).any(|index| at(index) == "->") {
                return true;
            }
        }
        "go" => {
            // After the brackets of what it takes, before its body.
            let mut index = 0;
            if tokens.len() > 1 && at(0) == "func" && at(1) == "(" {
                index = skip_brackets(tokens, text, 1);
            }
            if let Some(open) = (index..tokens.len()).find(|index| at(*index) == "(") {
                let after = skip_brackets(tokens, text, open);
                if body.is_some_and(|body| body > after) {
                    return true;
                }
            }
        }
        "python" => {}
        _ => {
            // An arrow whose body is no block.
            if let Some(arrow) = (0..tokens.len()).find(|index| at(*index) == "=>")
                && body.is_none_or(|body| body > arrow)
                && tokens.get(arrow + 1).is_some_and(|_| at(arrow + 1) != "{")
            {
                return true;
            }
        }
    }
    (0..tokens.len()).any(|index| {
        at(index) == "return"
            && tokens.get(index + 1).is_some_and(|next| {
                next.line == tokens[index].line
                    && !matches!(
                        &text[next.start..next.end],
                        ";" | "}" | ")" | "None" | "nil" | "if" | "unless"
                    )
            })
    })
}

/// A token's number in a window (FNV-1a of its text): a name the
/// function is handed (`$n`) is numbered again by its first use in the
/// window, and is a fixed number for each.
fn token_hash(token: &str, renumbered: Option<usize>) -> u64 {
    match renumbered {
        Some(number) => mix(0x2400_0000 + number as u64),
        None => crate::review::fnv(token),
    }
}

/// Mixes `value` well: the finish of SplitMix64.
pub(crate) fn mix(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

/// The hashes of the k-grams of `tokens`, sorted, each once: each
/// window of [`K`] tokens in a row, with the names a function is handed
/// numbered again from 1 inside it. A body shorter than [`K`] is one
/// window.
#[must_use]
pub fn grams(tokens: &[String]) -> Vec<u32> {
    let mut plain: HashMap<&str, u64> = HashMap::new();
    let mut found: Vec<u32> = Vec::with_capacity(tokens.len());
    let windows = tokens.len().saturating_sub(K) + 1;
    for start in 0..windows.min(tokens.len().max(1)) {
        let window = &tokens[start..(start + K).min(tokens.len())];
        let mut seen: Vec<&str> = Vec::new();
        let mut hash: u64 = 0x6b67_7261_6d73_0001;
        for token in window {
            let renumbered = token.starts_with('$').then(|| {
                seen.iter()
                    .position(|had| *had == token)
                    .unwrap_or_else(|| {
                        seen.push(token);
                        seen.len() - 1
                    })
                    + 1
            });
            let value = match renumbered {
                Some(number) => token_hash(token, Some(number)),
                None => *plain
                    .entry(token.as_str())
                    .or_insert_with(|| token_hash(token, None)),
            };
            hash = mix(hash.rotate_left(17) ^ value);
        }
        if !window.is_empty() {
            found.push((hash >> 32) as u32);
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

/// The fingerprint of `scope`, a function of `files`, whose summaries
/// are `all`, with `calls_from` the calls worked out from each place
/// (the callee's place and which of the file's calls it is). None for
/// the top of a file.
pub(crate) fn fingerprint_with(
    files: &[File],
    all: &Summaries,
    scope: Scope,
    known: &Worked,
) -> Option<Fingerprint> {
    let index = scope.function?;
    let file = files.get(scope.file)?;
    let function: &Function = file.facts.functions.get(index)?;
    let text = file.facts.text.get(function.bytes.clone())?;
    let modules: HashSet<&str> = file
        .facts
        .imports
        .iter()
        .filter(|import| import.name.is_none())
        .map(|import| import.local.as_str())
        .collect();
    let read = normalised(text, &file.family, &function.name, &modules);
    let dotted = known.dotted(files, scope);
    // Effects.
    let (mut effects_sure, mut effects_unsure) = (Vec::new(), Vec::new());
    for reach in all.reached(scope) {
        if reach.sure {
            effects_sure.push(reach.effect);
        } else {
            effects_unsure.push(reach.effect);
        }
    }
    effects_sure.sort();
    effects_unsure.sort();
    // Callees.
    let targets: BTreeSet<Scope> = known
        .from
        .get(&scope)
        .into_iter()
        .flatten()
        .filter(|(_, to)| *to != scope)
        .map(|(_, to)| *to)
        .collect();
    let resolved: BTreeSet<String> = targets
        .into_iter()
        .map(|to| match to.function {
            None => files[to.file].path.clone(),
            Some(_) => format!("{}::{}", files[to.file].path, known.dotted(files, to)),
        })
        .collect();
    let mut calls: BTreeSet<Callee> = BTreeSet::new();
    let calls_of = &file.facts.calls;
    let first = calls_of.partition_point(|call| call.bytes.start < function.bytes.start);
    for call in calls_of[first..]
        .iter()
        .take_while(|call| call.bytes.start < function.bytes.end)
    {
        if call.bytes.end > function.bytes.end {
            continue;
        }
        let Some(name) = last_name(&call.callee) else {
            continue;
        };
        let head = call
            .callee
            .split(['.', ':', '('])
            .next()
            .unwrap_or("")
            .trim();
        let package = file
            .facts
            .imports
            .iter()
            .find(|import| import.local == head || import.local.split('.').next() == Some(head))
            .map(|import| package(import.module.trim_start_matches('.')).to_string())
            .filter(|package| !package.is_empty());
        calls.insert(Callee {
            name: name.to_lowercase(),
            package,
        });
    }
    let grams = grams(&read.tokens);
    let id = {
        let said = format!(
            "{}\0{}\0{}\0{}",
            read.tokens.join(" "),
            read.shape.parameters.len(),
            read.shape.returns,
            read.shape.is_async
        );
        format!("{RECIPE}-{:012x}", stable(&said).0 >> 16)
    };
    Some(Fingerprint {
        file: file.path.clone(),
        place: format!("{}::{dotted}", file.path),
        function: dotted.to_string(),
        at: function.at,
        effects_sure,
        effects_unsure,
        shape: read.shape,
        resolved: resolved.into_iter().collect(),
        calls: calls.into_iter().collect(),
        tokens: read.tokens.len(),
        loops: read.loops,
        catches: read.catches,
        id,
        body: read.tokens,
        grams,
        scope,
    })
}

/// What is worked out once for the fingerprints of a folder: the
/// calls worked out from each place (which of its file's calls, and the
/// place each is to), and each function's name with what it is written
/// in, as it is asked for.
pub(crate) struct Worked {
    pub(crate) from: HashMap<Scope, Vec<(usize, Scope)>>,
    names: std::cell::RefCell<HashMap<Scope, std::rc::Rc<str>>>,
}

impl Worked {
    pub(crate) fn of(all: &Summaries) -> Self {
        let mut from: HashMap<Scope, Vec<(usize, Scope)>> = HashMap::new();
        // Only the sure ones: a call matched by a name alone says
        // little of what the function does.
        for (scope, call, to, sure) in all.calls_worked_out() {
            if sure {
                from.entry(scope).or_default().push((call, to));
            }
        }
        Self {
            from,
            names: std::cell::RefCell::default(),
        }
    }

    /// The name of the function `scope` is, with what it is written in
    /// (`Client.get`). Empty for the top of a file.
    pub(crate) fn dotted(&self, files: &[File], scope: Scope) -> std::rc::Rc<str> {
        let Some(index) = scope.function else {
            return std::rc::Rc::from("");
        };
        std::rc::Rc::clone(self.names.borrow_mut().entry(scope).or_insert_with(|| {
            let file = &files[scope.file];
            let function = &file.facts.functions[index];
            let mut dotted = written_in(&file.facts.text, function);
            dotted.push(function.name.clone());
            dotted.join(".").into()
        }))
    }
}

/// The fingerprint of `scope`, a function of `files` whose summaries
/// are `all`. None for the top of a file, or a function that is not
/// there.
#[must_use]
pub fn fingerprint(files: &[File], all: &Summaries, scope: Scope) -> Option<Fingerprint> {
    fingerprint_with(files, all, scope, &Worked::of(all))
}

/// The fingerprints of every function of `files` with a name, but for
/// what `left` leaves out, in the order of the summaries' places.
#[must_use]
pub fn fingerprints(files: &[File], all: &Summaries, left: &Left) -> Vec<Fingerprint> {
    let from = Worked::of(all);
    all.scopes()
        .filter(|scope| scope.function.is_some() && !left.out(&files[scope.file].path))
        .filter_map(|scope| fingerprint_with(files, all, scope, &from))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_lower_case_words() {
        assert_eq!(words("maxRetries"), "max_retries");
        assert_eq!(words("max_retries"), "max_retries");
        assert_eq!(words("MaxRetries"), "max_retries");
        assert_eq!(words("_private"), "private");
        assert_eq!(words("@count"), "count");
        assert_eq!(words("url2Path"), "url2_path");
    }

    #[test]
    fn a_body_is_normalised() {
        let read = normalised(
            "def add(a, b):\n    # the sum\n    total = a + b * 2  # x\n    return total\n",
            "python",
            "add",
            &HashSet::new(),
        );
        assert_eq!(
            read.tokens.join(" "),
            "def F ( $1 , $2 ) : $3 = $1 + $2 * N return $3"
        );
        assert_eq!(read.shape.parameters, ["a", "b"]);
        assert!(read.shape.returns);
        let js = normalised(
            "async function get(url, maxTries = 3) {\n  // a comment\n  const reply = await \
             axios.get(url, { timeout: 10 });\n  return reply.data;\n}",
            "javascript",
            "get",
            &HashSet::new(),
        );
        assert_eq!(
            js.tokens.join(" "),
            "async function F ( $1 , $2 = N ) { const $3 = await axios . get ( $1 , { timeout : \
             N } ) ; return $3 . data ; }"
        );
        assert_eq!(js.shape.parameters, ["url", "max_tries"]);
        assert!(js.shape.is_async && js.shape.returns);
    }

    #[test]
    fn the_shape_of_each_language_is_read() {
        let go = normalised(
            "func (c *Client) Fetch(url string, tries int) (string, error) {\n\treturn \"\", nil\n}",
            "go",
            "Fetch",
            &HashSet::new(),
        );
        assert_eq!(go.shape.parameters, ["url", "tries"]);
        assert!(go.shape.returns);
        let rust = normalised(
            "fn fetch(&self, url: &str, mut tries: u32) -> String { String::new() }",
            "rust",
            "fetch",
            &HashSet::new(),
        );
        assert_eq!(rust.shape.parameters, ["url", "tries"]);
        assert!(rust.shape.returns);
        let ruby = normalised(
            "def fetch url, tries = 3\n  get(url)\nend",
            "ruby",
            "fetch",
            &HashSet::new(),
        );
        assert_eq!(ruby.shape.parameters, ["url", "tries"]);
        let python = normalised(
            "def save(self, *rows, **options):\n    store(rows)\n",
            "python",
            "save",
            &HashSet::new(),
        );
        assert_eq!(python.shape.parameters, ["rows", "options"]);
        assert!(!python.shape.returns);
        // What a generic is handed is no parameter, and its bound no
        // end of the name.
        let generic = normalised(
            "pub fn resolve_binary<P: AsRef<Path>>(prog: P) -> io::Result<PathBuf> { todo!() }",
            "rust",
            "resolve_binary",
            &HashSet::new(),
        );
        assert_eq!(generic.shape.parameters, ["prog"]);
        let typed = normalised(
            "function first<T extends Map<string, number>>(items: T[], key: string): T {\n  return items[0];\n}",
            "javascript",
            "first",
            &HashSet::new(),
        );
        assert_eq!(typed.shape.parameters, ["items", "key"]);
        let arrow = normalised("x => x + 1", "javascript", "", &HashSet::new());
        assert_eq!(arrow.shape.parameters, ["x"]);
        assert!(arrow.shape.returns);
    }

    #[test]
    fn a_window_numbers_its_names_again() {
        // The same body with one more local first: every window after
        // the first few is the same.
        let one = normalised(
            "def f(a):\n    x = a\n    y = x + 1\n    return y\n",
            "python",
            "f",
            &HashSet::new(),
        );
        let two = normalised(
            "def f(a):\n    z = 0\n    x = a\n    y = x + 1\n    return y\n",
            "python",
            "f",
            &HashSet::new(),
        );
        let (a, b) = (grams(&one.tokens), grams(&two.tokens));
        let shared = a.iter().filter(|gram| b.contains(gram)).count();
        assert!(shared * 2 >= a.len(), "{shared} of {}", a.len());
    }
}
