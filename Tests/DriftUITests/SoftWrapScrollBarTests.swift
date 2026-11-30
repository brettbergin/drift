import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The scroll bar of wrapped text. Its thumb shows where you are in the
/// rows, not in the lines: a paragraph of thirty rows moves it thirty
/// times as far as a line of one.
@MainActor
@Suite("Soft wrap: the scroll bar")
struct SoftWrapScrollBarTests {
    private let noRange = NSRange(location: NSNotFound, length: 0)
    /// The space left above and below the thumb's track.
    private let inset: CGFloat = 2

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

    /// A wrapping view on `text`, 300 points tall, with rows of twenty
    /// characters.
    private func wrapped(_ text: String) throws -> EditorView {
        let probe = try editor(text, size: NSSize(width: 800, height: 300))
        probe.wrapsLines = true
        let beside = probe.bounds.width - probe.wrapWidth
        let view = try editor(text, size: NSSize(width: beside + 20.5 * probe.characterWidth, height: 300))
        view.wrapsLines = true
        return view
    }

    /// One line of thirty rows, then thirty lines of one row: sixty rows
    /// in thirty-one lines.
    private var paragraphThenLines: String {
        String(repeating: "x", count: 600) + "\n" + (1...30).map { "line \($0)" }.joined(separator: "\n")
    }

    private func track(_ view: EditorView) -> CGFloat {
        view.bounds.height - 2 * inset
    }

    /// How far down its track the thumb is: 0 at the top, 1 at the bottom.
    private func travel(_ view: EditorView) throws -> Double {
        let thumb = try #require(view.scrollThumbRect())
        return Double((thumb.minY - inset) / (track(view) - thumb.height))
    }

    /// The space above the first row, and the height of the view, in rows.
    private func margin(_ view: EditorView) -> Double { Double(view.textOrigin.y / view.lineHeight) }
    private func viewRows(_ view: EditorView) -> Double { Double(view.bounds.height / view.lineHeight) }

