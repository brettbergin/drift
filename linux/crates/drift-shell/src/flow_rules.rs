//! A folder's own rules for flow, `.drift/flow.toml`, as text that the
//! editor changes: a mark taken back, and a rule switched off or on. A
//! port of the Mac's `FlowRules` (Sources/DriftCore/FlowRules.swift).
//!
//! The engine reads the file and adds marks to it (`flow.mark`). What is
//! here changes the text and nothing else of it: the file's comments, its
//! order, and how it is spaced are a person's, and are left as they are
//! written. Only the rule that is taken out, or the one name in
//! `disable`, is touched.

use std::fmt;

use crate::toml::{Document, Value};

/// Where a folder keeps its own rules, from its root.
pub const FILE: &str = ".drift/flow.toml";
/// The kind a rule has that marking a name made.
const MARKED: &str = "marked";

/// Whether a rule is of sources or of sinks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Where a stranger's data comes in.
    Source,
    /// Where it must not reach unchecked.
    Sink,
}

impl End {
    /// As the engine and a sentence say it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Sink => "sink",
        }
    }
}

/// A rule that marking a name made: what the rule is called, and whether
/// it is of sources or of sinks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    /// The rule's name, as the engine wrote it.
    pub rule: String,
    /// Whether it is of sources or of sinks.
    pub what: End,
}

impl Mark {
    /// The name that was marked, and where the one definition it is a
    /// mark of is, if it is of one: the rule's name, taken apart from what
    /// the engine adds to it (`run (marked)`, `run (marked at
    /// store/db.py:12)`).
    fn parts(&self) -> (&str, Option<&str>) {
        if let Some(name) = self.rule.strip_suffix(" (marked)") {
            return (name, None);
        }
        if let Some(inside) = self.rule.strip_suffix(')')
            && let Some(at) = inside.rfind(" (marked at ")
        {
            return (&inside[..at], Some(&inside[at + " (marked at ".len()..]));
        }
        (&self.rule, None)
    }

    /// The name that was marked.
    #[must_use]
    pub fn name(&self) -> &str {
        self.parts().0
    }

    /// Where the one definition is that the mark is of, as a person writes
    /// it: `store/db.py:12`. None for a mark of the name wherever it is
    /// defined.
    #[must_use]
    pub fn place(&self) -> Option<&str> {
        self.parts().1
    }

    /// What a list says beside it: "marked as a sink, the one at
    /// store/db.py:12".
    #[must_use]
    pub fn detail(&self) -> String {
        let mut said = format!("marked as a {}", self.what.word());
        if let Some(place) = self.place() {
            said.push_str(&format!(", the one at {place}"));
        }
        said
    }
}

/// A `disable` that cannot be changed, since it cannot be read: writing
/// over it would lose what a person meant by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable;

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`disable` in {FILE} is not a list of names")
    }
}

impl std::error::Error for Unreadable {}

// MARK: Reading

/// A rule as it is written: the lines it takes up, from its `[[source]]`
/// or `[[sink]]` to the last line that says something of it.
struct Block {
    what: End,
    start: usize,
    end: usize,
}

/// The text as lines, each without its ending.
fn lines_of(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    // What follows the last line ending is not a line.
    if lines.last().is_some_and(|last| last.is_empty()) {
        lines.pop();
    }
    lines
}

fn is_blank(line: &str) -> bool {
    line.chars().all(|c| c == ' ' || c == '\t')
}

fn is_comment(line: &str) -> bool {
    line.trim_start_matches([' ', '\t']).starts_with('#')
}

