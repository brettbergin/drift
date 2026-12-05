import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// Colors on screen: a line is drawn with each stretch of it in its
/// role's color. These look at the pixels.
///
/// They need the Python pack's grammar built: `make grammars`.
@MainActor
@Suite("Syntax colors")
struct SyntaxColorTests {
    private static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    /// A theme whose colors cannot be mistaken for one another: white
    /// text on black, keywords pure red, comments pure green.
    private func theme() -> EditorTheme {
        var theme = EditorTheme.standard
        theme.background = .black
        theme.text = .white
        theme.currentLine = .clear
        theme.syntax = Array(repeating: NSColor.white, count: SyntaxRole.allCases.count)
        theme.syntax[SyntaxRole.keyword.number] = NSColor(srgbRed: 1, green: 0, blue: 0, alpha: 1)
        theme.syntax[SyntaxRole.comment.number] = NSColor(srgbRed: 0, green: 1, blue: 0, alpha: 1)
        return theme
    }

    /// A view on `text` as Python, with the caret out of the way on the
    /// last line.
    private func editor(_ text: String, size: NSSize = NSSize(width: 800, height: 300)) throws -> EditorView {
        let session = try EngineSession()
        try session.configureSyntax(
            packs: Self.root.appendingPathComponent("packs"), grammars: Self.root.appendingPathComponent("build/grammars")
        )
        let document = try EditorDocument.untitled(in: session, text: text + "\n\n")
        try document.setLanguage("python")
        try document.move(.documentEnd)
        let view = EditorView(document: document, theme: theme(), pasteboard: NSPasteboard(name: .init("drift-colors-\(UUID().uuidString)")))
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

    /// How many pixels of `area` are plainly red, plainly green, or
    /// white. The bitmap is in the display's color space, where the
    /// theme's pure red and green come back with some of the other two
    /// in them, so a pixel is judged by which color leads and by how
    /// much, not by exact values.
    private func tally(_ image: NSBitmapImageRep, in area: NSRect) -> (red: Int, green: Int, white: Int) {
        var (red, green, white) = (0, 0, 0)
        let scale = CGFloat(image.pixelsWide) / image.size.width
        for y in Int(area.minY * scale)..<Int(area.maxY * scale) {
            for x in Int(area.minX * scale)..<Int(area.maxX * scale) {
                guard let color = image.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
                let (r, g, b) = (color.redComponent, color.greenComponent, color.blueComponent)
                if r > 0.6, r > g + 0.3, r > b + 0.3 { red += 1 }
                if g > 0.6, g > r + 0.3, g > b + 0.3 { green += 1 }
                if r > 0.6, g > 0.6, b > 0.6, max(r, g, b) - min(r, g, b) < 0.2 { white += 1 }
            }
        }
        return (red, green, white)
    }

    /// The part of line `line` that columns `columns` are drawn in.
    private func area(_ view: EditorView, line: Int = 0, columns: Range<Int>) -> NSRect {
        NSRect(
            x: view.textOrigin.x + CGFloat(columns.lowerBound) * view.characterWidth,
            y: view.textOrigin.y + CGFloat(line) * view.lineHeight,
            width: CGFloat(columns.count) * view.characterWidth, height: view.lineHeight
        )
    }

    @Test("Each stretch of a line is drawn in its role's color")
    func colors() throws {
        let view = try editor("import os  # note")
        let image = try rendered(view)
        let keyword = tally(image, in: area(view, columns: 0..<6))
        #expect(keyword.red > 20, "import is a keyword")
        #expect(keyword.white == 0)
        let name = tally(image, in: area(view, columns: 7..<9))
        #expect(name.white > 5, "os is a name")
        #expect(name.red == 0 && name.green == 0)
        let comment = tally(image, in: area(view, columns: 11..<17))
        #expect(comment.green > 20, "the rest is a comment")
        #expect(comment.red == 0 && comment.white == 0)
    }

    /// Whether the text drawn at `column` of the first line is in a
    /// font that slants: an italic face, or one leaned over.
    private func slants(_ view: EditorView, column: Int) throws -> Bool {
        let line = try #require(view.shownLine(0))
        let key = NSAttributedString.Key(kCTFontAttributeName as String)
        let value = try #require(line.attribute(key, at: column, effectiveRange: nil))
        // swiftlint:disable:next force_cast
        let font = value as! CTFont
        return CTFontGetSymbolicTraits(font).contains(.traitItalic) || CTFontGetMatrix(font).c != 0
    }

    @Test("A parameter is drawn slanted, where it is declared and where it is used, and nothing beside it is")
    func parameters() throws {
        let view = try editor("def scale(value): return value * other")
        #expect(try slants(view, column: 10), "declared")
        #expect(try slants(view, column: 25), "used")
        #expect(try !slants(view, column: 0), "def")
        #expect(try !slants(view, column: 4), "the function's name")
        #expect(try !slants(view, column: 33), "a name that is no parameter")
        // And upright where the theme says so.
        var upright = theme()
        upright.slanted = [.emphasis]
        view.theme = upright
        #expect(try !slants(view, column: 10))
    }

    @Test("Wrapped lines are colored on every row")
    func wrapped() throws {
        // Narrow enough that the comment goes on to a second row.
        let view = try editor("import os  # a note that is long enough to wrap", size: NSSize(width: 260, height: 300))
        view.wrapsLines = true
        let image = try rendered(view)
        #expect(tally(image, in: area(view, columns: 0..<6)).red > 20)
        let secondRow = NSRect(x: view.textOrigin.x, y: view.textOrigin.y + view.lineHeight, width: 200, height: view.lineHeight)
        let below = tally(image, in: secondRow)
        #expect(below.green > 20, "the comment is still a comment on its second row")
        #expect(below.white == 0)
    }

    @Test("Typing recolors the line")
    func typing() throws {
        let view = try editor("import os")
        try view.document.move(.documentStart)
        view.documentDidChangeElsewhere()
        #expect(tally(try rendered(view), in: area(view, columns: 0..<6)).red > 20)
        view.insertText("# ", replacementRange: NSRange(location: NSNotFound, length: 0))
        let image = try rendered(view)
        let line = tally(image, in: area(view, columns: 0..<11))
        #expect(line.green > 30, "the whole line is a comment now")
        #expect(line.red == 0)
    }

    @Test("A new theme repaints in its colors")
    func themeChange() throws {
        let view = try editor("import os")
        #expect(tally(try rendered(view), in: area(view, columns: 0..<6)).red > 20)
        var other = theme()
        other.syntax[SyntaxRole.keyword.number] = NSColor(srgbRed: 0, green: 1, blue: 0, alpha: 1)
        view.theme = other
        let repainted = tally(try rendered(view), in: area(view, columns: 0..<6))
        #expect(repainted.green > 20)
        #expect(repainted.red == 0)
    }

    @Test("A role the theme has no color for is drawn as plain text")
    func missingColor() throws {
        let view = try editor("import os")
        var short = theme()
        short.syntax = []
        view.theme = short
        let plain = tally(try rendered(view), in: area(view, columns: 0..<6))
        #expect(plain.white > 5)
        #expect(plain.red == 0)
    }

    @Test("A file still being parsed is asked about again until its colors are in")
    func pending() throws {
        let session = try EngineSession()
        try session.configureSyntax(
            packs: Self.root.appendingPathComponent("packs"), grammars: Self.root.appendingPathComponent("build/grammars")
        )
        let document = try EditorDocument.untitled(in: session, text: String(repeating: "import os\n", count: 60000))
        try document.setLanguage("python")
        let view = EditorView(document: document, theme: theme(), pasteboard: NSPasteboard(name: .init("drift-colors-\(UUID().uuidString)")))
        view.frame = NSRect(x: 0, y: 0, width: 800, height: 300)
        let window = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: true)
        window.contentView = view
        _ = try rendered(view)
        // Whether the parse beat the first draw or not, once it is done
        // and the view has drawn again nothing more is owed.
        try document.finishParsing()
        let image = try rendered(view)
        #expect(!view.isWaitingForColors)
        #expect(tally(image, in: area(view, line: 1, columns: 0..<6)).red > 20)
    }
}
