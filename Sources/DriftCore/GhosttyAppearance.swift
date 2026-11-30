import Foundation

/// The appearance drift takes from the user's Ghostty configuration
/// (docs/PLAN.md, section 7.2): fonts, spacing, glass, cursor, and a color
/// scheme for light mode and one for dark.
///
/// A key the configuration does not set has Ghostty 1.4.0's own default
/// (`ghostty +show-config --default`), given at each property, so drift
/// looks the way that user's Ghostty does. Only the schemes can be absent.
public struct GhosttyAppearance: Equatable, Sendable {
    /// A change to a font metric: `adjust-cell-height = 10%` or `= 2`.
    public enum MetricAdjustment: Equatable, Sendable {
        /// A percentage of the font's own value; 10 makes it a tenth more.
        case percent(Double)
        /// A whole number added to the value. Ghostty's font metrics are
        /// in pixels, not points, so on a 2x display this is half a point
        /// each. (The reference says "integers" for this key and "pixels"
        /// for its sibling `adjust-font-baseline`.)
        case pixels(Int)
    }

    /// `background-blur`: how the window behind the text is blurred.
    public enum BackgroundBlur: Equatable, Sendable {
        /// A blur of this intensity; 0 is none. `true` in the config is
        /// 20, "the default blur intensity", and `false` is 0.
        case radius(Int)
        /// `macos-glass-regular`, the system glass of macOS 26 and later:
        /// "standard glass effect with some opacity".
        case glassRegular
        /// `macos-glass-clear`: "highly transparent glass effect".
        case glassClear
    }

    /// `window-padding-x` and `window-padding-y`, in points. Each key
    /// takes one number for both of its sides, or two: `left,right` and
    /// `top,bottom`.
    public struct WindowPadding: Equatable, Sendable {
        public var left: Int
        public var right: Int
        public var top: Int
        public var bottom: Int

        public init(left: Int, right: Int, top: Int, bottom: Int) {
            self.left = left
            self.right = right
            self.top = top
            self.bottom = bottom
        }
    }

    /// `cursor-style`, by Ghostty's names.
    public enum CursorStyle: String, Equatable, Sendable {
        case block
        case bar
        case underline
        case blockHollow = "block_hollow"
    }

    /// What reading a configuration came to: the appearance, and what was
    /// skipped on the way, in the order of the files and their lines.
    public struct Resolution: Equatable, Sendable {
        public var appearance: GhosttyAppearance
        public var diagnostics: [GhosttyDiagnostic]
        /// Every file that was read, in the order they were read: the
        /// entry files, what they include, and the themes.
        public var files: [String]

        public init(appearance: GhosttyAppearance, diagnostics: [GhosttyDiagnostic], files: [String] = []) {
            self.appearance = appearance
            self.diagnostics = diagnostics
            self.files = files
        }
    }

    /// `font-family`, most preferred first; the rest are fallbacks for
    /// glyphs the first lacks. Empty by default: the caller picks its own
    /// monospace font.
    public var fontFamilies: [String]
    /// `font-size` in points. 13 by default.
    public var fontSize: Double
    /// `adjust-cell-height`. No change by default.
    public var cellHeightAdjustment: MetricAdjustment
    /// `background-opacity`, from 0 (clear) to 1 (opaque). 1 by default.
    public var backgroundOpacity: Double
    /// `background-blur`. None by default.
    public var backgroundBlur: BackgroundBlur
    /// 2 points on every side by default.
    public var windowPadding: WindowPadding
    /// `cursor-style`. A block by default.
    public var cursorStyle: CursorStyle
    /// `unfocused-split-opacity`: how opaque a pane without the keyboard
    /// is, from 0.15 to 1 (not faded at all). 0.7 by default.
    public var unfocusedSplitOpacity: Double = 0.7
    /// `split-divider-color`: the line between panes. Nil by default: the
    /// caller picks one that suits the background.
    public var splitDividerColor: RGBColor?
    /// The scheme for light mode and the one for dark mode.
    ///
    /// Nil when the configuration says nothing about that mode's colors:
    /// no theme was found for it and no color is set in the config itself.
    /// The caller then uses its own look. Otherwise the scheme is the
    /// theme's colors with the config's own on top, on Ghostty's defaults
    /// for whatever neither sets. A single `theme = Name` fills both; so
    /// do colors set without any theme.
    public var light: ThemeColors?
    public var dark: ThemeColors?