/// Which lines start a table, and which are inside a string that goes on
/// over lines, where a line that looks like a table's start is not one. A
/// query is such a string, and is full of brackets.
fn headers(lines: &[&str]) -> Vec<usize> {
    let mut headers = Vec::new();
    let mut inside: Option<&str> = None;
    for (number, line) in lines.iter().enumerate() {
        let mut rest: &str = line;
        if let Some(delimiter) = inside {
            let Some(end) = rest.find(delimiter) else {
                continue;
            };
            rest = &rest[end + delimiter.len()..];
            inside = None;
        } else if line.trim_start_matches([' ', '\t']).starts_with('[') {
            headers.push(number);
            continue;
        }
        // Past each string on the line, to see whether one is left open at
        // its end.
        while let Some(first) = rest.chars().next() {
            if first == '#' {
                break;
            }
            if rest.starts_with("\"\"\"") || rest.starts_with("'''") {
                let delimiter = if rest.starts_with("\"\"\"") {
                    "\"\"\""
                } else {
                    "'''"
                };
                rest = &rest[3..];
                if let Some(end) = rest.find(delimiter) {
                    rest = &rest[end + 3..];
                } else {
                    inside = Some(delimiter);
                    break;
                }
            } else if first == '"' || first == '\'' {
                let mut chars = rest[1..].char_indices();
                let mut close = rest.len();
                while let Some((at, c)) = chars.next() {
                    if c == '\\' && first == '"' {
                        chars.next();
                    } else if c == first {
                        close = 1 + at + 1;
                        break;
                    }
                }
                rest = &rest[close.min(rest.len())..];
            } else {
                rest = &rest[first.len_utf8()..];
            }
        }
    }
    headers
}

/// The rules written in `lines`.
fn blocks(lines: &[&str]) -> Vec<Block> {
    let headers = headers(lines);
    headers
        .iter()
        .enumerate()
        .filter_map(|(index, &start)| {
            let header: String = lines[start]
                .chars()
                .filter(|c| *c != ' ' && *c != '\t')
                .collect();
            let what = if header.starts_with("[[source]]") {
                End::Source
            } else if header.starts_with("[[sink]]") {
                End::Sink
            } else {
                return None;
            };
            // Comments and blank lines under it and over the next may be
            // about the next.
            let mut end = headers.get(index + 1).copied().unwrap_or(lines.len());
            while end > start + 1 && (is_blank(lines[end - 1]) || is_comment(lines[end - 1])) {
                end -= 1;
            }
            Some(Block { what, start, end })
        })
        .collect()
}

/// The mark `block` is, if marking a name made it.
fn mark_of(block: &Block, lines: &[&str]) -> Option<Mark> {
    let said = Document::parse(&lines[block.start + 1..block.end].join("\n"));
    if said.get("kind") != Some(&Value::String(MARKED.to_owned())) {
        return None;
    }
    let Some(Value::String(rule)) = said.get("name") else {
        return None;
    };
    Some(Mark {
        rule: rule.clone(),
        what: block.what,
    })
}

/// The marks in `text`, in the order they are written.
#[must_use]
pub fn marks(text: &str) -> Vec<Mark> {
    let lines = lines_of(text);
    blocks(&lines)
        .iter()
        .filter_map(|block| mark_of(block, &lines))
        .collect()
}

/// The key `disable` of the file itself: the line it is written on, if it
/// is written above the first table.
fn disable_line(lines: &[&str]) -> Option<usize> {
    let top = headers(lines).first().copied().unwrap_or(lines.len());
    lines[..top].iter().position(|line| {
        let from = line.trim_start_matches([' ', '\t']);
        ["disable", "\"disable\"", "'disable'"].iter().any(|key| {
            from.strip_prefix(key)
                .is_some_and(|rest| rest.trim_start_matches([' ', '\t']).starts_with('='))
        })
    })
}

/// The names of the rules `text` switches off.
#[must_use]
pub fn disabled(text: &str) -> Vec<String> {
    let lines = lines_of(text);
    let Some(written) = disable_line(&lines) else {
        return Vec::new();
    };
    let document = Document::parse(text);
    let Some(entry) = document
        .entries
        .iter()
        .find(|entry| entry.path == "disable" && entry.line == written + 1)
    else {
        return Vec::new();
    };
    let Value::Array(values) = &entry.value else {
        return Vec::new();
    };
    values
        .iter()
        .filter_map(|value| match value {
            Value::String(name) => Some(name.clone()),
            _ => None,
        })
        .collect()
}

