import Foundation
import Testing
@testable import DriftCore

/// What a document defines, and how a list of it reads.
///
/// These need the packs' grammars built: `make grammars`.
@Suite("Outline")
struct OutlineTests {
    private func document(_ text: String, language: String?) throws -> EditorDocument {
        let document = try EditorDocument.untitled(in: Packs.session(), text: text)
        try document.setLanguage(language)
        return document
    }

    private let python = "class Greeter:\n    def greet(self):\n        pass\n\ndef main():\n    pass\n"

    @Test("A document's outline is what it defines, with where each thing is and how deep")
    func outline() throws {
        let symbols = try document(python, language: "python").outline()
        #expect(symbols.map { [$0.name, $0.kind] } == [["Greeter", "class"], ["greet", "function"], ["main", "function"]])
        #expect(symbols.map(\.depth) == [0, 1, 0])
        #expect(symbols.map(\.position) == [
            TextPosition(line: 0, column: 6), TextPosition(line: 1, column: 8), TextPosition(line: 4, column: 4),
        ])
    }

    @Test("Each thing says where all of it starts and ends: from its first word to its last")
    func extent() throws {
        let symbols = try document(python, language: "python").outline()
        #expect(symbols.map(\.start) == [
            TextPosition(line: 0, column: 0), TextPosition(line: 1, column: 4), TextPosition(line: 4, column: 0),
        ])
        #expect(symbols.map(\.end) == [
            TextPosition(line: 2, column: 12), TextPosition(line: 2, column: 12), TextPosition(line: 5, column: 8),
        ])
    }

    @Test("The outline says whether a parse is still owed: a large file is parsed apart after an edit")
    func pending() throws {
        let small = try document(python, language: "python").outlineSoFar()
        #expect(small.symbols.map(\.name) == ["Greeter", "greet", "main"])
        #expect(!small.pending)

        let large = try document(String(repeating: "def f():\n    pass\n", count: 20000), language: "python")
        try large.finishParsing()
        try large.setCursor(TextPosition(line: 0, column: 0))
        try large.insert("def g(): pass\n")
        #expect(try large.outlineSoFar().pending, "just after the edit")
        try large.finishParsing()
        let done = try large.outlineSoFar()
        #expect(!done.pending)
        #expect(done.symbols.first?.name == "g")
    }

    @Test("Text in no language has no outline")
    func noLanguage() throws {
        #expect(try document(python, language: nil).outline().isEmpty)
    }

    @Test("The outline follows the text")
    func followsEdits() throws {
        let document = try document(python, language: "python")
        try document.setCursor(TextPosition(line: 0, column: 0))
        try document.insert("def first():\n    pass\n\n")
        #expect(try document.outline().map(\.name) == ["first", "Greeter", "greet", "main"])
        #expect(try document.outline().map(\.line) == [0, 3, 4, 7])
    }

    @Test("A row says what a thing is, what it is inside, and its line")
    func rows() {
        let rows = Outline.rows([
            OutlineSymbol(name: "Greeter", kind: "class", depth: 0, line: 2, column: 6),
            OutlineSymbol(name: "greet", kind: "function", depth: 1, line: 3, column: 8),
            OutlineSymbol(name: "inner", kind: "function", depth: 2, line: 4, column: 12),
            OutlineSymbol(name: "farewell", kind: "function", depth: 1, line: 9, column: 8),
            OutlineSymbol(name: "main", kind: "function", depth: 0, line: 12, column: 4),
        ])
        #expect(rows.map(\.title) == ["Greeter", "greet", "inner", "farewell", "main"])
        #expect(rows.map(\.detail) == [
            "class   Ln 3",
            "function in Greeter   Ln 4",
            "function in greet   Ln 5",
            "function in Greeter   Ln 10",
            "function   Ln 13",
        ])
        #expect(rows.map(\.position) == [
            TextPosition(line: 2, column: 6),
            TextPosition(line: 3, column: 8),
            TextPosition(line: 4, column: 12),
            TextPosition(line: 9, column: 8),
            TextPosition(line: 12, column: 4),
        ])
    }

    @Test("A thing deeper than anything before it is in nothing")
    func rowsWithoutAContainer() {
        // No list starts this way; a list that does must not trap.
        let rows = Outline.rows([OutlineSymbol(name: "lost", kind: "method", depth: 3, line: 0, column: 0)])
        #expect(rows.map(\.detail) == ["method   Ln 1"])
    }
}
