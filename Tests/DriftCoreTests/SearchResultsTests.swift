import Testing
@testable import DriftCore

/// What a search has found, as a list shows it: a row for each file
/// with matches and, under it, a row for each match; which row is
/// selected; and one line saying how it went.
@Suite("SearchResults")
struct SearchResultsTests {
    private func hit(_ line: UInt64, _ text: String = "a needle") -> SearchHit {
        SearchHit(line: line, column: 2, length: 6, text: text, textColumn: 2, replaced: nil)
    }

    private func progress(
        _ files: [SearchFile], done: Bool = true, truncated: Bool = false, searched: Int = 10, matchedFiles: Int? = nil,
        matches: Int? = nil
    ) -> SearchProgress {
        SearchProgress(
            files: files, done: done, cancelled: false, truncated: truncated, searchedFiles: searched,
            matchedFiles: matchedFiles ?? files.count, matches: matches ?? files.map(\.hits.count).reduce(0, +)
        )
    }

    private let two = [
        SearchFile(path: "a.txt", hits: [
            SearchHit(line: 0, column: 2, length: 6, text: "a needle", textColumn: 2, replaced: nil),
            SearchHit(line: 4, column: 2, length: 6, text: "a needle", textColumn: 2, replaced: nil),
        ]),
        SearchFile(path: "src/b.rs", hits: [
            SearchHit(line: 9, column: 2, length: 6, text: "a needle", textColumn: 2, replaced: nil),
        ]),
    ]

    /// Rows as text: a file's path and count, or a hit's line number.
    private func shown(_ results: SearchResults) -> [String] {
        results.rows.map { row in
            switch row {
            case let .file(path, count, collapsed): "\(collapsed ? ">" : "v") \(path) (\(count))"
            case let .hit(_, hit): "    \(hit.line + 1)"
            }
        }
    }

    @Test("Each file with matches is a row, with a row under it for each match")
    func rows() {
        var results = SearchResults()
        results.add(progress(two))
        #expect(shown(results) == ["v a.txt (2)", "    1", "    5", "v src/b.rs (1)", "    10"])
        #expect(results.selection == nil)
    }

    @Test("What comes in later is added after what is there")
    func streaming() {
        var results = SearchResults()
        results.add(progress([two[0]], done: false, matchedFiles: 1, matches: 2))
        #expect(results.received == 1)
        #expect(shown(results) == ["v a.txt (2)", "    1", "    5"])
        results.add(progress([two[1]], matchedFiles: 2, matches: 3))
        #expect(results.received == 2)
        #expect(shown(results).count == 5)
        #expect(results.isDone)
    }

    @Test("A file's matches can be put away and brought back")
    func collapsing() {
        var results = SearchResults()
        results.add(progress(two))
        results.toggle(0)
        #expect(shown(results) == ["> a.txt (2)", "v src/b.rs (1)", "    10"])
        results.toggle(0)
        #expect(shown(results).count == 5)
        // A match's row is not something to put away.
        results.toggle(1)
        #expect(shown(results).count == 5)
    }

    @Test("The selection moves over the rows and says which match it is on")
    func selecting() {
        var results = SearchResults()
        results.add(progress(two))
        results.moveSelection(by: 1)
        #expect(results.selection == 1, "from nothing, the first match")
        #expect(results.selectedHit?.path == "a.txt")
        #expect(results.selectedHit?.hit.line == 0)
        results.moveSelection(by: 1)
        results.moveSelection(by: 1)
        #expect(results.selection == 3, "a file's row can be stood on")
        #expect(results.selectedHit == nil)
        results.moveSelection(by: 1)
        #expect(results.selectedHit?.path == "src/b.rs")
        results.moveSelection(by: 5)
        #expect(results.selection == 4, "and stops at the end")
        results.moveSelection(by: -10)
        #expect(results.selection == 0)
    }

    @Test("The selection stays on its match when rows above it are put away")
    func selectionFollows() {
        var results = SearchResults()
        results.add(progress(two))
        results.select(4)
        results.toggle(0)
        #expect(results.selectedHit?.path == "src/b.rs")
        #expect(results.selection == 2)
        // A match that is put away leaves the selection on its file.
        results.toggle(1)
        #expect(results.selection == 1)
        #expect(results.selectedHit == nil)
    }

    @Test("A new search starts from nothing")
    func resetting() {
        var results = SearchResults()
        results.add(progress(two))
        results.select(1)
        results.reset()
        #expect(results.rows.isEmpty)
        #expect(results.selection == nil)
        #expect(results.received == 0)
        #expect(!results.isDone)
    }

    @Test("One line says how the search went")
    func summary() {
        var results = SearchResults()
        #expect(results.summary == "")
        results.add(progress([two[0]], done: false, matchedFiles: 1, matches: 2))
        #expect(results.summary == "2 results in 1 file, still looking")
        results.add(progress([two[1]], matchedFiles: 2, matches: 3))
        #expect(results.summary == "3 results in 2 files")
        var none = SearchResults()
        none.add(progress([]))
        #expect(none.summary == "No results")
        var one = SearchResults()
        one.add(progress([two[1]]))
        #expect(one.summary == "1 result in 1 file")
        var many = SearchResults()
        many.add(progress(two, truncated: true))
        #expect(many.summary == "The first 3 results, in 2 files; there are more")
    }

    @Test("The files that have matches are listed, for a replace that is kept to them")
    func paths() {
        var results = SearchResults()
        results.add(progress(two))
        #expect(results.paths == ["a.txt", "src/b.rs"])
    }
}
