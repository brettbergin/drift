import AppKit
import DriftCore

/// The font and colors of an editor.
///
/// `standard` is ghostgrid's look (JetBrainsMono, Catppuccin Mocha on
/// near-black at Ghostty's opacity), hard-coded. The Ghostty config reader
/// replaces it with whatever your terminal is set to.
@MainActor
public struct EditorTheme {
    public var font: NSFont
    /// Extra line height as a fraction of the font's own (Ghostty's
    /// adjust-cell-height).
    public var lineSpacing: CGFloat
    /// Extra line height in points, on top of `lineSpacing`.
    public var lineExtra: CGFloat = 0
    /// Space between the view's edge and its content (Ghostty's
    /// window-padding-x and -y).
    public var padding: CGPoint
    public var background: NSColor
    public var text: NSColor
    public var lineNumber: NSColor
    public var currentLineNumber: NSColor
    public var currentLine: NSColor
    public var selection: NSColor
    /// The color selected text is redrawn in; nil leaves it as it is.
    public var selectionText: NSColor?
    public var caret: NSColor
    /// The cursor's shape (Ghostty's cursor-style).
    public var cursorStyle = GhosttyAppearance.CursorStyle.bar
    /// How much bigger than their usual size the side of a window and
    /// its tabs are drawn: 1 at the font size the Ghostty config gives,
    /// and as much bigger or smaller as View > Increase and Decrease
    /// Font Size make the text.
    public var scale: CGFloat = 1
    /// The underline under text an input method is still composing.
    public var marked: NSColor
    /// What the bracket by the caret and its partner are drawn on.
    public var bracketMark = NSColor(white: 1, alpha: 0.22)
    /// What text that is being looked for is drawn on.
    public var foundMark = NSColor(srgbRed: 0.98, green: 0.80, blue: 0.20, alpha: 0.38)
    /// What the text Find in Selection keeps to is shaded with.
    public var keptMark = NSColor(srgbRed: 0.40, green: 0.60, blue: 1.0, alpha: 0.16)
    /// What pinned text is drawn on: a color for each pin, taken round
    /// again if there are more pins than colors.
    public var pinMarks: [NSColor] = EditorTheme.standardPins
    /// The colors of a row of a list (the palette's, the completions'):
    /// its text, and what is said beside it. A selected row is drawn on
    /// the selection's color, and so in the color text has on a
    /// selection, where the theme has one.
    public func rowColors(selected: Bool) -> (text: NSColor, detail: NSColor) {
        guard selected else { return (text.withAlphaComponent(0.82), statusText) }
        return (selectionText ?? text, (selectionText ?? statusText).withAlphaComponent(0.7))
    }

    /// What is drawn under text a language server says is wrong: for an
    /// error, a warning, something to know, and a hint, in that order.
    public var problemMarks: [NSColor] = EditorTheme.standardProblems

    /// What is drawn in the margin beside a line that is not as git's
    /// index has it: for a new line, a changed one, and where lines
    /// are gone, in that order.
    public var changeMarks: [NSColor] = EditorTheme.standardChanges

    /// Green, blue, and red.
    public static let standardChanges: [NSColor] = [
        NSColor(srgbRed: 0.45, green: 0.80, blue: 0.48, alpha: 1),
        NSColor(srgbRed: 0.40, green: 0.65, blue: 0.96, alpha: 1),
        NSColor(srgbRed: 0.95, green: 0.33, blue: 0.36, alpha: 1),
    ]

