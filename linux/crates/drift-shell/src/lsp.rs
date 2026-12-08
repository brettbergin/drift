//! What language servers answer, as the Linux shell reads and shows it:
//! the engine's answers to `lsp.*` (docs/commands.md) in types, the
//! completion list narrowed as more is typed, a signature with the
//! parameter being typed picked out, what a server said put in Pango's
//! markup, and the problems in the order they are gone through.
//!
//! Columns are UTF-16 units from 0, as everywhere in the engine.

use serde::Deserialize;
use serde_json::Value;

use crate::fuzzy;

/// A stretch of text: from a line and column up to another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Span {
    /// The line it starts on, from 0.
    pub line: u64,
    /// Where on that line, in UTF-16 units.
    pub column: u64,
    /// The line it ends on.
    pub end_line: u64,
    /// Where on that line it ends: the column after its last unit.
    pub end_column: u64,
}

/// What a server says of the name at a place (`lsp.hover`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Hover {
    /// What it says.
    pub text: String,
    /// Whether that is Markdown, and not text to show as it is.
    #[serde(default)]
    pub markdown: bool,
    /// The stretch of text it is about.
    #[serde(default)]
    pub span: Option<Span>,
}

/// A place in a file, with its line as it reads now
/// (`lsp.definition`, `lsp.references`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Location {
    /// The file, by its whole path.
    pub path: String,
    /// The stretch of text it is about.
    #[serde(flatten)]
    pub span: Span,
    /// The line the place is on, trimmed, if it could be read.
    #[serde(default)]
    pub text: Option<String>,
}

/// One thing a completion offers.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct CompletionItem {
    /// What is shown.
    pub label: String,
    /// What kind of thing it is.
    #[serde(default)]
    pub kind: Option<String>,
    /// A line more about it: a type, a module.
    #[serde(default)]
    pub detail: Option<String>,
    /// What it is for.
    #[serde(default)]
    pub documentation: Option<String>,
    /// Whether that is Markdown, and not text to show as it is.
    #[serde(default)]
    pub markdown: bool,
    /// What choosing it inserts.
    pub insert: String,
    /// The stretch that what is inserted replaces; where none is given, the name being typed.
    #[serde(default)]
    pub replace: Option<Span>,
    /// What the list is ordered by.
    #[serde(default)]
    pub sort: String,
    /// What typing is matched against.
    #[serde(default)]
    pub filter: String,
    /// Changes elsewhere that come with it (an import), as `TextEdit`s.
    #[serde(default)]
    pub extra: Vec<Value>,
    /// Whether the server would pick this one.
    #[serde(default)]
    pub preselect: bool,
}

/// What a completion offers (`lsp.completion`).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Completions {
    /// The offers, in the order the server gave them.
    pub items: Vec<CompletionItem>,
    /// Whether typing more should ask again.
    #[serde(default)]
    pub incomplete: bool,
}

/// One way a function can be called.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Signature {
    /// What is shown.
    pub label: String,
    /// What it is for.
    #[serde(default)]
    pub documentation: Option<String>,
    /// Where each parameter is in the label, in UTF-16 units.
    #[serde(default)]
    pub parameters: Vec<(u64, u64)>,
}

/// The ways the function being called can be called
/// (`lsp.signature_help`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct SignatureHelp {
    /// Every way.
    pub signatures: Vec<Signature>,
    /// Which of them fits what has been typed.
    #[serde(default)]
    pub active: u64,
    /// Which of its parameters is being typed, if that is known.
    #[serde(default)]
    pub active_parameter: Option<u64>,
}

/// Something a server offers to do (`lsp.code_actions`).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct CodeAction {
    /// What it is called.
    pub title: String,
    /// What kind of thing it is.
    #[serde(default)]
    pub kind: Option<String>,
    /// Whether the server would pick this one.
    #[serde(default)]
    pub preferred: bool,
    /// The edit, for `lsp.apply`, if it is one.
    #[serde(default)]
    pub edit: Option<Value>,
    /// `command` and `arguments`, for `lsp.execute`, if it is that.
    #[serde(default)]
    pub command: Option<Value>,
    /// Why it cannot be done now, if it cannot.
    #[serde(default)]
    pub disabled: Option<String>,
    /// The server that offered it.
    #[serde(default)]
    pub server: u64,
}

/// Something wrong with a stretch of text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Diagnostic {
    /// The stretch of text it is about.
    #[serde(flatten)]
    pub span: Span,
    /// `error`, `warning`, `info` or `hint`.
    pub severity: String,
    /// What, in the server's words.
    pub message: String,
    /// Who says: the tool's name.
    #[serde(default)]
    pub source: Option<String>,
    /// The tool's name or number for this kind of thing.
    #[serde(default)]
    pub code: Option<String>,
}

impl Diagnostic {
    /// How bad, worst first: 0 for an error.
    #[must_use]
    pub fn rank(&self) -> u8 {
        match self.severity.as_str() {
            "error" => 0,
            "warning" => 1,
            "info" => 2,
            _ => 3,
        }
    }

    /// What is wrong, with who says so: `pyright: "x" is not defined`.
    #[must_use]
    pub fn said(&self) -> String {
        match &self.source {
            Some(source) if !source.is_empty() => format!("{source}: {}", self.message),
            _ => self.message.clone(),
        }
    }
}

