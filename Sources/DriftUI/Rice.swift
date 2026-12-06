import AppKit

/// The look of drift's chrome. These are ghostgrid's Catppuccin Mocha
/// accents, hard-coded for M0; M1 derives them from the theme
/// (docs/PLAN.md, section 7.2).
public enum Rice {
    public static let focus = NSColor(srgbRed: 0x89 / 255, green: 0xB4 / 255, blue: 0xFA / 255, alpha: 1) // blue
    public static let text = NSColor(srgbRed: 0xCD / 255, green: 0xD6 / 255, blue: 0xF4 / 255, alpha: 1)
    public static let subtext = NSColor(srgbRed: 0xA6 / 255, green: 0xAD / 255, blue: 0xC8 / 255, alpha: 1)

    /// The fonts the settings name (`appearance.font_family`), for what
    /// has no look of its own to ask, like the palette. The app sets it
    /// when it reads the settings, on the main thread, where it is read.
    nonisolated(unsafe) public static var families: [String] = ["JetBrainsMono NF"]

    /// The first of `families` that is installed, the system monospace
    /// otherwise. Without `families`, the ones the settings name.
    public static func mono(_ size: CGFloat, weight: NSFont.Weight = .regular, families: [String]? = nil) -> NSFont {
        // NSFontManager counts weight from 0 to 15, with 5 for regular.
        let heaviness = weight >= .bold ? 9 : weight >= .semibold ? 8 : weight >= .medium ? 6 : 5
        for family in families ?? Self.families {
            if let font = NSFontManager.shared.font(withFamily: family, traits: [], weight: heaviness, size: size)
                ?? NSFont(name: family, size: size) {
                return font
            }
        }
        return .monospacedSystemFont(ofSize: size, weight: weight)
    }
}