    public init(
        fontFamilies: [String] = [],
        fontSize: Double = 13,
        cellHeightAdjustment: MetricAdjustment = .percent(0),
        backgroundOpacity: Double = 1,
        backgroundBlur: BackgroundBlur = .radius(0),
        windowPadding: WindowPadding = WindowPadding(left: 2, right: 2, top: 2, bottom: 2),
        cursorStyle: CursorStyle = .block,
        light: ThemeColors? = nil,
        dark: ThemeColors? = nil
    ) {
        self.fontFamilies = fontFamilies
        self.fontSize = fontSize
        self.cellHeightAdjustment = cellHeightAdjustment
        self.backgroundOpacity = backgroundOpacity
        self.backgroundBlur = backgroundBlur
        self.windowPadding = windowPadding
        self.cursorStyle = cursorStyle
        self.light = light
        self.dark = dark
    }

    /// Reads the configuration at `location` and resolves it. Never
    /// throws and never gives up on the whole configuration: a line or
    /// value drift cannot use is skipped, the key keeps what it had, and
    /// the skip is in `diagnostics`. No entry files is the defaults.
    public static func load(from location: GhosttyConfigLocation) -> Resolution {
        let config = GhosttyConfig.load(entryFiles: location.entryFiles, homeDirectory: location.homeDirectory)
        var resolver = Resolver(themes: GhosttyThemes(location: location), files: config.files)
        resolver.diagnostics = config.diagnostics
        for setting in config.settings {
            resolver.apply(setting)
        }
        return resolver.finish()
    }
}

/// Applies settings one at a time, in the order they take effect.
///
/// A value is handled the way Ghostty handles it (measured): an invalid
/// one is an error and the key keeps its earlier value; an empty one
/// (`key =`) puts the key back to its default; a key that repeats
/// (`font-family`, `palette`) adds to what is there, and an empty value
/// clears it.
private struct Resolver {
    let themes: GhosttyThemes
    /// Files in the order they were read, to put diagnostics in order.
    var files: [String]
    var diagnostics: [GhosttyDiagnostic] = []

    private var appearance = GhosttyAppearance()
    private var theme: (setting: ThemeSetting, origin: GhosttyConfig.Setting)?
    private var colorChanges: [ColorChange] = []

    init(themes: GhosttyThemes, files: [String]) {
        self.themes = themes
        self.files = files
    }

    /// The keys drift reads, other than the colors.
    private static let keys: Set<String> = [
        "font-family", "font-size", "adjust-cell-height", "background-opacity",
        "background-blur", "window-padding-x", "window-padding-y", "cursor-style", "theme",
        "unfocused-split-opacity", "split-divider-color",
    ]

