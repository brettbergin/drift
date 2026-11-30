import Foundation

// Soft wrap, apart from measuring text: which row of a wrapped line a
// column is on, where a view of wrapped lines is scrolled to, and where a
// caret goes when it moves by rows. The editor view measures with its
// font and asks these.

/// How one line of text is broken into rows.
///
/// The rows are listed, when something measured where each one breaks,
/// or they are even: a row for every so many columns, which is how a
/// line too long to measure is wrapped. Even rows are not listed
/// anywhere, so a line of a thousand million columns costs nothing.
public struct LineRows: Equatable, Sendable {
    private enum Breaks: Sendable {
        /// Where each row starts.
        case listed([Int])
        /// A row for every this many columns.
        case every(Int)
    }

    private let breaks: Breaks
    /// The line's length in UTF-16 units.
    public let length: Int
    /// How many rows the line takes; at least one.
    public let count: Int

    /// Rows starting at `starts`, in UTF-16 units from the start of the
    /// line. The first row starts at 0 whether or not it is given. A
    /// start that is out of order, repeated, or outside the line is
    /// dropped: a wrong break costs a row, not a crash.
    public init(starts: [Int], length: Int) {
        let length = max(length, 0)
        var kept = [0]
        for start in starts where start > kept[kept.count - 1] && start < length {
            kept.append(start)
        }
        self.init(breaks: .listed(kept), length: length, count: kept.count)
    }

    private init(breaks: Breaks, length: Int, count: Int) {
        self.breaks = breaks
        self.length = length
        self.count = count
    }

    /// A line on one row.
    public init(length: Int) {
        self.init(starts: [], length: length)
    }

    /// Rows of `columns` columns each, the last with what is left. With
    /// no columns to go by, one row.
    public init(length: Int, every columns: Int) {
        let length = max(length, 0)
        guard columns >= 1, length > columns else {
            self.init(starts: [], length: length)
            return
        }
        self.init(breaks: .every(columns), length: length, count: (length + columns - 1) / columns)
    }

    /// Where each row starts. For even rows this lists them, which for a
    /// very long line is a long list: ask `columns(of:)` instead.
    public var starts: [Int] {
        switch breaks {
        case let .listed(starts): starts
        case let .every(columns): Array(stride(from: 0, to: length, by: columns))
        }
    }

    /// The row `column` is on. A column where a row starts is on that
    /// row, not at the end of the one before: there is one place for a
    /// caret between two rows, and it is drawn at the start of the later
    /// one. A column outside the line is on its first or last row.
    public func row(of column: Int) -> Int {
        switch breaks {
        case let .every(columns):
            return min(max(column, 0) / columns, count - 1)
        case let .listed(starts):
            var low = 0
            var high = starts.count - 1
            while low < high {
                let middle = (low + high + 1) / 2
                if starts[middle] <= column {
                    low = middle
                } else {
                    high = middle - 1
                }
            }
            return low
        }
    }

    /// The columns of `row`: from its start to the start of the next row,
    /// or to the end of the line. A row outside the line is its first or
    /// last.
    public func columns(of row: Int) -> Range<Int> {
        let row = min(max(row, 0), count - 1)
        switch breaks {
        case let .every(columns):
            return row * columns..<min((row + 1) * columns, length)
        case let .listed(starts):
            return starts[row]..<(row + 1 < starts.count ? starts[row + 1] : length)
        }
    }

    /// The same rows, however each says them.
    public static func == (first: LineRows, second: LineRows) -> Bool {
        guard first.length == second.length, first.count == second.count else { return false }
        switch (first.breaks, second.breaks) {
        case let (.listed(a), .listed(b)):
            return a == b
        case let (.every(a), .every(b)):
            return a == b
        case let (.every(columns), .listed(starts)), let (.listed(starts), .every(columns)):
            return starts.indices.allSatisfy { starts[$0] == $0 * columns }
        }
    }
}

/// Where a view of wrapped lines is scrolled to: the line at its top
/// edge, and how many of that line's rows are above the edge.
public struct RowAnchor: Equatable, Sendable {
    public var line: UInt64
    /// Rows of `line` above the top edge; a fraction when a row is partly
    /// shown. Below zero only on the first line: the space above the
    /// text.
    public var rows: Double

    public init(line: UInt64, rows: Double) {
        self.line = line
        self.rows = rows
    }
}

