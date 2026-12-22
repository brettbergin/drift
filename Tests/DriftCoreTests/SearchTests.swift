import CDrift
import Foundation
import Testing
@testable import DriftCore

/// Search, as the shell asks for it: across a folder, in one document,
/// and picked out in every document's text.
@Suite("Search")
struct SearchTests {
    private func sample() throws -> ScratchFolder {
        try ScratchFolder([
            "a.txt": "first needle\nnothing\nNeedle and needle\n",
            "src/b.rs": "fn needle() {}\n",
            "c.txt": "none\n",
        ])
    }

    private func open(_ folder: ScratchFolder) throws -> Workspace {
        let workspace = try Workspace.open(path: folder.path, in: EngineSession())
        try workspace.finishIndexing()
        return workspace
    }

    // MARK: Across a folder

    @Test func workspaceIntegritySearchRetainsFolder() throws {
        let folder = try sample()
        let query = SearchQuery(pattern: "needle", caseSensitive: true)
        let search = try open(folder).search(query)
        try search.wait()
        #expect(try search.poll().matches == 3)
    }

    @Test func workspaceIntegrityGroupRetainsFolders() throws {
        let a = try sample()
        let b = try sample()
        let session = try EngineSession()
        func indexed(_ folder: ScratchFolder) throws -> Workspace {
            let owner = try Workspace.open(path: folder.path, in: session)
            try owner.finishIndexing()
            return owner
        }
        let query = SearchQuery(pattern: "needle", caseSensitive: true)
        let group = try Workspace.search(query, across: [indexed(a), indexed(b)])
        try group.wait()
        #expect(try group.poll(after: [0, 0]).map(\.matches) == [3, 3])
    }

