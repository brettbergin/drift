import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The menu bar and the commands behind it. Every menu item is a command
/// with an id, and a command's key is whatever the keymap gives it.
@MainActor
@Suite("MainMenu")
struct MainMenuTests {
    @Test("Ask has a keyboard-accessible command")
    func chatCommand() throws {
        let ask = try item("flow.chat", in: MainMenu.build(keymap: keymap()))
        #expect(ask.title == "Ask Drift...")
        #expect(!ask.keyEquivalent.isEmpty)
        let rules = try item("flow.rules", in: MainMenu.build(keymap: keymap()))
        #expect(rules.title == "Project Rules...")
        #expect(!rules.keyEquivalent.isEmpty)
    }


    private func keymap(_ file: String? = nil) -> Keymap {
        Keymap(defaults: MainMenu.keymapDefaults, file: file.map(TOMLDocument.parse))
    }

    /// The item for a command in a built menu bar.
    private func item(_ id: String, in menu: NSMenu) throws -> NSMenuItem {
        let command = try #require(MainMenu.command(id))
        for top in menu.items {
            if let found = top.submenu?.items.first(where: { $0.action == command.action && $0.title == command.title }) {
                return found
            }
        }
        throw MissingItem(id: id)
    }

    private struct MissingItem: Error {
        let id: String
    }

    private func arrow(_ key: Int) -> String {
        String(UnicodeScalar(UInt16(key))!)
    }

    @Test("Every command has an id of its own, shaped like menu.name, and a title")
    func commands() {
        let commands = MainMenu.commands
        #expect(commands.count > 30)
        #expect(Set(commands.map(\.id)).count == commands.count)
        for command in commands {
            #expect(command.id.wholeMatch(of: /[a-z]+(\.[a-z_]+)+/) != nil, "\(command.id)")
            #expect(!command.title.isEmpty)
        }
        #expect(MainMenu.command("pane.split_right")?.title == "Split Right")
        #expect(MainMenu.command("no.such") == nil)
    }

    @Test("Every default key is one drift can use, and no two commands share one")
    func defaults() {
        let keymap = keymap()
        #expect(keymap.diagnostics.isEmpty, "\(keymap.diagnostics)")
        let keys = MainMenu.keymapDefaults.compactMap(\.key).compactMap(KeyChord.init)
        #expect(Set(keys).count == keys.count)
        #expect(keys.count == MainMenu.keymapDefaults.compactMap(\.key).count)
    }

