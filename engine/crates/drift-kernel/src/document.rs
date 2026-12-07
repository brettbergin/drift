//! An open document: a buffer, and the file it came from if it has one.
//! Also the conversions between the positions the shell uses (lines and
//! UTF-16 units) and the byte offsets everything inside uses.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use drift_buffer::file::{
    DiskState, Encoding, FileFormat, FileStamp, LineEnding, Loading, disk_state,
};
use drift_buffer::{
    Buffer, IndentStyle, Selection, Selections, floor_grapheme, next_grapheme, prev_grapheme,
};
use drift_lsp::read::Severity;
use drift_syntax::{Fold, Languages, Role, Span, generic};
use serde_json::{Value, json};

use crate::lsp::LAYER_TOKENS;
use crate::search::{Highlight, LAYER_FIND};

/// How far before and after the lines on screen a match that may run
/// across lines is looked for: one that starts further up than this is
/// not marked.
const AROUND_BYTES: usize = 64 * 1024;
/// Lines on screen longer than this together are not looked through
/// for matches that run across lines.
const MOST_ACROSS_BYTES: usize = 4 * 1024 * 1024;
use crate::syntax::DocSyntax;
use crate::viewport::{
    FOLD_CAN, FOLD_FOLDED, FOLD_NONE, MARK_BRACKET, MARK_ERROR, MARK_FOUND, MARK_HINT, MARK_INFO,
    MARK_KEPT, MARK_WARNING, Viewport,
};

/// The file a document is saved to.
pub struct FileState {
    /// Canonical, so one file is one document however it was named.
    pub path: PathBuf,
    /// The file as it was when drift last read or wrote it.
    pub stamp: FileStamp,
}

pub struct Document {
    pub id: u64,
    pub buffer: Buffer,
    /// The ids of the document's views, in the order the buffer has them.
    /// Never empty.
    pub views: Vec<u64>,
    pub file: Option<FileState>,
    /// The name of a file a document with none is to be taken as the
    /// text of, for its language (`doc.new` with `like`).
    pub like: Option<PathBuf>,
    pub format: FileFormat,
    pub is_binary: bool,
    /// The language pack the document is in, and what a person calls it.
    /// None for text no pack knows, which gets the colors any text has.
    pub language: Option<(String, String)>,
    /// Whether the language was chosen (`doc.set_language`) and not
    /// worked out, so that it stays when the file's name changes.
    pub language_chosen: bool,
    /// What Expand Selection has done, so that Shrink Selection can
    /// undo it: the view it was done in, the selections it started from
    /// at each step, and the selections it left. It holds only while
    /// that view's selections are still the ones it left.
    pub grown: Option<(usize, Vec<Selections>, Selections)>,
    /// The document's tree, when its pack has a grammar that loads. In a
    /// cell because a viewport, which only reads, is what takes in a
    /// parse that finished elsewhere.
    pub syntax: RefCell<Option<DocSyntax>>,
    /// For each view, the bracket by its caret and that bracket's
    /// partner as last worked out, and the revision and caret that was
    /// for.
    pub brackets: RefCell<HashMap<usize, BracketsBy>>,
    /// How many times the text has been read again from its file. With
    /// the buffer's revision, which starts again each time, it says
    /// which text this is.
    pub generation: u64,
    /// What a language server last found wrong, one for each of the
    /// buffer's tracked ranges of that layer, which say where each is
    /// now.
    pub problems: Vec<crate::lsp::Found>,
    /// What a language server last said each name is, one for each of
    /// the buffer's tracked ranges of that layer, in the order of the
    /// text.
    pub token_roles: Vec<Role>,
    /// What breaks the folder's requirements, as last checked, one for
    /// each of the buffer's tracked ranges of that layer.
    pub arch: Vec<drift_lsp::read::Diagnostic>,
    /// What git's index holds of the document's file, and how the text
    /// stands against it, once the engine has been asked to keep that
    /// (`git.track`).
    pub tracked: Option<crate::git::Tracked>,
    /// The places marked in the text for something to come back to
    /// (`mark.set`), one for each of the buffer's tracked ranges of
    /// that layer, which say where each is now.
    pub places: Vec<crate::jump_marks::Mark>,
    /// The reading of the document's file, while the document holds
    /// only the file's first lines (see `doc.loading`). None for a
    /// document that holds all of its text, as most always do.
    pub load: Option<Load>,
    /// What programs outside the engine have marked, one for each of
    /// the buffer's tracked ranges of that layer (`marks.set`).
    pub marks: Vec<crate::marks::Mark>,
    /// Which list of marks this is: it moves each time what
    /// `marks.list` would answer changes, so a window can tell that
    /// nothing did without asking again. 0 while there never were any.
    pub marks_revision: u64,
    /// The line each mark was on when the revision was last worked out,
    /// in the order of the marks.
    pub marks_lines: Vec<usize>,
    /// The buffer's revision when those lines were worked out: while
    /// it is still that, they are not worked out again.
    pub marks_seen_at: Option<u64>,
}

