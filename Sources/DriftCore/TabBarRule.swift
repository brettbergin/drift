/// When a window shows its row of tabs.
///
/// A tab is how a document is closed, so the row shows whenever there
/// is one to close: for more than one tab, and for a single tab on a
/// file. It stays away for a window's one untitled document, which is
/// what a window has when nothing is open, and in a window opened for
/// one thing that closes with it (Quick Edit, `drift --wait`).
public enum TabBarRule {
    /// Whether the row of tabs shows, for a window of `tabCount` tabs
    /// whose only tab, if it has one, is on a file or not.
    public static func shows(tabCount: Int, onlyTabHasFile: Bool, isTransient: Bool) -> Bool {
        if tabCount > 1 { return true }
        return tabCount == 1 && onlyTabHasFile && !isTransient
    }
}
