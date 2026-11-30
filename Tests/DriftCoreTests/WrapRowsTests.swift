import Foundation
import Testing
@testable import DriftCore

/// A line broken into rows: which row a column is on.
@Suite("LineRows")
struct LineRowsTests {
    @Test("A line that fits is one row")
    func oneRow() {
        let rows = LineRows(length: 7)
        #expect(rows.count == 1)
        #expect(rows.starts == [0])
        #expect(rows.row(of: 0) == 0)
        #expect(rows.row(of: 7) == 0)
        #expect(rows.columns(of: 0) == 0..<7)
    }

    @Test("An empty line is one row")
    func emptyLine() {
        for rows in [LineRows(length: 0), LineRows(starts: [], length: 0), LineRows(starts: [0, 0], length: 0)] {
            #expect(rows.count == 1)
            #expect(rows.row(of: 0) == 0)
            #expect(rows.columns(of: 0) == 0..<0)
        }
    }

    @Test("A column where a row starts is on that row, not at the end of the one before")
    func rowOfAColumn() {
        let rows = LineRows(starts: [0, 10, 20], length: 25)
        #expect(rows.count == 3)
        #expect(rows.row(of: 0) == 0)
        #expect(rows.row(of: 9) == 0)
        #expect(rows.row(of: 10) == 1)
        #expect(rows.row(of: 19) == 1)
        #expect(rows.row(of: 20) == 2)
        #expect(rows.row(of: 25) == 2, "the end of the line is on its last row")
        #expect(rows.row(of: 99) == 2)
        #expect(rows.row(of: -1) == 0)
    }

    @Test("A row's columns run to the start of the next row, or the end of the line")
    func columnsOfARow() {
        let rows = LineRows(starts: [0, 10, 20], length: 25)
        #expect(rows.columns(of: 0) == 0..<10)
        #expect(rows.columns(of: 1) == 10..<20)
        #expect(rows.columns(of: 2) == 20..<25)
        #expect(rows.columns(of: 7) == 20..<25, "past the last row is the last row")
        #expect(rows.columns(of: -1) == 0..<10)
    }

    @Test("Breaks that are out of order, repeated, or outside the line are dropped")
    func badBreaks() {
        #expect(LineRows(starts: [5, 3, 3, 40, 12], length: 20).starts == [0, 5, 12])
        #expect(LineRows(starts: [0, 20], length: 20).starts == [0], "a row needs something on it")
        #expect(LineRows(starts: [-4, 0, 6], length: 9).starts == [0, 6])
        #expect(LineRows(starts: [0, 4], length: -3) == LineRows(length: 0))
    }
}

/// Scrolling a wrapped document. Lines take different numbers of rows,
/// and nobody has counted the rows of the whole document, so the place a
/// view is scrolled to is a line and how many of its rows are above the
/// top edge.
@Suite("RowScroll")
struct RowScrollTests {
    /// Ten lines, sixteen rows.
    private static let uneven = [1, 3, 1, 2, 1, 1, 4, 1, 1, 1]

    /// A view five rows tall on `rows`, with half a row of space above
    /// the first row and below the last.
    private func scroll(_ rows: [Int] = uneven, viewRows: Double = 5, margin: Double = 0.5) -> RowScroll {
        RowScroll(lines: UInt64(rows.count), viewRows: viewRows, margin: margin) { rows[Int($0)] }
    }

    /// A hundred lines of one row each.
    private func even(viewRows: Double = 5) -> RowScroll {
        RowScroll(lines: 100, viewRows: viewRows, margin: 0.5) { _ in 1 }
    }

    private func anchor(_ line: UInt64, _ rows: Double) -> RowAnchor {
        RowAnchor(line: line, rows: rows)
    }

    @Test("The start shows the space above the first row")
    func start() {
        #expect(scroll().start == anchor(0, -0.5))
        #expect(scroll(margin: 0).start == anchor(0, 0))
    }

    @Test("The end puts the last row, and the space below it, at the bottom")
    func end() {
        // 4.5 rows of text above the bottom margin: the last three lines
        // and a row and a half of the four-row line.
        #expect(scroll().end == anchor(6, 2.5))
        #expect(even().end == anchor(95, 0.5))
    }

    @Test("A document that fits in the view cannot be scrolled")
    func fits() {
        let short = scroll([1, 2, 1])
        #expect(short.end == short.start)
        #expect(short.moved(short.start, by: 3) == short.start)
        // A little too tall for the view: a little to scroll.
        let nearly = scroll([1, 2, 1], viewRows: 4.5)
        #expect(nearly.end == anchor(0, 0))
    }