/// How the reading of a file that was opened behind its window stands.
pub enum Load {
    /// It is being read on a thread of its own.
    Running(Loading),
    /// It could not be read, and why. The document keeps the first
    /// lines, which cannot be changed or saved; reading it again
    /// (`doc.reload`) is the way out.
    Failed(String),
}

/// `base` with `over` laid on top: where the two disagree about a
/// stretch of text, it is what `over` says. Both in the order of the
/// text, and neither with one stretch over another.
fn overlaid(base: Vec<Span>, over: Vec<Span>) -> Vec<Span> {
    if over.is_empty() {
        return base;
    }
    let mut spans = Vec::with_capacity(base.len() + over.len());
    // The first of `over` that could touch the span being looked at.
    let mut first = 0;
    for span in base {
        while first < over.len() && over[first].end <= span.start {
            first += 1;
        }
        let mut start = span.start;
        let mut at = first;
        while at < over.len() && over[at].start < span.end {
            if over[at].start > start {
                spans.push(Span {
                    start,
                    end: over[at].start,
                    role: span.role,
                });
            }
            start = start.max(over[at].end);
            at += 1;
        }
        if start < span.end {
            spans.push(Span {
                start,
                end: span.end,
                role: span.role,
            });
        }
    }
    spans.extend(over);
    spans.sort_by_key(|span| span.start);
    spans
}

/// A revision and a caret, and the bracket by that caret with its
/// partner, if there is one.
type BracketsBy = ((u64, usize), Option<(usize, usize)>);

/// Whether the byte at `offset` of `text` is code, by the rules any
/// text is colored by: not in quotes that close, and not in a comment.
pub fn is_code_in_any_text(text: &drift_rope::Rope, offset: usize) -> bool {
    let line = text.line_range(text.byte_to_line(offset));
    let within = offset - line.start;
    let shown = text.slice_to_string(line);
    !drift_syntax::generic::highlight(&shown).iter().any(|span| {
        span.start <= within
            && within < span.end
            && matches!(
                span.role,
                drift_syntax::Role::String | drift_syntax::Role::Comment
            )
    })
}

impl Document {
    /// A new, empty document with one view.
    pub fn untitled(id: u64, view: u64) -> Self {
        Self {
            id,
            buffer: Buffer::new(),
            views: vec![view],
            file: None,
            like: None,
            format: FileFormat {
                encoding: Encoding::Utf8,
                line_ending: LineEnding::Lf,
            },
            is_binary: false,
            language: None,
            language_chosen: false,
            grown: None,
            syntax: RefCell::new(None),
            brackets: RefCell::new(HashMap::new()),
            generation: 0,
            problems: Vec::new(),
            token_roles: Vec::new(),
            arch: Vec::new(),
            tracked: None,
            load: None,
            marks: Vec::new(),
            places: Vec::new(),
            marks_revision: 0,
            marks_lines: Vec::new(),
            marks_seen_at: None,
        }
    }

