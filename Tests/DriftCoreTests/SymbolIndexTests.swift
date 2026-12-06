import Foundation
import Testing
@testable import DriftCore

/// What a folder's files define, asked for by name: where a name is
/// defined, the names that fit what was typed, the name under the
/// caret, how one reads in a list, and which definition to go to.
///
/// These need the packs' grammars built: `make grammars`.
@Suite("Symbol index")
struct SymbolIndexTests {
    private let app = "class App:\n    def run(self):\n        helper()\n\n\ndef helper():\n    pass\n"

    private func sample() throws -> ScratchFolder {
        try ScratchFolder([
            "src/app.py": app,
            "src/util.rs": "pub fn helper() {}\n\npub struct Config;\n",
            "web/main.ts": "function helper(): void {}\n\nclass Widget {}\n",
            "notes.txt": "helper is mentioned here\n",
        ])
    }

    /// The folder, open in a session that knows the packs, with what
    /// its files define gathered.
    private func open(_ folder: ScratchFolder) throws -> Workspace {
        let workspace = try Workspace.open(path: folder.path, in: Packs.session())
        try workspace.finishIndexing()
        try workspace.finishIndexingSymbols()
        return workspace
    }

    private func symbol(_ name: String, _ kind: String, _ path: String, _ line: UInt64, _ column: UInt64) -> FolderSymbol {
        FolderSymbol(name: name, kind: kind, path: path, line: line, column: column)
    }

    // MARK: Asking the folder

    @Test("A folder says how many of its files define something, and how much")
    func status() throws {
        let folder = try sample()
        let status = try open(folder).symbolStatus()
        #expect(status == Workspace.SymbolStatus(indexing: false, files: 3, symbols: 7))
    }