    @Test("Moving counts rows, through lines of any number of rows")
    func moving() {
        let scroll = scroll()
        #expect(scroll.moved(scroll.start, by: 0.5) == anchor(0, 0))
        #expect(scroll.moved(anchor(0, 0), by: 1) == anchor(1, 0))
        #expect(scroll.moved(anchor(1, 0), by: 2.5) == anchor(1, 2.5))
        #expect(scroll.moved(anchor(1, 0), by: 3) == anchor(2, 0))
        #expect(scroll.moved(anchor(2, 0), by: -1) == anchor(1, 2))
        #expect(scroll.moved(anchor(3, 1), by: -5.5) == anchor(0, 0.5))
        #expect(scroll.moved(anchor(1, 2), by: 0) == anchor(1, 2))
    }

    @Test("Moving stops at the start and at the end")
    func movingStops() {
        let scroll = scroll()
        #expect(scroll.moved(anchor(1, 0.25), by: -5) == scroll.start)
        #expect(scroll.moved(anchor(5, 0), by: 100) == scroll.end)
        #expect(scroll.moved(scroll.end, by: 0.01) == scroll.end)
        #expect(scroll.moved(scroll.start, by: -0.01) == scroll.start)
    }

    @Test("A place that is not one is brought to the nearest that is")
    func clamping() {
        let scroll = scroll()
        // More rows than the line has: they belong to the lines after it.
        #expect(scroll.clamped(anchor(3, 5)) == anchor(6, 1))
        #expect(scroll.clamped(anchor(9, 0)) == scroll.end)
        #expect(scroll.clamped(anchor(99, 0)) == scroll.end)
        #expect(scroll.clamped(anchor(0, -3)) == scroll.start)
        #expect(scroll.clamped(anchor(2, -1)) == anchor(1, 2), "rows before a line belong to the line before it")
        #expect(scroll.clamped(anchor(1, 1.5)) == anchor(1, 1.5))
    }

    @Test("How far below the top edge a row is")
    func distance() {
        let scroll = scroll()
        #expect(scroll.distance(to: 0, row: 0, from: scroll.start) == 0.5)
        #expect(scroll.distance(to: 1, row: 2, from: scroll.start) == 3.5)
        #expect(scroll.distance(to: 6, row: 3, from: anchor(6, 2.5)) == 0.5)
        #expect(scroll.distance(to: 0, row: 0, from: anchor(1, 2.5)) == -3.5, "above the edge")
        #expect(scroll.distance(to: 1, row: 0, from: anchor(1, 2.5)) == -2.5)
    }

    @Test("A row many views away is not measured")
    func farAway() {
        let scroll = even()
        #expect(scroll.distance(to: 50, row: 0, from: anchor(0, 0)) == nil)
        #expect(scroll.distance(to: 0, row: 0, from: anchor(50, 0)) == nil)
        #expect(scroll.distance(to: 4, row: 0, from: anchor(0, 0)) == 4)
    }

    @Test("Showing a row that is already in view moves nothing")
    func revealingWhatIsShown() {
        let scroll = scroll()
        // Its bottom, and the space below, just fit.
        #expect(scroll.revealing(line: 1, row: 2, from: scroll.start) == scroll.start)
        #expect(scroll.revealing(line: 0, row: 0, from: scroll.start) == scroll.start)
    }

    @Test("Showing a row below the view brings it to the bottom, with the space below it")
    func revealingBelow() {
        let scroll = scroll()
        #expect(scroll.revealing(line: 2, row: 0, from: scroll.start) == anchor(0, 0.5))
        // Far below: the row ends up where a nearer one would.
        let far = even()
        let shown = far.revealing(line: 50, row: 0, from: far.start)
        #expect(shown == anchor(46, 0.5))
        #expect(far.distance(to: 50, row: 0, from: shown) == 3.5)
    }

    @Test("Showing a row above the view brings it to the top, with the space above it")
    func revealingAbove() {
        let scroll = scroll()
        let shown = scroll.revealing(line: 1, row: 0, from: anchor(3, 1))
        #expect(shown == anchor(0, 0.5))
        #expect(scroll.distance(to: 1, row: 0, from: shown) == 0.5)
        #expect(scroll.revealing(line: 0, row: 0, from: anchor(3, 1)) == scroll.start)
        let far = even()
        #expect(far.revealing(line: 10, row: 0, from: anchor(80, 0)) == anchor(9, 0.5))
    }

    @Test("Showing the last row goes to the end")
    func revealingTheEnd() {
        let scroll = scroll()
        #expect(scroll.revealing(line: 9, row: 0, from: scroll.start) == scroll.end)
        let far = even()
        #expect(far.revealing(line: 99, row: 0, from: far.start) == far.end)
    }

