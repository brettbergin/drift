import Foundation
import Testing
@testable import DriftCore

/// What a search panel shows that is not the list itself: a match's
/// line cut to fit a row, the pins, and the words around a replace
/// across files.
@Suite("Search display")
struct SearchDisplayTests {
    private func hit(_ text: String, at column: Int, length: Int, replaced: String? = nil) -> SearchHit {
        SearchHit(line: 0, column: UInt64(column), length: length, text: text, textColumn: column, replaced: replaced)
    }

    // MARK: A match's line, as a row shows it

    @Test("A match's line is shown without its indent, and says where the match is in what is shown")
    func excerpt() {
        let shown = hit("        let needle = 1", at: 12, length: 6).excerpt()
        #expect(shown.text == "let needle = 1")
        #expect(shown.match == 4..<10)
        // Nothing to take off: as it is.
        let plain = hit("needle", at: 0, length: 6).excerpt()
        #expect(plain.text == "needle")
        #expect(plain.match == 0..<6)
    }

    @Test("A match far along its line is shown from a little before it")
    func excerptFarAlong() {
        let line = String(repeating: "x", count: 40) + " needle after"
        let shown = hit(line, at: 41, length: 6).excerpt(lead: 10)
        #expect(shown.text == "..." + String(repeating: "x", count: 9) + " needle after")
        #expect(shown.match == 13..<19)
        // Near enough the start, nothing is cut.
        let near = hit("0123456789 needle", at: 11, length: 6).excerpt(lead: 12)
        #expect(near.text == "0123456789 needle")
        #expect(near.match == 11..<17)
    }

    @Test("Tabs and the line's end do not get into a row")
    func excerptWhitespace() {
        let shown = hit("\tif a {\tneedle\t}\r\n", at: 8, length: 6).excerpt()
        #expect(shown.text == "if a { needle }")
        #expect(shown.match == 7..<13)
    }

    @Test("Letters outside the basic plane are counted as the engine counts them, and never cut in two")
    func excerptAstral() throws {
        // Each face is two UTF-16 units.
        let line = "\u{1F600}\u{1F600}\u{1F600}\u{1F600}\u{1F600}\u{1F600} needle"
        let shown = hit(line, at: 13, length: 6).excerpt(lead: 4)
        // Four units back from the match is the middle of a face; the
        // cut moves to the start of that face.
        #expect(shown.text == "...\u{1F600}\u{1F600} needle")
        #expect(shown.match == 8..<14)
        try #require(shown.text.utf16.count >= 14)
        #expect((shown.text as NSString).substring(with: NSRange(location: 8, length: 6)) == "needle")
    }

    // MARK: Pins

