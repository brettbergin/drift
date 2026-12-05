import AppKit
import DriftCore
import Testing
@testable import DriftUI

/// The editor's look, built from what the Ghostty config resolved to.
@MainActor
@Suite("EditorTheme from Ghostty")
struct EditorThemeTests {
    private func scheme(background: String, foreground: String) throws -> ThemeColors {
        var colors = ThemeColors.ghosttyDefault
        colors.background = try #require(RGBColor(hex: background))
        colors.foreground = try #require(RGBColor(hex: foreground))
        colors.cursor = try #require(RGBColor(hex: "#f5e0dc"))
        colors.selectionBackground = try #require(RGBColor(hex: "#45475a"))
        return colors
    }

    /// "#rrggbb" of a color, in sRGB.
    private func hex(_ color: NSColor) -> String {
        let rgb = color.usingColorSpace(.sRGB) ?? color
        return String(format: "#%02x%02x%02x", Int((rgb.redComponent * 255).rounded()), Int((rgb.greenComponent * 255).rounded()), Int((rgb.blueComponent * 255).rounded()))
    }

    @Test("A selected row of a list is a selection: it takes the color text has on one, where the theme has one")
    func rowColors() {
        var theme = EditorTheme.standard
        theme.text = NSColor(srgbRed: 0.9, green: 0.9, blue: 0.9, alpha: 1)
        theme.statusText = NSColor(srgbRed: 0.5, green: 0.5, blue: 0.5, alpha: 1)
        theme.selectionText = NSColor(srgbRed: 0.1, green: 0.1, blue: 0.1, alpha: 1)
        // A row that is not selected: the text's color, a little back.
        #expect(hex(theme.rowColors(selected: false).text) == "#e6e6e6")
        #expect(theme.rowColors(selected: false).text.alphaComponent < 1)
        #expect(hex(theme.rowColors(selected: false).detail) == "#808080")
        // One that is: what reads on a selection.
        #expect(hex(theme.rowColors(selected: true).text) == "#1a1a1a")
        #expect(hex(theme.rowColors(selected: true).detail) == "#1a1a1a")
        #expect(theme.rowColors(selected: true).detail.alphaComponent < 1)
        // A theme that does not say: the text's own color, at full.
        theme.selectionText = nil
        #expect(hex(theme.rowColors(selected: true).text) == "#e6e6e6")
        #expect(theme.rowColors(selected: true).text.alphaComponent == 1)
    }

    @Test("A slanted role is drawn in the font's italic, or in the font leaned over if it has none")
    func slantedFont() throws {
        // Menlo has an italic of its own.
        let menlo = try #require(NSFont(name: "Menlo-Regular", size: 14)) as CTFont
        let italic = EditorTheme.slanted(menlo)
        #expect(CTFontGetSymbolicTraits(italic).contains(.traitItalic))
        #expect(CTFontCopyPostScriptName(italic) as String == "Menlo-Italic")
        #expect(CTFontGetMatrix(italic).c == 0, "its own italic is not leaned any further")
        #expect(CTFontGetSize(italic) == 14)

        // Monaco has not: the same face, leaned, each character as wide
        // as it was so that columns still line up.
        let monaco = try #require(NSFont(name: "Monaco", size: 14)) as CTFont
        let leaned = EditorTheme.slanted(monaco)
        #expect(CTFontCopyPostScriptName(leaned) as String == "Monaco")
        #expect(CTFontGetMatrix(leaned).c > 0.1, "leaned to the right")
        #expect(CTFontGetSize(leaned) == 14)
        func width(_ font: CTFont) -> CGFloat {
            NSAttributedString(string: "0", attributes: [.font: font as NSFont]).size().width
        }
        #expect(width(leaned) == width(monaco))
    }

    @Test("A parameter is slanted unless theme.toml says not, and is a variable's color")
    func slantedRoles() throws {
        var appearance = GhosttyAppearance()
        appearance.dark = try scheme(background: "#0a0a0a", foreground: "#cdd6f4")
        #expect(EditorTheme.standard.slanted == [.emphasis, .parameter])
        #expect(EditorTheme(appearance: appearance, dark: true).slanted == [.emphasis, .parameter])
        let overrides = ThemeOverrides(file: TOMLDocument.parse(
            "[syntax]\nvariable = \"#00ff00\"\n[italic]\nparameter = false\ncomment = true\n"
        ))
        let said = EditorTheme(appearance: appearance, dark: true, overrides: overrides)
        #expect(said.slanted == [.emphasis, .comment])
        #expect(EditorTheme.standard(overrides: overrides).slanted == [.emphasis, .comment])
        #expect(hex(said.syntax[SyntaxRole.parameter.number]) == "#00ff00")
    }