    @Test("The row at a height in the view")
    func rowAtAHeight() {
        let scroll = scroll()
        func row(_ rows: Double, from anchor: RowAnchor) -> [UInt64] {
            let found = scroll.row(at: rows, from: anchor)
            return [found.line, UInt64(found.row)]
        }
        #expect(row(0.2, from: anchor(1, 1)) == [1, 1])
        #expect(row(1.5, from: anchor(1, 1)) == [1, 2])
        #expect(row(2.0, from: anchor(1, 1)) == [2, 0])
        #expect(row(-1.5, from: anchor(1, 1)) == [0, 0])
        #expect(row(-10, from: anchor(1, 1)) == [0, 0], "above the text is its first row")
        #expect(row(100, from: anchor(1, 1)) == [9, 0], "below the text is its last row")
        #expect(row(0.2, from: scroll.start) == [0, 0], "in the space above the first row")
        #expect(row(4.2, from: anchor(6, 0)) == [7, 0])
        #expect(row(3.9, from: anchor(6, 0)) == [6, 3])
    }

    @Test("A place is also a distance in lines, each line counting as one however it wraps")
    func offsets() {
        let scroll = scroll()
        #expect(scroll.extent == 11, "ten lines and the space at both ends")
        #expect(scroll.offset(of: scroll.start) == 0)
        #expect(scroll.offset(of: anchor(0, 0)) == 0.5)
        #expect(scroll.offset(of: anchor(1, 1.5)) == 2.0, "half way through the three-row line")
        #expect(scroll.offset(of: scroll.end) == 7.125)
    }

    @Test("And a distance in lines is a place")
    func placesFromOffsets() {
        let scroll = scroll()
        #expect(scroll.anchor(atOffset: 2.0) == anchor(1, 1.5))
        #expect(scroll.anchor(atOffset: 0.25) == anchor(0, -0.25))
        #expect(scroll.anchor(atOffset: 0.5) == anchor(0, 0))
        #expect(scroll.anchor(atOffset: -5) == scroll.start)
        #expect(scroll.anchor(atOffset: 1000) == scroll.end)
        #expect(scroll.anchor(atOffset: .infinity) == scroll.end)
        #expect(scroll.anchor(atOffset: .nan) == scroll.start)
        for place in [scroll.start, anchor(0, 0), anchor(1, 0.75), anchor(3, 1), anchor(6, 2), scroll.end] {
            #expect(scroll.anchor(atOffset: scroll.offset(of: place)) == place)
        }
    }

    @Test("The same line stays at the top when its rows change")
    func offsetsSurviveRewrapping() {
        // The view got narrower: every line takes twice the rows.
        let wide = scroll()
        let narrow = scroll(Self.uneven.map { $0 * 2 })
        let place = wide.offset(of: anchor(3, 1))
        #expect(narrow.anchor(atOffset: place) == anchor(3, 2), "still half way through line 3")
    }

    @Test("A line said to have no rows counts as one")
    func nonsenseRows() {
        let scroll = RowScroll(lines: 10, viewRows: 5, margin: 0.5) { _ in 0 }
        #expect(scroll.end == anchor(5, 0.5))
        #expect(scroll.moved(anchor(0, 0), by: 2) == anchor(2, 0))
    }

    @Test("An empty document has one place")
    func nothing() {
        let scroll = RowScroll(lines: 0, viewRows: 5, margin: 0.5) { _ in 1 }
        #expect(scroll.end == scroll.start)
        #expect(scroll.clamped(anchor(4, 2)) == scroll.start)
        let found = scroll.row(at: 3, from: scroll.start)
        #expect(found.line == 0)
        #expect(found.row == 0)
    }
}

/// Moving a caret by rows. The geometry here is a grid: every character
/// one unit wide, a row every `width` characters. A real view measures
/// with its font; the rules are the same.
@Suite("RowMotion")
struct RowMotionTests {
    private struct Grid: RowGeometry {
        let lines: [String]
        let width: Int

        var lineCount: UInt64 { UInt64(lines.count) }

        func rows(of line: UInt64) -> LineRows {
            let length = lines[Int(line)].utf16.count
            return LineRows(starts: Array(stride(from: 0, to: max(length, 1), by: width)), length: length)
        }

        func x(of column: Int, on line: UInt64) -> Double {
            let rows = rows(of: line)
            return Double(column - rows.columns(of: rows.row(of: column)).lowerBound)
        }

