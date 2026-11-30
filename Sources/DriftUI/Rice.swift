import AppKit

/// The look of drift's chrome. These are ghostgrid's Catppuccin Mocha
/// accents, hard-coded for M0; M1 derives them from the Ghostty config
/// (docs/PLAN.md, section 7.2).
public enum Rice {
    public static let focus = NSColor(srgbRed: 0x89 / 255, green: 0xB4 / 255, blue: 0xFA / 255, alpha: 1) // blue
    public static let text = NSColor(srgbRed: 0xCD / 255, green: 0xD6 / 255, blue: 0xF4 / 255, alpha: 1)
    public static let subtext = NSColor(srgbRed: 0xA6 / 255, green: 0xAD / 255, blue: 0xC8 / 255, alpha: 1)

    /// The Ghostty font when it is installed, the system monospace otherwise.
    public static func mono(_ size: CGFloat, weight: NSFont.Weight = .regular) -> NSFont {
        NSFont(name: "JetBrainsMono NF", size: size) ?? .monospacedSystemFont(ofSize: size, weight: weight)
    }
}
