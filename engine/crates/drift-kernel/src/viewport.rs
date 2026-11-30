//! What the shell draws: a window of lines with their carets and
//! selections, as plain data it can read without further calls. And for
//! a line too long to hand over whole, slices of it.

use std::ops::Range;

use drift_buffer::{Buffer, Selections, floor_grapheme};
use drift_rope::Rope;

/// The most bytes of a line that a viewport hands over with the line. A
/// longer line (a minified file, a log record) is marked long and its
/// text is asked for in slices, a screen's worth at a time: shaping
/// megabytes to draw a hundred characters is not something to do each
/// frame.
pub const MAX_LINE_BYTES: usize = 16 * 1024;

/// A caret on a line. Laid out for C: the shell reads these in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct LineCaret {
    /// UTF-16 units from the start of the line, or of the slice.
    pub column: u32,
    /// Whether this is the primary cursor, the one the view follows.
    pub primary: bool,
}

/// The part of a selection that lies on one line, or in one slice of
/// one. Laid out for C: the shell reads these in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct LineSpan {
    /// UTF-16 units from the start of the line, or of the slice.
    pub start: u32,
    /// UTF-16 units from the start of the line, or of the slice.
    pub end: u32,
    /// Whether the selection goes on past this line, so its line break is
    /// selected too. In a slice, only when the slice reaches the line's
    /// end.
    pub through_line_end: bool,
}

/// One line of a [`Viewport`], or one slice of a line. Its text, carets,
/// and selections are read through the viewport.
#[derive(Clone, Debug, Default)]
pub struct ViewLine {
    /// Whether the line is longer than [`MAX_LINE_BYTES`]. In a viewport
    /// of lines a long line comes without its text, carets, and
    /// selections, which are asked for in slices
    /// ([`Viewport::fill_slice`]).
    pub long: bool,
    /// The length of the whole line in UTF-16 units, whatever part of it
    /// is here.
    pub length: u64,
    /// The column the text here starts at: 0 for a line, and where a
    /// slice starts, which is at or before where it was asked to.
    pub start: u64,
    text: Range<usize>,
    carets: Range<usize>,
    spans: Range<usize>,
}

/// A window of consecutive lines of one document, at one revision; or
/// one slice of one line.
#[derive(Clone, Debug, Default)]
pub struct Viewport {
    /// The document's revision; unchanged means the text is unchanged.
    pub revision: u64,
    /// How many lines the document has.
    pub total_lines: u64,
    /// The number of the first line in `lines`.
    pub first_line: u64,
    /// The line the primary caret is on, wherever that is.
    pub primary_line: u64,
    /// The primary caret's column, in UTF-16 units.
    pub primary_column: u32,
    /// The lines, in order.
    pub lines: Vec<ViewLine>,
    text: String,
    carets: Vec<LineCaret>,
    spans: Vec<LineSpan>,
}

/// The bytes of `line` without its line ending: a carriage return before
/// the line break is part of the ending, not something to draw. The
/// second range is the line with its ending.
fn content_of(rope: &Rope, line: usize) -> (Range<usize>, Range<usize>) {
    let whole = rope.line_range(line);
    let ends_in_cr = whole.end > whole.start && rope.char_at(whole.end - 1) == Some('\r');
    (whole.start..whole.end - usize::from(ends_in_cr), whole)
}

/// How many UTF-16 units `text` is.
fn units(text: &str) -> usize {
    text.bytes()
        .map(|byte| usize::from(byte & 0xC0 != 0x80) + usize::from(byte >= 0xF0))
        .sum()
}

impl Viewport {
    /// The text of `line`, without its line ending.
    #[must_use]
    pub fn text(&self, line: &ViewLine) -> &str {
        self.text.get(line.text.clone()).unwrap_or("")
    }

    /// The carets on `line`, in order.
    #[must_use]
    pub fn carets(&self, line: &ViewLine) -> &[LineCaret] {
        self.carets.get(line.carets.clone()).unwrap_or(&[])
    }

