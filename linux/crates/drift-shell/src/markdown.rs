//! Toggle Markdown Preview: a Markdown file drawn as what it says, in a
//! tab of its own beside the file. The Mac's `MarkdownPreview`
//! (Sources/DriftCore/MarkdownPreview.swift) and the Markdown reading it
//! shares with a hover (`HoverText.mapped` and `MarkdownLine` in
//! Sources/DriftCore/Markdown.swift), in Rust.
//!
//! Enough of CommonMark for what people write in a README, and no more: a
//! paragraph's lines are joined, for the view to wrap; a list's items are
//! a line each; a table is set in columns; a fenced block is kept as it
//! is; and of HTML only a few entities are read.
//!
//! Offsets here are in characters (`char`s), which is what GTK's text
//! buffers count in; the Mac counts UTF-16 units, as AppKit does.

use crate::panes::{Direction, Pane, PaneLayout};

/// The language pack whose documents are previewed.
pub const LANGUAGE: &str = "markdown";

/// Whether a document in `language` has a preview.
pub fn previews(language: Option<&str>) -> bool {
    language == Some(LANGUAGE)
}

/// What the tab of a preview of the file called `name` says.
pub fn title(name: &str) -> String {
    format!("Preview: {name}")
}

// MARK: Its tab's number

/// A pane holds tabs by number. A document's number is the engine's; a
/// preview's is from a range of its own, which starts here, far past any
/// the engine gives.
pub const FIRST_NUMBER: u64 = 1 << 62;

/// Whether `number` is a preview's, not a document's.
pub fn is_preview_number(number: u64) -> bool {
    number >= FIRST_NUMBER
}

// MARK: The key

/// What the key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    /// Opens a preview of the file with the keyboard.
    Open,
    /// Closes the preview numbered so.
    Close(u64),
    /// Nothing: the file is not Markdown.
    Nothing,
}

/// What the key does: in a preview, it closes that preview; in a file that
/// has one, it closes it; in a Markdown file that has none, it opens one.
/// `focused_preview` is the preview with the keyboard, if one has it;
/// `language` is that of the file with the keyboard otherwise; `existing`
/// that file's preview, if it has one.
pub fn toggle(
    focused_preview: Option<u64>,
    language: Option<&str>,
    existing: Option<u64>,
) -> Toggle {
    if let Some(preview) = focused_preview {
        return Toggle::Close(preview);
    }
    if let Some(preview) = existing {
        return Toggle::Close(preview);
    }
    if previews(language) {
        Toggle::Open
    } else {
        Toggle::Nothing
    }
}

// MARK: Where it goes

/// Where a new preview goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// Into a pane there is.
    Pane(Pane),
    /// Into a new pane, made on the right of the file's.
    SplitRight,
}

/// Where a preview of the file in `source` goes: into the pane on its
/// right, or a new one made there. In a window as split as it gets, into
/// the pane on its left, below, or above it, or else any other.
pub fn placement(source: Pane, layout: &PaneLayout) -> Placement {
    if let Some(right) = layout.neighbor(source, Direction::Right) {
        return Placement::Pane(right);
    }
    if layout.panes().len() < PaneLayout::MAXIMUM_PANES {
        return Placement::SplitRight;
    }
    for direction in [Direction::Left, Direction::Down, Direction::Up] {
        if let Some(beside) = layout.neighbor(source, direction) {
            return Placement::Pane(beside);
        }
    }
    layout
        .panes()
        .into_iter()
        .find(|pane| *pane != source)
        .map_or(Placement::SplitRight, Placement::Pane)
}

// MARK: A fenced block's colors

/// A language pack, by its name, and the other names it answers to (an
/// alias, an extension, a modeline's name), as `syntax.languages` gives
/// them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageNames {
    /// The pack's own name.
    pub name: String,
    /// What else it answers to.
    pub names: Vec<String>,
}

/// The usual short names of languages, and the pack each is.
const FENCE_NAMES: [(&str, &str); 18] = [
    ("py", "python"),
    ("python3", "python"),
    ("js", "javascript"),
    ("jsx", "javascript"),
    ("mjs", "javascript"),
    ("ts", "typescript"),
    ("rs", "rust"),
    ("sh", "bash"),
    ("shell", "bash"),
    ("zsh", "bash"),
    ("golang", "go"),
    ("yml", "yaml"),
    ("md", "markdown"),
    ("jsonc", "json"),
    ("docker", "dockerfile"),
    ("makefile", "make"),
    ("h", "c"),
    ("html5", "html"),
];

/// The language pack a fence that names `language` is colored as, among
/// `languages`, in any case: a pack's own name first, then the first pack
/// that answers to the name, then the usual short names. `None` for a fence
/// that names no language, or one no pack is.
pub fn pack_for_fence(language: Option<&str>, languages: &[LanguageNames]) -> Option<String> {
    let name = language?.to_lowercase();
    if name.is_empty() {
        return None;
    }
    if let Some(own) = languages
        .iter()
        .find(|pack| pack.name.to_lowercase() == name)
    {
        return Some(own.name.clone());
    }
    if let Some(answers) = languages
        .iter()
        .find(|pack| pack.names.iter().any(|other| other.to_lowercase() == name))
    {
        return Some(answers.name.clone());
    }
    let short = FENCE_NAMES
        .iter()
        .find(|(short, _)| *short == name)
        .map(|(_, pack)| *pack)?;
    languages
        .iter()
        .find(|pack| pack.name == short)
        .map(|pack| pack.name.clone())
}

// MARK: What it draws