// MARK: Taking a mark back

/// `text` without the rule that is `mark`. None if it has no such mark.
#[must_use]
pub fn removing(mark: &Mark, text: &str) -> Option<String> {
    let lines = lines_of(text);
    let block = blocks(&lines)
        .into_iter()
        .find(|block| mark_of(block, &lines).as_ref() == Some(mark))?;
    let mut lines: Vec<&str> = lines;
    take(block.start..block.end, &mut lines);
    Some(joined(&lines, text))
}

/// Takes the lines of a rule out of `lines`, with the blank line that set
/// it off.
fn take(rule: std::ops::Range<usize>, lines: &mut Vec<&str>) {
    let at = rule.start;
    lines.drain(rule);
    if at == 0 {
        while lines.first().is_some_and(|line| is_blank(line)) {
            lines.remove(0);
        }
    } else if at == lines.len() {
        while lines.last().is_some_and(|line| is_blank(line)) {
            lines.pop();
        }
    } else if is_blank(lines[at - 1]) && is_blank(lines[at]) {
        lines.remove(at - 1);
    }
}

/// Lines as a file, each with the ending `text` has its lines end with.
fn joined<S: AsRef<str>>(lines: &[S], text: &str) -> String {
    let ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
    if lines.is_empty() {
        return String::new();
    }
    let mut out = lines
        .iter()
        .map(AsRef::as_ref)
        .collect::<Vec<&str>>()
        .join(ending);
    out.push_str(ending);
    out
}

// MARK: Switching a rule off and on

/// A name, written as TOML reads it back.
#[must_use]
pub fn quoted(name: &str) -> String {
    let mut written = String::from("\"");
    for c in name.chars() {
        match c {
            '"' => written.push_str("\\\""),
            '\\' => written.push_str("\\\\"),
            '\n' => written.push_str("\\n"),
            '\t' => written.push_str("\\t"),
            '\r' => written.push_str("\\r"),
            c if (c as u32) < 0x20 || c as u32 == 0x7F => {
                written.push_str(&format!("\\u{:04X}", c as u32));
            }
            c => written.push(c),
        }
    }
    written.push('"');
    written
}

/// `text` with the rule called `rule` switched off, or on: its name in the
/// file's `disable`, or out of it. The same text if it is so already.
///
/// # Errors
///
/// `Unreadable` when the file's `disable` is not a list of names.
pub fn setting(rule: &str, off: bool, text: &str) -> Result<String, Unreadable> {
    let lines = lines_of(text);
    let top = headers(&lines).first().copied().unwrap_or(lines.len());
    let Some(written) = disable_line(&lines) else {
        return Ok(if off {
            joined(&adding_disable(rule, &lines, top), text)
        } else {
            text.to_owned()
        });
    };
    let document = Document::parse(text);
    let entry = document
        .entries
        .iter()
        .find(|entry| entry.path == "disable")
        .filter(|entry| entry.line == written + 1)
        .ok_or(Unreadable)?;
    let Value::Array(values) = &entry.value else {
        return Err(Unreadable);
    };
    let mut names = Vec::new();
    for value in values {
        let Value::String(name) = value else {
            return Err(Unreadable);
        };
        names.push(name.clone());
    }
    if names.iter().any(|name| name == rule) == off {
        return Ok(text.to_owned());
    }
    let list = NameList::read(text, written, names.len()).ok_or(Unreadable)?;
    Ok(if off {
        list.adding(&quoted(rule))
    } else {
        let index = names.iter().position(|name| name == rule).unwrap_or(0);
        list.removing(index)
    })
}

