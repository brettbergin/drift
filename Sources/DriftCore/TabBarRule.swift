import Foundation

/// When a window shows its row of tabs and how they share its width.
///
/// A tab is how a document is closed, so the row shows whenever there
/// is one to close: for more than one tab, and for a single tab on a
/// file. It stays away for a window's one untitled document, which is
/// what a window has when nothing is open, and in a window opened for
/// one thing that closes with it (Quick Edit, `drift --wait`).
public enum TabBarRule {
    /// A single row with equal shares. Give up the end padding too if a
    /// pane is so narrow that it would consume most of the row.
    public static func frames(in bounds: CGRect, count: Int, inset: CGFloat, widest: CGFloat) -> [CGRect] {
        guard count > 0 else { return [] }
        let margin = min(inset, bounds.width / 4)
        let width = min(widest, (bounds.width - 2 * margin) / CGFloat(count))
        return (0..<count).map { index in
            CGRect(x: bounds.minX + margin + CGFloat(index) * width, y: bounds.minY,
                   width: width, height: bounds.height)
        }
    }

    /// Whether the row of tabs shows, for a window of `tabCount` tabs
    /// whose only tab, if it has one, is on a file or not.
    public static func shows(tabCount: Int, onlyTabHasFile: Bool, isTransient: Bool) -> Bool {
        if tabCount > 1 { return true }
        return tabCount == 1 && onlyTabHasFile && !isTransient
    }
}
