import Foundation
import Testing
@testable import DriftCore

/// The engine's estimate of a wrapped document's rows, as the scroll bar
/// uses it: how many rows are above a place in the document, and which
/// place has a given number of rows above it. Places are lines, with a
/// fraction for part way through one.
@Suite("RowEstimate")
struct RowEstimateTests {
    /// Five lines of 3, 1, 5, 1, and 1 rows.
    private func byLine() throws -> RowEstimate {
        try #require(RowEstimate(lines: 5, block: 1, rows: [3, 1, 5, 1, 1]))
    }

    /// The same five lines in blocks of two.
    private func byPairs() throws -> RowEstimate {
        try #require(RowEstimate(lines: 5, block: 2, rows: [4, 6, 1]))
    }

    @Test("The rows of the whole document")
    func total() throws {
        #expect(try byLine().total == 11)
        #expect(try byPairs().total == 11)
        #expect(RowEstimate(lines: 1, block: 1, rows: [1])?.total == 1)
    }

    @Test("The rows above a line are the rows of the lines before it")
    func rowsBefore() throws {
        let estimate = try byLine()
        #expect(estimate.rows(before: 0) == 0)
        #expect(estimate.rows(before: 1) == 3)
        #expect(estimate.rows(before: 2) == 4)
        #expect(estimate.rows(before: 3) == 9)
        #expect(estimate.rows(before: 5) == 11)
    }

    @Test("Part way through a line is that part of its rows")
    func partOfALine() throws {
        let estimate = try byLine()
        #expect(estimate.rows(before: 0.5) == 1.5)
        #expect(estimate.rows(before: 2.5) == 6.5)
        #expect(estimate.rows(before: 2.25) == 5.25)
    }

    @Test("Outside the document is its nearest end")
    func outside() throws {
        let estimate = try byLine()
        #expect(estimate.rows(before: -3) == 0)
        #expect(estimate.rows(before: 99) == 11)
        #expect(estimate.rows(before: .infinity) == 11)
        #expect(estimate.rows(before: .nan) == 0)
        #expect(estimate.line(at: -3) == 0)
        #expect(estimate.line(at: 99) == 5)
        #expect(estimate.line(at: .infinity) == 5)
        #expect(estimate.line(at: .nan) == 0)
    }

    @Test("The place with a number of rows above it")
    func lineAt() throws {
        let estimate = try byLine()
        #expect(estimate.line(at: 0) == 0)
        #expect(estimate.line(at: 1.5) == 0.5)
        #expect(estimate.line(at: 3) == 1)
        #expect(estimate.line(at: 6.5) == 2.5)
        #expect(estimate.line(at: 9) == 3)
        #expect(estimate.line(at: 11) == 5)
    }

    @Test("In a block of several lines, each line has an equal share of the block's rows")
    func blocks() throws {
        let estimate = try byPairs()
        #expect(estimate.rows(before: 1) == 2, "half of the first block's four")
        #expect(estimate.rows(before: 2) == 4)
        #expect(estimate.rows(before: 3) == 7)
        #expect(estimate.rows(before: 4) == 10)
        #expect(estimate.rows(before: 4.5) == 10.5, "the last block is one line")
        #expect(estimate.rows(before: 5) == 11)
        #expect(estimate.line(at: 2) == 1)
        #expect(estimate.line(at: 7) == 3)
        #expect(estimate.line(at: 10.5) == 4.5)
    }

    @Test("There and back is the same place", arguments: [0, 0.25, 1, 1.5, 2.75, 3, 4.5, 5])
    func roundTrip(line: Double) throws {
        for estimate in [try byLine(), try byPairs()] {
            #expect(abs(estimate.line(at: estimate.rows(before: line)) - line) < 1e-9)
        }
    }

    @Test("More lines above is never fewer rows")
    func monotonic() throws {
        let estimate = try #require(RowEstimate(lines: 7, block: 3, rows: [9, 0, 2]))
        var last = -1.0
        for step in 0...70 {
            let rows = estimate.rows(before: Double(step) / 10)
            #expect(rows >= last)
            last = rows
        }
        // A block said to have no rows is passed over, not divided by.
        #expect(estimate.line(at: 9) == 3 || estimate.line(at: 9) == 6)
        #expect(estimate.line(at: 10).isFinite)
    }

    @Test("An estimate that does not add up is not one")
    func nonsense() {
        #expect(RowEstimate(lines: 5, block: 0, rows: [11]) == nil)
        #expect(RowEstimate(lines: 5, block: 2, rows: [4, 6]) == nil, "three blocks cover five lines in twos")
        #expect(RowEstimate(lines: 5, block: 2, rows: [4, 6, 1, 1]) == nil)
        #expect(RowEstimate(lines: 0, block: 1, rows: []) == nil, "a document has a line")
        #expect(RowEstimate(lines: 5, block: 100, rows: [11]) != nil)
    }

    // MARK: From the engine

    @Test("The engine estimates the rows of a document's lines")
    func fromTheEngine() throws {
        let session = try EngineSession()
        let long = String(repeating: "x", count: 45)
        let wide = String(repeating: "x", count: 100)
        let document = try EditorDocument.untitled(in: session, text: "\(long)\nshort\n\(wide)")
        let byLine = try #require(session.rowEstimate(view: document.view, columns: 20, block: 1))
        #expect(byLine.lines == 3)
        #expect(byLine.block == 1)
        #expect(byLine.rows == [3, 1, 5])
        #expect(byLine.total == 9)
        #expect(session.rowEstimate(view: document.view, columns: 20, block: 2)?.rows == [4, 5])
        #expect(session.rowEstimate(view: document.id, columns: 20, block: 1)?.rows == [3, 1, 5], "by the document's id")
    }

    @Test("It follows the text")
    func followsEdits() throws {
        let session = try EngineSession()
        let document = try EditorDocument.untitled(in: session)
        #expect(session.rowEstimate(view: document.view, columns: 20, block: 1)?.rows == [1])
        try document.insert(String(repeating: "x", count: 41))
        #expect(session.rowEstimate(view: document.view, columns: 20, block: 1)?.rows == [3])
    }

    @Test("With nothing to estimate there is no estimate")
    func noEstimate() throws {
        let session = try EngineSession()
        let document = try EditorDocument.untitled(in: session, text: "text")
        #expect(session.rowEstimate(view: document.view + 100, columns: 20, block: 1) == nil)
        #expect(session.rowEstimate(view: document.view, columns: 0, block: 1) == nil)
        #expect(session.rowEstimate(view: document.view, columns: 20, block: 0) == nil)
        #expect(session.rowEstimate(view: document.view, columns: -5, block: 1) == nil)
    }
}