    @Test("Every syntax role has its color from the scheme, with theme.toml's on top")
    func syntaxColors() throws {
        var appearance = GhosttyAppearance()
        let colors = try scheme(background: "#0a0a0a", foreground: "#cdd6f4")
        appearance.dark = colors
        let theme = EditorTheme(appearance: appearance, dark: true)
        #expect(theme.syntax.count == SyntaxRole.allCases.count)
        for role in SyntaxRole.allCases where theme.syntax.indices.contains(role.number) {
            #expect(hex(theme.syntax[role.number]) == hex(NSColor(colors.color(for: role))), "\(role)")
        }

        let overrides = ThemeOverrides(file: TOMLDocument.parse("[syntax]\nkeyword = \"#ff0000\"\ncomment = 2\n"))
        let overridden = EditorTheme(appearance: appearance, dark: true, overrides: overrides)
        try #require(overridden.syntax.count == SyntaxRole.allCases.count)
        #expect(hex(overridden.syntax[SyntaxRole.keyword.number]) == "#ff0000")
        #expect(hex(overridden.syntax[SyntaxRole.comment.number]) == hex(NSColor(colors.palette[2])))
        #expect(hex(overridden.syntax[SyntaxRole.string.number]) == hex(NSColor(colors.color(for: .string))))
    }

    @Test("With no Ghostty config there is still a color for every role")
    func standardSyntaxColors() {
        let standard = EditorTheme.standard
        #expect(standard.syntax.count == SyntaxRole.allCases.count)
        #expect(standard.syntax.first == standard.text, "plain text is the text color")
        #expect(Set(standard.syntax.map { hex($0) }).count > 5, "and they are not all one color")
    }

    @Test("Colors come from the scheme for the current mode")
    func colorsFollowTheMode() throws {
        var appearance = GhosttyAppearance()
        appearance.dark = try scheme(background: "#0a0a0a", foreground: "#cdd6f4")
        appearance.light = try scheme(background: "#eff1f5", foreground: "#4c4f69")

        let dark = EditorTheme(appearance: appearance, dark: true)
        #expect(hex(dark.background) == "#0a0a0a")
        #expect(hex(dark.text) == "#cdd6f4")
        #expect(hex(dark.caret) == "#f5e0dc")
        #expect(hex(dark.selection) == "#45475a")
        #expect(hex(dark.currentLineNumber) == "#cdd6f4")

        let light = EditorTheme(appearance: appearance, dark: false)
        #expect(hex(light.background) == "#eff1f5")
        #expect(hex(light.text) == "#4c4f69")
    }

    @Test("One scheme serves both modes when the other is missing")
    func oneSchemeForBoth() throws {
        var appearance = GhosttyAppearance()
        appearance.dark = try scheme(background: "#0a0a0a", foreground: "#cdd6f4")
        #expect(hex(EditorTheme(appearance: appearance, dark: false).background) == "#0a0a0a")
        appearance.dark = nil
        appearance.light = try scheme(background: "#eff1f5", foreground: "#4c4f69")
        #expect(hex(EditorTheme(appearance: appearance, dark: true).background) == "#eff1f5")
    }

    @Test("With no scheme at all, drift keeps its own colors")
    func noScheme() {
        let theme = EditorTheme(appearance: GhosttyAppearance(), dark: true)
        #expect(hex(theme.background) == hex(EditorTheme.standard.background))
        #expect(hex(theme.text) == hex(EditorTheme.standard.text))
        #expect(hex(theme.caret) == hex(EditorTheme.standard.caret))
    }