    @Test("A folder is searched, and what is found comes back by file and line")
    func across() throws {
        let folder = try sample()
        let workspace = try open(folder)
        let search = try workspace.search(SearchQuery(pattern: "needle", caseSensitive: true))
        try search.wait()
        let found = try search.poll()
        #expect(found.done)
        #expect(found.matches == 3)
        #expect(found.matchedFiles == 2)
        #expect(found.files.map(\.path) == ["a.txt", "src/b.rs"])
        #expect(found.files[0].hits == [
            SearchHit(line: 0, column: 6, length: 6, text: "first needle", textColumn: 6, replaced: nil),
            SearchHit(line: 2, column: 11, length: 6, text: "Needle and needle", textColumn: 11, replaced: nil),
        ])
        // Asked again from where it had got to, there is nothing new.
        #expect(try search.poll(after: 2).files.isEmpty)
        #expect(try search.poll(after: 1).files.map(\.path) == ["src/b.rs"])
    }

    @Test("A match across lines is listed on the line it starts on, and says where it ends")
    func acrossLines() throws {
        let folder = try ScratchFolder(["a.txt": "start one\ntwo end\n"])
        let workspace = try open(folder)
        let search = try workspace.search(SearchQuery(pattern: #"one\ntwo"#, regex: true))
        try search.wait()
        let hit = try #require(try search.poll().files.first?.hits.first)
        #expect(hit.line == 0)
        #expect(hit.column == 6)
        #expect(hit.length == 3, "as much of it as is on that line")
        #expect(hit.end == TextPosition(line: 1, column: 3))
        let one = SearchHit(line: 2, column: 4, length: 5, text: "x", textColumn: 0, replaced: nil)
        #expect(one.end == TextPosition(line: 2, column: 9), "a match on one line ends where its length says")
    }

    @Test("A search takes its options, its globs, and what each match would become")
    func options() throws {
        let folder = try sample()
        let workspace = try open(folder)
        func run(_ query: SearchQuery) throws -> SearchProgress {
            let search = try workspace.search(query)
            try search.wait()
            return try search.poll()
        }
        #expect(try run(SearchQuery(pattern: "NEEDLE")).matches == 4)
        #expect(try run(SearchQuery(pattern: #"^fn \w+"#, regex: true)).matches == 1)
        #expect(try run(SearchQuery(pattern: "needle", wholeWord: true, include: ["*.rs"])).files.map(\.path) == ["src/b.rs"])
        #expect(try run(SearchQuery(pattern: "needle", exclude: ["src/**"])).files.map(\.path) == ["a.txt"])
        let replacing = try run(SearchQuery(pattern: "needle", caseSensitive: true, replacement: "pin"))
        #expect(replacing.files[0].hits[0].replaced == "pin")
    }

    @Test("A pattern that cannot be read says why")
    func badPattern() throws {
        let folder = try sample()
        let workspace = try open(folder)
        #expect(throws: EngineError.self) { try workspace.search(SearchQuery(pattern: "(", regex: true)) }
        #expect(throws: EngineError.self) { try workspace.search(SearchQuery(pattern: "")) }
    }

    @Test("A search that is called off is gone, and so is the one before a new one")
    func cancelling() throws {
        let folder = try sample()
        let workspace = try open(folder)
        let first = try workspace.search(SearchQuery(pattern: "needle"))
        let second = try workspace.search(SearchQuery(pattern: "first"))
        #expect(throws: EngineError.self) { try first.poll() }
        try second.cancel()
        #expect(throws: EngineError.self) { try second.poll() }
        // Calling off what is already gone is not an error.
        try second.cancel()
    }

    @Test("Replacing writes the files and says what it did")
    func replacing() throws {
        let folder = try sample()
        let workspace = try open(folder)
        let done = try workspace.replace(SearchQuery(pattern: "needle", caseSensitive: true, replacement: "pin"))
        #expect(done.files == ["a.txt", "src/b.rs"])
        #expect(done.replacements == 3)
        #expect(done.skipped.isEmpty && done.failed.isEmpty)
        #expect(try String(contentsOfFile: folder.path + "/a.txt", encoding: .utf8) == "first pin\nnothing\nNeedle and pin\n")
        // Kept to the files named.
        let some = try workspace.replace(SearchQuery(pattern: "pin", replacement: "peg"), files: ["src/b.rs"])
        #expect(some.files == ["src/b.rs"])
        #expect(try String(contentsOfFile: folder.path + "/a.txt", encoding: .utf8).contains("pin"))
    }

    @Test("A replace leaves out the files and the matches it is told to")
    func replacingButFor() throws {
        let folder = try sample()
        let workspace = try open(folder)
        let done = try workspace.replace(
            SearchQuery(pattern: "needle", replacement: "pin"),
            leaving: [
                SearchLeftOut(path: "src/b.rs"),
                SearchLeftOut(path: "a.txt", hits: [SearchLeftOut.Hit(line: 2, column: 0)]),
            ]
        )
        #expect(done.files == ["a.txt"])
        #expect(done.replacements == 2)
        #expect(done.skipped.isEmpty)
        #expect(try String(contentsOfFile: folder.path + "/a.txt", encoding: .utf8) == "first pin\nnothing\nNeedle and pin\n")
        #expect(try String(contentsOfFile: folder.path + "/src/b.rs", encoding: .utf8) == "fn needle() {}\n")
    }

    @Test("A replace can be put back, once, and a file changed since is left alone and named")
    func undoing() throws {
        let folder = try sample()
        let workspace = try open(folder)
        let done = try workspace.replace(SearchQuery(pattern: "needle", caseSensitive: true, replacement: "pin"))
        let undo = try #require(done.undo)
        try "changed since\n".write(toFile: folder.path + "/src/b.rs", atomically: true, encoding: .utf8)
        let back = try workspace.undoReplace(undo)
        #expect(back.files == ["a.txt"])
        #expect(back.changed == ["src/b.rs"])
        #expect(back.skipped.isEmpty && back.failed.isEmpty)
        #expect(try String(contentsOfFile: folder.path + "/a.txt", encoding: .utf8) == "first needle\nnothing\nNeedle and needle\n")
        #expect(try String(contentsOfFile: folder.path + "/src/b.rs", encoding: .utf8) == "changed since\n")
        #expect(throws: EngineError.self) { try workspace.undoReplace(undo) }
        // A replace that wrote nothing has nothing to put back.
        #expect(try workspace.replace(SearchQuery(pattern: "nowhere", replacement: "x")).undo == nil)
    }

    @Test("A search says which of its files have changed since it searched them")
    func stale() throws {
        let folder = try sample()
        let workspace = try open(folder)
        let search = try workspace.search(SearchQuery(pattern: "needle"))
        try search.wait()
        #expect(try search.stale().isEmpty)
        try "no more\n".write(toFile: folder.path + "/src/b.rs", atomically: true, encoding: .utf8)
        #expect(try search.stale() == ["src/b.rs"])
    }

    @Test("A file open with unsaved changes is left alone, and one open and unchanged is read again")
    func replacingAroundOpenDocuments() throws {
        let folder = try sample()
        let session = try EngineSession()
        let workspace = try Workspace.open(path: folder.path, in: session)
        try workspace.finishIndexing()
        let clean = try EditorDocument.open(path: folder.path + "/src/b.rs", in: session)
        let dirty = try EditorDocument.open(path: folder.path + "/a.txt", in: session)
        try dirty.insert("typed ")
        let done = try workspace.replace(SearchQuery(pattern: "needle", caseSensitive: true, replacement: "pin"))
        #expect(done.files == ["src/b.rs"])
        #expect(done.skipped == ["a.txt"])
        #expect(done.reloaded == [clean.id])
        #expect(try clean.text(in: TextRange(start: 0, end: 100)) == "fn pin() {}\n")
    }

    // MARK: Globs, as they are typed

    @Test("Globs are typed with commas between them, and a ! in front of one leaves its files out")
    func globs() {
        #expect(SearchQuery.globs("*.rs, src/**") == SearchQuery.Globs(include: ["*.rs", "src/**"], exclude: []))
        #expect(SearchQuery.globs("!tests/**, *.py ,, !*.min.js") == SearchQuery.Globs(include: ["*.py"], exclude: ["tests/**", "*.min.js"]))
        #expect(SearchQuery.globs("   ") == SearchQuery.Globs(include: [], exclude: []))
    }

    // MARK: Picked out on screen

    /// The marks on line `line` of `document`: where each starts and
    /// ends, and its kind.
    private func marks(_ document: EditorDocument, line: UInt64 = 0, scope: UInt64 = 0) -> [[Int]] {
        document.session.withViewport(view: document.view, scope: scope, firstLine: line, count: 1) { viewport -> [[Int]] in
            guard viewport.line_count > 0 else { return [] }
            let marks = UnsafeBufferPointer(start: viewport.lines[0].marks, count: Int(viewport.lines[0].mark_count))
            return marks.map { [Int($0.start), Int($0.end), Int($0.kind)] }
        } ?? []
    }

    @Test("What one scope looks for is drawn only for that scope; the pins are drawn for every one")
    func scopes() throws {
        let session = try EngineSession()
        let document = try EditorDocument.untitled(in: session, text: "alpha beta gamma\n")
        try session.setHighlight(SearchQuery(pattern: "alpha"), slot: 0, scope: 3)
        try session.setHighlight(SearchQuery(pattern: "beta"), slot: 0, scope: 4)
        try session.setHighlight(SearchQuery(pattern: "gamma"), slot: 1)
        #expect(marks(document, scope: 3) == [[0, 5, 1], [11, 16, 2]])
        #expect(marks(document, scope: 4) == [[6, 10, 1], [11, 16, 2]])
        #expect(marks(document) == [[11, 16, 2]])
        #expect(try session.highlights(scope: 4) == [0: SearchQuery(pattern: "beta"), 1: SearchQuery(pattern: "gamma")])
        try session.clearHighlight(slot: 0, scope: 3)
        #expect(marks(document, scope: 3) == [[11, 16, 2]])
        #expect(marks(document, scope: 4) == [[6, 10, 1], [11, 16, 2]], "the other scope's is left alone")
        #expect(throws: EngineError.self) { try session.setHighlight(SearchQuery(pattern: "x"), slot: 2, scope: 4) }
    }

    @Test("What is highlighted is marked in every document, each slot in a kind of its own")
    func highlights() throws {
        let session = try EngineSession()
        let one = try EditorDocument.untitled(in: session, text: "alpha beta alpha\n")
        let two = try EditorDocument.untitled(in: session, text: "beta alpha\n")
        try session.setHighlight(SearchQuery(pattern: "alpha"), slot: 0)
        try session.setHighlight(SearchQuery(pattern: "BETA"), slot: 3)
        #expect(marks(one) == [[0, 5, 1], [6, 10, 4], [11, 16, 1]])
        #expect(marks(two) == [[0, 4, 4], [5, 10, 1]])
        #expect(try session.highlights() == [0: SearchQuery(pattern: "alpha"), 3: SearchQuery(pattern: "BETA")])
        try session.clearHighlight(slot: 0)
        #expect(marks(one) == [[6, 10, 4]])
        #expect(throws: EngineError.self) { try session.setHighlight(SearchQuery(pattern: "x"), slot: 99) }
    }

    // MARK: In one document

    @Test("Find selects the next match, goes round, and says where it is among them")
    func find() throws {
        let document = try EditorDocument.untitled(in: EngineSession(), text: "one two one\nthree one\n")
        let query = SearchQuery(pattern: "one")
        let first = try document.find(query)
        #expect(first.found && !first.wrapped)
        #expect(first.count == 3 && first.index == 1)
        #expect(first.selection == TextRange(start: 0, end: 3))
        #expect(try document.find(query).selection == TextRange(start: 8, end: 11))
        #expect(try document.find(query).index == 3)
        let round = try document.find(query)
        #expect(round.wrapped && round.index == 1)
        #expect(try document.find(query, backward: true).selection == TextRange(start: 18, end: 21))
        let none = try document.find(SearchQuery(pattern: "zebra"))
        #expect(!none.found && none.count == 0)
    }

    @Test("While a pattern is being typed its match stays where it started")
    func incremental() throws {
        let document = try EditorDocument.untitled(in: EngineSession(), text: "two one two one\n")
        #expect(try document.find(SearchQuery(pattern: "on"), incremental: true).selection == TextRange(start: 4, end: 6))
        #expect(try document.find(SearchQuery(pattern: "one"), incremental: true).selection == TextRange(start: 4, end: 7))
    }

    @Test("Replace changes the selected match and moves on; Replace All is one step to undo")
    func replaceInDocument() throws {
        let document = try EditorDocument.untitled(in: EngineSession(), text: "one two one\n")
        let query = SearchQuery(pattern: "one")
        try document.find(query)
        let once = try document.replace(query, with: "1")
        #expect(once.replaced == 1)
        #expect(once.selection == TextRange(start: 6, end: 9))
        #expect(try document.text(in: TextRange(start: 0, end: 100)) == "1 two one\n")
        let all = try document.replace(SearchQuery(pattern: #"(\w+) (\w+)"#, regex: true), with: "$2 $1", all: true)
        #expect(all.replaced == 1)
        #expect(try document.text(in: TextRange(start: 0, end: 100)) == "two 1 one\n")
        try document.undo()
        #expect(try document.text(in: TextRange(start: 0, end: 100)) == "1 two one\n")
    }
}
