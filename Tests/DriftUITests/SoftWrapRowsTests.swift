import AppKit
import CDrift
import DriftCore
import Testing
@testable import DriftUI

/// What else goes by rows when lines are wrapped: adding a cursor above
/// or below, and deleting to the start or end of a line.
@MainActor
@Suite("Soft wrap: cursors and deleting by rows")
struct SoftWrapRowsTests {
    private let noRange = NSRange(location: NSNotFound, length: 0)

    /// `count` digits, 0 to 9 over and over, with nowhere to break: at
    /// twenty to a row, a row starts at each 0 of an even ten.
    private func ruler(_ count: Int = 45) -> String {
        (0..<count).map { String($0 % 10) }.joined()
    }

    private func editor(_ text: String, size: NSSize) throws -> EditorView {
        let document = try EditorDocument.untitled(in: EngineSession())
        if !text.isEmpty {
            try document.insert(text)
            try document.move(.documentStart)
        }
        let view = EditorView(document: document, pasteboard: NSPasteboard(name: .init("drift-test-\(UUID().uuidString)")))
        view.frame = NSRect(origin: .zero, size: size)
        let window = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: true)
        window.contentView = view
        window.makeFirstResponder(view)
        view.documentDidChangeElsewhere()
        return view
    }

    /// A wrapping view on `text` with rows of `columns` characters.
    private func wrapped(_ text: String, columns: Int = 20) throws -> EditorView {
        let probe = try editor(text, size: NSSize(width: 800, height: 400))
        probe.wrapsLines = true
        let beside = probe.bounds.width - probe.wrapWidth
        let width = beside + (CGFloat(columns) + 0.5) * probe.characterWidth
        let view = try editor(text, size: NSSize(width: width, height: 400))
        view.wrapsLines = true
        return view
    }

    private func place(_ view: EditorView, _ line: UInt64, _ column: UInt64) throws {
        try view.document.setCursor(TextPosition(line: line, column: column))
        view.documentDidChangeElsewhere()
    }

    private func place(_ view: EditorView, _ carets: [TextPosition]) throws {
        try view.document.setCursors(carets.map { TextCursor(at: $0) })
        view.documentDidChangeElsewhere()
    }

    private func command(_ view: EditorView, _ names: String...) {
        for name in names {
            view.doCommand(by: Selector(name))
        }
    }

    private func at(_ line: UInt64, _ column: UInt64) -> TextPosition {
        TextPosition(line: line, column: column)
    }

    /// Where every cursor's caret is.
    private func carets(_ view: EditorView) throws -> [TextPosition] {
        try view.document.cursors().cursors.map(\.head)
    }

    private func lines(_ view: EditorView) -> [String] {
        view.document.session.withViewport(view: view.document.view, firstLine: 0, count: 1000) { viewport in
            (0..<Int(viewport.line_count)).map { index in
                let line = viewport.lines[index]
                return String(decoding: UnsafeBufferPointer(start: line.text, count: Int(line.text_len)), as: UTF8.self)
            }
        } ?? []
    }

    // MARK: Adding cursors

    @Test("Add Cursor Below adds one on the next row, of the same line or the next")
    func below() throws {
        let view = try wrapped(ruler() + "\nsecond")
        try place(view, 0, 3)
        view.addCursorBelow(nil)
        #expect(try carets(view) == [at(0, 3), at(0, 23)])
        #expect(view.caret == at(0, 23), "the new cursor is the one the view follows")
        view.addCursorBelow(nil)
        #expect(try carets(view) == [at(0, 3), at(0, 23), at(0, 43)])
        view.addCursorBelow(nil)
        #expect(try carets(view) == [at(0, 3), at(0, 23), at(0, 43), at(1, 3)])
        #expect(view.caret == at(1, 3))
    }

    @Test("Add Cursor Above adds one on the row before")
    func above() throws {
        let view = try wrapped(ruler() + "\nsecond")
        try place(view, 1, 3)
        view.addCursorAbove(nil)
        #expect(try carets(view) == [at(0, 43), at(1, 3)])
        #expect(view.caret == at(0, 43))
        view.addCursorAbove(nil)
        view.addCursorAbove(nil)
        #expect(try carets(view) == [at(0, 3), at(0, 23), at(0, 43), at(1, 3)])
        #expect(view.caret == at(0, 3))
    }

    @Test("There is no row to add one on above the first or below the last")
    func edges() throws {
        let view = try wrapped(ruler() + "\nsecond")
        try place(view, 0, 3)
        view.addCursorAbove(nil)
        #expect(try carets(view) == [at(0, 3)])
        try place(view, 1, 3)
        view.addCursorBelow(nil)
        #expect(try carets(view) == [at(1, 3)])
    }

    @Test("Each new cursor is under the first, through a row too short for it")
    func aim() throws {
        let view = try wrapped(ruler() + "\n" + ruler())
        try place(view, 0, 12)
        view.addCursorBelow(nil)
        view.addCursorBelow(nil)
        #expect(try carets(view) == [at(0, 12), at(0, 32), at(0, 45)], "the third row has five characters")
        view.addCursorBelow(nil)
        #expect(try carets(view) == [at(0, 12), at(0, 32), at(0, 45), at(1, 12)], "and the next row has room again")
    }

    @Test("What is typed goes in at every cursor")
    func typing() throws {
        let view = try wrapped(ruler() + "\nsecond")
        try place(view, 0, 3)
        view.addCursorBelow(nil)
        view.insertText("-", replacementRange: noRange)
        #expect(lines(view)[0] == "012-34567890123456789012-3456789012345678901234")
    }

    @Test("From several cursors, the new one is past the last, or before the first")
    func fromSeveral() throws {
        let view = try wrapped(ruler() + "\nsecond")
        try place(view, [at(0, 3), at(0, 25)])
        view.addCursorBelow(nil)
        #expect(try carets(view) == [at(0, 3), at(0, 25), at(0, 45)], "under the last, as far as its row goes")
        view.addCursorAbove(nil)
        #expect(try carets(view) == [at(0, 3), at(0, 25), at(0, 45)], "the first is on the first row already")
    }

    @Test("Unwrapped, cursors are added by lines as before")
    func unwrapped() throws {
        let view = try editor(ruler() + "\nsecond", size: NSSize(width: 300, height: 400))
        try place(view, 0, 3)
        view.addCursorBelow(nil)
        #expect(try carets(view) == [at(0, 3), at(1, 3)])
    }

    // MARK: Deleting

    @Test("Delete to the start of the line deletes to the start of the row")
    func deleteToRowStart() throws {
        let view = try wrapped(ruler() + "\nsecond")
        try place(view, 0, 23)
        command(view, "deleteToBeginningOfLine:")
        #expect(lines(view) == ["012345678901234567893456789012345678901234", "second"])
        #expect(view.caret == at(0, 20))
    }

    @Test("At the start of a row it deletes the character before, as at the start of a line")
    func deleteAtRowStart() throws {
        let view = try wrapped(ruler() + "\nsecond")
        try place(view, 0, 20)
        command(view, "deleteToBeginningOfLine:")
        #expect(lines(view)[0] == "01234567890123456780123456789012345678901234")
        #expect(view.caret == at(0, 19))

        try place(view, 1, 0)
        command(view, "deleteToBeginningOfLine:")
        #expect(lines(view) == ["01234567890123456780123456789012345678901234second"], "and at the start of a line, the line break")
    }

    @Test("Delete to the end of the line deletes to the end of the row")
    func deleteToRowEnd() throws {
        let view = try wrapped(ruler() + "\nsecond")
        try place(view, 0, 23)
        command(view, "deleteToEndOfLine:")
        #expect(lines(view) == ["0123456789012345678901201234", "second"])
        #expect(view.caret == at(0, 23))
    }

    @Test("On a line's last row that is the end of the line, and at the end of the line, the line break")
    func deleteToLineEnd() throws {
        let view = try wrapped(ruler() + "\nsecond")
        try place(view, 0, 42)
        command(view, "deleteToEndOfLine:")
        #expect(lines(view) == ["012345678901234567890123456789012345678901", "second"])
        command(view, "deleteToEndOfLine:")
        #expect(lines(view) == ["012345678901234567890123456789012345678901second"])
    }

    @Test("A row that ends between words is deleted with the space it ends in")
    func deleteWords() throws {
        // "alpha beta gamma " is the first row; "delta epsilon" the second.
        let view = try wrapped("alpha beta gamma delta epsilon")
        try place(view, 0, 6)
        command(view, "deleteToEndOfLine:")
        #expect(lines(view) == ["alpha delta epsilon"])
        #expect(view.caret == at(0, 6))
    }

    @Test("Deleting to the start or end of the paragraph is the whole line's")
    func paragraphs() throws {
        let view = try wrapped(ruler() + "\nsecond")
        try place(view, 0, 23)
        command(view, "deleteToBeginningOfParagraph:")
        #expect(lines(view)[0] == "3456789012345678901234")
        try place(view, 0, 2)
        command(view, "deleteToEndOfParagraph:")
        #expect(lines(view)[0] == "34")
    }

    @Test("Every cursor deletes on its own row, in one step that undo takes back")
    func manyCursors() throws {
        let view = try wrapped(ruler() + "\nsecond")
        try place(view, [at(0, 3), at(0, 23)])
        command(view, "deleteToBeginningOfLine:")
        #expect(lines(view)[0] == "345678901234567893456789012345678901234")
        #expect(try carets(view) == [at(0, 0), at(0, 17)])

        view.undo(nil)
        #expect(lines(view)[0] == ruler())
        #expect(try view.document.cursors().cursors == [TextCursor(at: at(0, 3)), TextCursor(at: at(0, 23))])
    }

    @Test("A selection is what is deleted, whichever way")
    func selection() throws {
        let view = try wrapped(ruler() + "\nsecond")
        try view.document.setCursors([TextCursor(anchor: at(0, 5), head: at(0, 8))])
        view.documentDidChangeElsewhere()
        command(view, "deleteToEndOfLine:")
        #expect(lines(view)[0] == "012348901234567890123456789012345678901234")
    }

    @Test("Unwrapped, they delete to the ends of the line as before")
    func unwrappedDeleting() throws {
        let view = try editor(ruler() + "\nsecond", size: NSSize(width: 300, height: 400))
        try place(view, 0, 23)
        command(view, "deleteToBeginningOfLine:")
        #expect(lines(view)[0] == "3456789012345678901234")
    }
}
