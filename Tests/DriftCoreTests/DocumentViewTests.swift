import CDrift
import Foundation
import Testing
@testable import DriftCore

/// Views through the real engine: one document, a set of cursors for each
/// pane that shows it.
@Suite("Views of a document")
struct DocumentViewTests {
    /// The carets a view draws, as "line:column" with a star on the
    /// primary. Nil if the view is gone.
    private func carets(_ document: EditorDocument) -> [String]? {
        document.session.withViewport(view: document.view, firstLine: 0, count: 50) { viewport in
            var carets: [String] = []
            for index in 0..<Int(viewport.line_count) {
                let line = viewport.lines[index]
                for caret in UnsafeBufferPointer(start: line.carets, count: Int(line.caret_count)) {
                    carets.append("\(viewport.first_line + UInt64(index)):\(caret.column)\(caret.primary ? "*" : "")")
                }
            }
            return carets
        }
    }

    private func code(_ body: () throws -> Void) -> String? {
        do {
            try body()
            return nil
        } catch let EngineError.command(code, _) {
            return code
        } catch {
            return "\(error)"
        }
    }

    @Test("A document comes with a view of its own")
    func firstView() throws {
        let document = try EditorDocument.untitled(in: EngineSession())
        #expect(document.view != document.id)
        #expect(try document.info().view == document.view)
        #expect(try document.insert("x").view == document.view)
        #expect(carets(document) == ["0:1*"])
    }

    @Test("Opening a file that is already open gives the same document and view")
    func sameFile() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("drift-views-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        let file = directory.appendingPathComponent("notes.txt")
        try Data("one\n".utf8).write(to: file)

        let session = try EngineSession()
        let document = try EditorDocument.open(path: file.path, in: session)
        let again = try EditorDocument.open(path: file.path, in: session)
        #expect(again.id == document.id)
        #expect(again.view == document.view)
        #expect(document.view != document.id)
    }

    @Test("A split starts where you are and then goes its own way")
    func split() throws {
        let document = try EditorDocument.untitled(in: EngineSession())
        try document.insert("one\ntwo")
        let other = try document.openView()
        #expect(other.id == document.id)
        #expect(other.view != document.view)
        #expect(other.state?.caret == TextPosition(line: 1, column: 3))
        #expect(other.state?.view == other.view)

        try other.move(.documentStart)
        #expect(carets(document) == ["1:3*"])
        #expect(carets(other) == ["0:0*"])
        #expect(try document.info().caret == TextPosition(line: 1, column: 3))
        #expect(try other.info().caret == TextPosition(line: 0, column: 0))
        #expect(try other.info().view == other.view)
    }

    @Test("Typing in one view carries the other, which then reads where it is")
    func carried() throws {
        let document = try EditorDocument.untitled(in: EngineSession())
        try document.insert("abc")
        let other = try document.openView()
        try document.setCursor(TextPosition(line: 0, column: 0))
        try document.insert("12")

        // What the other view last heard is out of date until it asks.
        #expect(other.state?.caret == TextPosition(line: 0, column: 3))
        let now = try other.refresh()
        #expect(now.caret == TextPosition(line: 0, column: 5))
        #expect(!now.changed)
        #expect(now.revision == 2)
        #expect(now.view == other.view)
        #expect(other.state == now)

        try other.selectAll()
        #expect(try other.selectedText() == ["12abc"])
        #expect(try document.selectedText() == [""])
    }

    @Test("Undo from another view")
    func undo() throws {
        let document = try EditorDocument.untitled(in: EngineSession())
        try document.insert("abc")
        let other = try document.openView()
        try other.setCursor(TextPosition(line: 0, column: 0))
        let undone = try other.undo()
        #expect(undone.changed)
        #expect(undone.lines == 1)
        #expect(try document.text(in: TextRange(start: 0, end: 10)) == "")
        #expect(try document.refresh().caret == TextPosition(line: 0, column: 0))
    }

    @Test("Closing a view leaves the document and its other views")
    func closing() throws {
        let document = try EditorDocument.untitled(in: EngineSession())
        let other = try document.openView()
        try other.closeView()
        #expect(carets(other) == nil)
        #expect(code { try other.insert("x") } == "no_such_view")
        #expect(code { try other.closeView() } == "no_such_view")
        #expect(try document.insert("x").changed)
        #expect(carets(document) == ["0:1*"])
        #expect(code { try document.closeView() } == "last_view")
    }

    @Test("Closing the document closes every view of it")
    func closingTheDocument() throws {
        let document = try EditorDocument.untitled(in: EngineSession())
        let other = try document.openView()
        try document.close()
        #expect(carets(other) == nil)
        #expect(carets(document) == nil)
        #expect(code { try other.insert("x") } == "no_such_document")
    }
}
