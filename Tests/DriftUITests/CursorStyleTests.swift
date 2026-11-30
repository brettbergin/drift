import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The shapes a cursor can have, which are Ghostty's `cursor-style`: a
/// bar, a block, an underline, and a hollow block. Each test draws white
/// text on black with a pure red cursor and counts red pixels.
@MainActor
@Suite("Cursor styles")
struct CursorStyleTests {
    private func theme(_ style: GhosttyAppearance.CursorStyle) -> EditorTheme {
        var theme = EditorTheme.standard
        theme.background = .black
        theme.text = .white
        theme.caret = NSColor(srgbRed: 1, green: 0, blue: 0, alpha: 1)
        theme.currentLine = .clear
        theme.cursorStyle = style
        return theme
    }

    /// A view on `text` with the caret at the start. `focused` puts it in
    /// a window as the first responder.
    private func editor(_ text: String, style: GhosttyAppearance.CursorStyle, focused: Bool = true) throws -> EditorView {
        let document = try EditorDocument.untitled(in: EngineSession())
        if !text.isEmpty {
            try document.insert(text)
            try document.move(.documentStart)
        }
        let view = EditorView(document: document, theme: theme(style))
        view.frame = NSRect(x: 0, y: 0, width: 400, height: 100)
        let window = NSWindow(contentRect: view.frame, styleMask: [.titled], backing: .buffered, defer: true)
        window.contentView = view
        window.makeFirstResponder(focused ? view : nil)
        return view
    }

    /// How much of `area` (in the view's points) is cursor red, and how
    /// much is as dark as the background, from 0 to 1.
    private func coverage(_ view: EditorView, in area: NSRect) throws -> (red: Double, dark: Double) {
        let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: bitmap)
        let scale = CGFloat(bitmap.pixelsWide) / bitmap.size.width
        var (red, dark, total) = (0, 0, 0)
        for y in Int((area.minY * scale).rounded())..<Int((area.maxY * scale).rounded()) {
            for x in Int((area.minX * scale).rounded())..<Int((area.maxX * scale).rounded()) {
                guard let color = bitmap.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
                total += 1
                if color.redComponent > 0.7, color.greenComponent < 0.3, color.blueComponent < 0.3 { red += 1 }
                if color.redComponent < 0.25, color.greenComponent < 0.25, color.blueComponent < 0.25 { dark += 1 }
            }
        }
        return total == 0 ? (0, 0) : (Double(red) / Double(total), Double(dark) / Double(total))
    }

    /// The cell of the character at `column` on the first line.
    private func cell(_ view: EditorView, column: CGFloat = 0) -> NSRect {
        NSRect(x: view.textOrigin.x + column * view.characterWidth, y: view.textOrigin.y, width: view.characterWidth, height: view.lineHeight)
    }

    @Test("A bar is a thin line before the character")
    func bar() throws {
        let view = try editor("MMMM", style: .bar)
        let cell = cell(view)
        let covered = try coverage(view, in: cell)
        #expect(covered.red > 0.05)
        #expect(covered.red < 0.4)
        // All of it at the left edge.
        let rightHalf = NSRect(x: cell.midX, y: cell.minY, width: cell.width / 2, height: cell.height)
        #expect(try coverage(view, in: rightHalf).red == 0)
    }

    @Test("A block covers the character, which is redrawn in the background color")
    func block() throws {
        let view = try editor("MMMM", style: .block)
        let covered = try coverage(view, in: cell(view))
        #expect(covered.red > 0.5, "most of the cell is the cursor")
        #expect(covered.dark > 0.08, "and the letter shows dark on it")
        #expect(try coverage(view, in: cell(view, column: 1)).red == 0, "the next cell is not touched")
    }

    @Test("A block at the end of a line is one character wide")
    func blockAtTheEnd() throws {
        let view = try editor("", style: .block)
        #expect(try coverage(view, in: cell(view)).red > 0.9)
        #expect(try coverage(view, in: cell(view, column: 1)).red == 0)
    }

    @Test("A block is as wide as the character under it")
    func blockOnAWideCharacter() throws {
        // A CJK character takes two columns in a monospaced font.
        let view = try editor("\u{6587}M", style: .block)
        #expect(try coverage(view, in: cell(view, column: 1)).red > 0.3, "the second column of the wide character is covered too")
    }

    @Test("An underline sits under the character")
    func underline() throws {
        let view = try editor("MMMM", style: .underline)
        let cell = cell(view)
        let top = NSRect(x: cell.minX, y: cell.minY, width: cell.width, height: cell.height - 4)
        let bottom = NSRect(x: cell.minX, y: cell.maxY - 3, width: cell.width, height: 3)
        #expect(try coverage(view, in: top).red == 0)
        #expect(try coverage(view, in: bottom).red > 0.5)
    }

    @Test("A hollow block is an outline around the character")
    func hollow() throws {
        let view = try editor("MMMM", style: .blockHollow)
        let cell = cell(view)
        #expect(try coverage(view, in: cell).red > 0.05)
        let middle = cell.insetBy(dx: 2.5, dy: 2.5)
        #expect(try coverage(view, in: middle).red == 0)
        let leftEdge = NSRect(x: cell.minX, y: cell.minY, width: 1, height: cell.height)
        #expect(try coverage(view, in: leftEdge).red > 0.5)
        let rightEdge = NSRect(x: cell.maxX - 1, y: cell.minY, width: 1, height: cell.height)
        #expect(try coverage(view, in: rightEdge).red > 0.5)
    }

    @Test("Without the keyboard a block is drawn hollow, as Ghostty draws it")
    func unfocusedBlock() throws {
        let view = try editor("MMMM", style: .block, focused: false)
        let cell = cell(view)
        #expect(try coverage(view, in: cell.insetBy(dx: 2.5, dy: 2.5)).red == 0)
        #expect(try coverage(view, in: NSRect(x: cell.minX, y: cell.minY, width: 1, height: cell.height)).red > 0.5)
    }

    @Test("The style comes from the Ghostty config", arguments: [
        GhosttyAppearance.CursorStyle.bar, .block, .underline, .blockHollow,
    ])
    func fromTheConfig(style: GhosttyAppearance.CursorStyle) {
        let theme = EditorTheme(appearance: GhosttyAppearance(cursorStyle: style), dark: true)
        #expect(theme.cursorStyle == style)
    }

    @Test("Ghostty's default is a block; drift's own look is a bar")
    func defaults() {
        #expect(EditorTheme(appearance: GhosttyAppearance(), dark: true).cursorStyle == .block)
        #expect(EditorTheme.standard.cursorStyle == .bar)
    }

    @Test("Where an input method puts its window does not depend on the style")
    func caretRect() throws {
        let bar = try editor("MMMM", style: .bar)
        let block = try editor("MMMM", style: .block)
        #expect(bar.caretRect().origin == block.caretRect().origin)
        #expect(bar.caretRect().height == block.caretRect().height)
    }
}
