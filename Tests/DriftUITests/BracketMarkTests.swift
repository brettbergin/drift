import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The bracket by the caret and its partner, picked out on screen, and
/// Go to Matching Bracket. The drawing tests look at the pixels.
///
/// They need the Python pack's grammar built: `make grammars`.
@MainActor
@Suite("Bracket marks")
struct BracketMarkTests {
    private static let root = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    /// A theme in which only a bracket mark is red: white text on
    /// black, every role white.
    private func theme() -> EditorTheme {
        var theme = EditorTheme.standard
        theme.font = .monospacedSystemFont(ofSize: 14, weight: .regular)
        theme.background = .black
        theme.text = .white
        theme.currentLine = .clear
        theme.caret = .white
        theme.syntax = Array(repeating: NSColor.white, count: SyntaxRole.allCases.count)
        theme.bracketMark = NSColor(srgbRed: 1, green: 0, blue: 0, alpha: 1)
        return theme
    }

    /// A view on `text` as Python with the caret at `column` of the
    /// first line.
    private func editor(_ text: String, caret column: UInt64, size: NSSize = NSSize(width: 800, height: 300)) throws -> EditorView {
        let session = try EngineSession()
        try session.configureSyntax(
            packs: Self.root.appendingPathComponent("packs"), grammars: Self.root.appendingPathComponent("build/grammars")
        )
        let document = try EditorDocument.untitled(in: session, text: text)
        try document.setLanguage("python")
        try document.setCursor(TextPosition(line: 0, column: column))
        let view = EditorView(document: document, theme: theme(), pasteboard: NSPasteboard(name: .init("drift-brackets-\(UUID().uuidString)")))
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

    /// How many pixels of `area` are plainly red. The bitmap is in the
    /// display's color space, so a pixel is judged by which color leads.
    private func red(_ image: NSBitmapImageRep, in area: NSRect) -> Int {
        var count = 0
        let scale = CGFloat(image.pixelsWide) / image.size.width
        for y in Int(area.minY * scale)..<Int(area.maxY * scale) {
            for x in Int(area.minX * scale)..<Int(area.maxX * scale) {
                guard let color = image.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
                if color.redComponent > 0.6, color.redComponent > color.greenComponent + 0.3,
                   color.redComponent > color.blueComponent + 0.3 {
                    count += 1
                }
            }
        }
        return count
    }

    /// The part of row `row` that columns `columns` are drawn in.
    private func area(_ view: EditorView, row: Int = 0, columns: Range<Int>) -> NSRect {
        NSRect(
            x: view.textOrigin.x + CGFloat(columns.lowerBound) * view.characterWidth,
            y: view.textOrigin.y + CGFloat(row) * view.lineHeight,
            width: CGFloat(columns.count) * view.characterWidth, height: view.lineHeight
        )
    }

    @Test("The bracket by the caret and its partner are picked out")
    func marks() throws {
        let view = try editor("f(a, [b])\n", caret: 1)
        let image = try rendered(view)
        #expect(red(image, in: area(view, columns: 1..<2)) > 10, "the bracket after the caret")
        #expect(red(image, in: area(view, columns: 8..<9)) > 10, "its partner")
        #expect(red(image, in: area(view, columns: 2..<8)) == 0, "and nothing between them")
    }

    @Test("A caret by no bracket picks nothing out")
    func noMarks() throws {
        let view = try editor("f(a, [b])\n", caret: 0)
        let image = try rendered(view)
        #expect(red(image, in: area(view, columns: 0..<12)) == 0)
    }

    @Test("Moving the caret moves the marks")
    func marksFollowTheCaret() throws {
        let view = try editor("f(a, [b])\n", caret: 1)
        try view.document.setCursor(TextPosition(line: 0, column: 5))
        view.documentDidChangeElsewhere()
        let image = try rendered(view)
        #expect(red(image, in: area(view, columns: 5..<6)) > 10)
        #expect(red(image, in: area(view, columns: 7..<8)) > 10)
        #expect(red(image, in: area(view, columns: 1..<2)) == 0)
        #expect(red(image, in: area(view, columns: 8..<9)) == 0)
    }

    @Test("A partner on another row of a wrapped line is picked out there")
    func wrapped() throws {
        // Narrow enough that the call's closing bracket is on a later
        // row: the second or the third, as the words happen to fall.
        let text = "call(alpha, beta, gamma, delta, epsilon, zeta)\n"
        let view = try editor(text, caret: 4, size: NSSize(width: 260, height: 300))
        view.wrapsLines = true
        let image = try rendered(view)
        #expect(red(image, in: area(view, columns: 4..<5)) > 10)
        let laterRows = NSRect(
            x: view.textOrigin.x, y: view.textOrigin.y + view.lineHeight, width: 200, height: view.lineHeight * 3
        )
        #expect(red(image, in: laterRows) > 10, "the closing bracket, on a later row")
        let firstRowRest = NSRect(
            x: view.textOrigin.x + 5 * view.characterWidth, y: view.textOrigin.y, width: 150, height: view.lineHeight
        )
        #expect(red(image, in: firstRowRest) == 0)
    }

    @Test("Go to Matching Bracket puts the caret before the partner, and back")
    func goToMatchingBracket() throws {
        let view = try editor("f(a, [b])\n", caret: 1)
        view.goToMatchingBracket(nil)
        #expect(try view.document.info().caret == TextPosition(line: 0, column: 8))
        view.goToMatchingBracket(nil)
        #expect(try view.document.info().caret == TextPosition(line: 0, column: 1))
    }
}
