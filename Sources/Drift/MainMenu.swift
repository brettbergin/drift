import AppKit
import DriftUI

/// The menu bar, built in code (there is no nib).
///
/// Items carry standard action selectors and no target, so each goes to
/// whoever in the responder chain implements it: the editor for editing,
/// its window controller for saving, the app delegate for new and open.
@MainActor
enum MainMenu {
    static func build() -> NSMenu {
        let main = NSMenu()
        main.addItem(menu("drift", [
            item("About drift", #selector(NSApplication.orderFrontStandardAboutPanel(_:))),
            .separator(),
            item("Hide drift", #selector(NSApplication.hide(_:)), "h"),
            item("Hide Others", #selector(NSApplication.hideOtherApplications(_:)), "h", [.command, .option]),
            .separator(),
            item("Quit drift", #selector(NSApplication.terminate(_:)), "q"),
        ]))
        main.addItem(menu("File", [
            item("New", #selector(AppDelegate.newDocument(_:)), "n"),
            item("Open...", #selector(AppDelegate.openDocument(_:)), "o"),
            .separator(),
            item("Save", #selector(EditorWindowController.saveDocument(_:)), "s"),
            item("Save As...", #selector(EditorWindowController.saveDocumentAs(_:)), "s", [.command, .shift]),
            item("Revert to Saved", #selector(EditorWindowController.revertDocumentToSaved(_:))),
            .separator(),
            item("Close", #selector(NSWindow.performClose(_:)), "w"),
        ]))
        main.addItem(menu("Edit", [
            item("Undo", #selector(EditorView.undo(_:)), "z"),
            item("Redo", #selector(EditorView.redo(_:)), "z", [.command, .shift]),
            .separator(),
            item("Cut", #selector(EditorView.cut(_:)), "x"),
            item("Copy", #selector(EditorView.copy(_:)), "c"),
            item("Paste", #selector(EditorView.paste(_:)), "v"),
            item("Select All", #selector(NSResponder.selectAll(_:)), "a"),
        ]))
        main.addItem(menu("Selection", [
            item("Select Next Occurrence", #selector(EditorView.selectNextOccurrence(_:)), "d"),
            item("Add Cursor Above", #selector(EditorView.addCursorAbove(_:)), String(UnicodeScalar(NSUpArrowFunctionKey)!), [.command, .option]),
            item("Add Cursor Below", #selector(EditorView.addCursorBelow(_:)), String(UnicodeScalar(NSDownArrowFunctionKey)!), [.command, .option]),
        ]))
        main.addItem(menu("Go", [
            item("Command Palette...", #selector(EditorWindowController.showCommandPalette(_:)), "p", [.command, .shift]),
            item("Go to Line...", #selector(EditorWindowController.showGoToLine(_:)), "g", [.control]),
        ]))
        let window = menu("Window", [
            item("Minimize", #selector(NSWindow.performMiniaturize(_:)), "m"),
            item("Zoom", #selector(NSWindow.performZoom(_:))),
        ])
        main.addItem(window)
        NSApp.windowsMenu = window.submenu
        return main
    }

    private static func menu(_ title: String, _ items: [NSMenuItem]) -> NSMenuItem {
        let menu = NSMenu(title: title)
        for item in items { menu.addItem(item) }
        let holder = NSMenuItem()
        holder.submenu = menu
        return holder
    }

    private static func item(
        _ title: String, _ action: Selector, _ key: String = "", _ modifiers: NSEvent.ModifierFlags = .command
    ) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: key)
        item.keyEquivalentModifierMask = modifiers
        return item
    }
}
