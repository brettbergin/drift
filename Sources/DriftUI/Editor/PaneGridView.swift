import AppKit
import DriftCore
import QuartzCore

/// The panes of a split window: one view for each pane of a `PaneLayout`,
/// placed where the layout says, with a line between them that can be
/// dragged.
///
/// The layout decides everything; this view only follows it. Changes that
/// rearrange the panes (a split, a close, a zoom, equalizing) move with
/// ghostgrid's curves. Dragging a divider does not: it tracks the pointer.
@MainActor
public final class PaneGridView: NSView {
    /// How the grid is divided. Changed only through the methods here.
    public private(set) var arrangement = PaneLayout()
    private var views: [PaneLayout.Pane: NSView]
    private var handles: [DividerHandle] = []
    /// What sits across the top of a pane, above its view: its tab bar
    /// while the window is split.
    private var headers: [PaneLayout.Pane: NSView] = [:]

    /// How tall a pane's header is. The view under it has the rest.
    public var headerHeight: CGFloat = 0 {
        didSet { if headerHeight != oldValue { needsLayout = true } }
    }

    /// How rearrangements move. `.off` jumps.
    public var animation = AnimationStyle.springy
    /// The line between panes.
    public var dividerColor = NSColor(white: 0.36, alpha: 1) {
        didSet { for handle in handles { handle.color = dividerColor } }
    }

    /// Called after the layout changed in a way a saved session records:
    /// a divider moved.
    public var onLayoutChange: (() -> Void)?

    /// The space between panes, where the divider is drawn.
    static let gap: CGFloat = 1
    /// How far to each side of a divider the pointer still grabs it.
    static let grabMargin: CGFloat = 3