/// `lines` with a `disable` of one name, above the first table: a key of
/// the file itself has to be written before any table.
fn adding_disable(rule: &str, lines: &[&str], top: usize) -> Vec<String> {
    let mut lines: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    // Above the comment that is the first rule's, too.
    let mut at = top;
    if top < lines.len() {
        while at > 0 && is_comment(&lines[at - 1]) {
            at -= 1;
        }
    }
    let mut added = vec![format!("disable = [{}]", quoted(rule))];
    // Set off from a comment over it, which is about something else, and
    // from what follows.
    if at > 0 && is_comment(&lines[at - 1]) {
        added.insert(0, String::new());
    }
    if at < lines.len() && !is_blank(&lines[at]) {
        added.push(String::new());
    }
    lines.splice(at..at, added);
    lines
}

/// The names of a `disable` as they are written: where each is in the
/// text (byte ranges), so that one can be taken out, or one put in after
/// the last, with nothing else moved.
struct NameList<'a> {
    text: &'a str,
    opening: usize,
    closing: usize,
    names: Vec<std::ops::Range<usize>>,
}

impl<'a> NameList<'a> {
    /// Reads the list that starts on line `line` of `text`, which is known
    /// to hold `count` names. None if that is not what is found.
    fn read(text: &'a str, line: usize, count: usize) -> Option<Self> {
        let bytes = text.as_bytes();
        let mut at = 0;
        for _ in 0..line {
            at += text[at..].find('\n')? + 1;
        }
        let opening = at + text[at..].find('[')?;
        let mut names = Vec::new();
        at = opening + 1;
        while at < bytes.len() {
            match bytes[at] {
                b']' => {
                    return (names.len() == count).then_some(Self {
                        text,
                        opening,
                        closing: at,
                        names,
                    });
                }
                b'#' => at = text[at..].find('\n').map_or(text.len(), |end| at + end),
                quote @ (b'"' | b'\'') => {
                    let start = at;
                    at += 1;
                    while at < bytes.len() && bytes[at] != quote {
                        if bytes[at] == b'\\' && quote == b'"' {
                            at += 1;
                        }
                        at += 1;
                    }
                    if at >= bytes.len() {
                        return None;
                    }
                    at += 1;
                    names.push(start..at);
                }
                _ => at += 1,
            }
        }
        None
    }

    fn is_space(byte: u8) -> bool {
        byte == b' ' || byte == b'\t'
    }

    fn is_newline(byte: u8) -> bool {
        byte == b'\n' || byte == b'\r'
    }

    /// The line `index` is on: from its first byte to just past its ending.
    fn line_of(&self, index: usize) -> std::ops::Range<usize> {
        let start = self.text[..index].rfind('\n').map_or(0, |at| at + 1);
        let end = self.text[index..]
            .find('\n')
            .map_or(self.text.len(), |at| index + at + 1);
        start..end
    }

    /// Whether the name at `range` has a line to itself: nothing else of
    /// the list is on it.
    fn is_alone(&self, range: &std::ops::Range<usize>) -> bool {
        let line = self.line_of(range.start);
        if line.contains(&self.opening)
            || line.contains(&self.closing)
            || !self.text.as_bytes()[line.start..range.start]
                .iter()
                .all(|b| Self::is_space(*b))
        {
            return false;
        }
        !self
            .names
            .iter()
            .any(|name| name != range && line.contains(&name.start))
    }

    /// Where the comma after the name at `range` is, if it has one.
    fn comma_after(&self, range: &std::ops::Range<usize>) -> Option<usize> {
        let bytes = self.text.as_bytes();
        let mut at = range.end;
        while at < self.closing {
            if bytes[at] == b',' {
                return Some(at);
            }
            // A comment, or the next name: there is no comma.
            if !Self::is_space(bytes[at]) && !Self::is_newline(bytes[at]) {
                return None;
            }
            at += 1;
        }
        None
    }

