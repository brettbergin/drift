import AppKit
import DriftCore

/// The bar over the panes that says where the caret is: the folders
/// down to the file in front, the file, and the things in it the caret
/// is inside, each after a mark that points on. Clicking a crumb
/// chooses it; what that does is the window's.
///
/// When the crumbs do not all fit, the ones at the start give way, so
/// the things the caret is inside are the last to go.
@MainActor
public final class BreadcrumbBarView: NSView {
    /// How tall the bar is, at its usual size; `barHeight` is at its
    /// look's.
    public static let height: CGFloat = 22
    /// Space at each end of the bar.
    private static let inset: CGFloat = 10
    /// Space each side of the mark between two crumbs.
    private static let gap: CGFloat = 6
    /// What is between two crumbs, and what stands for those that gave
    /// way.
    private static let separator = "\u{203A}"
    private static let cut = "\u{2026}"

    /// The crumbs, outermost first.
    public var crumbs: [Breadcrumbs.Crumb] = [] {
        didSet {
            if crumbs != oldValue { needsDisplay = true }
        }
    }

    /// What says the file is outside the window's folder, before the
    /// crumbs; nil for one that is in it. It does not give way to them,
    /// but takes no more than half the bar.
    public var outside: String? {
        didSet {
            if outside != oldValue { needsDisplay = true }
            toolTip = outside
        }
    }

    public var theme: EditorTheme {
        didSet { needsDisplay = true }
    }

    /// Called with the number of the crumb that was clicked.
    public var onChoose: ((Int) -> Void)?

    /// The crumb the pointer is over, which is drawn as something to
    /// click.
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

    /// How tall the bar is, at its look's size.
    public var barHeight: CGFloat {
        theme.scaled(Self.height)
    }

    /// What the crumbs are written in.
    var titleFont: NSFont {
        theme.mono(11)
    }

    private func width(of text: String) -> CGFloat {
        ceil((text as NSString).size(withAttributes: [.font: titleFont]).width)
    }

    /// How far the mark between two crumbs, with the space around it,
    /// goes across.
    private var step: CGFloat {
        width(of: Self.separator) + 2 * theme.scaled(Self.gap)
    }

    /// How much of the bar what says the file is outside takes.
    var outsideWidth: CGFloat {
        outside.map { min(width(of: $0), bounds.width / 2) } ?? 0
    }

    /// Where the crumbs start.
    private var start: CGFloat {
        theme.scaled(Self.inset) + (outside == nil ? 0 : outsideWidth + step)
    }

    /// The first crumb drawn: those before it gave way for want of
    /// room, and a mark stands for them.
    private var firstShown: Int {
        let room = bounds.width - theme.scaled(Self.inset) - start
        let widths = crumbs.map { width(of: $0.title) }
        var first = 0
        // The crumbs from `first` on, with the marks between them and,
        // when some gave way, the mark for those before.
        func needed(from first: Int) -> CGFloat {
            let shown = widths[first...]
            var total = shown.reduce(0, +) + CGFloat(max(0, shown.count - 1)) * step
            if first > 0 { total += width(of: Self.cut) + step }
            return total
        }
        while first < crumbs.count - 1, needed(from: first) > room {
            first += 1
        }
        return first
    }

    /// Where each crumb is, in this view: nothing for one that gave way.
    func crumbFrames() -> [CGRect] {
        guard !crumbs.isEmpty else { return [] }
        let first = firstShown
        var x = start
        if first > 0 { x += width(of: Self.cut) + step }
        let end = bounds.width - theme.scaled(Self.inset)
        return crumbs.indices.map { index in
            guard index >= first else { return .zero }
            if index > first { x += step }
            // The last may be cut short when even it alone has no room.
            let width = min(width(of: crumbs[index].title), max(0, end - x))
            let frame = CGRect(x: x, y: 0, width: width, height: bounds.height)
            x += width
            return frame
        }
    }

    private func crumb(at point: CGPoint) -> Int? {
        crumbFrames().firstIndex { $0 != .zero && $0.contains(point) }
    }

    // MARK: The mouse

    /// What a click at `point` does.
    func click(at point: CGPoint) {
        guard let index = crumb(at: point) else { return }
        onChoose?(index)
    }

    override public func mouseDown(with event: NSEvent) {
        click(at: convert(event.locationInWindow, from: nil))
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
        hovered = crumb(at: convert(event.locationInWindow, from: nil))
    }

    override public func mouseExited(with _: NSEvent) {
        hovered = nil
    }

    // MARK: Drawing

    override public func draw(_: NSRect) {
        let frames = crumbFrames()
        let font = titleFont
        let scale = theme.scale
        let style = NSMutableParagraphStyle()
        style.lineBreakMode = .byTruncatingTail
        func draw(_ text: String, at x: CGFloat, width: CGFloat, color: NSColor) {
            let title = NSAttributedString(string: text, attributes: [
                .font: font, .foregroundColor: color, .paragraphStyle: style,
            ])
            let height = title.size().height
            title.draw(in: CGRect(x: x, y: (bounds.height - height) / 2, width: width, height: height))
        }
        let marks = theme.statusText.withAlphaComponent(0.6)
        let gap = theme.scaled(Self.gap)
        let separatorWidth = width(of: Self.separator)
        var drawnBefore = false
        if let outside {
            draw(outside, at: theme.scaled(Self.inset), width: outsideWidth, color: theme.text)
            draw("|", at: start - gap - separatorWidth, width: separatorWidth, color: marks)
        }
        if let first = frames.firstIndex(where: { $0 != .zero }), first > 0 {
            draw(Self.cut, at: start, width: width(of: Self.cut), color: marks)
            drawnBefore = true
        }
        for (index, crumb) in crumbs.enumerated() {
            let frame = frames[index]
            guard frame != .zero else { continue }
            if drawnBefore {
                draw(Self.separator, at: frame.minX - gap - separatorWidth, width: separatorWidth, color: marks)
            }
            drawnBefore = true
            if hovered == index {
                let pill = NSBezierPath(
                    roundedRect: frame.insetBy(dx: -4 * scale, dy: 3 * scale), xRadius: 4 * scale, yRadius: 4 * scale
                )
                theme.text.withAlphaComponent(0.10).setFill()
                pill.fill()
            }
            // The things in the file in the text's own color, the way to
            // it quieter.
            let color = crumb.kind == .symbol || index == crumbs.count - 1 ? theme.text : theme.statusText
            draw(crumb.title, at: frame.minX, width: frame.width, color: color)
        }
    }
}
