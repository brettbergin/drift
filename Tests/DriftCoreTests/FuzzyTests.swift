import Testing
@testable import DriftCore

@Suite("Fuzzy")
struct FuzzyTests {
    /// The candidates, best match for `query` first; non-matches left out.
    private func ranked(_ query: String, _ candidates: [String]) -> [String] {
        candidates
            .compactMap { candidate in Fuzzy.match(query, in: candidate).map { (candidate, $0.score) } }
            .enumerated()
            .sorted { $0.element.1 != $1.element.1 ? $0.element.1 > $1.element.1 : $0.offset < $1.offset }
            .map(\.element.0)
    }

    @Test("The letters of the query must appear in order", arguments: [
        ("sv", "Save", true), ("save", "Save", true), ("sae", "Save", true), ("svz", "Save", false),
        ("vs", "Save", false), ("saved", "Save", false), ("x", "Save", false), ("sa", "Select All", true),
    ])
    func subsequence(query: String, candidate: String, matches: Bool) {
        #expect((Fuzzy.match(query, in: candidate) != nil) == matches)
    }

    @Test("Case does not matter")
    func caseInsensitive() {
        #expect(Fuzzy.match("SAVE", in: "save as") != nil)
        #expect(Fuzzy.match("save", in: "SAVE AS") != nil)
        #expect(Fuzzy.match("\u{e9}", in: "Caf\u{c9}") != nil)
    }

    @Test("An empty query matches everything, equally")
    func emptyQuery() {
        #expect(Fuzzy.match("", in: "Save") == FuzzyMatch(score: 0, positions: []))
        #expect(Fuzzy.match("", in: "") == FuzzyMatch(score: 0, positions: []))
        #expect(Fuzzy.match("a", in: "") == nil)
    }

    @Test("The match says which characters it used, for highlighting")
    func positions() {
        #expect(Fuzzy.match("sv", in: "Save")?.positions == [0, 2])
        #expect(Fuzzy.match("sa", in: "Select All")?.positions == [0, 7], "word starts are preferred to the first occurrence")
        #expect(Fuzzy.match("save", in: "Save As...")?.positions == [0, 1, 2, 3])
        #expect(Fuzzy.match("nl", in: "New Line")?.positions == [0, 4])
        #expect(Fuzzy.match("\u{e9}s", in: "Caf\u{e9} Society")?.positions == [3, 5])
    }

    @Test("A run of letters at the start of the name beats letters spread across words")
    func prefixBeatsScattered() {
        #expect(ranked("sa", ["Select All", "Save", "Save As..."]) == ["Save", "Save As...", "Select All"])
        #expect(ranked("un", ["Outdent", "Undo", "Run"]).first == "Undo")
    }

    @Test("Word starts beat letters inside words")
    func wordStartsBeatInteriors() {
        #expect(ranked("cp", ["Copy", "Command Palette...", "Escape"]) == ["Command Palette...", "Copy", "Escape"])
        #expect(ranked("gl", ["Toggle", "Go to Line..."]).first == "Go to Line...")
    }

    @Test("Of equal matches, the shorter name comes first")
    func shorterFirst() {
        #expect(ranked("save", ["Save As...", "Save"]) == ["Save", "Save As..."])
    }

    @Test("Non-matches are left out")
    func filtered() {
        #expect(ranked("zz", ["Save", "Undo"]).isEmpty)
        #expect(ranked("o", ["Save", "Undo", "Open..."]) == ["Open...", "Undo"])
    }
}
