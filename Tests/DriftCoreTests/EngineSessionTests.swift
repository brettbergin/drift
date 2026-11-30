import CDrift
import Foundation
import Testing
@testable import DriftCore

/// These run the real engine through the C interface. They are what keeps
/// the Swift side of the seam (command names, argument names, answer
/// shapes) in step with the Rust side: if either changes alone, one of
/// these fails.
@Suite("EngineSession")
struct EngineSessionTests {
    /// The text of each visible line, and the carets as "line:column"
    /// with a star on the primary.
    private func screen(_ document: EditorDocument, from first: UInt64 = 0, count: UInt32 = 50) -> (lines: [String], carets: [String])? {
        document.session.withViewport(document: document.id, firstLine: first, count: count) { viewport in
            var lines: [String] = []
            var carets: [String] = []
            for index in 0..<Int(viewport.line_count) {
                let line = viewport.lines[index]
                lines.append(String(decoding: UnsafeBufferPointer(start: line.text, count: Int(line.text_len)), as: UTF8.self))
                for caret in UnsafeBufferPointer(start: line.carets, count: Int(line.caret_count)) {
                    carets.append("\(viewport.first_line + UInt64(index)):\(caret.column)\(caret.primary ? "*" : "")")
                }
            }
            return (lines, carets)
        }
    }

    @Test("The shell and the engine know the same commands")
    func commandNamesMatch() throws {
        let session = try EngineSession()
        let engine = try Set((session.run(.commandsList) as [CommandInfo]).map(\.name))
        let shell = Set(EngineCommand.allCases.map(\.rawValue))
        #expect(shell.subtracting(engine).isEmpty, "the shell calls commands the engine does not have")
        #expect(engine.subtracting(shell).isEmpty, "the engine has commands the shell has no case for")
    }

    @Test("A new document is empty, clean, and unsaved")
    func newDocument() throws {
        let session = try EngineSession()
        let info = try EditorDocument.untitled(in: session).info()
        #expect(info.path == nil)
        #expect(info.name == "untitled")
        #expect(info.lines == 1)
        #expect(info.length == 0)
        #expect(!info.dirty)
        #expect(!info.binary)
        #expect(info.encoding == "utf8")
        #expect(info.lineEnding == "lf")
        #expect(info.disk == "none")
        #expect(!info.indentTabs)
        #expect(info.indentWidth == 4)
        #expect(info.caret == TextPosition(line: 0, column: 0))
    }

    @Test("Typing reports where the caret went, in UTF-16 columns")
    func typing() throws {
        let document = try EditorDocument.untitled(in: EngineSession())
        let change = try document.insert("a\u{1F600}\nb")
        #expect(change.changed)
        #expect(change.revision == 1)
        #expect(change.lines == 2)
        #expect(change.dirty)
        #expect(change.cursors == 1)
        #expect(change.caret == TextPosition(line: 1, column: 1))
        #expect(change.selection == TextRange(start: 5, end: 5))
        #expect(document.state == change)
        let screen = try #require(screen(document))
        #expect(screen.lines == ["a\u{1F600}", "b"])
        #expect(screen.carets == ["1:1*"])
    }

    @Test("Every deletion reaches the engine", arguments: Deletion.allCases)
    func deletions(what: Deletion) throws {
        let document = try EditorDocument.untitled(in: EngineSession())
        try document.insert("one two\nthree four")
        try document.setCursor(TextPosition(line: 0, column: 4))
        let expected: [Deletion: [String]] = [
            .backward: ["onetwo", "three four"],
            .forward: ["one wo", "three four"],
            .wordBackward: ["two", "three four"],
            .wordForward: ["one ", "three four"],
            .toLineStart: ["two", "three four"],
            .toLineEnd: ["one ", "three four"],
        ]
        #expect(try document.delete(what).changed)
        #expect(screen(document)?.lines == expected[what])
    }

    @Test("Every motion reaches the engine", arguments: Motion.allCases)
    func motions(motion: Motion) throws {
        let document = try EditorDocument.untitled(in: EngineSession())
        try document.insert("  one two\n  three\n  four")
        try document.setCursor(TextPosition(line: 1, column: 5))
        let expected: [Motion: TextPosition] = [
            .left: TextPosition(line: 1, column: 4),
            .right: TextPosition(line: 1, column: 6),
            .wordLeft: TextPosition(line: 1, column: 2),
            .wordRight: TextPosition(line: 1, column: 7),
            .lineStart: TextPosition(line: 1, column: 2),
            .lineEnd: TextPosition(line: 1, column: 7),
            .up: TextPosition(line: 0, column: 5),
            .down: TextPosition(line: 2, column: 5),
            .pageUp: TextPosition(line: 0, column: 5),
            .pageDown: TextPosition(line: 2, column: 5),
            .documentStart: TextPosition(line: 0, column: 0),
            .documentEnd: TextPosition(line: 2, column: 6),
        ]
        #expect(try document.move(motion, pageLines: 1).caret == expected[motion])
        #expect(try document.move(motion, extend: true, pageLines: 1).changed == false, "moving never changes the text")
    }

