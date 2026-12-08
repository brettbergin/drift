//! TOML as drift's own settings files use it: the Linux twin of the Mac's
//! `TOML.swift`. Tables, dotted keys, strings, numbers, booleans and
//! arrays. Every value is kept under its whole path, joined with dots, so
//! `[pane]` followed by `split_right = "cmd+d"` and the single line
//! `pane.split_right = "cmd+d"` are the same entry.
//!
//! This is not all of TOML. Multi-line strings, inline tables, arrays of
//! tables and dates are not read. What is not read, and what is wrong, is
//! in `diagnostics` with its line, and the rest of the file still applies:
//! a mistake on one line does not cost the others (docs/config.md). That
//! is why this is not the `toml` crate, which gives up on a whole file.

/// A value in a TOML file, of the kinds drift reads.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Text.
    String(String),
    /// A whole number.
    Integer(i64),
    /// A number with a point.
    Float(f64),
    /// `true` or `false`.
    Boolean(bool),
    /// `[a, b, c]`.
    Array(Vec<Value>),
}

/// One value of a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The table's name and the key, joined with dots.
    pub path: String,
    /// What it is set to.
    pub value: Value,
    /// The line the key is on, counted from 1.
    pub line: usize,
}

/// Something wrong with a file, on a line counted from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The line.
    pub line: usize,
    /// What is wrong, in words.
    pub message: String,
}

impl Diagnostic {
    /// A diagnostic on `line`.
    #[must_use]
    pub fn new(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }
}

/// A file, read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    /// In the order they are written.
    pub entries: Vec<Entry>,
    /// In the order of their lines.
    pub diagnostics: Vec<Diagnostic>,
}

impl Document {
    /// Reads `text`.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        let lines: Vec<&str> = text
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .collect();
        let mut parser = Parser {
            document: Self::default(),
            lines: &lines,
            index: 0,
            table: Vec::new(),
            skipping_table: false,
        };
        parser.run();
        parser.document
    }

    /// The value at `path`, if the file sets it.
    #[must_use]
    pub fn get(&self, path: &str) -> Option<&Value> {
        self.entries
            .iter()
            .find(|entry| entry.path == path)
            .map(|entry| &entry.value)
    }
}

impl Value {
    /// The value as a TOML file writes it, on one line: `Document` reads
    /// it back as the same value.
    #[must_use]
    pub fn written(&self) -> String {
        match self {
            Self::String(text) => {
                let mut out = String::from("\"");
                for character in text.chars() {
                    match character {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        '\t' => out.push_str("\\t"),
                        '\r' => out.push_str("\\r"),
                        c if (c as u32) < 0x20 || c as u32 == 0x7F => {
                            out.push_str(&format!("\\u{:04X}", c as u32));
                        }
                        c => out.push(c),
                    }
                }
                out.push('"');
                out
            }
            Self::Integer(number) => number.to_string(),
            Self::Float(number) => {
                if number.is_nan() {
                    "nan".to_owned()
                } else if number.is_infinite() {
                    if *number < 0.0 { "-inf" } else { "inf" }.to_owned()
                } else {
                    let text = number.to_string();
                    if text.contains('.') || text.contains('e') {
                        text
                    } else {
                        text + ".0"
                    }
                }
            }
            Self::Boolean(flag) => flag.to_string(),
            Self::Array(values) => format!(
                "[{}]",
                values
                    .iter()
                    .map(Self::written)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }

    /// What `text` is as a value written in a TOML file (`true`, `12`,
    /// `"words"`, `["a", "b"]`), or `None` if it is not one.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        if text.contains('\n') {
            return None;
        }
        let file = Document::parse(&format!("value = {text}"));
        if !file.diagnostics.is_empty() {
            return None;
        }
        file.get("value").cloned()
    }

    /// A number, whole or not.
    #[must_use]
    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Integer(number) => Some(*number as f64),
            Self::Float(number) if number.is_finite() => Some(*number),
            _ => None,
        }
    }
}

/// Why a value could not be read, and the last line it took up when that
/// is not the line it started on.
struct Problem {
    message: String,
    resume_at: Option<usize>,
}

impl Problem {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            resume_at: None,
        }
    }
}

struct Parser<'a> {
    document: Document,
    lines: &'a [&'a str],
    index: usize,
    /// The table the keys that follow belong to.
    table: Vec<String>,
    /// After an array of tables, which is not read: keys are dropped until
    /// the next table, since they belong to nothing drift keeps.
    skipping_table: bool,
}

