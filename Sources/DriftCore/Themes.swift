import Foundation

/// A color scheme by name: one of drift's own, or one of yours.
public struct Theme: Equatable, Sendable {
    public var name: String
    public var colors: ThemeColors
    /// Whether it is one drift comes with.
    public var builtIn: Bool

    public init(name: String, colors: ThemeColors, builtIn: Bool = false) {
        self.name = name
        self.colors = colors
        self.builtIn = builtIn
    }

    /// Whether its background is darker than its text.
    public var isDark: Bool {
        func light(_ color: RGBColor) -> Int { Int(color.red) * 3 + Int(color.green) * 6 + Int(color.blue) }
        return light(colors.background) < light(colors.foreground)
    }
}

/// The themes drift can be shown in: the ones it comes with, and the
/// ones in the `themes` folder beside config.toml, each a file named for
/// the theme:
///
///     # ~/.config/drift/themes/Mine.toml
///     background = "#101014"
///     foreground = "#e0e0e8"
///     cursor = "#ffcc66"
///     selection_background = "#33334a"
///     selection_foreground = "#ffffff"
///     palette = ["#1d1f21", "#cc6666", ...]   # the sixteen, in order
///
/// A color the file leaves out is the one a plain scheme has
/// (`ThemeColors.plain`), and the cursor and the selection are made
/// from the text and the background. One of yours with the name of one
/// of drift's takes its place.
public enum Themes {
    public struct Diagnostic: Equatable, Sendable {
        public var line: Int
        public var message: String
    }

    /// The theme drift has until the settings name another.
    public static let standard = "Drift Dark"

    private static func scheme(
        _ background: UInt32, _ foreground: UInt32, _ palette: [UInt32], cursor: UInt32, selection: (UInt32, UInt32)
    ) -> ThemeColors {
        func color(_ hex: UInt32) -> RGBColor {
            RGBColor(red: UInt8((hex >> 16) & 0xFF), green: UInt8((hex >> 8) & 0xFF), blue: UInt8(hex & 0xFF))
        }
        return ThemeColors(
            background: color(background), foreground: color(foreground), palette: palette.map(color),
            cursor: color(cursor), selectionBackground: color(selection.0), selectionForeground: color(selection.1)
        )
    }

    private static let mocha: [UInt32] = [
        0x45475A, 0xF38BA8, 0xA6E3A1, 0xF9E2AF, 0x89B4FA, 0xF5C2E7, 0x94E2D5, 0xBAC2DE,
        0x585B70, 0xF7AEC2, 0xC2ECBF, 0xFCD682, 0xAECCFC, 0xF398DA, 0xB1EAE1, 0xA6ADC8,
    ]
    private static let latte: [UInt32] = [
        0xBCC0CC, 0xD20F39, 0x40A02B, 0xDF8E1D, 0x1E66F5, 0xEA76CB, 0x179299, 0x5C5F77,
        0xACB0BE, 0xE7103F, 0x46B02F, 0xE49931, 0x3878F6, 0xEF95D7, 0x19A1A8, 0x6C6F85,
    ]