/// What a stretch of the text is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Style {
    /// Bold.
    Strong,
    /// Italic.
    Emphasis,
    /// Code in a line.
    Code,
    /// A heading.
    Heading,
    /// A link to a web page. A link to anything else is its text.
    Link(String),
    /// A fenced block of code, in the language its fence names if it
    /// names one.
    Block(Option<String>),
    /// An item of a list, all of its line: `mark` is how much of the line
    /// is the space it is set in by and its bullet or number. What wraps
    /// is set in under its words.
    Item {
        /// Characters before the item's words.
        mark: usize,
    },
    /// A row of a table: its cells padded with spaces to the width of
    /// their columns, so drawn in a font whose letters are all one width.
    Table,
    /// What wraps of the line is set in under the character `at` from the
    /// line's start: a table's row wraps under its last column.
    WrapsUnder(usize),
}

/// A stretch of the text, in characters, and what it is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Run {
    /// Where it starts.
    pub start: usize,
    /// Where it ends, past its last character.
    pub end: usize,
    /// What it is.
    pub style: Style,
}

impl Run {
    fn new(start: usize, end: usize, style: Style) -> Self {
        Self { start, end, style }
    }

    fn shifted(&self, by: usize) -> Self {
        Self::new(self.start + by, self.end + by, self.style.clone())
    }
}

/// Text with what each stretch of it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Styled {
    /// What is shown.
    pub text: String,
    /// What each stretch is, in the order they start. Stretches may
    /// overlap: a word may be bold and a link.
    pub runs: Vec<Run>,
}

/// A line of the file, counted from zero, and where what it starts begins
/// in the preview's text, in characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    /// The file's line.
    pub line: usize,
    /// Where it is in what is shown.
    pub offset: usize,
}

/// Where each line of a Markdown file is in its preview: a mark for every
/// line that starts something the preview shows (a heading, a paragraph, an
/// item of a list, a row of a table, a line of a fenced block, a quote),
/// and one for the end. Lines between two marks are between their places:
/// a paragraph's later lines are joined to its first, and an empty line or
/// a fence's own line shows nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceMap {
    /// In the order of their lines, which is also that of their offsets.
    /// The first is line zero's; the last is past the file's last line, at
    /// the end of the text.
    pub marks: Vec<Mark>,
}

impl SourceMap {
    /// Where a place `line` lines down the file is (a fraction is part of
    /// the way through a line): the marks it is between, and how far from
    /// the first toward the second, from zero to one. Past the last mark,
    /// the last twice and zero.
    pub fn place(&self, line: f64) -> Option<(Mark, Mark, f64)> {
        let first = *self.marks.first()?;
        let last = *self.marks.last()?;
        if line <= first.line as f64 {
            return Some((first, first, 0.0));
        }
        if line >= last.line as f64 {
            return Some((last, last, 0.0));
        }
        // The last mark at or above the line.
        let low = self
            .marks
            .partition_point(|mark| mark.line as f64 <= line)
            .saturating_sub(1);
        let from = self.marks[low];
        let to = self.marks[(low + 1).min(self.marks.len() - 1)];
        let span = to.line as f64 - from.line as f64;
        let fraction = if span > 0.0 {
            (line - from.line as f64) / span
        } else {
            0.0
        };
        Some((from, to, fraction))
    }

    /// The offset in the preview's text of the place `line` lines down the
    /// file, between the marks either side of it.
    pub fn offset(&self, line: f64) -> f64 {
        self.place(line).map_or(0.0, |(from, to, fraction)| {
            from.offset as f64 + fraction * (to.offset as f64 - from.offset as f64)
        })
    }
}

/// `text` as the preview draws it.
pub fn styled(text: &str) -> Styled {
    render(text).0
}

/// `text` as the preview draws it, and where in what it draws each line of
/// `text` is: what keeps a preview at the place its file is scrolled to.
pub fn render(text: &str) -> (Styled, SourceMap) {
    let all: Vec<&str> = text.split('\n').collect();
    let mut kept = Kept::default();
    read(&all, &mut kept);
    let Kept {
        mut lines,
        mut from,
    } = kept;
    while lines.last().is_some_and(|line| line.text.is_empty()) {
        lines.pop();
        from.pop();
    }
    if let Some(first) = lines.first_mut() {
        // Only space at its start can be left: the rest moves back.
        let trimmed = first.text.trim_start().to_owned();
        let shift = first.text.chars().count() - trimmed.chars().count();
        let length = trimmed.chars().count();
        let runs = first
            .runs
            .iter()
            .map(|run| {
                Run::new(
                    run.start.saturating_sub(shift),
                    run.end.saturating_sub(shift),
                    run.style.clone(),
                )
            })
            .collect::<Vec<_>>();
        *first = Line {
            text: trimmed,
            runs: clip(runs, length),
        };
    }
    let styled = join(&lines);
    let mut marks: Vec<Mark> = Vec::new();
    let mut offset = 0;
    for (line, source) in lines.iter().zip(&from) {
        if let Some(source) = *source
            && marks.last().is_none_or(|last| source > last.line)
        {
            marks.push(Mark {
                line: source,
                offset,
            });
        }
        offset += line.text.chars().count() + 1;
    }
    if marks.first().is_none_or(|first| first.line > 0) {
        marks.insert(0, Mark { line: 0, offset: 0 });
    }
    // The end of the text is the end of what is shown.
    let last = marks.last().map_or(0, |mark| mark.line);
    marks.push(Mark {
        line: all.len().max(last + 1),
        offset: styled.text.chars().count(),
    });
    (styled, SourceMap { marks })
}

/// A line to show, and what each stretch of it is.
#[derive(Debug, Clone, Default)]
struct Line {
    text: String,
    runs: Vec<Run>,
}

/// The lines kept so far, and the line of the file each was read from,
/// where it starts one.
#[derive(Default)]
struct Kept {
    lines: Vec<Line>,
    from: Vec<Option<usize>>,
}

