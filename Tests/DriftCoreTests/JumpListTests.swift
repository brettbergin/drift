import Foundation
import Testing
@testable import DriftCore

/// The jump list: the places a jump was made from, so that Back
/// returns to them and Forward comes back again.
@Suite("Jump list")
struct JumpListTests {
    private func place(_ path: String, _ line: UInt64, _ column: UInt64 = 0) -> JumpPlace {
        JumpPlace(path: path, document: 1, position: TextPosition(line: line, column: column))
    }

    private var a: JumpPlace { place("/p/a.py", 10) }
    private var b: JumpPlace { place("/p/b.py", 20) }
    private var c: JumpPlace { place("/p/c.py", 30) }
    private var d: JumpPlace { place("/p/d.py", 40) }

    @Test("With no jump made there is nowhere to go back or forward to")
    func empty() {
        var jumps = JumpList()
        #expect(!jumps.canGoBack && !jumps.canGoForward)
        #expect(jumps.back(from: a) == nil)
        #expect(jumps.forward() == nil)
    }

    @Test("Back returns to where a jump was made from, and Forward to where Back was pressed")
    func backAndForward() {
        var jumps = JumpList()
        jumps.record(leaving: a)
        #expect(jumps.canGoBack && !jumps.canGoForward)
        #expect(jumps.back(from: b) == a)
        #expect(!jumps.canGoBack && jumps.canGoForward)
        #expect(jumps.forward() == b)
        #expect(jumps.canGoBack && !jumps.canGoForward)
        #expect(jumps.forward() == nil)
    }

    @Test("Back goes through every jump in turn, and Forward returns through them")
    func several() {
        var jumps = JumpList()
        jumps.record(leaving: a)
        jumps.record(leaving: b)
        jumps.record(leaving: c)
        #expect(jumps.back(from: d) == c)
        #expect(jumps.back(from: c) == b)
        #expect(jumps.back(from: b) == a)
        #expect(jumps.back(from: a) == nil)
        #expect(jumps.forward() == b)
        #expect(jumps.forward() == c)
        #expect(jumps.forward() == d)
        #expect(jumps.forward() == nil)
        #expect(jumps.back(from: d) == c, "and back again")
    }

    @Test("A jump made after going back forgets what was ahead")
    func branching() {
        var jumps = JumpList()
        jumps.record(leaving: a)
        jumps.record(leaving: b)
        #expect(jumps.back(from: c) == b)
        #expect(jumps.back(from: b) == a)
        // From a, somewhere new: b and c are no longer ahead.
        jumps.record(leaving: a)
        #expect(!jumps.canGoForward)
        #expect(jumps.back(from: d) == a)
        #expect(jumps.back(from: a) == nil)
        #expect(jumps.forward() == d)
    }

    @Test("A jump made after going back, from somewhere near, is remembered too")
    func branchingFromNearby() {
        var jumps = JumpList()
        jumps.record(leaving: a)
        #expect(jumps.back(from: b) == a)
        // The caret was moved before the next jump.
        let moved = place("/p/a.py", 15)
        jumps.record(leaving: moved)
        #expect(jumps.back(from: c) == moved)
        #expect(jumps.back(from: moved) == a)
    }

    @Test("The same line twice running is one place")
    func sameLine() {
        var jumps = JumpList()
        jumps.record(leaving: place("/p/a.py", 10, 2))
        jumps.record(leaving: place("/p/a.py", 10, 9))
        #expect(jumps.back(from: b) == place("/p/a.py", 10, 2))
        #expect(jumps.back(from: a) == nil)
    }

    @Test("Back from the place a jump was made from goes to the one before it")
    func backFromWhereItWas() {
        var jumps = JumpList()
        jumps.record(leaving: a)
        // The caret is back on a's line by hand.
        #expect(jumps.back(from: a) == nil, "there is nothing before it")
        jumps = JumpList()
        jumps.record(leaving: a)
        jumps.record(leaving: b)
        #expect(jumps.back(from: b) == a)
    }

    @Test("Only so many places are kept, the latest ones")
    func limit() {
        var jumps = JumpList(limit: 3)
        for place in [a, b, c, d] {
            jumps.record(leaving: place)
        }
        let e = place("/p/e.py", 50)
        #expect(jumps.back(from: e) == d)
        #expect(jumps.back(from: d) == c)
        #expect(jumps.back(from: c) == b)
        #expect(jumps.back(from: b) == nil)
    }

    @Test("Two documents with no file are told apart; two places in one file are one file")
    func whichDocument() {
        let first = JumpPlace(path: nil, document: 1, position: TextPosition(line: 3, column: 0))
        let second = JumpPlace(path: nil, document: 2, position: TextPosition(line: 3, column: 0))
        #expect(!first.isSameSpot(as: second))
        #expect(first.isSameSpot(as: JumpPlace(path: nil, document: 1, position: TextPosition(line: 3, column: 7))))
        // A file closed and opened again is another document and the
        // same file.
        let before = JumpPlace(path: "/p/a.py", document: 1, position: TextPosition(line: 3, column: 0))
        let after = JumpPlace(path: "/p/a.py", document: 9, position: TextPosition(line: 3, column: 0))
        #expect(before.isSameSpot(as: after))
        #expect(!before.isSameSpot(as: first))
    }

    @Test("Places that can no longer be gone to are forgotten")
    func forgetting() {
        var jumps = JumpList()
        let untitled = JumpPlace(path: nil, document: 7, position: TextPosition(line: 1, column: 0))
        jumps.record(leaving: a)
        jumps.record(leaving: untitled)
        jumps.record(leaving: b)
        jumps.forget { $0.document == 7 && $0.path == nil }
        #expect(jumps.back(from: c) == b)
        #expect(jumps.back(from: b) == a)
        #expect(jumps.back(from: a) == nil)
    }

    // MARK: Places that move

    @Test("A place's mark is no part of which spot it is")
    func marksAndSpots() {
        var marked = a
        marked.mark = 7
        #expect(marked.isSameSpot(as: a))
        #expect(a.mark == nil)
    }

    @Test("Places can be moved where they stand, and the list is at the same one")
    func moved() {
        var jumps = JumpList()
        jumps.record(leaving: a)
        jumps.record(leaving: b)
        jumps.record(leaving: c)
        #expect(jumps.back(from: d) == c)
        jumps.update { place in
            var moved = place
            moved.position.line += 5
            moved.mark = 3
            return moved
        }
        #expect(jumps.places.map(\.position.line) == [15, 25, 35, 45])
        #expect(jumps.places.map(\.mark) == [3, 3, 3, 3])
        #expect(jumps.at == 2)
        #expect(jumps.back(from: d)?.position.line == 25)
        #expect(jumps.forward()?.position.line == 35)
    }
}
