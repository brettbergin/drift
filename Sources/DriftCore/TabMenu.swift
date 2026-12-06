import Foundation

// What a right click on a tab offers. The window does what an item
// says; what is offered, and when it can be chosen, is here.

/// The items of a tab's menu.
public enum TabMenu {
    /// What choosing an item does.
    public enum Action: Equatable, Sendable {
        /// Moves the tab, and what it shows, out of the first pane into
        /// the split screen on its right, made for it if there is none.
        case addToSplitScreen
        /// Moves the tab back into the first pane. A pane left with no
        /// tab closes.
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

    /// The menu for a tab, nil between groups, on the bar of the pane
    /// it is in. The first pane is the window's own; the others are its
    /// split screen. A tab in the first pane can be added to the split
    /// screen while that pane would still have a tab; one in another
    /// pane can exit it, back to the first. `here` is how many tabs the
    /// pane holds, and `tabs` how many the window has. `canMove` is
    /// whether the window lets a tab go to a window of its own at all.
    public static func items(inFirstPane: Bool, here: Int, tabs: Int, canMove: Bool = true) -> [Item?] {
        let split = if inFirstPane {
            Item("Add to Split Screen", .addToSplitScreen, enabled: here > 1)
        } else {
            Item("Exit Split Screen", .exitSplitScreen)
        }
        return [
            split,
            nil,
            Item("Move Tab to New Window", .moveToNewWindow, enabled: canMove && tabs > 1),
            Item("Close Tab", .close),
        ]
    }
}
