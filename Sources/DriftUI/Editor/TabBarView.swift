import AppKit
import DriftCore

/// The row of tabs across the top of a window: one for each document
/// open in it. Clicking a tab shows its document in the pane with the
/// keyboard; clicking its close mark, or clicking it with the middle
/// button, closes it.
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

    /// How tall the bar is.
    public static let height: CGFloat = 28
    /// How wide a tab is when there is room.
    public static let widestTab: CGFloat = 180
    /// Space at each end of the bar.
    private static let inset: CGFloat = 8
    /// The side of the square a close mark is clicked in.
    private static let closeSize: CGFloat = 16

    /// The tabs, in order.
    public var items: [Item] = [] {
        didSet {
            if items != oldValue { needsDisplay = true }
        }
    }

    public var theme: EditorTheme {
        didSet { needsDisplay = true }
    }

    /// Called with the number of the tab that was clicked.
    public var onSelect: ((Int) -> Void)?
    /// Called with the number of the tab whose close mark was clicked.
    public var onClose: ((Int) -> Void)?

    /// The tab the pointer is over, whose close mark shows.
    private var hovered: Int? {
        didSet {
            if hovered != oldValue { needsDisplay = true }
        }
    }

    private var tracking: NSTrackingArea?

    public init(theme: EditorTheme) {
        self.theme = theme
        super.init(frame: .zero)
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public var isFlipped: Bool { true }

    // MARK: Where things are

    /// Where each tab is, in this view.
    func tabFrames() -> [CGRect] {
        guard !items.isEmpty else { return [] }
        let room = max(0, bounds.width - 2 * Self.inset)
        let width = min(Self.widestTab, room / CGFloat(items.count))
        return items.indices.map { index in
            CGRect(x: Self.inset + CGFloat(index) * width, y: 0, width: width, height: bounds.height)
        }
    }

    /// Where the close mark of tab number `index` is.
    func closeFrame(_ index: Int) -> CGRect {
        let frames = tabFrames()
        guard frames.indices.contains(index) else { return .zero }
        let tab = frames[index]
        // On a tab too narrow for a name and a mark, the mark gives way.
        guard tab.width >= Self.closeSize * 3 else { return .zero }
        return CGRect(
            x: tab.maxX - Self.closeSize - 6, y: tab.midY - Self.closeSize / 2, width: Self.closeSize,
            height: Self.closeSize
        )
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
        click(at: convert(event.locationInWindow, from: nil))
    }

    override public func otherMouseDown(with event: NSEvent) {
        if let index = tab(at: convert(event.locationInWindow, from: nil)) {
            onClose?(index)
        }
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

    override public func mouseMoved(with event: NSEvent) {
        hovered = tab(at: convert(event.locationInWindow, from: nil))
    }

    override public func mouseExited(with _: NSEvent) {
        hovered = nil
    }

    // MARK: Drawing

    override public func draw(_: NSRect) {
        let frames = tabFrames()
        for (index, item) in items.enumerated() {
            let frame = frames[index]
            if item.isCurrent {
                // The shown tab sits on the editor's own current-line tint.
                let pill = NSBezierPath(roundedRect: frame.insetBy(dx: 2, dy: 4), xRadius: 6, yRadius: 6)
                theme.text.withAlphaComponent(0.10).setFill()
                pill.fill()
            }
            let color = item.isCurrent ? theme.text : theme.statusText
            let closes = closeFrame(index)
            let showsClose = closes != .zero && (hovered == index || item.isCurrent)

            // A dot before the name while there is something unsaved.
            var textStart = frame.minX + 12
            if item.isDirty {
                let dot = CGRect(x: textStart, y: frame.midY - 3, width: 6, height: 6)
                color.withAlphaComponent(0.8).setFill()
                NSBezierPath(ovalIn: dot).fill()
                textStart += 12
            }

            let style = NSMutableParagraphStyle()
            style.lineBreakMode = .byTruncatingMiddle
            var font = Rice.mono(11.5, weight: item.isCurrent ? .medium : .regular)
            // A file only being looked at: its name slants.
            if item.isPreview { font = NSFontManager.shared.convert(font, toHaveTrait: .italicFontMask) }
            let title = NSAttributedString(string: item.title, attributes: [
                .font: font, .foregroundColor: color, .paragraphStyle: style,
                // For a font with no slanted face of its own.
                .obliqueness: item.isPreview && !font.fontDescriptor.symbolicTraits.contains(.italic) ? 0.18 : 0,
            ])
            let textEnd = (closes == .zero ? frame.maxX : closes.minX) - 6
            let height = title.size().height
            title.draw(in: CGRect(x: textStart, y: frame.midY - height / 2, width: max(0, textEnd - textStart), height: height))

            if showsClose {
                let mark = closes.insetBy(dx: 5, dy: 5)
                let cross = NSBezierPath()
                cross.move(to: CGPoint(x: mark.minX, y: mark.minY))
                cross.line(to: CGPoint(x: mark.maxX, y: mark.maxY))
                cross.move(to: CGPoint(x: mark.maxX, y: mark.minY))
                cross.line(to: CGPoint(x: mark.minX, y: mark.maxY))
                cross.lineWidth = 1.2
                cross.lineCapStyle = .round
                color.withAlphaComponent(0.75).setStroke()
                cross.stroke()
            }
        }
    }
}
