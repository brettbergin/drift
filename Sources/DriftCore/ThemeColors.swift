import Foundation

/// The colors of one scheme, light or dark, as a theme defines them
/// (Themes.swift): what drift paints with, before roles (see
/// ThemeRoles.swift).
public struct ThemeColors: Equatable, Sendable {
    /// A plain scheme: the usual sixteen colors of a terminal. A theme
    /// that leaves a color out gets the one here.
    public static let plain = ThemeColors(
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
    /// and an unset cursor is the foreground.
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
