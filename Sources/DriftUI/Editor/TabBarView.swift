import AppKit
import DriftCore

/// The row of tabs across the top of a window: one for each document
/// open in it. Clicking a tab shows its document in the pane with the
/// keyboard; clicking its close mark, or clicking it with the middle
/// button, closes it. Dragging a tab along the bar puts it somewhere
/// else in the row; letting go of it off the bar hands it to whoever
/// listens, to put in another window.
///
/// Tabs are one width, and share the bar when there are more of them
/// than fit at the width a tab likes to be.
@MainActor
public final class TabBarView: NSView {
    /// One tab, as the bar shows it.
    public struct Item: Equatable, Sendable {
        public var title: String
        /// Whether its document has unsaved changes.
        public var isDirty: Bool
        /// Whether its document is the one the pane with the keyboard
        /// shows.
        public var isCurrent: Bool
        /// Whether its file is only being looked at, from a search: it
        /// gives way to the next one looked at. Its title slants.
        public var isPreview: Bool

        public init(title: String, isDirty: Bool, isCurrent: Bool, isPreview: Bool = false) {
            self.title = title
            self.isDirty = isDirty
            self.isCurrent = isCurrent
            self.isPreview = isPreview
        }
    }

    /// How tall the bar is, at its usual size; `barHeight` is at its
    /// look's.
    public static let height: CGFloat = 28
    /// How wide a tab is when there is room, at the usual size.
    public static let widestTab: CGFloat = 180
    /// Space at each end of the bar.
    private static let inset: CGFloat = 8
    /// The side of the square a close mark is clicked in.
    private static let closeSize: CGFloat = 16

    /// The tabs, in order.
    public var items: [Item] = [] {
        didSet {
            if items != oldValue {
                hovered = nil
                needsDisplay = true
                if !accessibleTabs.isEmpty { NSAccessibility.post(element: self, notification: .layoutChanged) }
            }
        }
    }

    public var theme: EditorTheme {
        didSet { needsDisplay = true }
    }

    /// Called with the number of the tab that was clicked.
    public var onSelect: ((Int) -> Void)?
    /// Called with the number of the tab whose close mark was clicked.
    public var onClose: ((Int) -> Void)?
    /// Called with the number of a tab dragged along the bar and the
    /// gap it was let go in (see `TabOrder`), when that moves it.
    public var onMove: ((Int, Int) -> Void)?
    /// Called with the number of a tab dragged off the bar and where on
    /// the screen it was let go.
    public var onDropOutside: ((Int, CGPoint) -> Void)?
    /// The menu for the tab with this number, which a right click is
    /// on.
    public var onMenu: ((Int) -> NSMenu?)?

    /// A tab being pressed or dragged: which, where the press was, and
    /// once it has moved far enough to be a drag, the gap it would go
    /// in, nil while it is off the bar.
    private struct Drag {
        var index: Int
        var start: CGPoint
        var dragging = false
        var gap: Int?
    }

    private var drag: Drag? {
        didSet { needsDisplay = true }
    }

    /// How far a press moves before it is a drag rather than a click.
    private static let dragDistance: CGFloat = 4

    /// The tab the pointer is over, whose close mark is emphasized.
    private var hovered: Int? {
        didSet {
            if hovered != oldValue {
                toolTip = hovered.map { items[$0].title }
                needsDisplay = true
            }
        }
    }

    private var tracking: NSTrackingArea?

