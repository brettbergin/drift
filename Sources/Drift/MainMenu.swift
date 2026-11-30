import AppKit
import DriftUI

/// The menu bar, built in code (there is no nib).
///
/// Items carry standard action selectors and no target, so each goes to
/// whoever in the responder chain implements it: the editor for editing,
/// its window controller for saving and for panes, the app delegate for
/// new and open.
///
/// Panes use the keys Ghostty uses for splits (Cmd+D, Cmd+Shift+D,
/// Cmd+Option+arrows, Cmd+Control+arrows, Cmd+Control+=, Cmd+Shift+Return),
/// so the hands that split a terminal split an editor. That takes Cmd+D
/// and Cmd+Option+Up/Down from the cursor commands, which have Xcode's
/// keys instead.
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
            // The pane with the keyboard, or the window when it is the last.
            item("Close", #selector(EditorWindowController.closePane(_:)), "w"),
            item("Close Window", #selector(NSWindow.performClose(_:)), "w", [.command, .shift]),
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
        let (left, right, up, down) = (
            String(UnicodeScalar(NSLeftArrowFunctionKey)!), String(UnicodeScalar(NSRightArrowFunctionKey)!),
            String(UnicodeScalar(NSUpArrowFunctionKey)!), String(UnicodeScalar(NSDownArrowFunctionKey)!)
        )
        main.addItem(menu("Selection", [
            item("Select Next Occurrence", #selector(EditorView.selectNextOccurrence(_:)), "e", [.command, .option]),
            item("Add Cursor Above", #selector(EditorView.addCursorAbove(_:)), up, [.control, .shift]),
            item("Add Cursor Below", #selector(EditorView.addCursorBelow(_:)), down, [.control, .shift]),
        ]))
        main.addItem(menu("View", [
            item("Split Right", #selector(EditorWindowController.splitRight(_:)), "d"),
            item("Split Down", #selector(EditorWindowController.splitDown(_:)), "d", [.command, .shift]),
            .separator(),
            item("Focus Pane Left", #selector(EditorWindowController.focusPaneLeft(_:)), left, [.command, .option]),
            item("Focus Pane Right", #selector(EditorWindowController.focusPaneRight(_:)), right, [.command, .option]),
            item("Focus Pane Above", #selector(EditorWindowController.focusPaneUp(_:)), up, [.command, .option]),
            item("Focus Pane Below", #selector(EditorWindowController.focusPaneDown(_:)), down, [.command, .option]),
            .separator(),
            item("Move Divider Left", #selector(EditorWindowController.resizePaneLeft(_:)), left, [.command, .control]),
            item("Move Divider Right", #selector(EditorWindowController.resizePaneRight(_:)), right, [.command, .control]),
            item("Move Divider Up", #selector(EditorWindowController.resizePaneUp(_:)), up, [.command, .control]),
            item("Move Divider Down", #selector(EditorWindowController.resizePaneDown(_:)), down, [.command, .control]),
            item("Equalize Panes", #selector(EditorWindowController.equalizePanes(_:)), "=", [.command, .control]),
            item("Zoom Pane", #selector(EditorWindowController.zoomPane(_:)), "\r", [.command, .shift]),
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