    /// The text with `name`, written as it is to be read, after the last
    /// name.
    fn adding(&self, name: &str) -> String {
        let mut text = self.text.to_owned();
        let Some(last) = self.names.last() else {
            text.insert_str(self.opening + 1, name);
            return text;
        };
        if !self.is_alone(last) {
            text.insert_str(last.end, &format!(", {name}"));
            return text;
        }
        // A name to a line: one more line, set in as the last is.
        let line = self.line_of(last.start);
        let indent = &self.text[line.start..last.start];
        let ended = self.text[line.clone()].ends_with('\n');
        let added = format!(
            "{}{indent}{name},{}",
            if ended { "" } else { "\n" },
            if ended { "\n" } else { "" }
        );
        text.insert_str(line.end, &added);
        if self.comma_after(last).is_none() {
            text.insert(last.end, ',');
        }
        text
    }

    /// The text without the name that is number `index` of the list.
    fn removing(&self, index: usize) -> String {
        let mut text = self.text.to_owned();
        let name = &self.names[index];
        if self.is_alone(name) {
            text.replace_range(self.line_of(name.start), "");
        } else if let Some(comma) = self.comma_after(name) {
            // With its comma, and the space that set the next off.
            let bytes = self.text.as_bytes();
            let mut end = comma + 1;
            while end < self.closing && Self::is_space(bytes[end]) {
                end += 1;
            }
            text.replace_range(name.start..end, "");
        } else if index > 0 {
            // The last: with the comma before it.
            text.replace_range(self.names[index - 1].end..name.end, "");
        } else {
            text.replace_range(name.clone(), "");
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WRITTEN: &str = r#"# Rules for this folder.
disable = ["Template rendering"]   # too noisy here

# Our own shell.
[[sink]]
name = "Our own shell"
kind = "command"
symbols = ["run_shell", "*.run_shell"]

[[source]]
name = "The queue"
kind = "queue"
language = "python"
query = '''
[
  (call function: (identifier) @f (#eq? @f "take"))
] @source
'''

[[sink]]
name = "audit (marked)"
kind = "marked"
symbols = ["audit", "*.audit"]

[[source]]
name = "read_queue (marked)"
kind = "marked"
symbols = ["read_queue", "*.read_queue"]
"#;

    fn mark(rule: &str, what: End) -> Mark {
        Mark {
            rule: rule.to_owned(),
            what,
        }
    }

    #[test]
    fn the_marks_in_a_file_are_the_rules_marking_made() {
        assert_eq!(
            marks(WRITTEN),
            vec![
                mark("audit (marked)", End::Sink),
                mark("read_queue (marked)", End::Source)
            ]
        );
        assert!(marks("").is_empty());
        assert!(marks("disable = []\n").is_empty());
        assert!(
            marks("[[sink]]\nname = \"x (marked)\"\nkind = \"sql\"\nsymbols = [\"x\"]\n")
                .is_empty()
        );
    }

    #[test]
    fn a_mark_is_said_by_the_name_that_was_marked() {
        assert_eq!(mark("audit (marked)", End::Sink).name(), "audit");
        assert_eq!(mark("db.run (marked)", End::Source).name(), "db.run");
        assert_eq!(
            mark("renamed by hand", End::Source).name(),
            "renamed by hand"
        );
        let one = mark("run (marked at store/db.py:12)", End::Sink);
        assert_eq!(one.name(), "run");
        assert_eq!(one.place(), Some("store/db.py:12"));
        assert_eq!(one.detail(), "marked as a sink, the one at store/db.py:12");
        assert_eq!(mark("audit (marked)", End::Sink).place(), None);
    }

    #[test]
    fn taking_a_mark_back_leaves_the_rest_as_written() {
        let without = removing(&mark("audit (marked)", End::Sink), WRITTEN).unwrap();
        assert_eq!(
            without,
            WRITTEN.replace(
                "[[sink]]\nname = \"audit (marked)\"\nkind = \"marked\"\nsymbols = [\"audit\", \"*.audit\"]\n\n",
                ""
            )
        );
        assert_eq!(
            marks(&without),
            vec![mark("read_queue (marked)", End::Source)]
        );
        let neither = removing(&mark("read_queue (marked)", End::Source), &without).unwrap();
        assert!(neither.ends_with("] @source\n'''\n"), "{neither}");
        assert!(neither.contains("# Our own shell.\n[[sink]]\nname = \"Our own shell\""));
        assert!(neither.contains("disable = [\"Template rendering\"]   # too noisy here"));
        assert!(marks(&neither).is_empty());
    }

    #[test]
    fn a_mark_of_one_definition_is_taken_back_whole() {
        let tied = "[[sink]]\nname = \"run (marked at store/db.py:12)\"\nkind = \"marked\"\nsymbols = [\"run\", \"*.run\"]\ndefined = { file = \"store/db.py\", line = 11 }\n";
        let text = format!(
            "disable = []\n\n{tied}\n[[sink]]\nname = \"run (marked)\"\nkind = \"marked\"\nsymbols = [\"run\", \"*.run\"]\n"
        );
        let one = mark("run (marked at store/db.py:12)", End::Sink);
        assert_eq!(
            marks(&text),
            vec![one.clone(), mark("run (marked)", End::Sink)]
        );
        assert_eq!(
            removing(&one, &text),
            Some(text.replace(&format!("{tied}\n"), ""))
        );
    }

    #[test]
    fn a_mark_that_is_not_there_is_not_taken_back() {
        assert_eq!(removing(&mark("other (marked)", End::Sink), WRITTEN), None);
        assert_eq!(
            removing(&mark("audit (marked)", End::Source), WRITTEN),
            None
        );
        assert_eq!(removing(&mark("Our own shell", End::Sink), WRITTEN), None);
    }

    #[test]
    fn edges_of_taking_a_mark_back() {
        let only = "[[sink]]\nname = \"audit (marked)\"\nkind = \"marked\"\nsymbols = [\"audit\", \"*.audit\"]\n";
        assert_eq!(
            removing(&mark("audit (marked)", End::Sink), only),
            Some(String::new())
        );
        let commented = format!(
            "{only}\n# The queue is ours.\n[[source]]\nname = \"q\"\nkind = \"queue\"\nsymbols = [\"q\"]\n"
        );
        assert_eq!(
            removing(&mark("audit (marked)", End::Sink), &commented).unwrap(),
            "# The queue is ours.\n[[source]]\nname = \"q\"\nkind = \"queue\"\nsymbols = [\"q\"]\n"
        );
        let query = "[[source]]\nname = \"q (marked)\"\nkind = \"marked\"\nlanguage = \"python\"\nquery = '''\n[[sink]]\n'''\n\n[[sink]]\nname = \"s\"\nkind = \"sql\"\nsymbols = [\"s\"]\n";
        assert_eq!(
            removing(&mark("q (marked)", End::Source), query).unwrap(),
            "[[sink]]\nname = \"s\"\nkind = \"sql\"\nsymbols = [\"s\"]\n"
        );
    }

    #[test]
    fn the_rules_switched_off_are_the_names_in_disable() {
        assert_eq!(disabled(WRITTEN), vec!["Template rendering"]);
        assert!(disabled("").is_empty());
        assert_eq!(
            disabled("disable = [\n  \"a\",  # one\n  'b',\n]\n"),
            vec!["a", "b"]
        );
        assert!(disabled("[[sink]]\nname = \"x\"\ndisable = [\"y\"]\n").is_empty());
    }

    #[test]
    fn switching_a_rule_off_and_on() {
        let off = setting("SQL execution", true, WRITTEN).unwrap();
        assert_eq!(
            off,
            WRITTEN.replace(
                "disable = [\"Template rendering\"]   # too noisy here",
                "disable = [\"Template rendering\", \"SQL execution\"]   # too noisy here"
            )
        );
        assert_eq!(disabled(&off), vec!["Template rendering", "SQL execution"]);
        assert_eq!(setting("SQL execution", false, &off).unwrap(), WRITTEN);
        let none = setting("Template rendering", false, WRITTEN).unwrap();
        assert_eq!(
            none,
            WRITTEN.replace(
                "disable = [\"Template rendering\"]   # too noisy here",
                "disable = []   # too noisy here"
            )
        );
        assert_eq!(
            setting("SQL execution", true, &none).unwrap(),
            WRITTEN.replace(
                "disable = [\"Template rendering\"]   # too noisy here",
                "disable = [\"SQL execution\"]   # too noisy here"
            )
        );
        let three = "disable = [\"a\", \"b\", \"c\"]\n";
        assert_eq!(
            setting("a", false, three).unwrap(),
            "disable = [\"b\", \"c\"]\n"
        );
        assert_eq!(
            setting("b", false, three).unwrap(),
            "disable = [\"a\", \"c\"]\n"
        );
        assert_eq!(
            setting("c", false, three).unwrap(),
            "disable = [\"a\", \"b\"]\n"
        );
    }

    #[test]
    fn what_is_already_so_is_left_alone() {
        assert_eq!(
            setting("Template rendering", true, WRITTEN).unwrap(),
            WRITTEN
        );
        assert_eq!(setting("SQL execution", false, WRITTEN).unwrap(), WRITTEN);
        assert_eq!(setting("SQL execution", false, "").unwrap(), "");
    }

    #[test]
    fn a_file_with_no_disable_is_given_one_above_its_rules() {
        assert_eq!(
            setting("SQL execution", true, "").unwrap(),
            "disable = [\"SQL execution\"]\n"
        );
        let rules = "# Our own shell.\n[[sink]]\nname = \"Our own shell\"\nkind = \"command\"\nsymbols = [\"run_shell\"]\n";
        assert_eq!(
            setting("SQL execution", true, rules).unwrap(),
            format!("disable = [\"SQL execution\"]\n\n{rules}")
        );
        let headed = format!("# Rules for this folder.\n\n{rules}");
        assert_eq!(
            setting("SQL execution", true, &headed).unwrap(),
            format!("# Rules for this folder.\n\ndisable = [\"SQL execution\"]\n\n{rules}")
        );
        assert_eq!(
            setting("a", true, "# nothing yet").unwrap(),
            "# nothing yet\n\ndisable = [\"a\"]\n"
        );
    }

    #[test]
    fn a_disable_a_name_to_a_line_keeps_its_layout() {
        let tall = "disable = [\n    \"a\",  # one\n    \"b\",  # two\n]\n\n[[sink]]\nname = \"s\"\nkind = \"sql\"\nsymbols = [\"s\"]\n";
        assert_eq!(
            setting("c", true, tall).unwrap(),
            tall.replace("    \"b\",  # two\n", "    \"b\",  # two\n    \"c\",\n")
        );
        assert_eq!(
            setting("a", false, tall).unwrap(),
            tall.replace("    \"a\",  # one\n", "")
        );
        assert_eq!(
            setting("b", false, tall).unwrap(),
            tall.replace("    \"b\",  # two\n", "")
        );
        let bare = "disable = [\n  \"a\"\n]\n";
        assert_eq!(
            setting("b", true, bare).unwrap(),
            "disable = [\n  \"a\",\n  \"b\",\n]\n"
        );
    }

    #[test]
    fn a_name_reads_back_as_itself() {
        let odd = "Say \"hi\" \\ there";
        let text = setting(odd, true, "").unwrap();
        assert_eq!(text, "disable = [\"Say \\\"hi\\\" \\\\ there\"]\n");
        assert_eq!(disabled(&text), vec![odd]);
        assert_eq!(setting(odd, false, &text).unwrap(), "disable = []\n");
    }

    #[test]
    fn a_disable_that_cannot_be_read_is_not_written_over() {
        assert_eq!(setting("a", true, "disable = \"all\"\n"), Err(Unreadable));
        assert_eq!(setting("a", true, "disable = [\"a\n"), Err(Unreadable));
        assert_eq!(setting("a", true, "disable = [1, 2]\n"), Err(Unreadable));
    }
}
