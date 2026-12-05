import AppKit

/// The sidebar's edge, which can be dragged to make the sidebar wider
/// or narrower. It draws nothing; the pointer says what it is for.
@MainActor
public final class SidebarHandleView: NSView {
    /// How wide it is, across the edge.
    static let width: CGFloat = 8

    /// Called as a drag starts.
    var onBegin: (() -> Void)?
    /// Called as a drag goes on, with how far right of where it started
    /// the pointer is now.
    var onDrag: ((CGFloat) -> Void)?

    /// Where in the window the drag started.
    private var start: CGFloat?

    override public func resetCursorRects() {
        addCursorRect(bounds, cursor: .resizeLeftRight)
    }

    override public func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    override public func mouseDown(with event: NSEvent) {
        start = event.locationInWindow.x
        onBegin?()
    }

    override public func mouseDragged(with event: NSEvent) {
        guard let start else { return }
        onDrag?(event.locationInWindow.x - start)
    }

    override public func mouseUp(with event: NSEvent) {
        mouseDragged(with: event)
        start = nil
    }
}