impl Kept {
    /// Keeps a line: the space at its end goes, and what was styled with
    /// it; and an empty line after an empty line is not kept.
    fn keep(&mut self, said: Line, source: Option<usize>) {
        let ended = said.text.trim_end().to_owned();
        if ended.is_empty() && self.lines.last().is_none_or(|last| last.text.is_empty()) {
            return;
        }
        let length = ended.chars().count();
        self.lines.push(Line {
            text: ended,
            runs: clip(said.runs, length),
        });
        self.from.push(source);
    }
}

/// The paragraph or item being read: what it is shown behind, its lines so
/// far, and the line it starts on.
struct Open {
    mark: String,
    is_item: bool,
    parts: Vec<String>,
    line: usize,
}

fn close(open: &mut Option<Open>, kept: &mut Kept) {
    let Some(said) = open.take() else {
        return;
    };
    let (text, runs) = inlined(&said.parts.join(" "));
    let units = said.mark.chars().count();
    let mut all: Vec<Run> = runs.iter().map(|run| run.shifted(units)).collect();
    let whole = format!("{}{text}", said.mark);
    if said.is_item {
        all.insert(
            0,
            Run::new(0, whole.chars().count(), Style::Item { mark: units }),
        );
    }
    kept.keep(
        Line {
            text: whole,
            runs: all,
        },
        Some(said.line),
    );
}

/// Adds `line` to what is being read, and ends that there if the line says
/// to: with two spaces at its end, or a backslash.
fn add(line: &str, open: &mut Option<Open>, kept: &mut Kept) {
    let mut part = line.trim().to_owned();
    let mut ends = line.ends_with("  ");
    if part.ends_with('\\') {
        part.pop();
        ends = true;
    }
    if let Some(open) = open.as_mut() {
        open.parts.push(part);
    }
    if ends {
        close(open, kept);
    }
}

/// Reads the lines of a file as Markdown, a block at a time, and keeps each
/// line there is to show: a fenced block's lines as they are; a heading; a
/// paragraph, its lines joined into one for the view to wrap; each item of
/// a list, likewise; and each row of a table.
fn read(all: &[&str], kept: &mut Kept) {
    let mut fence: Option<(String, Option<String>)> = None;
    let mut open: Option<Open> = None;
    let mut index = 0;
    while index < all.len() {
        let line = all[index];
        let number = index;
        index += 1;
        let trimmed = line.trim();
        if let Some((mark, language)) = &fence {
            let first = mark.chars().next().unwrap_or('`');
            if trimmed.starts_with(mark.as_str()) && trimmed.chars().all(|c| c == first) {
                fence = None;
            } else {
                let length = line.chars().count();
                let runs = if line.is_empty() {
                    Vec::new()
                } else {
                    vec![Run::new(0, length, Style::Block(language.clone()))]
                };
                kept.keep(
                    Line {
                        text: line.to_owned(),
                        runs,
                    },
                    Some(number),
                );
            }
        } else if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            close(&mut open, kept);
            let first = trimmed.chars().next().unwrap_or('`');
            let mark: String = trimmed.chars().take_while(|c| *c == first).collect();
            let language = trimmed[mark.len()..]
                .split(' ')
                .find(|word| !word.is_empty())
                .map(str::to_owned);
            fence = Some((mark, language));
        } else if trimmed.is_empty() {
            close(&mut open, kept);
            kept.keep(Line::default(), Some(number));
        } else if is_rule(trimmed) || is_heading(trimmed) {
            close(&mut open, kept);
            kept.keep(read_line(line), Some(number));
        } else if let Some((mark, rest)) = item(line) {
            close(&mut open, kept);
            open = Some(Open {
                mark,
                is_item: true,
                parts: Vec::new(),
                line: number,
            });
            add(&rest, &mut open, kept);
        } else if let Some(heading) = cells(line)
            && index < all.len()
            && let Some(sides) = sides(all[index])
            && sides.len() == heading.len()
        {
            close(&mut open, kept);
            index += 1;
            let mut rows = vec![heading];
            let mut from = vec![number];
            while index < all.len() {
                let Some(row) = cells(all[index]) else {
                    break;
                };
                rows.push(row);
                from.push(index);
                index += 1;
            }
            for (row, source) in table(&rows, &sides).into_iter().zip(from) {
                kept.keep(row, Some(source));
            }
        } else {
            if open.is_none() {
                open = Some(Open {
                    mark: String::new(),
                    is_item: false,
                    parts: Vec::new(),
                    line: number,
                });
            }
            add(line, &mut open, kept);
        }
    }
    close(&mut open, kept);
}

/// Which side of its column a table's cells are set to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Center,
}

