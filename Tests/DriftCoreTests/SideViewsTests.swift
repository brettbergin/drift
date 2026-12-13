import DriftCore
import Testing

@Suite("The row of side views")
struct SideViewsTests {
    @Test("A window on a folder offers its four views, then the Flow Console and Problems, each with a symbol and words for the pointer")
    func folder() {
        let views = SideViews.all(hasFolder: true, panels: [])
        #expect(views.map(\.kind) == [.files, .search, .changes, .flows, .console, .problems])
        #expect(views.map(\.help) == ["Files", "Search", "Changes", "Flows", "Flow Console", "Problems"])
        // The last two open something; they are never what is down the side.
        #expect(views.filter { $0.kind.opens }.map(\.kind) == [.console, .problems])
        #expect(views.allSatisfy { !$0.symbol.isEmpty })
        #expect(Set(views.map(\.symbol)).count == views.count)
    }

    @Test("Each panel a feature added is one more, after the folder's, called what the panel is called")
    func features() {
        let views = SideViews.all(hasFolder: true, panels: [.init(id: "todo.list", title: "Todo"), .init(id: "z.notes", title: "Notes")])
        #expect(views.map(\.kind) == [.files, .search, .changes, .flows, .console, .problems, .feature("todo.list"), .feature("z.notes")])
        #expect(views.suffix(2).map(\.help) == ["Todo", "Notes"])
    }

    @Test("A window on no folder has only the features' panels, and with none of those there is no row")
    func noFolder() {
        #expect(SideViews.all(hasFolder: false, panels: []).isEmpty)
        let views = SideViews.all(hasFolder: false, panels: [.init(id: "todo.list", title: "Todo")])
        #expect(views.map(\.kind) == [.feature("todo.list")])
    }
}

@Suite("How the row of side views fits its width")
struct SideRowLayoutTests {
    private let kinds: [SideView.Kind] = [.files, .search, .changes, .flows]

    @Test("Each view gets an equal share of the whole width, and the shares meet edge to edge")
    func equalShares() {
        let row = SideRowLayout.fit(kinds, chosen: .files, width: 240)
        #expect(row.shown == kinds)
        #expect(row.overflow.isEmpty)
        #expect(!row.hasMore)
        let shares = row.slots.map(\.share)
        #expect(shares.count == 4)
        #expect(shares.first?.lowerBound == SideRowLayout.inset)
        #expect(shares.last?.upperBound == 240 - SideRowLayout.inset)
        for (left, right) in zip(shares, shares.dropFirst()) {
            #expect(left.upperBound == right.lowerBound)
        }
        let widths = shares.map { $0.upperBound - $0.lowerBound }
        #expect(widths.allSatisfy { abs($0 - widths[0]) < 0.001 })
    }

    @Test("A button fills its share up to the widest a button is, and sits in the middle of it")
    func buttonsWithinShares() {
        let narrow = SideRowLayout.fit(kinds, chosen: nil, width: 160)
        for slot in narrow.slots {
            #expect(slot.button == slot.share)
        }
        let wide = SideRowLayout.fit(kinds, chosen: nil, width: 600)
        for slot in wide.slots {
            #expect(slot.button.upperBound - slot.button.lowerBound == SideRowLayout.widestButton)
            let middle = (slot.share.lowerBound + slot.share.upperBound) / 2
            #expect(abs((slot.button.lowerBound + slot.button.upperBound) / 2 - middle) < 0.001)
        }
    }

    @Test("The symbols grow with the room each has, between the smallest and largest a symbol is")
    func symbolsScale() {
        let small = SideRowLayout.fit(kinds + [.feature("a"), .feature("b")], chosen: nil, width: 180).symbolSize
        let middle = SideRowLayout.fit(kinds, chosen: nil, width: 200).symbolSize
        let large = SideRowLayout.fit(kinds, chosen: nil, width: 600).symbolSize
        #expect(small == SideRowLayout.symbolSizes.lowerBound)
        #expect(middle > small && middle < large)
        #expect(large == SideRowLayout.symbolSizes.upperBound)
    }

    @Test("Everything grows with the look's scale, and fits as it would at the usual size")
    func scaled() {
        let usual = SideRowLayout.fit(kinds, chosen: nil, width: 200)
        let big = SideRowLayout.fit(kinds, chosen: nil, width: 300, scale: 1.5)
        #expect(big.shown == usual.shown)
        #expect(abs(big.symbolSize - usual.symbolSize * 1.5) < 0.001)
        #expect(abs((big.slots[0].share.upperBound - big.slots[0].share.lowerBound)
                - (usual.slots[0].share.upperBound - usual.slots[0].share.lowerBound) * 1.5) < 0.001)
    }

    @Test("When there are more than fit, the last share is a button for the rest, which a menu lists in order")
    func overflow() {
        let many = kinds + (1...6).map { SideView.Kind.feature("f\($0)") }
        // At the narrowest share, 232 points hold eight: seven views and the button for the rest.
        let row = SideRowLayout.fit(many, chosen: .files, width: 240)
        #expect(row.hasMore)
        #expect(row.slots.count == 8)
        #expect(row.shown == Array(many.prefix(7)))
        #expect(row.overflow == Array(many.suffix(3)))
        #expect(row.slots.last?.view == nil)
        #expect(row.slots.dropLast().map(\.view) == row.shown.map(Optional.some))
        let share = row.slots[0].share.upperBound - row.slots[0].share.lowerBound
        #expect(share >= SideRowLayout.narrowestShare)
    }

    @Test("The view down the side keeps a button of its own when it would have been in the menu")
    func chosenStaysShown() {
        let many = kinds + (1...6).map { SideView.Kind.feature("f\($0)") }
        let row = SideRowLayout.fit(many, chosen: .feature("f5"), width: 240)
        #expect(row.shown == Array(many.prefix(6)) + [.feature("f5")])
        #expect(row.overflow == [.feature("f3"), .feature("f4"), .feature("f6")])
    }

    @Test("At the narrowest a side is, the folder's four views still fit without a menu")
    func narrowestSide() {
        let row = SideRowLayout.fit(kinds, chosen: nil, width: 120)
        #expect(row.shown == kinds)
        #expect(!row.hasMore)
        let row5 = SideRowLayout.fit(kinds + [.feature("a")], chosen: nil, width: 120)
        #expect(row5.hasMore)
        #expect(row5.shown == Array(kinds.prefix(3)))
        #expect(row5.overflow == [.flows, .feature("a")])
    }

    @Test("No views, or no room at all, gives an empty row rather than a broken one")
    func degenerate() {
        #expect(SideRowLayout.fit([], chosen: nil, width: 240).slots.isEmpty)
        let none = SideRowLayout.fit(kinds, chosen: .files, width: 0)
        #expect(none.shown.isEmpty || none.shown == [.files])
        #expect(none.slots.count <= 1)
    }
}
