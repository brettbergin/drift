import AppKit
import CoreText
import DriftCore
import Testing
@testable import DriftUI

/// Code in a hover or in a completion's notes leans where the editor
/// leans it: a parameter is slanted there too.
@MainActor
@Suite("Slanted code in a hover and in a completion's notes")
struct TipSlantTests {
    private let theme = EditorTheme(appearance: GhosttyAppearance(fontFamilies: ["Menlo"], fontSize: 14), dark: true)

    /// `def f(x): pass` in a Python fence, then a line of prose.
    private let styled = StyledText(
        text: "def f(x): pass\nSee x.",
        runs: [StyledText.Run(range: 0..<14, style: .block(language: "python"))]
    )

    private func roles(_: String?, _: String) -> [SyntaxStretch] {
        [
            SyntaxStretch(range: 0..<3, role: .keyword), SyntaxStretch(range: 4..<5, role: .function),
            SyntaxStretch(range: 6..<7, role: .parameter), SyntaxStretch(range: 10..<14, role: .keyword),
        ]
    }

    private func font(_ text: NSAttributedString, at index: Int) -> NSFont? {
        text.attribute(.font, at: index, effectiveRange: nil) as? NSFont
    }

    /// The editor's slanted face of the font code in a panel is in.
    private var slanted: NSFont { EditorTheme.slanted(TipStyle.code as CTFont) as NSFont }

    @Test("A parameter in a fenced block is slanted as the editor slants it, and still its color")
    func parameter() {
        let drawn = TipStyle.attributed(styled, theme: theme, colors: roles)
        #expect(slanted != TipStyle.code, "slanted is a different face, or the same one leaned")
        #expect(font(drawn, at: 6) == slanted)
        #expect(drawn.attribute(.foregroundColor, at: 6, effectiveRange: nil) as? NSColor == theme.syntax[SyntaxRole.parameter.number])
        // Each character as wide as it was: columns still line up.
        #expect(font(drawn, at: 6)?.maximumAdvancement.width == TipStyle.code.maximumAdvancement.width)
    }

    @Test("What is not a slanted role stays upright, in the block and after it")
    func others() {
        let drawn = TipStyle.attributed(styled, theme: theme, colors: roles)
        for index in [0, 4, 5, 7, 10] {
            #expect(font(drawn, at: index) == TipStyle.code, "character \(index)")
        }
        #expect(font(drawn, at: 15) == TipStyle.prose)
    }

    @Test("The theme says which roles slant: one that slants no parameter leaves it upright, one that slants keywords leans them")
    func themeDecides() {
        var upright = theme
        upright.slanted = []
        let plain = TipStyle.attributed(styled, theme: upright, colors: roles)
        #expect(font(plain, at: 6) == TipStyle.code)

        var keywords = theme
        keywords.slanted = [.keyword]
        let leaned = TipStyle.attributed(styled, theme: keywords, colors: roles)
        #expect(font(leaned, at: 0) == slanted)
        #expect(font(leaned, at: 10) == slanted)
        #expect(font(leaned, at: 6) == TipStyle.code)
    }

    @Test("A font with no italic of its own is leaned, not left upright")
    func leaned() {
        // Whatever the font is, the slanted one is told apart from it.
        let code = TipStyle.code as CTFont
        let slanted = EditorTheme.slanted(code)
        let italic = CTFontGetSymbolicTraits(slanted).contains(.traitItalic)
        let matrix = CTFontGetMatrix(slanted)
        #expect(italic || matrix.c > 0)
        let drawn = TipStyle.attributed(styled, theme: theme, colors: roles)
        let shown = font(drawn, at: 6).map { $0 as CTFont }
        #expect(shown.map { CTFontGetSymbolicTraits($0).contains(.traitItalic) || CTFontGetMatrix($0).c > 0 } == true)
    }
}
