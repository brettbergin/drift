import AppKit
import CDrift
import DriftCore
import Testing
@testable import DriftUI

/// Folding in the editor view: lines put away take no room, the lines
/// after them move up, clicks and the caret go by what is in view, and
/// a mark in the margin says where a fold is and takes clicks.
@MainActor
@Suite("Folding")
struct FoldingTests {
    /// Lines: 0 `class A:`, 1 `def f`, 2 and 3 its body, 4 blank, 5
    /// `def g`, 6 its body, 7 blank, 8 `y = 3`, 9 `z = 4`.
    private let source = """
    class A:
        def f(self):
            x = 1
            return x

        def g(self):
            pass

    y = 3
    z = 4
    """

    private func theme() -> EditorTheme {
        var theme = EditorTheme.standard
        theme.background = .black
        theme.text = .white
        theme.currentLine = .clear
        theme.caret = .white
        theme.lineNumber = .clear
        theme.currentLineNumber = .clear
        theme.syntax = Array(repeating: NSColor.white, count: SyntaxRole.allCases.count)
        theme.bracketMark = .clear
        return theme
    }

    private func editor(_ text: String, size: NSSize = NSSize(width: 800, height: 400)) throws -> EditorView {
        let document = try EditorDocument.untitled(in: EngineSession(), text: text)
        let view = EditorView(
            document: document, theme: theme(), pasteboard: NSPasteboard(name: .init("drift-fold-\(UUID().uuidString)"))
        )
        view.frame = NSRect(origin: .zero, size: size)
        let window = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: true)
        window.contentView = view
        window.makeFirstResponder(view)
        view.documentDidChangeElsewhere()
        return view
    }

    /// The middle of the character cell on row `row` (counting the rows
    /// in view from the top of the text) at `column`.
    private func point(_ view: EditorView, row: Int, column: Double = 0.5) -> NSPoint {
        NSPoint(
            x: view.textOrigin.x + CGFloat(column) * view.characterWidth,
            y: view.textOrigin.y + (CGFloat(row) + 0.5) * view.lineHeight - view.scrollOffset.y
        )
    }

    /// A point in the margin of row `row`, where its fold mark is.
    private func margin(_ view: EditorView, row: Int) -> NSPoint {
        NSPoint(x: view.foldMarkFrame(row: row).midX, y: point(view, row: row).y)
    }

    private func click(_ view: EditorView, at point: NSPoint) throws {
        let window = try #require(view.window)
        let event = try #require(NSEvent.mouseEvent(
            with: .leftMouseDown, location: view.convert(point, to: nil), modifierFlags: [], timestamp: 0,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
        ))
        view.mouseDown(with: event)
    }

    private func place(_ view: EditorView, _ line: UInt64, _ column: UInt64) throws {
        try view.document.setCursor(TextPosition(line: line, column: column))
        view.documentDidChangeElsewhere()
    }

    private func hidden(_ view: EditorView) -> [ClosedRange<UInt64>] {
        view.document.state?.folds.hidden ?? []
    }

    private func rendered(_ view: EditorView) throws -> NSBitmapImageRep {
        let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: bitmap)
        return bitmap
    }

    /// How many pixels of `area` are lit: anything that is not the
    /// black the view is filled with.
    private func lit(_ image: NSBitmapImageRep, in area: NSRect) -> Int {
        var count = 0
        let scale = CGFloat(image.pixelsWide) / image.size.width
        for y in Int(area.minY * scale)..<Int(area.maxY * scale) {
            for x in Int(area.minX * scale)..<Int(area.maxX * scale) {
                guard let color = image.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
                if color.redComponent + color.greenComponent + color.blueComponent > 0.6 { count += 1 }
            }
        }
        return count
    }

    /// The part of row `row` where text is drawn from `column` on.
    private func textArea(_ view: EditorView, row: Int, from column: Int, count: Int) -> NSRect {
        NSRect(
            x: view.textOrigin.x + CGFloat(column) * view.characterWidth,
            y: view.textOrigin.y + CGFloat(row) * view.lineHeight,
            width: CGFloat(count) * view.characterWidth, height: view.lineHeight
        )
    }

    // MARK: Rows

    @Test("Folded lines take no room: the lines after them are on the rows they left")
    func rows() throws {
        let view = try editor(source)
        #expect(view.position(at: point(view, row: 2)).line == 2)
        try view.document.fold(at: 1)
        view.documentDidChangeElsewhere()
        #expect(view.position(at: point(view, row: 1)).line == 1)
        #expect(view.position(at: point(view, row: 2)).line == 4)
        #expect(view.position(at: point(view, row: 3, column: 6.2)) == TextPosition(line: 5, column: 6))
        #expect(view.position(at: point(view, row: 40)).line == 9, "below the text is its last line")
        try place(view, 5, 4)
        #expect(view.caretRect().minY == view.textOrigin.y + 3 * view.lineHeight)
        #expect(hidden(view) == [2...3], "none of which opens the fold")
    }

    @Test("A click on a row goes to the line that is on it")
    func clicking() throws {
        let view = try editor(source)
        try view.document.fold(at: 1)
        view.documentDidChangeElsewhere()
        try click(view, at: point(view, row: 3, column: 8))
        #expect(view.caret == TextPosition(line: 5, column: 8))
        #expect(hidden(view) == [2...3])
    }

    @Test("What is drawn on a row is the line that is on it")
    func drawing() throws {
        let view = try editor(source)
        // Row 2 is `        x = 1`: nothing in its first eight columns.
        #expect(lit(try rendered(view), in: textArea(view, row: 2, from: 0, count: 8)) == 0)
        try view.document.fold(at: 0)
        view.documentDidChangeElsewhere()
        // Folded under line 0, row 2 is `y = 3`.
        let image = try rendered(view)
        #expect(lit(image, in: textArea(view, row: 2, from: 0, count: 5)) > 20)
        #expect(lit(image, in: textArea(view, row: 4, from: 0, count: 40)) == 0, "and the text ends after `z = 4`")
    }

    // MARK: Commands

    @Test("Fold puts away what the caret is in and Unfold brings it back")
    func commands() throws {
        let view = try editor(source)
        try place(view, 3, 9)
        view.fold(nil)
        #expect(hidden(view) == [2...3])
        #expect(view.caret == TextPosition(line: 1, column: 16))
        view.unfold(nil)
        #expect(hidden(view).isEmpty)
        view.foldAll(nil)
        #expect(hidden(view) == [1...6])
        #expect(view.caret.line == 0)
        view.unfoldAll(nil)
        #expect(hidden(view).isEmpty)
    }

    @Test("The arrows step over what is folded and leave it folded")
    func arrows() throws {
        let view = try editor(source)
        try view.document.fold(at: 1)
        try place(view, 1, 16)
        view.doCommand(by: #selector(NSResponder.moveDown(_:)))
        #expect(view.caret == TextPosition(line: 4, column: 0))
        view.doCommand(by: #selector(NSResponder.moveUp(_:)))
        #expect(view.caret == TextPosition(line: 1, column: 16))
        view.doCommand(by: #selector(NSResponder.moveRight(_:)))
        #expect(view.caret == TextPosition(line: 4, column: 0))
        #expect(hidden(view) == [2...3])
    }

    @Test("Typing where a find or a click has opened a fold shows what is typed")
    func opening() throws {
        let view = try editor(source)
        try view.document.fold(at: 1)
        try place(view, 2, 8)
        #expect(hidden(view).isEmpty, "a caret put inside opens the fold")
        #expect(view.caretRect().minY == view.textOrigin.y + 2 * view.lineHeight)
    }

    // MARK: The margin

    @Test("A click on a line's mark in the margin folds what the line starts, and again unfolds it")
    func marginClicks() throws {
        let view = try editor(source)
        try place(view, 8, 0)
        try click(view, at: margin(view, row: 1))
        #expect(hidden(view) == [2...3])
        #expect(view.caret == TextPosition(line: 8, column: 0), "the caret stays where it was")
        try click(view, at: margin(view, row: 1))
        #expect(hidden(view).isEmpty)
        // A line that starts nothing: its margin is the margin it was.
        try click(view, at: margin(view, row: 2))
        #expect(hidden(view).isEmpty)
    }

    @Test("A folded line has a mark in the margin and dots after its text, pointer or no pointer")
    func marks() throws {
        let view = try editor(source)
        let mark = view.foldMarkFrame(row: 1)
        #expect(mark.maxX <= view.textOrigin.x, "the mark is in the margin")
        // After `    def f(self):`, which is sixteen columns.
        let after = textArea(view, row: 1, from: 17, count: 6)
        let before = try rendered(view)
        #expect(lit(before, in: mark) == 0, "a line that could fold shows nothing until the pointer is there")
        #expect(lit(before, in: after) == 0)
        try view.document.fold(at: 1)
        view.documentDidChangeElsewhere()
        let folded = try rendered(view)
        #expect(lit(folded, in: mark) > 4)
        #expect(lit(folded, in: after) > 4)
        #expect(lit(folded, in: view.foldMarkFrame(row: 0)) == 0, "and a line that is not folded still shows nothing")
    }

    @Test("With the pointer in the margin, every line that could fold shows its mark")
    func hover() throws {
        let view = try editor(source)
        view.isPointerInMargin = true
        let image = try rendered(view)
        #expect(lit(image, in: view.foldMarkFrame(row: 0)) > 4)
        #expect(lit(image, in: view.foldMarkFrame(row: 1)) > 4)
        #expect(lit(image, in: view.foldMarkFrame(row: 2)) == 0)
        #expect(lit(image, in: view.foldMarkFrame(row: 5)) > 4)
    }

    @Test("A click on the dots after a folded line unfolds it")
    func dots() throws {
        let view = try editor(source)
        try view.document.fold(at: 1)
        try place(view, 8, 0)
        _ = try rendered(view)
        let dots = try #require(view.foldDotsFrame(row: 1))
        try click(view, at: NSPoint(x: dots.midX, y: dots.midY))
        #expect(hidden(view).isEmpty)
        #expect(view.foldDotsFrame(row: 1) == nil)
    }

    // MARK: Scrolling

    @Test("The scroll bar goes by the lines in view")
    func scrollBar() throws {
        var text = "start:\n"
        for number in 0..<60 { text += "    line \(number)\n" }
        text += "end"
        let view = try editor(text, size: NSSize(width: 800, height: 300))
        #expect(view.scrollThumbRect() != nil, "sixty-two lines do not fit")
        try view.document.fold(at: 0)
        view.documentDidChangeElsewhere()
        #expect(view.scrollThumbRect() == nil, "two do")
        #expect(view.scrollOffset.y == 0)
    }

    @Test("Folding above what is on screen leaves what is on screen where it is")
    func foldingAbove() throws {
        var text = ""
        for block in 0..<20 {
            text += "block \(block):\n"
            for number in 0..<9 { text += "    line \(number)\n" }
        }
        let view = try editor(text, size: NSSize(width: 800, height: 300))
        // Line 120 at the top.
        view.scrollOffset = CGPoint(x: 0, y: 120 * view.lineHeight)
        let top = NSPoint(x: view.textOrigin.x + 4, y: view.textOrigin.y + view.lineHeight / 2)
        let before = view.position(at: top).line
        #expect(before >= 119 && before <= 121)
        // Not through this pane's own typing or caret, which would
        // bring the caret into view.
        try view.document.fold(at: 10)
        view.documentChangedInAnotherView()
        #expect(view.position(at: top).line == before)
        try view.document.unfoldAll()
        view.documentChangedInAnotherView()
        #expect(view.position(at: top).line == before)
    }

    // MARK: Wrapped

    @Test("Wrapped, folded lines take no rows either")
    func wrapped() throws {
        let view = try editor(source)
        view.wrapsLines = true
        try view.document.fold(at: 1)
        view.documentDidChangeElsewhere()
        #expect(view.position(at: point(view, row: 2)).line == 4)
        #expect(view.position(at: point(view, row: 3, column: 6.2)) == TextPosition(line: 5, column: 6))
        try place(view, 5, 4)
        #expect(view.caretRect().minY == view.textOrigin.y + 3 * view.lineHeight)
        try click(view, at: point(view, row: 6, column: 2))
        #expect(view.caret == TextPosition(line: 8, column: 2))
        #expect(hidden(view) == [2...3])
        // And what is drawn there is that line.
        let image = try rendered(view)
        #expect(lit(image, in: textArea(view, row: 2, from: 0, count: 40)) == 0, "row 2 is the blank line 4")
        #expect(lit(image, in: textArea(view, row: 3, from: 4, count: 3)) > 10, "row 3 is `def g`")
    }

    @Test("Wrapped, a line of several rows after a fold has all of its rows")
    func wrappedLongLine() throws {
        // Forty-five characters at twenty to a row: rows of 20, 20, 5.
        let text = "head:\n    a\n    b\n" + String(repeating: "x", count: 45) + "\ntail"
        let probe = try editor(text)
        probe.wrapsLines = true
        let beside = probe.bounds.width - probe.wrapWidth
        let view = try editor(text, size: NSSize(width: beside + 20.5 * probe.characterWidth, height: 400))
        view.wrapsLines = true
        try view.document.fold(at: 0)
        view.documentDidChangeElsewhere()
        // Row 0 is `head:`, rows 1 to 3 the long line, row 4 `tail`.
        #expect(view.position(at: point(view, row: 1, column: 2.2)) == TextPosition(line: 3, column: 2))
        #expect(view.position(at: point(view, row: 3, column: 2.2)) == TextPosition(line: 3, column: 42))
        #expect(view.position(at: point(view, row: 4, column: 2.2)) == TextPosition(line: 4, column: 2))
        try place(view, 4, 0)
        #expect(view.caretRect().minY == view.textOrigin.y + 4 * view.lineHeight)
        // Up from `tail` is the long line's last row, and three more is
        // the line the fold starts on.
        view.doCommand(by: #selector(NSResponder.moveUp(_:)))
        #expect(view.caret == TextPosition(line: 3, column: 40))
        view.doCommand(by: #selector(NSResponder.moveUp(_:)))
        view.doCommand(by: #selector(NSResponder.moveUp(_:)))
        view.doCommand(by: #selector(NSResponder.moveUp(_:)))
        #expect(view.caret.line == 0)
        #expect(hidden(view) == [1...2])
    }

    @Test("Wrapped, the arrows step over what is folded and leave it folded")
    func wrappedArrows() throws {
        let view = try editor(source)
        view.wrapsLines = true
        try view.document.fold(at: 1)
        try place(view, 1, 16)
        view.doCommand(by: #selector(NSResponder.moveDown(_:)))
        #expect(view.caret.line == 4)
        view.doCommand(by: #selector(NSResponder.moveDown(_:)))
        #expect(view.caret.line == 5)
        view.doCommand(by: #selector(NSResponder.moveUp(_:)))
        view.doCommand(by: #selector(NSResponder.moveUp(_:)))
        #expect(view.caret.line == 1)
        #expect(hidden(view) == [2...3])
    }

    @Test("Wrapped, the margin's marks take clicks too")
    func wrappedMargin() throws {
        let view = try editor(source)
        view.wrapsLines = true
        try click(view, at: margin(view, row: 5))
        #expect(hidden(view) == [6...6])
        try click(view, at: margin(view, row: 5))
        #expect(hidden(view).isEmpty)
    }

    // MARK: Panes

    @Test("Each pane folds for itself")
    func panes() throws {
        _ = NSApplication.shared
        let controller = EditorWindowController(
            document: try EditorDocument.untitled(in: EngineSession(), text: source), contentSize: NSSize(width: 900, height: 500)
        )
        controller.grid.animation = .off
        controller.askToSave = { info in
            Issue.record("asked about \(info.name), which no test said to expect")
            return .cancel
        }
        controller.window?.layoutIfNeeded()
        let first = controller.editor
        let second = try #require(controller.split(toward: .right))
        controller.window?.layoutIfNeeded()
        try second.document.fold(at: 1)
        second.documentDidChangeElsewhere()
        #expect(second.position(at: point(second, row: 2)).line == 4)
        #expect(first.position(at: point(first, row: 2)).line == 2)
        #expect(first.document.state?.folds.isEmpty != false)
    }
}