    /// Red, yellow, blue, and gray.
    public static let standardProblems: [NSColor] = [
        NSColor(srgbRed: 0.95, green: 0.33, blue: 0.36, alpha: 1),
        NSColor(srgbRed: 0.93, green: 0.76, blue: 0.30, alpha: 1),
        NSColor(srgbRed: 0.40, green: 0.65, blue: 0.96, alpha: 1),
        NSColor(white: 0.62, alpha: 1),
    ]
    /// The pin colors when the Ghostty theme gives none.
    public static let standardPins: [NSColor] = [
        NSColor(srgbRed: 0.35, green: 0.78, blue: 0.98, alpha: 0.38),
        NSColor(srgbRed: 0.96, green: 0.45, blue: 0.80, alpha: 0.38),
        NSColor(srgbRed: 0.45, green: 0.88, blue: 0.50, alpha: 0.38),
        NSColor(srgbRed: 0.55, green: 0.60, blue: 0.99, alpha: 0.38),
        NSColor(srgbRed: 0.98, green: 0.50, blue: 0.40, alpha: 0.38),
        NSColor(srgbRed: 0.60, green: 0.90, blue: 0.85, alpha: 0.38),
        NSColor(srgbRed: 0.90, green: 0.70, blue: 0.98, alpha: 0.38),
        NSColor(srgbRed: 0.80, green: 0.85, blue: 0.40, alpha: 0.38),
    ]
    /// The color of each syntax role, by the role's number. A role
    /// with no entry is drawn as plain text.
    public var syntax: [NSColor] = []
    /// The syntax roles drawn slanted: in the font's italic, or in the
    /// font leaned over if it has none (`slanted(_:)`).
    public var slanted: Set<SyntaxRole> = Set(SyntaxRole.allCases.filter(\.isItalic))
    /// The sixteen colors a program printing in color asks for by
    /// number (the theme's palette): what a task's output is drawn in.
    public var ansi: [DriftCore.RGBColor] = ThemeColors.ghosttyDefault.palette
    /// The status line under the editor.
    public var statusText: NSColor = Rice.subtext
    /// The line between the panes of a split window (Ghostty's
    /// split-divider-color).
    public var divider: NSColor = NSColor(white: 0.36, alpha: 1)
    /// How opaque a pane without the keyboard is in a split window, from
    /// 0.15 to 1 for not faded at all (Ghostty's unfocused-split-opacity).
    public var unfocusedOpacity: CGFloat = 0.7

    public static let standard = EditorTheme.standard(overrides: ThemeOverrides())

    /// The look with no Ghostty config, with what theme.toml says on
    /// top of its syntax colors.
    public static func standard(overrides: ThemeOverrides) -> EditorTheme {
        var theme = EditorTheme(
            font: Rice.mono(14),
            lineSpacing: 0.1,
            padding: CGPoint(x: 12, y: 10),
            background: NSColor(srgbRed: 0x0A / 255, green: 0x0A / 255, blue: 0x0A / 255, alpha: 0.92),
            text: Rice.text,
            lineNumber: Rice.subtext.withAlphaComponent(0.45),
            currentLineNumber: Rice.text,
            currentLine: NSColor.white.withAlphaComponent(0.04),
            selection: Rice.focus.withAlphaComponent(0.32),
            caret: Rice.focus,
            marked: Rice.subtext
        )
        // Ghostty's own sixteen colors, around this look's text and
        // background.
        var colors = ThemeColors.ghosttyDefault
        colors.foreground = RGBColor(red: 0xCD, green: 0xD6, blue: 0xF4)
        colors.background = RGBColor(red: 0x0A, green: 0x0A, blue: 0x0A)
        theme.syntax = syntaxColors(colors, overrides: overrides, text: theme.text)
        theme.slanted = Set(SyntaxRole.allCases.filter(overrides.isItalic))
        return theme
    }

    /// How far a font with no italic of its own is leaned: a fifth of
    /// its height, about what an italic leans.
    private static let lean: CGFloat = 0.2

    /// `font` slanted: its own italic if its family has one, and
    /// otherwise the same face leaned to the right. Each character
    /// keeps its width either way, so columns still line up.
    static func slanted(_ font: CTFont) -> CTFont {
        if let italic = CTFontCreateCopyWithSymbolicTraits(font, 0, nil, .traitItalic, .traitItalic),
           CTFontGetSymbolicTraits(italic).contains(.traitItalic) {
            return italic
        }
        var leaned = CGAffineTransform(a: 1, b: 0, c: lean, d: 1, tx: 0, ty: 0)
        return CTFontCreateCopyWithAttributes(font, 0, &leaned, nil)
    }

