import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// What is being looked for, and what has been pinned, picked out in
/// the text on screen: each in its own color, behind the letters. These
/// look at the pixels.
@MainActor
@Suite("Found marks")
struct FoundMarkTests {
    /// A theme in which what is found is pure red and the first pin
    /// pure green, on black, with white text.
    private func theme() -> EditorTheme {
        var theme = EditorTheme.standard
        theme.background = .black
        theme.text = .white
        theme.currentLine = .clear
        theme.caret = .white
        theme.syntax = Array(repeating: NSColor.white, count: SyntaxRole.allCases.count)
        theme.bracketMark = .clear
        theme.foundMark = NSColor(srgbRed: 1, green: 0, blue: 0, alpha: 1)
        theme.pinMarks = [NSColor(srgbRed: 0, green: 1, blue: 0, alpha: 1)]
        return theme
    }

    private func editor(_ text: String, size: NSSize = NSSize(width: 800, height: 300)) throws -> EditorView {
        let document = try EditorDocument.untitled(in: EngineSession(), text: text + "\n\n")
        try document.move(.documentEnd)
        let view = EditorView(document: document, theme: theme(), pasteboard: NSPasteboard(name: .init("drift-found-\(UUID().uuidString)")))
        view.frame = NSRect(origin: .zero, size: size)
        let window = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: true)
        window.contentView = view
        view.documentDidChangeElsewhere()
        return view
    }

    private func rendered(_ view: EditorView) throws -> NSBitmapImageRep {
        let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: bitmap)
        return bitmap
    }

    /// How many pixels of `area` are plainly red, and how many plainly
    /// green. The bitmap is in the display's color space, so a pixel is
    /// judged by which color leads.
    private func tally(_ image: NSBitmapImageRep, in area: NSRect) -> (red: Int, green: Int) {
        var (red, green) = (0, 0)
        let scale = CGFloat(image.pixelsWide) / image.size.width
        for y in Int(area.minY * scale)..<Int(area.maxY * scale) {
            for x in Int(area.minX * scale)..<Int(area.maxX * scale) {
                guard let color = image.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
                let (r, g, b) = (color.redComponent, color.greenComponent, color.blueComponent)
                if r > 0.6, r > g + 0.3, r > b + 0.3 { red += 1 }
                if g > 0.6, g > r + 0.3, g > b + 0.3 { green += 1 }
            }
        }
        return (red, green)
    }

    private func area(_ view: EditorView, row: Int = 0, columns: Range<Int>) -> NSRect {
        NSRect(
            x: view.textOrigin.x + CGFloat(columns.lowerBound) * view.characterWidth,
            y: view.textOrigin.y + CGFloat(row) * view.lineHeight,
            width: CGFloat(columns.count) * view.characterWidth, height: view.lineHeight
        )
    }

    @Test("What is being looked for is picked out wherever it is")
    func found() throws {
        let view = try editor("a needle and a needle")
        try view.document.session.setHighlight(SearchQuery(pattern: "needle"), slot: 0)
        let image = try rendered(view)
        #expect(tally(image, in: area(view, columns: 2..<8)).red > 60)
        #expect(tally(image, in: area(view, columns: 15..<21)).red > 60)
        #expect(tally(image, in: area(view, columns: 9..<14)).red == 0, "and nothing between")
        try view.document.session.clearHighlight(slot: 0)
        #expect(tally(try rendered(view), in: area(view, columns: 0..<22)).red == 0)
    }

    @Test("A pin has a color of its own, and is there with what is being looked for")
    func pinned() throws {
        let view = try editor("alpha beta")
        try view.document.session.setHighlight(SearchQuery(pattern: "alpha"), slot: 0)
        try view.document.session.setHighlight(SearchQuery(pattern: "beta"), slot: 1)
        let image = try rendered(view)
        let first = tally(image, in: area(view, columns: 0..<5))
        let second = tally(image, in: area(view, columns: 6..<10))
        #expect(first.red > 50 && first.green == 0)
        #expect(second.green > 40 && second.red == 0)
    }

    @Test("A pin past the colors there are takes them round again")
    func manyPins() throws {
        let view = try editor("alpha")
        try view.document.session.setHighlight(SearchQuery(pattern: "alpha"), slot: 2)
        // The theme here has one pin color: the second pin is drawn in it.
        #expect(tally(try rendered(view), in: area(view, columns: 0..<5)).green > 50)
    }

    @Test("Wrapped rows are marked on each row the match is on")
    func wrapped() throws {
        let view = try editor("word word word word word word word word needle", size: NSSize(width: 260, height: 300))
        view.wrapsLines = true
        try view.document.session.setHighlight(SearchQuery(pattern: "needle"), slot: 0)
        let image = try rendered(view)
        let later = NSRect(x: view.textOrigin.x, y: view.textOrigin.y + view.lineHeight, width: 200, height: view.lineHeight * 3)
        #expect(tally(image, in: later).red > 60, "the match, on a later row")
        #expect(tally(image, in: area(view, columns: 0..<20)).red == 0)
    }

    @Test("What a find is kept to is shaded, under what is found in it")
    func kept() throws {
        let view = try editor("alpha beta gamma delta")
        var theme = theme()
        theme.keptMark = NSColor(srgbRed: 0, green: 1, blue: 0, alpha: 1)
        theme.pinMarks = []
        view.theme = theme
        try view.document.setSelection(TextRange(start: 6, end: 16))
        try view.document.keepFind(toSelection: true)
        try view.document.move(.documentEnd)
        try view.document.session.setHighlight(SearchQuery(pattern: "gamma"), slot: 0, within: view.document.id)
        view.documentDidChangeElsewhere()
        let image = try rendered(view)
        // "beta " is shaded and nothing more; "gamma" is found, on top.
        #expect(tally(image, in: area(view, columns: 6..<11)).green > 20)
        #expect(tally(image, in: area(view, columns: 6..<11)).red == 0)
        #expect(tally(image, in: area(view, columns: 11..<16)).red > 20)
        #expect(tally(image, in: area(view, columns: 0..<5)) == (0, 0))
        #expect(tally(image, in: area(view, columns: 17..<22)) == (0, 0))
        try view.document.keepFind(toSelection: false)
        view.documentDidChangeElsewhere()
        #expect(tally(try rendered(view), in: area(view, columns: 6..<11)) == (0, 0))
    }
}