    /// The themes drift comes with, in the order they are listed.
    public static let builtIn: [Theme] = [
        // drift's own: Mocha's colors on near-black, and Latte's on white.
        Theme(name: "Drift Dark", colors: scheme(
            0x0A0A0A, 0xCDD6F4, mocha, cursor: 0x89B4FA, selection: (0x334057, 0xCDD6F4)
        ), builtIn: true),
        Theme(name: "Drift Light", colors: scheme(
            0xFBFBFD, 0x4C4F69, latte, cursor: 0x1E66F5, selection: (0xC9D8F8, 0x4C4F69)
        ), builtIn: true),
        Theme(name: "Catppuccin Mocha", colors: scheme(
            0x1E1E2E, 0xCDD6F4, mocha, cursor: 0xF5E0DC, selection: (0xF5E0DC, 0x1E1E2E)
        ), builtIn: true),
        Theme(name: "Catppuccin Latte", colors: scheme(
            0xEFF1F5, 0x4C4F69, latte, cursor: 0xDC8A78, selection: (0xDC8A78, 0xEFF1F5)
        ), builtIn: true),
        Theme(name: "Dracula", colors: scheme(0x282A36, 0xF8F8F2, [
            0x21222C, 0xFF5555, 0x50FA7B, 0xF1FA8C, 0xBD93F9, 0xFF79C6, 0x8BE9FD, 0xF8F8F2,
            0x6272A4, 0xFF6E6E, 0x69FF94, 0xFFFFA5, 0xD6ACFF, 0xFF92DF, 0xA4FFFF, 0xFFFFFF,
        ], cursor: 0xF8F8F2, selection: (0x44475A, 0xFFFFFF)), builtIn: true),
        Theme(name: "Gruvbox Dark", colors: scheme(0x282828, 0xEBDBB2, [
            0x282828, 0xCC241D, 0x98971A, 0xD79921, 0x458588, 0xB16286, 0x689D6A, 0xA89984,
            0x928374, 0xFB4934, 0xB8BB26, 0xFABD2F, 0x83A598, 0xD3869B, 0x8EC07C, 0xEBDBB2,
        ], cursor: 0xEBDBB2, selection: (0x665C54, 0xEBDBB2)), builtIn: true),
        Theme(name: "Gruvbox Light", colors: scheme(0xFBF1C7, 0x3C3836, [
            0xFBF1C7, 0xCC241D, 0x98971A, 0xD79921, 0x458588, 0xB16286, 0x689D6A, 0x7C6F64,
            0x928374, 0x9D0006, 0x79740E, 0xB57614, 0x076678, 0x8F3F71, 0x427B58, 0x3C3836,
        ], cursor: 0x3C3836, selection: (0xD5C4A1, 0x3C3836)), builtIn: true),
        Theme(name: "Nord", colors: scheme(0x2E3440, 0xD8DEE9, [
            0x3B4252, 0xBF616A, 0xA3BE8C, 0xEBCB8B, 0x81A1C1, 0xB48EAD, 0x88C0D0, 0xE5E9F0,
            0x596377, 0xBF616A, 0xA3BE8C, 0xEBCB8B, 0x81A1C1, 0xB48EAD, 0x8FBCBB, 0xECEFF4,
        ], cursor: 0xECEFF4, selection: (0x434C5E, 0xECEFF4)), builtIn: true),
        Theme(name: "One Dark", colors: scheme(0x282C34, 0xABB2BF, [
            0x3F4451, 0xE06C75, 0x98C379, 0xE5C07B, 0x61AFEF, 0xC678DD, 0x56B6C2, 0xABB2BF,
            0x5C6370, 0xE06C75, 0x98C379, 0xD19A66, 0x61AFEF, 0xC678DD, 0x56B6C2, 0xFFFFFF,
        ], cursor: 0x528BFF, selection: (0x3E4451, 0xABB2BF)), builtIn: true),
        Theme(name: "Tokyo Night", colors: scheme(0x1A1B26, 0xC0CAF5, [
            0x15161E, 0xF7768E, 0x9ECE6A, 0xE0AF68, 0x7AA2F7, 0xBB9AF7, 0x7DCFFF, 0xA9B1D6,
            0x414868, 0xF7768E, 0x9ECE6A, 0xFF9E64, 0x7AA2F7, 0xBB9AF7, 0x7DCFFF, 0xC0CAF5,
        ], cursor: 0xC0CAF5, selection: (0x283457, 0xC0CAF5)), builtIn: true),
        Theme(name: "GitHub Light", colors: scheme(0xFFFFFF, 0x24292F, [
            0x24292F, 0xCF222E, 0x116329, 0x4D2D00, 0x0969DA, 0x8250DF, 0x1B7C83, 0x6E7781,
            0x57606A, 0xA40E26, 0x1A7F37, 0x953800, 0x218BFF, 0xA475F9, 0x3192AA, 0x8C959F,
        ], cursor: 0x0969DA, selection: (0xB6E3FF, 0x24292F)), builtIn: true),
    ]