    @Test("Opacity applies to the background only")
    func opacity() throws {
        var appearance = GhosttyAppearance(backgroundOpacity: 0.92)
        appearance.dark = try scheme(background: "#0a0a0a", foreground: "#cdd6f4")
        let theme = EditorTheme(appearance: appearance, dark: true)
        #expect(abs(theme.background.alphaComponent - 0.92) < 0.001)
        #expect(theme.text.alphaComponent == 1)

        appearance.backgroundOpacity = 7
        #expect(EditorTheme(appearance: appearance, dark: true).background.alphaComponent == 1)
        appearance.backgroundOpacity = -1
        #expect(EditorTheme(appearance: appearance, dark: true).background.alphaComponent == 0)
    }

    @Test("Font size, line height, and padding come from the config")
    func metrics() {
        let appearance = GhosttyAppearance(
            fontFamilies: ["Menlo"], fontSize: 17, cellHeightAdjustment: .percent(10),
            windowPadding: .init(left: 12, right: 12, top: 10, bottom: 10)
        )
        let theme = EditorTheme(appearance: appearance, dark: true)
        #expect(theme.font.pointSize == 17)
        #expect(theme.font.familyName == "Menlo")
        #expect(abs(theme.lineSpacing - 0.1) < 0.0001)
        #expect(theme.lineExtra == 0)
        #expect(theme.padding == CGPoint(x: 12, y: 10))

        let pixels = EditorTheme(appearance: GhosttyAppearance(cellHeightAdjustment: .pixels(4)), dark: true)
        #expect(pixels.lineSpacing == 0)
        #expect(pixels.lineExtra == 2, "Ghostty counts device pixels; at 2x that is half as many points")
    }

    @Test("The first installed font family wins; none installed falls back to a monospaced font")
    func fontFallback() {
        let second = EditorTheme(appearance: GhosttyAppearance(fontFamilies: ["No Such Font 123", "Menlo"], fontSize: 12), dark: true)
        #expect(second.font.familyName == "Menlo")
        let none = EditorTheme(appearance: GhosttyAppearance(fontFamilies: ["No Such Font 123"], fontSize: 12), dark: true)
        #expect(none.font.pointSize == 12)
        #expect(none.font.isFixedPitch)
        let unset = EditorTheme(appearance: GhosttyAppearance(fontSize: 15), dark: true)
        #expect(unset.font.pointSize == 15)
        #expect(unset.font.isFixedPitch)
    }

    @Test("Selected text takes both of the theme's selection colors")
    func selectionColors() throws {
        // Ghostty draws selected text in selection-foreground on
        // selection-background. Themes rely on that: a light selection
        // background on a dark theme only works with dark selected text.
        var colors = try scheme(background: "#0a0a0a", foreground: "#cdd6f4")
        colors.selectionBackground = try #require(RGBColor(hex: "#f5e0dc"))
        colors.selectionForeground = try #require(RGBColor(hex: "#1e1e2e"))
        var appearance = GhosttyAppearance()
        appearance.dark = colors
        let theme = EditorTheme(appearance: appearance, dark: true)
        #expect(hex(theme.selection) == "#f5e0dc")
        #expect(theme.selectionText.map(hex) == "#1e1e2e")
        #expect(EditorTheme.standard.selectionText == nil, "the built-in look keeps the text color on its translucent selection")
    }

    @Test("Selected text is drawn in the selection's text color")
    func selectedTextIsRecolored() throws {
        // White text, and a white selection with black text: the selected
        // word is only visible if it is redrawn in black.
        var theme = EditorTheme.standard
        theme.background = .black
        theme.text = .white
        theme.selection = .white
        theme.selectionText = .black
        theme.currentLine = .clear
        let document = try EditorDocument.untitled(in: EngineSession())
        try document.insert("MMMMMMMM")
        try document.selectAll()
        let view = EditorView(document: document, theme: theme)
        view.frame = NSRect(x: 0, y: 0, width: 400, height: 100)
        let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: bitmap)