    /// The selected stretches of `line`, in order.
    #[must_use]
    pub fn selections(&self, line: &ViewLine) -> &[LineSpan] {
        self.spans.get(line.spans.clone()).unwrap_or(&[])
    }

    /// Empties this viewport and says where `selections`' primary caret
    /// is.
    fn begin(&mut self, rope: &Rope, selections: &Selections, first_line: u64) {
        let primary = selections.primary();
        self.total_lines = rope.len_lines() as u64;
        self.first_line = first_line;
        self.lines.clear();
        self.text.clear();
        self.carets.clear();
        self.spans.clear();

        let primary_line = rope.byte_to_line(primary.head);
        self.primary_line = primary_line as u64;
        // Saturating: a caret four thousand million columns along a line
        // is further than this field can say, and than anything shows.
        self.primary_column = u32::try_from(
            rope.byte_to_utf16(primary.head) - rope.byte_to_utf16(rope.line_to_byte(primary_line)),
        )
        .unwrap_or(u32::MAX);
    }

    /// Refills this viewport with `count` lines of `buffer` from
    /// `first_line`, with the carets and selections of its view number
    /// `view`, reusing the viewport's storage. A line longer than
    /// [`MAX_LINE_BYTES`] comes marked long, with its length and nothing
    /// else.
    pub fn fill(&mut self, buffer: &Buffer, view: usize, first_line: u64, count: u32) {
        let rope = buffer.text();
        let selections = buffer
            .selections_of(view)
            .unwrap_or_else(|| buffer.selections());
        self.revision = buffer.revision();
        self.begin(rope, selections, first_line);

        let first = usize::try_from(first_line).unwrap_or(usize::MAX);
        let last = first.saturating_add(count as usize).min(rope.len_lines());
        let items = selections.items();
        // Selections are in order; skip the ones that end above the window.
        let mut next = match (first..last).next() {
            Some(line) => {
                let window_start = rope.line_to_byte(line);
                items.partition_point(|item| item.end() < window_start)
            }
            None => return,
        };

        for line in first..last {
            let (content, whole) = content_of(rope, line);
            if content.len() > MAX_LINE_BYTES {
                let length = rope.byte_to_utf16(content.end) - rope.byte_to_utf16(content.start);
                self.lines.push(ViewLine {
                    long: true,
                    length: length as u64,
                    start: 0,
                    text: self.text.len()..self.text.len(),
                    carets: self.carets.len()..self.carets.len(),
                    spans: self.spans.len()..self.spans.len(),
                });
                continue;
            }
            let text_start = self.text.len();
            for chunk in rope.chunks(content.clone()) {
                self.text.push_str(chunk);
            }
            let shown = &self.text[text_start..];
            // UTF-16 column of a byte offset on this line.
            let column = |offset: usize| -> u32 {
                let within = offset.clamp(content.start, content.end) - content.start;
                let mut within = within.min(shown.len());
                while !shown.is_char_boundary(within) {
                    within -= 1;
                }
                units(&shown[..within]) as u32
            };

            let (carets_start, spans_start) = (self.carets.len(), self.spans.len());
            // The line owns its content and its line break: `whole.end` is
            // where the break is (or the end of the text), and the next
            // line's first byte is one past it.
            while next < items.len() && items[next].end() < content.start {
                next += 1;
            }
            let mut index = next;
            while index < items.len() && items[index].start() <= whole.end {
                let item = items[index];
                if !item.is_empty() && item.end() > content.start {
                    // Selected on this line: from where it enters to where
                    // it leaves, and whether it takes the line break.
                    let through = item.end() > content.end;
                    let (start, end) = (column(item.start()), column(item.end()));
                    if start != end || through {
                        self.spans.push(LineSpan {
                            start,
                            end,
                            through_line_end: through,
                        });
                    }
                }
                if item.head >= content.start && item.head <= whole.end {
                    let primary = index == selections.primary_index();
                    self.carets.push(LineCaret {
                        column: column(item.head),
                        primary,
                    });
                }
                index += 1;
            }

            self.lines.push(ViewLine {
                long: false,
                length: units(shown) as u64,
                start: 0,
                text: text_start..self.text.len(),
                carets: carets_start..self.carets.len(),
                spans: spans_start..self.spans.len(),
            });
        }
    }

