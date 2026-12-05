import AppKit
import DriftCore

// A tab dragged off its window's bar and let go of over another
// window's: the tab moves there. The windows it may go to are
// `tabDropTargets`; where along the row it goes is `TabOrder`'s.

extension EditorWindowController {
    /// Moves the tab at `index` to the window whose bar `point`, on the
    /// screen, is over, if there is one in front there.
    func dropTab(_ index: Int, at point: CGPoint) {
        guard tabs.indices.contains(index) else { return }
        // Let go of over this window, off its bar: nowhere to go.
        if let window, window.frame.contains(point) { return }
        for other in tabDropTargets() where other !== self {
            guard let otherWindow = other.window, otherWindow.frame.contains(point) else { continue }
            // The window in front there takes it, or nothing does.
            guard let gap = other.tabDropGap(atScreen: point) else { return }
            move(tabs[index], to: other, at: gap)
            if otherWindow.isVisible { otherWindow.makeKeyAndOrderFront(nil) }
            return
        }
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
}
