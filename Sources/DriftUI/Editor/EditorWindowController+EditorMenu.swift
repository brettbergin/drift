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
        for entry in entries {
            switch entry {
            case nil:
                menu.addItem(.separator())
            case let .command(id)?:
                if let item = commandItem(id, from: view) { menu.addItem(item) }
            case .addToSplitScreen?:
                menu.addItem(splitItem("Add to Split Screen", .addToSplitScreen, pane: pane))
            case .exitSplitScreen?:
                menu.addItem(splitItem("Exit Split Screen", .exitSplitScreen, pane: pane))
            }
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
