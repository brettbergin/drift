import AppKit
import CoreText
import DriftCore

/// One line of a document broken into rows no wider than a view, and
/// shaped for drawing.
///
/// CoreText chooses where the rows break: between words where it can, and
/// inside a word only when the word alone is too long for a row. The rows
/// after the first start under the line's own indentation, so wrapped
/// code keeps its shape.
///
/// A line too long to typeset whole (see `GridSlice`) has a second form:
/// rows of an even number of columns, each fetched and shaped when it is
/// asked about, with no indentation and no regard for words. That is all
/// that can be said about a row of such a line without measuring the
/// megabytes before it.
///
/// Columns are UTF-16 units from the start of the line, as everywhere in
/// the shell.
final class WrappedLine {
    /// Which columns are on which row.
    let rows: LineRows
    /// One shaped row for each of `rows`. Their string indexes are
    /// columns of the whole line. Empty for a line on the grid, whose
    /// rows are fetched one at a time.
    let lines: [CTLine]
    /// How far in the rows after the first start.
    let indent: CGFloat
    private let blank: Int
    private let text: NSString
    /// For a line on the grid: its row `row`, shaped, and that row's text.
    private let grid: ((Int) -> (slice: GridSlice, text: NSString)?)?

    /// How many columns of spaces and tabs start the line.
    var leadingBlank: Int {
        guard let grid else { return blank }
        guard let first = grid(0) else { return 0 }
        var count = 0
        while count < first.text.length, first.text.character(at: count) == 0x20 || first.text.character(at: count) == 0x09 {
            count += 1
        }
        return count
    }

    /// A line of `length` columns too long to typeset, in rows of
    /// `columns` columns on the grid. `row` fetches and shapes one row.
    init(length: Int, columns: Int, row: @escaping (Int) -> (slice: GridSlice, text: NSString)?) {
        rows = LineRows(length: length, every: columns)
        lines = []
        indent = 0
        blank = 0
        text = ""
        grid = row
    }

    /// `text` in rows of at most `width` points. With no width to wrap to
    /// (a view that has no size yet) the line is one row.
    convenience init(text: String, attributes: [NSAttributedString.Key: Any], width: CGFloat) {
        self.init(attributed: NSAttributedString(string: text, attributes: attributes), width: width)
    }

    /// `attributed`, which has its font and colors, in rows of at most
    /// `width` points.
    init(attributed: NSAttributedString, width: CGFloat) {
        let text = attributed.string
        let string = text as NSString
        let length = string.length
        self.text = string
        grid = nil
        var blank = 0
        while blank < length, string.character(at: blank) == 0x20 || string.character(at: blank) == 0x09 {
            blank += 1
        }
        self.blank = blank

        guard length > 0, width > 0 else {
            lines = [CTLineCreateWithAttributedString(attributed)]
            rows = LineRows(length: length)
            indent = 0
            return
        }

        let typesetter = CTTypesetterCreateWithAttributedString(attributed)
        var starts = [0]
        var shaped: [CTLine] = []
        var hanging: CGFloat = 0
        var start = 0
        while start < length {
            let available = Double(start == 0 ? width : width - hanging)
            var count = CTTypesetterSuggestLineBreak(typesetter, start, available)
            // A row is never the line's indentation alone. When the first
            // word is too long for what is left of the first row, it is
            // cut there instead of being sent to the next row whole.
            if start == 0, count <= blank, blank < length {
                count = CTTypesetterSuggestClusterBreak(typesetter, start, available)
            }
            if count < 1 {
                // Not even one character fits: take one anyway.
                count = string.rangeOfComposedCharacterSequence(at: start).length
            }
            count = min(count, length - start)
            let row = CTTypesetterCreateLine(typesetter, CFRange(location: start, length: count))
            shaped.append(row)
            if start == 0, blank < count {
                // The rows after this one start under the line's first
                // character, unless that is more than half way across:
                // then there would be little room left to wrap into.
                let under = CGFloat(CTLineGetOffsetForStringIndex(row, blank, nil))
                hanging = under <= width / 2 ? under : 0
            }
            start += count
            if start < length { starts.append(start) }
        }
        lines = shaped
        rows = LineRows(starts: starts, length: length)
        indent = hanging
    }

    /// Where row `row` starts, from the left edge of the text.
    func left(of row: Int) -> CGFloat {
        row == 0 ? 0 : indent
    }

    /// How far from the left edge of the text `column` is drawn on row
    /// `row`. A column before the row is the row's start and one after it
    /// the row's end: the end of a selection that runs on to the next row
    /// is drawn at the end of this one.
    func x(of column: Int, row: Int) -> CGFloat {
        if let grid {
            return grid(min(max(row, 0), rows.count - 1))?.slice.offset(of: column) ?? 0
        }
        let row = min(max(row, 0), lines.count - 1)
        let columns = rows.columns(of: row)
        let index = min(max(column, columns.lowerBound), columns.upperBound)
        return left(of: row) + CGFloat(CTLineGetOffsetForStringIndex(lines[row], index, nil))
    }

    /// How far from the left edge of the text a caret at `column` is
    /// drawn, on the row it is on.
    func x(of column: Int) -> CGFloat {
        x(of: column, row: rows.row(of: column))
    }

    /// The last column a caret is drawn on row `row` for. On the last row
    /// that is the end of the line. On a row that goes on, the column
    /// after its last character is the next row's first, so it is the
    /// column before that character.
    func lastColumn(of row: Int) -> Int {
        let columns = rows.columns(of: row)
        guard row < rows.count - 1, !columns.isEmpty else { return columns.upperBound }
        if let grid {
            // The row as it was really cut, which is where a caret can be.
            guard let (slice, text) = grid(row), slice.units > 0, text.length >= slice.units else {
                return columns.lowerBound
            }
            return slice.start + text.rangeOfComposedCharacterSequence(at: slice.units - 1).location
        }
        return max(text.rangeOfComposedCharacterSequence(at: columns.upperBound - 1).location, columns.lowerBound)
    }

    /// The column on row `row` nearest to `x` points from the left edge
    /// of the text, among those a caret is drawn on that row for.
    func column(nearest x: CGFloat, row: Int) -> Int {
        if let grid {
            let row = min(max(row, 0), rows.count - 1)
            guard let slice = grid(row)?.slice else { return rows.columns(of: row).lowerBound }
            guard x > 0 else { return slice.start }
            let last = lastColumn(of: row)
            guard x.isFinite else { return last }
            return min(max(slice.column(at: x), slice.start), max(last, slice.start))
        }
        let row = min(max(row, 0), lines.count - 1)
        let columns = rows.columns(of: row)
        let last = lastColumn(of: row)
        let within = x - left(of: row)
        guard within > 0 else { return columns.lowerBound }
        guard within.isFinite else { return last }
        let index = CTLineGetStringIndexForPosition(lines[row], CGPoint(x: within, y: 0))
        return min(max(index, columns.lowerBound), last)
    }
}