    public init(theme: EditorTheme) {
        self.theme = theme
        super.init(frame: .zero)
        clipsToBounds = true
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public var isFlipped: Bool { true }

    // MARK: Where things are

    /// How tall the bar is, at its look's size.
    public var barHeight: CGFloat {
        theme.scaled(Self.height)
    }

    /// What a tab's name is drawn in: a little heavier on the tab that
    /// is shown, slanted on one only being looked at.
    func titleFont(for item: Item) -> NSFont {
        let font = theme.mono(11.5, weight: item.isCurrent ? .medium : .regular)
        return item.isPreview ? NSFontManager.shared.convert(font, toHaveTrait: .italicFontMask) : font
    }

    private var accessibleTabs: [AccessibleItem] = []

    public override func isAccessibilityElement() -> Bool { true }
    public override func accessibilityRole() -> NSAccessibility.Role? { .tabGroup }
    public override func accessibilityLabel() -> String? { "Documents" }
    public override func accessibilityTabs() -> [Any]? { accessibilityChildren() }

    public override func accessibilityChildren() -> [Any]? {
        let frames = tabFrames()
        accessibleTabs = items.indices.map { index in
            let item = items[index]
            let node = accessibleTabs.indices.contains(index) ? accessibleTabs[index] : AccessibleItem()
            node.configure(in: self, frame: frames[index], label: item.title + (item.isDirty ? ", unsaved" : ""),
                           role: .radioButton, selected: item.isCurrent)
            node.setAccessibilityValue(item.isCurrent)
            node.press = { [weak self] in
                guard let self, self.items.indices.contains(index) else { return false }
                self.onSelect?(index)
                return true
            }
            node.setAccessibilityCustomActions([NSAccessibilityCustomAction(name: "Close tab") { [weak self] in
                guard let self, self.items.indices.contains(index) else { return false }
                self.onClose?(index)
                return true
            }])
            return node
        }
        return accessibleTabs
    }

    /// Drawing, accessibility and mouse tracking all use the live bounds.
    func tabFrames() -> [CGRect] {
        TabBarRule.frames(in: bounds, count: items.count, inset: theme.scaled(Self.inset),
                          widest: theme.scaled(Self.widestTab))
    }

    /// Where the close mark of tab number `index` is.
    func closeFrame(_ index: Int) -> CGRect {
        guard let frame = tabFrames()[safe: index] else { return .zero }
        return closeFrame(in: frame)
    }

    private func closeFrame(in tab: CGRect) -> CGRect {
        let size = theme.scaled(Self.closeSize)
        // On a tab too narrow for a name and a mark, the mark gives way.
        guard tab.width >= size * 5 else { return .zero }
        return CGRect(x: tab.maxX - size - 6 * theme.scale, y: tab.midY - size / 2, width: size, height: size)
    }

    private func tab(at point: CGPoint) -> Int? {
        tabFrames().firstIndex { $0.contains(point) }
    }

    // MARK: The mouse

    /// What a click at `point` does.
    func click(at point: CGPoint) {
        guard let index = tab(at: point) else { return }
        if closeFrame(index).contains(point) {
            onClose?(index)
        } else {
            onSelect?(index)
        }
    }

    override public func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        // Capture the hit before Close removes a tab.
        defer { click(at: point) }
        if let index = tab(at: point), !closeFrame(index).contains(point), items.indices.contains(index) {
            drag = Drag(index: index, start: point)
        } else {
            drag = nil
        }
    }

    /// The gap a tab let go at `point` goes in, or nil if `point` is
    /// off the bar.
    func gap(at point: CGPoint) -> Int? {
        // A little above and below the bar still counts as on it.
        let slack = bounds.height / 2
        guard point.y >= bounds.minY - slack, point.y <= bounds.maxY + slack,
              point.x >= bounds.minX, point.x <= bounds.maxX
        else { return nil }
        return gapAlong(point.x)
    }

    /// The gap nearest `x` along the row, wherever it is.
    func gapAlong(_ x: CGFloat) -> Int {
        let frames = tabFrames()
        guard let first = frames.first else { return 0 }
        return TabOrder.gap(at: Double(x), start: Double(first.minX), width: Double(first.width), count: frames.count)
    }

    override public func mouseDragged(with event: NSEvent) {
        guard var drag else { return }
        let point = convert(event.locationInWindow, from: nil)
        if !drag.dragging {
            guard hypot(point.x - drag.start.x, point.y - drag.start.y) >= Self.dragDistance else { return }
            drag.dragging = true
        }
        drag.gap = gap(at: point)
        self.drag = drag
    }

    override public func mouseUp(with event: NSEvent) {
        guard let drag, drag.dragging else {
            self.drag = nil
            return
        }
        self.drag = nil
        let point = convert(event.locationInWindow, from: nil)
        if let gap = gap(at: point) {
            if TabOrder.moves(from: drag.index, to: gap) { onMove?(drag.index, gap) }
        } else if let window {
            onDropOutside?(drag.index, window.convertPoint(toScreen: event.locationInWindow))
        }
    }

    override public func otherMouseDown(with event: NSEvent) {
        if let index = tab(at: convert(event.locationInWindow, from: nil)) {
            onClose?(index)
        }
    }

    override public func menu(for event: NSEvent) -> NSMenu? {
        menu(at: convert(event.locationInWindow, from: nil))
    }

    /// The menu a right click at `point` shows: the tab's there, and
    /// none between tabs.
    func menu(at point: CGPoint) -> NSMenu? {
        guard let index = tab(at: point) else { return nil }
        return onMenu?(index)
    }

