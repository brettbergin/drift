import Testing
@testable import DriftCore

/// Where a tab dragged along a row of tabs goes: the gap the pointer is
/// nearest, and what the row is with the tab put there.
@Suite("TabOrder")
struct TabOrderTests {
    /// Four tabs 100 wide, the first starting at 8.
    private func gap(at x: Double) -> Int {
        TabOrder.gap(at: x, start: 8, width: 100, count: 4)
    }

    @Test("The gap is the one nearest the pointer, from before the first tab to after the last")
    func gaps() {
        #expect(gap(at: 8) == 0)
        #expect(gap(at: 57) == 0, "on the first half of the first tab")
        #expect(gap(at: 59) == 1, "on its second half")
        #expect(gap(at: 108) == 1)
        #expect(gap(at: 260) == 3)
        #expect(gap(at: 400) == 4, "past the middle of the last tab")
        // Off either end of the row: the end it is off.
        #expect(gap(at: -50) == 0)
        #expect(gap(at: 10_000) == 4)
        // A row with nothing in it has the one gap.
        #expect(TabOrder.gap(at: 300, start: 8, width: 100, count: 0) == 0)
        #expect(TabOrder.gap(at: 300, start: 8, width: 0, count: 3) == 0, "tabs with no width")
    }

    @Test("A tab put in a gap ends up just before what was after the gap")
    func moving() {
        let row = ["a", "b", "c", "d"]
        #expect(TabOrder.moving(row, from: 0, to: 2) == ["b", "a", "c", "d"])
        #expect(TabOrder.moving(row, from: 0, to: 4) == ["b", "c", "d", "a"])
        #expect(TabOrder.moving(row, from: 3, to: 0) == ["d", "a", "b", "c"])
        #expect(TabOrder.moving(row, from: 2, to: 1) == ["a", "c", "b", "d"])
        // The gaps either side of a tab leave it where it is.
        #expect(TabOrder.moving(row, from: 1, to: 1) == row)
        #expect(TabOrder.moving(row, from: 1, to: 2) == row)
        // What is not a tab or not a gap changes nothing.
        #expect(TabOrder.moving(row, from: 7, to: 0) == row)
        #expect(TabOrder.moving(row, from: 1, to: 9) == row)
    }

    @Test("Where the tab is afterwards, and whether it moved at all")
    func index() {
        #expect(TabOrder.index(from: 0, to: 2) == 1)
        #expect(TabOrder.index(from: 0, to: 4) == 3)
        #expect(TabOrder.index(from: 3, to: 0) == 0)
        #expect(TabOrder.index(from: 1, to: 1) == 1)
        #expect(TabOrder.index(from: 1, to: 2) == 1)
        #expect(!TabOrder.moves(from: 1, to: 1))
        #expect(!TabOrder.moves(from: 1, to: 2))
        #expect(TabOrder.moves(from: 1, to: 3))
        #expect(TabOrder.moves(from: 1, to: 0))
    }
}