    mutating func apply(_ setting: GhosttyConfig.Setting) {
        switch ColorChange.read(setting) {
        case .notColor:
            break
        case .ignored:
            return
        case let .change(change):
            colorChanges.append(change)
            return
        case let .problem(problem):
            report(problem, at: setting)
            return
        }
        guard Self.keys.contains(setting.key) else { return }

        // `background-blur` alone on a line is `true`, as for a boolean.
        // Every other key drift reads needs a value.
        guard let value = setting.value ?? (setting.key == "background-blur" ? "true" : nil) else {
            report(.missingValue(key: setting.key), at: setting)
            return
        }

        switch setting.key {
        case "font-family":
            // Documented: `font-family = ""` resets the list.
            if value.isEmpty {
                appearance.fontFamilies = []
            } else {
                appearance.fontFamilies.append(value)
            }
        case "font-size":
            // Ghostty parses zero and negative sizes too. Nothing can be
            // drawn at them, so here they are invalid.
            set(\.fontSize, to: value, from: setting) { text in
                Double(text).flatMap { $0.isFinite && $0 > 0 ? $0 : nil }
            }
        case "adjust-cell-height":
            set(\.cellHeightAdjustment, to: value, from: setting, parse: Self.adjustment)
        case "background-opacity":
            // Documented: "A value less than 0 or greater than 1 will be
            // clamped to the nearest valid value."
            set(\.backgroundOpacity, to: value, from: setting) { text in
                Double(text).flatMap { $0.isFinite ? min(max($0, 0), 1) : nil }
            }
        case "background-blur":
            set(\.backgroundBlur, to: value, from: setting, parse: Self.blur)
        case "window-padding-x":
            set(\.windowPadding.horizontal, to: value, from: setting, parse: Self.padding)
        case "window-padding-y":
            set(\.windowPadding.vertical, to: value, from: setting, parse: Self.padding)
        case "cursor-style":
            set(\.cursorStyle, to: value, from: setting) { GhosttyAppearance.CursorStyle(rawValue: $0) }
        case "unfocused-split-opacity":
            // Documented: "A value outside of the range 0.15 to 1 will be
            // clamped to the nearest valid value."
            set(\.unfocusedSplitOpacity, to: value, from: setting) { text in
                Double(text).flatMap { $0.isFinite ? min(max($0, 0.15), 1) : nil }
            }
        case "split-divider-color":
            set(\.splitDividerColor, to: value, from: setting) { RGBColor(hex: $0).map(Optional.some) }
        case "theme":
            if value.isEmpty {
                theme = nil
            } else if let parsed = ThemeSetting(value) {
                theme = (parsed, setting)
            } else {
                report(.invalidValue(key: setting.key, value: value), at: setting)
            }
        default:
            break
        }
    }

    /// Sets a key that holds one value.
    private mutating func set<Value>(
        _ field: WritableKeyPath<GhosttyAppearance, Value>,
        to value: String,
        from setting: GhosttyConfig.Setting,
        parse: (String) -> Value?
    ) {
        if value.isEmpty {
            appearance[keyPath: field] = GhosttyAppearance()[keyPath: field]
        } else if let parsed = parse(value) {
            appearance[keyPath: field] = parsed
        } else {
            report(.invalidValue(key: setting.key, value: value), at: setting)
        }
    }

    /// Resolves the schemes and puts the diagnostics in reading order.
    ///
    /// Theme against config, from Ghostty 1.4.0's reference for `theme`:
    /// "Any additional colors specified via background, foreground,
    /// palette, etc. will override the colors specified in the theme."
    /// Measured, that holds wherever the `theme` line sits, before or
    /// after the color, in the same file or another; it holds one palette
    /// entry at a time (`palette = 1=...` in the config replaces entry 1
    /// of the theme's palette and leaves the rest); and an empty value
    /// (`background =`) puts back Ghostty's default, not the theme's
    /// color. Ghostty gets there by loading the theme first and replaying
    /// the whole config over it, and so does this: defaults, then the
    /// theme's color lines, then the config's, each in order.
    mutating func finish() -> GhosttyAppearance.Resolution {
        // One theme for both modes is read, and complained about, once.
        var themeColors: [String: [ColorChange]?] = [:]
        if let theme {
            for name in [theme.setting.light, theme.setting.dark] where !themeColors.keys.contains(name) {
                themeColors.updateValue(colors(ofThemeNamed: name, setAt: theme.origin), forKey: name)
            }
        }

        let fromConfig = colorChanges
        let configSetsColor = fromConfig.contains(where: \.setsColor)
        func scheme(_ name: String?) -> ThemeColors? {
            let fromTheme = name.flatMap { themeColors[$0] ?? nil }
            guard fromTheme != nil || configSetsColor else { return nil }
            var state = ColorState()
            for change in (fromTheme ?? []) + fromConfig {
                state.apply(change)
            }
            return state.colors
        }
        appearance.light = scheme(theme?.setting.light)
        appearance.dark = scheme(theme?.setting.dark)

        return GhosttyAppearance.Resolution(appearance: appearance, diagnostics: orderedDiagnostics(), files: files)
    }