    @Test("The rest of the editing commands")
    func editing() throws {
        let document = try EditorDocument.untitled(in: EngineSession())
        try document.insert("a")
        try document.newline()
        try document.indent()
        try document.paste("b")
        #expect(screen(document)?.lines == ["a", "    b"])
        try document.outdent()
        #expect(screen(document)?.lines == ["a", "b"])
        #expect(try document.undo().changed)
        #expect(screen(document)?.lines == ["a", "    b"])
        #expect(try document.redo().changed)
        #expect(try !document.redo().changed)

        try document.beginUndoGroup()
        try document.insert("1")
        try document.insert("\n")
        try document.endUndoGroup()
        try document.undo()
        #expect(screen(document)?.lines == ["a", "b"])

        let change = try document.replace(TextRange(start: 0, end: 1), with: "\u{1F600}")
        #expect(screen(document)?.lines == ["\u{1F600}", "b"])
        #expect(change.selection == TextRange(start: 2, end: 2))
        #expect(try document.text(in: TextRange(start: 0, end: 2)) == "\u{1F600}")
    }

    @Test("Cursors: several, by click, and by selection")
    func cursors() throws {
        let document = try EditorDocument.untitled(in: EngineSession())
        try document.insert("ab ab\nab")
        try document.setCursor(TextPosition(line: 0, column: 0))
        #expect(try document.addCursor(TextPosition(line: 1, column: 0)).cursors == 2)
        #expect(screen(document)?.carets == ["0:0", "1:0*"])
        #expect(try document.keepPrimaryCursor().cursors == 1)
        try document.setCursor(TextPosition(line: 0, column: 0))
        #expect(try document.addCursorVertically(1).cursors == 2)
        try document.keepPrimaryCursor()

        #expect(try document.selectWord(at: TextPosition(line: 0, column: 4)).selection == TextRange(start: 3, end: 5))
        #expect(try document.selectNextOccurrence().cursors == 2)
        #expect(try document.selectedText() == ["ab", "ab"])
        #expect(try document.selectLine(at: TextPosition(line: 0, column: 1)).selection == TextRange(start: 0, end: 6))
        #expect(try document.selectAll().selection == TextRange(start: 0, end: 8))
        #expect(try document.setSelection(TextRange(start: 1, end: 4)).selection == TextRange(start: 1, end: 4))
        #expect(try document.setCursor(TextPosition(line: 1, column: 2), extend: true).selection == TextRange(start: 1, end: 8))
    }

    @Test("A selection reaches the viewport cut into lines")
    func selectionSpans() throws {
        let document = try EditorDocument.untitled(in: EngineSession())
        try document.insert("first\nsecond")
        try document.setCursor(TextPosition(line: 0, column: 2))
        try document.setCursor(TextPosition(line: 1, column: 3), extend: true)
        let spans = document.session.withViewport(document: document.id, firstLine: 0, count: 10) { viewport -> [String] in
            (0..<Int(viewport.line_count)).flatMap { index -> [String] in
                let line = viewport.lines[index]
                return UnsafeBufferPointer(start: line.spans, count: Int(line.span_count)).map {
                    "\(index):\($0.start)-\($0.end)\($0.through_line_end ? "+" : "")"
                }
            }
        }
        #expect(spans == ["0:2-5+", "1:0-3"])
    }

    @Test("Opening, editing, and saving a file keeps its format")
    func files() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("drift-session-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        let file = directory.appendingPathComponent("notes.txt")
        try Data("one\r\ntwo\r\n".utf8).write(to: file)

        let session = try EngineSession()
        let document = try EditorDocument.open(path: file.path, in: session)
        var info = try document.info()
        #expect(info.name == "notes.txt")
        #expect(info.lineEnding == "crlf")
        #expect(info.disk == "unchanged")
        #expect(try EditorDocument.open(path: file.path, in: session).id == document.id)

        try document.insert("zero ")
        #expect(try document.info().dirty)
        info = try document.save()
        #expect(!info.dirty)
        #expect(try Data(contentsOf: file) == Data("zero one\r\ntwo\r\n".utf8))

        let copy = directory.appendingPathComponent("copy.txt")
        info = try document.save(to: copy.path)
        #expect(info.name == "copy.txt")
        #expect(try Data(contentsOf: copy) == Data("zero one\r\ntwo\r\n".utf8))

        try Data("changed\n".utf8).write(to: copy)
        #expect(try document.info().disk == "changed")
        info = try document.reload()
        #expect(info.disk == "unchanged")
        #expect(screen(document)?.lines == ["changed", ""])
    }

    @Test("An engine error arrives as its code and message")
    func errors() throws {
        let session = try EngineSession()
        let document = try EditorDocument.untitled(in: session)
        try document.close()
        #expect(screen(document) == nil)
        do {
            try document.insert("x")
            Issue.record("inserting into a closed document should fail")
        } catch let EngineError.command(code, message) {
            #expect(code == "no_such_document")
            #expect(!message.isEmpty)
        }
        #expect(throws: EngineError.self) { try document.save() }
        do {
            let _: Nothing = try session.run(named: "no.such.command", [String: String]())
            Issue.record("an unknown command should fail")
        } catch let EngineError.command(code, _) {
            #expect(code == "unknown_command")
        }
        do {
            try EditorDocument.untitled(in: session).save()
            Issue.record("saving a document with no path should fail")
        } catch let EngineError.command(code, _) {
            #expect(code == "no_path")
        }
    }

    @Test("Each session is its own engine")
    func separateSessions() throws {
        let document = try EditorDocument.untitled(in: EngineSession())
        let other = try EngineSession()
        #expect(other.withViewport(document: document.id, firstLine: 0, count: 1) { _ in true } == nil)
    }
}
