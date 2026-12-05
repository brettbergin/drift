import Foundation
import Testing
@testable import DriftCore

/// A window of several folders asks across all of them at once
/// (docs/workspaces.md, phase 2): files and symbols ranked together,
/// each saying which folder it is of, and a search of every folder,
/// listed under a row for each folder.
///
/// The symbols need the packs' grammars built: `make grammars`.
@Suite("Across folders")
struct AcrossFoldersTests {
    private func folders(in session: EngineSession) throws -> (ScratchFolder, ScratchFolder, Workspace, Workspace) {
        let api = try ScratchFolder([
            "src/server.rs": "fn serve() {}\nfn needle() {}\n",
            "notes.txt": "needle\n",
        ])
        let lib = try ScratchFolder([
            "server.rs": "fn listen() {}\n",
            "lib.rs": "fn needle() {}\n",
        ])
        let first = try Workspace.open(path: api.path, in: session)
        let second = try Workspace.open(path: lib.path, in: session)
        try first.finishIndexing()
        try second.finishIndexing()
        return (api, lib, first, second)
    }

    // MARK: Files and symbols

    @Test("Files are found across folders, ranked together, each with its folder")
    func files() throws {
        let (api, lib, first, second) = try folders(in: try EngineSession())
        _ = (api, lib)
        let found = try Workspace.find("server", across: [first, second])
        #expect(found.matches.map(\.path) == ["server.rs", "src/server.rs"])
        #expect(found.matches.map(\.workspace) == [second.id, first.id])
        #expect(found.total == 2)
        // One folder alone says nothing of which it is.
        #expect(try first.find("server").matches.map(\.workspace) == [nil])
    }

    @Test("Symbols are found across folders, ranked together, each with its folder")
    func symbols() throws {
        let (api, lib, first, second) = try folders(in: try Packs.session())
        _ = (api, lib)
        try first.finishIndexingSymbols()
        try second.finishIndexingSymbols()
        let found = try Workspace.symbols(matching: "needle", across: [first, second])
        #expect(found.symbols.map(\.path) == ["src/server.rs", "lib.rs"])
        #expect(found.symbols.map(\.workspace) == [first.id, second.id])
        #expect(try second.symbols(matching: "needle").symbols.map(\.workspace) == [nil])
    }

    // MARK: Find in Files

    @Test("A search across folders says what each folder has, after what was taken in of each")
    func search() throws {
        let (api, lib, first, second) = try folders(in: try EngineSession())
        _ = (api, lib)
        let search = try Workspace.search(SearchQuery(pattern: "needle"), across: [first, second])
        #expect(search.folders == [first.id, second.id])
        try search.wait()
        let parts = try search.poll(after: [0, 0])
        #expect(parts.map { $0.files.map(\.path) } == [["notes.txt", "src/server.rs"], ["lib.rs"]])
        #expect(parts.allSatisfy { $0.done })
        let later = try search.poll(after: [2, 0])
        #expect(later.map { $0.files.map(\.path) } == [[], ["lib.rs"]])
        try "changed\n".write(toFile: lib.path + "/lib.rs", atomically: true, encoding: .utf8)
        #expect(try search.staleness().map(\.files) == [[], ["lib.rs"]])
        try search.cancel()
        try search.cancel()
    }

    private func hit(_ line: UInt64) -> SearchHit {
        SearchHit(line: line, column: 0, length: 6, text: "needle", textColumn: 0, replaced: nil)
    }

    /// What a folder's search says: `files` new since it was asked,
    /// and how many it has found in all, these by default.
    private func progress(
        _ files: [SearchFile], done: Bool = true, matchedFiles: Int? = nil, matches: Int? = nil
    ) -> SearchProgress {
        SearchProgress(
            files: files, done: done, cancelled: false, truncated: false, searchedFiles: 5,
            matchedFiles: matchedFiles ?? files.count, matches: matches ?? files.map(\.hits.count).reduce(0, +)
        )
    }

    private func shown(_ results: SearchResults) -> [String] {
        results.rows.map { row in
            switch row {
            case let .folder(_, name, count): "\(name) (\(count))"
            case let .file(path, count, _): "  \(results.shownPath(path)) (\(count))"
            case let .hit(_, hit): "    \(hit.line + 1)"
            }
        }
    }

    @Test("Results of several folders come under a row for each folder, in the folders' order")
    func grouped() throws {
        var results = SearchResults(folders: ["api", "lib"])
        results.add(progress([SearchFile(path: "lib.rs", hits: [hit(0), hit(3)])], done: false), folder: 1)
        #expect(!results.isDone, "the first folder has not said anything yet")
        results.add(progress([SearchFile(path: "notes.txt", hits: [hit(0)])]), folder: 0)
        #expect(!results.isDone)
        // Nothing new from the second, which has found all it will.
        results.add(progress([], matchedFiles: 1, matches: 2), folder: 1)
        #expect(results.isDone)
        #expect(shown(results) == ["api (1)", "  notes.txt (1)", "    1", "lib (2)", "  lib.rs (2)", "    1", "    4"])
        #expect(results.matchCount == 3)
        #expect(results.matchedFileCount == 2)
        #expect(results.received(folder: 0) == 1)
        #expect(results.received(folder: 1) == 1)
        #expect(results.summary == "3 results in 2 files")

        // The first match is what moving down from nothing lands on.
        results.moveSelection(by: 1)
        #expect(results.selectedHit?.hit == hit(0))
        let selected = try #require(results.selectedHit)
        #expect(results.folder(of: selected.path) == 0)
        // A folder's row does not put its files away.
        results.toggle(0)
        #expect(shown(results).count == 7)
    }

    @Test("What a replace across folders leaves is said for each folder, by paths from it")
    func leaving() {
        var results = SearchResults(folders: ["api", "lib"])
        results.add(progress([SearchFile(path: "notes.txt", hits: [hit(0)])]), folder: 0)
        results.add(progress([SearchFile(path: "lib.rs", hits: [hit(0), hit(3)])]), folder: 1)
        // The second match of lib.rs.
        results.toggleLeftOut(6)
        #expect(results.leaving(folder: 0).isEmpty)
        #expect(results.leaving(folder: 1) == [SearchLeftOut(path: "lib.rs", hits: [.init(line: 3, column: 0)])])
        #expect(results.replaceCount == 2)
    }

    @Test("Results of one folder have no folder row, as ever")
    func oneFolder() {
        var results = SearchResults()
        results.add(progress([SearchFile(path: "notes.txt", hits: [hit(0)])]))
        #expect(shown(results) == ["  notes.txt (1)", "    1"])
        #expect(results.folder(of: "notes.txt") == nil)
        #expect(results.leaving(folder: 0).isEmpty)
    }
}
