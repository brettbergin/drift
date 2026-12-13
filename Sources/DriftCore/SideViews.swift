/// The row of buttons at the foot of a window's side: one for each
/// thing that can be down the side, drawn as a symbol alone, with its
/// name for the pointer.
public struct SideView: Equatable, Sendable {
    public enum Kind: Hashable, Sendable {
        case files
        case search
        case changes
        case flows
        /// The Flow Console, which opens in a tab.
        case console
        /// The list of what is wrong, which opens over the window.
        case problems
        /// The panel a feature added, by its id.
        case feature(String)

        /// Whether its button opens something instead of putting a view
        /// down the side: such a one is never the one shown.
        public var opens: Bool {
            self == .console || self == .problems
        }
    }

    /// A panel a feature added, as the row needs it.
    public struct Panel: Equatable, Sendable {
        public var id: String
        public var title: String

        public init(id: String, title: String) {
            self.id = id
            self.title = title
        }
    }

    public var kind: Kind
    /// The name of the system symbol it is drawn with.
    public var symbol: String
    /// What the pointer resting on it is told.
    public var help: String

    public init(kind: Kind, symbol: String, help: String) {
        self.kind = kind
        self.symbol = symbol
        self.help = help
    }
}

public enum SideViews {
    /// Every view the row offers, in order: the folder's own when the
    /// window is on one, the Flow Console and Problems, which open
    /// where they always do, then each panel features added.
    public static func all(hasFolder: Bool, panels: [SideView.Panel]) -> [SideView] {
        let folder: [SideView] = hasFolder ? [
            SideView(kind: .files, symbol: "folder", help: "Files"),
            SideView(kind: .search, symbol: "magnifyingglass", help: "Search"),
            SideView(kind: .changes, symbol: "arrow.triangle.branch", help: "Changes"),
            SideView(kind: .flows, symbol: "point.3.connected.trianglepath.dotted", help: "Flows"),
            SideView(kind: .console, symbol: "checkmark.shield", help: "Flow Console"),
            SideView(kind: .problems, symbol: "exclamationmark.triangle", help: "Problems"),
        ] : []
        return folder + panels.map { SideView(kind: .feature($0.id), symbol: "puzzlepiece.extension", help: $0.title) }
    }
}

/// Where each button of the row at the foot of the side goes: the row's
/// width is shared out equally among its views, each button fills its
/// share up to the widest a button is, and its symbol grows with the
/// room it has. When the views would need shares narrower than the
/// narrowest, the last share is a button for the rest, which a menu
/// lists; the view down the side always keeps a button of its own.
/// Lengths are in points, at the look's `scale`.
public struct SideRowLayout: Equatable, Sendable {
    /// One share of the row.
    public struct Slot: Equatable, Sendable {
        /// The view the button is for, or nil for the button that holds
        /// the rest.
        public var view: SideView.Kind?
        /// The part of the row's width that is this button's, from its
        /// left edge.
        public var share: ClosedRange<Double>
        /// Where the button is: its share, or the middle of it.
        public var button: ClosedRange<Double>
    }

    /// How far in from each end of the row the shares begin, at the
    /// usual size.
    public static let inset: Double = 4
    /// The narrowest a share may be, at the usual size: any narrower
    /// and the rest go in a menu.
    public static let narrowestShare: Double = 28
    /// The widest a button is, at the usual size; a wider share keeps
    /// its button in the middle of it.
    public static let widestButton: Double = 64
    /// The smallest and the largest a symbol is drawn, at the usual size.
    public static let symbolSizes: ClosedRange<Double> = 12...16

    /// The views with a button of their own, in the order they are drawn.
    public var shown: [SideView.Kind]
    /// The views only the menu lists, in order.
    public var overflow: [SideView.Kind]
    /// Every share, left to right; the last is the menu's when there is one.
    public var slots: [Slot]
    /// The point size of each symbol.
    public var symbolSize: Double

    /// Whether the last button is for the views that did not fit.
    public var hasMore: Bool { !overflow.isEmpty }

    public static func fit(_ views: [SideView.Kind], chosen: SideView.Kind?, width: Double, scale: Double = 1) -> SideRowLayout {
        let scale = scale > 0 ? scale : 1
        let inset = Self.inset * scale
        let room = max(0, width - 2 * inset)
        let capacity = Int((room / (narrowestShare * scale)).rounded(.down))
        var shown = views
        var overflow: [SideView.Kind] = []
        if views.count > capacity {
            // One share goes to the button for the rest.
            let keep = max(0, capacity - 1)
            shown = Array(views.prefix(keep))
            overflow = Array(views.dropFirst(keep))
            if keep > 0, let chosen, views.contains(chosen), !shown.contains(chosen) {
                shown[keep - 1] = chosen
                overflow = views.filter { !shown.contains($0) }
            }
            if capacity == 0 {
                // No room for even the menu's button.
                return SideRowLayout(shown: [], overflow: [], slots: [], symbolSize: symbolSizes.lowerBound * scale)
            }
        }
        let entries: [SideView.Kind?] = shown.map(Optional.some) + (overflow.isEmpty ? [] : [nil])
        guard !entries.isEmpty else {
            return SideRowLayout(shown: [], overflow: [], slots: [], symbolSize: symbolSizes.lowerBound * scale)
        }
        let share = room / Double(entries.count)
        let buttonWidth = min(share, widestButton * scale)
        let slots = entries.enumerated().map { index, view in
            let left = inset + share * Double(index)
            let right = index == entries.count - 1 ? width - inset : inset + share * Double(index + 1)
            let middle = (left + right) / 2
            let button = buttonWidth == share ? left...right : (middle - buttonWidth / 2)...(middle + buttonWidth / 2)
            return Slot(view: view, share: left...right, button: button)
        }
        let symbol = min(max(share / scale * 0.28, symbolSizes.lowerBound), symbolSizes.upperBound) * scale
        return SideRowLayout(shown: shown, overflow: overflow, slots: slots, symbolSize: symbol)
    }
}
