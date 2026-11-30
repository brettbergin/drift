import Foundation
import Testing
@testable import DriftCore

/// How a window is divided into panes. Coordinates have their origin at
/// the top left with y running down, and every test uses a gap of one
/// point between panes, where the divider is drawn.
@Suite("PaneLayout")
struct PaneLayoutTests {
    /// 801 by 601: one divider leaves 800 and 600 to share.
    private let bounds = CGRect(x: 0, y: 0, width: 801, height: 601)

    private func rect(_ x: CGFloat, _ y: CGFloat, _ width: CGFloat, _ height: CGFloat) -> CGRect {
        CGRect(x: x, y: y, width: width, height: height)
    }

    /// `[0 | (1 / 2)]`: pane 0 on the left, 1 above 2 on the right.
    private func threePanes() -> PaneLayout {
        var layout = PaneLayout()
        layout.split(0, toward: .right)
        layout.split(1, toward: .down)
        return layout
    }

    // MARK: Splitting

    @Test("A new layout is one pane filling everything")
    func onePane() {
        let layout = PaneLayout()
        #expect(layout.panes == [0])
        #expect(layout.contains(0))
        #expect(!layout.contains(1))
        #expect(layout.frames(in: bounds) == [0: bounds])
        #expect(layout.dividers(in: bounds).isEmpty)
        #expect(layout.zoomed == nil)
    }