    /// What a language server said the names in `range` are, as colors.
    fn token_spans(&self, range: &Range<usize>) -> Vec<Span> {
        let tracked = self.buffer.tracked(LAYER_TOKENS);
        if tracked.len() != self.token_roles.len() {
            return Vec::new();
        }
        let first = tracked.partition_point(|token| token.end <= range.start);
        tracked[first..]
            .iter()
            .zip(&self.token_roles[first..])
            .take_while(|(token, _)| token.start < range.end)
            .filter(|(token, _)| !token.is_empty())
            .map(|(token, role)| Span {
                start: token.start,
                end: token.end,
                role: *role,
            })
            .collect()
    }

    /// The one character at `at`, for something that is at a place and
    /// has no width: the character there, or at the end of a line the
    /// one before. Nothing on an empty line.
    fn character_at(&self, at: usize) -> Range<usize> {
        let text = self.buffer.text();
        let line = text.line_range(text.byte_to_line(at));
        if at < line.end {
            at..next_grapheme(text, at).min(line.end)
        } else if at > line.start {
            prev_grapheme(text, at).max(line.start)..at
        } else {
            at..at
        }
    }

    /// Expand Selection: every selection of view number `view` grows to
    /// the next larger thing around it. The tree says what that is; with
    /// no tree it is the word, the line, and then everything.
    pub fn expand_selection(&mut self, view: usize) {
        let now = self.selections(view).clone();
        let grown = {
            let syntax = self.syntax.get_mut();
            let buffer = &self.buffer;
            now.map(|item| {
                let wider = match syntax.as_ref() {
                    Some(syntax) => syntax.enclosing(item.range()),
                    None => buffer.wider(item.range()),
                };
                match wider {
                    Some(range) => Selection::new(range.start, range.end),
                    None => item,
                }
            })
        };
        if grown == now {
            return;
        }
        // The way back, kept only while it is still this view's.
        let mut steps = match self.grown.take() {
            Some((of, steps, left)) if of == view && left == now => steps,
            _ => Vec::new(),
        };
        steps.push(now);
        self.buffer.set_selections(grown);
        self.grown = Some((view, steps, self.selections(view).clone()));
    }

    /// Shrink Selection: back to what the selections of view number
    /// `view` were before the last Expand Selection, if they have not
    /// been moved since.
    pub fn shrink_selection(&mut self, view: usize) {
        let now = self.selections(view).clone();
        let Some((of, mut steps, left)) = self.grown.take() else {
            return;
        };
        if of != view || left != now {
            return;
        }
        let Some(before) = steps.pop() else {
            return;
        };
        self.buffer.set_selections(before);
        self.grown = Some((view, steps, self.selections(view).clone()));
    }

    /// Puts the document in the pack called `name`, or in none, and
    /// starts parsing it if the pack has a grammar that loads.
    pub fn set_language(&mut self, name: Option<&str>, languages: &mut Languages) {
        self.language = name
            .and_then(|name| languages.packs().pack(name))
            .map(|pack| (pack.name.clone(), pack.title.clone()));
        let mut syntax = self
            .language
            .as_ref()
            .and_then(|(name, _)| languages.get(name))
            .map(DocSyntax::new);
        if let Some(syntax) = &mut syntax {
            syntax.restart(&mut self.buffer);
        }
        *self.syntax.get_mut() = syntax;
    }

    /// Works out the document's language from its file's name and how
    /// it begins, unless one was chosen for it.
    pub fn detect_language(&mut self, languages: &mut Languages) {
        if self.language_chosen {
            return;
        }
        let text = self.buffer.text();
        let start = text.slice_to_string(0..text.floor_char_boundary(text.len_bytes().min(1024)));
        // Its own file's name, or with no file the name it was said to
        // be like.
        let named = self.path().or(self.like.as_deref());
        let found = languages
            .packs()
            .detect(named, &start)
            .map(|pack| pack.name.clone());
        let current = self.language.as_ref().map(|(name, _)| name.as_str());
        if found.as_deref() != current {
            self.set_language(found.as_deref(), languages);
        }
    }