/// Scrolling a document whose lines take different numbers of rows.
///
/// Nobody counts the rows of a whole document: that would mean measuring
/// every line. So a place is a `RowAnchor`, a line and a number of rows
/// into it, and everything here works outward from one, asking only for
/// the rows of the lines it passes. Distances are in rows.
///
/// The `rows` function is asked about a line at a time and may be asked
/// about the same line often; it should be cheap for a line it has seen.
public struct RowScroll {
    /// How many lines the document has.
    public let lines: UInt64
    /// How many rows the view shows; a fraction for a partly shown row.
    public let viewRows: Double
    /// The space above the first row and below the last, in rows.
    public let margin: Double
    private let rowsOf: (UInt64) -> Int

    public init(lines: UInt64, viewRows: Double, margin: Double, rows: @escaping (UInt64) -> Int) {
        self.lines = lines
        self.viewRows = viewRows.isFinite ? max(viewRows, 0) : 0
        self.margin = margin.isFinite ? max(margin, 0) : 0
        rowsOf = rows
    }

    private var last: UInt64 { lines == 0 ? 0 : lines - 1 }

    /// How many lines away a row can be and still be in the view: every
    /// line takes at least a row.
    private var reach: UInt64 { UInt64(min(viewRows.rounded(.up), 1_000_000)) + 1 }

    /// The rows of a line. One that is said to have none has one, and so
    /// does the one line of an empty document.
    private func count(_ line: UInt64) -> Double {
        lines == 0 ? 1 : Double(max(rowsOf(line), 1))
    }

    /// Scrolled all the way up: the space above the text is showing.
    public var start: RowAnchor {
        RowAnchor(line: 0, rows: -margin)
    }

    /// Scrolled all the way down: the last row is at the bottom of the
    /// view with the space below it. The same as `start` when everything
    /// fits.
    public var end: RowAnchor {
        // Rows of text above the bottom margin. At least one, so that in
        // a view too short for anything the last row can still be reached.
        let wanted = max(viewRows - margin, 1)
        var line = last
        var above = 0.0
        while true {
            above += count(line)
            if above >= wanted {
                return RowAnchor(line: line, rows: above - wanted)
            }
            if line == 0 {
                return RowAnchor(line: 0, rows: max(above - wanted, -margin))
            }
            line -= 1
        }
    }

    /// How long the document is counted in lines, with the space at both
    /// ends. What `offset(of:)` runs from zero toward.
    public var extent: Double {
        Double(max(lines, 1)) + 2 * margin
    }

    private static func isAfter(_ a: RowAnchor, _ b: RowAnchor) -> Bool {
        a.line > b.line || (a.line == b.line && a.rows > b.rows)
    }

    /// `anchor` with its rows inside its line: rows past the end of a
    /// line belong to the lines after it, rows before its start to the
    /// lines before.
    private func settled(_ anchor: RowAnchor) -> RowAnchor {
        var line = anchor.line
        var rows = anchor.rows
        while line < last {
            let here = count(line)
            if rows < here { break }
            rows -= here
            line += 1
        }
        while rows < 0, line > 0 {
            line -= 1
            rows += count(line)
        }
        return RowAnchor(line: line, rows: rows)
    }

    /// The nearest place to `anchor` that the view can be scrolled to.
    public func clamped(_ anchor: RowAnchor) -> RowAnchor {
        guard anchor.rows.isFinite else { return anchor.rows > 0 ? end : start }
        guard anchor.line <= last else { return end }
        let place = settled(anchor)
        if place.line == 0, place.rows < -margin { return start }
        // A place more lines from the last line than the view has rows is
        // before the end whatever those lines hold: no need to look.
        if last - place.line > reach { return place }
        let end = end
        return Self.isAfter(place, end) ? end : place
    }

    /// `anchor` scrolled down by `rows` (up, if negative), as far as the
    /// text goes. The lines passed are each asked for their rows, so this
    /// is for a distance of a few views, not for jumping across a file:
    /// `anchor(atOffset:)` does that.
    public func moved(_ anchor: RowAnchor, by rows: Double) -> RowAnchor {
        guard rows.isFinite else { return rows > 0 ? end : start }
        return clamped(RowAnchor(line: anchor.line, rows: anchor.rows + rows))
    }