/// The rows of a table as lines: each cell read, and padded with spaces to
/// the width of its column on the side away from the one its column is set
/// to; two spaces between columns; the first row, its heading, bold. A row
/// with too few cells has empty ones, and one with too many loses the rest.
fn table(rows: &[Vec<String>], sides: &[Side]) -> Vec<Line> {
    let read: Vec<Vec<(String, Vec<Run>)>> = rows
        .iter()
        .map(|row| {
            (0..sides.len())
                .map(|column| inlined(row.get(column).map_or("", String::as_str)))
                .collect()
        })
        .collect();
    let widths: Vec<usize> = (0..sides.len())
        .map(|column| {
            read.iter()
                .map(|row| row[column].0.chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    read.iter()
        .enumerate()
        .map(|(number, row)| {
            let mut text = String::new();
            let mut length = 0;
            let mut runs = Vec::new();
            let mut last_column = 0;
            for (column, (cell, cell_runs)) in row.iter().enumerate() {
                if column > 0 {
                    text.push_str("  ");
                    length += 2;
                }
                last_column = length;
                let count = cell.chars().count();
                let spare = widths[column] - count;
                let before = match sides[column] {
                    Side::Left => 0,
                    Side::Right => spare,
                    Side::Center => spare / 2,
                };
                text.push_str(&" ".repeat(before));
                length += before;
                runs.extend(cell_runs.iter().map(|run| run.shifted(length)));
                text.push_str(cell);
                text.push_str(&" ".repeat(spare - before));
                length += count + spare - before;
            }
            let mut row = vec![Run::new(0, length, Style::Table)];
            if last_column > 0 && length > 0 {
                row.push(Run::new(0, length, Style::WrapsUnder(last_column)));
            }
            if number == 0 {
                row.push(Run::new(0, length, Style::Strong));
            }
            row.extend(runs);
            Line { text, runs: row }
        })
        .collect()
}

/// `runs`, cut to the first `length` characters, and those with nothing
/// left gone.
fn clip(runs: Vec<Run>, length: usize) -> Vec<Run> {
    runs.into_iter()
        .filter_map(|run| {
            let (start, end) = (run.start.min(length), run.end.min(length));
            (start < end).then(|| Run::new(start, end, run.style))
        })
        .collect()
}

/// Lines as one text, a line break after each but the last. A block of
/// code is one run, over the breaks between its lines.
fn join(lines: &[Line]) -> Styled {
    let mut text = String::new();
    let mut length = 0;
    let mut runs: Vec<Run> = Vec::new();
    for (number, line) in lines.iter().enumerate() {
        if number > 0 {
            text.push('\n');
            length += 1;
        }
        for run in &line.runs {
            let moved = run.shifted(length);
            let joins = matches!(run.style, Style::Block(_))
                && runs
                    .iter()
                    .rposition(|kept| kept.style == run.style)
                    .filter(|last| only_breaks(&text, runs[*last].end, moved.start))
                    .inspect(|last| runs[*last].end = moved.end)
                    .is_some();
            if !joins {
                runs.push(moved);
            }
        }
        text.push_str(&line.text);
        length += line.text.chars().count();
    }
    runs.sort_by_key(|run| run.start);
    Styled { text, runs }
}

/// Whether `text` holds only line breaks between two places in it.
fn only_breaks(text: &str, start: usize, end: usize) -> bool {
    start <= end
        && text
            .chars()
            .skip(start)
            .take(end - start)
            .all(|c| c == '\n')
        && text.chars().count() >= end
}

// MARK: One line

/// The schemes a link may have to be one: what opens in a browser or a mail
/// program. A `file:` link is its text alone.
const LINK_SCHEMES: [&str; 3] = ["http", "https", "mailto"];

/// The few of HTML's entities people write, as what they stand for. A space
/// that does not break is a space here.
const ENTITIES: [(&str, &str); 6] = [
    ("&nbsp;", " "),
    ("&lt;", "<"),
    ("&gt;", ">"),
    ("&amp;", "&"),
    ("&quot;", "\""),
    ("&#39;", "'"),
];

/// A piece of a line as it is read: text with its styles, or a run of stars
/// or underscores that may yet open or close emphasis.
#[derive(Debug, Clone, Default)]
struct Piece {
    text: String,
    styles: Vec<Style>,
    delimiter: Option<Delimiter>,
}

#[derive(Debug, Clone, Copy)]
struct Delimiter {
    mark: char,
    /// How many of it are left over: those that mark nothing are text.
    count: usize,
    can_open: bool,
    can_close: bool,
}

/// A heading or a rule as text and runs, the runs from its own start.
fn read_line(line: &str) -> Line {
    let trimmed = line.trim();
    // A rule is an empty line.
    if is_rule(trimmed) {
        return Line::default();
    }
    let mut body = line.to_owned();
    let mut heading = false;
    if trimmed.starts_with('#') {
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        let rest = &trimmed[hashes..];
        if hashes <= 6 && (rest.is_empty() || rest.starts_with(' ')) {
            body = rest.trim().to_owned();
            heading = true;
        }
    }
    let (text, mut runs) = inlined(&body);
    if heading && !text.is_empty() {
        runs.insert(0, Run::new(0, text.chars().count(), Style::Heading));
    }
    Line { text, runs }
}

/// Whether `trimmed`, a line without the space around it, is a rule: three
/// or more of one mark and nothing else.
fn is_rule(trimmed: &str) -> bool {
    let Some(mark) = trimmed.chars().next() else {
        return false;
    };
    trimmed.chars().count() >= 3
        && "-*_".contains(mark)
        && trimmed.chars().all(|c| c == mark || c == ' ')
        && trimmed.chars().filter(|c| *c == mark).count() >= 3
}

/// Whether `trimmed` is a heading: up to six hashes, and a space before
/// anything else.
fn is_heading(trimmed: &str) -> bool {
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    let rest = &trimmed[hashes..];
    (1..=6).contains(&hashes) && (rest.is_empty() || rest.starts_with(' '))
}

/// What is in a line, read: its text without its marks, and what each
/// stretch of it is. Not a heading or a rule, whatever it starts with: for
/// a paragraph, an item of a list, a cell.
fn inlined(body: &str) -> (String, Vec<Run>) {
    flatten(inline(&body.chars().collect::<Vec<_>>()))
}

/// `line` as an item of a list, if it starts one: what it is shown behind
/// (the space it is set in by, two for each list it is inside, and a bullet
/// or its own number), and the rest of it.
fn item(line: &str) -> Option<(String, String)> {
    let indent = line.chars().take_while(|c| *c == ' ').count();
    let body = &line[indent..];
    let first = body.chars().next()?;
    let (mark, rest) = if "-*+".contains(first) {
        ("\u{2022}".to_owned(), &body[first.len_utf8()..])
    } else {
        let digits = body.chars().take_while(char::is_ascii_digit).count();
        let after = &body[digits..];
        let end = after.chars().next()?;
        if !(1..=9).contains(&digits) || (end != '.' && end != ')') {
            return None;
        }
        (format!("{}{end}", &body[..digits]), &after[1..])
    };
    // A mark is followed by a space, and then by something.
    if !rest.starts_with(' ') {
        return None;
    }
    let said = rest.trim();
    if said.is_empty() {
        return None;
    }
    Some((
        format!("{}{mark} ", "  ".repeat((indent / 2).min(6))),
        said.to_owned(),
    ))
}

/// The cells of `line` as a row of a table: what is between its bars, a
/// bar at either edge being the edge. A bar that is escaped or in code is
/// in a cell. `None` for a line with no bar in it.
fn cells(line: &str) -> Option<Vec<String>> {
    let mut cells: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut in_code = false;
    let mut found = false;
    let mut characters = line.trim().chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\\' if characters.peek() == Some(&'|') => {
                // The bar is the cell's; outside code it stays escaped,
                // for whatever reads the cell.
                cell.push_str(if in_code { "|" } else { "\\|" });
                characters.next();
            }
            '`' => {
                in_code = !in_code;
                cell.push(character);
            }
            '|' if !in_code => {
                found = true;
                cells.push(std::mem::take(&mut cell));
            }
            _ => cell.push(character),
        }
    }
    cells.push(cell);
    if !found {
        return None;
    }
    if cells.first().is_some_and(|first| first.trim().is_empty()) {
        cells.remove(0);
    }
    if cells.last().is_some_and(|last| last.trim().is_empty()) {
        cells.pop();
    }
    Some(cells.iter().map(|cell| cell.trim().to_owned()).collect())
}

