import Foundation
import Testing
@testable import DriftCore

/// Marks, through the real engine: places in a document that stay on
/// their text through every edit. The jump list keeps one for each
/// place Back can go.
@Suite("Marks in a document")
struct DocumentMarksTests {
    private func document(_ text: String) throws -> EditorDocument {
        let document = try EditorDocument.untitled(in: EngineSession())
        try document.insert(text)
        return document
    }

    private func at(_ line: UInt64, _ column: UInt64) -> TextPosition {
        TextPosition(line: line, column: column)
    }

    @Test("A mark is where it was set, and follows its text when lines are added above")
    func follows() throws {
        let document = try document("one\ntwo\nthree\n")
        let mark = try document.setMark(at: at(2, 3))
        #expect(try document.places(of: [mark]) == [mark: at(2, 3)])
        try document.setCursors([TextCursor(at: at(0, 0))])
        try document.insert("zero\n\n")
        #expect(try document.places(of: [mark]) == [mark: at(4, 3)])
    }

    @Test("A mark that was dropped, or never set, is not among the places")
    func dropped() throws {
        let document = try document("one\ntwo\n")
        let kept = try document.setMark(at: at(0, 1))
        let dropped = try document.setMark(at: at(1, 1))
        try document.dropMarks([dropped])
        #expect(try document.places(of: [kept, dropped, 12345]) == [kept: at(0, 1)])
    }
}