    /// Refills this viewport with one slice of one line of `buffer`: the
    /// text of `column_count` columns of `line` from `start_column`, with
    /// the carets and the parts of the selections of view number `view`
    /// that are in it, their columns counted from the slice's start.
    /// False if the document has no such line.
    ///
    /// A slice does not start or end inside a character, or between a
    /// character and what combines with it: each end is moved back to
    /// the nearest place a caret can be. So slices asked for end to end
    /// are the whole line, each character in the slice it starts in, and
    /// a slice may start a little before where it was asked to;
    /// [`ViewLine::start`] says where. A slice from past the end of the
    /// line is empty and starts at the line's end.
    ///
    /// A caret exactly where a slice ends is in that slice and in the
    /// one after it: whoever draws them knows which end it is drawing.
    pub fn fill_slice(
        &mut self,
        buffer: &Buffer,
        view: usize,
        line: u64,
        start_column: u64,
        column_count: u32,
    ) -> bool {
        let rope = buffer.text();
        let Ok(line_index) = usize::try_from(line) else {
            return false;
        };
        if line_index >= rope.len_lines() {
            return false;
        }
        let selections = buffer
            .selections_of(view)
            .unwrap_or_else(|| buffer.selections());
        self.revision = buffer.revision();
        self.begin(rope, selections, line);

        let (content, _) = content_of(rope, line_index);
        let line_units = rope.byte_to_utf16(content.start);
        let length = rope.byte_to_utf16(content.end) - line_units;
        // The byte where a caret can be at or before `column` of the line.
        let edge = |column: u64| -> usize {
            let column = usize::try_from(column).unwrap_or(usize::MAX).min(length);
            let offset = rope
                .utf16_to_byte(line_units + column)
                .clamp(content.start, content.end);
            floor_grapheme(rope, rope.floor_char_boundary(offset)).max(content.start)
        };
        let from = edge(start_column);
        let to = edge(start_column.saturating_add(u64::from(column_count))).max(from);
        let from_units = rope.byte_to_utf16(from);
        // The column, in the slice, of a byte offset in it.
        let column = |offset: usize| -> u32 {
            u32::try_from(rope.byte_to_utf16(offset.clamp(from, to)) - from_units)
                .unwrap_or(u32::MAX)
        };

        for chunk in rope.chunks(from..to) {
            self.text.push_str(chunk);
        }
        let items = selections.items();
        let mut index = items.partition_point(|item| item.end() < from);
        while index < items.len() && items[index].start() <= to {
            let item = items[index];
            if !item.is_empty() {
                // Selected in this slice: from where the selection enters
                // it to where it leaves. The line break shows as selected
                // only in a slice that reaches it.
                let (low, high) = (item.start().max(from), item.end().min(to));
                let through = item.end() > content.end && to == content.end;
                if low < high || (through && low == high) {
                    self.spans.push(LineSpan {
                        start: column(low),
                        end: column(high),
                        through_line_end: through,
                    });
                }
            }
            if item.head >= from && item.head <= to {
                self.carets.push(LineCaret {
                    column: column(item.head),
                    primary: index == selections.primary_index(),
                });
            }
            index += 1;
        }

        self.lines.push(ViewLine {
            long: content.len() > MAX_LINE_BYTES,
            length: length as u64,
            start: (from_units - line_units) as u64,
            text: 0..self.text.len(),
            carets: 0..self.carets.len(),
            spans: 0..self.spans.len(),
        });
        true
    }
}