        func column(nearest x: Double, on line: UInt64, row: Int) -> Int {
            let rows = rows(of: line)
            let columns = rows.columns(of: row)
            // The start of the next row is drawn on the next row.
            let last = row == rows.count - 1 ? columns.upperBound : columns.upperBound - 1
            guard x.isFinite else { return x > 0 ? last : columns.lowerBound }
            return min(max(columns.lowerBound + Int(x.rounded()), columns.lowerBound), last)
        }

        func leadingBlank(of line: UInt64) -> Int {
            lines[Int(line)].prefix { $0 == " " || $0 == "\t" }.utf16.count
        }
    }

    /// Twenty-five characters in rows of ten (10, 10, 5), then a short line.
    private let grid = Grid(lines: [String(repeating: "x", count: 25), "second"], width: 10)

    private func at(_ line: UInt64, _ column: UInt64) -> TextPosition {
        TextPosition(line: line, column: column)
    }

    @Test("Down goes to the next row of the same line, then to the next line")
    func down() {
        var step = RowMotion.vertical(from: at(0, 3), by: 1, goal: nil, in: grid)
        #expect(step.position == at(0, 13))
        #expect(step.goal == 3)
        step = RowMotion.vertical(from: step.position, by: 1, goal: step.goal, in: grid)
        #expect(step.position == at(0, 23))
        step = RowMotion.vertical(from: step.position, by: 1, goal: step.goal, in: grid)
        #expect(step.position == at(1, 3))
    }

    @Test("Up goes back the same way")
    func up() {
        var step = RowMotion.vertical(from: at(1, 3), by: -1, goal: nil, in: grid)
        #expect(step.position == at(0, 23))
        step = RowMotion.vertical(from: step.position, by: -1, goal: step.goal, in: grid)
        #expect(step.position == at(0, 13))
        step = RowMotion.vertical(from: step.position, by: -1, goal: step.goal, in: grid)
        #expect(step.position == at(0, 3))
    }

    @Test("The caret remembers how far right it was through rows too short for it")
    func goal() {
        // Row 2 of the long line has five characters.
        var step = RowMotion.vertical(from: at(0, 8), by: 2, goal: nil, in: grid)
        #expect(step.position == at(0, 25))
        #expect(step.goal == 8)
        step = RowMotion.vertical(from: step.position, by: 1, goal: step.goal, in: grid)
        #expect(step.position == at(1, 6))
        #expect(step.goal == 8)
        step = RowMotion.vertical(from: step.position, by: -2, goal: step.goal, in: grid)
        #expect(step.position == at(0, 18))
    }

    @Test("Without a remembered place, the caret goes straight up or down from where it is drawn")
    func noGoal() {
        // Column 25 is drawn five characters into its row.
        let step = RowMotion.vertical(from: at(0, 25), by: -1, goal: nil, in: grid)
        #expect(step.position == at(0, 15))
        #expect(step.goal == 5)
    }

    @Test("A caret where a row starts is on that row")
    func rowStarts() {
        #expect(RowMotion.vertical(from: at(0, 10), by: 1, goal: nil, in: grid).position == at(0, 20))
        #expect(RowMotion.vertical(from: at(0, 10), by: -1, goal: nil, in: grid).position == at(0, 0))
    }

    @Test("A row's last place keeps the caret on the row")
    func stayingOnTheRow() {
        // Straight down from column 9 is column 19: column 20 would be
        // drawn at the start of the row after.
        let wide = RowMotion.vertical(from: at(1, 6), by: -3, goal: 40, in: grid)
        #expect(wide.position == at(0, 9))
        #expect(wide.goal == 40)
    }

    @Test("Up from the first row is the start of the text; down from the last is its end")
    func edges() {
        let top = RowMotion.vertical(from: at(0, 3), by: -1, goal: nil, in: grid)
        #expect(top.position == at(0, 0))
        #expect(top.goal == 3, "and coming back down returns to the column")
        #expect(RowMotion.vertical(from: at(0, 13), by: -5, goal: nil, in: grid).position == at(0, 0))
        #expect(RowMotion.vertical(from: at(1, 2), by: 1, goal: nil, in: grid).position == at(1, 6))
        #expect(RowMotion.vertical(from: at(0, 3), by: 9, goal: nil, in: grid).position == at(1, 6))
    }

    @Test("Several rows at once, as a page is")
    func pages() {
        #expect(RowMotion.vertical(from: at(0, 3), by: 3, goal: nil, in: grid).position == at(1, 3))
        #expect(RowMotion.vertical(from: at(1, 3), by: -2, goal: nil, in: grid).position == at(0, 13))
        #expect(RowMotion.vertical(from: at(0, 3), by: 0, goal: nil, in: grid).position == at(0, 3))
    }