/// What is wrong in one file (`lsp.problems`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct ProblemFile {
    /// The file, by its whole path.
    pub path: String,
    /// How many errors.
    #[serde(default)]
    pub errors: u64,
    /// How many warnings.
    #[serde(default)]
    pub warnings: u64,
    /// What is wrong, each where it is.
    #[serde(default)]
    pub diagnostics: Vec<Diagnostic>,
}

/// Reads an answer's `result` as `T`, if it is one.
#[must_use]
pub fn read<T: for<'de> Deserialize<'de>>(result: &Value) -> Option<T> {
    if result.is_null() {
        return None;
    }
    T::deserialize(result).ok()
}

/// The places an answer holds (`{locations}`).
#[must_use]
pub fn locations(result: &Value) -> Vec<Location> {
    read::<Vec<Location>>(&result["locations"]).unwrap_or_default()
}

/// The code actions an answer holds (`{actions}`), the ones that can be
/// done, the server's pick first.
#[must_use]
pub fn code_actions(result: &Value) -> Vec<CodeAction> {
    let mut actions: Vec<CodeAction> = read::<Vec<CodeAction>>(&result["actions"])
        .unwrap_or_default()
        .into_iter()
        .filter(|action| action.disabled.is_none())
        .collect();
    actions.sort_by_key(|action| !action.preferred);
    actions
}

/// The files with problems an answer holds (`{files}`), each with its
/// problems worst first, then in the order they come in the file; the
/// files with errors first, then by path.
#[must_use]
pub fn problems(result: &Value) -> Vec<ProblemFile> {
    let mut files = read::<Vec<ProblemFile>>(&result["files"]).unwrap_or_default();
    for file in &mut files {
        file.diagnostics.sort_by_key(|diagnostic| {
            (
                diagnostic.rank(),
                diagnostic.span.line,
                diagnostic.span.column,
            )
        });
    }
    files.sort_by(|a, b| (a.errors == 0, &a.path).cmp(&(b.errors == 0, &b.path)));
    files
}

/// A document's problems (`lsp.diagnostics`' `{diagnostics}`).
#[must_use]
pub fn diagnostics(result: &Value) -> Vec<Diagnostic> {
    read::<Vec<Diagnostic>>(&result["diagnostics"]).unwrap_or_default()
}

/// The problem after the caret at `line` and `column`, or before it
/// going back, round to the other end of the file when there is none
/// that way. Problems at the caret are passed over.
#[must_use]
pub fn next_problem(
    diagnostics: &[Diagnostic],
    caret: (u64, u64),
    forward: bool,
) -> Option<&Diagnostic> {
    let mut sorted: Vec<&Diagnostic> = diagnostics.iter().collect();
    sorted.sort_by_key(|diagnostic| (diagnostic.span.line, diagnostic.span.column));
    let at = |diagnostic: &&Diagnostic| (diagnostic.span.line, diagnostic.span.column);
    if forward {
        sorted
            .iter()
            .find(|diagnostic| at(diagnostic) > caret)
            .or_else(|| sorted.first())
            .copied()
    } else {
        sorted
            .iter()
            .rev()
            .find(|diagnostic| at(diagnostic) < caret)
            .or_else(|| sorted.last())
            .copied()
    }
}

/// Whether `c` can be part of a name being typed.
#[must_use]
pub fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// Where the name being typed at `column` of `line` starts: a UTF-16
/// column, `column` itself if no name is being typed.
#[must_use]
pub fn word_start(line: &str, column: u64) -> u64 {
    let mut units = 0u64;
    let mut start = 0u64;
    for c in line.chars() {
        if units >= column {
            break;
        }
        units += c.len_utf16() as u64;
        if !is_word(c) {
            start = units;
        }
    }
    start.min(column)
}

/// The text of `line` from UTF-16 column `from` up to `to`.
#[must_use]
pub fn slice_units(line: &str, from: u64, to: u64) -> String {
    let mut units = 0u64;
    let mut out = String::new();
    for c in line.chars() {
        if units >= to {
            break;
        }
        if units >= from {
            out.push(c);
        }
        units += c.len_utf16() as u64;
    }
    out
}

/// What a typed character asks a server for, if anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typed {
    /// A list of completions; `true` when the character itself asked (a
    /// `.`), and not a name being typed.
    Complete(bool),
    /// What the call being typed takes: `(` or `,`.
    Signature,
    /// The call is closed: `)`.
    CloseSignature,
}

/// The characters a server says ask for something
/// (`lsp.status`' `triggers`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Triggers {
    /// What asks for completions.
    #[serde(default)]
    pub completion: Vec<String>,
    /// What asks for a signature.
    #[serde(default)]
    pub signature: Vec<String>,
    /// What asks for a signature again, once one is up.
    #[serde(default)]
    pub signature_again: Vec<String>,
}

impl Default for Triggers {
    /// What most servers say, for one that has not said yet.
    fn default() -> Self {
        Self {
            completion: vec![".".to_owned()],
            signature: vec!["(".to_owned()],
            signature_again: vec![",".to_owned()],
        }
    }
}

