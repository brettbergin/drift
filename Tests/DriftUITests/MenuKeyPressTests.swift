import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Keys as they are pressed. A menu item's key is given as the key's
/// own character and the modifiers held with it; what arrives when the
/// key is pressed with Shift is the shifted character (`}` for `]`). The
/// menus have to answer to that, or a key the menu shows does nothing.
///
/// The events are made the way a US keyboard sends them.
@MainActor
@Suite("Menu keys, pressed")
struct MenuKeyPressTests {
    private static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    private func window(_ text: String) throws -> EditorWindowController {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: EngineSession(), text: text), contentSize: NSSize(width: 700, height: 400)
        )
        controller.askToSave = { _ in .cancel }
        return controller
    }

    /// The menu bar with its default keys, every item aimed at `target`
    /// if `target` answers to its action. (In the app the items find
    /// their target through the window with the keyboard; a test has no
    /// such window.)
    private func menu(aimedAt targets: [NSObject]) -> NSMenu {
        let menu = MainMenu.build(keymap: Keymap(defaults: MainMenu.keymapDefaults, file: nil))
        for top in menu.items {
            for item in top.submenu?.items ?? [] {
                guard let action = item.action else { continue }
                item.target = targets.first { $0.responds(to: action) }
            }
        }
        return menu
    }

    /// Presses the key numbered `code` with `flags` held. The event is
    /// made from the key's number, so the characters it carries are the
    /// ones the system works out for this keyboard, as for a real press.
    /// `typed` names the key for whoever reads the test.
    private func press(_ typed: String, code: UInt16, _ flags: NSEvent.ModifierFlags, in menu: NSMenu) throws -> Bool {
        let made = try #require(CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true), "\(typed)")
        var held: CGEventFlags = []
        if flags.contains(.command) { held.insert(.maskCommand) }
        if flags.contains(.shift) { held.insert(.maskShift) }
        if flags.contains(.option) { held.insert(.maskAlternate) }
        if flags.contains(.control) { held.insert(.maskControl) }
        made.flags = held
        let event = try #require(NSEvent(cgEvent: made), "\(typed)")
        return menu.performKeyEquivalent(with: event)
    }

    @Test("Command+Shift+] and Command+Shift+[ go to the next and the previous tab")
    func tabKeys() throws {
        let controller = try window("one\n")
        let first = controller.editorDocument.id
        controller.newTab(nil)
        let second = controller.editorDocument.id
        let menu = menu(aimedAt: [controller])
        #expect(try press("}", code: 30, [.command, .shift], in: menu))
        #expect(controller.editorDocument.id == first)
        #expect(try press("{", code: 33, [.command, .shift], in: menu))
        #expect(controller.editorDocument.id == second)
    }

    @Test("Command+Shift+\\ goes to the matching bracket")
    func bracketKey() throws {
        let controller = try window("f(a, [b])\n")
        try controller.editorDocument.setCursor(TextPosition(line: 0, column: 1))
        controller.editor.documentDidChangeElsewhere()
        let menu = menu(aimedAt: [controller.editor, controller])
        #expect(try press("|", code: 42, [.command, .shift], in: menu))
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 0, column: 8))
    }

    @Test("Command+Shift+O and Command+T, letters, reach their commands too")
    func letterKeys() throws {
        let controller = try window("one\n")
        let menu = menu(aimedAt: [controller.editor, controller])
        #expect(try press("t", code: 17, [.command], in: menu))
        #expect(controller.tabs.count == 2)
        // With Shift a letter arrives as a capital.
        #expect(try press("D", code: 2, [.command, .shift], in: menu))
        #expect(controller.editors.count == 2, "Split Down")
    }

    @Test("F12 goes to a definition, and Control+- and Control+Shift+- go back and forward")
    func navigationKeys() throws {
        // A document that is its own folder, as far as names go: line 0
        // defines `one`, and line 2 calls it.
        let controller = try window("def one():\n    pass\none()\n")
        try controller.editorDocument.session.configureSyntax(
            packs: Self.root.appendingPathComponent("packs"), grammars: Self.root.appendingPathComponent("build/grammars")
        )
        try controller.editorDocument.setLanguage("python")
        controller.goTo(TextPosition(line: 2, column: 1))
        let menu = menu(aimedAt: [controller.editor, controller])
        #expect(try press("F12", code: 111, [], in: menu))
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 0, column: 4))
        #expect(try press("-", code: 27, [.control], in: menu))
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 2, column: 1))
        // With Shift the key arrives as an underscore.
        #expect(try press("_", code: 27, [.control, .shift], in: menu))
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 0, column: 4))
    }

    @Test("A key no command has does nothing")
    func noSuchKey() throws {
        let controller = try window("one\n")
        let menu = menu(aimedAt: [controller.editor, controller])
        #expect(try !press("}", code: 30, [.command, .option, .shift], in: menu))
        #expect(controller.tabs.count == 1)
    }
}
