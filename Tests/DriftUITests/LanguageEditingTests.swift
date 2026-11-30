import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Editing that knows the language, through the view: the menu's
/// actions, and Return as the key bindings deliver it.
///
/// These need the packs' grammars built: `make grammars`.
@MainActor
@Suite("Editing that knows the language")
struct LanguageEditingTests {
    private static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    /// A view on `text` in `language`, with the caret at the end of its
    /// first line.
    private func editor(_ text: String, language: String?) throws -> EditorView {
        let session = try EngineSession()
        try session.configureSyntax(
            packs: Self.root.appendingPathComponent("packs"), grammars: Self.root.appendingPathComponent("build/grammars")
        )
        let document = try EditorDocument.untitled(in: session, text: text)
        try document.setLanguage(language)
        let first = text.split(separator: "\n", omittingEmptySubsequences: false).first.map(String.init) ?? ""
        try document.setCursor(TextPosition(line: 0, column: UInt64(first.utf16.count)))
        let view = EditorView(document: document, pasteboard: NSPasteboard(name: .init("drift-language-\(UUID().uuidString)")))
        view.frame = NSRect(x: 0, y: 0, width: 800, height: 300)
        let window = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: true)
        window.contentView = view
        window.makeFirstResponder(view)
        view.documentDidChangeElsewhere()
        return view
    }

    private func text(_ view: EditorView) throws -> String {
        try view.document.text(in: TextRange(start: 0, end: 10000))
    }

    @Test("Toggle Comment comments the caret's line the language's way, and brings it back")
    func toggleComment() throws {
        let view = try editor("x = 1\ny = 2\n", language: "python")
        view.toggleComment(nil)
        #expect(try text(view) == "# x = 1\ny = 2\n")
        view.toggleComment(nil)
        #expect(try text(view) == "x = 1\ny = 2\n")

        let swift = try editor("let x = 1\n", language: "swift")
        swift.toggleComment(nil)
        #expect(try text(swift) == "// let x = 1\n")
    }

    @Test("Return goes one level in after what opens a block")
    func newline() throws {
        let view = try editor("def f():\n", language: "python")
        view.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        view.insertText("pass", replacementRange: NSRange(location: NSNotFound, length: 0))
        #expect(try text(view) == "def f():\n    pass\n")
    }

    @Test("Expand Selection grows to what holds the caret, and Shrink Selection goes back")
    func expandAndShrink() throws {
        let view = try editor("x = foo(bar, 42)\n", language: "python")
        try view.document.setCursor(TextPosition(line: 0, column: 9))
        view.documentDidChangeElsewhere()
        view.expandSelection(nil)
        #expect(try view.document.selectedText() == ["bar"])
        view.expandSelection(nil)
        #expect(try view.document.selectedText() == ["(bar, 42)"])
        #expect(view.selectedRange() == NSRange(location: 7, length: 9), "the view follows")
        view.shrinkSelection(nil)
        #expect(try view.document.selectedText() == ["bar"])
        view.shrinkSelection(nil)
        #expect(view.selectedRange() == NSRange(location: 9, length: 0))
    }

    @Test("They are commands, with keys")
    func commands() {
        let keys = Dictionary(uniqueKeysWithValues: MainMenu.commands.map { ($0.id, $0.key) })
        #expect(keys["edit.toggle_comment"] == "cmd+/")
        #expect(keys["selection.expand"] == "ctrl+shift+cmd+right")
        #expect(keys["selection.shrink"] == "ctrl+shift+cmd+left")
        for command in MainMenu.commands where ["edit.toggle_comment", "selection.expand", "selection.shrink"].contains(command.id) {
            #expect(EditorView.instancesRespond(to: command.action), "\(command.id)")
        }
    }
}
