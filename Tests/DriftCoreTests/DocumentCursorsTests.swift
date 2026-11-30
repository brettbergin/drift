import Foundation
import Testing
@testable import DriftCore

/// Reading and setting every cursor of a view, through the real engine.
/// The editor uses the pair to move cursors by rows of wrapped text,
/// which only it can measure.
@Suite("Every cursor of a view")
struct DocumentCursorsTests {
    private func document(_ text: String) throws -> EditorDocument {
        let document = try EditorDocument.untitled(in: EngineSession())
        try document.insert(text)
        try document.move(.documentStart)
        return document
    }

    private func at(_ line: UInt64, _ column: UInt64) -> TextPosition {
        TextPosition(line: line, column: column)
    }

    @Test("A caret is a cursor anchored where it is")
    func carets() {
        let caret = TextCursor(at: at(2, 5))
        #expect(caret.anchor == at(2, 5))
        #expect(caret.head == at(2, 5))
        #expect(caret == TextCursor(anchor: at(2, 5), head: at(2, 5)))
    }

    @Test("A view's cursors are listed in the order of the text")
    func listing() throws {
        let document = try document("one\ntwo\nthree")
        #expect(try document.cursors() == CursorList(primary: 0, cursors: [TextCursor(at: at(0, 0))]))

        try document.setCursor(at(1, 1))
        try document.addCursor(at(2, 3))
        try document.addCursor(at(0, 2))
        let listed = try document.cursors()
        #expect(listed.cursors == [TextCursor(at: at(0, 2)), TextCursor(at: at(1, 1)), TextCursor(at: at(2, 3))])
        let followed = try document.refresh().caret
        #expect(listed.cursors[listed.primary].head == followed)
    }

    @Test("A selection is listed from its anchor to its caret")
    func selections() throws {
        let document = try document("one two")
        try document.setCursor(at(0, 5))
        try document.move(.left, extend: true)
        try document.move(.left, extend: true)
        #expect(try document.cursors().cursors == [TextCursor(anchor: at(0, 5), head: at(0, 3))])
    }

    @Test("Setting the cursors puts each where it is told and answers as a cursor command does")
    func setting() throws {
        let document = try document("one\ntwo\nthree")
        let change = try document.setCursors(
            [TextCursor(at: at(0, 1)), TextCursor(anchor: at(1, 0), head: at(1, 2))], primary: 1
        )
        #expect(change.cursors == 2)
        #expect(change.caret == at(1, 2))
        #expect(change.selection == TextRange(start: 4, end: 6))
        #expect(!change.changed)
        #expect(document.state == change, "kept as the view's state, like any command's answer")
        #expect(try document.cursors() == CursorList(
            primary: 1, cursors: [TextCursor(at: at(0, 1)), TextCursor(anchor: at(1, 0), head: at(1, 2))]
        ))

        try document.insert("X")
        #expect(try document.text(in: TextRange(start: 0, end: 100)) == "oXne\nXo\nthree")
    }

    @Test("The first cursor is the primary unless another is named")
    func primary() throws {
        let document = try document("one\ntwo\nthree")
        #expect(try document.setCursors([TextCursor(at: at(2, 1)), TextCursor(at: at(0, 0))]).caret == at(2, 1))
    }

    @Test("Setting no cursors is refused")
    func none() throws {
        let document = try document("one")
        #expect(throws: EngineError.self) { try document.setCursors([]) }
        #expect(try document.cursors().cursors == [TextCursor(at: at(0, 0))])
    }

    @Test("Each view has its own")
    func views() throws {
        let first = try document("one\ntwo\nthree")
        let second = try first.openView()
        try second.setCursors([TextCursor(at: at(1, 1)), TextCursor(at: at(2, 2))])
        #expect(try second.cursors().cursors.count == 2)
        #expect(try first.cursors().cursors == [TextCursor(at: at(0, 0))])
    }
}
