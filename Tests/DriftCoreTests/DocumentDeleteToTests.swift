import Foundation
import Testing
@testable import DriftCore

/// Deleting from each caret to a place the shell names, through the real
/// engine: how the editor deletes to the start or end of a wrapped row.
@Suite("Deleting to a place")
struct DocumentDeleteToTests {
    private func document(_ text: String) throws -> EditorDocument {
        let document = try EditorDocument.untitled(in: EngineSession())
        try document.insert(text)
        return document
    }

    private func at(_ line: UInt64, _ column: UInt64) -> TextPosition {
        TextPosition(line: line, column: column)
    }

    private func text(_ document: EditorDocument) throws -> String {
        try document.text(in: TextRange(start: 0, end: 10000))
    }

    @Test("Each caret deletes back to its place, and the answer says where the caret went")
    func backward() throws {
        let document = try document("one two\nthree four")
        try document.setCursors([TextCursor(at: at(0, 7)), TextCursor(at: at(1, 10))], primary: 1)
        let change = try document.delete(to: [at(0, 4), at(1, 6)], backward: true)
        #expect(try text(document) == "one \nthree ")
        #expect(change.changed)
        #expect(change.caret == at(1, 6))
        #expect(document.state == change)
    }

    @Test("Or forward to it")
    func forward() throws {
        let document = try document("one two\nthree four")
        try document.setCursors([TextCursor(at: at(0, 0))])
        try document.delete(to: [at(0, 4)], backward: false)
        #expect(try text(document) == "two\nthree four")
    }

    @Test("A caret already at its place deletes one character, the way it was told")
    func oneCharacter() throws {
        let document = try document("one\ntwo")
        try document.setCursors([TextCursor(at: at(1, 0))])
        try document.delete(to: [at(1, 0)], backward: true)
        #expect(try text(document) == "onetwo")
        try document.setCursors([TextCursor(at: at(0, 0))])
        try document.delete(to: [at(0, 0)], backward: false)
        #expect(try text(document) == "netwo")
    }

    @Test("A place for every cursor, or the engine refuses")
    func refused() throws {
        let document = try document("one two")
        #expect(throws: EngineError.self) { try document.delete(to: [], backward: true) }
        #expect(try text(document) == "one two")
    }
}
