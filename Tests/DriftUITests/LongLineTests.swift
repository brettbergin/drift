import AppKit
import CDrift
import DriftCore
import Testing
@testable import DriftUI

/// Lines too long to shape whole: a minified file, a log record. They
/// used to be cut at 16 KB when drawn, so the rest could not be seen or
/// reached with the mouse. Now all of a line is there, drawn a screen's
/// worth at a time on a grid of the font's character width.
@MainActor
@Suite("Long lines")
struct LongLineTests {
    private let noRange = NSRange(location: NSNotFound, length: 0)

    /// `count` digits, 0 to 9 over and over: column n is the digit n % 10.
    private func ruler(_ count: Int) -> String {
        String((0..<count).map { Character(UnicodeScalar(UInt8(48 + $0 % 10))) })
    }

    /// Sixty thousand characters: well past the 16 KB a line is handed
    /// over whole up to.
    private var long: String { ruler(60000) }

    private func editor(_ text: String, size: NSSize = NSSize(width: 800, height: 400)) throws -> EditorView {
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

    /// A wrapping view on `text` with rows of twenty characters.
    private func wrapped(_ text: String) throws -> EditorView {
        let probe = try editor(text)
        probe.wrapsLines = true
        let beside = probe.bounds.width - probe.wrapWidth
        let view = try editor(text, size: NSSize(width: beside + 20.5 * probe.characterWidth, height: 400))
        view.wrapsLines = true
        return view
    }

    private func place(_ view: EditorView, _ line: UInt64, _ column: UInt64) throws {
        try view.document.setCursor(TextPosition(line: line, column: column))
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

    /// The whole text, from the engine: a long line's is not in a viewport.
    private func text(_ view: EditorView) throws -> String {
        try view.document.text(in: TextRange(start: 0, end: UInt64(Int32.max)))
    }

    private func rendered(_ view: EditorView) throws -> NSBitmapImageRep {
        let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: bitmap)
        return bitmap
    }

    private func differingPixels(_ a: NSBitmapImageRep, _ b: NSBitmapImageRep, in area: NSRect) -> Int {
        var count = 0
        let scale = CGFloat(a.pixelsWide) / a.size.width
        for y in stride(from: Int(area.minY * scale), to: Int(area.maxY * scale), by: 2) {
            for x in stride(from: Int(area.minX * scale), to: Int(area.maxX * scale), by: 2) where a.colorAt(x: x, y: y) != b.colorAt(x: x, y: y) {
                count += 1
            }
        }
        return count
    }

    // MARK: Unwrapped

    @Test("The caret can go anywhere along a long line, and the view follows it there")
    func caretFarAlong() throws {
        let view = try editor(long + "\nnext")
        try place(view, 0, 50000)
        let caret = view.caretRect()
        #expect(view.scrollOffset.x > 49000 * view.characterWidth, "scrolled sideways to it")
        #expect(caret.minX > view.textOrigin.x && caret.maxX < view.bounds.width, "and it is in the view")
        // On the grid: fifty thousand characters along.
        let along = caret.minX - view.textOrigin.x + view.scrollOffset.x
        #expect(abs(along - 50000 * view.characterWidth) < 1)
    }

    @Test("What is under the caret out there is the text of the line, drawn")
    func drawnFarAlong() throws {
        let blank = try rendered(editor(""))
        let view = try editor(long + "\nnext")
        try place(view, 0, 50000)
        let caret = view.caretRect()
        // The ten characters before the caret, on the first line.
        let stretch = NSRect(
            x: caret.minX - 10 * view.characterWidth, y: view.textOrigin.y, width: 9 * view.characterWidth,
            height: view.lineHeight
        )
        #expect(differingPixels(blank, try rendered(view), in: stretch) > 20)
    }

    @Test("A point on a long line is the column under it")
    func hitTesting() throws {
        let view = try editor(long + "\nnext")
        view.scrollOffset.x = 40000 * view.characterWidth
        let row = view.textOrigin.y + view.lineHeight / 2
        #expect(view.position(at: NSPoint(x: view.textOrigin.x + 10.2 * view.characterWidth, y: row)) == at(0, 40010))
        #expect(view.position(at: NSPoint(x: view.textOrigin.x + 10.8 * view.characterWidth, y: row)) == at(0, 40011))
        // And the line after it is still a line.
        view.scrollOffset.x = 0
        let next = NSPoint(x: view.textOrigin.x + 2.2 * view.characterWidth, y: row + view.lineHeight)
        #expect(view.position(at: next) == at(1, 2))
    }

    @Test("A click and a caret agree, all along the line")
    func roundTrip() throws {
        let view = try editor(long)
        for column in [0, 1023, 1024, 1025, 16383, 16384, 30000, 59999, 60000] as [UInt64] {
            try place(view, 0, column)
            let caret = view.caretRect()
            #expect(view.position(at: NSPoint(x: caret.minX + 1, y: caret.midY)) == at(0, column), "column \(column)")
        }
    }

    @Test("The end of a long line can be reached and typed at")
    func typingAtTheEnd() throws {
        let view = try editor(long + "\nnext")
        command(view, "moveToEndOfParagraph:")
        #expect(view.caret == at(0, 60000))
        #expect(view.caretRect().maxX <= view.bounds.width)
        view.insertText("END", replacementRange: noRange)
        #expect(view.caret == at(0, 60003))
        #expect(try text(view) == long + "END\nnext")
    }

    @Test("And the middle typed into")
    func typingInTheMiddle() throws {
        let view = try editor(long)
        try place(view, 0, 30000)
        view.insertText("mid", replacementRange: noRange)
        #expect(view.caret == at(0, 30003))
        let around = try view.document.text(in: TextRange(start: 29995, end: 30008))
        #expect(around == "56789mid01234")
    }

    @Test("The view scrolls sideways as far as the line goes")
    func sidewaysLimit() throws {
        let view = try editor(long + "\nnext")
        _ = try rendered(view)
        view.scrollOffset.x = CGFloat.greatestFiniteMagnitude
        let most = view.scrollOffset.x
        #expect(most > 59000 * view.characterWidth)
        #expect(most < 60100 * view.characterWidth)
    }

    @Test("A selection on a long line is drawn where it is")
    func selection() throws {
        let view = try editor(long + "\nnext")
        // Ten columns selected, then twenty, ending at the same caret:
        // the difference is the ten columns before the first ten.
        try view.document.setCursors([TextCursor(anchor: at(0, 50010), head: at(0, 50020))])
        view.documentDidChangeElsewhere()
        let ten = try rendered(view)
        let caret = view.caretRect()
        try view.document.setCursors([TextCursor(anchor: at(0, 50000), head: at(0, 50020))])
        view.documentDidChangeElsewhere()
        let twenty = try rendered(view)
        // A thin strip above the letters.
        func strip(from: CGFloat, to: CGFloat) -> NSRect {
            NSRect(
                x: caret.minX + from * view.characterWidth, y: view.textOrigin.y, width: (to - from) * view.characterWidth,
                height: 3
            )
        }
        #expect(differingPixels(ten, twenty, in: strip(from: -19, to: -11)) > 10)
        #expect(differingPixels(ten, twenty, in: strip(from: -9, to: -1)) == 0, "selected in both")
        #expect(differingPixels(ten, twenty, in: strip(from: -30, to: -21)) == 0, "selected in neither")
    }

    @Test("A long line of characters that are not one unit each keeps them whole")
    func wideCharacters() throws {
        // Nine digits and an emoji, over and over: eleven columns each,
        // the emoji the last two. The emoji at columns 10239 and 10240
        // lies across where a slice of 1024 columns would start.
        let unit = "012345678\u{1F600}"
        let view = try editor(String(repeating: unit, count: 3000))
        for column in [1023, 10239, 10241, 16500] as [UInt64] {
            try place(view, 0, column)
            #expect(view.caret == at(0, column))
            let caret = view.caretRect()
            #expect(view.position(at: NSPoint(x: caret.minX + 1, y: caret.midY)) == at(0, column), "column \(column)")
        }
        // Either side of that emoji is two columns and one emoji apart.
        try place(view, 0, 10239)
        let before = view.caretRect().minX + view.scrollOffset.x
        try place(view, 0, 10241)
        let after = view.caretRect().minX + view.scrollOffset.x
        #expect(after > before + view.characterWidth && after < before + 3 * view.characterWidth)
        command(view, "moveToEndOfParagraph:")
        #expect(view.caret == at(0, 33000))
    }

    // MARK: Wrapped

    @Test("Wrapped, a long line takes a row for every row of columns, and the lines after it follow")
    func wrappedRows() throws {
        let view = try wrapped(long + "\nnext")
        try place(view, 0, 0)
        let first = view.caretRect()
        #expect(first.minX == view.textOrigin.x)
        try place(view, 0, 20)
        let second = view.caretRect()
        #expect(abs(second.minY - first.minY - view.lineHeight) < 0.01, "the second row")
        #expect(abs(second.minX - first.minX) < 0.01)
        try place(view, 0, 45)
        let third = view.caretRect()
        #expect(abs(third.minY - first.minY - 2 * view.lineHeight) < 0.01)
        #expect(abs(third.minX - first.minX - 5 * view.characterWidth) < 0.5)

        // Three thousand rows, then the next line.
        command(view, "moveToEndOfDocument:")
        #expect(view.caret == at(1, 4))
        let top = NSPoint(x: view.textOrigin.x + 2.2 * view.characterWidth, y: view.caretRect().midY - view.lineHeight)
        #expect(view.position(at: top) == at(0, 59982), "the row above it is the long line's last")
    }

    @Test("Wrapped, a click lands on the row and column it is on")
    func wrappedHitTesting() throws {
        let view = try wrapped(long + "\nnext")
        try place(view, 0, 30000)
        let caret = view.caretRect()
        #expect(caret.minY >= 0 && caret.maxY <= view.bounds.height)
        func point(rows: CGFloat, columns: CGFloat) -> NSPoint {
            NSPoint(x: view.textOrigin.x + columns * view.characterWidth, y: caret.midY + rows * view.lineHeight)
        }
        #expect(view.position(at: point(rows: 0, columns: 0.2)) == at(0, 30000))
        #expect(view.position(at: point(rows: 0, columns: 7.2)) == at(0, 30007))
        #expect(view.position(at: point(rows: 1, columns: 7.2)) == at(0, 30027))
        #expect(view.position(at: point(rows: -2, columns: 7.2)) == at(0, 29967))
        #expect(view.position(at: point(rows: 0, columns: 25)) == at(0, 30019), "past the row's end: its last place")
    }

    @Test("Wrapped, the caret moves by the long line's rows")
    func wrappedMoving() throws {
        let view = try wrapped(long + "\nnext")
        try place(view, 0, 30003)
        command(view, "moveDown:")
        #expect(view.caret == at(0, 30023))
        command(view, "moveUp:", "moveUp:")
        #expect(view.caret == at(0, 29983))
        command(view, "moveToEndOfLine:")
        #expect(view.caret == at(0, 29999))
        command(view, "moveToBeginningOfLine:")
        #expect(view.caret == at(0, 29980))
        command(view, "moveToEndOfParagraph:")
        #expect(view.caret == at(0, 60000))
        command(view, "moveDown:")
        #expect(view.caret == at(1, 4), "from the last row, the next line, as far along as it goes")
    }

    @Test("Wrapped, the rows are drawn")
    func wrappedDrawing() throws {
        let blank = try rendered(wrapped(""))
        let view = try wrapped(long + "\nnext")
        try place(view, 0, 30000)
        // Away from the bottom edge, so the row after the caret's is in view.
        view.scroll(by: CGPoint(x: 0, y: 5 * view.lineHeight))
        let caret = view.caretRect()
        let drawn = try rendered(view)
        for rows in [-1, 0, 1] as [CGFloat] {
            let row = NSRect(
                x: view.textOrigin.x + view.characterWidth, y: caret.minY + rows * view.lineHeight,
                width: 18 * view.characterWidth, height: view.lineHeight
            )
            #expect(differingPixels(blank, drawn, in: row) > 20, "the row \(rows) from the caret's")
        }
    }

    @Test("Wrapped, text typed into a long line goes in and the caret stays with it")
    func wrappedTyping() throws {
        let view = try wrapped(long)
        try place(view, 0, 30000)
        view.insertText("mid", replacementRange: noRange)
        #expect(view.caret == at(0, 30003))
        #expect(try view.document.text(in: TextRange(start: 29995, end: 30008)) == "56789mid01234")
        let caret = view.caretRect()
        #expect(abs(caret.minX - view.textOrigin.x - 3 * view.characterWidth) < 0.5)
    }

    @Test("Wrapped, there is a scroll bar for a long line's rows")
    func wrappedScrollBar() throws {
        let view = try wrapped(long)
        let top = try #require(view.scrollThumbRect())
        #expect(top.minY < 6)
        try place(view, 0, 30000)
        let middle = try #require(view.scrollThumbRect())
        #expect(abs(middle.midY - view.bounds.midY) < 12, "half way along the line is half way down")
        command(view, "moveToEndOfDocument:")
        let bottom = try #require(view.scrollThumbRect())
        #expect(bottom.maxY > view.bounds.height - 6)
    }
}
