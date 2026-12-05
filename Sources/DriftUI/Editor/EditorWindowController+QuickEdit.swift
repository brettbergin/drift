import AppKit
import DriftCore

// Quick Edit: a small window on one file, for a quick look that became
// an edit. It is an editor window like any other, made small and kept
// out of the session; Escape closes it, and Open in Full Window makes
// it a window of the IDE on the file's project.

extension EditorWindowController {
    /// How large a Quick Edit window's content is.
    public static let quickEditSize = NSSize(width: 760, height: 460)
    /// How large a window of the IDE's content is to begin with.
    public static let fullSize = NSSize(width: 1100, height: 720)

    /// Makes this a Quick Edit window: small, in the middle of the
    /// screen, and no part of the session that is saved, since it is
    /// there for one file and one moment.
    public func beQuickEdit() {
        isQuickEdit = true
        isTransient = true
        window?.setContentSize(Self.quickEditSize)
        window?.center()
        updateSubtitle()
        // A window that small has no room for the breadcrumbs.
        refresh()
    }

    /// Makes a Quick Edit window a window of the IDE: full size, on the
    /// project its file belongs to if it belongs to one, and part of
    /// the session from here on. The document is the same one, so what
    /// was typed is still there, saved or not.
    @objc public func openInFullWindow(_: Any?) {
        guard isQuickEdit else { return }
        isQuickEdit = false
        isTransient = false
        window?.setContentSize(Self.fullSize)
        window?.center()
        if let path = currentTab.path, let root = ProjectRoot.find(for: path),
           let workspace = try? Workspace.open(path: root, in: editorDocument.session) {
            openFolder(workspace)
        } else {
            updateSubtitle()
        }
        onPromote?(self)
        refresh()
        onStateChange?()
    }

    /// What Escape does in a pane, beyond what the pane does with it
    /// itself: puts the find bar away if it is up, and otherwise
    /// closes a Quick Edit window, asking first about changes that are
    /// not saved. False if Escape is not this window's to use.
    func escapePressed() -> Bool {
        if !findBar.isHidden {
            hideFind(nil)
            return true
        }
        guard isQuickEdit, let window else { return false }
        if windowShouldClose(window) { window.close() }
        return true
    }
}
