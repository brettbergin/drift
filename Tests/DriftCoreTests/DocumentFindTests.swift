import CDrift
import Foundation
import Testing
@testable import DriftCore

/// What a find bar is looking for in a document, and what it says about
/// how that went.
@Suite("DocumentFind")
struct DocumentFindTests {
    private func document(_ text: String) throws -> EditorDocument {
        try EditorDocument.untitled(in: EngineSession(), text: text)
    }

    private func text(_ document: EditorDocument) throws -> String {
        try document.text(in: TextRange(start: 0, end: 1000))
    }

    @Test("Before anything is typed there is nothing to say")
    func empty() throws {
        let document = try document("one two\n")
        var find = DocumentFind()
        #expect(find.label == "")
        find.update(in: document)
        #expect(find.label == "")
        #expect(find.result == nil)
        #expect(try document.session.highlights()[0] == nil)
    }

    @Test("A pattern being typed selects its first match from the caret, and is picked out everywhere")
    func typing() throws {
        let document = try document("one two one two one\n")
        var find = DocumentFind()
        find.pattern = "tw"
        find.update(in: document)
        #expect(try document.info().selection == TextRange(start: 4, end: 6))
        find.pattern = "two"
        find.update(in: document)
        #expect(try document.info().selection == TextRange(start: 4, end: 7), "the match stays where it started")
        #expect(find.label == "1 of 2")
        #expect(try document.session.highlights()[0] == SearchQuery(pattern: "two"))
    }

    @Test("A find picks its matches out for its own scope, and ending it lets go of only that")
    func scoped() throws {
        let document = try document("one two one two one\n")
        let session = document.session
        try session.setHighlight(SearchQuery(pattern: "one"), slot: 0, scope: 8)
        var find = DocumentFind()
        find.scope = 9
        find.pattern = "two"
        find.update(in: document)
        #expect(try session.highlights(scope: 9)[0] == SearchQuery(pattern: "two"))
        #expect(try session.highlights(scope: 8)[0] == SearchQuery(pattern: "one"), "another scope keeps its own")
        #expect(try session.highlights()[0] == nil)
        find.end(in: session)
        #expect(try session.highlights(scope: 9)[0] == nil)
        #expect(try session.highlights(scope: 8)[0] == SearchQuery(pattern: "one"))
    }

    @Test("A find can be kept to what was selected, and picks out only what is in it")
    func inSelection() throws {
        let document = try document("one two\none two\none two\n")
        var find = DocumentFind()
        find.scope = 5
        let keptNothing = find.keepToSelection(in: document)
        #expect(!keptNothing, "nothing selected is nothing to keep to")
        #expect(!find.inSelection)
        try document.setSelection(TextRange(start: 8, end: 16))
        let kept = find.keepToSelection(in: document)
        #expect(kept)
        #expect(find.inSelection)
        try document.setSelection(TextRange(start: 0, end: 0))
        find.pattern = "one"
        find.update(in: document)
        #expect(find.label == "1 of 1")
        #expect(try document.info().selection == TextRange(start: 8, end: 11))
        find.next(in: document)
        #expect(find.label == "1 of 1", "and round to it again")
        // Picked out in what is kept only. What is kept is marked
        // too, in a kind of its own, which is not what is counted here.
        func marks(of kind: Int32) -> [Int] {
            (0..<3).map { line in
                document.session.withViewport(view: document.view, scope: 5, firstLine: UInt64(line), count: 1) { viewport in
                    let line = viewport.lines[0]
                    return UnsafeBufferPointer(start: line.marks, count: Int(line.mark_count)).count { Int32($0.kind) == kind }
                } ?? -1
            }
        }
        #expect(marks(of: DRIFT_MARK_FOUND) == [0, 1, 0])
        #expect(marks(of: DRIFT_MARK_KEPT) == [0, 1, 0])
        find.replacement = "1"
        find.replaceAll(in: document)
        #expect(try text(document) == "one two\n1 two\none two\n")
        find.letGoOfSelection(in: document)
        #expect(!find.inSelection)
        find.update(in: document)
        #expect(find.result?.count == 2, "the whole document again")
        #expect(find.label == "2 of 2", "from where the replace left the selection")
    }

    @Test("Next and previous move through the matches, and go round")
    func stepping() throws {
        let document = try document("one two one two one\n")
        var find = DocumentFind()
        find.pattern = "one"
        find.update(in: document)
        #expect(find.label == "1 of 3")
        find.next(in: document)
        #expect(find.label == "2 of 3")
        #expect(try document.info().selection == TextRange(start: 8, end: 11))
        find.next(in: document)
        find.next(in: document)
        #expect(find.label == "1 of 3", "round to the first")
        #expect(find.result?.wrapped == true)
        find.next(in: document, backward: true)
        #expect(find.label == "3 of 3", "and back round to the last")
    }

    @Test("A pattern nothing fits says so, and leaves the selection alone")
    func nothing() throws {
        let document = try document("one two\n")
        try document.setSelection(TextRange(start: 4, end: 7))
        var find = DocumentFind()
        find.pattern = "zebra"
        find.update(in: document)
        #expect(find.label == "No matches")
        #expect(try document.info().selection == TextRange(start: 4, end: 7))
    }

