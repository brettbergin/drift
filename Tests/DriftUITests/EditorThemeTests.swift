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

    @Test("An inverted selection color is replaced by one text stays readable on")
    func invertedSelection() throws {
        // Ghostty's default selection is the foreground color, with the
        // text redrawn in the background color. drift does not recolor
        // selected text, so that pair would hide it.
        var colors = try scheme(background: "#000000", foreground: "#ffffff")
        colors.selectionBackground = colors.foreground
        var appearance = GhosttyAppearance()
        appearance.dark = colors
        let theme = EditorTheme(appearance: appearance, dark: true)
        #expect(hex(theme.selection) != "#ffffff")
        #expect(theme.selection.alphaComponent < 1)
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
}