/// What typing `text` asks for, by the server's `triggers`. A name being
/// typed asks for completions once it is `min_word` characters long
/// (`word_len` counts the name up to the caret).
#[must_use]
pub fn typed(text: &str, word_len: usize, min_word: usize, triggers: &Triggers) -> Option<Typed> {
    let mut chars = text.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        // A paste, or an input method's word: nothing asked.
        return None;
    }
    let listed = |keys: &[String]| keys.iter().any(|key| key == text);
    if listed(&triggers.signature) || listed(&triggers.signature_again) {
        Some(Typed::Signature)
    } else if listed(&triggers.completion) {
        Some(Typed::Complete(true))
    } else if c == ')' {
        Some(Typed::CloseSignature)
    } else if is_word(c) && word_len >= min_word {
        Some(Typed::Complete(false))
    } else {
        None
    }
}

/// The items to list for what has been typed of the name (`typed`), as
/// indices into `items`: best first. With nothing typed, the server's
/// order (its sort keys), its pick first.
#[must_use]
pub fn rank(items: &[CompletionItem], typed: &str) -> Vec<usize> {
    let mut ranked: Vec<(i64, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let against = if item.filter.is_empty() {
                &item.label
            } else {
                &item.filter
            };
            if typed.is_empty() {
                return Some((0, index));
            }
            let found = fuzzy::matches(typed, against)?;
            // What starts with what was typed, as written, comes first.
            let lead = if against.starts_with(typed) {
                1000
            } else if against.to_lowercase().starts_with(&typed.to_lowercase()) {
                500
            } else {
                0
            };
            Some((found.score + lead, index))
        })
        .collect();
    ranked.sort_by(|(a_score, a), (b_score, b)| {
        let (a_item, b_item) = (&items[*a], &items[*b]);
        b_score
            .cmp(a_score)
            .then(b_item.preselect.cmp(&a_item.preselect))
            .then(a_item.sort.cmp(&b_item.sort))
            .then(a.cmp(b))
    });
    ranked.into_iter().map(|(_, index)| index).collect()
}

/// A signature's label in three: before the parameter being typed, the
/// parameter, and after it. The parameter is empty when none is known.
#[must_use]
pub fn signature_parts(signature: &Signature, parameter: Option<u64>) -> (String, String, String) {
    let label = &signature.label;
    let Some((from, to)) = parameter
        .and_then(|index| signature.parameters.get(usize::try_from(index).ok()?))
        .copied()
    else {
        return (label.clone(), String::new(), String::new());
    };
    let total = label.encode_utf16().count() as u64;
    let (from, to) = (from.min(total), to.min(total).max(from.min(total)));
    (
        slice_units(label, 0, from),
        slice_units(label, from, to),
        slice_units(label, to, total),
    )
}

/// `text` with Pango markup's own characters escaped.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\'' => out.push_str("&#39;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

/// What a server said, in Pango markup: Markdown's code blocks and code
/// in a fixed-width font, its headings and strong text bold, its rules
/// and the escapes it puts before punctuation gone. Plain text is only
/// escaped. At most `max_lines` lines are kept.
#[must_use]
pub fn markup(text: &str, markdown: bool, max_lines: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !markdown {
        lines.extend(text.lines().map(escape));
    } else {
        let mut in_code = false;
        for line in text.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") {
                in_code = !in_code;
                continue;
            }
            if in_code {
                lines.push(format!("<tt>{}</tt>", escape(line)));
                continue;
            }
            if trimmed.chars().all(|c| c == '-' || c == '_' || c == '*') && trimmed.len() >= 3 {
                // A rule: a blank line in its place.
                lines.push(String::new());
                continue;
            }
            let heading = trimmed.trim_start_matches('#');
            if heading.len() < trimmed.len() && heading.starts_with(' ') {
                lines.push(format!("<b>{}</b>", inline(heading.trim())));
                continue;
            }
            lines.push(inline(line));
        }
    }
    // No run of blank lines, none at the ends.
    let mut kept: Vec<String> = Vec::new();
    for line in lines {
        let blank = line.trim().is_empty();
        if blank
            && kept
                .last()
                .is_none_or(|last: &String| last.trim().is_empty())
        {
            continue;
        }
        kept.push(line);
    }
    while kept.last().is_some_and(|last| last.trim().is_empty()) {
        kept.pop();
    }
    if kept.len() > max_lines {
        kept.truncate(max_lines);
        kept.push("\u{2026}".to_owned());
    }
    kept.join("\n")
}

/// A stretch of a fenced block colored as its language: in characters
/// from the block's start, its color as markup writes one (`#rrggbb`),
/// and whether the theme slants its role (a parameter).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paint {
    /// Where it starts.
    pub start: usize,
    /// Where it ends, past its last character.
    pub end: usize,
    /// Its color.
    pub color: String,
    /// Whether it is slanted.
    pub slanted: bool,
}

/// How a panel by the caret draws what a server wrote.
pub struct TipLook<'a> {
    /// The font code is in: the editor's (a list of families).
    pub code_font: &'a str,
    /// The color of a link.
    pub link: &'a str,
    /// What each stretch of a fenced block that names a language (or
    /// none) is colored, and slanted, as.
    pub fence: &'a dyn Fn(Option<&str>, &str) -> Vec<Paint>,
}

/// What a character of a tip is drawn as.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Drawn {
    code: bool,
    bold: bool,
    italic: bool,
    underline: bool,
    color: Option<String>,
}

/// What a tip's characters are drawn as, before they are written out.
struct Laid {
    characters: Vec<char>,
    drawn: Vec<Drawn>,
    /// Whether lines were left off its end.
    cut: bool,
    /// Lines whose wrapped part is set in: where each starts, and by how
    /// many characters (a list's item, a table's row).
    hangs: Vec<(usize, usize)>,
}