impl<'a> Parser<'a> {
    fn report(&mut self, message: impl Into<String>, line: Option<usize>) {
        self.document
            .diagnostics
            .push(Diagnostic::new(line.unwrap_or(self.index + 1), message));
    }

    fn run(&mut self) {
        while self.index < self.lines.len() {
            let mut scanner = Scanner::new(self.lines[self.index]);
            scanner.skip_space();
            match scanner.peek() {
                None | Some('#') => self.index += 1,
                Some('[') => {
                    self.header(&mut scanner);
                    self.index += 1;
                }
                Some(_) => self.key_value(&mut scanner),
            }
        }
    }

    fn header(&mut self, scanner: &mut Scanner<'a>) {
        scanner.advance();
        if scanner.peek() == Some('[') {
            self.report(
                "an array of tables ([[...]]) is not something drift reads",
                None,
            );
            self.skipping_table = true;
            return;
        }
        match scanner.key_path() {
            Some(path) if scanner.take(']') && scanner.only_comment_left() => {
                self.table = path;
                self.skipping_table = false;
            }
            _ => {
                self.report(
                    "this is not a table name: write [name] or [first.second]",
                    None,
                );
                self.skipping_table = true;
            }
        }
    }

    fn key_value(&mut self, scanner: &mut Scanner<'a>) {
        let line = self.index + 1;
        let Some(key) = scanner.key_path() else {
            self.report("this is not a key: write key = value", None);
            self.index += 1;
            return;
        };
        if !scanner.take('=') {
            self.report("a key needs = and a value after it", None);
            self.index += 1;
            return;
        }
        scanner.skip_space();
        let value = match self.value(scanner) {
            Ok(value) if scanner.only_comment_left() => value,
            Ok(_) => {
                self.report("there is something after the value", Some(line));
                self.index += 1;
                return;
            }
            Err(problem) => {
                self.report(problem.message, Some(line));
                self.index = self.index.max(problem.resume_at.unwrap_or(self.index)) + 1;
                return;
            }
        };
        self.index += 1;
        if self.skipping_table {
            return;
        }
        let mut parts = self.table.clone();
        parts.extend(key);
        let path = parts.join(".");
        if self.document.entries.iter().any(|entry| entry.path == path) {
            self.report(
                format!("{path} is already set above; the first value is kept"),
                Some(line),
            );
        } else {
            self.document.entries.push(Entry { path, value, line });
        }
    }

    fn value(&mut self, scanner: &mut Scanner<'a>) -> Result<Value, Problem> {
        let Some(first) = scanner.peek() else {
            return Err(Problem::new("there is no value after the ="));
        };
        match first {
            '"' | '\'' => {
                if scanner.rest.starts_with("\"\"\"") || scanner.rest.starts_with("'''") {
                    let delimiter = &scanner.rest[..3];
                    let end = if scanner.rest[3..].contains(delimiter) {
                        self.index
                    } else {
                        (self.index + 1..self.lines.len())
                            .find(|&at| self.lines[at].contains(delimiter))
                            .unwrap_or(self.lines.len() - 1)
                    };
                    return Err(Problem {
                        message: "a multi-line string is not something drift reads".to_owned(),
                        resume_at: Some(end),
                    });
                }
                scanner.string().map(Value::String)
            }
            '[' => self.array(scanner),
            '{' => Err(Problem::new(
                "an inline table ({ ... }) is not something drift reads",
            )),
            _ => scanner.scalar(),
        }
    }

    /// `[a, b, c]`, which may go on over several lines.
    fn array(&mut self, scanner: &mut Scanner<'a>) -> Result<Value, Problem> {
        scanner.advance();
        let mut values = Vec::new();
        let mut expecting_value = true;
        loop {
            scanner.skip_space();
            if scanner.at_end() || scanner.peek() == Some('#') {
                if self.index + 1 >= self.lines.len() {
                    return Err(Problem {
                        message: "this array is never closed with ]".to_owned(),
                        resume_at: Some(self.lines.len() - 1),
                    });
                }
                self.index += 1;
                *scanner = Scanner::new(self.lines[self.index]);
                continue;
            }
            if scanner.take(']') {
                return Ok(Value::Array(values));
            }
            if scanner.take(',') {
                if expecting_value {
                    return Err(Problem::new("there is a comma with no value before it"));
                }
                expecting_value = true;
                continue;
            }
            if !expecting_value {
                return Err(Problem::new("values in an array are separated by commas"));
            }
            values.push(self.value(scanner)?);
            expecting_value = false;
        }
    }
}