    @Test("A term is pinned in the first free slot, and one that is pinned already stays where it is")
    func pinning() throws {
        let session = try EngineSession()
        #expect(try session.pin(SearchQuery(pattern: "alpha")) == 1)
        #expect(try session.pin(SearchQuery(pattern: "beta", caseSensitive: true)) == 2)
        #expect(try session.pin(SearchQuery(pattern: "alpha")) == 1)
        #expect(try session.pins() == [
            Pin(slot: 1, query: SearchQuery(pattern: "alpha")),
            Pin(slot: 2, query: SearchQuery(pattern: "beta", caseSensitive: true)),
        ])
        try session.unpin(1)
        #expect(try session.pins().map(\.slot) == [2])
        #expect(try session.pin(SearchQuery(pattern: "gamma")) == 1, "a freed slot is the first free one")
    }

    @Test("There are eight pins and no more, and what is being looked for is not one of them")
    func pinLimit() throws {
        let session = try EngineSession()
        try session.setHighlight(SearchQuery(pattern: "looked for"), slot: 0)
        for number in 1...8 {
            #expect(try session.pin(SearchQuery(pattern: "term\(number)")) == number)
        }
        #expect(try session.pin(SearchQuery(pattern: "one too many")) == nil)
        #expect(try session.pins().count == 8)
        try session.clearPins()
        #expect(try session.pins().isEmpty)
        #expect(try session.highlights()[0] == SearchQuery(pattern: "looked for"), "clearing the pins leaves it alone")
    }

    @Test("Nothing is not something to pin, and a pattern that is not one is refused")
    func pinRefused() throws {
        let session = try EngineSession()
        #expect(try session.pin(SearchQuery(pattern: "")) == nil)
        #expect(throws: EngineError.self) { try session.pin(SearchQuery(pattern: "(", regex: true)) }
        #expect(try session.pins().isEmpty)
    }

    // MARK: Replacing across files

    private func progress(_ files: [SearchFile], truncated: Bool = false) -> SearchProgress {
        SearchProgress(
            files: files, done: true, cancelled: false, truncated: truncated, searchedFiles: 9,
            matchedFiles: files.count, matches: files.map(\.hits.count).reduce(0, +)
        )
    }

    @Test("Before a replace across files, the question says how much would change and into what")
    func question() {
        var results = SearchResults()
        results.add(progress([
            SearchFile(path: "a.txt", hits: [hit("needle", at: 0, length: 6), hit("needle", at: 0, length: 6)]),
            SearchFile(path: "b.txt", hits: [hit("needle", at: 0, length: 6)]),
        ]))
        let asked = results.replaceQuestion(pattern: "needle", replacement: "pin")
        #expect(asked.message == "Replace 3 results in 2 files?")
        #expect(
            asked.detail == "Every \"needle\" becomes \"pin\". The files are written at once; "
                + "Undo Replace in Files puts them back while they are as the replace left them."
        )
        var one = SearchResults()
        one.add(progress([SearchFile(path: "a.txt", hits: [hit("needle", at: 0, length: 6)])]))
        #expect(one.replaceQuestion(pattern: "needle", replacement: "").message == "Replace 1 result in 1 file?")
        #expect(one.replaceQuestion(pattern: "needle", replacement: "").detail.hasPrefix("Every \"needle\" is removed."))
    }

    @Test("What is left out of a replace is not in the question's count, and the question says so")
    func questionLeavingOut() {
        var results = SearchResults()
        results.add(progress([
            SearchFile(path: "a.txt", hits: [hit("needle", at: 0, length: 6), hit("a needle", at: 2, length: 6)]),
            SearchFile(path: "b.txt", hits: [hit("needle", at: 0, length: 6)]),
        ]))
        results.toggleLeftOut(1)
        results.toggleLeftOut(3)
        let asked = results.replaceQuestion(pattern: "needle", replacement: "pin")
        #expect(asked.message == "Replace 1 result in 1 file?")
        #expect(asked.detail.hasPrefix("Every \"needle\" becomes \"pin\", but for the 2 left out."))
        var many = SearchResults()
        many.add(progress([SearchFile(path: "a.txt", hits: [hit("needle", at: 0, length: 6)])], truncated: true))
        many.toggleLeftOut(0)
        #expect(many.replaceQuestion(pattern: "needle", replacement: "pin").detail.hasSuffix("all of them are replaced but those left out."))
    }

    @Test("After an undo of a replace across files, one line says what was put back and the rest names what was left")
    func undone() throws {
        func decoded(_ json: String) throws -> UndoOutcome {
            try JSONDecoder().decode(UndoOutcome.self, from: Data(json.utf8))
        }
        let all = try decoded(#"{"files": ["a.txt", "b.txt"], "skipped": [], "changed": [], "failed": [], "reloaded": []}"#)
        #expect(all.summary == "Put back 2 files")
        #expect(all.problems == nil)
        let some = try decoded(
            #"{"files": ["a.txt"], "skipped": ["b.txt"], "changed": ["c.txt"], "failed": [{"path": "d.txt", "why": "no"}], "reloaded": []}"#
        )
        #expect(some.summary == "Put back 1 file; 3 files were left")
        #expect(some.problems == """
        Changed since the replace, or gone, and left alone:
        c.txt

        Open with unsaved changes, and left alone:
        b.txt

        Could not be written:
        d.txt (no)
        """)
        let none = try decoded(#"{"files": [], "skipped": [], "changed": ["c.txt"], "failed": [], "reloaded": []}"#)
        #expect(none.summary == "Nothing put back; 1 file was left")
        let nothing = try decoded(#"{"files": [], "skipped": [], "changed": [], "failed": [], "reloaded": []}"#)
        #expect(nothing.summary == "Nothing to put back")
    }

    @Test("A search that stopped at its limit says the replace goes further than the list")
    func questionTruncated() {
        var results = SearchResults()
        results.add(progress([SearchFile(path: "a.txt", hits: [hit("needle", at: 0, length: 6)])], truncated: true))
        let asked = results.replaceQuestion(pattern: "needle", replacement: "pin")
        #expect(asked.message == "Replace every result in the folder?")
        #expect(asked.detail.contains("more than the 1 result listed"))
    }

    @Test("After a replace across files, one line says what happened and the rest names what was left")
    func outcome() throws {
        func decoded(_ json: String) throws -> ReplaceOutcome {
            try JSONDecoder().decode(ReplaceOutcome.self, from: Data(json.utf8))
        }
        let clean = try decoded(#"{"files":["a.txt","b.txt"],"replacements":3,"skipped":[],"failed":[],"reloaded":[]}"#)
        #expect(clean.summary == "Replaced 3 in 2 files")
        #expect(clean.problems == nil)
        let one = try decoded(#"{"files":["a.txt"],"replacements":1,"skipped":[],"failed":[],"reloaded":[]}"#)
        #expect(one.summary == "Replaced 1 in 1 file")
        let none = try decoded(#"{"files":[],"replacements":0,"skipped":[],"failed":[],"reloaded":[]}"#)
        #expect(none.summary == "Nothing to replace")
        let mixed = try decoded(
            #"{"files":["a.txt"],"replacements":2,"skipped":["src/open.rs"],"failed":[{"path":"locked.txt","why":"permission denied"}],"reloaded":[]}"#
        )
        #expect(mixed.summary == "Replaced 2 in 1 file; 2 files were left")
        #expect(mixed.problems == "Open with unsaved changes, and left alone:\nsrc/open.rs\n\nCould not be written:\nlocked.txt (permission denied)")
    }
}