    /// Colors `viewport`, which holds lines of this document: from its
    /// tree if it has one, and as any text is colored if it does not;
    /// and either way, with what a language server says its names are.
    pub fn paint(&self, viewport: &mut Viewport, languages: &mut Languages) {
        let text = self.buffer.text();
        match self.syntax.borrow_mut().as_mut() {
            Some(syntax) => {
                // A parse that finished elsewhere is taken in here.
                syntax.catch_up(text, false);
                // A stretch of consecutive lines at a time: what is
                // folded between two lines is not looked at.
                let mut spans = Vec::new();
                for run in viewport.byte_runs() {
                    spans.extend(syntax.highlight(text, run, languages));
                }
                // And over what the grammar says, what a language
                // server says: it knows what a name is, where the
                // grammar knows only where it stands.
                let spans = overlaid(spans, self.token_spans(&viewport.byte_range()));
                viewport.paint(&spans);
                viewport.pending = syntax.pending();
            }
            None => {
                // Text no grammar colors is colored as any text is,
                // and over that goes what a language server says, if
                // one has said.
                let tokens = self.token_spans(&viewport.byte_range());
                if tokens.is_empty() {
                    viewport.paint_generic();
                } else {
                    let spans = overlaid(viewport.generic_spans(), tokens);
                    viewport.paint(&spans);
                }
            }
        }
    }

    /// How wide a tab is taken to be when lines are compared by how far
    /// they are indented.
    fn tab_width(&self) -> usize {
        match self.buffer.indent_style() {
            IndentStyle::Tabs => 4,
            IndentStyle::Spaces(width) => width.max(1),
        }
    }

    /// The fold that starts on `line`, or else the innermost one `line`
    /// is one of the lines of: by indentation, and as the language's
    /// pack names things.
    pub fn fold_around(&self, line: usize) -> Option<Fold> {
        let (text, tab) = (self.buffer.text(), self.tab_width());
        match self.syntax.borrow().as_ref() {
            Some(syntax) => syntax.fold_around(text, line, tab),
            None => generic::fold_around(text, line, tab),
        }
    }

    /// The innermost fold that `line` is one of the lines of, leaving
    /// out one that starts on it: what is around what `line` starts.
    pub fn fold_outside(&self, line: usize) -> Option<Fold> {
        let (text, tab) = (self.buffer.text(), self.tab_width());
        match self.syntax.borrow().as_ref() {
            Some(syntax) => syntax.fold_outside(text, line, tab),
            None => generic::fold_outside(text, line, tab),
        }
    }

    /// Every fold there could be in the document, in the order of the
    /// lines they start on.
    pub fn every_fold(&self) -> Vec<Fold> {
        let (text, tab) = (self.buffer.text(), self.tab_width());
        let lines = 0..text.len_lines();
        match self.syntax.borrow().as_ref() {
            Some(syntax) => syntax.folds(text, lines, tab),
            None => generic::folds(text, lines, tab),
        }
    }

    /// Says of each of `viewport`'s lines whether a fold starts on it,
    /// and whether view number `view` has it folded.
    pub fn mark_folds(&self, viewport: &mut Viewport, view: usize) {
        let (text, tab) = (self.buffer.text(), self.tab_width());
        let folded: Vec<usize> = self
            .buffer
            .folds_of(view)
            .into_iter()
            .map(|(line, _)| line)
            .collect();
        let mut starts: Vec<usize> = Vec::new();
        {
            let syntax = self.syntax.borrow();
            for run in viewport.line_runs() {
                match syntax.as_ref() {
                    Some(syntax) => starts.extend(syntax.fold_starts(text, run, tab)),
                    None => starts.extend(generic::fold_starts(text, run, tab)),
                }
            }
        }
        for line in &mut viewport.lines {
            let number = line.number as usize;
            line.fold = if folded.binary_search(&number).is_ok() {
                FOLD_FOLDED
            } else if starts.binary_search(&number).is_ok() {
                FOLD_CAN
            } else {
                FOLD_NONE
            };
        }
    }

