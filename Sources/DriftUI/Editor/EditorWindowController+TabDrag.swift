import AppKit
import DriftCore

// A tab dragged off its window's bar and let go of over another
// window's: the tab moves there. The windows it may go to are
// `tabDropTargets`; where along the row it goes is `TabOrder`'s.
// Let go of anywhere else, it becomes a window of its own, as Move
// Tab to New Window makes it one: the app makes the window
// (`newWindow`), and where it goes is `tornOffFrame`'s.

extension EditorWindowController {
    /// Moves the tab at `index` to the window whose bar `point`, on the
    /// screen, is over, if there is one in front there; and anywhere
    /// else, to a window of its own there.
    func dropTab(_ index: Int, at point: CGPoint) {
        guard strip.indices.contains(index) else { return }
        // Let go of over this window's own bar, or its title bar: it
        // stays.
        if tabDropGap(atScreen: point) != nil { return }
        for other in tabDropTargets() {
            guard let otherWindow = other.window, otherWindow.frame.contains(point) else { continue }
            // The window in front there takes it on its bar, and no
            // window behind that one does.
            guard other !== self, let gap = other.tabDropGap(atScreen: point) else { break }
            move(item: strip[index], to: other, at: gap)
            if otherWindow.isVisible { otherWindow.makeKeyAndOrderFront(nil) }
            return
        }
        moveToNewWindow(item: strip[index], at: point)
    }

    /// The gap of this window's row a tab let go of at `point`, on the
    /// screen, goes in: nil unless `point` is over the tab bar, where
    /// the bar would be while it is hidden, or the title bar above it.
    func tabDropGap(atScreen point: CGPoint) -> Int? {
        guard let window, !isQuickEdit, !isTransient, window.frame.contains(point) else { return nil }
        let local = tabBar.convert(window.convertPoint(fromScreen: point), from: nil)
        // The bar is flipped: above it is less than its top.
        guard local.y <= tabBar.bounds.minY + tabBar.barHeight,
              local.x >= tabBar.bounds.minX, local.x <= tabBar.bounds.maxX
        else { return nil }
        return tabBar.gapAlong(local.x)
    }

    // MARK: A window of its own

    /// Where the pointer that let a tab go holds the window made for
    /// it, from the window's top left corner: in its title bar.
    public static let tornOffGrip = CGSize(width: 60, height: 14)

    /// The frame of a window of `size` made for a tab let go of at
    /// `point`, on the screen: its title bar under the pointer, moved
    /// as far as it takes to be within `area` (what can be seen of the
    /// screen it was let go on), and its title bar there if it is
    /// bigger than that.
    public static func tornOffFrame(size: CGSize, droppedAt point: CGPoint, within area: CGRect?) -> CGRect {
        var frame = CGRect(
            x: point.x - tornOffGrip.width, y: point.y + tornOffGrip.height - size.height,
            width: size.width, height: size.height
        )
        guard let area else { return frame }
        // The left and the top are settled last: they win.
        frame.origin.x = max(min(frame.minX, area.maxX - size.width), area.minX)
        frame.origin.y = min(max(frame.minY, area.minY), area.maxY - size.height)
        return frame
    }

    /// What can be seen of the screen `point` is on, if it is on one.
    static func screenArea(at point: CGPoint) -> CGRect? {
        NSScreen.screens.first { $0.frame.contains(point) }?.visibleFrame
    }

    /// Takes `tab` out to a window of its own, as big as this one and
    /// on the same folder, and answers with the window it is in then:
    /// the same document, with its unsaved text, its undo, its cursors
    /// and scroll, and a task still running in it. With a `point`, on
    /// the screen, the window is put where a tab let go of there puts
    /// it (`tornOffFrame`); with none, where the app puts a new one.
    ///
    /// The only tab of a window has a window of its own already: that
    /// window moves to `point`, and no other is made. Nil, and nothing
    /// done, in a window that is being waited on or a Quick Edit one,
    /// and where there is nothing to make a window (`newWindow`).
    @discardableResult
    public func moveToNewWindow(_ tab: WindowTab, at point: CGPoint? = nil) -> EditorWindowController? {
        guard let window, !isTransient, !isQuickEdit, tabs.contains(where: { $0 === tab }) else { return nil }
        let size = window.frame.size
        guard tabs.count > 1 else {
            if let point {
                window.setFrame(Self.tornOffFrame(size: size, droppedAt: point, within: Self.screenArea(at: point)), display: true)
                onStateChange?()
            }
            return self
        }
        // A window is made on a document: an empty one, which goes
        // once the tab is there.
        guard let newWindow, let blank = try? EditorDocument.untitled(in: editorDocument.session) else { return nil }
        guard let fresh = newWindow(blank), fresh !== self, let freshWindow = fresh.window else {
            try? blank.close()
            return nil
        }
        if let workspace { fresh.openFolder(workspace) }
        fresh.wrapsLines = wrapsLines
        let frame = if let point {
            Self.tornOffFrame(size: size, droppedAt: point, within: Self.screenArea(at: point))
        } else {
            // Where the app put it, top left corner kept.
            CGRect(x: freshWindow.frame.minX, y: freshWindow.frame.maxY - size.height, width: size.width, height: size.height)
        }
        freshWindow.setFrame(frame, display: true)
        // A scroll position only means something in a pane that has
        // its size.
        freshWindow.layoutIfNeeded()
        move(tab, to: fresh, at: 0)
        guard fresh.tabs.contains(where: { $0 === tab }) else {
            freshWindow.close()
            return nil
        }
        if let placeholder = fresh.tabs.first(where: { $0.id == blank.id }) { fresh.close(placeholder) }
        if freshWindow.isVisible { freshWindow.makeKeyAndOrderFront(nil) }
        return fresh
    }

    /// Takes `tab` out to a window of its own, as `moveToNewWindow(_:at:)`
    /// takes a document's; a Markdown preview goes with its file, and is
    /// shown there, with the keyboard.
    @discardableResult
    public func moveToNewWindow(item tab: any PaneTab, at point: CGPoint? = nil) -> EditorWindowController? {
        if tab is FlowConsoleTab {
            // A console is of a folder of this window: it stays.
            NSSound.beep()
            return nil
        }
        guard let preview = tab as? MarkdownPreviewTab else {
            return (tab as? WindowTab).flatMap { moveToNewWindow($0, at: point) }
        }
        let source = preview.source
        guard let there = moveToNewWindow(source, at: point) else { return nil }
        if let moved = there.markdownPreview(of: source) { there.select(moved) }
        return there
    }

    /// Move Tab to New Window: the tab that is showing, to a window of
    /// its own.
    @objc public func moveTabToNewWindow(_: Any?) {
        moveToNewWindow(item: currentItem)
    }
}
