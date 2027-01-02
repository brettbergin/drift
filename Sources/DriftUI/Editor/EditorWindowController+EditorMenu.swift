import AppKit
import DriftCore

// A right click in the text: what is offered is `EditorMenu`'s, and
// each item is the menu bar's command, on the key the menu bar has for
// it, sent to whoever the menu bar's would go to.

extension EditorWindowController {
    /// The menu for a right click in `view`, whose caret is now where
    /// was clicked. Nil when nothing applies.
    func editorMenu(for view: EditorView) -> NSMenu? {
        let pane = grid.pane(of: view) ?? firstPane
        let document = view.document
        let caret = (try? document.info())?.caret
        let here = EditorMenu.Here(
            name: ((try? document.wordAtCaret()) ?? nil) != nil,
            selection: (try? document.selectedText())?.contains { !$0.isEmpty } ?? false,
            changed: caret.map { EditorMenu.changed(line: $0.line, in: changedRuns) } ?? false,
            inFirstPane: pane == firstPane,
            tabsInPane: barTabs(pane).count
        )
        let entries = EditorMenu.entries(here) { id in commandItem(id, from: view) != nil }
        guard !entries.isEmpty else { return nil }
        let menu = NSMenu(title: "Editor")
        menu.autoenablesItems = false
        let flow = NSMenu(title: "Flow")
        flow.autoenablesItems = false
        var groups: [[NSMenuItem]] = []
        func extra(_ ids: [String]) {
            let items = ids.compactMap { commandItem($0, from: view) }
            if !items.isEmpty { groups.append(items) }
        }
        if here.selection { extra(DesktopActions.shared.selection) }
        for group in entries.split(separator: nil) {
            var items: [NSMenuItem] = []
            for entry in group {
                switch entry {
                case nil: break
                case let .command(id)?:
                    if let item = commandItem(id, from: view) {
                        if id.hasPrefix("flow.") && id != "flow.mark_source" { flow.addItem(item) } else { items.append(item) }
                    }
                case .addToSplitScreen?:
                    items.append(splitItem("Add to Split Screen", .addToSplitScreen, pane: pane))
                case .exitSplitScreen?:
                    items.append(splitItem("Exit Split Screen", .exitSplitScreen, pane: pane))
                }
            }
            if !items.isEmpty { groups.append(items) }
        }
        for group in groups {
            if menu.numberOfItems > 0 { menu.addItem(.separator()) }
            for item in group { menu.addItem(item) }
        }
        var more = [NSMenu]()
        if flow.numberOfItems > 0 { more.append(flow) }
        if (try? document.info().path) != nil {
            let file = NSMenu(title: "File")
            file.autoenablesItems = false
            for id in DesktopActions.shared.document {
                if let item = commandItem(id, from: view) { file.addItem(item) }
            }
            if file.numberOfItems > 0 { more.append(file) }
        }
        if menu.numberOfItems > 0 && !more.isEmpty { menu.addItem(.separator()) }
        for sub in more {
            let parent = NSMenuItem(title: sub.title, action: nil, keyEquivalent: "")
            parent.submenu = sub
            menu.addItem(parent)
        }
        return menu
    }

    /// The menu bar's command `id` as an item sent to whoever answers
    /// it from `view`, with its key; nil if nobody does, or they say it
    /// cannot be done now.
    private func commandItem(_ id: String, from view: EditorView) -> NSMenuItem? {
        guard let command = MainMenu.command(id),
              let target = MainMenu.answerer(of: command.action, from: view)
        else { return nil }
        let item = NSMenuItem(title: command.title, action: command.action, keyEquivalent: "")
        item.identifier = NSUserInterfaceItemIdentifier(id)
        // Why Is This names the capability the line's own sites carry.
        if id == "flow.why_capability", let title = whyCapabilityTitle(for: view.document) { item.title = title }
        if let validator = target as? any NSMenuItemValidation, !validator.validateMenuItem(item) { return nil }
        item.target = target
        // The key the menu bar has, which is the keys file's; the
        // default without one.
        if let bar = NSApplication.shared.mainMenu, let there = MainMenu.item(for: id, in: bar) {
            item.keyEquivalent = there.keyEquivalent
            item.keyEquivalentModifierMask = there.keyEquivalentModifierMask
        } else if let key = command.key, let chord = KeyChord(key) {
            item.keyEquivalent = chord.menuKeyEquivalent
            item.keyEquivalentModifierMask = chord.menuModifierMask
        }
        return item
    }

    private func splitItem(_ title: String, _ action: TabMenu.Action, pane: PaneLayout.Pane) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: #selector(chooseEditorSplit(_:)), keyEquivalent: "")
        item.target = self
        item.representedObject = TabMenuChoice(action, tab: currentTab, pane: pane)
        return item
    }

    @objc private func chooseEditorSplit(_ sender: NSMenuItem) {
        guard let choice = sender.representedObject as? TabMenuChoice, let tab = choice.tab,
              tabs.contains(where: { $0 === tab })
        else { return }
        switch choice.action {
        case .addToSplitScreen: addToSplitScreen(tab, from: choice.pane)
        case .exitSplitScreen: exitSplitScreen(tab, from: choice.pane)
        default: break
        }
    }
}