fn lay(text: &str, markdown: bool, max_lines: usize, look: &TipLook<'_>) -> Laid {
    let styled = if markdown {
        crate::markdown::styled(text)
    } else {
        let text = text.trim_matches('\n').to_owned();
        let length = text.chars().count();
        crate::markdown::Styled {
            text,
            runs: vec![crate::markdown::Run {
                start: 0,
                end: length,
                style: crate::markdown::Style::Code,
            }],
        }
    };
    let mut characters: Vec<char> = styled.text.chars().collect();
    let mut cut = false;
    if let Some((at, _)) = characters
        .iter()
        .enumerate()
        .filter(|(_, character)| **character == '\n')
        .nth(max_lines.saturating_sub(1))
    {
        characters.truncate(at);
        cut = true;
    }
    let length = characters.len();
    let mut drawn = vec![Drawn::default(); length];
    let mut each = |start: usize, end: usize, change: &dyn Fn(&mut Drawn)| {
        for one in &mut drawn[start.min(length)..end.min(length)] {
            change(one);
        }
    };
    use crate::markdown::Style;
    let mut hangs = Vec::new();
    // Code first, which other styles are made bold or slanted in.
    let mut runs: Vec<&crate::markdown::Run> = styled.runs.iter().collect();
    runs.sort_by_key(|run| !matches!(run.style, Style::Code | Style::Block(_) | Style::Table));
    for run in runs {
        match &run.style {
            Style::Code | Style::Table => each(run.start, run.end, &|one| one.code = true),
            Style::Block(language) => {
                each(run.start, run.end, &|one| one.code = true);
                let code: String = styled
                    .text
                    .chars()
                    .skip(run.start)
                    .take(run.end - run.start)
                    .collect();
                for paint in (look.fence)(language.as_deref(), &code) {
                    let end = (run.start + paint.end).min(run.end);
                    each(run.start + paint.start, end, &|one| {
                        one.color = Some(paint.color.clone());
                        one.italic |= paint.slanted;
                    });
                }
            }
            Style::Strong | Style::Heading => each(run.start, run.end, &|one| one.bold = true),
            Style::Emphasis => each(run.start, run.end, &|one| one.italic = true),
            Style::Link(_) => each(run.start, run.end, &|one| {
                one.underline = true;
                one.color = Some(look.link.to_owned());
            }),
            Style::Item { mark: at } | Style::WrapsUnder(at) => {
                if *at > 0 && run.start + at < run.end.min(length) {
                    hangs.push((run.start, *at));
                }
            }
        }
    }
    hangs.sort_unstable();
    hangs.dedup_by_key(|(start, _)| *start);
    Laid {
        characters,
        drawn,
        cut,
        hangs,
    }
}

/// The characters `from..to` of a laid tip, in markup.
fn render(laid: &Laid, from: usize, to: usize, look: &TipLook<'_>) -> String {
    let (characters, drawn) = (&laid.characters, &laid.drawn);
    let length = to.min(characters.len());
    let mut out = String::new();
    let mut at = from;
    while at < length {
        let what = &drawn[at];
        let mut end = at + 1;
        while end < length && drawn[end] == *what {
            end += 1;
        }
        let words: String = characters[at..end].iter().collect();
        let mut attributes = String::new();
        if what.code {
            attributes.push_str(&format!(" font_family=\"{}\"", escape(look.code_font)));
        }
        if what.bold {
            attributes.push_str(" weight=\"bold\"");
        }
        if what.italic {
            attributes.push_str(" style=\"italic\"");
        }
        if what.underline {
            attributes.push_str(" underline=\"single\"");
        }
        if let Some(color) = &what.color {
            attributes.push_str(&format!(" foreground=\"{}\"", escape(color)));
        }
        if attributes.is_empty() {
            out.push_str(&escape(&words));
        } else {
            out.push_str(&format!("<span{attributes}>{}</span>", escape(&words)));
        }
        at = end;
    }
    out
}

/// What a server said, in Pango markup, as the Mac's `TipStyle` draws
/// it: Markdown read as the preview reads it (`markdown::styled`), so
/// prose is in the panel's font and code in the editor's, a fenced block
/// colored as the pack its fence names (and slanted where the theme
/// slants a role), lists a line an item, tables set in columns of the
/// editor's font, headings and strong text bold, emphasis slanted, and a
/// link in the link color, underlined. Text that is not Markdown is all
/// code. At most `max_lines` lines are kept.
#[must_use]
pub fn tip_markup(text: &str, markdown: bool, max_lines: usize, look: &TipLook<'_>) -> String {
    let laid = lay(text, markdown, max_lines, look);
    let mut out = render(&laid, 0, laid.characters.len(), look);
    if laid.cut {
        out.push_str("\n\u{2026}");
    }
    out
}

/// A part of a tip as a panel lays it out, a widget each: GTK's labels
/// set no line in from the others, so a line whose wrapped part is set in
/// under its words (a list's item, as the Mac's `TipStyle` sets it with
/// its paragraph's `headIndent`) is a part of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TipPiece {
    /// Lines of markup, drawn as they come.
    Text(String),
    /// One line: `mark` (a bullet, or a table's first columns) and the
    /// rest beside it, which wraps under itself.
    Hanging {
        /// What it is set in by.
        mark: String,
        /// What wraps.
        rest: String,
    },
    /// An empty line between parts.
    Gap,
}