    /// The pair the bracket at byte `at` is one of: as the tree has
    /// it, or for text in no language, by counting.
    fn bracket_pair(&self, at: usize) -> Option<(usize, usize)> {
        let text = self.buffer.text();
        match self.syntax.borrow().as_ref() {
            Some(syntax) => syntax.bracket_pair(text, at),
            None => drift_syntax::generic::bracket_pair(text, at),
        }
    }

    /// The bracket by a caret at byte `caret`, and its partner: the
    /// bracket after the caret if that is one of a pair, or else the one
    /// before it.
    pub fn brackets_by(&self, caret: usize) -> Option<(usize, usize)> {
        let partner_of = |at: usize| {
            self.bracket_pair(at)
                .map(|(open, close)| (at, if at == open { close } else { open }))
        };
        partner_of(caret).or_else(|| {
            // A bracket is one byte, so the one before starts one back.
            let before = caret.checked_sub(1)?;
            self.buffer
                .text()
                .is_char_boundary(before)
                .then(|| partner_of(before))?
        })
    }

    /// Marks `viewport`'s lines: the bracket by the caret of view
    /// number `view` and its partner, whatever `highlights` picks out,
    /// each slot in a kind of its own, what this document's find is
    /// kept to, and what a language server found wrong, by how bad it
    /// is.
    pub fn mark(&self, viewport: &mut Viewport, view: usize, highlights: &[(u8, &Highlight)]) {
        let mut marked: Vec<(Range<usize>, u8)> = Vec::new();
        if let Some((near, partner)) = self.caret_brackets(view) {
            marked.push((near..near + 1, MARK_BRACKET));
            marked.push((partner..partner + 1, MARK_BRACKET));
        }
        // One kept to another document is not picked out in this one.
        let (one_line, across): (Vec<_>, Vec<_>) = highlights
            .iter()
            .filter(|(_, highlight)| highlight.within.is_none_or(|doc| doc == self.id))
            .partition(|(_, highlight)| !highlight.pattern.crosses_lines());
        if !one_line.is_empty() {
            for line in viewport.lines.iter().filter(|line| !line.long) {
                let (bytes, text) = (line.bytes(), viewport.text(line).as_bytes());
                for (slot, highlight) in &one_line {
                    for (start, end) in highlight.pattern.matches(text) {
                        let range = bytes.start + start..bytes.start + end;
                        if self.keeps(highlight, &range) {
                            marked.push((range, MARK_FOUND + slot));
                        }
                    }
                }
            }
        }
        if !across.is_empty() {
            self.mark_across(viewport, &across, &mut marked);
        }
        let shown = viewport.byte_range();
        // What this document's find is kept to, shaded for as long as
        // it is kept.
        for stretch in self.buffer.tracked(LAYER_FIND) {
            if stretch.start < shown.end && shown.start < stretch.end {
                marked.push((stretch.clone(), MARK_KEPT));
            }
        }
        for (range, found) in self.problems_here() {
            let kind = match found.diagnostic.severity {
                Severity::Error => MARK_ERROR,
                Severity::Warning => MARK_WARNING,
                Severity::Info => MARK_INFO,
                Severity::Hint => MARK_HINT,
            };
            let range = if range.is_empty() {
                self.character_at(range.start)
            } else {
                range
            };
            if range.start < shown.end && shown.start < range.end {
                marked.push((range, kind));
            }
        }
        // What breaks the folder's requirements, as a warning is.
        for (range, _) in self.arch_here() {
            let range = if range.is_empty() {
                self.character_at(range.start)
            } else {
                range
            };
            if range.start < shown.end && shown.start < range.end {
                marked.push((range, MARK_WARNING));
            }
        }
        marked.sort_by_key(|(range, kind)| (range.start, *kind));
        viewport.mark(&marked);
    }

    /// Whether a match of `highlight` at `range` is picked out: always,
    /// unless it is kept to what this document's find is kept to and
    /// lies outside that.
    fn keeps(&self, highlight: &Highlight, range: &Range<usize>) -> bool {
        highlight.within.is_none()
            || self
                .buffer
                .tracked(LAYER_FIND)
                .iter()
                .any(|stretch| stretch.start <= range.start && range.end <= stretch.end)
    }

