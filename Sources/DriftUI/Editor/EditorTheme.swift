import AppKit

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
    /// Space between the view's edge and its content (Ghostty's
    /// window-padding-x and -y).
    public var padding: CGPoint
    public var background: NSColor
    public var text: NSColor
    public var lineNumber: NSColor
    public var currentLineNumber: NSColor
    public var currentLine: NSColor
    public var selection: NSColor
    public var caret: NSColor
    /// The underline under text an input method is still composing.
    public var marked: NSColor

    public static let standard = EditorTheme(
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
}