/// What a server said, as `tip_markup` draws it, in parts: the lines
/// that hang (`TipPiece::Hanging`) apart from the rest.
#[must_use]
pub fn tip_pieces(
    text: &str,
    markdown: bool,
    max_lines: usize,
    look: &TipLook<'_>,
) -> Vec<TipPiece> {
    let laid = lay(text, markdown, max_lines, look);
    let length = laid.characters.len();
    let mut pieces = Vec::new();
    // Where the lines not yet written out begin.
    let mut text_from: Option<usize> = None;
    let mut start = 0;
    let mut hangs = laid.hangs.iter().peekable();
    while start <= length {
        let end = laid.characters[start..]
            .iter()
            .position(|c| *c == '\n')
            .map_or(length, |at| start + at);
        while hangs.next_if(|(at, _)| *at < start).is_some() {}
        if let Some((_, mark)) = hangs.next_if(|(at, _)| *at == start)
            && start + mark < end
        {
            if let Some(from) = text_from.take() {
                // Up to the line before, without the line's end.
                pieces.push(TipPiece::Text(render(&laid, from, start - 1, look)));
            }
            pieces.push(TipPiece::Hanging {
                mark: render(&laid, start, start + mark, look),
                rest: render(&laid, start + mark, end, look),
            });
        } else if text_from.is_none() {
            text_from = Some(start);
        }
        start = end + 1;
    }
    if let Some(from) = text_from
        && from < length
    {
        pieces.push(TipPiece::Text(render(&laid, from, length, look)));
    }
    if laid.cut {
        pieces.push(TipPiece::Text("\u{2026}".to_owned()));
    }
    pieces
}

/// `parts`, each a tip or a line of markup in parts, one after another
/// with `blank` empty lines between: lines next to each other are one
/// `Text`.
#[must_use]
pub fn joined_pieces(parts: Vec<Vec<TipPiece>>, blank: usize) -> Vec<TipPiece> {
    let mut out: Vec<TipPiece> = Vec::new();
    for part in parts.into_iter().filter(|part| !part.is_empty()) {
        let mut part = part.into_iter();
        if !out.is_empty() {
            match (out.last_mut(), part.next()) {
                (Some(TipPiece::Text(before)), Some(TipPiece::Text(after))) => {
                    before.push_str(&"\n".repeat(blank + 1));
                    before.push_str(&after);
                }
                (_, Some(first)) => {
                    out.extend(std::iter::repeat_n(TipPiece::Gap, blank));
                    out.push(first);
                }
                (_, None) => {}
            }
        }
        out.extend(part);
    }
    out
}

/// One line of Markdown's text: code spans and strong text marked, the
/// rest escaped.
fn inline(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
        {
            out.push_str(&format!("<tt>{}</tt>", escape(&after[..end])));
            rest = &after[end + 1..];
            continue;
        }
        if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**")
            && end > 0
        {
            out.push_str(&format!("<b>{}</b>", escape(&unescaped(&after[..end]))));
            rest = &after[end + 2..];
            continue;
        }
        let next = rest[1..].find(['`', '*']).map_or(rest.len(), |at| at + 1);
        out.push_str(&escape(&unescaped(&rest[..next])));
        rest = &rest[next..];
    }
    out
}

/// Markdown's text with the backslashes before punctuation taken out.
fn unescaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(next) = chars.peek()
            && next.is_ascii_punctuation()
        {
            out.push(*next);
            chars.next();
            continue;
        }
        out.push(c);
    }
    out
}

/// A path as a list shows it: inside `folder`, its place there; else
/// as it is.
#[must_use]
pub fn shown_path(path: &str, folder: Option<&std::path::Path>) -> String {
    let full = std::path::Path::new(path);
    folder
        .and_then(|folder| full.strip_prefix(folder).ok())
        .map_or_else(|| path.to_owned(), |rest| rest.display().to_string())
}

/// A line of Show Language Servers, as the Mac's `ServerLine`: a server
/// started, or one a language needs that is missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerLine {
    /// Its name.
    pub title: String,
    /// How it stands and the folder it serves, or how to get it.
    pub detail: String,
    /// What choosing it does.
    pub choice: ServerChoice,
}

/// What choosing a line of Show Language Servers does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerChoice {
    /// Starts the server, by its number, again.
    Restart(u64),
    /// Says this: how to get the missing server.
    Install(String),
}

/// What to say of a missing server, in a line: the Mac's
/// `Missing.notice`.
#[must_use]
pub fn missing_notice(name: &str, install: Option<&str>) -> String {
    match install {
        Some(install) => format!("{name} is not installed. To get it: {install}"),
        None => format!("{name} is not installed"),
    }
}

/// How a server is doing, in a word or two; one that crashed says how, in
/// a line. The Mac's `ServerLine.state`.
fn server_state(server: &Value) -> String {
    let why = server
        .get("message")
        .and_then(Value::as_str)
        .and_then(|message| message.lines().find(|line| !line.is_empty()));
    match server.get("state").and_then(Value::as_str).unwrap_or("") {
        "starting" => why.map_or_else(
            || "starting".to_owned(),
            |why| format!("starting again after a crash: {why}"),
        ),
        "running" => server
            .get("progress")
            .and_then(Value::as_str)
            .map_or_else(|| "running".to_owned(), |doing| format!("running: {doing}")),
        "stopped" => "stopped".to_owned(),
        "failed" => why.map_or_else(|| "crashed".to_owned(), |why| format!("crashed: {why}")),
        other => other.to_owned(),
    }
}