    @Test("An empty line is a row to stop on")
    func emptyLines() {
        let grid = Grid(lines: ["abcdef", "", "abcdef"], width: 10)
        var step = RowMotion.vertical(from: at(0, 4), by: 1, goal: nil, in: grid)
        #expect(step.position == at(1, 0))
        step = RowMotion.vertical(from: step.position, by: 1, goal: step.goal, in: grid)
        #expect(step.position == at(2, 4))
    }

    @Test("A position outside the text is treated as the nearest inside it")
    func outside() {
        #expect(RowMotion.vertical(from: at(9, 3), by: -1, goal: nil, in: grid).position == at(0, 23))
        #expect(RowMotion.vertical(from: at(0, 99), by: 1, goal: nil, in: grid).position == at(1, 5))
    }

    @Test("The start of a row")
    func startOfARow() {
        #expect(RowMotion.rowStart(of: at(0, 13), in: grid) == at(0, 10))
        #expect(RowMotion.rowStart(of: at(0, 10), in: grid) == at(0, 10))
        #expect(RowMotion.rowStart(of: at(0, 25), in: grid) == at(0, 20))
        #expect(RowMotion.rowStart(of: at(0, 5), in: grid) == at(0, 0))
    }

    @Test("On a line's first row, the start is where its text starts, then its very start")
    func startOfTheFirstRow() {
        let grid = Grid(lines: ["    indented and long enough to wrap"], width: 10)
        #expect(RowMotion.rowStart(of: at(0, 7), in: grid) == at(0, 4))
        #expect(RowMotion.rowStart(of: at(0, 4), in: grid) == at(0, 0))
        #expect(RowMotion.rowStart(of: at(0, 0), in: grid) == at(0, 4))
        #expect(RowMotion.rowStart(of: at(0, 2), in: grid) == at(0, 4))
        #expect(RowMotion.rowStart(of: at(0, 14), in: grid) == at(0, 10), "a later row has only its own start")
    }

    @Test("The end of a row is its last place, and the end of the line on the last row")
    func endOfARow() {
        #expect(RowMotion.rowEnd(of: at(0, 3), in: grid) == at(0, 9))
        #expect(RowMotion.rowEnd(of: at(0, 9), in: grid) == at(0, 9), "pressing End again stays")
        #expect(RowMotion.rowEnd(of: at(0, 10), in: grid) == at(0, 19))
        #expect(RowMotion.rowEnd(of: at(0, 22), in: grid) == at(0, 25))
        #expect(RowMotion.rowEnd(of: at(1, 0), in: grid) == at(1, 6))
    }

    @Test("A step goes to the row asked for, and is nothing when there is no such row")
    func steps() throws {
        let down = try #require(RowMotion.step(from: at(0, 3), by: 1, goal: nil, in: grid))
        #expect(down.position == at(0, 13))
        #expect(down.goal == 3)
        let across = try #require(RowMotion.step(from: at(0, 23), by: 1, goal: 8, in: grid))
        #expect(across.position == at(1, 6), "as far as the row goes toward where it is aiming")
        #expect(across.goal == 8)
        #expect(RowMotion.step(from: at(1, 3), by: -3, goal: nil, in: grid)?.position == at(0, 3))
        #expect(RowMotion.step(from: at(0, 3), by: 0, goal: nil, in: grid)?.position == at(0, 3))

        #expect(RowMotion.step(from: at(0, 3), by: -1, goal: nil, in: grid) == nil, "above the first row")
        #expect(RowMotion.step(from: at(1, 2), by: 1, goal: nil, in: grid) == nil, "below the last")
        #expect(RowMotion.step(from: at(0, 13), by: 3, goal: nil, in: grid) == nil)
        #expect(RowMotion.step(from: at(1, 2), by: -4, goal: nil, in: grid) == nil)
    }

    @Test("The columns of the row a position is on")
    func columnsOfARow() {
        func columns(_ position: TextPosition) -> [Int] {
            let found = RowMotion.rowColumns(at: position, in: grid)
            return [Int(found.line), found.columns.lowerBound, found.columns.upperBound]
        }
        #expect(columns(at(0, 13)) == [0, 10, 20])
        #expect(columns(at(0, 10)) == [0, 10, 20], "a row's start is on that row")
        #expect(columns(at(0, 9)) == [0, 0, 10])
        #expect(columns(at(0, 25)) == [0, 20, 25])
        #expect(columns(at(1, 0)) == [1, 0, 6])
        #expect(columns(at(9, 99)) == [1, 0, 6], "outside the text is the nearest place inside")
    }
}
