import AppKit
import DriftCore

// A tab's right click: what is offered is `TabMenu`'s, and this does
// what an item says, to the tab clicked.

/// What a tab menu item does, to which tab, as a menu item can hold it.
final class TabMenuChoice: NSObject {
    let action: TabMenu.Action
    weak var tab: WindowTab?

    init(_ action: TabMenu.Action, tab: WindowTab) {
        self.action = action
        self.tab = tab
    }
}

extension EditorWindowController {
    /// The menu for tab number `index`.
    func tabMenu(for index: Int) -> NSMenu? {
        guard tabs.indices.contains(index) else { return nil }
        let tab = tabs[index]
        let items = TabMenu.items(
            panes: editors.count, showing: panes(showing: tab).count, tabs: tabs.count,
            canMove: !isTransient && !isQuickEdit
        )
        let menu = NSMenu(title: "Tab")
        menu.autoenablesItems = false
        for item in items {
            guard let item else {
                menu.addItem(.separator())
                continue
            }
            let shown = NSMenuItem(title: item.title, action: #selector(chooseTabMenuItem(_:)), keyEquivalent: "")
            shown.target = self
            shown.representedObject = TabMenuChoice(item.action, tab: tab)
            shown.isEnabled = item.enabled
            menu.addItem(shown)
        }
        return menu
    }

    @objc private func chooseTabMenuItem(_ sender: NSMenuItem) {
        guard let choice = sender.representedObject as? TabMenuChoice, let tab = choice.tab,
              tabs.contains(where: { $0 === tab })
        else { return }
        switch choice.action {
        case .addToSplitScreen: addToSplitScreen(tab)
        case .exitSplitScreen: exitSplitScreen(tab)
        case .moveToNewWindow: moveToNewWindow(tab)
        case .close: close(tab)
        }
    }
}