    private func mouse(_ view: EditorView, _ type: NSEvent.EventType, at point: NSPoint) throws {
        let window = try #require(view.window)
        let event = try #require(NSEvent.mouseEvent(
            with: type, location: view.convert(point, to: nil), modifierFlags: [], timestamp: 0,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
        ))
        switch type {
        case .leftMouseDown: view.mouseDown(with: event)
        case .leftMouseDragged: view.mouseDragged(with: event)
        default: view.mouseUp(with: event)
        }
    }

    @Test("The thumb is where the rows are, not where the lines are")
    func byRows() throws {
        let view = try wrapped(paragraphThenLines)
        // The second line at the top: one line of thirty-one is above,
        // and thirty rows of sixty.
        view.scrollOffset.y = view.textOrigin.y + view.lineHeight
        try #require(view.position(at: NSPoint(x: view.textOrigin.x + 2, y: 1)) == TextPosition(line: 1, column: 0))
        let expected = (margin(view) + 30) / (60 + 2 * margin(view) - viewRows(view))
        let found = try travel(view)
        #expect(abs(found - expected) < 0.02, "\(found) for \(expected)")
        #expect(found > 0.5, "by lines it would be near the top")
    }

    @Test("At the start it is at the top, and at the end at the bottom")
    func ends() throws {
        let view = try wrapped(paragraphThenLines)
        #expect(try abs(travel(view)) < 0.001)
        view.scrollOffset.y = CGFloat.greatestFiniteMagnitude
        #expect(try abs(travel(view) - 1) < 0.001)
    }

    @Test("It is as long as the view is of all the rows")
    func length() throws {
        let view = try wrapped(paragraphThenLines)
        let thumb = try #require(view.scrollThumbRect())
        let expected = track(view) * CGFloat(viewRows(view) / (60 + 2 * margin(view)))
        #expect(abs(thumb.height - expected) < 2, "\(thumb.height) for \(expected)")
        view.scrollOffset.y = CGFloat.greatestFiniteMagnitude
        #expect(view.scrollThumbRect()?.height == thumb.height, "wherever the text is scrolled to")
    }

    @Test("Each row scrolled moves it as far as any other, through a long line and through short ones")
    func evenSteps() throws {
        let view = try wrapped(paragraphThenLines)
        var places = [try #require(view.scrollThumbRect()).minY]
        for _ in 0..<40 {
            view.scroll(by: CGPoint(x: 0, y: view.lineHeight))
            places.append(try #require(view.scrollThumbRect()).minY)
        }
        let steps = zip(places.dropFirst(), places).map { $0 - $1 }
        let smallest = try #require(steps.min())
        let largest = try #require(steps.max())
        #expect(smallest > 0)
        #expect(largest - smallest < 0.1 * largest, "from \(smallest) to \(largest) a row")
    }

    @Test("Dragging it half way down goes half way through the rows")
    func dragging() throws {
        let view = try wrapped(paragraphThenLines)
        let thumb = try #require(view.scrollThumbRect())
        try mouse(view, .leftMouseDown, at: NSPoint(x: thumb.midX, y: thumb.midY))
        try mouse(view, .leftMouseDragged, at: NSPoint(x: thumb.midX, y: view.bounds.midY))
        try mouse(view, .leftMouseUp, at: NSPoint(x: thumb.midX, y: view.bounds.midY))
        #expect(try abs(travel(view) - 0.5) < 0.01)

        // Half of the rows that can be scrolled past, which is still
        // inside the paragraph: by lines it would be line 15.
        let top = view.position(at: NSPoint(x: view.textOrigin.x + 2, y: 1))
        let rows = 0.5 * (60 + 2 * margin(view) - viewRows(view)) - margin(view)
        #expect(top.line == 0)
        #expect(abs(Double(top.column) / 20 - rows) < 1.5, "row \(top.column / 20) for \(rows)")
    }

    @Test("A press in the track brings the thumb there, by rows")
    func pressInTheTrack() throws {
        let view = try wrapped(paragraphThenLines)
        let thumb = try #require(view.scrollThumbRect())
        let pressed = NSPoint(x: thumb.midX, y: inset + track(view) * 0.75)
        try mouse(view, .leftMouseDown, at: pressed)
        try mouse(view, .leftMouseUp, at: pressed)
        let moved = try #require(view.scrollThumbRect())
        #expect(abs(moved.midY - pressed.y) < 1)
        // Past the paragraph's thirty rows, among the short lines.
        #expect(view.position(at: NSPoint(x: view.textOrigin.x + 2, y: 1)).line > 0)
    }

    @Test("After an edit the estimate is brought up to date, and the thumb with it")
    func afterAnEdit() throws {
        let view = try wrapped((1...10).map { "line \($0)" }.joined(separator: "\n"))
        #expect(view.scrollThumbRect() == nil, "ten rows fit")

        // The first line becomes thirty rows.
        view.insertText(String(repeating: "x", count: 594), replacementRange: noRange)
        #expect(view.scrollThumbRect() != nil, "there is something to scroll at once")
        view.refreshRowEstimate()
        let thumb = try #require(view.scrollThumbRect())
        let expected = track(view) * CGFloat(viewRows(view) / (39 + 2 * margin(view)))
        #expect(abs(thumb.height - expected) < 2, "\(thumb.height) for \(expected)")
    }

    @Test("The thumb catches up by itself a moment after the typing stops")
    func catchesUp() throws {
        let view = try wrapped((1...10).map { "line \($0)" }.joined(separator: "\n"))
        #expect(view.scrollThumbRect() == nil)
        view.insertText(String(repeating: "x", count: 594), replacementRange: noRange)
        _ = view.scrollThumbRect()

        RunLoop.current.run(until: Date().addingTimeInterval(0.6))
        let thumb = try #require(view.scrollThumbRect())
        let expected = track(view) * CGFloat(viewRows(view) / (39 + 2 * margin(view)))
        #expect(abs(thumb.height - expected) < 2, "\(thumb.height) for \(expected)")
    }

    @Test("A new width is a new estimate")
    func resized() throws {
        let view = try wrapped(paragraphThenLines)
        let narrow = try #require(view.scrollThumbRect())
        // Twice the columns: the paragraph is fifteen rows.
        view.setFrameSize(NSSize(width: view.bounds.width + 20 * view.characterWidth, height: 300))
        view.refreshRowEstimate()
        let wide = try #require(view.scrollThumbRect())
        let expected = track(view) * CGFloat(viewRows(view) / (45 + 2 * margin(view)))
        #expect(abs(wide.height - expected) < 2, "\(wide.height) for \(expected)")
        #expect(wide.height > narrow.height)
    }

    @Test("A very long file is estimated in blocks of lines, and the thumb still spans it")
    func manyLines() throws {
        // More lines than the estimate has room for one by one.
        let lines = 70000
        let view = try wrapped(Array(repeating: "x", count: lines).joined(separator: "\n"))
        #expect(try abs(travel(view)) < 0.001)
        view.scrollOffset.y = view.textOrigin.y + CGFloat(lines / 2) * view.lineHeight
        #expect(try abs(travel(view) - 0.5) < 0.01)
        view.scrollOffset.y = CGFloat.greatestFiniteMagnitude
        #expect(try abs(travel(view) - 1) < 0.001)
    }

    @Test("Unwrapped text has the scroll bar it had")
    func unwrapped() throws {
        let view = try editor(paragraphThenLines, size: NSSize(width: 400, height: 300))
        view.scrollOffset.y = view.textOrigin.y + view.lineHeight
        let thumb = try #require(view.scrollThumbRect())
        // One line of thirty-one, less what the view shows.
        let expected = Double(view.scrollOffset.y / (view.textOrigin.y * 2 + 31 * view.lineHeight - 300))
        #expect(abs(Double((thumb.minY - inset) / (track(view) - thumb.height)) - expected) < 0.01)
    }
}