        let scale = CGFloat(bitmap.pixelsWide) / bitmap.size.width
        var dark = 0
        var light = 0
        let area = NSRect(x: view.textOrigin.x, y: view.textOrigin.y, width: view.characterWidth * 8, height: view.lineHeight)
        for y in stride(from: Int(area.minY * scale), to: Int(area.maxY * scale), by: 1) {
            for x in stride(from: Int(area.minX * scale), to: Int(area.maxX * scale), by: 1) {
                guard let color = bitmap.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
                let brightness = (color.redComponent + color.greenComponent + color.blueComponent) / 3
                if brightness < 0.25 { dark += 1 }
                if brightness > 0.75 { light += 1 }
            }
        }
        #expect(light > 200, "the selection background is drawn")
        #expect(dark > 200, "the selected letters are drawn dark on it")
    }

    @Test("How splits look comes from the config: the fade and the divider")
    func splitSettings() throws {
        var appearance = GhosttyAppearance()
        appearance.dark = try scheme(background: "#0a0a0a", foreground: "#cdd6f4")
        appearance.unfocusedSplitOpacity = 0.85
        appearance.splitDividerColor = try #require(RGBColor(hex: "#5c5c5c"))
        let theme = EditorTheme(appearance: appearance, dark: true)
        #expect(theme.unfocusedOpacity == 0.85)
        #expect(hex(theme.divider) == "#5c5c5c")
        #expect(theme.divider.alphaComponent == 1)
    }

    @Test("With no divider color set, the divider is a faint line in the text color")
    func defaultDivider() throws {
        var appearance = GhosttyAppearance()
        appearance.dark = try scheme(background: "#0a0a0a", foreground: "#cdd6f4")
        appearance.light = try scheme(background: "#eff1f5", foreground: "#4c4f69")
        let dark = EditorTheme(appearance: appearance, dark: true)
        #expect(dark.unfocusedOpacity == 0.7, "Ghostty's default")
        #expect(hex(dark.divider) == "#cdd6f4")
        #expect(dark.divider.alphaComponent < 0.5)
        #expect(hex(EditorTheme(appearance: appearance, dark: false).divider) == "#4c4f69")
        // No scheme at all: drift's own grey.
        #expect(hex(EditorTheme(appearance: GhosttyAppearance(), dark: true).divider) == hex(EditorTheme.standard.divider))
    }

    @Test("The line height the view uses follows the theme")
    func viewMetrics() throws {
        let document = try EditorDocument.untitled(in: EngineSession())
        let plain = EditorView(document: document, theme: EditorTheme(appearance: GhosttyAppearance(fontFamilies: ["Menlo"], fontSize: 14), dark: true))
        let spaced = EditorView(document: document, theme: EditorTheme(appearance: GhosttyAppearance(fontFamilies: ["Menlo"], fontSize: 14, cellHeightAdjustment: .percent(50)), dark: true))
        let padded = EditorView(document: document, theme: EditorTheme(appearance: GhosttyAppearance(fontFamilies: ["Menlo"], fontSize: 14, cellHeightAdjustment: .pixels(8)), dark: true))
        #expect(spaced.lineHeight > plain.lineHeight * 1.4)
        #expect(padded.lineHeight == plain.lineHeight + 4)
        plain.theme = spaced.theme
        #expect(plain.lineHeight == spaced.lineHeight, "changing the theme takes effect")
    }

    @Test("A look at another font size is the same face at that size, and the same otherwise")
    func resized() throws {
        let appearance = GhosttyAppearance(
            fontFamilies: ["Menlo"], fontSize: 13, cellHeightAdjustment: .percent(10),
            windowPadding: .init(left: 12, right: 12, top: 10, bottom: 10)
        )
        let theme = EditorTheme(appearance: appearance, dark: true)
        let bigger = theme.withFontSize(20)
        #expect(bigger.font.pointSize == 20)
        #expect(bigger.font.fontName == theme.font.fontName, "the same face")
        #expect(bigger.lineSpacing == theme.lineSpacing)
        #expect(bigger.lineExtra == theme.lineExtra)
        #expect(bigger.padding == theme.padding)
        #expect(bigger.cursorStyle == theme.cursorStyle)
        #expect(hex(bigger.text) == hex(theme.text))
        #expect(hex(bigger.background) == hex(theme.background))
        #expect(bigger.syntax.map(hex) == theme.syntax.map(hex))
        #expect(theme.font.pointSize == 13, "the look it came from is as it was")
        #expect(theme.withFontSize(9.5).font.pointSize == 9.5)

        // A view given it draws taller lines, and a narrower one for less.
        let document = try EditorDocument.untitled(in: EngineSession())
        let view = EditorView(document: document, theme: theme)
        let before = view.lineHeight
        view.theme = bigger
        #expect(view.lineHeight > before * 1.4)
        view.theme = theme.withFontSize(8)
        #expect(view.lineHeight < before * 0.7)
    }
}
