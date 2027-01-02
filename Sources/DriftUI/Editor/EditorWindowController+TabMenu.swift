import AppKit
import DriftCore

// A tab's right click: what is offered is `TabMenu`'s, and this does
// what an item says, to the tab clicked, in the pane whose bar it is on.
// And each pane's own tab bar, while the window is split.

/// What a tab menu item does, to which tab, from which pane, as a menu
/// item can hold it.
final class TabMenuChoice: NSObject {
    let action: TabMenu.Action
    weak var tab: (any PaneTab)?
    let pane: PaneLayout.Pane

    init(_ action: TabMenu.Action, tab: any PaneTab, pane: PaneLayout.Pane) {
        self.action = action
        self.tab = tab
        self.pane = pane
    }
}

extension EditorWindowController {
    /// The tabs the bar over `pane` shows: the window's bar, with every
    /// tab, while there is one pane.
    func barTabs(_ pane: PaneLayout.Pane) -> [any PaneTab] {
        isSplit ? items(in: pane) : strip
    }

    /// The menu for tab number `index` of the bar over `pane`; the
    /// window's bar is the first pane's.
    func tabMenu(for index: Int, in pane: PaneLayout.Pane? = nil) -> NSMenu? {
        let pane = pane ?? firstPane
        let shown = barTabs(pane)
        guard shown.indices.contains(index) else { return nil }
        let tab = shown[index]
        let items = TabMenu.items(
            inFirstPane: pane == firstPane, here: shown.count, tabs: tabs.count, canMove: !isTransient && !isQuickEdit
        )
        let menu = NSMenu(title: "Tab")
        menu.autoenablesItems = false
        tabActions(tab, in: menu)
        if !menu.items.isEmpty { menu.addItem(.separator()) }
        for item in items {
            guard let item else {
                menu.addItem(.separator())
                continue
            }
            let entry = NSMenuItem(title: item.title, action: #selector(chooseTabMenuItem(_:)), keyEquivalent: "")
            entry.target = self
            entry.representedObject = TabMenuChoice(item.action, tab: tab, pane: pane)
            entry.isEnabled = item.enabled
            menu.addItem(entry)
        }
        return menu
    }

    @objc private func chooseTabMenuItem(_ sender: NSMenuItem) {
        guard let choice = sender.representedObject as? TabMenuChoice, let tab = choice.tab,
              strip.contains(where: { $0 === tab })
        else { return }
        switch choice.action {
        case .addToSplitScreen: addToSplitScreen(tab, from: choice.pane)
        case .exitSplitScreen: exitSplitScreen(tab, from: choice.pane)
        case .moveToNewWindow: moveToNewWindow(item: tab)
        case .close: close(item: tab, in: choice.pane)
        }
    }

    // MARK: A pane's own bar

    /// A tab bar for `pane`: a click shows the tab there and gives the
    /// pane the keyboard; a tab dragged onto another pane goes there.
    func makePaneBar(for pane: PaneLayout.Pane) -> TabBarView {
        let bar = TabBarView(theme: theme)
        bar.onSelect = { [weak self] index in
            guard let self, let tab = barTabs(pane)[safe: index] else { return }
            focus(pane)
            select(tab)
        }
        bar.onClose = { [weak self] index in
            guard let self, let tab = barTabs(pane)[safe: index] else { return }
            close(item: tab, in: pane)
        }
        bar.onMove = { [weak self] index, gap in
            guard let self else { return }
            let shown = barTabs(pane)
            guard let tab = shown[safe: index], let from = strip.firstIndex(where: { $0 === tab }) else { return }
            // The gap among this bar's tabs, as a gap among the window's.
            let to = if let after = shown[safe: gap] {
                strip.firstIndex { $0 === after } ?? strip.count
            } else {
                (shown.last.flatMap { last in strip.firstIndex { $0 === last } } ?? strip.count - 1) + 1
            }
            moveTab(from: from, to: to)
        }
        bar.onDropOutside = { [weak self] index, point in
            guard let self, let tab = barTabs(pane)[safe: index] else { return }
            if let target = self.pane(atScreen: point) {
                if target != pane { move(tab, from: pane, to: target) }
                return
            }
            guard let from = strip.firstIndex(where: { $0 === tab }) else { return }
            dropTab(from, at: point)
        }
        bar.onMenu = { [weak self] index in self?.tabMenu(for: index, in: pane) }
        return bar
    }

    /// Gives `pane` the keyboard.
    private func focus(_ pane: PaneLayout.Pane) {
        giveKeyboard(to: pane)
    }

    /// The pane of this window, its bar or its text, at `point` on the
    /// screen; nil if there is none there.
    func pane(atScreen point: CGPoint) -> PaneLayout.Pane? {
        guard let window, window.frame.contains(point) else { return nil }
        let local = grid.convert(window.convertPoint(fromScreen: point), from: nil)
        return grid.arrangement.panes.first { pane in
            let header = grid.header(for: pane)?.frame ?? .null
            return grid.view(for: pane).map { $0.frame.union(header).contains(local) } ?? false
        }
    }
}

extension Array {
    subscript(safe index: Int) -> Element? {
        indices.contains(index) ? self[index] : nil
    }
}