    /// A grid of one pane, pane 0, showing `view`.
    public init(first view: NSView) {
        views = [0: view]
        super.init(frame: .zero)
        addSubview(view)
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public var isFlipped: Bool { true }

    public func view(for pane: PaneLayout.Pane) -> NSView? {
        views[pane]
    }

    public func pane(of view: NSView) -> PaneLayout.Pane? {
        views.first { $0.value === view }?.key
    }

    public func header(for pane: PaneLayout.Pane) -> NSView? {
        headers[pane]
    }

    /// Puts `header` across the top of `pane`, in place of the one that
    /// was there; nil takes it away.
    public func setHeader(_ header: NSView?, for pane: PaneLayout.Pane) {
        guard headers[pane] !== header else { return }
        headers.removeValue(forKey: pane)?.removeFromSuperview()
        if let header {
            headers[pane] = header
            addSubview(header)
        }
        needsLayout = true
    }

    // MARK: Changing the panes

    /// Splits `pane` and shows `view` in the new half, which grows out of
    /// the edge it was split toward. Returns the new pane, or nil (and
    /// `view` is not taken) if the layout refuses.
    @discardableResult
    public func split(_ pane: PaneLayout.Pane, toward direction: PaneLayout.Direction, adding view: NSView) -> PaneLayout.Pane? {
        var start = shownFrames()
        guard let new = arrangement.split(pane, toward: direction) else { return nil }
        views[new] = view
        addSubview(view, positioned: .below, relativeTo: nil)
        if let old = start[pane] {
            start[new] = switch direction {
            case .right: CGRect(x: old.maxX, y: old.minY, width: 0, height: old.height)
            case .left: CGRect(x: old.minX, y: old.minY, width: 0, height: old.height)
            case .down: CGRect(x: old.minX, y: old.maxY, width: old.width, height: 0)
            case .up: CGRect(x: old.minX, y: old.minY, width: old.width, height: 0)
            }
        }
        rearrange(from: start)
        return new
    }

    /// Closes `pane` and removes its view. Returns the pane that should
    /// take the keyboard, or nil if the layout refuses (the last pane).
    @discardableResult
    public func close(_ pane: PaneLayout.Pane) -> PaneLayout.Pane? {
        let start = shownFrames()
        guard let heir = arrangement.close(pane) else { return nil }
        views.removeValue(forKey: pane)?.removeFromSuperview()
        headers.removeValue(forKey: pane)?.removeFromSuperview()
        rearrange(from: start)
        return heir
    }

    /// Shows `view` in `pane` in place of the view that was there,
    /// where that one was.
    public func replace(_ pane: PaneLayout.Pane, with view: NSView) {
        guard let old = views[pane], old !== view else { return }
        view.frame = old.frame
        view.isHidden = old.isHidden
        views[pane] = view
        addSubview(view, positioned: .below, relativeTo: nil)
        old.removeFromSuperview()
        needsLayout = true
    }

    /// Gives `pane` the whole grid, or gives it back.
    public func toggleZoom(_ pane: PaneLayout.Pane) {
        let start = shownFrames()
        arrangement.toggleZoom(pane)
        rearrange(from: start)
    }

    /// Ends a zoom, if there is one.
    public func unzoom() {
        if let zoomed = arrangement.zoomed { toggleZoom(zoomed) }
    }

    public func equalize() {
        let start = shownFrames()
        arrangement.equalize()
        rearrange(from: start)
        onLayoutChange?()
    }

    /// Moves the divider nearest `pane` across `direction` by `points`.
    @discardableResult
    public func resize(_ pane: PaneLayout.Pane, toward direction: PaneLayout.Direction, by points: CGFloat) -> Bool {
        guard arrangement.resize(pane, toward: direction, by: points, in: bounds, gap: Self.gap) else { return false }
        rearrange(from: nil)
        onLayoutChange?()
        return true
    }

    /// Puts the divider of the split at `path` at `position`, a
    /// coordinate of this view along that split.
    public func moveDivider(_ path: [Int], to position: CGFloat) {
        arrangement.moveDivider(path, to: position, in: bounds, gap: Self.gap)
        rearrange(from: nil)
        onLayoutChange?()
    }

    /// Replaces everything with `layout`, showing `views` in its panes in
    /// reading order. False, and nothing changes, unless there is exactly
    /// one view for each pane.
    @discardableResult
    public func restore(_ saved: PaneLayout, views newViews: [NSView]) -> Bool {
        let panes = saved.panes
        guard panes.count == newViews.count else { return false }
        for (_, view) in views where !newViews.contains(where: { $0 === view }) {
            view.removeFromSuperview()
        }
        for header in headers.values { header.removeFromSuperview() }
        headers = [:]
        arrangement = saved
        views = Dictionary(uniqueKeysWithValues: zip(panes, newViews))
        for view in newViews where view.superview !== self {
            addSubview(view, positioned: .below, relativeTo: nil)
        }
        rearrange(from: nil)
        return true
    }

    // MARK: Placing

    /// Where each pane that is showing is now.
    private func shownFrames() -> [PaneLayout.Pane: CGRect] {
        // A pane is its header and its view together.
        views.filter { !$0.value.isHidden }.reduce(into: [:]) { frames, entry in
            let header = headers[entry.key].map { $0.isHidden ? CGRect.null : $0.frame } ?? .null
            frames[entry.key] = entry.value.frame.union(header)
        }
    }

    /// A move in progress: where each pane started, and when.
    private var flight: (from: [PaneLayout.Pane: CGRect], started: CFTimeInterval, duration: Double)?
    private var link: CADisplayLink?

    /// Places the panes as the layout now has them, moving there from
    /// `start` if given and the grid is on screen.
    private func rearrange(from start: [PaneLayout.Pane: CGRect]?) {
        let duration = animation.duration * AnimationStyle.slowdown
        if let start, window != nil, duration > 0 {
            flight = (start, CACurrentMediaTime(), duration)
            if link == nil {
                let link = displayLink(target: self, selector: #selector(step(_:)))
                link.add(to: .main, forMode: .common)
                self.link = link
            }
        } else {
            land()
        }
        needsLayout = true
        place()
    }

    private func land() {
        flight = nil
        link?.invalidate()
        link = nil
    }

    @objc private func step(_: CADisplayLink) {
        place()
    }

    override public func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window == nil { land() }
    }

    override public func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        needsLayout = true
    }

    override public func layout() {
        super.layout()
        place()
    }