    @Test("The menu bar has the menus in order, and an item for every command")
    func menus() throws {
        let menu = MainMenu.build(keymap: keymap())
        #expect(menu.items.map { $0.submenu?.title ?? "" } == [
            "drift", "File", "Edit", "Selection", "View", "Go", "Project", "Git", "Flow", "Window",
        ])
        for command in MainMenu.commands {
            let found = try item(command.id, in: menu)
            #expect(found.target == nil, "\(command.id) goes to whoever in the responder chain answers")
        }
    }

    @Test("Items carry the keys of the keymap")
    func defaultKeys() throws {
        let menu = MainMenu.build(keymap: keymap())
        let cases: [(String, String, NSEvent.ModifierFlags)] = [
            ("file.save", "s", [.command]),
            ("file.save_as", "s", [.command, .shift]),
            ("file.close", "w", [.command]),
            ("pane.split_right", "d", [.command]),
            ("pane.split_down", "d", [.command, .shift]),
            ("pane.focus_left", arrow(NSLeftArrowFunctionKey), [.command, .option]),
            ("pane.divider_down", arrow(NSDownArrowFunctionKey), [.command, .control]),
            ("pane.equalize", "=", [.command, .control]),
            ("pane.zoom", "\r", [.command, .shift]),
            ("selection.select_next_occurrence", "e", [.command, .option]),
            ("selection.add_cursor_above", arrow(NSUpArrowFunctionKey), [.control, .shift]),
            ("go.command_palette", "p", [.command, .shift]),
            ("go.line", "g", [.control]),
            ("app.quit", "q", [.command]),
        ]
        for (id, key, modifiers) in cases {
            let found = try item(id, in: menu)
            #expect(found.keyEquivalent == key, "\(id)")
            #expect(found.keyEquivalentModifierMask == modifiers, "\(id)")
        }
        #expect(try item("file.revert", in: menu).keyEquivalent == "", "no key by default")
    }

    @Test("A keys file changes the menu's keys")
    func customKeys() throws {
        let menu = MainMenu.build(keymap: keymap("""
        file.save = ""
        file.revert = "cmd+shift+r"

        [selection]
        select_next_occurrence = "cmd+d"

        [pane]
        split_right = "cmd+\\\\"
        zoom = "f6"
        """))
        #expect(try item("file.save", in: menu).keyEquivalent == "")
        let revert = try item("file.revert", in: menu)
        #expect(revert.keyEquivalent == "r")
        #expect(revert.keyEquivalentModifierMask == [.command, .shift])
        #expect(try item("selection.select_next_occurrence", in: menu).keyEquivalent == "d")
        let split = try item("pane.split_right", in: menu)
        #expect(split.keyEquivalent == "\\")
        #expect(split.keyEquivalentModifierMask == [.command])
        let zoom = try item("pane.zoom", in: menu)
        #expect(zoom.keyEquivalent == arrow(NSF6FunctionKey))
        #expect(zoom.keyEquivalentModifierMask == [])
        // Untouched commands keep their defaults.
        #expect(try item("pane.split_down", in: menu).keyEquivalent == "d")
    }

    @Test("Every command's action is one something in the app answers")
    func actions() {
        // New and Open are the app delegate's, which is not in this
        // target; they are AppKit's own selector names. What else it
        // answers is in `AppActions`, which it conforms to.
        let delegates: Set<String> = [
            "newDocument:", "openDocument:", NSStringFromSelector(#selector(AppActions.checkForUpdates(_:))),
            NSStringFromSelector(#selector(AppActions.increaseFontSize(_:))),
            NSStringFromSelector(#selector(AppActions.decreaseFontSize(_:))),
            NSStringFromSelector(#selector(AppActions.resetFontSize(_:))),
            NSStringFromSelector(#selector(AppActions.showSettings(_:))),
            NSStringFromSelector(#selector(AppActions.showNotices(_:))),
        ]
        let answerers: [AnyClass] = [EditorWindowController.self, EditorView.self, NSApplication.self, NSWindow.self]
        for command in MainMenu.commands {
            let name = NSStringFromSelector(command.action)
            let answered = delegates.contains(name) || answerers.contains { $0.instancesRespond(to: command.action) }
            #expect(answered, "\(command.id) -> \(name)")
        }
    }

    @Test("Cmd+= and Cmd+- make the editor's text bigger and smaller, and Cmd+0 puts it back, in the View menu")
    func fontSize() throws {
        let menu = MainMenu.build(keymap: keymap())
        let view = try #require(menu.items.first { $0.submenu?.title == "View" }?.submenu)
        let expected: [(id: String, title: String, key: String, action: Selector)] = [
            ("view.increase_font_size", "Increase Font Size", "=", #selector(AppActions.increaseFontSize(_:))),
            ("view.decrease_font_size", "Decrease Font Size", "-", #selector(AppActions.decreaseFontSize(_:))),
            ("view.reset_font_size", "Reset Font Size", "0", #selector(AppActions.resetFontSize(_:))),
        ]
        for (id, title, key, action) in expected {
            let found = try item(id, in: menu)
            #expect(found.title == title)
            #expect(found.keyEquivalent == key, "\(id)")
            #expect(found.keyEquivalentModifierMask == [.command], "\(id)")
            // The app delegate's: the size is every window's.
            #expect(found.action == action, "\(id)")
            #expect(view.items.contains(found), "\(id) is in the View menu")
        }
        // Like any command, a keys file can move them.
        let moved = MainMenu.build(keymap: keymap(#"view.increase_font_size = "cmd+shift+=""#))
        let bigger = try item("view.increase_font_size", in: moved)
        #expect(bigger.keyEquivalent == "=")
        #expect(bigger.keyEquivalentModifierMask == [.command, .shift])
    }

    @Test("The palette lists the menus' commands with the keys the keymap gave them")
    func palette() throws {
        // Without a window, the commands the app itself answers are the
        // ones the palette offers; the palette leaves out what nothing
        // would answer.
        _ = NSApplication.shared
        let items = PaletteItem.items(from: MainMenu.build(keymap: keymap()), skipping: [])
        let quit = try #require(items.first { $0.title == "Quit drift" })
        #expect(quit.detail == "drift  \u{2318}Q")

        let rebound = PaletteItem.items(from: MainMenu.build(keymap: keymap(#"app.quit = "cmd+shift+q""#)), skipping: [])
        #expect(rebound.first { $0.title == "Quit drift" }?.detail == "drift  \u{21E7}\u{2318}Q")
    }

    @Test("docs/keys.md lists every command with its default key, and nothing else")
    func documented() throws {
        let file = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("docs/keys.md")
        let text = try String(contentsOf: file, encoding: .utf8)
        // Table rows: | `id` | what it does | `key` |
        var documented: [String: String] = [:]
        for line in text.split(separator: "\n") where line.hasPrefix("| `") {
            let cells = line.split(separator: "|", omittingEmptySubsequences: false).map { $0.trimmingCharacters(in: .whitespaces) }
            try #require(cells.count == 5, "\(line)")
            documented[cells[1].trimmingCharacters(in: ["`"])] = cells[3].trimmingCharacters(in: ["`"])
        }
        let actual = Dictionary(uniqueKeysWithValues: MainMenu.commands.map { ($0.id, $0.key ?? "") })
        // The same key, however its parts are ordered.
        func canonical(_ keys: [String: String]) -> [String: String] {
            keys.mapValues { KeyChord($0)?.description ?? $0 }
        }
        #expect(canonical(documented) == canonical(actual))
    }

    @Test("A chord as a menu shortcut")
    func chords() throws {
        func shortcut(_ text: String) throws -> (String, NSEvent.ModifierFlags) {
            let chord = try #require(KeyChord(text))
            return (chord.menuKeyEquivalent, chord.menuModifierMask)
        }
        #expect(try shortcut("cmd+shift+d") == ("d", [.command, .shift]))
        #expect(try shortcut("ctrl+opt+shift+cmd+k") == ("k", [.control, .option, .shift, .command]))
        #expect(try shortcut("cmd+return") == ("\r", [.command]))
        #expect(try shortcut("cmd+tab") == ("\t", [.command]))
        #expect(try shortcut("cmd+space") == (" ", [.command]))
        #expect(try shortcut("cmd+escape") == ("\u{1B}", [.command]))
        #expect(try shortcut("cmd+delete") == ("\u{8}", [.command]))
        #expect(try shortcut("cmd+forward_delete") == (arrow(NSDeleteFunctionKey), [.command]))
        #expect(try shortcut("cmd+right") == (arrow(NSRightArrowFunctionKey), [.command]))
        #expect(try shortcut("cmd+home") == (arrow(NSHomeFunctionKey), [.command]))
        #expect(try shortcut("cmd+page_down") == (arrow(NSPageDownFunctionKey), [.command]))
        #expect(try shortcut("f1") == (arrow(NSF1FunctionKey), []))
        #expect(try shortcut("shift+f12") == (arrow(NSF12FunctionKey), [.shift]))
        #expect(try shortcut("cmd++") == ("+", [.command]))
    }
}