    /// How many rows below the view's top edge the top of row `row` of
    /// `line` is; negative when it is above the edge. Nil when it is more
    /// than a view of lines away, which is too far to be in sight and too
    /// far to be worth counting.
    public func distance(to line: UInt64, row: Int, from anchor: RowAnchor) -> Double? {
        var rows = Double(row) - anchor.rows
        if line >= anchor.line {
            guard line - anchor.line <= reach else { return nil }
            var between = anchor.line
            while between < line {
                rows += count(between)
                between += 1
            }
        } else {
            guard anchor.line - line <= reach else { return nil }
            var between = line
            while between < anchor.line {
                rows -= count(between)
                between += 1
            }
        }
        return rows
    }

    /// The least scrolling from `anchor` that shows row `row` of `line`
    /// whole, with the margin between it and the edge it came in by.
    public func revealing(line: UInt64, row: Int, from anchor: RowAnchor) -> RowAnchor {
        let line = min(line, last)
        guard let distance = distance(to: line, row: row, from: anchor) else {
            // Out of sight: bring it to the edge it is beyond.
            let target = RowAnchor(line: line, rows: Double(row))
            return line < anchor.line ? moved(target, by: -margin) : moved(target, by: -(viewRows - 1 - margin))
        }
        if distance < margin {
            return moved(anchor, by: distance - margin)
        }
        let over = distance + 1 + margin - viewRows
        return over > 0 ? moved(anchor, by: over) : anchor
    }

    /// The row that is `rows` below the view's top edge: its line and its
    /// number in the line. Above the text is its first row; below it, its
    /// last.
    public func row(at rows: Double, from anchor: RowAnchor) -> (line: UInt64, row: Int) {
        var line = min(anchor.line, last)
        var within = anchor.rows + (rows.isFinite ? rows : 0)
        while within < 0, line > 0 {
            line -= 1
            within += count(line)
        }
        guard within >= 0 else { return (0, 0) }
        while true {
            let here = count(line)
            if within < here { return (line, Int(within)) }
            if line == last { return (line, Int(here) - 1) }
            within -= here
            line += 1
        }
    }

    /// `anchor` as a distance from the start in lines, each line counting
    /// as one however many rows it takes, and the space above the text as
    /// its own height in rows. This is the place to remember or to show
    /// on a scroll bar: it means the same line whatever the width.
    public func offset(of anchor: RowAnchor) -> Double {
        guard anchor.rows >= 0 else { return max(margin + anchor.rows, 0) }
        return margin + Double(anchor.line) + min(anchor.rows / count(anchor.line), 1)
    }

    /// The place `offset` lines from the start, as `offset(of:)` counts.
    /// Outside the text is the nearest end.
    public func anchor(atOffset offset: Double) -> RowAnchor {
        guard !offset.isNaN else { return start }
        let lines = offset - margin
        guard lines > 0 else { return RowAnchor(line: 0, rows: max(lines, -margin)) }
        guard lines < Double(last) + 1 else { return end }
        let line = UInt64(lines)
        return clamped(RowAnchor(line: line, rows: (lines - Double(line)) * count(line)))
    }
}

/// What a view knows about where its wrapped text is drawn: enough to
/// move a caret by rows. Columns are UTF-16 units from the start of a
/// line, and distances across are in whatever unit the view measures in.
public protocol RowGeometry {
    /// How many lines the document has.
    var lineCount: UInt64 { get }
    /// How `line` is broken into rows.
    func rows(of line: UInt64) -> LineRows
    /// How far from the left edge of the text `column` of `line` is
    /// drawn, on the row it is on.
    func x(of column: Int, on line: UInt64) -> Double
    /// The column on row `row` of `line` nearest to `x`, among those a
    /// caret is drawn on that row for: never the start of the next row.
    /// Plus infinity is the row's last place, minus infinity its first.
    func column(nearest x: Double, on line: UInt64, row: Int) -> Int
    /// How many columns of blank start `line`.
    func leadingBlank(of line: UInt64) -> Int
}

/// Where a caret goes when it moves by rows.
public enum RowMotion {
    /// `position` brought inside the text, with how its line is broken.
    private static func place(
        _ position: TextPosition, in geometry: some RowGeometry
    ) -> (line: UInt64, column: Int, rows: LineRows) {
        let line = min(position.line, geometry.lineCount == 0 ? 0 : geometry.lineCount - 1)
        let rows = geometry.rows(of: line)
        return (line, min(Int(clamping: position.column), rows.length), rows)
    }