    override public func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    override public func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(
            rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self
        )
        addTrackingArea(area)
        tracking = area
    }

    override public func mouseEntered(with event: NSEvent) {
        hovered = tab(at: convert(event.locationInWindow, from: nil))
    }

    override public func mouseMoved(with event: NSEvent) {
        hovered = tab(at: convert(event.locationInWindow, from: nil))
    }

    override public func mouseExited(with _: NSEvent) {
        hovered = nil
    }

    // MARK: Drawing

    override public func draw(_ dirtyRect: NSRect) {
        let frames = tabFrames()
        // Everything across a tab is as much bigger as the bar.
        let scale = theme.scale
        for (index, item) in items.enumerated() {
            let frame = frames[index]
            guard frame.intersects(dirtyRect) else { continue }
            let color = item.isCurrent ? theme.text : theme.statusText
            // Below one character, keep a distinct mark for each document.
            if frame.width < 14 * scale {
                let width = min(frame.width * 0.6, 4 * scale)
                let height: CGFloat = (item.isCurrent ? 16 : hovered == index ? 12 : 8) * scale
                let mark = CGRect(x: frame.midX - width / 2, y: frame.midY - height / 2, width: width, height: height)
                (item.isDirty ? theme.caret : color).setFill()
                NSBezierPath(roundedRect: mark, xRadius: width / 2, yRadius: width / 2).fill()
                continue
            }
            let closes = closeFrame(in: frame)
            let compact = closes.isEmpty
            if item.isCurrent || (compact && hovered == index) {
                // Also highlight a hovered tab when there is no close mark to emphasize.
                let pill = NSBezierPath(
                    roundedRect: frame.insetBy(dx: 2 * scale, dy: 4 * scale), xRadius: 6 * scale, yRadius: 6 * scale
                )
                theme.text.withAlphaComponent(item.isCurrent ? 0.10 : 0.05).setFill()
                pill.fill()
            }
            let padding = compact ? 3 * scale : 12 * scale
            var textStart = frame.minX + padding

            // Put the unsaved dot below a compact title to leave room for the name.
            if item.isDirty {
                let dot = compact
                    ? CGRect(x: frame.midX - 2 * scale, y: frame.maxY - 5 * scale, width: 4 * scale, height: 4 * scale)
                    : CGRect(x: textStart, y: frame.midY - 3 * scale, width: 6 * scale, height: 6 * scale)
                color.withAlphaComponent(0.8).setFill()
                NSBezierPath(ovalIn: dot).fill()
                if !compact { textStart += 12 * scale }
            }

            let style = NSMutableParagraphStyle()
            style.alignment = compact ? .center : .left
            // Keep more of the filename visible when many tabs share an extension.
            style.lineBreakMode = frame.width < 100 * scale ? .byTruncatingTail : .byTruncatingMiddle
            // A file only being looked at: its name slants.
            let font = titleFont(for: item)
            let name = frame.width < 28 * scale ? String(item.title.prefix(1)) : item.title
            let title = NSAttributedString(string: name, attributes: [
                .font: font, .foregroundColor: color, .paragraphStyle: style,
                // For a font with no slanted face of its own.
                .obliqueness: item.isPreview && !font.fontDescriptor.symbolicTraits.contains(.italic) ? 0.18 : 0,
            ])
            let textEnd = compact ? frame.maxX - padding : closes.minX - 6 * scale
            let height = title.size().height
            title.draw(in: CGRect(x: textStart, y: frame.midY - height / 2, width: max(0, textEnd - textStart), height: height))

            if !compact {
                let mark = closes.insetBy(dx: 5 * scale, dy: 5 * scale)
                let cross = NSBezierPath()
                cross.move(to: CGPoint(x: mark.minX, y: mark.minY))
                cross.line(to: CGPoint(x: mark.maxX, y: mark.maxY))
                cross.move(to: CGPoint(x: mark.maxX, y: mark.minY))
                cross.line(to: CGPoint(x: mark.minX, y: mark.maxY))
                cross.lineWidth = 1.2 * scale
                cross.lineCapStyle = .round
                color.withAlphaComponent(hovered == index || item.isCurrent ? 0.85 : 0.60).setStroke()
                cross.stroke()
            }
        }
        // Where a tab being dragged would go: a line in the gap.
        if let drag, drag.dragging, let gap = drag.gap, TabOrder.moves(from: drag.index, to: gap) {
            drawGap(gap, in: frames)
        }
    }

    /// The mark of where a dragged tab would go, in gap `gap`.
    private func drawGap(_ gap: Int, in frames: [CGRect]) {
        guard let first = frames.first else { return }
        let x = first.minX + CGFloat(gap) * first.width
        let line = CGRect(x: x - theme.scale, y: 4 * theme.scale, width: 2 * theme.scale, height: bounds.height - 8 * theme.scale)
        theme.caret.setFill()
        NSBezierPath(roundedRect: line, xRadius: theme.scale, yRadius: theme.scale).fill()
    }
}