    /// The colors a theme file gives, and what is wrong with it.
    public static func read(_ file: TOMLDocument) -> (colors: ThemeColors, diagnostics: [Diagnostic]) {
        var problems = file.diagnostics.map { Diagnostic(line: $0.line, message: $0.message) }
        var background = ThemeColors.plain.background
        var foreground = ThemeColors.plain.foreground
        var palette = ThemeColors.plain.palette
        var cursor: RGBColor?
        var selectionBackground: RGBColor?
        var selectionForeground: RGBColor?
        func color(_ entry: TOMLDocument.Entry) -> RGBColor? {
            if case let .string(text) = entry.value, let color = RGBColor(hex: text) { return color }
            problems.append(Diagnostic(line: entry.line, message: "\(entry.path) is a color in quotes, as in \"#1e1e2e\""))
            return nil
        }
        for entry in file.entries {
            switch entry.path {
            case "background": background = color(entry) ?? background
            case "foreground": foreground = color(entry) ?? foreground
            case "cursor": cursor = color(entry)
            case "selection_background": selectionBackground = color(entry)
            case "selection_foreground": selectionForeground = color(entry)
            case "palette":
                var read: [RGBColor] = []
                if case let .array(values) = entry.value {
                    read = values.compactMap { if case let .string(text) = $0 { RGBColor(hex: text) } else { nil } }
                }
                if read.count == 16 {
                    palette = read
                } else {
                    problems.append(Diagnostic(line: entry.line, message: "palette is a list of the sixteen colors, each in quotes"))
                }
            default:
                problems.append(Diagnostic(line: entry.line, message: "a theme has no \(entry.path)"))
            }
        }
        let colors = ThemeColors(
            background: background, foreground: foreground, palette: palette, cursor: cursor,
            selectionBackground: selectionBackground, selectionForeground: selectionForeground
        )
        return (colors, problems.sorted { $0.line < $1.line })
    }

    /// Every theme there is: drift's, then yours by name, one of yours
    /// in the place of one of drift's of the same name.
    public static func all(in location: DriftConfigLocation?) -> [Theme] {
        var themes = builtIn
        guard let location else { return themes }
        for (name, text) in yours(in: location) {
            let theme = Theme(name: name, colors: read(TOMLDocument.parse(text)).colors)
            if let index = themes.firstIndex(where: { $0.name == theme.name }) {
                themes[index] = theme
            } else {
                themes.append(theme)
            }
        }
        return themes
    }

    /// Your themes, by name, each as its file says it: the database's
    /// when there is one, and otherwise the files of the themes folder.
    private static func yours(in location: DriftConfigLocation) -> [(name: String, text: String)] {
        if let database = location.database {
            return database.entries("theme").map { (name: $0.name, text: KeptSettings.themeText($0.value)) }
        }
        let files = (try? FileManager.default.contentsOfDirectory(at: location.themes, includingPropertiesForKeys: nil)) ?? []
        return files.sorted { $0.lastPathComponent < $1.lastPathComponent }.compactMap { file in
            guard file.pathExtension == "toml", let data = try? Data(contentsOf: file),
                  let text = String(data: data, encoding: .utf8) else { return nil }
            return (name: file.deletingPathExtension().lastPathComponent, text: text)
        }
    }

    /// The colors of the theme called `name`, if there is one.
    public static func named(_ name: String, in location: DriftConfigLocation?) -> ThemeColors? {
        all(in: location).first { $0.name == name }?.colors
    }
}

extension DriftConfigLocation {
    /// The folder your own themes are in.
    public var themes: URL { directory.appendingPathComponent("themes", isDirectory: true) }
}
