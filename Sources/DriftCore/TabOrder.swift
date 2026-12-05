/// Where a tab dragged along a row of tabs goes.
///
/// A tab is dropped in a gap: gap 0 is before the first tab, and gap
/// `count` after the last. Dropping a tab in either gap beside it
/// leaves it where it is.
public enum TabOrder {
    /// The gap nearest `x`, in a row of `count` tabs each `width` wide,
    /// the first starting at `start`. Off either end of the row, that
    /// end's gap.
    public static func gap(at x: Double, start: Double, width: Double, count: Int) -> Int {
        guard count > 0, width > 0 else { return 0 }
        let nearest = ((x - start) / width).rounded()
        return Int(min(max(nearest, 0), Double(count)))
    }

    /// Where the tab at `from` is once it has been put in gap `gap`.
    public static func index(from: Int, to gap: Int) -> Int {
        // The tab leaves a gap of its own behind it: every gap after it
        // is one fewer.
        gap > from ? gap - 1 : gap
    }

    /// Whether putting the tab at `from` in gap `gap` changes the order.
    public static func moves(from: Int, to gap: Int) -> Bool {
        gap != from && gap != from + 1
    }

    /// `items` with the one at `from` put in gap `gap`. A `from` that is
    /// not one of them, or a gap that is not one of theirs, changes
    /// nothing.
    public static func moving<Item>(_ items: [Item], from: Int, to gap: Int) -> [Item] {
        guard items.indices.contains(from), (0...items.count).contains(gap), moves(from: from, to: gap) else { return items }
        var moved = items
        let item = moved.remove(at: from)
        moved.insert(item, at: index(from: from, to: gap))
        return moved
    }
}