    private func place() {
        let target = arrangement.frames(in: bounds, gap: Self.gap)
        var progress = 1.0
        if let flight {
            let elapsed = CACurrentMediaTime() - flight.started
            if elapsed >= flight.duration {
                land()
            } else {
                progress = animation.value(at: elapsed / flight.duration)
            }
        }
        for (pane, view) in views {
            let header = headers[pane]
            guard let end = target[pane] else {
                // Another pane is zoomed over this one.
                view.isHidden = true
                header?.isHidden = true
                continue
            }
            view.isHidden = false
            var frame = if let flight, let from = flight.from[pane] {
                Self.between(from, end, progress)
            } else {
                end
            }
            if let header {
                // The header across the top; the pane's view under it.
                let height = min(headerHeight, frame.height)
                header.isHidden = false
                header.frame = CGRect(x: frame.minX, y: frame.minY, width: frame.width, height: height)
                frame = CGRect(x: frame.minX, y: frame.minY + height, width: frame.width, height: frame.height - height)
            }
            view.frame = frame
        }
        // Dividers sit still; they are out of the way while panes move.
        placeHandles(flight == nil ? arrangement.dividers(in: bounds, gap: Self.gap) : [])
    }

    /// `from` moved `progress` of the way to `to`. A springy curve passes
    /// 1 for a moment; a size never goes below nothing.
    private static func between(_ from: CGRect, _ to: CGRect, _ progress: Double) -> CGRect {
        func mix(_ a: CGFloat, _ b: CGFloat) -> CGFloat { a + (b - a) * CGFloat(progress) }
        return CGRect(
            x: mix(from.minX, to.minX).rounded(), y: mix(from.minY, to.minY).rounded(),
            width: max(0, mix(from.width, to.width)).rounded(), height: max(0, mix(from.height, to.height)).rounded()
        )
    }

    private func placeHandles(_ dividers: [PaneLayout.Divider]) {
        while handles.count > dividers.count {
            handles.removeLast().removeFromSuperview()
        }
        while handles.count < dividers.count {
            let handle = DividerHandle(grid: self, color: dividerColor)
            handles.append(handle)
            addSubview(handle)
        }
        for (handle, divider) in zip(handles, dividers) {
            handle.path = divider.path
            handle.axis = divider.axis
            let margin = Self.grabMargin
            let frame = divider.axis == .horizontal
                ? divider.frame.insetBy(dx: -margin, dy: 0)
                : divider.frame.insetBy(dx: 0, dy: -margin)
            if handle.frame != frame {
                handle.frame = frame
                handle.needsDisplay = true
                window?.invalidateCursorRects(for: handle)
            }
        }
    }
}

/// The line between two panes, with room on each side to grab it.
/// Dragging it moves the divider; a double click equalizes the panes.
@MainActor
private final class DividerHandle: NSView {
    private weak var grid: PaneGridView?
    var path: [Int] = []
    var axis = PaneLayout.Axis.horizontal {
        didSet { if axis != oldValue { needsDisplay = true } }
    }

    var color: NSColor {
        didSet { needsDisplay = true }
    }

    /// Where on the handle the drag took hold, so the divider does not
    /// jump to the pointer.
    private var grabbedAt: CGFloat = 0

    init(grid: PaneGridView, color: NSColor) {
        self.grid = grid
        self.color = color
        super.init(frame: .zero)
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override var isFlipped: Bool { true }

    override func draw(_: NSRect) {
        color.setFill()
        let margin = PaneGridView.grabMargin
        (axis == .horizontal ? bounds.insetBy(dx: margin, dy: 0) : bounds.insetBy(dx: 0, dy: margin)).fill()
    }

    override func resetCursorRects() {
        addCursorRect(bounds, cursor: axis == .horizontal ? .resizeLeftRight : .resizeUpDown)
    }

    override func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    private func position(of event: NSEvent) -> CGFloat {
        guard let grid else { return 0 }
        let point = grid.convert(event.locationInWindow, from: nil)
        return axis == .horizontal ? point.x : point.y
    }

    override func mouseDown(with event: NSEvent) {
        if event.clickCount == 2 {
            grid?.equalize()
            return
        }
        // The divider itself starts a margin in from the handle's edge.
        let edge = (axis == .horizontal ? frame.minX : frame.minY) + PaneGridView.grabMargin
        grabbedAt = position(of: event) - edge
    }

    override func mouseDragged(with event: NSEvent) {
        grid?.moveDivider(path, to: position(of: event) - grabbedAt)
    }
}
