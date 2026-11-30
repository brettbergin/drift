//! A notation for a buffer's text and selections in one string, so a test
//! reads as "before, action, after":
//!
//! - `|` is a caret: `ab|c`
//! - `[bc|]` is a selection whose head is at the end; `[|bc]` has it at the
//!   start
//! - several can appear; the last one written is the primary

use drift_buffer::{Buffer, Selection, Selections};

/// Builds a buffer from the notation. Text with no marker gets a caret at
/// the start.
#[allow(dead_code)]
pub fn buffer(spec: &str) -> Buffer {
    let mut text = String::new();
    let mut selections = Vec::new();
    let mut chars = spec.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '|' => selections.push(Selection::caret(text.len())),
            '[' => {
                let head_first = chars.peek() == Some(&'|');
                if head_first {
                    chars.next();
                }
                let start = text.len();
                let mut head_last = false;
                for inner in chars.by_ref() {
                    match inner {
                        ']' => break,
                        '|' => head_last = true,
                        other => text.push(other),
                    }
                }
                let end = text.len();
                assert!(
                    head_first != head_last || !head_first,
                    "mark one end of [..] with |"
                );
                if head_first {
                    selections.push(Selection::new(end, start));
                } else {
                    selections.push(Selection::new(start, end));
                }
            }
            other => text.push(other),
        }
    }
    let mut buffer = Buffer::from_text(&text);
    if !selections.is_empty() {
        let primary = selections.len() - 1;
        buffer.set_selections(Selections::new(selections, primary));
    }
    buffer
}

/// Renders a buffer back into the notation, with the cursors of the view
/// commands act on.
#[allow(dead_code)]
pub fn show(buffer: &Buffer) -> String {
    render(buffer, buffer.selections())
}

/// Renders a buffer with the cursors of one of its views.
#[allow(dead_code)]
pub fn show_view(buffer: &Buffer, view: usize) -> String {
    render(buffer, buffer.selections_of(view).expect("the view exists"))
}

fn render(buffer: &Buffer, selections: &Selections) -> String {
    let mut text = buffer.text().to_string();
    // (offset, order within the offset, marker), inserted from the back.
    let mut marks: Vec<(usize, u8, &str)> = Vec::new();
    for selection in selections.items() {
        if selection.is_empty() {
            marks.push((selection.head, 1, "|"));
        } else if selection.head > selection.anchor {
            marks.push((selection.anchor, 2, "["));
            marks.push((selection.head, 0, "|]"));
        } else {
            marks.push((selection.head, 2, "[|"));
            marks.push((selection.anchor, 0, "]"));
        }
    }
    marks.sort_by_key(|&(offset, order, _)| (offset, order));
    for (offset, _, mark) in marks.into_iter().rev() {
        text.insert_str(offset, mark);
    }
    text
}
