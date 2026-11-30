import Foundation

/// The colors of one scheme, light or dark, as a Ghostty theme defines
/// them: what drift paints with, before roles (see ThemeRoles.swift).
public struct ThemeColors: Equatable, Sendable {
    /// What Ghostty 1.4.0 uses when nothing sets a color, from
    /// `ghostty +show-config --default`. A theme that leaves a color out
    /// gets the one here.
    public static let ghosttyDefault = ThemeColors(
        background: RGBColor(red: 0x28, green: 0x2C, blue: 0x34),
        foreground: RGBColor(red: 0xFF, green: 0xFF, blue: 0xFF),
        palette: [
            (0x1D, 0x1F, 0x21), (0xCC, 0x66, 0x66), (0xB5, 0xBD, 0x68), (0xF0, 0xC6, 0x74),
            (0x81, 0xA2, 0xBE), (0xB2, 0x94, 0xBB), (0x8A, 0xBE, 0xB7), (0xC5, 0xC8, 0xC6),
            (0x66, 0x66, 0x66), (0xD5, 0x4E, 0x53), (0xB9, 0xCA, 0x4A), (0xE7, 0xC5, 0x47),
            (0x7A, 0xA6, 0xDA), (0xC3, 0x97, 0xD8), (0x70, 0xC0, 0xB1), (0xEA, 0xEA, 0xEA),
        ].map { (color: (UInt8, UInt8, UInt8)) in RGBColor(red: color.0, green: color.1, blue: color.2) }
    )

    public var background: RGBColor
    public var foreground: RGBColor
    /// The 16 ANSI colors: black, red, green, yellow, blue, magenta, cyan,
    /// white at 0 to 7, and their bright forms at 8 to 15. Always 16 long.
    public private(set) var palette: [RGBColor]
    public var cursor: RGBColor
    public var selectionBackground: RGBColor
    public var selectionForeground: RGBColor

    /// `palette` must hold exactly the 16 ANSI colors.
    ///
    /// The last three may be left out, as a theme may leave them out. An
    /// unset selection is then the foreground and background swapped,
    /// which is what Ghostty documents ("the inverted window background
    /// and foreground"). For an unset cursor Ghostty promises only that "a
    /// default will be chosen"; drift uses the foreground.
    public init(
        background: RGBColor,
        foreground: RGBColor,
        palette: [RGBColor],
        cursor: RGBColor? = nil,
        selectionBackground: RGBColor? = nil,
        selectionForeground: RGBColor? = nil
    ) {
        precondition(palette.count == 16, "a palette is the 16 ANSI colors, not \(palette.count)")
        self.background = background
        self.foreground = foreground
        self.palette = palette
        self.cursor = cursor ?? foreground
        self.selectionBackground = selectionBackground ?? foreground
        self.selectionForeground = selectionForeground ?? background
    }
}

/// One color line of a config or theme file, understood.
enum ColorChange: Equatable {
    /// A color that may follow the text under it instead of being fixed
    /// (`cell-foreground`, `cell-background`; Ghostty 1.2.0 and later).
    enum Dynamic: Equatable {
        case fixed(RGBColor)
        case cellForeground
        case cellBackground
    }

    // A nil color is `key =`, which puts the key back to Ghostty's default.
    case background(RGBColor?)
    case foreground(RGBColor?)
    case paletteEntry(Int, RGBColor)
    case paletteReset
    case cursor(Dynamic?)
    case selectionBackground(Dynamic?)
    case selectionForeground(Dynamic?)

    /// False for a reset, which states no preference of the user's own.
    var setsColor: Bool {
        switch self {
        case .paletteReset: false
        case let .background(color), let .foreground(color): color != nil
        case let .cursor(color), let .selectionBackground(color), let .selectionForeground(color): color != nil
        case .paletteEntry: true
        }
    }

    enum Reading {
        /// Not one of the color keys.
        case notColor
        /// A valid line with nothing to apply: a palette entry past the
        /// 16 drift keeps.
        case ignored
        case change(ColorChange)
        case problem(GhosttyDiagnostic.Problem)
    }