    @Test("The options change what fits")
    func options() throws {
        let document = try document("One one stone\n")
        var find = DocumentFind()
        find.pattern = "one"
        find.update(in: document)
        #expect(find.label == "1 of 3")
        find.caseSensitive = true
        find.update(in: document)
        #expect(find.label == "1 of 2")
        find.wholeWord = true
        find.update(in: document)
        #expect(find.label == "1 of 1")
        #expect(try document.info().selection == TextRange(start: 4, end: 7))
        #expect(try document.session.highlights()[0] == SearchQuery(pattern: "one", caseSensitive: true, wholeWord: true))
        find.caseSensitive = false
        find.wholeWord = false
        find.regex = true
        find.pattern = "[Oo]ne\\b"
        find.update(in: document)
        // The selection was on the second "one", and stays there.
        #expect(find.label == "2 of 3")
    }

    @Test("A regular expression that is not one says so, and nothing is thrown")
    func badPattern() throws {
        let document = try document("one (two\n")
        var find = DocumentFind()
        find.regex = true
        find.pattern = "(two"
        find.update(in: document)
        #expect(find.label == "Bad pattern")
        #expect(find.problem?.isEmpty == false, "with why, for whoever wants to know")
        find.next(in: document)
        #expect(find.label == "Bad pattern")
        // Made right, it is looked for.
        find.pattern = "\\(two"
        find.update(in: document)
        #expect(find.label == "1 of 1")
        #expect(find.problem == nil)
    }

    @Test("What the engine refuses for another reason is not called a bad pattern")
    func otherRefusals() {
        var find = DocumentFind()
        find.pattern = "one"
        find.failed(.command(code: "too_large", message: "this document is too large to search this way"))
        #expect(find.label == "Too large to search")
        #expect(find.problem == "this document is too large to search this way")
        find.failed(.command(code: "no_such_document", message: "there is no document 7"))
        #expect(find.label == "Could not search")
        find.failed(.unavailable)
        #expect(find.label == "Could not search")
        find.failed(.command(code: "bad_pattern", message: "unclosed group"))
        #expect(find.label == "Bad pattern")
    }

    @Test("Emptying the pattern stops picking anything out")
    func emptied() throws {
        let document = try document("one two\n")
        var find = DocumentFind()
        find.pattern = "one"
        find.update(in: document)
        #expect(try document.session.highlights()[0] != nil)
        find.pattern = ""
        find.update(in: document)
        #expect(find.label == "")
        #expect(try document.session.highlights()[0] == nil)
        // And there is nothing to step to.
        find.next(in: document)
        #expect(find.label == "")
    }

    @Test("Replace changes the selected match and moves to the next")
    func replacing() throws {
        let document = try document("one two one two one\n")
        var find = DocumentFind()
        find.pattern = "one"
        find.replacement = "1"
        find.update(in: document)
        find.replace(in: document)
        #expect(try text(document) == "1 two one two one\n")
        #expect(find.label == "1 of 2")
        #expect(try document.info().selection == TextRange(start: 6, end: 9))
        find.replace(in: document)
        find.replace(in: document)
        #expect(try text(document) == "1 two 1 two 1\n")
        #expect(find.label == "No matches")
    }

    @Test("Replace All changes every match, in one step to undo, and says how many")
    func replacingAll() throws {
        let document = try document("one two one two one\n")
        var find = DocumentFind()
        find.pattern = "one"
        find.replacement = "1"
        find.update(in: document)
        find.replaceAll(in: document)
        #expect(try text(document) == "1 two 1 two 1\n")
        #expect(find.label == "3 replaced")
        try document.undo()
        #expect(try text(document) == "one two one two one\n")
        // With nothing to replace, it says that.
        find.pattern = "zebra"
        find.update(in: document)
        find.replaceAll(in: document)
        #expect(find.label == "No matches")
    }

    @Test("A regular expression's groups can be used in what replaces it")
    func groups() throws {
        let document = try document("alpha beta\n")
        var find = DocumentFind()
        find.regex = true
        find.pattern = "(\\w+) (\\w+)"
        find.replacement = "$2 $1"
        find.update(in: document)
        find.replaceAll(in: document)
        #expect(try text(document) == "beta alpha\n")
    }

    @Test("What is selected on one line can be what to look for")
    func seeding() throws {
        var find = DocumentFind()
        let took = find.seed(from: ["needle"])
        #expect(took)
        #expect(find.pattern == "needle")
        // Not nothing, not several lines, not several selections.
        for selected in [[""], ["two\nlines"], ["one", "two"], []] {
            let took = find.seed(from: selected)
            #expect(!took, "\(selected)")
        }
        #expect(find.pattern == "needle")
        // As a regular expression, it is still that text and no more.
        find.regex = true
        let tookAgain = find.seed(from: ["a.b(c)"])
        #expect(tookAgain)
        let document = try document("axb(c) a.b(c)\n")
        find.update(in: document)
        #expect(find.label == "1 of 1")
        #expect(try document.info().selection == TextRange(start: 7, end: 13))
    }

    @Test("Ending the find stops picking its matches out, and keeps what was typed")
    func ending() throws {
        let document = try document("one two\n")
        var find = DocumentFind()
        find.pattern = "one"
        find.update(in: document)
        find.end(in: document.session)
        #expect(try document.session.highlights()[0] == nil)
        #expect(find.pattern == "one")
        #expect(try document.info().selection == TextRange(start: 0, end: 3), "the match stays selected")
        // Find Next still knows what to look for.
        find.next(in: document)
        #expect(find.label == "1 of 1")
    }
}
