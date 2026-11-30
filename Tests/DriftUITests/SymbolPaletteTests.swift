import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Go to Symbol and Set Language: the two lists a window offers about
/// its document's language, and what choosing from them does.
///
/// These need the packs' grammars built: `make grammars`.
@MainActor
@Suite("Go to Symbol and Set Language")
struct SymbolPaletteTests {
    private static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    private func window(_ text: String, language: String?) throws -> EditorWindowController {
        _ = NSApplication.shared
        let session = try EngineSession()
        try session.configureSyntax(
            packs: Self.root.appendingPathComponent("packs"), grammars: Self.root.appendingPathComponent("build/grammars")
        )
        let document = try EditorDocument.untitled(in: session, text: text)
        try document.setLanguage(language)
        let controller = EditorWindowController(document: document, contentSize: NSSize(width: 600, height: 300))
        controller.refresh()
        return controller
    }

    private let python = "class Greeter:\n    def greet(self):\n        pass\n\ndef main():\n    pass\n"

    @Test("Go to Symbol lists what the document defines")
    func symbols() throws {
        let controller = try window(python, language: "python")
        let items = controller.symbolItems()
        #expect(items.map(\.title) == ["Greeter", "greet", "main"])
        #expect(items.map(\.detail) == ["class   Ln 1", "function in Greeter   Ln 2", "function   Ln 5"])
    }

    @Test("Choosing a symbol puts the caret on its name")
    func choosingASymbol() throws {
        let controller = try window(python, language: "python")
        try #require(controller.symbolItems().count == 3)
        controller.symbolItems()[1].run()
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 1, column: 8))
        controller.symbolItems()[2].run()
        #expect(try controller.editorDocument.info().caret == TextPosition(line: 4, column: 4))
    }

    @Test("A document that defines nothing has no symbols to offer")
    func noSymbols() throws {
        #expect(try window(python, language: nil).symbolItems().isEmpty)
        #expect(try window("x\n", language: "json").symbolItems().isEmpty)
    }

    @Test("Set Language offers going by the file, then every language")
    func languages() throws {
        let controller = try window("x = 1\n", language: nil)
        let items = controller.languageItems()
        #expect(items.first?.title == "Automatic")
        let titles = items.dropFirst().map(\.title)
        #expect(titles.contains("Python"))
        #expect(titles.contains("Markdown"))
        #expect(!titles.contains("markdown_inline"), "a pack that is only ever inside another is not offered")
        #expect(titles == titles.sorted { $0.localizedCaseInsensitiveCompare($1) == .orderedAscending }, "by name")
    }

    @Test("Choosing a language puts the document in it, and Automatic takes it back out")
    func choosingALanguage() throws {
        let controller = try window("x = 1\n", language: nil)
        let python = try #require(controller.languageItems().first { $0.title == "Python" })
        python.run()
        #expect(try controller.editorDocument.info().language == "python")
        #expect(controller.window?.title == "untitled")
        #expect(controller.statusText.hasSuffix("Python"), "the status line follows")
        try #require(controller.languageItems().first).run()
        #expect(try controller.editorDocument.info().language == nil)
        #expect(!controller.statusText.contains("Python"))
    }

    @Test("The language a document is in is marked in the list")
    func currentLanguageIsMarked() throws {
        let controller = try window("x = 1\n", language: "python")
        let items = controller.languageItems()
        #expect(items.first { $0.title == "Python" }?.detail == "current")
        #expect(items.first { $0.title == "Rust" }?.detail == "")
        #expect(items.first?.detail == "by the file's name and first lines")
    }

    // MARK: A palette with nothing to offer

    @Test("A list with nothing in it says so, and Return does nothing")
    func emptyList() {
        let model = PaletteModel(items: [], emptyMessage: "No symbols in this file")
        #expect(model.results.map(\.item.title) == ["No symbols in this file"])
        #expect(!model.activate())
        model.query = "abc"
        #expect(model.results.map(\.item.title) == ["No symbols in this file"])
        #expect(!model.activate())
    }

    @Test("A list with something in it is not given the message when nothing matches")
    func nothingMatching() {
        let model = PaletteModel(items: [PaletteItem(title: "main", detail: "") {}], emptyMessage: "No symbols in this file")
        #expect(model.results.map(\.item.title) == ["main"])
        model.query = "zzz"
        #expect(model.results.isEmpty)
    }
}