    static func read(_ setting: GhosttyConfig.Setting) -> Reading {
        let key = setting.key
        guard ["background", "foreground", "palette", "cursor-color", "selection-background", "selection-foreground"]
            .contains(key)
        else { return .notColor }
        guard let value = setting.value else { return .problem(.missingValue(key: key)) }
        let invalid = Reading.problem(.invalidValue(key: key, value: value))

        switch key {
        case "background", "foreground":
            let color: RGBColor?
            if value.isEmpty {
                color = nil
            } else if let parsed = RGBColor(hex: value) {
                color = parsed
            } else {
                return invalid
            }
            return .change(key == "background" ? .background(color) : .foreground(color))

        case "palette":
            if value.isEmpty { return .change(.paletteReset) }
            // `N=COLOR`, each side trimmed. Measured: `1 = #aabbcc` reads,
            // `1="#aabbcc"` does not.
            guard let equals = value.firstIndex(of: "="),
                  let index = paletteIndex(value[..<equals].trimmingCharacters(in: .whitespaces)),
                  let color = RGBColor(hex: value[value.index(after: equals)...].trimmingCharacters(in: .whitespaces))
            else { return invalid }
            return index < 16 ? .change(.paletteEntry(index, color)) : .ignored

        default:
            let color: Dynamic?
            switch value {
            case "": color = nil
            case "cell-foreground": color = .cellForeground
            case "cell-background": color = .cellBackground
            default:
                guard let parsed = RGBColor(hex: value) else { return invalid }
                color = .fixed(parsed)
            }
            switch key {
            case "cursor-color": return .change(.cursor(color))
            case "selection-background": return .change(.selectionBackground(color))
            default: return .change(.selectionForeground(color))
            }
        }
    }

    /// 0 to 255, "in decimal, binary, octal, or hexadecimal. Decimal is
    /// assumed unless a prefix is used: `0b` for binary, `0o` for octal,
    /// and `0x` for hexadecimal" (Ghostty, `palette`).
    private static func paletteIndex(_ text: String) -> Int? {
        let lowered = text.lowercased()
        for (prefix, radix) in [("0x", 16), ("0b", 2), ("0o", 8)] where lowered.hasPrefix(prefix) {
            return UInt8(lowered.dropFirst(prefix.count), radix: radix).map(Int.init)
        }
        return UInt8(lowered, radix: 10).map(Int.init)
    }
}

/// Colors being built up, line by line, on top of Ghostty's defaults.
struct ColorState {
    private var background = ThemeColors.ghosttyDefault.background
    private var foreground = ThemeColors.ghosttyDefault.foreground
    private var palette = ThemeColors.ghosttyDefault.palette
    private var cursor: ColorChange.Dynamic?
    private var selectionBackground: ColorChange.Dynamic?
    private var selectionForeground: ColorChange.Dynamic?

    mutating func apply(_ change: ColorChange) {
        switch change {
        case let .background(color): background = color ?? ThemeColors.ghosttyDefault.background
        case let .foreground(color): foreground = color ?? ThemeColors.ghosttyDefault.foreground
        case let .paletteEntry(index, color): palette[index] = color
        case .paletteReset: palette = ThemeColors.ghosttyDefault.palette
        case let .cursor(color): cursor = color
        case let .selectionBackground(color): selectionBackground = color
        case let .selectionForeground(color): selectionForeground = color
        }
    }

    /// `cell-foreground` and `cell-background` mean the color of whatever
    /// text the cursor or selection is over. A scheme has no text, so they
    /// stand for its own foreground and background here.
    var colors: ThemeColors {
        func fixed(_ color: ColorChange.Dynamic?) -> RGBColor? {
            switch color {
            case nil: nil
            case let .fixed(color): color
            case .cellForeground: foreground
            case .cellBackground: background
            }
        }
        return ThemeColors(
            background: background,
            foreground: foreground,
            palette: palette,
            cursor: fixed(cursor),
            selectionBackground: fixed(selectionBackground),
            selectionForeground: fixed(selectionForeground)
        )
    }
}

/// The value of the `theme` key: the theme for light mode and the one for
/// dark mode, each a name or a path.
///
/// Ghostty 1.4.0, `theme`: a plain value is one theme for both modes. "To
/// specify a different theme for light and dark mode, use the following
/// syntax: `light:theme-name,dark:theme-name`. [...] Whitespace around all
/// values are trimmed and order of light and dark does not matter. Both
/// light and dark must be specified in this form."
struct ThemeSetting: Equatable {
    var light: String
    var dark: String

