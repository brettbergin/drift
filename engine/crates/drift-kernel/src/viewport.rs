//! What the shell draws: a window of lines with their carets and
//! selections, as plain data it can read without further calls.

use std::ops::Range;

use drift_buffer::Buffer;

/// The most bytes of one line handed over for drawing. A longer line (a
/// minified file, a log record) is cut here and marked.
pub const MAX_LINE_BYTES: usize = 16 * 1024;

/// A caret on a line. Laid out for C: the shell reads these in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct LineCaret {
    /// UTF-16 units from the start of the line.
    pub column: u32,
    /// Whether this is the primary cursor, the one the view follows.
    pub primary: bool,
}

/// The part of a selection that lies on one line. Laid out for C: the
/// shell reads these in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct LineSpan {
    /// UTF-16 units from the start of the line.
    pub start: u32,
    /// UTF-16 units from the start of the line.
    pub end: u32,
    /// Whether the selection goes on past this line, so its line break is
    /// selected too.
    pub through_line_end: bool,
}

/// One line of a [`Viewport`]. Its text, carets, and selections are read
/// through the viewport.
#[derive(Clone, Debug, Default)]
pub struct ViewLine {
    /// Whether the line was longer than [`MAX_LINE_BYTES`] and was cut.
    pub truncated: bool,
    text: Range<usize>,
    carets: Range<usize>,
    spans: Range<usize>,
}

/// A window of consecutive lines of one document, at one revision.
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

    /// Refills this viewport with `count` lines of `buffer` from
    /// `first_line`, with the carets and selections of its view number
    /// `view`, reusing the viewport's storage.
    pub fn fill(&mut self, buffer: &Buffer, view: usize, first_line: u64, count: u32) {
        let rope = buffer.text();
        let selections = buffer
            .selections_of(view)
            .unwrap_or_else(|| buffer.selections());
        let primary = selections.primary();
        self.revision = buffer.revision();
        self.total_lines = rope.len_lines() as u64;
        self.first_line = first_line;
        self.lines.clear();
        self.text.clear();
        self.carets.clear();
        self.spans.clear();

        let primary_line = rope.byte_to_line(primary.head);
        self.primary_line = primary_line as u64;
        self.primary_column = (rope.byte_to_utf16(primary.head)
            - rope.byte_to_utf16(rope.line_to_byte(primary_line)))
            as u32;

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
            let whole = rope.line_range(line);
            // A carriage return before the line break is part of the line
            // ending, not something to draw.
            let ends_in_cr = whole.end > whole.start && rope.char_at(whole.end - 1) == Some('\r');
            let content = whole.start..whole.end - usize::from(ends_in_cr);
            let shown_end =
                rope.floor_char_boundary(content.end.min(content.start + MAX_LINE_BYTES));
            let text_start = self.text.len();
            for chunk in rope.chunks(content.start..shown_end) {
                self.text.push_str(chunk);
            }
            let shown = &self.text[text_start..];
            // UTF-16 column of a byte offset on this line, within what is shown.
            let column = |offset: usize| -> u32 {
                let within = offset.clamp(content.start, shown_end) - content.start;
                let mut within = within.min(shown.len());
                while !shown.is_char_boundary(within) {
                    within -= 1;
                }
                shown[..within].encode_utf16().count() as u32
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
                truncated: shown_end < content.end,
                text: text_start..self.text.len(),
                carets: carets_start..self.carets.len(),
                spans: spans_start..self.spans.len(),
            });
        }
    }
}
