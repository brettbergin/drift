import CoreText
import Foundation

/// A stretch of a line too long to shape whole, shaped by itself and
/// placed on a grid.
///
/// A long line is drawn a screen's worth at a time, so nothing can
/// measure how far along the line a stretch of it starts: that would be
/// shaping everything before it. Instead a long line is on a grid of the
/// font's character width. A slice starts at its first column times that
/// width, and has its number of columns times that width to be drawn in.
///
/// Text in a monospaced font fits its cells exactly. Text that is wider
/// than its cells (ideographs, a fallback font) is narrowed to fit, so
/// that slices never run into each other and where a character is drawn
/// is still where a click finds it. Text that is narrower is left as it
/// is, with space after it.
struct GridSlice {
    /// The column of the line this slice starts at.
    let start: Int
    /// How many columns (UTF-16 units) it holds.
    let units: Int
    /// The slice's text, shaped. Its string indexes are columns of the
    /// slice, from zero.
    let line: CTLine
    /// The width of a cell: the font's character width.
    let cell: CGFloat
    /// How much the shaped text is narrowed to fit: 1 unless it is wider
    /// than its cells.
    let scale: CGFloat

    init(start: Int, line: CTLine, cell: CGFloat) {
        self.start = start
        self.line = line
        self.cell = cell
        units = CTLineGetStringRange(line).length
        let room = CGFloat(units) * cell
        let natural = CGFloat(CTLineGetTypographicBounds(line, nil, nil, nil))
        scale = natural > room && natural > 0 ? room / natural : 1
    }

    /// The column after the slice's last.
    var end: Int { start + units }

    /// How far from the slice's left edge the column `local` of the slice
    /// is drawn. A column outside the slice is its nearest end.
    func offset(ofLocal local: Int) -> CGFloat {
        CGFloat(CTLineGetOffsetForStringIndex(line, min(max(local, 0), units), nil)) * scale
    }

    /// How far from the slice's left edge `column` of the line is drawn.
    func offset(of column: Int) -> CGFloat {
        offset(ofLocal: column - start)
    }

    /// The column of the line nearest to `x` points from the slice's left
    /// edge, among the slice's.
    func column(at x: CGFloat) -> Int {
        guard x > 0, units > 0 else { return start }
        let index = CTLineGetStringIndexForPosition(line, CGPoint(x: x / scale, y: 0))
        return start + min(max(index, 0), units)
    }
}