/// Reads one line from the left.
struct Scanner<'a> {
    rest: &'a str,
}

impl<'a> Scanner<'a> {
    fn new(line: &'a str) -> Self {
        Self { rest: line }
    }

    fn at_end(&self) -> bool {
        self.rest.is_empty()
    }

    fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }

    fn advance(&mut self) {
        if let Some(first) = self.peek() {
            self.rest = &self.rest[first.len_utf8()..];
        }
    }

    fn skip_space(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\t']);
    }

    /// Takes `character`, after any space, if it is next.
    fn take(&mut self, character: char) -> bool {
        self.skip_space();
        if self.peek() == Some(character) {
            self.advance();
            true
        } else {
            false
        }
    }

    /// Whether nothing but space and a comment is left.
    fn only_comment_left(&mut self) -> bool {
        self.skip_space();
        self.at_end() || self.peek() == Some('#')
    }

    /// `first.second."third part"`: the parts of a key or a table name.
    fn key_path(&mut self) -> Option<Vec<String>> {
        let mut parts = Vec::new();
        loop {
            self.skip_space();
            let first = self.peek()?;
            if first == '"' || first == '\'' {
                parts.push(self.string().ok()?);
            } else {
                let length = self
                    .rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                    .unwrap_or(self.rest.len());
                if length == 0 {
                    return None;
                }
                parts.push(self.rest[..length].to_owned());
                self.rest = &self.rest[length..];
            }
            self.skip_space();
            if self.peek() != Some('.') {
                return Some(parts);
            }
            self.advance();
        }
    }

    /// A string in double quotes, with escapes, or in single quotes,
    /// without.
    fn string(&mut self) -> Result<String, Problem> {
        let Some(quote) = self.peek() else {
            return Err(Problem::new("there is no value"));
        };
        self.advance();
        let mut text = String::new();
        while let Some(character) = self.peek() {
            self.advance();
            if character == quote {
                return Ok(text);
            }
            if character != '\\' || quote != '"' {
                text.push(character);
                continue;
            }
            let Some(escape) = self.peek() else { break };
            self.advance();
            match escape {
                '"' => text.push('"'),
                '\\' => text.push('\\'),
                'n' => text.push('\n'),
                't' => text.push('\t'),
                'r' => text.push('\r'),
                'b' => text.push('\u{8}'),
                'f' => text.push('\u{C}'),
                'u' | 'U' => {
                    let count = if escape == 'u' { 4 } else { 8 };
                    let scalar = self
                        .rest
                        .get(..count)
                        .filter(|digits| digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
                        .and_then(|digits| u32::from_str_radix(digits, 16).ok())
                        .and_then(char::from_u32);
                    let Some(scalar) = scalar else {
                        return Err(Problem::new(format!(
                            "\\{escape} needs {count} hexadecimal digits that name a character"
                        )));
                    };
                    self.rest = &self.rest[count..];
                    text.push(scalar);
                }
                other => {
                    return Err(Problem::new(format!(
                        "\\{other} is not an escape; write \\\\ for a backslash"
                    )));
                }
            }
        }
        Err(Problem::new(format!(
            "this string is never closed with {quote}"
        )))
    }

    /// A number or a boolean: everything up to a space, a comma, a
    /// bracket, or a comment.
    fn scalar(&mut self) -> Result<Value, Problem> {
        let length = self
            .rest
            .find([' ', '\t', ',', ']', '#'])
            .unwrap_or(self.rest.len());
        let word = &self.rest[..length];
        self.rest = &self.rest[length..];
        match word {
            "true" => return Ok(Value::Boolean(true)),
            "false" => return Ok(Value::Boolean(false)),
            "inf" | "+inf" => return Ok(Value::Float(f64::INFINITY)),
            "-inf" => return Ok(Value::Float(f64::NEG_INFINITY)),
            "nan" | "+nan" | "-nan" => return Ok(Value::Float(f64::NAN)),
            _ => {}
        }
        let digits = word.replace('_', "");
        let negative = digits.starts_with('-');
        let unsigned = digits.strip_prefix(['+', '-']).unwrap_or(&digits);
        for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
            if let Some(rest) = unsigned.strip_prefix(prefix) {
                return match i64::from_str_radix(rest, radix) {
                    Ok(value) if !negative && !digits.starts_with('+') && !rest.is_empty() => {
                        Ok(Value::Integer(value))
                    }
                    _ => Err(Problem::new(format!("{word} is not a number"))),
                };
            }
        }
        if !unsigned.starts_with(|c: char| c.is_ascii_digit()) {
            return Err(Problem::new(format!(
                "{word} is not a value: strings go in quotes"
            )));
        }
        if unsigned.bytes().all(|byte| byte.is_ascii_digit()) {
            return digits
                .parse()
                .map(Value::Integer)
                .map_err(|_| Problem::new(format!("{word} is too large a number")));
        }
        if let Ok(value) = digits.parse::<f64>()
            && value.is_finite()
        {
            return Ok(Value::Float(value));
        }
        if unsigned.contains('-') || unsigned.contains(':') {
            return Err(Problem::new(format!(
                "{word} looks like a date or a time, which drift does not read"
            )));
        }
        Err(Problem::new(format!("{word} is not a number")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_and_dotted_keys_are_the_same_entry() {
        let file = Document::parse("[pane]\nsplit_right = \"cmd+d\"\n");
        let dotted = Document::parse("pane.split_right = \"cmd+d\"");
        assert_eq!(
            file.get("pane.split_right"),
            Some(&Value::String("cmd+d".into()))
        );
        assert_eq!(file.get("pane.split_right"), dotted.get("pane.split_right"));
        assert_eq!(file.entries[0].line, 2);
    }

    #[test]
    fn a_mistake_costs_only_its_line() {
        let file = Document::parse(
            "[editor]\nsoft_wrap = yes\nfont = \"x\" # note\nlist = [1,\n  2, # two\n]\n",
        );
        assert_eq!(file.diagnostics.len(), 1);
        assert_eq!(file.diagnostics[0].line, 2);
        assert_eq!(file.get("editor.font"), Some(&Value::String("x".into())));
        assert_eq!(
            file.get("editor.list"),
            Some(&Value::Array(vec![Value::Integer(1), Value::Integer(2)]))
        );
    }

    #[test]
    fn numbers_strings_and_unread_kinds() {
        let file = Document::parse(
            "a = 0x1F\nb = 1_000\nc = -0.5\nd = 'raw\\n'\ne = \"\\u00e9\\t\"\nf = { x = 1 }\ng = 1979-05-27\nh = \"\"\"\nmore\n\"\"\"\ni = 1\na = 2\n",
        );
        assert_eq!(file.get("a"), Some(&Value::Integer(31)));
        assert_eq!(file.get("b"), Some(&Value::Integer(1000)));
        assert_eq!(file.get("c"), Some(&Value::Float(-0.5)));
        assert_eq!(file.get("d"), Some(&Value::String("raw\\n".into())));
        assert_eq!(file.get("e"), Some(&Value::String("\u{e9}\t".into())));
        assert_eq!(file.get("i"), Some(&Value::Integer(1)));
        let lines: Vec<usize> = file.diagnostics.iter().map(|d| d.line).collect();
        assert_eq!(lines, vec![6, 7, 8, 12]);
    }

    #[test]
    fn written_values_read_back() {
        for value in [
            Value::String("a \"b\" \\ c\n\u{1}".into()),
            Value::Integer(-12),
            Value::Float(0.92),
            Value::Float(14.0),
            Value::Boolean(true),
            Value::Array(vec![Value::String("x".into()), Value::Integer(3)]),
        ] {
            assert_eq!(Value::read(&value.written()), Some(value.clone()));
        }
        assert_eq!(Value::Float(14.0).written(), "14.0");
        assert_eq!(Value::read("nope"), None);
    }

    #[test]
    fn arrays_of_tables_are_skipped_with_their_keys() {
        let file = Document::parse("[[x]]\na = 1\n[y]\nb = 2\n");
        assert_eq!(file.get("a"), None);
        assert_eq!(file.get("x.a"), None);
        assert_eq!(file.get("y.b"), Some(&Value::Integer(2)));
        assert_eq!(file.diagnostics.len(), 1);
    }
}
