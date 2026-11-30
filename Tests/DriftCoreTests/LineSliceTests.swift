import CDrift
import Foundation
import Testing
@testable import DriftCore

/// Rows of an even number of columns, which is how a line too long to
/// typeset is wrapped: nothing is measured, so nothing is listed.
@Suite("LineRows of even rows")
struct EvenLineRowsTests {
    @Test("A row for every so many columns, the last with what is left")
    func rows() {
        let rows = LineRows(length: 45, every: 20)
        #expect(rows.count == 3)
        #expect(rows.length == 45)
        #expect(rows.starts == [0, 20, 40])
        #expect(rows.columns(of: 0) == 0..<20)
        #expect(rows.columns(of: 1) == 20..<40)
        #expect(rows.columns(of: 2) == 40..<45)
        #expect(rows.columns(of: 9) == 40..<45)
        #expect(rows.columns(of: -1) == 0..<20)
    }

    @Test("A column where a row starts is on that row; the end of the line is on the last")
    func rowOfAColumn() {
        let rows = LineRows(length: 45, every: 20)
        #expect(rows.row(of: 0) == 0)
        #expect(rows.row(of: 19) == 0)
        #expect(rows.row(of: 20) == 1)
        #expect(rows.row(of: 44) == 2)
        #expect(rows.row(of: 45) == 2)
        #expect(rows.row(of: 99) == 2)
        #expect(rows.row(of: -1) == 0)
        // A line that fills its last row exactly has no empty row after it.
        let full = LineRows(length: 40, every: 20)
        #expect(full.count == 2)
        #expect(full.row(of: 40) == 1)
        #expect(full.columns(of: 1) == 20..<40)
    }

    @Test("A short or empty line is one row, and so is one with no columns to go by")
    func oneRow() {
        #expect(LineRows(length: 7, every: 20).count == 1)
        #expect(LineRows(length: 0, every: 20).count == 1)
        #expect(LineRows(length: 0, every: 20).columns(of: 0) == 0..<0)
        #expect(LineRows(length: 45, every: 0).count == 1)
        #expect(LineRows(length: 45, every: -3).columns(of: 0) == 0..<45)
    }

    @Test("A line of a thousand million columns has its rows without anything being listed")
    func huge() {
        let rows = LineRows(length: 1_000_000_000, every: 100)
        #expect(rows.count == 10_000_000)
        #expect(rows.row(of: 999_999_950) == 9_999_999)
        #expect(rows.columns(of: 5_000_000) == 500_000_000..<500_000_100)
    }

    @Test("Even rows and the same rows listed are the same rows")
    func equality() {
        #expect(LineRows(length: 45, every: 20) == LineRows(starts: [0, 20, 40], length: 45))
        #expect(LineRows(length: 45, every: 20) != LineRows(starts: [0, 20], length: 45))
        #expect(LineRows(length: 45, every: 20) == LineRows(length: 45, every: 20))
        #expect(LineRows(length: 45, every: 20) != LineRows(length: 45, every: 15))
    }
}

/// A long line's text through the session, in slices.
@Suite("Line slices")
struct LineSliceTests {
    private func ruler(_ count: Int) -> String {
        String((0..<count).map { Character(UnicodeScalar(UInt8(48 + $0 % 10))) })
    }

    private func string(_ line: DriftLine) -> String {
        String(decoding: UnsafeBufferPointer(start: line.text, count: Int(line.text_len)), as: UTF8.self)
    }

    @Test("A long line comes without its text, and a slice has the part asked for")
    func slices() throws {
        let session = try EngineSession()
        let document = try EditorDocument.untitled(in: session, text: ruler(60000) + "\nnext")
        try document.setCursor(TextPosition(line: 0, column: 50005))

        let seen = session.withViewport(view: document.view, firstLine: 0, count: 2) { viewport in
            (viewport.lines[0].is_long, viewport.lines[0].length, viewport.lines[0].text_len, viewport.lines[1].is_long)
        }
        #expect(seen?.0 == true)
        #expect(seen?.1 == 60000)
        #expect(seen?.2 == 0)
        #expect(seen?.3 == false)

        let slice = session.withLineSlice(view: document.view, line: 0, start: 50000, count: 10) { line in
            (string(line), line.start, line.length, line.caret_count, line.carets[0].column)
        }
        #expect(slice?.0 == "0123456789")
        #expect(slice?.1 == 50000)
        #expect(slice?.2 == 60000)
        #expect(slice?.3 == 1)
        #expect(slice?.4 == 5)
    }

    @Test("Asking for a slice does not disturb a viewport that is being read")
    func nested() throws {
        let session = try EngineSession()
        let document = try EditorDocument.untitled(in: session, text: ruler(60000) + "\nnext")
        let both = session.withViewport(view: document.view, firstLine: 0, count: 2) { viewport -> [String] in
            let inner = session.withLineSlice(view: document.view, line: 0, start: 10, count: 5) { string($0) } ?? "?"
            return [inner, string(viewport.lines[1])]
        }
        #expect(both == ["01234", "next"])
    }

    @Test("There is no slice of a line that is not there")
    func missing() throws {
        let session = try EngineSession()
        let document = try EditorDocument.untitled(in: session, text: "one")
        #expect(session.withLineSlice(view: document.view, line: 5, start: 0, count: 10) { _ in true } == nil)
        #expect(session.withLineSlice(view: document.view + 100, line: 0, start: 0, count: 10) { _ in true } == nil)
        #expect(session.withLineSlice(view: document.view, line: 0, start: 1, count: 10) { string($0) } == "ne")
    }
}