/// The lines of `lsp.status`'s answer: the servers started, in the order
/// they were, then the missing ones. A folder in `home` is written from
/// `~`. The Mac's `ServerLine.lines`.
#[must_use]
pub fn server_lines(status: &Value, home: &str) -> Vec<ServerLine> {
    let shown = |root: &str| {
        if root == home {
            "~".to_owned()
        } else if let Some(rest) = root.strip_prefix(home).filter(|rest| rest.starts_with('/')) {
            format!("~{rest}")
        } else {
            root.to_owned()
        }
    };
    let text = |value: &Value, key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let started = status
        .get("servers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|server| ServerLine {
            title: text(server, "name"),
            detail: format!(
                "{}   {}",
                server_state(server),
                shown(&text(server, "root"))
            ),
            choice: ServerChoice::Restart(server.get("id").and_then(Value::as_u64).unwrap_or(0)),
        });
    let missing = status
        .get("missing")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|missing| {
            let name = text(missing, "name");
            let install = missing.get("install").and_then(Value::as_str);
            let how = install.map_or_else(
                || format!(": {} was not found", text(missing, "program")),
                |install| format!(". To get it: {install}"),
            );
            ServerLine {
                title: name.clone(),
                detail: format!("missing, for {}{how}", text(missing, "language")),
                choice: ServerChoice::Install(missing_notice(&name, install)),
            }
        });
    started.chain(missing).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(label: &str, sort: &str) -> CompletionItem {
        CompletionItem {
            label: label.to_owned(),
            insert: label.to_owned(),
            sort: sort.to_owned(),
            ..CompletionItem::default()
        }
    }

    #[test]
    fn answers_read_as_the_engine_writes_them() {
        let hover: Hover =
            read(&json!({"text": "x: int", "markdown": true, "span": null})).unwrap();
        assert_eq!(hover.text, "x: int");
        assert!(read::<Hover>(&Value::Null).is_none());
        let places = locations(&json!({"locations": [
            {"path": "/a.py", "line": 3, "column": 4, "end_line": 3, "end_column": 7,
             "text": "def run():", "text_column": 4}
        ]}));
        assert_eq!(places[0].span.line, 3);
        assert_eq!(places[0].text.as_deref(), Some("def run():"));
        let list: Completions = read(&json!({"items": [
            {"label": "print", "kind": "function", "detail": null, "documentation": null,
             "markdown": false, "insert": "print", "replace": null, "sort": "a",
             "filter": "print", "extra": [], "preselect": false}
        ], "incomplete": false}))
        .unwrap();
        assert_eq!(list.items[0].insert, "print");
        let help: SignatureHelp = read(&json!({"signatures": [
            {"label": "f(a, b)", "documentation": null, "parameters": [[2, 3], [5, 6]]}
        ], "active": 0, "active_parameter": 1}))
        .unwrap();
        assert_eq!(help.signatures[0].parameters[1], (5, 6));
    }

    #[test]
    fn actions_that_can_be_done_come_with_the_preferred_first() {
        let actions = code_actions(&json!({"actions": [
            {"title": "a", "preferred": false, "server": 1},
            {"title": "b", "preferred": false, "disabled": "no", "server": 1},
            {"title": "c", "preferred": true, "server": 1},
        ]}));
        let titles: Vec<&str> = actions.iter().map(|a| a.title.as_str()).collect();
        assert_eq!(titles, ["c", "a"]);
    }

    #[test]
    fn problems_go_worst_first_and_files_with_errors_first() {
        let files = problems(&json!({"files": [
            {"path": "/b.py", "errors": 0, "warnings": 1, "diagnostics": [
                {"line": 1, "column": 0, "end_line": 1, "end_column": 1,
                 "severity": "warning", "message": "w", "source": null, "code": null}]},
            {"path": "/a.py", "errors": 1, "warnings": 1, "diagnostics": [
                {"line": 1, "column": 0, "end_line": 1, "end_column": 1,
                 "severity": "warning", "message": "w", "source": null, "code": null},
                {"line": 9, "column": 0, "end_line": 9, "end_column": 1,
                 "severity": "error", "message": "e", "source": "pyright", "code": null}]},
        ]}));
        assert_eq!(files[0].path, "/a.py");
        assert_eq!(files[0].diagnostics[0].message, "e");
        assert_eq!(files[0].diagnostics[0].said(), "pyright: e");
        assert_eq!(files[1].path, "/b.py");
    }

    fn at(line: u64, column: u64) -> Diagnostic {
        Diagnostic {
            span: Span {
                line,
                column,
                end_line: line,
                end_column: column + 1,
            },
            severity: "error".to_owned(),
            message: format!("{line}:{column}"),
            ..Diagnostic::default()
        }
    }

    #[test]
    fn the_next_problem_goes_round() {
        let all = [at(5, 0), at(1, 2), at(9, 4)];
        let next = |caret, forward| next_problem(&all, caret, forward).map(|d| d.span.line);
        assert_eq!(next((0, 0), true), Some(1));
        assert_eq!(next((1, 2), true), Some(5));
        assert_eq!(next((9, 4), true), Some(1));
        assert_eq!(next((5, 0), false), Some(1));
        assert_eq!(next((0, 0), false), Some(9));
        assert_eq!(next_problem(&[], (0, 0), true), None);
    }

    #[test]
    fn a_name_starts_after_what_is_not_one() {
        assert_eq!(word_start("    foo.bar", 11), 8);
        assert_eq!(word_start("    foo.bar", 7), 4);
        assert_eq!(word_start("x = ", 4), 4);
        assert_eq!(word_start("snake_case", 5), 0);
        // UTF-16: the emoji is two units.
        assert_eq!(word_start("\u{1F600}.ab", 5), 3);
        assert_eq!(slice_units("\u{1F600}.ab", 3, 5), "ab");
    }

    #[test]
    fn typing_asks_for_what_fits() {
        let t = Triggers::default();
        assert_eq!(typed(".", 0, 2, &t), Some(Typed::Complete(true)));
        assert_eq!(typed("a", 1, 2, &t), None);
        assert_eq!(typed("b", 2, 2, &t), Some(Typed::Complete(false)));
        assert_eq!(typed("(", 0, 2, &t), Some(Typed::Signature));
        assert_eq!(typed(",", 0, 2, &t), Some(Typed::Signature));
        assert_eq!(typed(")", 0, 2, &t), Some(Typed::CloseSignature));
        assert_eq!(typed(" ", 0, 2, &t), None);
        assert_eq!(typed("ab", 2, 2, &t), None);
        let said: Triggers =
            read(&json!({"completion": [".", ":"], "signature": ["("], "signature_again": []}))
                .unwrap();
        assert_eq!(typed(":", 0, 2, &said), Some(Typed::Complete(true)));
        assert_eq!(typed(",", 0, 2, &said), None);
    }

    #[test]
    fn completions_narrow_with_what_was_typed() {
        let items = [
            item("print", "b"),
            item("property", "a"),
            item("sprint", "c"),
            item("len", "d"),
        ];
        let labels = |typed: &str| -> Vec<&str> {
            rank(&items, typed)
                .into_iter()
                .map(|i| items[i].label.as_str())
                .collect()
        };
        assert_eq!(labels(""), ["property", "print", "sprint", "len"]);
        assert_eq!(labels("pri")[0], "print");
        assert!(!labels("pri").contains(&"len"));
        assert_eq!(labels("le"), ["len"]);
    }

    #[test]
    fn the_server_s_pick_comes_first_among_equals() {
        let mut picked = item("b", "z");
        picked.preselect = true;
        let items = [item("a", "a"), picked];
        assert_eq!(rank(&items, ""), [1, 0]);
    }

    #[test]
    fn a_signature_picks_out_its_parameter() {
        let signature = Signature {
            label: "f(a: int, b: str)".to_owned(),
            documentation: None,
            parameters: vec![(2, 8), (10, 16)],
        };
        assert_eq!(
            signature_parts(&signature, Some(1)),
            ("f(a: int, ".to_owned(), "b: str".to_owned(), ")".to_owned())
        );
        assert_eq!(signature_parts(&signature, None).0, signature.label);
        assert_eq!(signature_parts(&signature, Some(7)).1, "");
    }

    #[test]
    fn a_tip_is_drawn_as_the_mac_draws_it() {
        let fence = |language: Option<&str>, code: &str| {
            assert_eq!(language, Some("rust"));
            assert_eq!(code, "fn f(x: u8)");
            vec![
                Paint {
                    start: 0,
                    end: 2,
                    color: "#ff0000".to_owned(),
                    slanted: false,
                },
                Paint {
                    start: 5,
                    end: 6,
                    color: "#00ff00".to_owned(),
                    slanted: true,
                },
            ]
        };
        let look = TipLook {
            code_font: "Mono",
            link: "#0000ff",
            fence: &fence,
        };
        let text = "```rust\nfn f(x: u8)\n```\n\nSee **this** and `that`:\n\n- one\n- two\n\n| a | b |\n|---|---|\n| 1 | 22 |\n\n[home](https://x.org)";
        let markup = tip_markup(text, true, 20, &look);
        assert!(
            markup.starts_with(
                "<span font_family=\"Mono\" foreground=\"#ff0000\">fn</span><span font_family=\"Mono\"> f(</span><span font_family=\"Mono\" style=\"italic\" foreground=\"#00ff00\">x</span>"
            ),
            "{markup}"
        );
        assert!(
            markup.contains(
                "See <span weight=\"bold\">this</span> and <span font_family=\"Mono\">that</span>:"
            ),
            "{markup}"
        );
        assert!(
            markup.contains("\u{2022} one\n"),
            "a list's items are a line each: {markup}"
        );
        assert!(
            markup.contains(
                "<span font_family=\"Mono\" weight=\"bold\">a  b</span>\n<span font_family=\"Mono\">1  22</span>"
            ),
            "a table is set in columns of the editor's font: {markup}"
        );
        assert!(
            markup.ends_with("<span underline=\"single\" foreground=\"#0000ff\">home</span>"),
            "{markup}"
        );
        // Plain text is all code, escaped; and cut to its lines.
        let plain = tip_markup("a < b\nc\nd", false, 2, &look);
        assert_eq!(
            plain,
            "<span font_family=\"Mono\">a &lt; b\nc</span>\n\u{2026}"
        );
    }

    #[test]
    fn a_list_s_items_hang_under_their_words() {
        let fence = |_: Option<&str>, _: &str| Vec::new();
        let look = TipLook {
            code_font: "Mono",
            link: "#0000ff",
            fence: &fence,
        };
        let text =
            "Takes:\n\n- **one** thing\n- two\n\nThen `x`.\n\n| a | b |\n|---|---|\n| 1 | 22 |";
        let pieces = tip_pieces(text, true, 20, &look);
        assert_eq!(
            pieces,
            vec![
                TipPiece::Text("Takes:\n".to_owned()),
                TipPiece::Hanging {
                    mark: "\u{2022} ".to_owned(),
                    rest: "<span weight=\"bold\">one</span> thing".to_owned(),
                },
                TipPiece::Hanging {
                    mark: "\u{2022} ".to_owned(),
                    rest: "two".to_owned(),
                },
                TipPiece::Text("\nThen <span font_family=\"Mono\">x</span>.\n".to_owned()),
                TipPiece::Hanging {
                    mark: "<span font_family=\"Mono\" weight=\"bold\">a  </span>".to_owned(),
                    rest: "<span font_family=\"Mono\" weight=\"bold\">b</span>".to_owned(),
                },
                TipPiece::Hanging {
                    mark: "<span font_family=\"Mono\">1  </span>".to_owned(),
                    rest: "<span font_family=\"Mono\">22</span>".to_owned(),
                },
            ],
        );
        // Nothing hangs in plain text, which is cut as the markup is.
        assert_eq!(
            tip_pieces("a\nb\nc", false, 2, &look),
            vec![
                TipPiece::Text("<span font_family=\"Mono\">a\nb</span>".to_owned()),
                TipPiece::Text("\u{2026}".to_owned()),
            ]
        );
    }

    #[test]
    fn parts_are_joined_with_empty_lines_between() {
        let text = |s: &str| TipPiece::Text(s.to_owned());
        let hang = TipPiece::Hanging {
            mark: "- ".to_owned(),
            rest: "x".to_owned(),
        };
        assert_eq!(
            joined_pieces(
                vec![vec![text("a")], vec![], vec![text("b"), hang.clone()]],
                1
            ),
            vec![text("a\n\nb"), hang.clone()]
        );
        assert_eq!(
            joined_pieces(vec![vec![hang.clone()], vec![text("b")]], 1),
            vec![hang.clone(), TipPiece::Gap, text("b")]
        );
        assert_eq!(
            joined_pieces(vec![vec![text("a")], vec![hang.clone()]], 0),
            vec![text("a"), hang]
        );
    }

    #[test]
    fn servers_are_listed_as_the_mac_lists_them() {
        let status = json!({
            "servers": [
                {"id": 3, "name": "pyright", "state": "running", "root": "/home/me/proj", "progress": "indexing"},
                {"id": 4, "name": "gopls", "state": "failed", "root": "/srv/go", "message": "\nbad flag\nmore"},
                {"id": 5, "name": "clangd", "state": "starting", "root": "/home/me"},
            ],
            "missing": [
                {"name": "rust-analyzer", "language": "rust", "program": "rust-analyzer", "install": "rustup component add rust-analyzer"},
                {"name": "zls", "language": "zig", "program": "zls", "install": null},
            ],
        });
        let lines = server_lines(&status, "/home/me");
        let shown: Vec<(&str, &str)> = lines
            .iter()
            .map(|line| (line.title.as_str(), line.detail.as_str()))
            .collect();
        assert_eq!(
            shown,
            vec![
                ("pyright", "running: indexing   ~/proj"),
                ("gopls", "crashed: bad flag   /srv/go"),
                ("clangd", "starting   ~"),
                (
                    "rust-analyzer",
                    "missing, for rust. To get it: rustup component add rust-analyzer"
                ),
                ("zls", "missing, for zig: zls was not found"),
            ]
        );
        assert_eq!(lines[1].choice, ServerChoice::Restart(4));
        assert_eq!(
            lines[3].choice,
            ServerChoice::Install(
                "rust-analyzer is not installed. To get it: rustup component add rust-analyzer"
                    .to_owned()
            )
        );
        assert_eq!(
            lines[4].choice,
            ServerChoice::Install("zls is not installed".to_owned())
        );
        assert!(server_lines(&json!({}), "/home/me").is_empty());
    }

    #[test]
    fn markdown_becomes_markup() {
        let text =
            "```python\ndef f(x: int) -> str\n```\n---\n# Head\nUse `x` **now** \\_ok\\_ & <go>";
        assert_eq!(
            markup(text, true, 20),
            "<tt>def f(x: int) -&gt; str</tt>\n\n<b>Head</b>\nUse <tt>x</tt> <b>now</b> _ok_ &amp; &lt;go&gt;"
        );
        assert_eq!(markup("a < b", false, 20), "a &lt; b");
        assert_eq!(markup("1\n2\n3", false, 2), "1\n2\n\u{2026}");
        assert_eq!(markup("a\n\n\n\nb\n\n", false, 20), "a\n\nb");
    }

    #[test]
    fn paths_show_inside_the_folder() {
        let folder = std::path::Path::new("/home/me/proj");
        assert_eq!(
            shown_path("/home/me/proj/src/a.py", Some(folder)),
            "src/a.py"
        );
        assert_eq!(shown_path("/usr/lib/x.py", Some(folder)), "/usr/lib/x.py");
    }
}