/// `line` as the row under a table's heading: dashes for each column, with
/// a colon at the side its cells are set to. `None` for any other line.
fn sides(line: &str) -> Option<Vec<Side>> {
    let cells = cells(line)?;
    if cells.is_empty() {
        return None;
    }
    let mut sides = Vec::new();
    for cell in cells {
        let dashes = cell
            .trim_start_matches(':')
            .chars()
            .take_while(|c| *c == '-')
            .count();
        let left = cell.starts_with(':');
        let right = cell.ends_with(':') && cell.chars().count() > 1;
        if dashes == 0 || dashes + usize::from(left) + usize::from(right) != cell.chars().count() {
            return None;
        }
        sides.push(match (left, right) {
            (true, true) => Side::Center,
            (_, true) => Side::Right,
            _ => Side::Left,
        });
    }
    Some(sides)
}

fn is_space(character: Option<char>) -> bool {
    character.is_none_or(char::is_whitespace)
}

/// Punctuation or a symbol, as Swift's `Character` has them.
fn is_punctuation(character: Option<char>) -> bool {
    character.is_some_and(|c| {
        c.is_ascii_punctuation()
            || (!c.is_ascii() && !c.is_alphanumeric() && !c.is_whitespace() && !c.is_control())
    })
}

/// The pieces of `characters`: code, links, what is escaped, and emphasis,
/// each worked out.
fn inline(characters: &[char]) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut plain = String::new();
    fn flush(plain: &mut String, pieces: &mut Vec<Piece>) {
        if !plain.is_empty() {
            pieces.push(Piece {
                text: std::mem::take(plain),
                ..Piece::default()
            });
        }
    }
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        let next = characters.get(index + 1).copied();
        match character {
            '\\' if next.is_some() && is_punctuation(next) => {
                plain.push(characters[index + 1]);
                index += 2;
            }
            '`' => {
                let ticks = run_of('`', characters, index);
                if let Some(close) = closing_ticks(ticks, characters, index + ticks) {
                    flush(&mut plain, &mut pieces);
                    let mut code: Vec<char> = characters[index + ticks..close].to_vec();
                    if code.len() >= 2
                        && code.first() == Some(&' ')
                        && code.last() == Some(&' ')
                        && code.iter().any(|c| *c != ' ')
                    {
                        code = code[1..code.len() - 1].to_vec();
                    }
                    pieces.push(Piece {
                        text: code.into_iter().collect(),
                        styles: vec![Style::Code],
                        delimiter: None,
                    });
                    index = close + ticks;
                } else {
                    // Ticks that close nothing are themselves.
                    plain.push_str(&"`".repeat(ticks));
                    index += ticks;
                }
            }
            '[' => {
                if let Some((label, target, end)) = link(characters, index) {
                    flush(&mut plain, &mut pieces);
                    let mut inside = inline(&label);
                    if let Some(url) = web_url(&target) {
                        for part in &mut inside {
                            part.styles.insert(0, Style::Link(url.clone()));
                        }
                    }
                    pieces.extend(inside);
                    index = end;
                } else {
                    plain.push(character);
                    index += 1;
                }
            }
            '<' => {
                let autolink = characters[index..]
                    .iter()
                    .position(|c| *c == '>')
                    .map(|at| index + at)
                    .and_then(|close| {
                        let inside: String = characters[index + 1..close].iter().collect();
                        let url = web_url(&inside)?;
                        (!url.to_lowercase().starts_with("mailto:")).then_some((url, close))
                    });
                if let Some((url, close)) = autolink {
                    flush(&mut plain, &mut pieces);
                    pieces.push(Piece {
                        text: url.clone(),
                        styles: vec![Style::Link(url)],
                        delimiter: None,
                    });
                    index = close + 1;
                } else {
                    plain.push(character);
                    index += 1;
                }
            }
            '&' => {
                if let Some((said, length)) = entity(characters, index) {
                    plain.push_str(said);
                    index += length;
                } else {
                    plain.push(character);
                    index += 1;
                }
            }
            '*' | '_' => {
                let count = run_of(character, characters, index);
                let before = index.checked_sub(1).map(|at| characters[at]);
                let after = characters.get(index + count).copied();
                // As CommonMark has it: a run opens if it leans on what
                // follows, and closes if it leans on what comes before; an
                // underscore inside a word does neither.
                let left_flanking = !is_space(after)
                    && (!is_punctuation(after) || is_space(before) || is_punctuation(before));
                let right_flanking = !is_space(before)
                    && (!is_punctuation(before) || is_space(after) || is_punctuation(after));
                let (can_open, can_close) = if character == '*' {
                    (left_flanking, right_flanking)
                } else {
                    (
                        left_flanking && (!right_flanking || is_punctuation(before)),
                        right_flanking && (!left_flanking || is_punctuation(after)),
                    )
                };
                flush(&mut plain, &mut pieces);
                pieces.push(Piece {
                    delimiter: Some(Delimiter {
                        mark: character,
                        count,
                        can_open,
                        can_close,
                    }),
                    ..Piece::default()
                });
                index += count;
            }
            _ => {
                plain.push(character);
                index += 1;
            }
        }
    }
    flush(&mut plain, &mut pieces);
    emphasize(&mut pieces);
    pieces
}

