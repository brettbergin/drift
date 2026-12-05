import AppKit

/// The edge of the side, or of the Markdown preview, which can be
/// dragged to make it wider or narrower. It draws nothing until the
/// pointer is on it, and then a thin line down its middle, so that
/// there is something to aim at; the pointer says what it is for.
@MainActor
public final class SidebarHandleView: NSView {
    /// How wide it is, across the edge.
    static let width: CGFloat = 8
    /// How wide the line it draws while lit is.
    static let lineWidth: CGFloat = 2

    /// Called as a drag starts.
    var onBegin: (() -> Void)?
    /// Called as a drag goes on, with how far right of where it started
    /// the pointer is now.
    var onDrag: ((CGFloat) -> Void)?

    /// Where in the window the drag started.
    private var start: CGFloat?
    /// Whether the pointer is on it.
    private var isPointerOn = false
    /// What follows the pointer over it, for its cursor and its line.
    private var tracking: NSTrackingArea?

    /// Whether it draws its line: while the pointer is on it or it is
    /// being dragged.
    private(set) var isLit = false {
        didSet { if isLit != oldValue { needsDisplay = true } }
    }

    // A press on it is for dragging it, never for moving the window,
    // which a view that draws nothing would otherwise allow.
    override public var mouseDownCanMoveWindow: Bool { false }

    override public func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    override public func resetCursorRects() {
        addCursorRect(bounds, cursor: .resizeLeftRight)
    }

    override public func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        // A cursor update as well as the cursor rectangle: the panes'
        // text claims the half of it that is over them for its I-beam.
        let area = NSTrackingArea(
            rect: .zero, options: [.cursorUpdate, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self
        )
        addTrackingArea(area)
        tracking = area
    }

    override public func cursorUpdate(with _: NSEvent) {
        NSCursor.resizeLeftRight.set()
    }

    override public func mouseEntered(with _: NSEvent) {
        isPointerOn = true
        isLit = true
    }

    override public func mouseExited(with _: NSEvent) {
        isPointerOn = false
        isLit = start != nil
    }

    override public func mouseDown(with event: NSEvent) {
        start = event.locationInWindow.x
        isLit = true
        onBegin?()
    }

    override public func mouseDragged(with event: NSEvent) {
        guard let start else { return }
        onDrag?(event.locationInWindow.x - start)
    }

    override public func mouseUp(with event: NSEvent) {
        mouseDragged(with: event)
        start = nil
        // Let go away from it, it is no longer lit: the pointer need not
        // be where the edge ended up.
        isLit = isPointerOn && bounds.contains(convert(event.locationInWindow, from: nil))
    }

    override public func draw(_: NSRect) {
        guard isLit else { return }
        Rice.focus.withAlphaComponent(0.7).setFill()
        NSRect(x: bounds.midX - Self.lineWidth / 2, y: bounds.minY, width: Self.lineWidth, height: bounds.height).fill()
    }
}