    /// The place `rows` rows down from `position` (up, if negative), as
    /// near to `goal` across as the row it lands on allows; nil when the
    /// text has no such row. `goal` is how far across the caret is aiming
    /// to be, from an earlier move up or down; without one it is where
    /// the caret is drawn now. The answer carries the goal for the next
    /// move.
    public static func step(
        from position: TextPosition, by rows: Int, goal: Double?, in geometry: some RowGeometry
    ) -> (position: TextPosition, goal: Double)? {
        guard geometry.lineCount > 0 else { return nil }
        let lastLine = geometry.lineCount - 1
        var (line, column, layout) = place(position, in: geometry)
        let goal = goal ?? geometry.x(of: column, on: line)
        var row = layout.row(of: column)
        var left = rows
        while left > 0 {
            if row + 1 < layout.count {
                row += 1
            } else if line < lastLine {
                line += 1
                layout = geometry.rows(of: line)
                row = 0
            } else {
                return nil
            }
            left -= 1
        }
        while left < 0 {
            if row > 0 {
                row -= 1
            } else if line > 0 {
                line -= 1
                layout = geometry.rows(of: line)
                row = layout.count - 1
            } else {
                return nil
            }
            left += 1
        }
        column = geometry.column(nearest: goal, on: line, row: row)
        return (TextPosition(line: line, column: UInt64(column)), goal)
    }

    /// Where a caret goes when it moves `rows` rows down (up, if
    /// negative): `step`, except that up from the first row is the start
    /// of the text and down from the last is its end, as with unwrapped
    /// lines. The goal is kept either way.
    public static func vertical(
        from position: TextPosition, by rows: Int, goal: Double?, in geometry: some RowGeometry
    ) -> (position: TextPosition, goal: Double) {
        guard geometry.lineCount > 0 else { return (TextPosition(line: 0, column: 0), goal ?? 0) }
        if let step = step(from: position, by: rows, goal: goal, in: geometry) { return step }
        let (line, column, _) = place(position, in: geometry)
        let goal = goal ?? geometry.x(of: column, on: line)
        guard rows > 0 else { return (TextPosition(line: 0, column: 0), goal) }
        let lastLine = geometry.lineCount - 1
        return (TextPosition(line: lastLine, column: UInt64(geometry.rows(of: lastLine).length)), goal)
    }

    /// The row `position` is on: its line, and its columns from its
    /// start to the start of the next row, or to the end of the line.
    public static func rowColumns(
        at position: TextPosition, in geometry: some RowGeometry
    ) -> (line: UInt64, columns: Range<Int>) {
        guard geometry.lineCount > 0 else { return (0, 0..<0) }
        let (line, column, layout) = place(position, in: geometry)
        return (line, layout.columns(of: layout.row(of: column)))
    }

    /// The start of the row `position` is on. On a line's first row that
    /// is where the line's text starts, or the very start of the line if
    /// the caret is already there: the rule the unwrapped line has.
    public static func rowStart(of position: TextPosition, in geometry: some RowGeometry) -> TextPosition {
        guard geometry.lineCount > 0 else { return TextPosition(line: 0, column: 0) }
        let (line, column, layout) = place(position, in: geometry)
        let row = layout.row(of: column)
        if row > 0 {
            return TextPosition(line: line, column: UInt64(layout.columns(of: row).lowerBound))
        }
        let text = min(geometry.leadingBlank(of: line), layout.length)
        return TextPosition(line: line, column: UInt64(column == text ? 0 : text))
    }

    /// The end of the row `position` is on: the end of the line on its
    /// last row, and otherwise the last place a caret is still drawn on
    /// the row, so that asking again stays put.
    public static func rowEnd(of position: TextPosition, in geometry: some RowGeometry) -> TextPosition {
        guard geometry.lineCount > 0 else { return TextPosition(line: 0, column: 0) }
        let (line, column, layout) = place(position, in: geometry)
        let row = layout.row(of: column)
        if row == layout.count - 1 {
            return TextPosition(line: line, column: UInt64(layout.length))
        }
        return TextPosition(line: line, column: UInt64(geometry.column(nearest: .infinity, on: line, row: row)))
    }
}
