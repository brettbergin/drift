import Foundation
import Testing
@testable import DriftCore

/// What Peek Definition shows: which place, how it is titled, and how
/// much of it there is room for.
@Suite("Peek")
struct PeekTests {
    private func target(_ path: String?, line: UInt64, of count: Int = 1) -> PeekTarget {
        PeekTarget(name: "Widget", path: path, position: TextPosition(line: line, column: 6), count: count)
    }

    @Test("The title names what is shown, the file it is in, and the line, counted from 1")
    func title() {
        #expect(target("/p/web/main.ts", line: 2).title(showing: "web/main.ts") == "Widget   web/main.ts:3")
    }

    @Test("A definition in the document itself is titled by its line alone")
    func titleHere() {
        #expect(target(nil, line: 6).title(showing: nil) == "Widget   Ln 7")
    }

    @Test("Of several definitions the first is shown, and the title says how many there are")
    func titleOfSeveral() {
        #expect(target("/p/a.py", line: 0, of: 3).title(showing: "a.py") == "Widget   a.py:1   1 of 3")
    }

    @Test("As many lines are shown as there is room for, up to twelve, and never more than the file has")
    func lines() {
        #expect(PeekLayout.lines(inFile: 400, room: 30) == 12)
        #expect(PeekLayout.lines(inFile: 400, room: 7) == 7)
        #expect(PeekLayout.lines(inFile: 4, room: 30) == 4)
        #expect(PeekLayout.lines(inFile: 400, room: 0) == 1, "one line, at the least")
        #expect(PeekLayout.lines(inFile: 0, room: 30) == 1)
    }
}
