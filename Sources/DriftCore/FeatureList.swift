import Foundation

/// A feature's panel as a window shows it: what the panel shows, and
/// which row of a list is selected.
///
/// A feature changes what its panel shows whenever it likes, and often
/// right after a row is chosen. The selection stays on the item it was
/// on, known by its id, for as long as that item is there.
public struct FeatureList: Equatable, Sendable {
    /// The panel that is shown. Nil when none is.
    public private(set) var panel: Features.Panel?
    /// The row that is selected. 0 when there are no rows.
    public private(set) var selection = 0

    public init() {}

    /// The rows: a list's items. A text has none.
    public var items: [Features.Item] {
        guard let panel, panel.kind == .list else { return [] }
        return panel.items
    }

    /// What a text panel says. A list says nothing.
    public var text: String {
        guard let panel, panel.kind == .text else { return "" }
        return panel.text
    }

    /// The item the selection is on.
    public var selected: Features.Item? {
        let items = items
        return items.indices.contains(selection) ? items[selection] : nil
    }

    /// Shows `panel` as it is now. The selection stays on the item it
    /// was on if that is still there, wherever it is now; if it has
    /// gone, on the row it was on, or the last. Another panel than the
    /// one that was shown starts at its top.
    public mutating func show(_ panel: Features.Panel?) {
        let was = self.panel?.id == panel?.id ? selected?.id : nil
        let row = self.panel?.id == panel?.id ? selection : 0
        self.panel = panel
        if let was, let now = items.firstIndex(where: { $0.id == was }) {
            selection = now
        } else {
            select(row)
        }
    }

    /// Selects row `index`, or the nearest there is.
    public mutating func select(_ index: Int) {
        selection = max(0, min(index, items.count - 1))
    }

    /// Moves the selection by `delta` rows, stopping at the ends.
    public mutating func move(by delta: Int) {
        select(selection + delta)
    }
}