    /// The color of each syntax role, by number: what `colors` gives
    /// it, or `overrides` in its place. Plain text is `text`, unless the
    /// overrides say otherwise.
    static func syntaxColors(_ colors: ThemeColors, overrides: ThemeOverrides, text: NSColor) -> [NSColor] {
        SyntaxRole.allCases.map { role in
            role == .plain && overrides.syntax[.plain] == nil ? text : NSColor(colors.color(for: role, overrides: overrides))
        }
    }
}

extension NSColor {
    /// An sRGB color from a config color.
    convenience init(_ color: DriftCore.RGBColor) {
        self.init(
            srgbRed: CGFloat(color.red) / 255, green: CGFloat(color.green) / 255, blue: CGFloat(color.blue) / 255,
            alpha: CGFloat(color.alpha) / 255
        )
    }
}

extension EditorTheme {
    /// The editor's look for what the Ghostty config resolved to, in dark
    /// or light mode.
    ///
    /// Font, line height, padding, and the cursor's shape always come
    /// from the config. Colors
    /// come from the scheme for the mode, or from the other mode's scheme
    /// if that is the only one; with no scheme at all drift keeps its own
    /// colors.
    public init(appearance: GhosttyAppearance, dark: Bool, overrides: ThemeOverrides = ThemeOverrides()) {
        self = .standard(overrides: overrides)
        font = Self.font(families: appearance.fontFamilies, size: CGFloat(appearance.fontSize))
        switch appearance.cellHeightAdjustment {
        case let .percent(percent):
            lineSpacing = CGFloat(percent) / 100
            lineExtra = 0
        case let .pixels(pixels):
            // Ghostty counts device pixels; a Retina point is two.
            lineSpacing = 0
            lineExtra = CGFloat(pixels) / 2
        }
        padding = CGPoint(x: appearance.windowPadding.left, y: appearance.windowPadding.top)
        unfocusedOpacity = CGFloat(appearance.unfocusedSplitOpacity)
        cursorStyle = appearance.cursorStyle
        if let color = appearance.splitDividerColor { divider = NSColor(color) }

        let preferred = dark ? appearance.dark : appearance.light
        guard let scheme = preferred ?? appearance.dark ?? appearance.light else { return }
        let opacity = CGFloat(min(max(appearance.backgroundOpacity, 0), 1))
        background = NSColor(scheme.background).withAlphaComponent(opacity)
        text = NSColor(scheme.foreground)
        lineNumber = NSColor(scheme.color(for: .overlay))
        currentLineNumber = NSColor(scheme.color(for: .text))
        currentLine = text.withAlphaComponent(0.05)
        // Ghostty draws selected text in selection-foreground on
        // selection-background, and themes rely on the pair.
        selection = NSColor(scheme.selectionBackground)
        selectionText = NSColor(scheme.selectionForeground)
        caret = NSColor(scheme.cursor)
        marked = NSColor(scheme.color(for: .subtext))
        bracketMark = text.withAlphaComponent(0.22)
        // What is found on the theme's yellow, and each pin on another
        // of its sixteen colors, all faint enough to read through.
        if scheme.palette.count >= 16 {
            ansi = Array(scheme.palette.prefix(16))
            foundMark = NSColor(scheme.palette[3]).withAlphaComponent(0.38)
            keptMark = NSColor(scheme.palette[4]).withAlphaComponent(0.16)
            pinMarks = [6, 5, 2, 4, 1, 14, 13, 10].map { NSColor(scheme.palette[$0]).withAlphaComponent(0.38) }
            // What is wrong, in the theme's red, yellow, and blue, and
            // a hint in the color of what matters less.
            problemMarks = [1, 3, 4].map { NSColor(scheme.palette[$0]) } + [NSColor(scheme.color(for: .subtext))]
            // What git would call new, changed, and gone, in the
            // theme's green, blue, and red.
            changeMarks = [2, 4, 1].map { NSColor(scheme.palette[$0]) }
        }
        statusText = NSColor(scheme.color(for: .subtext))
        syntax = Self.syntaxColors(scheme, overrides: overrides, text: text)
        // Ghostty picks a divider to suit the background when none is
        // set; a faint line in the text color suits any background.
        if appearance.splitDividerColor == nil { divider = text.withAlphaComponent(0.2) }
    }

