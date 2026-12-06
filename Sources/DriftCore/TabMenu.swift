import Foundation

// What a right click on a tab offers. The window does what an item
// says; what is offered, and when it can be chosen, is here.

/// The items of a tab's menu.
public enum TabMenu {
    /// What choosing an item does.
    public enum Action: Equatable, Sendable {
        /// Splits the window side by side, the tab in a pane of its own
        /// on the right.
        case addToSplitScreen
        /// Closes the panes that show the tab; it stays open as a tab.
        case exitSplitScreen
        case moveToNewWindow
        case close
    }

    /// One item: what it says, what it does, and whether it can be
    /// chosen now.
    public struct Item: Equatable, Sendable {
        public var title: String
        public var action: Action
        public var enabled: Bool

        public init(_ title: String, _ action: Action, enabled: Bool = true) {
            self.title = title
            self.action = action
            self.enabled = enabled
        }
    }

    /// The menu for a tab, nil between groups. `panes` is how many
    /// panes the window has, `showing` how many of them show the tab,
    /// and `tabs` how many tabs the window has. A tab is in a split
    /// screen while a pane shows it and there is another pane: it can
    /// leave it. Otherwise it can be added, while the window can be
    /// split further. `canMove` is whether the window lets a tab go to
    /// a window of its own at all.
    public static func items(panes: Int, showing: Int, tabs: Int, canMove: Bool = true) -> [Item?] {
        let split: Item = if panes > 1, showing > 0 {
            Item("Exit Split Screen", .exitSplitScreen)
        } else {
            Item("Add to Split Screen", .addToSplitScreen, enabled: panes < PaneLayout.maximumPanes)
        }
        return [
            split,
            nil,
            Item("Move Tab to New Window", .moveToNewWindow, enabled: canMove && tabs > 1),
            Item("Close Tab", .close),
        ]
    }
}