    /// Adds to `marked` the matches of `highlights`, which may run from
    /// one line into the next, that touch `viewport`'s lines: looked
    /// for in each stretch of lines with nothing folded between them,
    /// and in a little of the text either side, so that a match that
    /// starts above the first line shown is marked on the lines of it
    /// that are shown.
    fn mark_across(
        &self,
        viewport: &Viewport,
        highlights: &[(u8, &Highlight)],
        marked: &mut Vec<(Range<usize>, u8)>,
    ) {
        let text = self.buffer.text();
        let length = text.len_bytes();
        for run in viewport.byte_runs() {
            if run.len() > MOST_ACROSS_BYTES {
                continue;
            }
            let from = text.floor_char_boundary(run.start.saturating_sub(AROUND_BYTES));
            let to = text.floor_char_boundary((run.end + AROUND_BYTES).min(length));
            let around = text.slice_to_string(from..to);
            for (slot, highlight) in highlights {
                for (start, end) in highlight.pattern.matches(around.as_bytes()) {
                    let (start, end) = (from + start, from + end);
                    if start < run.end && run.start < end && self.keeps(highlight, &(start..end)) {
                        marked.push((start..end, MARK_FOUND + slot));
                    }
                }
            }
        }
    }

    /// The bracket by the caret of view number `view` and its partner.
    /// Only for the caret the view follows, and only while it selects
    /// nothing.
    fn caret_brackets(&self, view: usize) -> Option<(usize, usize)> {
        let primary = self.selections(view).primary();
        if !primary.is_empty() {
            return None;
        }
        // Asked every time the view is drawn, and the answer changes
        // only with the text or the caret, unless a parse is still to
        // come.
        let key = (self.buffer.revision(), primary.head);
        let pending = self
            .syntax
            .borrow()
            .as_ref()
            .is_some_and(DocSyntax::pending);
        let known = self
            .brackets
            .borrow()
            .get(&view)
            .filter(|(of, _)| *of == key)
            .map(|(_, pair)| *pair);
        match known {
            Some(pair) => pair,
            None => {
                let pair = self.brackets_by(primary.head);
                if pending {
                    self.brackets.borrow_mut().remove(&view);
                } else {
                    self.brackets.borrow_mut().insert(view, (key, pair));
                }
                pair
            }
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.file.as_ref().map(|file| file.path.as_path())
    }

    /// Which of the buffer's views has the id `view`.
    pub fn view_index(&self, view: u64) -> Option<usize> {
        self.views.iter().position(|&id| id == view)
    }

    /// The selections of the buffer's view number `view`.
    pub fn selections(&self, view: usize) -> &Selections {
        self.buffer
            .selections_of(view)
            .unwrap_or_else(|| self.buffer.selections())
    }

    /// The byte offset of a line and UTF-16 column. A column past the end
    /// of the line is the end of the line; a line past the last is the end
    /// of the text. A column inside a character, or between a character
    /// and what combines with it, is the character's start: the shell
    /// counts columns on a grid for lines too long to measure, and a
    /// cursor only ever rests where one can.
    pub fn offset_at(&self, line: u64, column: u64) -> usize {
        let text = self.buffer.text();
        let Ok(line) = usize::try_from(line) else {
            return text.len_bytes();
        };
        if line >= text.len_lines() {
            return text.len_bytes();
        }
        let range = text.line_range(line);
        let line_units = text.byte_to_utf16(range.start);
        let column = usize::try_from(column).unwrap_or(usize::MAX);
        let offset = text
            .utf16_to_byte(line_units.saturating_add(column))
            .min(range.end);
        floor_grapheme(text, text.floor_char_boundary(offset)).max(range.start)
    }

    /// The byte offset of a UTF-16 offset into the whole text.
    pub fn offset_at_utf16(&self, units: u64) -> usize {
        self.buffer
            .text()
            .utf16_to_byte(usize::try_from(units).unwrap_or(usize::MAX))
    }

    /// A byte offset as `{line, column}` with the column in UTF-16 units.
    pub fn position(&self, offset: usize) -> Value {
        let text = self.buffer.text();
        let line = text.byte_to_line(offset);
        let column = text.byte_to_utf16(offset) - text.byte_to_utf16(text.line_to_byte(line));
        json!({"line": line, "column": column})
    }

    /// What every editing and cursor command answers with: enough for the
    /// shell to follow the caret of the view it acted through without
    /// asking again, and the stretches of lines that view has folded
    /// away, each its first and last line. `view` is that view's number
    /// in the buffer.
    ///
    /// A cursor of the view that has ended up inside a fold opens it
    /// first, whatever put it there: so nothing is ever typed, found,
    /// or selected out of sight.
    pub fn change(&mut self, view: usize, changed: bool) -> Value {
        self.buffer.reveal_cursors(view);
        let hidden: Vec<[usize; 2]> = self
            .buffer
            .hidden_lines_of(view)
            .into_iter()
            .map(|(first, last)| [first, last])
            .collect();
        let text = self.buffer.text();
        let selections = self.selections(view);
        let primary = selections.primary();
        let mut answer = json!({
            "view": self.views.get(view),
            "changed": changed,
            "revision": self.buffer.revision(),
            "lines": text.len_lines(),
            "dirty": self.buffer.is_dirty(),
            "cursors": selections.len(),
            "caret": self.position(primary.head),
            "selection": {"start": text.byte_to_utf16(primary.start()), "end": text.byte_to_utf16(primary.end())},
            "hidden": hidden,
        });
        if self.marks_revision > 0 {
            answer["marks"] = json!(self.marks_revision());
        }
        answer
    }

    /// Everything about the document the shell shows around the text,
    /// with the cursors of the buffer's view number `view`.
    pub fn info(&self, view: usize) -> Value {
        let text = self.buffer.text();
        let selections = self.selections(view);
        let primary = selections.primary();
        let name = self.path().and_then(Path::file_name).map_or_else(
            || "untitled".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        let disk = match &self.file {
            None => "none",
            Some(file) => match disk_state(&file.path, &file.stamp) {
                DiskState::Unchanged => "unchanged",
                DiskState::Changed => "changed",
                DiskState::Missing => "missing",
            },
        };
        let (indent_tabs, indent_width) = match self.buffer.indent_style() {
            IndentStyle::Tabs => (true, 4),
            IndentStyle::Spaces(width) => (false, width),
        };
        let (loading, load_failed) = match &self.load {
            None => (Value::Null, Value::Null),
            Some(Load::Running(load)) => (
                json!({"read": load.read(), "total": load.total()}),
                Value::Null,
            ),
            Some(Load::Failed(why)) => (Value::Null, json!(why)),
        };
        let mut answer = json!({
            "id": self.id,
            "view": self.views.get(view),
            "loading": loading,
            "load_failed": load_failed,
            "path": self.path().map(|path| path.to_string_lossy().into_owned()),
            "name": name,
            "dirty": self.buffer.is_dirty(),
            "language": self.language.as_ref().map(|(name, _)| name),
            "language_title": self.language.as_ref().map(|(_, title)| title),
            "revision": self.buffer.revision(),
            "lines": text.len_lines(),
            "length": text.len_utf16(),
            "encoding": match self.format.encoding {
                Encoding::Utf8 => "utf8",
                Encoding::Utf8Bom => "utf8_bom",
                Encoding::Utf16Le => "utf16_le",
                Encoding::Utf16Be => "utf16_be",
                Encoding::Latin1 => "latin1",
            },
            "line_ending": match self.format.line_ending {
                LineEnding::Lf => "lf",
                LineEnding::Crlf => "crlf",
                LineEnding::Mixed => "mixed",
            },
            "indent_tabs": indent_tabs,
            "indent_width": indent_width,
            "binary": self.is_binary,
            "disk": disk,
            "cursors": selections.len(),
            "caret": self.position(primary.head),
            "selection": {"start": text.byte_to_utf16(primary.start()), "end": text.byte_to_utf16(primary.end())},
        });
        if self.marks_revision > 0 {
            answer["marks"] = json!(self.marks_revision);
        }
        answer
    }
}