    @Test("Splitting right puts a new pane beside the old one, half each")
    func splitRight() {
        var layout = PaneLayout()
        do { let result = layout.split(0, toward: .right); #expect(result == 1) }
        #expect(layout.panes == [0, 1])
        #expect(layout.frames(in: bounds) == [0: rect(0, 0, 400, 601), 1: rect(401, 0, 400, 601)])
        #expect(layout.dividers(in: bounds) == [
            PaneLayout.Divider(path: [], axis: .horizontal, frame: rect(400, 0, 1, 601)),
        ])
    }

    @Test("Splitting down puts a new pane under the old one")
    func splitDown() {
        var layout = PaneLayout()
        do { let result = layout.split(0, toward: .down); #expect(result == 1) }
        #expect(layout.panes == [0, 1])
        #expect(layout.frames(in: bounds) == [0: rect(0, 0, 801, 300), 1: rect(0, 301, 801, 300)])
        #expect(layout.dividers(in: bounds) == [
            PaneLayout.Divider(path: [], axis: .vertical, frame: rect(0, 300, 801, 1)),
        ])
    }

    @Test("Splitting left or up puts the new pane first")
    func splitLeftAndUp() {
        var layout = PaneLayout()
        do { let result = layout.split(0, toward: .left); #expect(result == 1) }
        #expect(layout.panes == [1, 0])
        #expect(layout.frames(in: bounds)[1] == rect(0, 0, 400, 601))

        layout = PaneLayout()
        do { let result = layout.split(0, toward: .up); #expect(result == 1) }
        #expect(layout.panes == [1, 0])
        #expect(layout.frames(in: bounds)[1] == rect(0, 0, 801, 300))
    }

    @Test("A pane inside a split splits within its own space")
    func nested() {
        let layout = threePanes()
        #expect(layout.panes == [0, 1, 2])
        #expect(layout.frames(in: bounds) == [
            0: rect(0, 0, 400, 601),
            1: rect(401, 0, 400, 300),
            2: rect(401, 301, 400, 300),
        ])
        #expect(layout.dividers(in: bounds) == [
            PaneLayout.Divider(path: [], axis: .horizontal, frame: rect(400, 0, 1, 601)),
            PaneLayout.Divider(path: [1], axis: .vertical, frame: rect(401, 300, 400, 1)),
        ])
    }

    @Test("There is no splitting a pane that is not there")
    func splitUnknown() {
        var layout = PaneLayout()
        do { let result = layout.split(9, toward: .right); #expect(result == nil) }
        #expect(layout == PaneLayout())
    }

    @Test("Bounds too small to share never give a negative size")
    func tinyBounds() {
        var layout = threePanes()
        layout.split(2, toward: .right)
        let frames = layout.frames(in: rect(0, 0, 2, 2))
        #expect(frames.count == 4)
        #expect(frames.values.allSatisfy { $0.width >= 0 && $0.height >= 0 })
        #expect(layout.frames(in: .zero).values.allSatisfy { $0.width >= 0 && $0.height >= 0 })
    }

    // MARK: Closing

    @Test("Closing a pane gives its space to what it was split from")
    func close() {
        var layout = threePanes()
        // Focus goes to the nearest pane on the side that is left.
        do { let result = layout.close(1); #expect(result == 2) }
        #expect(layout.panes == [0, 2])
        #expect(layout.frames(in: bounds) == [0: rect(0, 0, 400, 601), 2: rect(401, 0, 400, 601)])

        layout = threePanes()
        do { let result = layout.close(2); #expect(result == 1) }
        do { let result = layout.close(0); #expect(result == 1) }
        #expect(layout.panes == [1])
        #expect(layout.frames(in: bounds) == [1: bounds])
    }

    @Test("Closing the first of two hands over to the nearest pane of the rest")
    func closeFirst() {
        var layout = threePanes()
        do { let result = layout.close(0); #expect(result == 1) }
        #expect(layout.panes == [1, 2])
        #expect(layout.frames(in: bounds) == [1: rect(0, 0, 801, 300), 2: rect(0, 301, 801, 300)])
    }

    @Test("The only pane, and a pane that is not there, cannot be closed")
    func closeRefused() {
        var layout = PaneLayout()
        do { let result = layout.close(0); #expect(result == nil) }
        #expect(layout.panes == [0])
        layout = threePanes()
        do { let result = layout.close(7); #expect(result == nil) }
        #expect(layout == threePanes())
    }

    @Test("A pane's number is never given to another")
    func numbersAreNotReused() {
        var layout = PaneLayout()
        do { let result = layout.split(0, toward: .right); #expect(result == 1) }
        do { let result = layout.close(1); #expect(result == 0) }
        do { let result = layout.split(0, toward: .right); #expect(result == 2) }
        do { let result = layout.close(0); #expect(result == 2) }
        do { let result = layout.split(2, toward: .down); #expect(result == 3) }
    }

    // MARK: Moving between panes

    @Test("The neighbor in a direction is the pane across that edge")
    func neighbors() {
        let layout = threePanes()
        #expect(layout.neighbor(of: 0, toward: .right) == 1, "the first of two that share the edge equally")
        #expect(layout.neighbor(of: 1, toward: .left) == 0)
        #expect(layout.neighbor(of: 2, toward: .left) == 0)
        #expect(layout.neighbor(of: 1, toward: .down) == 2)
        #expect(layout.neighbor(of: 2, toward: .up) == 1)
        #expect(layout.neighbor(of: 0, toward: .left) == nil)
        #expect(layout.neighbor(of: 0, toward: .up) == nil)
        #expect(layout.neighbor(of: 1, toward: .right) == nil)
        #expect(layout.neighbor(of: 1, toward: .up) == nil)
        #expect(layout.neighbor(of: 2, toward: .down) == nil)
        #expect(layout.neighbor(of: 9, toward: .left) == nil)
    }

    @Test("Of several panes across an edge, the one sharing most of it")
    func nearestNeighbor() {
        // Two columns: 0 above 2 at half the height, 1 above 3 at a sixth.
        var layout = PaneLayout()
        layout.split(0, toward: .right) // 1
        layout.split(0, toward: .down) // 2, under 0
        layout.split(1, toward: .down) // 3, under 1
        #expect(layout.panes == [0, 2, 1, 3])
        // Move the right column's divider up to a sixth of the height.
        layout.moveDivider([1], to: 100, in: bounds)
        #expect(layout.frames(in: bounds)[1] == rect(401, 0, 400, 100))

        #expect(layout.neighbor(of: 2, toward: .right) == 3)
        #expect(layout.neighbor(of: 0, toward: .right) == 3, "3 runs along more of pane 0's edge than 1 does")
        #expect(layout.neighbor(of: 3, toward: .left) == 2)
        #expect(layout.neighbor(of: 1, toward: .left) == 0)
    }

    // MARK: Resizing

    @Test("Resizing moves the nearest divider across that direction")
    func resize() {
        var layout = PaneLayout()
        layout.split(0, toward: .right)
        do { let moved = layout.resize(0, toward: .right, by: 40, in: bounds); #expect(moved) }
        #expect(layout.frames(in: bounds) == [0: rect(0, 0, 440, 601), 1: rect(441, 0, 360, 601)])
        // From the other side the same divider moves the same way.
        do { let moved = layout.resize(1, toward: .right, by: 40, in: bounds); #expect(moved) }
        #expect(layout.frames(in: bounds)[0] == rect(0, 0, 480, 601))
        do { let moved = layout.resize(1, toward: .left, by: 80, in: bounds); #expect(moved) }
        #expect(layout.frames(in: bounds)[0] == rect(0, 0, 400, 601))
        // There is no divider to move up or down.
        do { let moved = layout.resize(0, toward: .up, by: 40, in: bounds); #expect(!moved) }
        do { let moved = layout.resize(9, toward: .left, by: 40, in: bounds); #expect(!moved) }
    }

    @Test("Resizing inside a nested split picks the divider of that direction")
    func resizeNested() {
        var layout = threePanes()
        do { let moved = layout.resize(2, toward: .up, by: 100, in: bounds); #expect(moved) }
        #expect(layout.frames(in: bounds) == [
            0: rect(0, 0, 400, 601),
            1: rect(401, 0, 400, 200),
            2: rect(401, 201, 400, 400),
        ])
        do { let moved = layout.resize(2, toward: .left, by: 100, in: bounds); #expect(moved) }
        #expect(layout.frames(in: bounds)[0] == rect(0, 0, 300, 601))
        #expect(layout.frames(in: bounds)[2] == rect(301, 201, 500, 400))
    }

    @Test("A divider stops before a pane gets too small to use")
    func resizeStops() {
        var layout = PaneLayout()
        layout.split(0, toward: .right)
        layout.resize(0, toward: .right, by: 10000, in: bounds)
        let minimum = PaneLayout.minimumPaneSize
        #expect(layout.frames(in: bounds)[1]?.width == minimum)
        layout.resize(0, toward: .left, by: 10000, in: bounds)
        #expect(layout.frames(in: bounds)[0]?.width == minimum)
    }

    @Test("A divider can be dragged to a place")
    func moveDivider() {
        var layout = threePanes()
        layout.moveDivider([], to: 250, in: bounds)
        #expect(layout.frames(in: bounds)[0] == rect(0, 0, 250, 601))
        layout.moveDivider([1], to: 450, in: bounds)
        #expect(layout.frames(in: bounds)[1] == rect(251, 0, 550, 450))
        // Past the edge stops at the smallest pane; no such divider does nothing.
        layout.moveDivider([], to: -50, in: bounds)
        #expect(layout.frames(in: bounds)[0]?.width == PaneLayout.minimumPaneSize)
        let before = layout
        layout.moveDivider([0], to: 100, in: bounds)
        layout.moveDivider([1, 1], to: 100, in: bounds)
        #expect(layout == before)
    }

    @Test("Equalizing gives panes in a row the same share")
    func equalize() {
        var layout = PaneLayout()
        layout.split(0, toward: .right)
        layout.split(1, toward: .right)
        // 902 wide: two dividers leave 900.
        let wide = rect(0, 0, 902, 601)
        let before = layout.frames(in: wide).mapValues(\.width)
        #expect((before[0] ?? 0) > 400, "the first split took half, the second half of the rest")
        #expect((before[1] ?? 0) < 250)
        layout.equalize()
        #expect(layout.frames(in: wide).mapValues(\.width) == [0: 300, 1: 300, 2: 300])

        // A column inside a row counts as one pane of the row.
        var mixed = threePanes()
        mixed.moveDivider([], to: 200, in: bounds)
        mixed.moveDivider([1], to: 100, in: bounds)
        mixed.equalize()
        #expect(mixed.frames(in: bounds) == threePanes().frames(in: bounds))
    }

    // MARK: Zoom

    @Test("A zoomed pane has the whole window until it is unzoomed")
    func zoom() {
        var layout = threePanes()
        layout.toggleZoom(1)
        #expect(layout.zoomed == 1)
        #expect(layout.frames(in: bounds) == [1: bounds])
        #expect(layout.dividers(in: bounds).isEmpty)
        #expect(layout.panes == [0, 1, 2], "the others are still there")
        layout.toggleZoom(1)
        #expect(layout.zoomed == nil)
        #expect(layout.frames(in: bounds) == threePanes().frames(in: bounds))
    }

    @Test("Zooming another pane moves the zoom; changing the panes ends it")
    func zoomEnds() {
        var layout = threePanes()
        layout.toggleZoom(1)
        layout.toggleZoom(2)
        #expect(layout.zoomed == 2)
        layout.split(2, toward: .right)
        #expect(layout.zoomed == nil)

        layout = threePanes()
        layout.toggleZoom(1)
        layout.close(0)
        #expect(layout.zoomed == nil)

        layout = threePanes()
        layout.toggleZoom(9)
        #expect(layout.zoomed == nil)
        var single = PaneLayout()
        single.toggleZoom(0)
        #expect(single.zoomed == nil, "one pane already has everything")
    }

    // MARK: Saving

    @Test("A layout is saved as a small tree and read back the same")
    func coding() throws {
        var layout = threePanes()
        layout.moveDivider([], to: 200, in: bounds)
        let data = try JSONEncoder().encode(layout)
        #expect(try JSONDecoder().decode(PaneLayout.self, from: data) == layout)

        let simple = try JSONDecoder().decode(PaneLayout.self, from: Data("""
        {"axis": "horizontal", "ratio": 0.25, "first": {"pane": 4}, "second": {"pane": 2}}
        """.utf8))
        #expect(simple.panes == [4, 2])
        #expect(simple.frames(in: bounds)[4] == rect(0, 0, 200, 601))
        // New panes are numbered past the ones that were read.
        var grown = simple
        do { let result = grown.split(2, toward: .down); #expect(result == 5) }
    }

    @Test("Zoom is not saved")
    func zoomIsNotSaved() throws {
        var layout = threePanes()
        layout.toggleZoom(1)
        let restored = try JSONDecoder().decode(PaneLayout.self, from: JSONEncoder().encode(layout))
        #expect(restored.zoomed == nil)
        #expect(restored == threePanes())
    }

    @Test("A saved layout that makes no sense is refused", arguments: [
        #"{"axis": "horizontal", "ratio": 0.5, "first": {"pane": 1}, "second": {"pane": 1}}"#,
        #"{"axis": "diagonal", "ratio": 0.5, "first": {"pane": 0}, "second": {"pane": 1}}"#,
        #"{"axis": "horizontal", "ratio": 1.5, "first": {"pane": 0}, "second": {"pane": 1}}"#,
        #"{"axis": "horizontal", "ratio": 0, "first": {"pane": 0}, "second": {"pane": 1}}"#,
        #"{"axis": "horizontal", "ratio": 0.5, "first": {"pane": 0}}"#,
        #"{"pane": -1}"#,
        #"{}"#,
        #"[]"#,
    ])
    func refusesNonsense(json: String) {
        #expect(throws: (any Error).self) {
            try JSONDecoder().decode(PaneLayout.self, from: Data(json.utf8))
        }
    }

    @Test("A saved layout with more panes than a window can hold is refused")
    func refusesTooMany() throws {
        var json = #"{"pane": 0}"#
        for pane in 1...PaneLayout.maximumPanes {
            json = #"{"axis": "vertical", "ratio": 0.5, "first": \#(json), "second": {"pane": \#(pane)}}"#
        }
        #expect(throws: (any Error).self) {
            try JSONDecoder().decode(PaneLayout.self, from: Data(json.utf8))
        }
        // And a window cannot be split past it either.
        var layout = PaneLayout()
        var last = 0
        for _ in 1..<PaneLayout.maximumPanes {
            let made = layout.split(last, toward: .right)
            last = try #require(made)
        }
        #expect(layout.panes.count == PaneLayout.maximumPanes)
        do { let result = layout.split(last, toward: .right); #expect(result == nil) }
    }
}