/// How many of `mark` there are in a row from `index`.
fn run_of(mark: char, characters: &[char], index: usize) -> usize {
    characters[index..]
        .iter()
        .take_while(|c| **c == mark)
        .count()
}

/// Where a run of exactly `count` ticks starts at or after `start`, if one
/// does.
fn closing_ticks(count: usize, characters: &[char], start: usize) -> Option<usize> {
    let mut index = start;
    while index < characters.len() {
        if characters[index] == '`' {
            let found = run_of('`', characters, index);
            if found == count {
                return Some(index);
            }
            index += found;
        } else {
            index += 1;
        }
    }
    None
}

/// A link that starts at `index`: its text, where it goes, and where the
/// link ends. `None` if what is there is not one.
fn link(characters: &[char], index: usize) -> Option<(Vec<char>, String, usize)> {
    let mut depth = 0i32;
    let mut close = None;
    let mut at = index;
    while at < characters.len() {
        match characters[at] {
            '\\' => at += 1,
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(at);
                }
            }
            _ => {}
        }
        if close.is_some() {
            break;
        }
        at += 1;
    }
    let close = close?;
    if characters.get(close + 1) != Some(&'(') {
        return None;
    }
    let end = close
        + 2
        + characters
            .get(close + 2..)?
            .iter()
            .position(|c| *c == ')')?;
    // What it goes to, without a title after it.
    let target: String = characters[close + 2..end].iter().collect();
    let address = target.trim().split(' ').next().unwrap_or("").to_owned();
    let unbracketed = address
        .strip_prefix('<')
        .and_then(|rest| rest.strip_suffix('>'))
        .map_or(address.clone(), str::to_owned);
    Some((characters[index + 1..close].to_vec(), unbracketed, end + 1))
}

/// `text` as a link that opens in a browser, if it is one.
fn web_url(text: &str) -> Option<String> {
    if text.contains(' ') || text.is_empty() {
        return None;
    }
    let (scheme, _) = text.split_once(':')?;
    let valid = scheme.chars().next()?.is_ascii_alphabetic()
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    (valid && LINK_SCHEMES.contains(&scheme.to_lowercase().as_str())).then(|| text.to_owned())
}

/// The entity at `index`, as what it stands for, and how long it is.
fn entity(characters: &[char], index: usize) -> Option<(&'static str, usize)> {
    let end = characters[index..].iter().take(8).position(|c| *c == ';')?;
    let name: String = characters[index..=index + end].iter().collect();
    ENTITIES
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, said)| (*said, end + 1))
}

/// Pairs runs of stars and underscores that open with ones that close,
/// nearest first, and styles what is between: two of each is bold, one
/// italic. What is left of a run is text.
fn emphasize(pieces: &mut [Piece]) {
    let mut openers: Vec<usize> = Vec::new();
    for closer in 0..pieces.len() {
        let Some(delimiter) = pieces[closer].delimiter else {
            continue;
        };
        let mark = delimiter.mark;
        if delimiter.can_close {
            while pieces[closer].delimiter.is_some_and(|shut| shut.count > 0) {
                let Some(found) = openers
                    .iter()
                    .rposition(|opener| pieces[*opener].delimiter.is_some_and(|d| d.mark == mark))
                else {
                    break;
                };
                let opener = openers[found];
                let (Some(open), Some(shut)) = (pieces[opener].delimiter, pieces[closer].delimiter)
                else {
                    break;
                };
                let used = if open.count >= 2 && shut.count >= 2 {
                    2
                } else {
                    1
                };
                if let Some(d) = pieces[opener].delimiter.as_mut() {
                    d.count -= used;
                }
                if let Some(d) = pieces[closer].delimiter.as_mut() {
                    d.count -= used;
                }
                let style = if used == 2 {
                    Style::Strong
                } else {
                    Style::Emphasis
                };
                for inside in &mut pieces[opener + 1..closer] {
                    inside.styles.push(style.clone());
                }
                // What was between can no longer open anything.
                openers.truncate(found + 1);
                if pieces[opener].delimiter.is_some_and(|d| d.count == 0) {
                    openers.remove(found);
                }
            }
        }
        if let Some(left) = pieces[closer].delimiter
            && left.count > 0
            && left.can_open
        {
            openers.push(closer);
        }
    }
}