    @Test("A name's definitions are every place it is defined, each with what it is and where")
    func definitions() throws {
        let folder = try sample()
        let found = try open(folder).definitions(of: "helper")
        #expect(found.indexing == false)
        #expect(found.definitions == [
            symbol("helper", "function", "src/app.py", 5, 4),
            symbol("helper", "function", "src/util.rs", 0, 7),
            symbol("helper", "function", "web/main.ts", 0, 9),
        ])
        #expect(found.definitions.first?.position == TextPosition(line: 5, column: 4))
    }

    @Test("Asked from a file, what that file defines comes first")
    func near() throws {
        let folder = try sample()
        let found = try open(folder).definitions(of: "helper", near: "web/main.ts")
        #expect(found.definitions.map(\.path) == ["web/main.ts", "src/app.py", "src/util.rs"])
    }

    @Test("A name nothing defines has no definitions")
    func noDefinition() throws {
        let folder = try sample()
        let workspace = try open(folder)
        #expect(try workspace.definitions(of: "mentioned").definitions.isEmpty)
        #expect(try workspace.definitions(of: "Helper").definitions.isEmpty, "a name is its capitals too")
    }

    @Test("Names are found by typing some of their letters, with which letters matched")
    func finding() throws {
        let folder = try sample()
        let found = try open(folder).symbols(matching: "wid")
        #expect(found.total == 1)
        #expect(found.symbols == [
            FolderSymbol(name: "Widget", kind: "class", path: "web/main.ts", line: 2, column: 6, positions: [0, 1, 2]),
        ])
    }

    @Test("Nothing typed lists every name, and no more than was asked for")
    func everything() throws {
        let folder = try sample()
        let workspace = try open(folder)
        let all = try workspace.symbols(matching: "")
        #expect(all.symbols.map(\.name) == ["App", "Config", "helper", "helper", "helper", "run", "Widget"])
        #expect(all.total == 7)
        let some = try workspace.symbols(matching: "", limit: 2)
        #expect(some.symbols.map(\.name) == ["App", "Config"])
        #expect(some.total == 7)
    }

    // MARK: The name under the caret

    @Test("The name under the caret is the word it is in or beside, or what is selected")
    func word() throws {
        let document = try EditorDocument.untitled(in: EngineSession(), text: app)
        try document.setCursor(TextPosition(line: 2, column: 10))
        #expect(try document.wordAtCaret() == "helper")
        try document.setCursor(TextPosition(line: 2, column: 14))
        #expect(try document.wordAtCaret() == "helper", "just after it")
        try document.setCursor(TextPosition(line: 3, column: 0))
        #expect(try document.wordAtCaret() == nil, "on an empty line")
        try document.setCursor(TextPosition(line: 0, column: 2))
        try document.setCursor(TextPosition(line: 0, column: 8), extend: true)
        #expect(try document.wordAtCaret() == "ass Ap", "what is selected, whatever it is")
    }

    @Test("The name a pointer is over is the word its character is in, with where it starts and ends, and the caret stays")
    func wordAtPlace() throws {
        let document = try EditorDocument.untitled(in: EngineSession(), text: app)
        try document.setCursor(TextPosition(line: 0, column: 0))
        #expect(
            try document.word(at: TextPosition(line: 2, column: 10))
                == WordAt(word: "helper", start: TextPosition(line: 2, column: 8), end: TextPosition(line: 2, column: 14))
        )
        #expect(try document.word(at: TextPosition(line: 2, column: 14)) == nil, "just past it")
        #expect(try document.word(at: TextPosition(line: 3, column: 0)) == nil, "on an empty line")
        #expect(try document.refresh().caret == TextPosition(line: 0, column: 0))
    }

    // MARK: How one reads in a list

    @Test("A row says what a thing is and where: its file and its line counted from 1")
    func rows() {
        #expect(SymbolRows.detail(symbol("helper", "function", "src/app.py", 5, 4)) == "function   src/app.py:6")
        #expect(SymbolRows.detail(symbol("Config", "struct", "util.rs", 0, 11)) == "struct   util.rs:1")
    }

    // MARK: Which definition to go to

    private var three: [FolderSymbol] {
        [
            symbol("helper", "function", "src/app.py", 5, 4),
            symbol("helper", "function", "src/util.rs", 0, 7),
            symbol("helper", "function", "web/main.ts", 0, 9),
        ]
    }

    @Test("With no definition there is nowhere to go")
    func choiceOfNone() {
        #expect(DefinitionChoice.among([], from: "src/app.py", at: TextPosition(line: 2, column: 10)) == .none)
    }

    @Test("The only definition is where to go")
    func choiceOfOne() {
        let only = symbol("Widget", "class", "web/main.ts", 2, 6)
        #expect(DefinitionChoice.among([only], from: "src/app.py", at: TextPosition(line: 2, column: 10)) == .go(only))
        #expect(DefinitionChoice.among([only], from: nil, at: nil) == .go(only), "asked from a document with no file")
    }

    @Test("Of several, the one in the file it was asked from is where to go")
    func choiceOfTheLocalOne() {
        let choice = DefinitionChoice.among(three, from: "src/app.py", at: TextPosition(line: 2, column: 10))
        #expect(choice == .go(three[0]))
    }

    @Test("Several, and none of them in the file it was asked from, are a choice")
    func choiceOfSeveral() {
        let choice = DefinitionChoice.among(three, from: "docs/guide.md", at: TextPosition(line: 0, column: 0))
        #expect(choice == .choose(three))
    }

    @Test("Several in the file it was asked from are a choice of all of them")
    func choiceOfSeveralLocal() {
        let twice = [
            symbol("run", "function", "src/app.py", 1, 8),
            symbol("run", "function", "src/app.py", 9, 8),
            symbol("run", "function", "src/other.py", 3, 4),
        ]
        let choice = DefinitionChoice.among(twice, from: "src/app.py", at: TextPosition(line: 20, column: 0))
        #expect(choice == .choose(twice))
    }

    @Test("Asked from a definition itself, it is the others that are offered")
    func choiceFromADefinition() {
        // The caret is in the name on line 5 of app.py: columns 4 to 10.
        for column: UInt64 in [4, 7, 10] {
            let choice = DefinitionChoice.among(three, from: "src/app.py", at: TextPosition(line: 5, column: column))
            #expect(choice == .choose([three[1], three[2]]), "at column \(column)")
        }
        let two = [three[0], three[1]]
        #expect(DefinitionChoice.among(two, from: "src/app.py", at: TextPosition(line: 5, column: 4)) == .go(three[1]))
        // Beside the name is not in it.
        #expect(DefinitionChoice.among(three, from: "src/app.py", at: TextPosition(line: 5, column: 11)) == .go(three[0]))
        #expect(DefinitionChoice.among(three, from: "src/app.py", at: TextPosition(line: 5, column: 3)) == .go(three[0]))
    }

    @Test("Asked from the only definition, this is it")
    func choiceFromTheOnlyDefinition() {
        let only = symbol("Widget", "class", "web/main.ts", 2, 6)
        #expect(DefinitionChoice.among([only], from: "web/main.ts", at: TextPosition(line: 2, column: 8)) == .here)
    }

    @Test("A name's width is counted as the editor counts it")
    func choiceWithAWideName() {
        // Four letters outside the basic plane: eight UTF-16 units.
        let wide = symbol("\u{1d4d0}\u{1d4d1}\u{1d4d2}\u{1d4d3}", "function", "a.py", 0, 4)
        let other = symbol(wide.name, "function", "b.py", 0, 4)
        #expect(DefinitionChoice.among([wide, other], from: "a.py", at: TextPosition(line: 0, column: 12)) == .go(other))
        #expect(DefinitionChoice.among([wide, other], from: "a.py", at: TextPosition(line: 0, column: 13)) == .go(wide))
    }
}
