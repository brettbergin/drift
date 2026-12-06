import Foundation

/// How drift looks: fonts, spacing, cursor, and a color scheme for light
/// mode and one for dark. `Settings.appearance` makes one from the
/// `[appearance]` table of config.toml (docs/config.md), and
/// `EditorTheme` draws by it.
///
/// What `init()` gives with nothing said is a plain look for tests to
/// start from; what drift has when the config file is silent is each
/// setting's standard value, in `Settings.all`.
public struct Appearance: Equatable, Sendable {
    /// A change to the height of a line.
    public enum MetricAdjustment: Equatable, Sendable {
        /// A percentage of the font's own height; 10 makes a line a
        /// tenth taller. This is what `appearance.line_height` says.
        case percent(Double)
        /// A whole number of device pixels added to it: on a 2x display
        /// half a point each.
        case pixels(Int)
    }

    /// The space between a pane's edge and its text, in points.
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

    /// The cursor's shape, as `appearance.cursor` names it.
    public enum CursorStyle: String, Equatable, Sendable, CaseIterable {
        case block
        case bar
        case underline
        case blockHollow = "block_hollow"
    }

    /// The font's family, most preferred first; the rest are tried when
    /// the first is not installed. Empty by default: the caller picks
    /// its own monospace font.
    public var fontFamilies: [String]
    /// The text's size in points. 13 by default.
    public var fontSize: Double
    /// No change by default.
    public var cellHeightAdjustment: MetricAdjustment
    /// How opaque the background is, from 0 (clear) to 1. 1 by default.
    public var backgroundOpacity: Double
    /// 2 points on every side by default.
    public var windowPadding: WindowPadding
    /// A block by default.
    public var cursorStyle: CursorStyle
    /// How opaque a pane without the keyboard is, from 0.15 to 1 (not
    /// faded at all). 0.7 by default.
    public var unfocusedSplitOpacity: Double = 0.7
    /// The line between panes. Nil by default: the caller picks one
    /// that suits the background.
    public var splitDividerColor: RGBColor?
    /// The scheme for light mode and the one for dark mode. With only
    /// one, it is used in both modes; with neither, the caller uses its
    /// own colors.
    public var light: ThemeColors?
    public var dark: ThemeColors?

    public init(
        fontFamilies: [String] = [],
        fontSize: Double = 13,
        cellHeightAdjustment: MetricAdjustment = .percent(0),
        backgroundOpacity: Double = 1,
        windowPadding: WindowPadding = WindowPadding(left: 2, right: 2, top: 2, bottom: 2),
        cursorStyle: CursorStyle = .block,
        light: ThemeColors? = nil,
        dark: ThemeColors? = nil
    ) {
        self.fontFamilies = fontFamilies
        self.fontSize = fontSize
        self.cellHeightAdjustment = cellHeightAdjustment
        self.backgroundOpacity = backgroundOpacity
        self.windowPadding = windowPadding
        self.cursorStyle = cursorStyle
        self.light = light
        self.dark = dark
    }
}