    /// This look with its font at `size` points: the same face, and the
    /// side and the tabs bigger or smaller by as much (`scale`).
    public func withFontSize(_ size: CGFloat) -> EditorTheme {
        var theme = self
        theme.font = NSFontManager.shared.convert(font, toSize: size)
        if font.pointSize > 0 { theme.scale = scale * size / font.pointSize }
        return theme
    }

    /// drift's own font at `size` points, as big as this look draws
    /// the side and the tabs.
    public func mono(_ size: CGFloat, weight: NSFont.Weight = .regular) -> NSFont {
        Rice.mono(size * scale, weight: weight)
    }

    /// A length of the side or the tabs, as big as this look draws
    /// them, to a whole point.
    public func scaled(_ length: CGFloat) -> CGFloat {
        (length * scale).rounded()
    }

    /// This look with the side and the tabs at their usual size: for
    /// what does not grow with the text, like the find bar.
    public var unscaled: EditorTheme {
        var theme = self
        theme.scale = 1
        return theme
    }

    /// The first of `families` that is installed, else the system's
    /// monospaced font.
    static func font(families: [String], size: CGFloat) -> NSFont {
        for family in families {
            if let font = NSFontManager.shared.font(withFamily: family, traits: [], weight: 5, size: size)
                ?? NSFont(name: family, size: size) {
                return font
            }
        }
        return .monospacedSystemFont(ofSize: size, weight: .regular)
    }
}

/// What reading the Ghostty config came to.
@MainActor
public struct GhosttyLook {
    public let theme: EditorTheme
    /// What the config resolved to, to tell one reading from the next;
    /// nil when there is no Ghostty config.
    public let appearance: GhosttyAppearance?
    /// Whether the theme is for dark mode.
    public let dark: Bool
    /// The folders to watch for the config changing.
    public let watch: [URL]
}

extension EditorTheme {
    /// The look your Ghostty config asks for, read now, for the mode the
    /// app is showing, and the folders to watch for it changing. Without
    /// a Ghostty config the look is `standard`.
    ///
    /// Anything in the config drift could not use is reported
    /// (`DriftLog`), once per load, and otherwise ignored.
    ///
    /// `overrides` is what drift's own theme.toml says, which goes on
    /// top of the Ghostty theme's colors, or of the standard look's.
    public static func loadGhosttyConfig(
        environment: [String: String] = ProcessInfo.processInfo.environment,
        homeDirectory: URL = FileManager.default.homeDirectoryForCurrentUser,
        overrides: ThemeOverrides = ThemeOverrides()
    ) -> GhosttyLook {
        let dark = NSApp.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        let location = GhosttyConfigLocation.locate(environment: environment, homeDirectory: homeDirectory)
        guard !location.entryFiles.isEmpty else {
            return GhosttyLook(theme: .standard(overrides: overrides), appearance: nil, dark: dark, watch: [])
        }
        let resolution = GhosttyAppearance.load(from: location)
        for diagnostic in resolution.diagnostics {
            DriftLog.problem("Ghostty config: \(diagnostic.description)", category: "ghostty")
        }
        return GhosttyLook(
            theme: EditorTheme(appearance: resolution.appearance, dark: dark, overrides: overrides),
            appearance: resolution.appearance,
            dark: dark,
            watch: GhosttyConfigWatch.directories(for: location, files: resolution.files)
        )
    }

    /// The look your Ghostty config asks for; see `loadGhosttyConfig`.
    public static func fromGhosttyConfig(
        environment: [String: String] = ProcessInfo.processInfo.environment,
        homeDirectory: URL = FileManager.default.homeDirectoryForCurrentUser
    ) -> EditorTheme {
        loadGhosttyConfig(environment: environment, homeDirectory: homeDirectory).theme
    }
}
