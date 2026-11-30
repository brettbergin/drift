//! An estimate of how many rows a document takes when its lines are
//! wrapped, from the lengths of the lines alone.
//!
//! The shell does the wrapping, with its font, and measures only the
//! lines it shows. Its scroll bar needs the whole document: roughly how
//! many rows are above the view and how many there are in all. Counting
//! by length gets close enough for that, in one pass over the text, with
//! no font.

use drift_rope::Rope;

/// The largest text, in bytes, that is counted. Past this the pass
/// would be long enough to notice, and there is no estimate.
pub const MAX_ESTIMATE_BYTES: usize = 16 << 20;

/// How many rows a line of `units` UTF-16 units takes in rows of
/// `columns`, when it starts with `indent` units of spaces and tabs.
///
/// A line that fits is one row. A longer one fills its first row, and
/// its other rows are narrower by its indentation, because the shell
/// starts them under the line's own first character; unless that is more
/// than half way across, when the shell starts them at the edge. This is
/// the shell's rule with every character one column wide and no care for
/// where words end, which is where the two can differ.
fn rows(units: u32, indent: u32, columns: u32) -> u32 {
    if units <= columns {
        return 1;
    }
    let hang = if indent < units && indent.saturating_mul(2) <= columns {
        indent
    } else {
        0
    };
    1u32.saturating_add((units - columns).div_ceil(columns - hang))
}

/// The estimated rows of a document, summed over blocks of lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowEstimate {
    /// How many lines the document has.
    pub lines: u64,
    /// How many lines each entry of `rows` covers. The last may cover
    /// fewer.
    pub block: u32,
    /// The estimated rows of each block of lines, in order.
    pub rows: Vec<u32>,
}

impl RowEstimate {
    /// Refills this estimate for `text` wrapped at `columns` characters,
    /// in blocks of `block` lines, reusing its storage. The lines in
    /// `hidden` (stretches of them, each its first and last line, in
    /// order) are folded away and take no rows. False, with the
    /// estimate left empty, when there are no columns or no block to
    /// count in, or the text is larger than [`MAX_ESTIMATE_BYTES`].
    pub fn fill(
        &mut self,
        text: &Rope,
        columns: u32,
        block: u32,
        hidden: &[(usize, usize)],
    ) -> bool {
        self.lines = 0;
        self.block = block;
        self.rows.clear();
        if columns == 0 || block == 0 || text.len_bytes() > MAX_ESTIMATE_BYTES {
            return false;
        }

        // One line at a time, as its bytes go by.
        let mut units = 0u32;
        let mut indent = 0u32;
        let mut in_indent = true;
        let mut ended_in_cr = false;
        // The stretch of hidden lines the line being counted is in, or
        // that comes next.
        let mut stretch = 0;
        let mut finish = |units: u32, indent: u32, ended_in_cr: bool, estimate: &mut Self| {
            // A carriage return before the break is part of the break.
            let units = units - u32::from(ended_in_cr);
            let line = estimate.lines as usize;
            while stretch < hidden.len() && hidden[stretch].1 < line {
                stretch += 1;
            }
            let folded = stretch < hidden.len() && hidden[stretch].0 <= line;
            let rows = if folded {
                0
            } else {
                rows(units, indent.min(units), columns)
            };
            if estimate.lines.is_multiple_of(u64::from(block)) {
                estimate.rows.push(0);
            }
            if let Some(last) = estimate.rows.last_mut() {
                *last = last.saturating_add(rows);
            }
            estimate.lines += 1;
        };
        for chunk in text.chunks(0..text.len_bytes()) {
            for &byte in chunk.as_bytes() {
                if byte == b'\n' {
                    finish(units, indent, ended_in_cr, self);
                    (units, indent, in_indent, ended_in_cr) = (0, 0, true, false);
                    continue;
                }
                if in_indent {
                    if byte == b' ' || byte == b'\t' {
                        indent += 1;
                    } else {
                        in_indent = false;
                    }
                }
                // A UTF-16 unit for each character, and two for one
                // outside the basic plane, which is four bytes here.
                let starts_character = byte & 0xC0 != 0x80;
                units = units.saturating_add(u32::from(starts_character) + u32::from(byte >= 0xF0));
                ended_in_cr = byte == b'\r';
            }
        }
        // What follows the last line break is a line, even when empty.
        finish(units, indent, ended_in_cr, self);
        true
    }
}