    /// Nil for a value Ghostty rejects. Measured: any value with a comma,
    /// colon, or equals sign in it is read as the pair form, so `foo:bar`,
    /// `light:A` alone, a third key, `Light:`, and `light=A,dark=B` are
    /// all errors. A name may be double-quoted; a key given twice keeps
    /// the later name; one trailing comma is allowed. A name may also be
    /// empty (`light:,dark:B`): the value is taken, and the theme with no
    /// name is then not found.
    init?(_ value: String) {
        let value = value.trimmingCharacters(in: .whitespaces)
        guard !value.isEmpty else { return nil }
        guard value.contains(where: { ",:=".contains($0) }) else {
            self.light = value
            self.dark = value
            return
        }

        var parts = value.split(separator: ",", omittingEmptySubsequences: false)
        if parts.count > 1, parts.last?.isEmpty == true { parts.removeLast() }
        var names: [String: String] = [:]
        for part in parts {
            guard let colon = part.firstIndex(of: ":") else { return nil }
            let mode = part[..<colon].trimmingCharacters(in: .whitespaces)
            let name = GhosttyConfig.unquoted(part[part.index(after: colon)...].trimmingCharacters(in: .whitespaces))
            guard mode == "light" || mode == "dark" else { return nil }
            names[mode] = name
        }
        guard let light = names["light"], let dark = names["dark"] else { return nil }
        self.light = light
        self.dark = dark
    }
}

/// Finds and reads theme files.
///
/// Ghostty 1.4.0, `theme`, on where a theme is looked up:
///
/// - "If the theme is an absolute pathname, Ghostty will attempt to load
///   that file as a theme. If that file does not exist or is inaccessible,
///   an error will be logged and no other directories will be searched."
///   Measured: a leading `~/` counts, expanded to the home directory.
/// - "It is an error for a theme name to include path separators unless
///   it is an absolute pathname."
/// - Otherwise "the first directory is the `themes` subdirectory of your
///   Ghostty configuration directory" and "the second directory is the
///   `themes` subdirectory of the Ghostty resources directory". So a user
///   theme shadows a bundled theme of the same name (measured), and the
///   two files are not merged.
///
/// "A theme file is simply another Ghostty configuration file", and in
/// Ghostty it may set any option. drift takes only the colors from one:
/// the appearance has one font and one padding, not one for each mode.
/// `theme` and `config-file` in a theme file are ignored by Ghostty too.
struct GhosttyThemes {
    let location: GhosttyConfigLocation

    enum Lookup: Equatable {
        case found(URL)
        case notFound
        /// A relative path, which is not a theme name.
        case invalidName
    }

    func file(named name: String) -> Lookup {
        guard !name.isEmpty else { return .notFound }
        if name == "~" || name.hasPrefix("~/") || name.hasPrefix("/") {
            guard let file = GhosttyPath.resolve(name, relativeTo: nil, home: location.homeDirectory),
                  GhosttyPath.isFile(file)
            else { return .notFound }
            return .found(file)
        }
        guard !name.contains("/") else { return .invalidName }

        for directory in [location.userThemesDirectory, location.bundledThemesDirectory].compactMap({ $0 }) {
            let candidate = directory.appendingPathComponent(name, isDirectory: false)
            guard FileManager.default.fileExists(atPath: candidate.path) else { continue }
            // Something by that name that is not a file ends the search,
            // as it does in Ghostty.
            return GhosttyPath.isFile(candidate) ? .found(candidate) : .notFound
        }
        return .notFound
    }

    /// The color lines of a theme file, in order, and what was wrong with
    /// the rest. Nil if the file cannot be read.
    func read(_ file: URL) -> (changes: [ColorChange], diagnostics: [GhosttyDiagnostic])? {
        guard let data = GhosttyPath.contents(of: file) else { return nil }
        let parsed = GhosttyConfig.parse(data, path: file.path)
        var changes: [ColorChange] = []
        var diagnostics = parsed.diagnostics
        for setting in parsed.settings {
            switch ColorChange.read(setting) {
            case .notColor, .ignored: break
            case let .change(change): changes.append(change)
            case let .problem(problem):
                diagnostics.append(GhosttyDiagnostic(problem, path: setting.path, line: setting.line))
            }
        }
        return (changes, diagnostics.sorted { ($0.line ?? 0) < ($1.line ?? 0) })
    }
}