/// The pieces as text, and the runs of each style, joined where they meet.
fn flatten(pieces: Vec<Piece>) -> (String, Vec<Run>) {
    let mut text = String::new();
    let mut length = 0;
    let mut runs: Vec<Run> = Vec::new();
    for piece in pieces {
        let said = piece.delimiter.map_or(piece.text, |delimiter| {
            delimiter.mark.to_string().repeat(delimiter.count)
        });
        let units = said.chars().count();
        if units == 0 {
            continue;
        }
        for style in piece.styles {
            match runs.iter().rposition(|run| run.style == style) {
                Some(last) if runs[last].end == length => runs[last].end = length + units,
                _ => runs.push(Run::new(length, length + units, style)),
            }
        }
        text.push_str(&said);
        length += units;
    }
    (text, runs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_markdown_document_is_previewed() {
        assert!(previews(Some("markdown")));
        assert!(!previews(Some("python")));
        assert!(!previews(None));
    }

    #[test]
    fn every_line_is_kept() {
        let text = (1..=100)
            .map(|n| format!("paragraph {n}"))
            .collect::<Vec<_>>()
            .join("\n\n");
        assert_eq!(styled(&text).text, text);
    }

    #[test]
    fn headings_emphasis_and_fenced_blocks() {
        let shown = styled("# Title\n\nSome **bold** text.\n\n```py\nx = 1\n```\n");
        assert_eq!(shown.text, "Title\n\nSome bold text.\n\nx = 1");
        assert!(shown.runs.contains(&Run::new(0, 5, Style::Heading)));
        assert!(shown.runs.contains(&Run::new(12, 16, Style::Strong)));
        assert!(
            shown
                .runs
                .iter()
                .any(|run| run.style == Style::Block(Some("py".into())))
        );
    }

    #[test]
    fn inline_marks() {
        let shown = styled("a *b* `c` [d](https://x.org) <http://y.org> &amp; \\*e\\* snake_case");
        assert_eq!(shown.text, "a b c d http://y.org & *e* snake_case");
        assert!(shown.runs.contains(&Run::new(2, 3, Style::Emphasis)));
        assert!(shown.runs.contains(&Run::new(4, 5, Style::Code)));
        assert!(
            shown
                .runs
                .contains(&Run::new(6, 7, Style::Link("https://x.org".into())))
        );
        assert!(
            shown
                .runs
                .contains(&Run::new(8, 20, Style::Link("http://y.org".into())))
        );
        assert!(
            !shown.runs.iter().any(|run| run.start > 26),
            "an underscore inside a word marks nothing"
        );
        let file = styled("[here](file:///etc)");
        assert_eq!(file.text, "here");
        assert!(file.runs.is_empty(), "a file: link is its text");
    }

    #[test]
    fn lists_are_a_line_an_item_and_wrap_under_their_words() {
        let shown = styled("- one\n  two\n1. first\n  - inner");
        assert_eq!(shown.text, "\u{2022} one two\n1. first\n  \u{2022} inner");
        assert!(
            shown
                .runs
                .contains(&Run::new(0, 9, Style::Item { mark: 2 }))
        );
        assert!(
            shown
                .runs
                .contains(&Run::new(10, 18, Style::Item { mark: 3 }))
        );
        assert!(
            shown
                .runs
                .contains(&Run::new(19, 28, Style::Item { mark: 4 }))
        );
    }

    #[test]
    fn a_rule_is_an_empty_line_and_a_paragraph_is_joined() {
        assert_eq!(
            styled("one\ntwo\n\n---\n\nthree").text,
            "one two\n\nthree",
            "a rule is an empty line, and empty lines are one"
        );
        assert_eq!(
            styled("hard  \nbreak\\\nhere").text,
            "hard\nbreak\nhere",
            "two spaces or a backslash end a line"
        );
    }

    #[test]
    fn a_table_rows_wrap_under_the_last_column() {
        let shown = styled("| Path | What |\n|---|---|\n| src/geo/ | One package |\n");
        let lines: Vec<&str> = shown.text.split('\n').collect();
        assert_eq!(lines, ["Path      What", "src/geo/  One package"]);
        let second = lines[0].chars().count() + 1;
        let under: Vec<usize> = shown
            .runs
            .iter()
            .filter_map(|run| match run.style {
                Style::WrapsUnder(at) if run.start == second => Some(at),
                _ => None,
            })
            .collect();
        assert_eq!(under, [10], "under \"One package\", ten letters in");
        assert!(shown.runs.contains(&Run::new(0, 14, Style::Strong)));
    }

    #[test]
    fn table_sides_pad_away_from_their_side() {
        let shown = styled("| a | b | c |\n|:-|-:|:-:|\n| xxx | yyy | zzzzz |");
        assert_eq!(shown.text, "a      b    c\nxxx  yyy  zzzzz");
    }

    #[test]
    fn a_title_and_numbers() {
        assert_eq!(title("README.md"), "Preview: README.md");
        assert!(is_preview_number(FIRST_NUMBER));
        assert!(is_preview_number(FIRST_NUMBER + 7));
        assert!(!is_preview_number(1));
        assert!(!is_preview_number(1 << 40));
    }

    #[test]
    fn the_key() {
        assert_eq!(toggle(None, Some("markdown"), None), Toggle::Open);
        assert_eq!(toggle(None, Some("markdown"), Some(9)), Toggle::Close(9));
        assert_eq!(toggle(Some(4), None, None), Toggle::Close(4));
        assert_eq!(toggle(Some(4), Some("markdown"), Some(9)), Toggle::Close(4));
        assert_eq!(toggle(None, Some("python"), None), Toggle::Nothing);
        assert_eq!(toggle(None, None, None), Toggle::Nothing);
    }

    #[test]
    fn placement_right_or_a_new_pane_there() {
        let mut layout = PaneLayout::new();
        assert_eq!(placement(0, &layout), Placement::SplitRight);
        let right = layout.split(0, Direction::Right).unwrap();
        assert_eq!(placement(0, &layout), Placement::Pane(right));
        assert_eq!(placement(right, &layout), Placement::SplitRight);
    }

    #[test]
    fn placement_in_a_full_window() {
        let mut layout = PaneLayout::new();
        let mut round = 0;
        while layout.panes().len() < PaneLayout::MAXIMUM_PANES {
            for pane in layout.panes() {
                let direction = if round % 2 == 0 {
                    Direction::Right
                } else {
                    Direction::Down
                };
                layout.split(pane, direction);
            }
            round += 1;
        }
        assert_eq!(layout.panes().len(), PaneLayout::MAXIMUM_PANES);
        let first = layout.panes()[0];
        let right = layout.neighbor(first, Direction::Right).unwrap();
        assert_eq!(placement(first, &layout), Placement::Pane(right));
        let edge = layout
            .panes()
            .into_iter()
            .find(|pane| layout.neighbor(*pane, Direction::Right).is_none())
            .unwrap();
        let left = layout.neighbor(edge, Direction::Left).unwrap();
        assert_eq!(placement(edge, &layout), Placement::Pane(left));
    }

    const BLOCKS: &str = "# Title\n\nSome text\nthat runs on.\n\n- one\n- two\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n```py\nx = 1\ny = 2\n```\n\n> quoted";

    fn shown_from(styled: &Styled, offset: usize) -> String {
        styled.text.chars().skip(offset).collect()
    }

    #[test]
    fn each_block_is_marked_where_it_starts() {
        let (shown, map) = render(BLOCKS);
        assert_eq!(shown, styled(BLOCKS));
        for (line, starts) in [
            (0, "Title"),
            (2, "Some text that runs on."),
            (5, "\u{2022} one"),
            (6, "\u{2022} two"),
            (8, "A"),
            (10, "1"),
            (13, "x = 1"),
            (14, "y = 2"),
            (17, "> quoted"),
        ] {
            let mark = map.marks.iter().find(|mark| mark.line == line).unwrap();
            assert!(
                shown_from(&shown, mark.offset).starts_with(starts),
                "line {line}"
            );
        }
        for unshown in [3, 9, 12, 15] {
            assert!(!map.marks.iter().any(|mark| mark.line == unshown));
        }
    }

    #[test]
    fn marks_go_down_both_together() {
        let text = format!("{BLOCKS}\n");
        let (shown, map) = render(&text);
        assert!(
            map.marks
                .windows(2)
                .all(|pair| pair[0].line < pair[1].line && pair[0].offset <= pair[1].offset)
        );
        assert_eq!(map.marks[0], Mark { line: 0, offset: 0 });
        let last = map.marks.last().unwrap();
        assert_eq!(last.offset, shown.text.chars().count());
        assert_eq!(last.line, BLOCKS.split('\n').count() + 1);
    }

    #[test]
    fn a_line_between_marks_is_between_their_places() {
        let map = render(BLOCKS).1;
        let two = *map.marks.iter().find(|mark| mark.line == 2).unwrap();
        let four = *map.marks.iter().find(|mark| mark.line == 4).unwrap();
        let (from, to, fraction) = map.place(3.5).unwrap();
        assert_eq!((from, to), (two, four));
        assert!((fraction - 0.75).abs() < 1e-9);
        assert!((map.offset(3.0) - (two.offset + four.offset) as f64 / 2.0).abs() < 1e-9);
        assert_eq!(map.offset(2.0), two.offset as f64);
        let mut previous = -1.0;
        for step in 0..=100 {
            let offset = map.offset(f64::from(step) * 0.25);
            assert!(offset >= previous, "never back up the preview");
            previous = offset;
        }
        assert_eq!(map.offset(-3.0), 0.0);
        assert_eq!(
            map.offset(1000.0),
            styled(BLOCKS).text.chars().count() as f64
        );
    }

    #[test]
    fn empty_lines_at_the_top() {
        let map = render("\n\n# A\n\ntext\n").1;
        assert_eq!(
            map.marks[..2],
            [Mark { line: 0, offset: 0 }, Mark { line: 2, offset: 0 }]
        );
        assert_eq!(map.offset(1.0), 0.0);
    }

    #[test]
    fn a_long_file_is_mapped_all_the_way_down() {
        let text = (0..2000)
            .map(|n| format!("## Heading {n}\n\nparagraph {n}"))
            .collect::<Vec<_>>()
            .join("\n\n");
        let (shown, map) = render(&text);
        let mark = map.marks.iter().find(|mark| mark.line == 4 * 1996).unwrap();
        assert!(shown_from(&shown, mark.offset).starts_with("Heading 1996"));
    }

    #[test]
    fn non_ascii_counts_characters() {
        let (shown, _) = render("# Café ☕\n\n**über** naïve");
        assert_eq!(shown.text, "Café ☕\n\nüber naïve");
        assert!(shown.runs.contains(&Run::new(0, 6, Style::Heading)));
        assert!(shown.runs.contains(&Run::new(8, 12, Style::Strong)));
    }

    #[test]
    fn a_fence_names_its_pack() {
        let packs = [
            LanguageNames {
                name: "python".into(),
                names: vec!["py".into()],
            },
            LanguageNames {
                name: "c".into(),
                names: vec!["cpp".into()],
            },
            LanguageNames {
                name: "bash".into(),
                names: Vec::new(),
            },
        ];
        assert_eq!(
            pack_for_fence(Some("Python"), &packs).as_deref(),
            Some("python")
        );
        assert_eq!(pack_for_fence(Some("cpp"), &packs).as_deref(), Some("c"));
        assert_eq!(pack_for_fence(Some("zsh"), &packs).as_deref(), Some("bash"));
        assert_eq!(
            pack_for_fence(Some("rs"), &packs),
            None,
            "no rust pack here"
        );
        assert_eq!(pack_for_fence(None, &packs), None);
        assert_eq!(pack_for_fence(Some(""), &packs), None);
    }
}