    /// The color lines of a theme. Nil, with a diagnostic, if there is no
    /// such theme; an empty list for a theme file that sets no color.
    private mutating func colors(ofThemeNamed name: String, setAt origin: GhosttyConfig.Setting) -> [ColorChange]? {
        switch themes.file(named: name) {
        case .invalidName:
            report(.invalidValue(key: "theme", value: name), at: origin)
            return nil
        case .notFound:
            report(.themeNotFound(name), at: origin)
            return nil
        case let .found(file):
            guard let theme = themes.read(file) else {
                report(.unreadableFile(file.path), at: origin)
                return nil
            }
            files.append(file.path)
            diagnostics += theme.diagnostics
            return theme.changes
        }
    }

    private mutating func report(_ problem: GhosttyDiagnostic.Problem, at setting: GhosttyConfig.Setting) {
        diagnostics.append(GhosttyDiagnostic(problem, path: setting.path, line: setting.line))
    }

    /// By file in the order the files were read, then by line; the ones
    /// about no file in particular first.
    private func orderedDiagnostics() -> [GhosttyDiagnostic] {
        diagnostics.enumerated()
            .map { offset, diagnostic in
                let file = diagnostic.path.map { files.firstIndex(of: $0) ?? files.count } ?? -1
                return (file: file, line: diagnostic.line ?? 0, offset: offset, diagnostic: diagnostic)
            }
            .sorted { ($0.file, $0.line, $0.offset) < ($1.file, $1.line, $1.offset) }
            .map(\.diagnostic)
    }

    // MARK: Values (measured against Ghostty 1.4.0)

    /// `10%`, `-5%`, `10.5%`, `+10%`; or a whole number, `2`, `-2`, `+3`.
    /// Not `1.5`, and no space before the `%`.
    private static func adjustment(_ value: String) -> GhosttyAppearance.MetricAdjustment? {
        if value.hasSuffix("%") {
            guard let percent = Double(value.dropLast()), percent.isFinite else { return nil }
            return .percent(percent)
        }
        guard let pixels = Int(value) else { return nil }
        return .pixels(pixels)
    }

    /// A whole number from 0 up, `true`, `false` (lowercase only), or one
    /// of the two macOS glass names.
    private static func blur(_ value: String) -> GhosttyAppearance.BackgroundBlur? {
        switch value {
        case "true": return .radius(20)
        case "false": return .radius(0)
        case "macos-glass-regular": return .glassRegular
        case "macos-glass-clear": return .glassClear
        default:
            guard let radius = Int(value), radius >= 0 else { return nil }
            return .radius(radius)
        }
    }

    /// `12`, or `2,4` (spaces around the comma allowed). Whole numbers
    /// from 0 up; not `1.5`, and not three of them.
    private static func padding(_ value: String) -> GhosttyAppearance.WindowPadding.Pair? {
        let parts = value.split(separator: ",", omittingEmptySubsequences: false).map { part in
            UInt32(part.trimmingCharacters(in: .whitespaces)).map(Int.init)
        }
        switch parts.count {
        case 1:
            guard let both = parts[0] else { return nil }
            return .init(first: both, second: both)
        case 2:
            guard let first = parts[0], let second = parts[1] else { return nil }
            return .init(first: first, second: second)
        default:
            return nil
        }
    }
}

extension GhosttyAppearance.WindowPadding {
    /// The two sides one padding key sets.
    fileprivate struct Pair {
        var first: Int
        var second: Int
    }

    /// Left and right, as `window-padding-x` gives them.
    fileprivate var horizontal: Pair {
        get { Pair(first: left, second: right) }
        set { (left, right) = (newValue.first, newValue.second) }
    }

    /// Top and bottom, as `window-padding-y` gives them.
    fileprivate var vertical: Pair {
        get { Pair(first: top, second: bottom) }
        set { (top, bottom) = (newValue.first, newValue.second) }
    }
}
