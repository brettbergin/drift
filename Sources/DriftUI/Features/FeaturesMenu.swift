import AppKit
import DriftCore

/// The Features menu: what programs outside drift have added to it.
///
/// Each command a feature added is an item, and each panel an item
/// that shows it. The menu is in the bar, before Window, only while
/// there is something in it; and since the palette is built from the
/// bar, what is here is in the palette too.
///
/// A feature's command is run here: its program is told. Showing a
/// panel is the window's to do, the one in front. A command has the key
/// the keys file gives it by its id.
@MainActor
public final class FeaturesMenu: NSObject {
    /// What the menu is called.
    public static let title = "Features"

    private let server: ControlServer
    /// The keys, as the keys file gives them: a feature's command has
    /// the one given to its id. The menu takes them in when it is next
    /// updated.
    public var keymap: Keymap?

    public init(server: ControlServer) {
        self.server = server
    }

    /// Makes `menuBar` say what features have added, as it is now.
    public func update(_ menuBar: NSMenu) {
        let commands = server.features.commands
        let panels = server.features.panels
        let place = menuBar.items.firstIndex { $0.submenu?.title == Self.title }
        guard !commands.isEmpty || !panels.isEmpty else {
            if let place { menuBar.removeItem(at: place) }
            return
        }
        let menu: NSMenu
        if let place, let had = menuBar.items[place].submenu {
            menu = had
            menu.removeAllItems()
        } else {
            menu = NSMenu(title: Self.title)
            let holder = NSMenuItem()
            holder.submenu = menu
            let window = menuBar.items.firstIndex { $0.submenu?.title == "Window" } ?? menuBar.items.count
            menuBar.insertItem(holder, at: window)
        }
        for command in commands {
            let item = NSMenuItem(title: command.title, action: #selector(runFeatureCommand(_:)), keyEquivalent: "")
            // An item holds its target weakly: whoever made this menu
            // keeps it.
            item.target = self
            item.representedObject = command.id
            if let chord = keymap?.key(for: command.id) {
                item.keyEquivalent = chord.menuKeyEquivalent
                item.keyEquivalentModifierMask = chord.menuModifierMask
            }
            menu.addItem(item)
        }
        if !commands.isEmpty, !panels.isEmpty { menu.addItem(.separator()) }
        for panel in panels {
            let item = NSMenuItem(
                title: "Show \(panel.title)", action: #selector(EditorWindowController.showFeaturePanel(_:)), keyEquivalent: ""
            )
            item.representedObject = panel.id
            menu.addItem(item)
        }
    }

    /// Runs the feature's command that `sender`, an item of the menu,
    /// is for. One whose feature has gone does nothing.
    @objc public func runFeatureCommand(_ sender: Any?) {
        guard let id = (sender as? NSMenuItem)?.representedObject as? String else { return }
        server.invoke(id)
    }
}
